//! wasm プラグインを読み込み、呼ぶ。wasmtime はこの crate の中に閉じ込める。

mod cache;
mod declaration;
mod fetch;
mod host;
mod manifest;
pub mod table;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use owldex_model::{
    Workspace,
    code_refs::{self, CodeRefs},
};
use wasmtime::{
    Engine, Store,
    component::{Component, HasSelf, Linker},
};

pub use cache::{cache_file, plugin_dir};
pub use declaration::{
    Declaration, OFFICIAL_PLUGINS, Source, parse as parse_declarations, read_declarations,
};

static RELEASE_VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// 配布の版。実行ファイルの版とは独立し、起動スクリプトと MCP の宣言が渡す。
pub fn release_version() -> &'static str {
    RELEASE_VERSION.get_or_init(|| {
        let value = std::env::var("OWLDEX_RELEASE_VERSION").unwrap_or_default();
        if valid_release_version(&value) {
            value
        } else {
            env!("CARGO_PKG_VERSION").to_string()
        }
    })
}

/// `url` から本文を取得する。プラグインの取得と同じく、プロキシの環境変数と OS の証明書ストアを使う。
/// 誤りは原因の説明。MCP サーバーが自分の実行ファイルを取得するときに使う。
pub fn download(url: &str, timeout: std::time::Duration) -> Result<Vec<u8>, String> {
    fetch::fetch(url, timeout)
}

/// 環境変数の配布の版を使わず、`version` をこのプロセスの配布の版にする。版を読む前に呼ぶ。
/// MCP サーバーが宣言の版の実行ファイルを用意できず、置いてある版のまま動くときに使う。
pub fn use_release_version(version: &str) {
    if valid_release_version(version) {
        let _ = RELEASE_VERSION.set(version.to_string());
    }
}

/// 配布の版の形（`0.4.2` のような 3 つの数）か。
pub fn valid_release_version(value: &str) -> bool {
    let parts: Vec<_> = value.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
                && p.parse::<u64>().is_ok()
        })
}

#[cfg(test)]
#[test]
fn 配布の版は三つの数からなる() {
    assert!(valid_release_version("0.2.1"));
    for bad in ["", "../0.2.1", "v0.2.1", "0.2", "0.02.1", "0.2.1/"] {
        assert!(!valid_release_version(bad));
    }
}
pub use host::{Opened, Others};
pub use manifest::{
    AttachedForm, CheckScope, Command, ExportFormat, Guide, Instructions, Manifest, Named, Page,
    Read, Ui, guide_uri, index_line, read_line,
};

/// プラグインの表示を置く位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderTarget {
    /// 正本の中で付随ファイルを指す `image::`。
    AttachedImage(PlacedCall),
    /// 正本の中のブロックのマクロ。
    BlockMacro(PlacedCall),
    /// 文書の横。正本の文書のパス。
    BesideDocument(String),
    /// プラグインのページ。
    Page {
        /// `manifest` の `page` の名前。
        name: String,
        /// UI で差分を表示している間の、比べる相手の worktree の名前（メインの worktree は `main`）。
        against: Option<String>,
    },
    /// 付随ファイルそのものの表示。付随ファイルのパス。
    AttachedFileView(String),
}

/// 正本の中の `image::` とブロックのマクロの呼び出し。パスは worktree の直下から。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedCall {
    /// 呼び出しを書いた文書のパス。
    pub document: String,
    /// 呼び出しの最初と最後の位置（行と桁は 1 から）。
    pub start: (u32, u32),
    pub end: (u32, u32),
    /// ブロックのマクロの名前。`image::` では空。
    pub name: String,
    /// `image::` では付随ファイルのパス、ブロックのマクロでは書かれたままの対象。
    pub target: String,
    pub attributes: Vec<(String, String)>,
}

pub use table::Table;

/// プラグインが返した表示。
#[derive(Clone, Debug, PartialEq)]
pub enum Fragment {
    /// HTML か SVG の文字列。
    Markup(String),
    /// 標準の部品の表。
    Table(Table),
    /// 標準の部品の図。SVG の文字列。
    Diagram(String),
    /// 独自の部品のタグの名前と JSON のデータ。
    Custom { name: String, data: String },
}

pub(crate) mod bindings {
    wasmtime::component::bindgen!({
        path: "../../plugins/wit",
        inline: "
            package owldex:host;

            /// 本体が読み込みに使う world。check などの任意のインターフェースは、
            /// 実装しているかを調べてから個別に呼ぶ。
            world plugin {
                include owldex:plugin/base@0.1.0;
                export owldex:plugin/check@0.1.0;
                export owldex:plugin/exporter@0.1.0;
                export owldex:plugin/command@0.1.0;
                export owldex:plugin/render@0.1.0;
            }
        ",
        world: "owldex:host/plugin",
        with: {
            "owldex:plugin/host.document": crate::host::DocumentRep,
            "owldex:plugin/host.block": crate::host::BlockRep,
            "owldex:plugin/host.worktree": crate::host::WorktreeRep,
        },
    });
}

