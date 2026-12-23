//! ファイルの見張り。macOS では worktree を直下から丸ごと見張り、git が無視するものの変更を捨てる。
//! ほかの OS では、git が無視していないファイルがあるディレクトリだけを 1 段ずつ見張る。
//! どちらも 100 ms の間の変更をまとめて処理する。`<git の共通ディレクトリ>/worktrees/` も見張り、
//! worktree の追加と削除に追従する。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use notify::{ErrorKind, PathOp, RecommendedWatcher};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};

use super::{Daemon, Notice, Worktree};
use crate::repo;

/// worktree を直下から丸ごと見張るか。macOS の FSEvents は、見張る場所ごとにパスの深さの分だけファイルを開き、
/// 1 つの流れで見張れる場所にも上限がある。1 段ずつ見張ると、大きなリポジトリで見張りを始められない。
const WHOLE: bool = cfg!(target_os = "macos");

pub enum Msg {
    Fs(DebounceEventResult),
    /// worktree の一覧を取り直す。
    Resync,
    /// worktree の一覧を取り直す。`n` 回まで、まだ一覧にない worktree があれば少し待って取り直す。
    Retry(u32),
    /// この直下の worktree のプラグインの取得とコンパイルが済んだので、読み直す。
    Plugins(PathBuf),
}

/// 見張りのスレッドに頼む口。裏でプラグインを用意したスレッドが、済んだことを知らせるのに使う。
static WORKER: std::sync::Mutex<Option<Sender<Msg>>> = std::sync::Mutex::new(None);

/// `root` の worktree のプラグインを用意し終えたことを、見張りのスレッドに知らせる。
pub fn plugins_ready(root: PathBuf) {
    if let Some(tx) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.send(Msg::Plugins(root));
    }
}

/// 読み込んだ worktree の名前、直下、ファイルの一覧。
pub type Roots = Vec<(String, PathBuf, Arc<BTreeSet<String>>)>;

/// 見張りのスレッドを起こし、`roots` の見張りを始めるまで待つ。
/// 呼び出し側は状態の錠を持ったまま呼び、見張りを始める前の変更を取りこぼさないようにする。
pub fn spawn(daemon: Arc<Daemon>, roots: Roots) {
    let (tx, rx) = channel();
    *daemon.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
    *WORKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
    let (ready_tx, ready_rx) = channel();
    std::thread::spawn(move || {
        let fs_tx = tx.clone();
        let debouncer = new_debouncer(Duration::from_millis(100), move |r| {
            let _ = fs_tx.send(Msg::Fs(r));
        });
        let debouncer = match debouncer {
            Ok(debouncer) => debouncer,
            Err(e) => {
                daemon.unwatched().insert(None, e.to_string());
                let _ = ready_tx.send(());
                return;
            }
        };
        let mut w = Watcher {
            daemon,
            debouncer,
            watched: BTreeMap::new(),
            skipped: BTreeMap::new(),
            tx,
        };
        w.start(roots);
        let _ = ready_tx.send(());
        w.run(rx);
    });
    let _ = ready_rx.recv();
}

/// worktree の一覧を、このスレッドで今すぐ取り直す。見張りは見張りのスレッドが足す。
pub fn resync_now(daemon: &Daemon) {
    let Ok(list) = repo::worktrees(&daemon.main) else {
        return;
    };
    let mut state = daemon.edit();
    let mut added = false;
    for info in list
        .into_iter()
        .filter(|w| crate::detach::attached(&w.root))
    {
        if let std::collections::btree_map::Entry::Vacant(e) = state.worktrees.entry(info.name) {
            let wt = Worktree::load(e.key().clone(), info.root);
            e.insert(wt);
            added = true;
        }
    }
    drop(state);
    if added {
        daemon.resync();
        daemon.notify(Notice::Worktrees);
    }
}

