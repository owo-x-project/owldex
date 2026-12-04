//! wasm プラグインを読み込み、呼ぶ。wasmtime はこの crate の中に閉じ込める。

mod cache;
mod declaration;
mod fetch;
mod host;
mod manifest;

use std::{
    collections::BTreeSet,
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

pub use declaration::{Declaration, Source, read_declarations};
pub use manifest::{AttachedForm, CheckScope, Command, Manifest, Named, Page, Ui};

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
            }
        ",
        world: "owldex:host/plugin",
        with: {
            "owldex:plugin/host.document": crate::host::DocumentRep,
            "owldex:plugin/host.block": crate::host::BlockRep,
        },
    });
}

use bindings::exports::owldex::plugin::check as wit_check;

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
    linker: Linker<host::State>,
    plugins: Vec<Plugin>,
}

impl PluginHost {
    /// `root`（`docs/` を持つ worktree の直下）について、メインの worktree の
    /// `docs/owldex.toml` が宣言するプラグインを、メインの worktree の `.owldex/plugins/` から読み込む。
    pub fn load(root: &Path) -> Result<Self, Error> {
        let main = main_worktree(root);
        let declarations = read_declarations(&main)?;
        Self::load_declared(&main, &declarations)
    }

    /// `root` について、メインの worktree の `docs/owldex.toml` が宣言するプラグインの取得とコンパイルを済ませる。
    /// 1 つが失敗しても残りを続け、誤りをすべて返す。起動時のフックが使う。
    pub fn prepare(root: &Path) -> Vec<Error> {
        let main = main_worktree(root);
        let result = read_declarations(&main).and_then(|declarations| {
            let this = Self::empty()?;
            let store = cache::Store::new(&main);
            let mut errors: Vec<Error> = declarations
                .iter()
                .filter_map(|decl| store.prepare(&this, decl).err())
                .collect();
            if let Err(e) = store.remove_undeclared(&declarations) {
                errors.push(e);
            }
            Ok(errors)
        });
        result.unwrap_or_else(|e| vec![e])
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
            linker,
            plugins: vec![],
        })
    }

    /// 宣言を指定して読み込む。`main` はメインの worktree の直下。
    pub fn load_declared(main: &Path, declarations: &[Declaration]) -> Result<Self, Error> {
        let mut this = Self::empty()?;
        let store = cache::Store::new(main);
        for decl in declarations {
            let (manifest, component) = store.prepare(&this, decl)?;
            this.plugins.push(Plugin {
                manifest,
                component,
            });
        }
        store.remove_undeclared(declarations)?;
        check_conflicts(this.manifests())?;
        Ok(this)
    }

    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }

    pub fn manifests(&self) -> impl Iterator<Item = &Manifest> {
        self.plugins.iter().map(|p| &p.manifest)
    }

    /// wasm を読み込んで、版を確かめ、`manifest` を呼ぶ。
    pub(crate) fn inspect(&self, name: &str, component: &Component) -> Result<Manifest, Error> {
        let interfaces = interfaces(name, component, &self.engine)?;
        let ws = Arc::new(Workspace::default());
        let ctx = host::Context::new(
            PathBuf::new(),
            BTreeSet::new(),
            ws,
            Arc::new(CodeRefs::default()),
            vec![],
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
        Ok(Manifest::from_wit(info, interfaces))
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
        let files = code_refs::tracked_files(root).map_err(|e| match e {
            owldex_model::Error::Io { path, source } => Error::Io { path, source },
        })?;
        let macros = self
            .manifests()
            .flat_map(|m| m.block_macros.iter().cloned())
            .collect();
        let ctx = host::Context::new(root.to_path_buf(), files, ws, code, macros);
        let mut out = vec![];
        for plugin in &self.plugins {
            let name = plugin.manifest.name.as_str();
            if !plugin.manifest.implements("check") {
                continue;
            }
            let mut changed_files = ctx.in_scope(&plugin.manifest);
            if let Some(only) = changed {
                changed_files.retain(|f| only.contains(f));
            }
            if changed_files.is_empty() {
                continue;
            }
            let mut store = Store::new(&self.engine, host::State::new(ctx.clone()));
            let pre = self
                .linker
                .instantiate_pre(&plugin.component)
                .map_err(|e| Error::plugin(name, format!("読み込めない: {e}")))?;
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
            out.extend(findings.into_iter().map(|f| PluginFinding {
                path: f.path,
                line: (f.span.start.line as usize).max(1),
                column: (f.span.start.column as usize).max(1),
                error: matches!(f.severity, wit_check::Severity::Error),
                rule: format!("{name}/{}", f.rule),
                message: f.message,
            }));
        }
        Ok(out)
    }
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

/// メインの worktree の直下。`root` が worktree の直下でなければ（git の管理の外か、
/// worktree の中の入れ子のディレクトリなら）、`root` そのものとする。
pub fn main_worktree(root: &Path) -> PathBuf {
    let output = std::process::Command::new("git")
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-common-dir",
        ])
        .current_dir(root)
        .output();
    if let Ok(out) = output
        && out.status.success()
        && let Ok(text) = String::from_utf8(out.stdout)
        && let [top, common] = text.lines().collect::<Vec<_>>()[..]
        && same_dir(root, Path::new(top))
        && let Some(main) = Path::new(common).parent()
        && Path::new(common).file_name().is_some_and(|n| n == ".git")
    {
        return main.to_path_buf();
    }
    root.to_path_buf()
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(name: &str) -> Manifest {
        Manifest {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            directory: None,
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
}
