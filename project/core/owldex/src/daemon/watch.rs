//! ファイルの見張り。git が無視していないファイルがあるディレクトリだけを 1 段ずつ見張り、
//! 100 ms の間の変更をまとめて処理する。`<git の共通ディレクトリ>/worktrees/` も見張り、
//! worktree の追加と削除に追従する。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};

use super::{Daemon, Notice, Worktree};
use crate::repo;

pub enum Msg {
    Fs(DebounceEventResult),
    /// worktree の一覧を取り直す。
    Resync,
    /// worktree の一覧を取り直す。`n` 回まで、まだ一覧にない worktree があれば少し待って取り直す。
    Retry(u32),
}

/// 読み込んだ worktree の名前、直下、ファイルの一覧。
pub type Roots = Vec<(String, PathBuf, BTreeSet<String>)>;

/// 見張りのスレッドを起こし、`roots` の見張りを始めるまで待つ。
/// 呼び出し側は状態の錠を持ったまま呼び、見張りを始める前の変更を取りこぼさないようにする。
pub fn spawn(daemon: Arc<Daemon>, roots: Roots) {
    let (tx, rx) = channel();
    *daemon.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx.clone());
    let (ready_tx, ready_rx) = channel();
    std::thread::spawn(move || {
        let fs_tx = tx.clone();
        let Ok(debouncer) = new_debouncer(Duration::from_millis(100), move |r| {
            let _ = fs_tx.send(Msg::Fs(r));
        }) else {
            let _ = ready_tx.send(());
            return;
        };
        let mut w = Watcher {
            daemon,
            debouncer,
            watched: BTreeMap::new(),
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
    let mut state = daemon.lock();
    let mut added = false;
    for info in list {
        if !state.worktrees.contains_key(&info.name) {
            let wt = Worktree::load(
                info.name.clone(),
                info.root,
                state.host.as_deref(),
                &state.registry,
            );
            state.worktrees.insert(info.name, wt);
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
    tx: Sender<Msg>,
}

impl Watcher {
    fn start(&mut self, roots: Roots) {
        let common = self.daemon.common.clone();
        self.watch(&common, None);
        self.watch(&common.join("worktrees"), None);
        for (name, root, files) in roots {
            self.watch_worktree(&name, &root, &files);
        }
    }

    fn run(&mut self, rx: Receiver<Msg>) {
        while let Ok(msg) = rx.recv() {
            match msg {
                Msg::Fs(Ok(DebouncedEventBatch::Events(events))) => {
                    let paths: BTreeSet<PathBuf> = events.into_iter().map(|e| e.path).collect();
                    self.handle(paths);
                }
                Msg::Fs(Ok(_)) => self.reload_all(),
                Msg::Fs(Err(_)) => {}
                Msg::Resync => self.resync(0),
                Msg::Retry(n) => self.resync(n),
            }
        }
    }

    fn watch(&mut self, dir: &Path, owner: Option<&str>) {
        if self.watched.contains_key(dir) || !dir.is_dir() {
            return;
        }
        if self
            .debouncer
            .watcher()
            .watch(dir, RecursiveMode::NonRecursive)
            .is_ok()
        {
            self.watched
                .insert(dir.to_path_buf(), owner.map(str::to_string));
        }
    }

    /// `dir` と、その中の見張っているディレクトリの見張りをやめる。
    fn unwatch_under(&mut self, dir: &Path) {
        let gone: Vec<PathBuf> = self
            .watched
            .keys()
            .filter(|p| p.starts_with(dir))
            .cloned()
            .collect();
        for p in gone {
            let _ = self.debouncer.watcher().unwatch(&p);
            self.watched.remove(&p);
        }
    }

    /// git が無視していないファイルがあるディレクトリを見張る。
    fn watch_worktree(&mut self, name: &str, root: &Path, files: &BTreeSet<String>) {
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
        for d in dirs {
            let path = if d.is_empty() {
                root.to_path_buf()
            } else {
                root.join(&d)
            };
            self.watch(&path, Some(name));
        }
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
            if path.starts_with(&common) {
                if path.starts_with(common.join("worktrees")) || path == common.join("worktrees") {
                    resync = true;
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
            if rel.is_empty() || rel == ".git" || rel.starts_with(".git/") {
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
        let known: BTreeSet<String> = match self.daemon.lock().worktrees.get(name) {
            Some(w) => w.files.clone(),
            None => return,
        };
        let mut changed: Vec<String> = vec![];
        let mut unknown: Vec<String> = vec![];
        for rel in rels {
            let abs = root.join(&rel);
            if abs.is_dir() {
                if !self.watched.contains_key(&abs) {
                    unknown.push(rel);
                }
            } else if abs.exists() {
                if known.contains(&rel) {
                    changed.push(rel);
                } else {
                    unknown.push(rel);
                }
            } else if self.watched.contains_key(&abs) {
                // 見張っていたディレクトリが消えた。
                self.unwatch_under(&abs);
                changed.push(rel);
            } else if known.contains(&rel) {
                changed.push(rel);
            }
        }
        // 新しくできたものは、git が無視するかを確かめる。無視されないディレクトリは見張りに足し、その中を読む。
        let ignored = repo::ignored(root, &unknown);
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
        let mut state = self.daemon.lock();
        let super::State {
            host,
            registry,
            worktrees,
            ..
        } = &mut *state;
        let Some(wt) = worktrees.get_mut(name) else {
            return;
        };
        wt.apply(&changed, host.as_deref(), registry);
        let reload = name.is_empty() && changed.iter().any(|p| p == "docs/owldex.toml");
        if reload {
            let main = self.daemon.main.clone();
            state.reload_plugins(&main);
        }
        drop(state);
        self.daemon.notify(Notice::Changed {
            worktree: name.to_string(),
            paths: changed,
        });
    }

    /// 新しくできた、git が無視しないディレクトリを見張り、その中の無視されないファイルを `changed` に加える。
    fn add_dir(&mut self, name: &str, root: &Path, rel: &str, changed: &mut Vec<String>) {
        let mut pending = vec![rel.to_string()];
        while let Some(dir) = pending.pop() {
            let abs = root.join(&dir);
            // 入れ子のリポジトリや worktree には入らない。
            if abs.join(".git").exists() {
                continue;
            }
            self.watch(&abs, Some(name));
            let Ok(entries) = std::fs::read_dir(&abs) else {
                continue;
            };
            let children: Vec<(String, bool)> = entries
                .flatten()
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
                    pending.push(p);
                } else {
                    changed.push(p);
                }
            }
        }
    }

    /// 見落とした変更があるかもしれないので、すべての worktree を読み直す。
    fn reload_all(&mut self) {
        let mut state = self.daemon.lock();
        let names: Vec<String> = state.worktrees.keys().cloned().collect();
        for name in names {
            let root = state.worktrees[&name].root.clone();
            let wt = Worktree::load(name.clone(), root, state.host.as_deref(), &state.registry);
            state.worktrees.insert(name, wt);
        }
        let all: Vec<(String, PathBuf, BTreeSet<String>)> = state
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
        let names: BTreeSet<String> = list.iter().map(|w| w.name.clone()).collect();
        let mut added = vec![];
        let mut removed = vec![];
        {
            let mut state = self.daemon.lock();
            let gone: Vec<String> = state
                .worktrees
                .keys()
                .filter(|n| !names.contains(*n))
                .cloned()
                .collect();
            for n in gone {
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
                let wt = Worktree::load(
                    info.name.clone(),
                    info.root.clone(),
                    state.host.as_deref(),
                    &state.registry,
                );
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
            let mut state = self.daemon.lock();
            let super::State {
                host,
                registry,
                worktrees,
                ..
            } = &mut *state;
            if let Some(wt) = worktrees.get_mut(name) {
                let files = owldex_model::code_refs::tracked_files(root).unwrap_or_default();
                let mut changed: Vec<String> =
                    files.symmetric_difference(&wt.files).cloned().collect();
                changed.sort();
                if !changed.is_empty() {
                    wt.apply(&changed, host.as_deref(), registry);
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
                    .any(|e| !names.contains(&e.file_name().to_string_lossy().into_owned()))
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

fn slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