use bindings::exports::owldex::plugin::{
    check as wit_check, command as wit_command, exporter as wit_exporter, render as wit_render,
};

/// 本体が受け付ける WIT のパッケージの版。
pub const WIT_VERSION: &str = "0.1.0";

/// プラグインを読み込めない、呼べないときの誤り。検査で見つけた問題は含めない。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path} を読めない: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path} の書き方が違う: {message}")]
    Declaration { path: PathBuf, message: String },
    #[error("プラグイン `{name}`: {message}")]
    Plugin { name: String, message: String },
    #[error("{0}")]
    Format(String),
}

impl Error {
    pub(crate) fn plugin(name: &str, message: impl std::fmt::Display) -> Self {
        Error::Plugin {
            name: name.to_string(),
            message: message.to_string(),
        }
    }

    pub(crate) fn io(path: &Path, source: std::io::Error) -> Self {
        Error::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// 1 つのプラグインの検査の結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginCheck {
    pub name: String,
    pub findings: Vec<PluginFinding>,
    /// 検査の間にプラグインが `read-file` と `read-text` で読もうとしたファイル（worktree の直下からのパス）。
    /// 次に `check_each` を呼ぶときに `reads` として渡すと、見る範囲の外でも、これが変わればそのプラグインを呼ぶ
    pub reads: BTreeSet<String>,
}

/// プラグインの検査で見つけた問題。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginFinding {
    /// worktree の直下からのパス
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub error: bool,
    /// `<プラグインの名前>/<規則>`
    pub rule: String,
    pub message: String,
}

/// 読み込んだプラグイン。
pub struct Plugin {
    pub manifest: Manifest,
    component: Component,
}

/// 宣言されたプラグインを読み込んだもの。
pub struct PluginHost {
    engine: Engine,
    linker: Arc<Linker<host::State>>,
    plugins: Arc<Vec<Plugin>>,
}

/// プラグインから、ほかのプラグインを起動して呼ぶための口。
#[derive(Clone)]
pub(crate) struct Peers {
    engine: Engine,
    linker: Arc<Linker<host::State>>,
    plugins: Arc<Vec<Plugin>>,
}

impl Peers {
    /// 位置を受け持つプラグイン。`render` を出していなければ `None`。
    fn owner(&self, target: &RenderTarget) -> Option<&Plugin> {
        let plugin = self.plugins.iter().find(|p| match target {
            RenderTarget::AttachedImage(c) => p.manifest.attached_forms.iter().any(|f| {
                let name = c.target.rsplit('/').next().unwrap_or(&c.target);
                name.strip_suffix(&format!(".{}.{}", f.kind, f.extension))
                    .is_some_and(|n| !n.is_empty())
            }),
            RenderTarget::BlockMacro(c) => p.manifest.block_macros.contains(&c.name),
            _ => false,
        })?;
        plugin.manifest.implements("render").then_some(plugin)
    }

    /// 位置を受け持つプラグインを、呼んだプラグインとは別に起動して `render` を呼ぶ。
    /// 呼ばれた側がさらにこの関数を呼んだら誤りを返すよう、`nested` の印を付けて起動する。
    pub(crate) fn render_view(
        &self,
        ctx: &Arc<host::Context>,
        target: &RenderTarget,
    ) -> Result<Option<bindings::owldex::plugin::types::Fragment>, String> {
        let Some(plugin) = self.owner(target) else {
            return Ok(None);
        };
        let mut state = host::State::new(ctx.clone());
        state.nested = true;
        call_render(&self.engine, &self.linker, plugin, state, target).map_err(|e| e.to_string())
    }
}

/// `plugin` の `render` を、`state` を持つ新しい実体で呼ぶ。
fn call_render(
    engine: &Engine,
    linker: &Linker<host::State>,
    plugin: &Plugin,
    state: host::State,
    target: &RenderTarget,
) -> Result<Option<bindings::owldex::plugin::types::Fragment>, Error> {
    let name = plugin.manifest.name.as_str();
    let mut store = Store::new(engine, state);
    let pre = linker
        .instantiate_pre(&plugin.component)
        .map_err(|e| Error::plugin(name, format!("読み込めない: {e}")))?;
    let indices = wit_render::GuestIndices::new(&pre)
        .map_err(|e| Error::plugin(name, format!("`render` を実装していない: {e}")))?;
    let instance = pre
        .instantiate(&mut store)
        .map_err(|e| Error::plugin(name, format!("起動できない: {e}")))?;
    let guest = indices
        .load(&mut store, &instance)
        .map_err(|e| Error::plugin(name, e))?;
    let fragment = guest
        .call_render(&mut store, &wit_target(target))
        .map_err(|e| Error::plugin(name, format!("表示が止まった: {e:#}")))?
        .map_err(|m| Error::plugin(name, format!("表示できない: {m}")))?;
    Ok(fragment)
}

