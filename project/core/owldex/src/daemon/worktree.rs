//! 常駐プロセスが worktree ごとに持つもの: プラグイン、文書モデル、コードからの参照、検索の索引、検査の結果。

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, Weak},
};

use owldex_check::{Finding, Registry};
use owldex_model::{
    Workspace,
    code_refs::{self, CodeRefKind, CodeRefs},
};
use owldex_plugin_host::PluginHost;
use owldex_search::Index;

use crate::report::{self, plugin_finding};

#[derive(Clone)]
pub struct Worktree {
    /// メインの worktree は空。
    pub name: String,
    pub root: PathBuf,
    pub ws: Arc<Workspace>,
    pub code: Arc<CodeRefs>,
    /// git が無視していないファイル。`root` の直下からのパス。
    pub files: Arc<BTreeSet<String>>,
    pub index: Arc<Index>,
    /// この worktree の `docs/owldex.toml` が宣言するプラグイン。読み込めなければ `None`。
    pub host: Option<Arc<PluginHost>>,
    /// プラグインを読み込めなかったときの説明。
    pub host_error: Option<String>,
    /// 本体の検査が知る、プラグインの規則と置き場。
    pub registry: Registry,
    core: Arc<Vec<Finding>>,
    /// 呼んだプラグインごとの問題。
    plugins: Arc<BTreeMap<String, Vec<Finding>>>,
    /// 呼んだプラグインごとの、前回の検査で読んだファイル。これが変われば、見る範囲の外でも検査を呼ぶ。
    reads: Arc<BTreeMap<String, BTreeSet<String>>>,
    /// プラグインの検査を続けられなかったときの説明。
    plugin_error: Option<String>,
}

impl Worktree {
    /// worktree を読み、その worktree が宣言するプラグインを読み込んで検査する。
    pub fn load(name: String, root: PathBuf) -> Self {
        let files = code_refs::tracked_files(&root).unwrap_or_default();
        let ws = Workspace::load(&root).unwrap_or_else(|_| Workspace {
            root: root.clone(),
            ..Default::default()
        });
        let code = CodeRefs::scan_files(
            &root,
            files.iter().filter(|p| !in_docs(p)).map(String::as_str),
        );
        let mut index = Index::build(&ws);
        index.set_code_refs(&code);
        let mut this = Self {
            name,
            root,
            ws: Arc::new(ws),
            code: Arc::new(code),
            files: Arc::new(files),
            index: Arc::new(index),
            host: None,
            host_error: None,
            registry: Registry::default(),
            core: Arc::new(vec![]),
            plugins: Arc::new(BTreeMap::new()),
            reads: Arc::new(BTreeMap::new()),
            plugin_error: None,
        };
        this.reload_plugins();
        this
    }

    /// この worktree の `docs/owldex.toml` が宣言するプラグインを読み直し、すべて検査し直す。
    /// 宣言と wasm の中身がほかの worktree と同じなら、読み込んだプラグインを共有する。
    /// 導入していない worktree ではプラグインを読まない。導入と取り外しの間は、終わるまで待つ。
    // owldex-impl: plugin-host.per-worktree
    pub fn reload_plugins(&mut self) {
        let loaded = match crate::detach::installed_lock(&self.root) {
            Ok(Some(_lock)) => Some(shared_host(&self.root).map_err(|e| e.to_string())),
            Ok(None) => None,
            Err(e) => Some(Err(e.to_string())),
        };
        match loaded {
            Some(Ok(host)) => {
                self.registry = report::registry(&host);
                self.host = Some(host);
                self.host_error = None;
            }
            Some(Err(e)) => {
                self.registry = Registry::default();
                self.host = None;
                self.host_error = Some(e);
            }
            None => {
                self.registry = Registry::default();
                self.host = None;
                self.host_error = None;
            }
        }
        self.recheck(None);
    }

    /// 本体と、呼んだプラグインの問題をすべて。
    pub fn findings(&self) -> Vec<Finding> {
        let mut all: Vec<Finding> = self
            .core
            .iter()
            .chain(self.plugins.values().flatten())
            .cloned()
            .collect();
        all.sort();
        all.dedup();
        all
    }

    pub fn plugin_error(&self) -> Option<&str> {
        self.plugin_error.as_deref()
    }

    /// 本体の問題。
    pub fn core_findings(&self) -> &[Finding] {
        &self.core
    }

