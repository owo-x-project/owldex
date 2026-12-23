//! プラグインに渡す `host` のインターフェースと、WASI の口。

use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use owldex_model::{
    Pos, ReferenceKind as ModelReferenceKind, Workspace,
    code_refs::{self, CodeRefKind, CodeRefs},
    paths, tree,
    tree::{BlockKind as K, Link as ModelLink},
};
use wasmtime::component::{Linker, Resource, ResourceTable};
use wasmtime_wasi::{
    WasiCtx, WasiCtxView, WasiView,
    cli::{WasiCli, WasiCliView},
    clocks::{WasiClocks, WasiClocksView},
    filesystem::{WasiFilesystem, WasiFilesystemView},
    p2::bindings::sync,
    random::WasiRandom,
};

use crate::{
    Manifest, Peers, PlacedCall, RenderTarget,
    bindings::owldex::plugin::{host, types},
};

/// `document` の resource の中身。
pub struct DocumentRep {
    index: usize,
}

/// `block` の resource の中身。
pub struct BlockRep {
    block: Arc<tree::Block>,
}

/// `worktree` の resource の中身。
pub struct WorktreeRep {
    source: Arc<Source>,
    code: Arc<CodeRefs>,
}

/// ほかの worktree を開いたもの。
pub struct Opened {
    /// worktree の直下。
    pub root: PathBuf,
    pub ws: Arc<Workspace>,
    /// コードからの参照
    pub code: Arc<CodeRefs>,
}

/// 同じリポジトリのほかの worktree を、名前（メインの worktree は `main`）で開く口。
/// 本体の呼び出し元が、自分の知っている worktree に合わせて作る。
#[derive(Clone, Default)]
pub struct Others(Option<Arc<OpenFn>>);

type OpenFn = dyn Fn(&str) -> Option<Opened> + Send + Sync;

impl Others {
    /// ほかの worktree を開けない口。
    pub fn none() -> Self {
        Self(None)
    }

    pub fn new(open: impl Fn(&str) -> Option<Opened> + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(open)))
    }

    fn open(&self, name: &str) -> Option<Opened> {
        self.0.as_ref().and_then(|f| f(name))
    }
}

/// 1 つの worktree の、ファイルと文書モデル。
pub(crate) struct Source {
    root: PathBuf,
    /// git が無視していないファイル。worktree の直下からのパス
    files: Arc<BTreeSet<String>>,
    ws: Arc<Workspace>,
    macros: Vec<String>,
    trees: Mutex<HashMap<usize, Arc<tree::Tree>>>,
}

impl Source {
    fn new(
        root: PathBuf,
        files: Arc<BTreeSet<String>>,
        ws: Arc<Workspace>,
        macros: Vec<String>,
    ) -> Self {
        Self {
            root,
            files,
            ws,
            macros,
            trees: Mutex::new(HashMap::new()),
        }
    }

    fn tree(&self, index: usize) -> Arc<tree::Tree> {
        let mut trees = self.trees.lock().unwrap_or_else(|e| e.into_inner());
        trees
            .entry(index)
            .or_insert_with(|| Arc::new(tree::build(doc_at(&self.ws, index), &self.macros)))
            .clone()
    }

    /// worktree の直下からのパスを正規の形にする。外に出るなら `None`。
    fn normalize(&self, path: &str) -> Option<String> {
        if path.starts_with('/') || path.contains('\\') || path.contains(':') {
            return None;
        }
        paths::normalize("", path).ok()
    }