impl Fragment {
    fn from_wit(f: bindings::owldex::plugin::types::Fragment) -> Self {
        use bindings::owldex::plugin::types::Fragment as F;
        match f {
            F::Markup(m) => Fragment::Markup(m),
            F::Table(t) => Fragment::Table(t.into()),
            F::Diagram(svg) => Fragment::Diagram(svg),
            F::Custom(p) => Fragment::Custom {
                name: p.name,
                data: p.data,
            },
        }
    }
}

impl PluginHost {
    /// `root`（`docs/` を持つ worktree の直下）の `docs/owldex.toml` が宣言するプラグインを、
    /// git の共通ディレクトリの `owldex/plugins/` から読み込む。パスの宣言は `root` から読む。
    // owldex-impl: plugin-host.per-worktree
    pub fn load(root: &Path) -> Result<Self, Error> {
        let declarations = read_declarations(root)?;
        Self::load_declared(root, &declarations)
    }

    /// `root` の `docs/owldex.toml` が宣言するプラグインを見分ける値。同じ値の worktree は、
    /// 読み込んだプラグインを共有できる。公式と URL は取得元から、パスは宣言の先の wasm の中身から作る。
    /// 同じプロセスの中だけで比べる値で、ファイルには書かない。
    pub fn identity(root: &Path) -> Result<Vec<(String, u64)>, Error> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        read_declarations(root)?
            .into_iter()
            .map(|decl| {
                let mut h = DefaultHasher::new();
                match &decl.source {
                    Source::Path(p) => {
                        let path = root.join(p);
                        std::fs::read(&path)
                            .map_err(|e| Error::io(&path, e))?
                            .hash(&mut h);
                    }
                    source => format!("{source:?}").hash(&mut h),
                }
                Ok((decl.name, h.finish()))
            })
            .collect()
    }

    /// 現在の入力と準備済みの wasm だけを読み、ファイルへ書き込まない。
    pub fn load_existing(root: &Path) -> Result<Self, Error> {
        let mut host = Self::empty()?;
        let store = cache::Store::new(root);
        let mut plugins = vec![];
        for decl in read_declarations(root)? {
            let (manifest, component) = store.load_existing(&host, &decl)?;
            plugins.push(Plugin {
                manifest,
                component,
            });
        }
        host.plugins = Arc::new(plugins);
        check_conflicts(host.manifests())?;
        Ok(host)
    }

    /// `root` の `docs/owldex.toml` が宣言するプラグインの取得とコンパイルを済ませる。
    /// 1 つが失敗しても残りを続け、誤りをすべて返す。起動時のフックが使う。
    pub fn prepare(root: &Path) -> Vec<Error> {
        Self::prepare_with_manifests(root).1
    }

    /// 起動時の案内に使う、用意できた manifest と誤りを返す。
    pub fn prepare_with_manifests(root: &Path) -> (Vec<Manifest>, Vec<Error>) {
        let declarations = match read_declarations(root) {
            Ok(declarations) => declarations,
            Err(error) => return (vec![], vec![error]),
        };
        Self::prepare_declared(root, &declarations)
    }

    /// 設定を置く前にも、指定された宣言の取得とコンパイルができる。
    pub fn prepare_declared(
        root: &Path,
        declarations: &[Declaration],
    ) -> (Vec<Manifest>, Vec<Error>) {
        let host = match Self::empty() {
            Ok(host) => host,
            Err(error) => return (vec![], vec![error]),
        };
        let store = cache::Store::new(root);
        let mut manifests = vec![];
        let mut errors = vec![];
        for decl in declarations {
            match store.prepare(&host, decl) {
                Ok((manifest, _)) => manifests.push(manifest),
                Err(error) => errors.push(error),
            }
        }
        store.remove_unused();
        (manifests, errors)
    }

    /// 宣言と取得元が合う manifest と、記録を利用できなかったプラグインの名前を返す。
    /// 取得もコンパイルもしない。
    pub fn cached_manifests(root: &Path) -> Result<(Vec<Manifest>, Vec<String>), Error> {
        let declarations = read_declarations(root)?;
        let store = cache::Store::new(root);
        let mut manifests = vec![];
        let mut missing = vec![];
        for decl in &declarations {
            match store.cached_manifest(decl) {
                Some(manifest) => manifests.push(manifest),
                None => missing.push(decl.name.clone()),
            }
        }
        Ok((manifests, missing))
    }

    fn empty() -> Result<Self, Error> {
        let engine = Engine::default();
        let mut linker = Linker::new(&engine);
        host::add_wasi_to_linker(&mut linker)
            .map_err(|e| Error::plugin("(本体)", format!("WASI を結べない: {e}")))?;
        bindings::Plugin::add_to_linker::<_, HasSelf<host::State>>(&mut linker, |s| s)
            .map_err(|e| Error::plugin("(本体)", format!("host を結べない: {e}")))?;
        Ok(Self {
            engine,
            linker: Arc::new(linker),
            plugins: Arc::new(vec![]),
        })
    }

    /// 宣言を指定して読み込む。`root` は宣言を読んだ worktree の直下で、パスの宣言はここから読む。
    pub fn load_declared(root: &Path, declarations: &[Declaration]) -> Result<Self, Error> {
        let mut this = Self::empty()?;
        let store = cache::Store::new(root);
        let mut plugins = vec![];
        for decl in declarations {
            let (manifest, component) = store.prepare(&this, decl)?;
            plugins.push(Plugin {
                manifest,
                component,
            });
        }
        this.plugins = Arc::new(plugins);
        store.remove_unused();
        check_conflicts(this.manifests())?;
        Ok(this)
    }

    /// 用意できているプラグインだけを読み込み、通信しない。取得かコンパイルがまだのプラグインは読み込まず、
    /// その名前を返す。パスの宣言は手元にあるので、要ればここでコンパイルする。常駐プロセスが使う。
    // owldex-impl: plugin-host.runtime-change
    pub fn load_ready(root: &Path) -> Result<(Self, Vec<String>), Error> {
        let declarations = read_declarations(root)?;
        let mut this = Self::empty()?;
        let store = cache::Store::new(root);
        let mut plugins = vec![];
        let mut pending = vec![];
        for decl in &declarations {
            let ready =
                matches!(decl.source, Source::Path(_)) || store.cached_manifest(decl).is_some();
            if !ready {
                pending.push(decl.name.clone());
                continue;
            }
            let (manifest, component) = store.prepare(&this, decl)?;
            plugins.push(Plugin {
                manifest,
                component,
            });
        }
        this.plugins = Arc::new(plugins);
        check_conflicts(this.manifests())?;
        Ok((this, pending))
    }

    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }

    pub fn manifests(&self) -> impl Iterator<Item = &Manifest> {
        self.plugins.iter().map(|p| &p.manifest)
    }

    /// 有効なプラグインの書き出しの形式。プラグインの並びの順。
    pub fn export_formats(&self) -> impl Iterator<Item = &ExportFormat> {
        self.plugins
            .iter()
            .filter(|p| p.manifest.implements("exporter"))
            .flat_map(|p| &p.manifest.export_formats)
    }

    /// wasm を読み込んで、版を確かめ、`manifest` を呼ぶ。
    pub(crate) fn inspect(&self, name: &str, component: &Component) -> Result<Manifest, Error> {
        let interfaces = interfaces(name, component, &self.engine)?;
        let ws = Arc::new(Workspace::default());
        let ctx = host::Context::new(
            PathBuf::new(),
            Arc::new(BTreeSet::new()),
            ws,
            Arc::new(CodeRefs::default()),
            vec![],
            Others::none(),
            None,
        );
        let mut store = Store::new(&self.engine, host::State::new(ctx));
        let pre = self
            .linker
            .instantiate_pre(component)
            .map_err(|e| Error::plugin(name, format!("読み込めない: {e}")))?;
        let indices = bindings::exports::owldex::plugin::manifest::GuestIndices::new(&pre)
            .map_err(|e| Error::plugin(name, format!("`manifest` を実装していない: {e}")))?;
        let instance = pre
            .instantiate(&mut store)
            .map_err(|e| Error::plugin(name, format!("起動できない: {e}")))?;
        let guest = indices
            .load(&mut store, &instance)
            .map_err(|e| Error::plugin(name, e))?;
        let info = guest
            .call_get(&mut store)
            .map_err(|e| Error::plugin(name, format!("`manifest` の `get` が失敗した: {e}")))?;
        let manifest = Manifest::from_wit(info, interfaces);
        if let Some(message) = manifest.instructions_error() {
            return Err(Error::plugin(name, message));
        }
        Ok(manifest)
    }

    /// `root` の worktree について、`check` を実装したプラグインの検査を呼ぶ。
    /// `code` は `root` のコードからの参照。見る範囲にかかるファイルがないプラグインは呼ばない。
    pub fn check(
        &self,
        root: &Path,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
    ) -> Result<Vec<PluginFinding>, Error> {
        self.check_changed(root, ws, code, None)
    }

    /// `check` と同じだが、`changed`（worktree の直下からのパス）を渡したときは、
    /// 見る範囲にそのどれかがかかるプラグインだけを呼び、かかったファイルだけを変わったものとして渡す。
    /// プラグインが返す問題は絞らない。
    pub fn check_changed(
        &self,
        root: &Path,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        changed: Option<&[String]>,
    ) -> Result<Vec<PluginFinding>, Error> {
        if !self.manifests().any(|m| m.implements("check")) {
            return Ok(vec![]);
        }
        let files = tracked(root)?;
        Ok(self
            .check_each(root, files, ws, code, changed, &BTreeMap::new())?
            .into_iter()
            .flat_map(|c| c.findings)
            .collect())
    }

    /// `check_changed` と同じだが、git が無視していないファイルの一覧 `files` を受け取り、
    /// 呼んだプラグインごとに、その名前と問題と読んだファイルを返す。呼ばなかったプラグインは含めない。
    /// `reads` は、プラグインの名前ごとの、前回の検査で読んだファイル。`changed` のどれかがそこにあれば、
    /// 見る範囲の外でも変わったファイルとして渡す（`docs/specs/` の外から取り込んだファイルなど）。
    pub fn check_each(
        &self,
        root: &Path,
        files: BTreeSet<String>,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        changed: Option<&[String]>,
        reads: &BTreeMap<String, BTreeSet<String>>,
    ) -> Result<Vec<PluginCheck>, Error> {
        let ctx = self.context(root, files, ws.clone(), code, Others::none());
        let mut out = vec![];
        for plugin in self.plugins.iter() {
            let name = plugin.manifest.name.as_str();
            if !plugin.manifest.implements("check") {
                continue;
            }
            let mut changed_files = ctx.in_scope(&plugin.manifest);
            if let Some(only) = changed {
                changed_files.retain(|f| only.contains(f));
                if let Some(read) = reads.get(name) {
                    // 消えたファイルは渡さない。消えたときは、呼ぶ側がすべてのプラグインを呼び直す。
                    changed_files.extend(
                        only.iter()
                            .filter(|f| read.contains(*f) && ctx.has_file(f))
                            .cloned(),
                    );
                    changed_files.sort();
                    changed_files.dedup();
                }
            }
            if changed_files.is_empty() {
                continue;
            }
            let (mut store, pre) = self.instance_pre(plugin, &ctx)?;
            let indices = wit_check::GuestIndices::new(&pre)
                .map_err(|e| Error::plugin(name, format!("`check` を実装していない: {e}")))?;
            let instance = pre
                .instantiate(&mut store)
                .map_err(|e| Error::plugin(name, format!("起動できない: {e}")))?;
            let guest = indices
                .load(&mut store, &instance)
                .map_err(|e| Error::plugin(name, e))?;
            let result = guest
                .call_check(&mut store, &changed_files)
                .map_err(|e| Error::plugin(name, format!("検査が止まった: {e}")))?;
            let findings =
                result.map_err(|m| Error::plugin(name, format!("検査を続けられない: {m}")))?;
            let diagram_coverage = name == "diagram"
                && plugin
                    .manifest
                    .rules
                    .iter()
                    .any(|r| r.name == "missing-diagram");
            let mut findings: Vec<_> = findings
                .into_iter()
                .filter(|f| !diagram_coverage || f.rule != "missing-diagram")
                .map(|f| PluginFinding {
                    path: f.path,
                    line: (f.span.start.line as usize).max(1),
                    column: (f.span.start.column as usize).max(1),
                    error: matches!(f.severity, wit_check::Severity::Error),
                    rule: format!("{name}/{}", f.rule),
                    message: f.message,
                })
                .collect();
            if diagram_coverage {
                findings.extend(missing_architecture_diagrams(&ws));
            }
            out.push(PluginCheck {
                name: name.to_string(),
                findings,
                reads: std::mem::take(&mut store.data_mut().reads),
            });
        }
        Ok(out)
    }

    /// 書き出しの形式 `format` を持つプラグインの書き出しを呼び、書き出し先からの相対パスと中身の組を返す。
    /// `target` は書き出す対象の worktree の直下からのパス、`against` は比べる相手の worktree の名前で、
    /// どちらもプラグインに渡すだけで本体は確かめない。ファイルは書かない。
    #[allow(clippy::too_many_arguments)]
    pub fn export(
        &self,
        root: &Path,
        files: BTreeSet<String>,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        others: Others,
        format: &str,
        target: Option<&str>,
        against: Option<&str>,
    ) -> Result<Vec<(String, Vec<u8>)>, Error> {
        let p = self
            .plugins
            .iter()
            .find(|p| {
                p.manifest.implements("exporter")
                    && p.manifest.export_formats.iter().any(|f| f.name == format)
            })
            .ok_or_else(|| {
                let formats: Vec<&str> = self.export_formats().map(|f| f.name.as_str()).collect();
                Error::Format(if formats.is_empty() {
                    format!("書き出しの形式 `{format}` はない。書き出せる形式はない")
                } else {
                    format!(
                        "書き出しの形式 `{format}` はない。書き出せるのは {}",
                        list(&formats)
                    )
                })
            })?;
        let plugin = p.manifest.name.as_str();
        let ctx = self.context(root, files, ws, code, others);
        let (mut store, pre) = self.instance_pre(p, &ctx)?;
        let indices = wit_exporter::GuestIndices::new(&pre)
            .map_err(|e| Error::plugin(plugin, format!("`exporter` を実装していない: {e}")))?;
        let instance = pre
            .instantiate(&mut store)
            .map_err(|e| Error::plugin(plugin, format!("起動できない: {e}")))?;
        let guest = indices
            .load(&mut store, &instance)
            .map_err(|e| Error::plugin(plugin, e))?;
        let result = guest
            .call_build(&mut store, format, target, against)
            .map_err(|e| Error::plugin(plugin, format!("書き出しが止まった: {e}")))?
            .map_err(|m| Error::plugin(plugin, format!("書き出せない: {m}")))?;
        Ok(result.into_iter().map(|f| (f.path, f.data)).collect())
    }

    /// プラグイン `plugin` のコマンド `command` を、引数の JSON `input` で呼び、結果の文字列を返す。
    #[allow(clippy::too_many_arguments)]
    pub fn run_command(
        &self,
        root: &Path,
        files: BTreeSet<String>,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        others: Others,
        plugin: &str,
        command: &str,
        input: &str,
    ) -> Result<Result<String, String>, Error> {
        let p = self.plugin(plugin)?;
        if !p.manifest.commands.iter().any(|c| c.name == command) {
            return Err(Error::plugin(
                plugin,
                format!("コマンド `{command}` を持たない"),
            ));
        }
        let ctx = self.context(root, files, ws, code, others);
        let (mut store, pre) = self.instance_pre(p, &ctx)?;
        let indices = wit_command::GuestIndices::new(&pre)
            .map_err(|e| Error::plugin(plugin, format!("`command` を実装していない: {e}")))?;
        let instance = pre
            .instantiate(&mut store)
            .map_err(|e| Error::plugin(plugin, format!("起動できない: {e}")))?;
        let guest = indices
            .load(&mut store, &instance)
            .map_err(|e| Error::plugin(plugin, e))?;
        guest
            .call_run(&mut store, command, input)
            .map_err(|e| Error::plugin(plugin, format!("コマンドが止まった: {e}")))
    }

    /// プラグイン `plugin` の `render` を、表示を置く位置 `target` で呼ぶ。表示するものがなければ `None`。
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        root: &Path,
        files: BTreeSet<String>,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        others: Others,
        plugin: &str,
        target: &RenderTarget,
    ) -> Result<Option<Fragment>, Error> {
        self.render_shared(root, Arc::new(files), ws, code, others, plugin, target)
    }

    /// UI のスナップショットとファイル集合を共有し、図表ごとの複製を避ける。
    #[allow(clippy::too_many_arguments)]
    pub fn render_shared(
        &self,
        root: &Path,
        files: Arc<BTreeSet<String>>,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        others: Others,
        plugin: &str,
        target: &RenderTarget,
    ) -> Result<Option<Fragment>, Error> {
        let p = self.plugin(plugin)?;
        if !p.manifest.implements("render") {
            return Err(Error::plugin(plugin, "表示を持たない"));
        }
        let ctx = self.context(root, files, ws, code, others);
        call_render(&self.engine, &self.linker, p, host::State::new(ctx), target)
            .map(|f| f.map(Fragment::from_wit))
    }

    /// プラグイン `plugin` の独自の部品の JS と CSS（パスと中身の組）。
    pub fn assets(&self, plugin: &str) -> Result<Vec<(String, Vec<u8>)>, Error> {
        let p = self.plugin(plugin)?;
        let ctx = self.context(
            Path::new(""),
            BTreeSet::<String>::new(),
            Arc::new(Workspace::default()),
            Arc::new(CodeRefs::default()),
            Others::none(),
        );
        let (mut store, pre) = self.instance_pre(p, &ctx)?;
        let indices = bindings::exports::owldex::plugin::manifest::GuestIndices::new(&pre)
            .map_err(|e| Error::plugin(plugin, format!("`manifest` を実装していない: {e}")))?;
        let instance = pre
            .instantiate(&mut store)
            .map_err(|e| Error::plugin(plugin, format!("起動できない: {e}")))?;
        let guest = indices
            .load(&mut store, &instance)
            .map_err(|e| Error::plugin(plugin, e))?;
        let assets = guest
            .call_assets(&mut store)
            .map_err(|e| Error::plugin(plugin, format!("`assets` が失敗した: {e}")))?;
        Ok(assets.into_iter().map(|a| (a.path, a.data)).collect())
    }

    fn plugin(&self, name: &str) -> Result<&Plugin, Error> {
        self.plugins
            .iter()
            .find(|p| p.manifest.name == name)
            .ok_or_else(|| Error::plugin(name, "有効なプラグインにない"))
    }

    fn context(
        &self,
        root: &Path,
        files: impl Into<Arc<BTreeSet<String>>>,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        others: Others,
    ) -> Arc<host::Context> {
        let macros = self
            .manifests()
            .flat_map(|m| m.block_macros.iter().cloned())
            .collect();
        let peers = Peers {
            engine: self.engine.clone(),
            linker: self.linker.clone(),
            plugins: self.plugins.clone(),
        };
        host::Context::new(
            root.to_path_buf(),
            files.into(),
            ws,
            code,
            macros,
            others,
            Some(peers),
        )
    }

    fn instance_pre(
        &self,
        plugin: &Plugin,
        ctx: &Arc<host::Context>,
    ) -> Result<
        (
            Store<host::State>,
            wasmtime::component::InstancePre<host::State>,
        ),
        Error,
    > {
        let store = Store::new(&self.engine, host::State::new(ctx.clone()));
        let pre = self
            .linker
            .instantiate_pre(&plugin.component)
            .map_err(|e| Error::plugin(&plugin.manifest.name, format!("読み込めない: {e}")))?;
        Ok((store, pre))
    }
}

