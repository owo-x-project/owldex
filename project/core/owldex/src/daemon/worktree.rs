//! 常駐プロセスが worktree ごとに持つもの: 文書モデル、コードからの参照、検索の索引、検査の結果。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

use owldex_check::{Finding, Registry};
use owldex_model::{
    Workspace,
    code_refs::{self, CodeRefKind, CodeRefs},
};
use owldex_plugin_host::PluginHost;
use owldex_search::Index;

use crate::report::plugin_finding;

pub struct Worktree {
    /// メインの worktree は空。
    pub name: String,
    pub root: PathBuf,
    pub ws: Arc<Workspace>,
    pub code: Arc<CodeRefs>,
    /// git が無視していないファイル。`root` の直下からのパス。
    pub files: BTreeSet<String>,
    pub index: Index,
    core: Vec<Finding>,
    /// 呼んだプラグインごとの問題。
    plugins: BTreeMap<String, Vec<Finding>>,
    /// 呼んだプラグインごとの、前回の検査で読んだファイル。これが変われば、見る範囲の外でも検査を呼ぶ。
    reads: BTreeMap<String, BTreeSet<String>>,
    /// プラグインの検査を続けられなかったときの説明。
    plugin_error: Option<String>,
}

impl Worktree {
    /// worktree を読み、検査する。
    pub fn load(
        name: String,
        root: PathBuf,
        host: Option<&PluginHost>,
        registry: &Registry,
    ) -> Self {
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
            files,
            index,
            core: vec![],
            plugins: BTreeMap::new(),
            reads: BTreeMap::new(),
            plugin_error: None,
        };
        this.recheck(host, registry, None);
        this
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
    pub fn apply(
        &mut self,
        changed: &[String],
        host: Option<&PluginHost>,
        registry: &Registry,
    ) -> Vec<(String, Vec<Finding>)> {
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
                self.files.insert(p.clone());
            } else {
                self.files.remove(p);
                // ディレクトリが消えたなら、その中のファイルも消えた。
                let prefix = format!("{p}/");
                self.files.retain(|f| !f.starts_with(&prefix));
            }
        }

        let docs: Vec<String> = changed.iter().filter(|p| in_docs(p)).cloned().collect();
        if !docs.is_empty() {
            let ws = Arc::make_mut(&mut self.ws);
            match ws.refresh(&docs) {
                Ok(paths) => {
                    for p in paths {
                        match ws.document(&p) {
                            Some(doc) => self.index.update_document(doc),
                            None => self.index.remove_document(&p),
                        }
                    }
                }
                Err(_) => {
                    // 読んでいる間にファイルが消えたなど。すべて読み直す。
                    *ws = Workspace::load(&self.root).unwrap_or_else(|_| Workspace {
                        root: self.root.clone(),
                        ..Default::default()
                    });
                    self.index = Index::build(ws);
                    self.index.set_code_refs(&self.code);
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
                self.index.update_code_file(p, code.file(p));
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
                    self.index.update_code_file(&f, &[]);
                }
            }
        }

        all_plugins |= old_tests.iter().any(|t| {
            self.code
                .file(t)
                .iter()
                .all(|r| r.kind != CodeRefKind::Test)
        });
        self.recheck(host, registry, (!all_plugins).then_some(changed))
    }

    /// 本体の検査をし直し、プラグインの検査を呼ぶ。`changed` がなければ、すべてのプラグインを呼ぶ。
    pub fn recheck(
        &mut self,
        host: Option<&PluginHost>,
        registry: &Registry,
        changed: Option<&[String]>,
    ) -> Vec<(String, Vec<Finding>)> {
        self.core = owldex_check::check(&self.ws, &self.code, registry);
        let Some(host) = host else {
            self.plugins.clear();
            return vec![];
        };
        let all = changed.is_none();
        match host.check_each(
            &self.root,
            self.files.clone(),
            self.ws.clone(),
            self.code.clone(),
            changed,
            &self.reads,
        ) {
            Ok(ran) => {
                self.plugin_error = None;
                if all {
                    self.plugins.clear();
                    self.reads.clear();
                }
                let ran: Vec<(String, Vec<Finding>)> = ran
                    .into_iter()
                    .map(|c| {
                        self.reads.insert(c.name.clone(), c.reads);
                        (c.name, c.findings.into_iter().map(plugin_finding).collect())
                    })
                    .collect();
                for (name, findings) in &ran {
                    self.plugins.insert(name.clone(), findings.clone());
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

pub fn in_docs(path: &str) -> bool {
    path == "docs" || path.starts_with("docs/")
}