    fn lookup(&self, path: &str) -> Result<String, host::FileError> {
        let path = self.normalize(path).ok_or(host::FileError::OutOfScope)?;
        if self.files.contains(&path) {
            Ok(path)
        } else if !path.is_empty() && self.root.join(&path).exists() {
            Err(host::FileError::OutOfScope)
        } else {
            Err(host::FileError::NotFound)
        }
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, host::FileError> {
        let path = self.lookup(path)?;
        std::fs::read(self.root.join(path)).map_err(|_| host::FileError::NotFound)
    }

    fn read_text(&self, path: &str) -> Result<String, host::FileError> {
        let bytes = self.read_file(path)?;
        String::from_utf8(bytes).map_err(|_| host::FileError::NotText)
    }

    fn list_files(&self, dir: &str) -> Result<Vec<String>, host::FileError> {
        let dir = self.normalize(dir).ok_or(host::FileError::OutOfScope)?;
        if dir.is_empty() {
            return Ok(self.files.iter().cloned().collect());
        }
        let prefix = format!("{dir}/");
        let found: Vec<String> = self
            .files
            .range(prefix.clone()..)
            .take_while(|f| f.starts_with(&prefix))
            .cloned()
            .collect();
        if found.is_empty() && !self.root.join(&dir).is_dir() {
            return Err(host::FileError::NotFound);
        }
        Ok(found)
    }

    fn requirements(&self) -> Vec<host::Requirement> {
        let mut out = vec![];
        for i in 0..self.ws.documents.len() {
            for r in &self.tree(i).requirements {
                out.push(host::Requirement {
                    id: r.id.clone(),
                    heading: r.heading.clone(),
                    body: r.body.clone(),
                    path: r.path.clone(),
                    span: span(r.start, r.end),
                });
            }
        }
        out
    }

    fn references(&self) -> Vec<host::Reference> {
        let mut out = vec![];
        for doc in &self.ws.documents {
            for r in &doc.references {
                let target = paths::target_of(doc, r);
                let (resolved, anchor) = match &target {
                    paths::Target::SameDocument(a) => (Some(spec_path(&doc.path)), Some(a.clone())),
                    paths::Target::Spec { path, anchor } => (
                        paths::exists(&self.ws, &target).then(|| spec_path(path)),
                        anchor.clone(),
                    ),
                    paths::Target::Outside(p) => {
                        let rel = paths::normalize("docs/specs", p).ok();
                        (rel.filter(|p| self.files.contains(p)), None)
                    }
                    paths::Target::External => (None, None),
                };
                let len = r.target.chars().count().max(1);
                out.push(host::Reference {
                    kind: match r.kind {
                        ModelReferenceKind::Xref | ModelReferenceKind::Link => {
                            host::ReferenceKind::Xref
                        }
                        ModelReferenceKind::Include => host::ReferenceKind::Include,
                        ModelReferenceKind::Image => host::ReferenceKind::Image,
                    },
                    path: spec_path(&doc.path),
                    span: span(r.pos, Pos::new(r.pos.line, r.pos.col + len - 1)),
                    target: r.target.clone(),
                    resolved_path: resolved,
                    anchor,
                });
            }
        }
        out
    }
}

/// 1 回の呼び出しで、すべてのプラグインが共有する worktree の情報。
pub(crate) struct Context {
    current: Source,
    /// コードからの参照
    code: Arc<CodeRefs>,
    others: Others,
    /// ほかのプラグインの表示を呼ぶ口。`manifest` を調べるときはない
    peers: Option<Peers>,
}

impl Context {
    pub fn new(
        root: PathBuf,
        files: Arc<BTreeSet<String>>,
        ws: Arc<Workspace>,
        code: Arc<CodeRefs>,
        macros: Vec<String>,
        others: Others,
        peers: Option<Peers>,
    ) -> Arc<Self> {
        Arc::new(Self {
            current: Source::new(root, files, ws, macros),
            code,
            others,
            peers,
        })
    }

    /// git が無視していないファイルとして今あるか。
    pub fn has_file(&self, path: &str) -> bool {
        self.current.files.contains(path)
    }