fn wit_target(target: &RenderTarget) -> wit_render::Target {
    use bindings::owldex::plugin::types::{Attribute, Position, Span};
    let span = |c: &PlacedCall| Span {
        start: Position {
            line: c.start.0,
            column: c.start.1,
        },
        end: Position {
            line: c.end.0,
            column: c.end.1,
        },
    };
    let attributes = |c: &PlacedCall| {
        c.attributes
            .iter()
            .map(|(name, value)| Attribute {
                name: name.clone(),
                value: value.clone(),
            })
            .collect()
    };
    match target {
        RenderTarget::AttachedImage(c) => {
            wit_render::Target::AttachedImage(wit_render::ImageCall {
                document: c.document.clone(),
                span: span(c),
                path: c.target.clone(),
                attributes: attributes(c),
            })
        }
        RenderTarget::BlockMacro(c) => wit_render::Target::BlockMacro(wit_render::MacroCall {
            document: c.document.clone(),
            span: span(c),
            name: c.name.clone(),
            target: c.target.clone(),
            attributes: attributes(c),
        }),
        RenderTarget::BesideDocument(p) => wit_render::Target::BesideDocument(p.clone()),
        RenderTarget::Page { name, against } => wit_render::Target::Page(wit_render::PageCall {
            name: name.clone(),
            against: against.clone(),
        }),
        RenderTarget::AttachedFileView(p) => wit_render::Target::AttachedFileView(p.clone()),
    }
}