struct Watcher {
    daemon: Arc<Daemon>,
    debouncer: Debouncer<RecommendedWatcher>,
    /// 見張っているディレクトリと、それを持つ worktree の名前。git の共通ディレクトリの分は `None`。
    watched: BTreeMap<PathBuf, Option<String>>,
    /// 丸ごと見張るときに、中の変更を捨てるディレクトリ。worktree の名前ごとに、直下からのパスで持つ。
    /// git が無視するものと、入れ子のリポジトリ。ビルドの間に大量に届く変更を、git を呼ばずに捨てる。
    skipped: BTreeMap<String, BTreeSet<String>>,
    tx: Sender<Msg>,
}

impl Watcher {
    fn start(&mut self, roots: Roots) {
        let common = self.daemon.common.clone();
        self.watch_all([common.clone(), common.join("worktrees")], None);
        for (name, root, files) in roots {
            self.watch_worktree(&name, &root, &files);
        }
    }

    fn run(&mut self, rx: Receiver<Msg>) {
        // 見落としの知らせは、変更が多い間は続けて届く。すべての worktree を読み直すのは重いので、
        // 前の読み直しにかかった時間の 10 倍は間を空け、その間の知らせを 1 回にまとめる。
        let mut reload_at: Option<Instant> = None;
        let mut next_reload = Instant::now();
        loop {
            let msg = match reload_at {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match msg {
                Ok(Msg::Fs(Ok(DebouncedEventBatch::Events(events)))) => {
                    let paths: BTreeSet<PathBuf> = events.into_iter().map(|e| e.path).collect();
                    self.handle(paths);
                }
                Ok(Msg::Fs(Ok(_))) => {
                    reload_at.get_or_insert(next_reload);
                }
                Ok(Msg::Fs(Err(_))) => {}
                Ok(Msg::Resync) => self.resync(0),
                Ok(Msg::Retry(n)) => self.resync(n),
                Ok(Msg::Plugins(root)) => self.reload_plugins(&root),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if reload_at.is_some_and(|at| at <= Instant::now()) {
                let start = Instant::now();
                self.reload_all();
                reload_at = None;
                next_reload = Instant::now() + start.elapsed() * 10;
            }
        }
    }

    fn watch(&mut self, dir: &Path, owner: Option<&str>) {
        self.watch_all([dir.to_path_buf()], owner);
    }

    /// `dirs` のうち、まだ見張っていないディレクトリを見張る。丸ごと見張るのは、`WHOLE` のときの worktree だけ。
    /// macOS の FSEvents は見張りを変えるたびに監視の流れを作り直すので、1 つずつ足さず、まとめて 1 回で足す。
    fn watch_all(&mut self, dirs: impl IntoIterator<Item = PathBuf>, owner: Option<&str>) {
        let mut pending: Vec<PathBuf> = dirs
            .into_iter()
            .filter(|d| !self.watched.contains_key(d) && d.is_dir())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        // 見張れないものがあると、そこで止まって残りが返る。見張れないものだけを除いて続ける。
        while !pending.is_empty() {
            let ops = pending.iter().cloned().map(if WHOLE && owner.is_some() {
                PathOp::watch_recursive
            } else {
                PathOp::watch_non_recursive
            });
            match self.debouncer.watcher().update_paths(ops.collect()) {
                Ok(()) => {
                    for d in pending.drain(..) {
                        self.watched.insert(d, owner.map(str::to_string));
                    }
                }
                Err(e) => {
                    let Some(failed) = e.origin.map(PathOp::into_path) else {
                        // 監視の流れを作り直せなかった。どれも見張れていない。
                        self.failed(owner, e.source.to_string());
                        return;
                    };
                    // 見張る前に消えたディレクトリは、見張れなくてよい。
                    if !matches!(e.source.kind, ErrorKind::PathNotFound) && failed.is_dir() {
                        self.failed(owner, e.source.to_string());
                    }
                    let rest: Vec<PathBuf> =
                        e.remaining.into_iter().map(PathOp::into_path).collect();
                    for d in pending.drain(..) {
                        if d != failed && !rest.contains(&d) {
                            self.watched.insert(d, owner.map(str::to_string));
                        }
                    }
                    pending = rest;
                }
            }
        }
    }

    /// 見張れなかった理由を残す。`check` の結果で知らせる。
    // owldex-impl: workspace.watch-failure
    fn failed(&self, owner: Option<&str>, reason: String) {
        self.daemon
            .unwatched()
            .insert(owner.map(str::to_string), reason);
    }

    /// `dir` と、その中の見張っているディレクトリの見張りをやめる。
    fn unwatch_under(&mut self, dir: &Path) {
        let gone: Vec<PathBuf> = self
            .watched
            .keys()
            .filter(|p| p.starts_with(dir))
            .cloned()
            .collect();
        for p in &gone {
            self.watched.remove(p);
        }
        // 消えたディレクトリの見張りは、やめられなくても構わない。
        let mut ops: Vec<PathOp> = gone.into_iter().map(PathOp::unwatch).collect();
        while !ops.is_empty() {
            match self.debouncer.watcher().update_paths(ops) {
                Ok(()) => break,
                Err(e) => ops = e.remaining,
            }
        }
    }

    /// worktree を丸ごと見張るか、git が無視していないファイルがあるディレクトリを見張る。
    fn watch_worktree(&mut self, name: &str, root: &Path, files: &BTreeSet<String>) {
        self.daemon.unwatched().remove(&Some(name.to_string()));
        if WHOLE {
            self.watch(root, Some(name));
            return;
        }
        let mut dirs: BTreeSet<String> = BTreeSet::new();
        dirs.insert(String::new());
        for f in files {
            let mut p = f.as_str();
            while let Some((parent, _)) = p.rsplit_once('/') {
                if !dirs.insert(parent.to_string()) {
                    break;
                }
                p = parent;
            }
        }
        let paths: Vec<PathBuf> = dirs
            .into_iter()
            .map(|d| {
                if d.is_empty() {
                    root.to_path_buf()
                } else {
                    root.join(&d)
                }
            })
            .collect();
        self.watch_all(paths, Some(name));
    }

    /// 変わったパスを worktree ごとに分けて処理する。
    fn handle(&mut self, paths: BTreeSet<PathBuf>) {
        let common = self.daemon.common.clone();
        let mut resync = false;
        let roots: Vec<(String, PathBuf)> = {
            let state = self.daemon.lock();
            let mut r: Vec<(String, PathBuf)> = state
                .worktrees
                .values()
                .map(|w| (w.name.clone(), w.root.clone()))
                .collect();
            // 入れ子の worktree を先に当てる。
            r.sort_by_key(|(_, root)| std::cmp::Reverse(root.components().count()));
            r
        };
        let mut groups: BTreeMap<String, (PathBuf, Vec<String>)> = BTreeMap::new();
        for path in paths {
            if let Ok(inner) = path.strip_prefix(&common) {
                // 丸ごと見張ると、worktree ごとの索引などの変更も届く。worktree の増減だけを扱う。
                let mut parts = inner.components();
                if parts.next().is_some_and(|c| c.as_os_str() == "worktrees")
                    && parts.nth(1).is_none()
                {
                    resync = true;
                }
                if inner == Path::new("info/exclude") {
                    self.skipped.clear();
                }
                continue;
            }
            let Some((name, root)) = roots.iter().find(|(_, r)| path.starts_with(r)) else {
                continue;
            };
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel = slash(rel);
            // 何を無視するかと、入れ子のリポジトリかが変わりうるときは、確かめ直す。
            if matches!(
                rel.rsplit('/').next(),
                Some(".gitignore" | ".gitmodules" | ".git")
            ) {
                self.skipped.remove(name);
            }
            // submodule の `.git` も扱わない。
            if rel.is_empty() || rel.split('/').any(|c| c == ".git") {
                continue;
            }
            groups
                .entry(name.clone())
                .or_insert_with(|| (root.clone(), vec![]))
                .1
                .push(rel);
        }
        for (name, (root, rels)) in groups {
            self.handle_worktree(&name, &root, rels);
        }
        if resync {
            self.resync(0);
        }
    }

    fn handle_worktree(&mut self, name: &str, root: &Path, rels: Vec<String>) {
        let known = match self.daemon.lock().worktrees.get(name) {
            Some(w) => w.files.clone(),
            None => return,
        };
        let mut changed: Vec<String> = vec![];
        let mut unknown: Vec<String> = vec![];
        // 覚えたディレクトリか、それを含むディレクトリそのものが変わったら、別のものに置き換わったかもしれない。
        if let Some(skipped) = self.skipped.get_mut(name) {
            for rel in &rels {
                if skipped.contains(rel) || has_files_under(skipped, rel) {
                    skipped.retain(|d| d != rel && !d.starts_with(&format!("{rel}/")));
                }
            }
        }
        let skipped = self.skipped.get(name);
        // 見張っているディレクトリか。丸ごと見張るときは、知っているファイルが中にあるかで決める。
        let is_known_dir = |rel: &str, abs: &Path| {
            if WHOLE {
                has_files_under(&known, rel)
            } else {
                self.watched.contains_key(abs)
            }
        };
        let mut gone: Vec<PathBuf> = vec![];
        for rel in rels {
            // 無視するディレクトリの中でも、git が管理しているファイルは扱う。
            if !known.contains(&rel) && skipped.is_some_and(|s| under_any(s, &rel)) {
                continue;
            }
            let abs = root.join(&rel);
            if abs.is_dir() {
                if !is_known_dir(&rel, &abs) {
                    unknown.push(rel);
                }
            } else if abs.exists() {
                if known.contains(&rel) {
                    changed.push(rel);
                } else {
                    unknown.push(rel);
                }
            } else if is_known_dir(&rel, &abs) {
                // 見張っていたディレクトリが消えた。
                gone.push(abs);
                changed.push(rel);
            } else if known.contains(&rel) {
                changed.push(rel);
            }
        }
        if !WHOLE {
            for dir in &gone {
                self.unwatch_under(dir);
            }
        }
        // 新しくできたものは、git が無視するかを確かめる。無視されないディレクトリは見張りに足し、その中を読む。
        let ignored = if WHOLE {
            self.sift(name, root, &known, &mut unknown)
        } else {
            repo::ignored(root, &unknown)
        };
        for rel in unknown {
            if ignored.contains(&rel) || ignored.contains(&format!("{rel}/")) {
                continue;
            }
            let abs = root.join(&rel);
            if abs.is_dir() {
                self.add_dir(name, root, &rel, &mut changed);
            } else {
                changed.push(rel);
            }
        }
        if changed.is_empty() {
            return;
        }
        changed.sort();
        changed.dedup();
        if !crate::detach::attached(root) {
            self.resync(0);
            return;
        }
        let mut state = self.daemon.edit();
        let Some(wt) = state.worktrees.get_mut(name) else {
            return;
        };
        wt.apply(&changed);
        // 宣言が変わったら、その worktree のプラグインを読み直す。取得とコンパイルに時間がかかることがあるので、
        // 編集の直後のフックでは読み直さず、見張りだけが読み直す。
        if changed.iter().any(|p| p == "docs/owldex.toml") {
            wt.reload_plugins();
        }
        drop(state);
        self.daemon.notify(Notice::Changed {
            worktree: name.to_string(),
            paths: changed,
        });
    }

    /// 丸ごと見張るときに、`unknown` から、git が無視するディレクトリと入れ子のリポジトリの中のものと、
    /// 新しくできたディレクトリの中のもの（そのディレクトリごと読む）を除く。
    /// 除いたディレクトリは覚えておく。残りのうち git が無視するものを返す。
    fn sift(
        &mut self,
        name: &str,
        root: &Path,
        known: &BTreeSet<String>,
        unknown: &mut Vec<String>,
    ) -> BTreeSet<String> {
        if unknown.is_empty() {
            return BTreeSet::new();
        }
        let new_dirs: BTreeSet<String> = unknown
            .iter()
            .filter(|p| root.join(p).is_dir())
            .cloned()
            .collect();
        let mut dirs = new_dirs.clone();
        for p in unknown.iter() {
            let mut p = p.as_str();
            while let Some((parent, _)) = p.rsplit_once('/') {
                if !dirs.insert(parent.to_string()) {
                    break;
                }
                p = parent;
            }
        }
        // 親が先に並ぶので、入れ子のリポジトリの中は確かめずに済む。
        let mut skip = BTreeSet::new();
        for d in &dirs {
            if !under_any(&skip, d)
                && root.join(d).join(".git").exists()
                && !has_files_under(known, d)
                && !repo::is_submodule(root, d)
            {
                skip.insert(d.clone());
            }
        }
        dirs.retain(|d| !under_any(&skip, d));
        unknown.retain(|p| !under_any(&skip, p));
        let asked: BTreeSet<String> = dirs.iter().chain(unknown.iter()).cloned().collect();
        let ignored = repo::ignored(root, &asked.into_iter().collect::<Vec<_>>());
        for d in dirs {
            if !under_any(&skip, &d) && (ignored.contains(&d) || ignored.contains(&format!("{d}/")))
            {
                skip.insert(d);
            }
        }
        unknown.retain(|p| !under_any(&skip, p) && !under_any(&new_dirs, parent(p)));
        self.skipped
            .entry(name.to_string())
            .or_default()
            .extend(skip);
        ignored
    }

    /// 裏で用意し終えたプラグインを読み込み、その worktree を検査し直す。
    fn reload_plugins(&mut self, root: &Path) {
        let mut state = self.daemon.edit();
        let Some(wt) = state.worktrees.values_mut().find(|w| w.root == root) else {
            return;
        };
        let name = wt.name.clone();
        wt.reload_plugins();
        drop(state);
        self.daemon.notify(Notice::Changed {
            worktree: name,
            paths: vec!["docs/owldex.toml".to_string()],
        });
    }

    /// 新しくできた、git が無視しないディレクトリを見張り、その中の無視されないファイルを `changed` に加える。
    fn add_dir(&mut self, name: &str, root: &Path, rel: &str, changed: &mut Vec<String>) {
        // 見張りを足してから中を読み、足す前の変更を取りこぼさない。見張りは深さごとにまとめて足す。
        let mut level = vec![rel.to_string()];
        while !level.is_empty() {
            // 入れ子のリポジトリや worktree には入らない。submodule には入る。
            let dirs: Vec<String> = std::mem::take(&mut level)
                .into_iter()
                .filter(|d| !root.join(d).join(".git").exists() || repo::is_submodule(root, d))
                .collect();
            if !WHOLE {
                self.watch_all(dirs.iter().map(|d| root.join(d)), Some(name));
            }
            for dir in dirs {
                Self::read_new_dir(root, &dir, &mut level, changed);
            }
        }
    }

    /// 新しくできたディレクトリ `dir` の中のうち、git が無視しないディレクトリを `dirs` に、ファイルを `changed` に加える。
    fn read_new_dir(root: &Path, dir: &str, dirs: &mut Vec<String>, changed: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            return;
        };
        let children: Vec<(String, bool)> = entries
            .flatten()
            .filter(|e| e.file_name() != ".git")
            .map(|e| {
                let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                (format!("{dir}/{}", e.file_name().to_string_lossy()), is_dir)
            })
            .collect();
        let paths: Vec<String> = children.iter().map(|(p, _)| p.clone()).collect();
        let ignored = repo::ignored(root, &paths);
        for (p, is_dir) in children {
            if ignored.contains(&p) || ignored.contains(&format!("{p}/")) {
                continue;
            }
            if is_dir {
                dirs.push(p);
            } else {
                changed.push(p);
            }
        }
    }

    /// 見落とした変更があるかもしれないので、すべての worktree を読み直す。
    fn reload_all(&mut self) {
        self.skipped.clear();
        let mut state = self.daemon.edit();
        let names: Vec<String> = state.worktrees.keys().cloned().collect();
        for name in names {
            let root = state.worktrees[&name].root.clone();
            let wt = Worktree::load(name.clone(), root);
            state.worktrees.insert(name, wt);
        }
        let all: Roots = state
            .worktrees
            .values()
            .map(|w| (w.name.clone(), w.root.clone(), w.files.clone()))
            .collect();
        drop(state);
        for (name, root, files) in all {
            self.watch_worktree(&name, &root, &files);
            self.daemon.notify(Notice::Changed {
                worktree: name,
                paths: vec![],
            });
        }
    }

    /// worktree の一覧を取り直し、加わったものを読んで見張り、消えたものを除く。
    fn resync(&mut self, retry: u32) {
        let common = self.daemon.common.clone();
        self.watch(&common.join("worktrees"), None);
        let Ok(list) = repo::worktrees(&self.daemon.main) else {
            return;
        };
        let all_names: BTreeSet<_> = list.iter().map(|w| w.name.clone()).collect();
        let list: Vec<_> = list
            .into_iter()
            .filter(|w| crate::detach::attached(&w.root))
            .collect();
        let names: BTreeSet<String> = list.iter().map(|w| w.name.clone()).collect();
        let mut added = vec![];
        let mut removed = vec![];
        {
            let mut state = self.daemon.edit();
            let gone: Vec<String> = state
                .worktrees
                .keys()
                .filter(|n| !names.contains(*n))
                .cloned()
                .collect();
            for n in gone {
                self.skipped.remove(&n);
                self.daemon.unwatched().remove(&Some(n.clone()));
                if let Some(w) = state.worktrees.remove(&n) {
                    removed.push(w.root);
                }
            }
            for info in list {
                let current = state.worktrees.get(&info.name).map(|w| w.root.clone());
                if current.as_ref() == Some(&info.root) {
                    continue;
                }
                if let Some(old) = current {
                    removed.push(old);
                }
                let wt = Worktree::load(info.name.clone(), info.root.clone());
                added.push((info.name.clone(), info.root.clone(), wt.files.clone()));
                state.worktrees.insert(info.name, wt);
            }
            // ほかのスレッドが先に読んだ worktree も見張る。
            for w in state.worktrees.values() {
                if !self.watched.contains_key(&w.root)
                    && !added.iter().any(|(n, _, _)| *n == w.name)
                {
                    added.push((w.name.clone(), w.root.clone(), w.files.clone()));
                }
            }
        }
        for root in &removed {
            self.unwatch_under(root);
        }
        for (name, root, files) in &added {
            self.watch_worktree(name, root, files);
        }
        // 読んでいる間に変わったファイルを拾うため、見張りを足したあとで読み直す。
        for (name, root, _) in &added {
            let mut state = self.daemon.edit();
            if let Some(wt) = state.worktrees.get_mut(name) {
                let files = owldex_model::code_refs::tracked_files(root).unwrap_or_default();
                let mut changed: Vec<String> =
                    files.symmetric_difference(&wt.files).cloned().collect();
                changed.sort();
                if !changed.is_empty() {
                    wt.apply(&changed);
                    let extra = wt.files.clone();
                    drop(state);
                    self.watch_worktree(name, root, &extra);
                }
            }
        }
        if !added.is_empty() || !removed.is_empty() {
            self.daemon.notify(Notice::Worktrees);
        }
        // `worktrees/` にあるのに一覧にまだ出ない worktree は、作られている途中かもしれない。
        let pending = std::fs::read_dir(common.join("worktrees"))
            .map(|entries| {
                entries
                    .flatten()
                    .any(|e| !all_names.contains(&e.file_name().to_string_lossy().into_owned()))
            })
            .unwrap_or(false);
        if pending && retry < 20 {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(250));
                let _ = tx.send(Msg::Retry(retry + 1));
            });
        }
    }
}

/// `path` の親。直下のものなら空。
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// `path` が、`dirs` のどれかそのものか、その中にあるか。
fn under_any(dirs: &BTreeSet<String>, path: &str) -> bool {
    let mut p = path;
    while !p.is_empty() {
        if dirs.contains(p) {
            return true;
        }
        p = parent(p);
    }
    false
}

/// `files` に、ディレクトリ `dir` の中のファイルがあるか。
fn has_files_under(files: &BTreeSet<String>, dir: &str) -> bool {
    let prefix = format!("{dir}/");
    files
        .range(prefix.clone()..)
        .next()
        .is_some_and(|f| f.starts_with(&prefix))
}

fn slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