    /// プラグインの検査が見る範囲にかかるファイル。テストのコードの範囲では、
    /// `owldex-test:` のコメントがあるファイルとする。
    pub fn in_scope(&self, manifest: &Manifest) -> Vec<String> {
        let scope = manifest.check_scope;
        let own = manifest.directory.as_ref().map(|d| format!("docs/{d}/"));
        let tests: BTreeSet<&str> = if scope.test_code {
            self.code.test_files().collect()
        } else {
            BTreeSet::new()
        };
        self.current
            .files
            .iter()
            .filter(|f| {
                let spec = f.strip_prefix("docs/specs/");
                tests.contains(f.as_str())
                    || (scope.own_directory
                        && own.as_ref().is_some_and(|d| f.starts_with(d.as_str())))
                    || (scope.spec_documents && spec.is_some_and(|s| s.ends_with(".adoc")))
                    || (scope.attached_files
                        && spec.is_some_and(|s| {
                            let name = s.rsplit('/').next().unwrap_or(s);
                            manifest.attached_forms.iter().any(|form| {
                                name.strip_suffix(&format!(".{}.{}", form.kind, form.extension))
                                    .is_some_and(|n| !n.is_empty())
                            })
                        }))
            })
            .cloned()
            .collect()
    }
}

/// プラグインの 1 つの実体が持つ状態。
pub(crate) struct State {
    ctx: Arc<Context>,
    table: ResourceTable,
    wasi: WasiCtx,
    /// `read-file` と `read-text` で読もうとした、今の worktree のファイル（読めなかったものも含む）
    pub reads: BTreeSet<String>,
    /// `render-view` から起動された実体か。そうなら `render-view` を誤りにする
    pub nested: bool,
}

impl State {
    pub fn new(ctx: Arc<Context>) -> Self {
        // 読めるディレクトリも、環境変数も渡さない。標準エラー出力だけ、本体のものにつなぐ。
        let wasi = WasiCtx::builder().inherit_stderr().build();
        Self {
            ctx,
            table: ResourceTable::new(),
            wasi,
            reads: BTreeSet::new(),
            nested: false,
        }
    }
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

struct HasIo;

impl wasmtime::component::HasData for HasIo {
    type Data<'a> = &'a mut ResourceTable;
}

/// WASI のうち、ネットワークを除いた口を結ぶ。ファイルシステムの口は結ぶが、
/// 読めるディレクトリを渡さないので、プラグインは本体を通さずにファイルに触れられない。
pub(crate) fn add_wasi_to_linker(l: &mut Linker<State>) -> wasmtime::Result<()> {
    use wasmtime_wasi::p2::bindings::{cli, clocks, filesystem, random};
    clocks::wall_clock::add_to_linker::<State, WasiClocks>(l, State::clocks)?;
    clocks::monotonic_clock::add_to_linker::<State, WasiClocks>(l, State::clocks)?;
    filesystem::preopens::add_to_linker::<State, WasiFilesystem>(l, State::filesystem)?;
    sync::filesystem::types::add_to_linker::<State, WasiFilesystem>(l, State::filesystem)?;
    random::random::add_to_linker::<State, WasiRandom>(l, |t| t.wasi.random())?;
    random::insecure::add_to_linker::<State, WasiRandom>(l, |t| t.wasi.random())?;
    random::insecure_seed::add_to_linker::<State, WasiRandom>(l, |t| t.wasi.random())?;
    cli::exit::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::environment::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::stdin::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::stdout::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::stderr::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::terminal_input::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::terminal_output::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::terminal_stdin::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::terminal_stdout::add_to_linker::<State, WasiCli>(l, State::cli)?;
    cli::terminal_stderr::add_to_linker::<State, WasiCli>(l, State::cli)?;
    wasmtime_wasi::p2::bindings::io::error::add_to_linker::<State, HasIo>(l, |t| &mut t.table)?;
    sync::io::poll::add_to_linker::<State, HasIo>(l, |t| &mut t.table)?;
    sync::io::streams::add_to_linker::<State, HasIo>(l, |t| &mut t.table)?;
    Ok(())
}

fn position(p: Pos) -> types::Position {
    types::Position {
        line: p.line as u32,
        column: p.col as u32,
    }
}

fn span(start: Pos, end: Pos) -> types::Span {
    types::Span {
        start: position(start),
        end: position(end),
    }
}

/// `docs/specs/` からの相対パスを、worktree の直下からのパスにする。
fn spec_path(path: &str) -> String {
    owldex_model::worktree_path(path)
}

/// 文書の取っ手の番号の文書。正本の文書の後に、置き場の文書を続けて数える。
fn doc_at(ws: &Workspace, index: usize) -> &owldex_model::Document {
    match ws.documents.get(index) {
        Some(d) => d,
        None => ws
            .place_documents()
            .nth(index - ws.documents.len())
            .expect("渡した文書の番号"),
    }
}

fn runs(runs: &[tree::InlineRun]) -> Vec<host::InlineRun> {
    runs.iter()
        .map(|r| {
            let mut style = host::InlineStyle::empty();
            for (on, flag) in [
                (r.style.strong, host::InlineStyle::STRONG),
                (r.style.emphasis, host::InlineStyle::EMPHASIS),
                (r.style.code, host::InlineStyle::CODE),
                (r.style.mark, host::InlineStyle::MARK),
                (r.style.superscript, host::InlineStyle::SUPERSCRIPT),
                (r.style.subscript, host::InlineStyle::SUBSCRIPT),
            ] {
                if on {
                    style |= flag;
                }
            }
            host::InlineRun {
                text: r.text.clone(),
                style,
                link: r.link.as_ref().map(|l| match l {
                    ModelLink::Url(u) => host::Link::Url(u.clone()),
                    ModelLink::Xref(p, a) => host::Link::Xref((p.clone(), a.clone())),
                }),
            }
        })
        .collect()
}

fn attributes(attrs: &[(String, String)]) -> Vec<types::Attribute> {
    attrs
        .iter()
        .map(|(name, value)| types::Attribute {
            name: name.clone(),
            value: value.clone(),
        })
        .collect()
}

impl State {
    fn new_document(&mut self, index: usize) -> Resource<DocumentRep> {
        self.table
            .push(DocumentRep { index })
            .expect("resource の表があふれた")
    }