/// git が無視していないファイル。
/// 旧版の diagram プラグインの提案と同じ種類を、静的な画像も含めて数える。
fn missing_architecture_diagrams(ws: &Workspace) -> Vec<PluginFinding> {
    use owldex_model::{
        ReferenceKind,
        paths::{Target, exists, target_of},
    };

    let mut out = vec![];
    for doc in ws
        .documents
        .iter()
        .filter(|doc| doc.file_name() == "architecture.adoc")
    {
        for (kind, label) in [
            ("context", "システムと外との関係"),
            ("component", "構成要素とその依存関係"),
        ] {
            if kind == "context" && doc.path != "architecture.adoc" {
                continue;
            }
            let has_kind = doc
                .references
                .iter()
                .filter(|r| r.kind == ReferenceKind::Image)
                .any(|r| {
                    let target = target_of(doc, r);
                    match &target {
                        Target::Spec { path, .. } => path.ends_with(&format!(".{kind}.d2")),
                        Target::Outside(path) => {
                            path.starts_with("../shared/")
                                && ["svg", "png"]
                                    .iter()
                                    .any(|ext| path.ends_with(&format!(".{kind}.{ext}")))
                                && exists(ws, &target)
                        }
                        _ => false,
                    }
                });
            if !has_kind {
                out.push(PluginFinding {
                    path: format!("docs/specs/{}", doc.path),
                    line: 1,
                    column: 1,
                    error: false,
                    rule: "diagram/missing-diagram".into(),
                    message: format!(
                        "{label}を示す {kind} の図を、D2 または docs/shared/ の画像から参照する"
                    ),
                });
            }
        }
    }
    out
}