    /// `changed`（`root` の直下からのパス。git が無視するものは含めない）を読み直すか消し、
    /// 文書モデル全体を検査し直す。プラグインの検査は、見る範囲に `changed` がかかるものだけを呼ぶ。
    /// 呼んだプラグインの名前と問題を返す。
    pub fn apply(&mut self, changed: &[String]) -> Vec<(String, Vec<Finding>)> {
        // 消えたファイルと、テストのコメントがなくなったファイルは、見る範囲にかかったかを
        // 今のファイルからは決められないので、そのときはすべてのプラグインを呼ぶ。
        let old_tests: BTreeSet<String> = self.code.test_files().map(str::to_string).collect();
        let mut all_plugins = changed.iter().any(|p| {
            !self.root.join(p).exists()
                && (self.files.contains(p)
                    || self.files.iter().any(|f| f.starts_with(&format!("{p}/"))))
        });
        for p in changed {
            if self.root.join(p).is_file() {
                if !self.files.contains(p) {
                    Arc::make_mut(&mut self.files).insert(p.clone());
                }
            } else {
                // ディレクトリが消えたなら、その中のファイルも消えた。
                let prefix = format!("{p}/");
                if self.files.contains(p)
                    || self
                        .files
                        .range(prefix.clone()..)
                        .next()
                        .is_some_and(|f| f.starts_with(&prefix))
                {
                    let files = Arc::make_mut(&mut self.files);
                    files.remove(p);
                    files.retain(|f| !f.starts_with(&prefix));
                }
            }
        }

        let docs: Vec<String> = changed.iter().filter(|p| in_docs(p)).cloned().collect();
        if !docs.is_empty() {
            let ws = Arc::make_mut(&mut self.ws);
            match ws.refresh(&docs) {
                Ok(paths) => {
                    for p in paths {
                        match ws.document(&p) {
                            Some(doc) => Arc::make_mut(&mut self.index).update_document(doc),
                            None => Arc::make_mut(&mut self.index).remove_document(&p),
                        }
                    }
                }
                Err(_) => {
                    // 読んでいる間にファイルが消えたなど。すべて読み直す。
                    *ws = Workspace::load(&self.root).unwrap_or_else(|_| Workspace {
                        root: self.root.clone(),
                        ..Default::default()
                    });
                    let mut index = Index::build(ws);
                    index.set_code_refs(&self.code);
                    self.index = Arc::new(index);
                }
            }
        }

        let code_changed: Vec<&String> = changed.iter().filter(|p| !in_docs(p)).collect();
        if !code_changed.is_empty() {
            let code = Arc::make_mut(&mut self.code);
            let mut gone = vec![];
            for p in code_changed {
                if self.root.join(p).is_dir() {
                    continue;
                }
                code.rescan(&self.root, p);
                Arc::make_mut(&mut self.index).update_code_file(p, code.file(p));
                if !self.root.join(p).exists() {
                    gone.push(format!("{p}/"));
                }
            }
            // 消えたディレクトリの中のファイルの分を除く。
            if !gone.is_empty() {
                let stale: Vec<String> = code
                    .iter()
                    .map(|r| r.path.clone())
                    .filter(|f| gone.iter().any(|g| f.starts_with(g.as_str())))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                for f in stale {
                    code.rescan(&self.root, &f);
                    Arc::make_mut(&mut self.index).update_code_file(&f, &[]);
                }
            }
        }

        all_plugins |= old_tests.iter().any(|t| {
            self.code
                .file(t)
                .iter()
                .all(|r| r.kind != CodeRefKind::Test)
        });
        self.recheck((!all_plugins).then_some(changed))
    }

    /// 本体の検査をし直し、プラグインの検査を呼ぶ。`changed` がなければ、すべてのプラグインを呼ぶ。
    pub fn recheck(&mut self, changed: Option<&[String]>) -> Vec<(String, Vec<Finding>)> {
        self.core = Arc::new(owldex_check::check(&self.ws, &self.code, &self.registry));
        let Some(host) = self.host.clone() else {
            Arc::make_mut(&mut self.plugins).clear();
            return vec![];
        };
        let all = changed.is_none();
        match host.check_each(
            &self.root,
            self.files.as_ref().clone(),
            self.ws.clone(),
            self.code.clone(),
            changed,
            &self.reads,
        ) {
            Ok(ran) => {
                self.plugin_error = None;
                if all {
                    Arc::make_mut(&mut self.plugins).clear();
                    Arc::make_mut(&mut self.reads).clear();
                }
                let ran: Vec<(String, Vec<Finding>)> = ran
                    .into_iter()
                    .map(|c| {
                        Arc::make_mut(&mut self.reads).insert(c.name.clone(), c.reads);
                        (c.name, c.findings.into_iter().map(plugin_finding).collect())
                    })
                    .collect();
                for (name, findings) in &ran {
                    Arc::make_mut(&mut self.plugins).insert(name.clone(), findings.clone());
                }
                ran
            }
            Err(e) => {
                self.plugin_error = Some(e.to_string());
                vec![]
            }
        }
    }
}

/// `root` の宣言するプラグイン。宣言と wasm の中身が同じものを読み込んだ worktree があれば、それを共有する。
/// プラグインは worktree ごとに 200 MB を超えるメモリを使うことがあるので、同じものを並べて持たない。
fn shared_host(root: &Path) -> Result<Arc<PluginHost>, owldex_plugin_host::Error> {
    type Hosts = Mutex<HashMap<Vec<(String, u64)>, Weak<PluginHost>>>;
    static HOSTS: OnceLock<Hosts> = OnceLock::new();
    let Ok(identity) = PluginHost::identity(root) else {
        // 読めない宣言は共有せず、読み込みの誤りを返す。
        return PluginHost::load(root).map(Arc::new);
    };
    let hosts = HOSTS.get_or_init(Mutex::default);
    if let Some(host) = hosts
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&identity)
        .and_then(Weak::upgrade)
    {
        return Ok(host);
    }
    let host = Arc::new(PluginHost::load(root)?);
    let mut hosts = hosts.lock().unwrap_or_else(|e| e.into_inner());
    hosts.retain(|_, h| h.strong_count() > 0);
    hosts.insert(identity, Arc::downgrade(&host));
    Ok(host)
}

pub fn in_docs(path: &str) -> bool {
    path == "docs" || path.starts_with("docs/")
}