    fn new_block(&mut self, block: Arc<tree::Block>) -> Resource<BlockRep> {
        self.table
            .push(BlockRep { block })
            .expect("resource の表があふれた")
    }

    fn document(&self, r: &Resource<DocumentRep>) -> &owldex_model::Document {
        let rep = self.table.get(r).expect("渡した document の取っ手");
        doc_at(&self.ctx.current.ws, rep.index)
    }

    fn worktree(&self, r: &Resource<WorktreeRep>) -> Arc<Source> {
        self.table
            .get(r)
            .expect("渡した worktree の取っ手")
            .source
            .clone()
    }

    fn block(&self, r: &Resource<BlockRep>) -> Arc<tree::Block> {
        self.table
            .get(r)
            .expect("渡した block の取っ手")
            .block
            .clone()
    }
}

/// コードからの参照のうち、`kind` のコメント。パスの順、ファイルの中は行の順。
fn code_references(code: &CodeRefs, kind: CodeRefKind) -> Vec<host::CodeReference> {
    code.iter()
        .filter(|r| r.kind == kind)
        .map(|r| host::CodeReference {
            path: r.path.clone(),
            position: position(r.pos),
            id: r.id.clone(),
        })
        .collect()
}

impl State {
    fn record_read(&mut self, path: &str) {
        if let Some(p) = self.ctx.current.normalize(path).filter(|p| !p.is_empty()) {
            self.reads.insert(p);
        }
    }
}

impl types::Host for State {}

impl host::Host for State {
    fn read_file(&mut self, path: String) -> Result<Vec<u8>, host::FileError> {
        self.record_read(&path);
        self.ctx.current.read_file(&path)
    }

    fn read_text(&mut self, path: String) -> Result<String, host::FileError> {
        self.record_read(&path);
        self.ctx.current.read_text(&path)
    }

    fn list_files(&mut self, dir: String) -> Result<Vec<String>, host::FileError> {
        self.ctx.current.list_files(&dir)
    }

    fn nodes(&mut self) -> Vec<host::Node> {
        self.ctx
            .current
            .ws
            .nodes
            .iter()
            .map(|n| host::Node {
                path: spec_path(&n.path),
                files: n.files.iter().map(|f| spec_path(&n.file_path(f))).collect(),
                children: n
                    .children
                    .iter()
                    .map(|c| spec_path(&owldex_model::join(&n.path, c)))
                    .collect(),
            })
            .collect()
    }

    fn requirements(&mut self) -> Vec<host::Requirement> {
        self.ctx.current.requirements()
    }

    fn references(&mut self) -> Vec<host::Reference> {
        self.ctx.current.references()
    }

    fn open_worktree(&mut self, name: String) -> Option<Resource<WorktreeRep>> {
        let opened = self.ctx.others.open(&name)?;
        let files = code_refs::tracked_files(&opened.root).ok()?;
        let source = Source::new(
            opened.root,
            Arc::new(files),
            opened.ws,
            self.ctx.current.macros.clone(),
        );
        Some(
            self.table
                .push(WorktreeRep {
                    source: Arc::new(source),
                    code: opened.code,
                })
                .expect("resource の表があふれた"),
        )
    }