fn tracked(root: &Path) -> Result<BTreeSet<String>, Error> {
    code_refs::tracked_files(root).map_err(|e| match e {
        owldex_model::Error::Io { path, source } => Error::Io { path, source },
    })
}

fn list(items: &[&str]) -> String {
    items
        .iter()
        .map(|i| format!("`{i}`"))
        .collect::<Vec<_>>()
        .join("、")
}

/// コンポーネントが実装する任意のインターフェースを調べ、WIT の版を確かめる。
fn interfaces(name: &str, component: &Component, engine: &Engine) -> Result<Vec<String>, Error> {
    let ty = component.component_type();
    let names: Vec<String> = ty
        .imports(engine)
        .map(|(n, _)| n.to_string())
        .chain(ty.exports(engine).map(|(n, _)| n.to_string()))
        .collect();
    if let Some(message) = version_error(names.iter().map(String::as_str)) {
        return Err(Error::plugin(name, message));
    }
    let mut out = vec![];
    for export in ty.exports(engine).map(|(n, _)| n.to_string()) {
        if let Some(rest) = export.strip_prefix("owldex:plugin/") {
            let iface = rest.split('@').next().unwrap_or(rest);
            if iface != "manifest" {
                out.push(iface.to_string());
            }
        }
    }
    out.sort();
    Ok(out)
}