    fn test_references(&mut self) -> Vec<host::CodeReference> {
        code_references(&self.ctx.code, CodeRefKind::Test)
    }

    fn impl_references(&mut self) -> Vec<host::CodeReference> {
        code_references(&self.ctx.code, CodeRefKind::Impl)
    }

    // owldex-impl: plugin-host.plugin-views
    fn render_view(&mut self, target: host::ViewTarget) -> Result<Option<types::Fragment>, String> {
        if self.nested {
            return Err(
                "ほかのプラグインの表示の中から、さらにほかのプラグインの表示は呼べない"
                    .to_string(),
            );
        }
        let Some(peers) = self.ctx.peers.clone() else {
            return Ok(None);
        };
        let placed = |document: String,
                      span: types::Span,
                      name: String,
                      target: String,
                      attributes: Vec<types::Attribute>| PlacedCall {
            document,
            start: (span.start.line, span.start.column),
            end: (span.end.line, span.end.column),
            name,
            target,
            attributes: attributes.into_iter().map(|a| (a.name, a.value)).collect(),
        };
        let target = match target {
            host::ViewTarget::AttachedImage(c) => RenderTarget::AttachedImage(placed(
                c.document,
                c.span,
                String::new(),
                c.path,
                c.attributes,
            )),
            host::ViewTarget::BlockMacro(c) => {
                RenderTarget::BlockMacro(placed(c.document, c.span, c.name, c.target, c.attributes))
            }
        };
        peers.render_view(&self.ctx, &target)
    }

    fn table_markdown(&mut self, table: types::Table) -> String {
        crate::table::markdown(&table.into())
    }

    fn documents(&mut self) -> Vec<Resource<DocumentRep>> {
        (0..self.ctx.current.ws.documents.len())
            .map(|i| self.new_document(i))
            .collect()
    }

    fn find_document(&mut self, path: String) -> Option<Resource<DocumentRep>> {
        let rel = self.ctx.current.normalize(&path)?;
        let ws = &self.ctx.current.ws;
        let index = if let Some(rel) = rel.strip_prefix("docs/specs/") {
            ws.documents
                .binary_search_by(|d| d.path.as_str().cmp(rel))
                .ok()?
        } else {
            // 置き場の文書。`docs/<置き場>/…` を `../<置き場>/…` にして探す。
            let doc_path = format!("../{}", rel.strip_prefix("docs/")?);
            ws.documents.len() + ws.place_documents().position(|d| d.path == doc_path)?
        };
        Some(self.new_document(index))
    }
}

impl host::HostDocument for State {
    fn path(&mut self, r: Resource<DocumentRep>) -> String {
        spec_path(&self.document(&r).path)
    }

    fn title(&mut self, r: Resource<DocumentRep>) -> Option<String> {
        self.document(&r).title.as_ref().map(|(t, _)| t.clone())
    }

    fn attributes(&mut self, r: Resource<DocumentRep>) -> Vec<types::Attribute> {
        self.document(&r)
            .attributes
            .iter()
            .filter(|a| !a.in_body)
            .map(|a| types::Attribute {
                name: a.name.clone(),
                value: a.value.clone(),
            })
            .collect()
    }

    fn source(&mut self, r: Resource<DocumentRep>) -> String {
        self.document(&r).source.clone()
    }

    fn blocks(&mut self, r: Resource<DocumentRep>) -> Vec<Resource<BlockRep>> {
        let index = self.table.get(&r).expect("渡した document の取っ手").index;
        let tree = self.ctx.current.tree(index);
        tree.blocks
            .iter()
            .map(|b| self.new_block(Arc::new(b.clone())))
            .collect()
    }

    fn drop(&mut self, r: Resource<DocumentRep>) -> wasmtime::Result<()> {
        self.table.delete(r)?;
        Ok(())
    }
}

impl host::HostWorktree for State {
    fn read_text(
        &mut self,
        r: Resource<WorktreeRep>,
        path: String,
    ) -> Result<String, host::FileError> {
        self.worktree(&r).read_text(&path)
    }

    fn list_files(
        &mut self,
        r: Resource<WorktreeRep>,
        dir: String,
    ) -> Result<Vec<String>, host::FileError> {
        self.worktree(&r).list_files(&dir)
    }

    fn requirements(&mut self, r: Resource<WorktreeRep>) -> Vec<host::Requirement> {
        self.worktree(&r).requirements()
    }

    fn references(&mut self, r: Resource<WorktreeRep>) -> Vec<host::Reference> {
        self.worktree(&r).references()
    }

    fn impl_references(&mut self, r: Resource<WorktreeRep>) -> Vec<host::CodeReference> {
        let code = self
            .table
            .get(&r)
            .expect("渡した worktree の取っ手")
            .code
            .clone();
        code_references(&code, CodeRefKind::Impl)
    }

    fn drop(&mut self, r: Resource<WorktreeRep>) -> wasmtime::Result<()> {
        self.table.delete(r)?;
        Ok(())
    }
}

impl host::HostBlock for State {
    fn kind(&mut self, r: Resource<BlockRep>) -> host::BlockKind {
        match self.block(&r).kind {
            K::Section => host::BlockKind::Section,
            K::Paragraph => host::BlockKind::Paragraph,
            K::UnorderedList => host::BlockKind::UnorderedList,
            K::OrderedList => host::BlockKind::OrderedList,
            K::DescriptionList => host::BlockKind::DescriptionList,
            K::ListItem => host::BlockKind::ListItem,
            K::DescriptionItem => host::BlockKind::DescriptionItem,
            K::Listing => host::BlockKind::Listing,
            K::Literal => host::BlockKind::Literal,
            K::Table => host::BlockKind::Table,
            K::TableRow => host::BlockKind::TableRow,
            K::TableCell => host::BlockKind::TableCell,
            K::Image => host::BlockKind::Image,
            K::Admonition => host::BlockKind::Admonition,
            K::Quote => host::BlockKind::Quote,
            K::Example => host::BlockKind::Example,
            K::Sidebar => host::BlockKind::Sidebar,
            K::Open => host::BlockKind::Open,
            K::ThematicBreak => host::BlockKind::ThematicBreak,
            K::PageBreak => host::BlockKind::PageBreak,
            K::BlockMacro => host::BlockKind::BlockMacro,
            K::Other => host::BlockKind::Other,
        }
    }

    fn span(&mut self, r: Resource<BlockRep>) -> types::Span {
        let b = self.block(&r);
        span(b.start, b.end)
    }

    fn id(&mut self, r: Resource<BlockRep>) -> Option<String> {
        self.block(&r).id.clone()
    }

    fn title(&mut self, r: Resource<BlockRep>) -> Vec<host::InlineRun> {
        runs(&self.block(&r).title)
    }

    fn term(&mut self, r: Resource<BlockRep>) -> Vec<host::InlineRun> {
        runs(&self.block(&r).term)
    }

    fn attributes(&mut self, r: Resource<BlockRep>) -> Vec<types::Attribute> {
        attributes(&self.block(&r).attributes)
    }

    fn content(&mut self, r: Resource<BlockRep>) -> Vec<host::InlineRun> {
        runs(&self.block(&r).content)
    }

    fn footnotes(&mut self, r: Resource<BlockRep>) -> Vec<host::Footnote> {
        self.block(&r)
            .footnotes
            .iter()
            .map(|f| host::Footnote {
                after: f.after as u32,
                body: runs(&f.body),
            })
            .collect()
    }

    fn source(&mut self, r: Resource<BlockRep>) -> String {
        self.block(&r).source.clone()
    }

    fn macro_name(&mut self, r: Resource<BlockRep>) -> Option<String> {
        self.block(&r).macro_name.clone()
    }

    fn target(&mut self, r: Resource<BlockRep>) -> Option<String> {
        self.block(&r).target.clone()
    }

    fn children(&mut self, r: Resource<BlockRep>) -> Vec<Resource<BlockRep>> {
        let b = self.block(&r);
        b.children
            .iter()
            .map(|c| self.new_block(Arc::new(c.clone())))
            .collect()
    }

    fn drop(&mut self, r: Resource<BlockRep>) -> wasmtime::Result<()> {
        self.table.delete(r)?;
        Ok(())
    }
}