/// 受け付けない版の `owldex:plugin` を使っていれば、その説明。
fn version_error<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    for n in names {
        if let Some(rest) = n.strip_prefix("owldex:plugin/")
            && let Some((_, version)) = rest.split_once('@')
            && version != WIT_VERSION
        {
            return Some(format!(
                "`owldex:plugin@{version}` 向けに作られている。この owldex（{}）が受け付けるのは `owldex:plugin@{WIT_VERSION}` だけなので、プラグインか owldex を合う版にする",
                env!("CARGO_PKG_VERSION")
            ));
        }
    }
    None
}

/// プラグインどうしがぶつかる宣言を誤りにする。
fn check_conflicts<'a>(manifests: impl Iterator<Item = &'a Manifest>) -> Result<(), Error> {
    let manifests: Vec<&Manifest> = manifests.collect();
    for (i, a) in manifests.iter().enumerate() {
        for b in &manifests[i + 1..] {
            if let Some(m) = a.block_macros.iter().find(|m| b.block_macros.contains(m)) {
                return Err(Error::plugin(
                    &b.name,
                    format!(
                        "ブロックのマクロ `{m}` がプラグイン `{}` とぶつかる",
                        a.name
                    ),
                ));
            }
            if let (Some(x), Some(y)) = (&a.directory, &b.directory)
                && x == y
            {
                return Err(Error::plugin(
                    &b.name,
                    format!(
                        "ディレクトリ `docs/{x}/` がプラグイン `{}` とぶつかる",
                        a.name
                    ),
                ));
            }
            if let Some(f) = a
                .export_formats
                .iter()
                .find(|f| b.export_formats.iter().any(|g| g.name == f.name))
            {
                return Err(Error::plugin(
                    &b.name,
                    format!(
                        "書き出しの形式 `{}` がプラグイン `{}` とぶつかる",
                        f.name, a.name
                    ),
                ));
            }
            if let Some(f) = a
                .attached_forms
                .iter()
                .find(|f| b.attached_forms.contains(f))
            {
                return Err(Error::plugin(
                    &b.name,
                    format!(
                        "付随ファイルの形 `.{}.{}` がプラグイン `{}` とぶつかる",
                        f.kind, f.extension, a.name
                    ),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(name: &str) -> Manifest {
        Manifest {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            directory: None,
            documents: false,
            attached_forms: vec![],
            attributes: vec![],
            check_scope: CheckScope::default(),
            rules: vec![],
            block_macros: vec![],
            export_formats: vec![],
            commands: vec![],
            ui: Ui::default(),
            instructions: None,
            interfaces: vec![],
        }
    }

    #[test]
    fn 受け付けない版の_wit_を誤りにする() {
        assert_eq!(
            version_error(["owldex:plugin/host@0.1.0", "wasi:cli/stdout@0.2.9"].into_iter()),
            None
        );
        let message = version_error(["owldex:plugin/host@0.2.0"].into_iter()).unwrap();
        assert!(message.contains("`owldex:plugin@0.2.0` 向け"), "{message}");
        assert!(message.contains("`owldex:plugin@0.1.0` だけ"), "{message}");
    }

    #[test]
    fn ブロックのマクロとディレクトリと付随ファイルの形がぶつかれば誤りにする() {
        let mut a = manifest("a");
        let mut b = manifest("b");
        assert!(check_conflicts([&a, &b].into_iter()).is_ok());

        a.block_macros = vec!["api-index".to_string()];
        b.block_macros = vec!["api-index".to_string()];
        let e = check_conflicts([&a, &b].into_iter())
            .unwrap_err()
            .to_string();
        assert!(e.contains("ブロックのマクロ `api-index`"), "{e}");

        b.block_macros.clear();
        a.directory = Some("plans".to_string());
        b.directory = Some("plans".to_string());
        assert!(check_conflicts([&a, &b].into_iter()).is_err());

        b.directory = None;
        let form = AttachedForm {
            kind: "flow".to_string(),
            extension: "d2".to_string(),
        };
        a.attached_forms = vec![form.clone()];
        b.attached_forms = vec![form];
        assert!(check_conflicts([&a, &b].into_iter()).is_err());
    }

    // owldex-test: plugin-host.export-destination
    #[test]
    fn 書き出しの形式の名前がぶつかれば誤りにする() {
        let mut a = manifest("a");
        let mut b = manifest("b");
        let format = |name: &str| ExportFormat {
            name: name.to_string(),
            label: String::new(),
            description: String::new(),
            uses_target: false,
            uses_against: false,
        };
        a.export_formats = vec![format("pdf")];
        b.export_formats = vec![format("svg")];
        assert!(check_conflicts([&a, &b].into_iter()).is_ok());
        b.export_formats.push(format("pdf"));
        let e = check_conflicts([&a, &b].into_iter())
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("書き出しの形式 `pdf` がプラグイン `a` とぶつかる"),
            "{e}"
        );
    }
}
