//! 常駐プロセスが配る UI。URL を読み、正本の HTML を作って、画面の枠に入れて返す。
//!
//! HTML はふつうのページの配信の 1 通りだけで作る。ページの一部の差し替え、先読み、
//! SSE を受けての取り直しは、ブラウザの側で同じ HTML を取り、違う所だけを書き換える。

mod diff;
mod doc;
mod html;
mod icons;
mod page;
mod part;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

use axum::{
    extract::{Query as AxQuery, State as AxState},
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Redirect, Response},
};
use maud::{Markup, PreEscaped, html};
use owldex_model::{
    Workspace,
    code_refs::{CodeRefKind, CodeRefs},
    parent,
    paths::normalize,
    tree::{self, Block, BlockKind},
};
use owldex_plugin_host::{Fragment, Others, PlacedCall, PluginHost, RenderTarget};
use owldex_search::{Query, UnitKind, search_worktrees};

use crate::{
    daemon::{Daemon, MAIN_NAME},
    repo,
};
use page::{Crumb, DiffMenu, Frame, Item, Panel};

const APP_JS: &str = include_str!("../../ui/app.js");
const APP_CSS: &str = include_str!("../../ui/app.css");
const IDIOMORPH_JS: &str = include_str!("../../ui/vendor/idiomorph-0.8.0/idiomorph.min.js");
const HIGHLIGHT_JS: &str = include_str!("../../ui/vendor/highlight.js-11.12.0/highlight.min.js");

type Params = BTreeMap<String, String>;

/// `/events` と API のほかの、すべての GET を受ける。
pub async fn handle(
    AxState(daemon): AxState<Arc<Daemon>>,
    uri: Uri,
    AxQuery(params): AxQuery<Params>,
) -> Response {
    let path = percent_decode(uri.path());
    tokio::task::spawn_blocking(move || serve(&daemon, &path, &params))
        .await
        .unwrap_or_else(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response())
}

fn serve(daemon: &Daemon, path: &str, params: &Params) -> Response {
    if let Some(rest) = path.strip_prefix("/assets/") {
        return asset(rest);
    }
    if let Some(rest) = path.strip_prefix("/plugins/") {
        return plugin_asset(daemon, rest);
    }
    let (worktree, rest) = match path.strip_prefix("/w/") {
        Some(r) => match r.split_once('/') {
            Some((name, rest)) => (name.to_string(), format!("/{rest}")),
            None => (r.to_string(), "/".to_string()),
        },
        None => (String::new(), path.to_string()),
    };
    let Some(snap) = Snap::take(daemon, &worktree) else {
        return not_found();
    };
    let ctx = Ctx {
        daemon,
        snap,
        params,
        rest: rest.clone(),
    };
    if rest == "/" || rest.is_empty() {
        return ctx.spec("");
    }
    if let Some(p) = rest.strip_prefix("/specs") {
        return ctx.spec(p.trim_start_matches('/'));
    }
    if rest == "/search" {
        return ctx.search();
    }
    if let Some(p) = rest.strip_prefix("/pages/") {
        return match p.split_once('/') {
            Some((plugin, name)) => ctx.plugin_page(plugin, name),
            None => not_found(),
        };
    }
    if let Some(p) = rest.strip_prefix("/files/") {
        return ctx.file(p);
    }
    not_found()
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "見つからない").into_response()
}

fn asset(name: &str) -> Response {
    let (body, ty) = match name {
        "app.js" => (APP_JS, "text/javascript; charset=utf-8"),
        "app.css" => (APP_CSS, "text/css; charset=utf-8"),
        "idiomorph.js" => (IDIOMORPH_JS, "text/javascript; charset=utf-8"),
        "highlight.js" => (HIGHLIGHT_JS, "text/javascript; charset=utf-8"),
        _ => return not_found(),
    };
    ([(header::CONTENT_TYPE, ty)], body).into_response()
}

/// プラグインの独自の部品の JS と CSS。
fn plugin_asset(daemon: &Daemon, rest: &str) -> Response {
    let Some((plugin, path)) = rest.split_once('/') else {
        return not_found();
    };
    let host = daemon.lock().host.clone();
    let Some(host) = host else {
        return not_found();
    };
    match host.assets(plugin) {
        Ok(assets) => match assets.into_iter().find(|(p, _)| p == path) {
            Some((p, data)) => ([(header::CONTENT_TYPE, content_type(&p))], data).into_response(),
            None => not_found(),
        },
        Err(_) => not_found(),
    }
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, e)| e).unwrap_or("") {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "html" => "text/html; charset=utf-8",
        "json" => "application/json",
        _ => "text/plain; charset=utf-8",
    }
}

/// 頼みを受けた時点の worktree の写し。錠を離してから HTML を作るために取る。
struct Snap {
    name: String,
    root: PathBuf,
    ws: Arc<Workspace>,
    code: Arc<CodeRefs>,
    files: BTreeSet<String>,
    host: Option<Arc<PluginHost>>,
    /// プラグインがほかの worktree を開く口。
    others: Others,
    /// すべての worktree の名前と直下。
    worktrees: Vec<(String, PathBuf)>,
}

impl Snap {
    fn take(daemon: &Daemon, name: &str) -> Option<Self> {
        let state = daemon.lock();
        let wt = state.worktrees.get(name)?;
        Some(Self {
            name: name.to_string(),
            root: wt.root.clone(),
            ws: wt.ws.clone(),
            code: wt.code.clone(),
            files: wt.files.clone(),
            host: state.host.clone(),
            others: state.others(),
            worktrees: state
                .worktrees
                .values()
                .map(|w| (w.name.clone(), w.root.clone()))
                .collect(),
        })
    }

    fn prefix(&self) -> String {
        prefix_of(&self.name)
    }
}

fn prefix_of(name: &str) -> String {
    if name.is_empty() {
        String::new()
    } else {
        format!("/w/{}", url_encode(name))
    }
}

fn label_of(name: &str) -> &str {
    if name.is_empty() { MAIN_NAME } else { name }
}

/// 比べる相手。
enum Target {
    /// `origin/<ブランチ>` などの git の ref。
    Ref(String),
    /// ほかの worktree の名前（メインの worktree は空）と直下。
    Worktree(String, PathBuf),
}

struct Ctx<'a> {
    daemon: &'a Daemon,
    snap: Snap,
    params: &'a Params,
    /// worktree の頭を除いた URL のパス。
    rest: String,
}

impl Ctx<'_> {
    fn param(&self, k: &str) -> Option<&str> {
        self.params
            .get(k)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    /// 今のブランチの名前と、`origin/<ブランチ>` があるか。
    fn branch(&self) -> Option<(String, bool)> {
        let b = repo::worktrees(&self.daemon.main)
            .ok()?
            .into_iter()
            .find(|w| w.root == self.snap.root)
            .and_then(|w| w.branch)?;
        let upstream = repo::has_rev(&self.snap.root, &format!("origin/{b}"));
        Some((b, upstream))
    }

    /// `?diff=` の相手。名前が合わないものは `Err`。
    fn target(&self, branch: Option<&(String, bool)>) -> Result<Option<Target>, ()> {
        let Some(t) = self.param("diff") else {
            return Ok(None);
        };
        if let Some((b, true)) = branch
            && t == format!("origin/{b}")
        {
            return Ok(Some(Target::Ref(t.to_string())));
        }
        let name = if t == MAIN_NAME { "" } else { t };
        self.snap
            .worktrees
            .iter()
            .find(|(n, _)| n == name && *n != self.snap.name)
            .map(|(n, r)| Some(Target::Worktree(n.clone(), r.clone())))
            .ok_or(())
    }

    /// 差分を表示している間、正本へのリンクに付け続ける問い合わせ。
    fn keep_query(&self) -> String {
        let mut q = vec![];
        if let Some(d) = self.param("diff") {
            q.push(format!("diff={}", url_encode(d)));
            if self.param("view") == Some("source") {
                q.push("view=source".to_string());
            }
        }
        if q.is_empty() {
            String::new()
        } else {
            format!("?{}", q.join("&"))
        }
    }

    /// 今の URL のパスに、問い合わせを付けたもの。
    fn url_with(&self, set: &[(&str, Option<&str>)]) -> String {
        let mut params: Params = self.params.clone();
        for (k, v) in set {
            match v {
                Some(v) => params.insert(k.to_string(), v.to_string()),
                None => params.remove(*k),
            };
        }
        let q: Vec<String> = params
            .iter()
            .map(|(k, v)| format!("{k}={}", url_encode(v)))
            .collect();
        let path = format!("{}{}", self.snap.prefix(), self.rest);
        if q.is_empty() {
            path
        } else {
            format!("{path}?{}", q.join("&"))
        }
    }

    /// `/specs/<p>`。ノードなら、その `index.adoc` を出し、なければ下のノードと文書を並べる。
    fn spec(&self, p: &str) -> Response {
        let ws = self.snap.ws.clone();
        let p = p.trim_end_matches('/');
        if let Some(node) = ws.node(p) {
            let index = node.file_path("index.adoc");
            if ws.document(&index).is_some() {
                return self.document(&index);
            }
            let main = html! {
                article .doc {
                    h1 { (if p.is_empty() { "docs/specs" } else { p }) }
                    ul .listing {
                        @for c in &node.children {
                            li { a href={ (self.snap.prefix()) "/specs/" (owldex_model::join(p, c)) "/" } { (c) "/" } }
                        }
                        @for f in &node.files {
                            li { a href={ (self.snap.prefix()) "/specs/" (owldex_model::join(p, f)) } { (f) } }
                        }
                    }
                }
            };
            return self.frame(p.to_string(), p, None, vec![], main, None);
        }
        if ws.document(p).is_some() {
            return self.document(p);
        }
        if ws.exists(p) {
            return Redirect::to(&format!("{}/files/{p}", self.snap.prefix())).into_response();
        }
        not_found()
    }

    fn document(&self, spec_path: &str) -> Response {
        let ws = self.snap.ws.clone();
        let doc = ws.document(spec_path).expect("あると確かめた文書");
        let branch = self.branch();
        let Ok(target) = self.target(branch.as_ref()) else {
            return not_found();
        };
        let source_view = target.is_some() && self.param("view") == Some("source");
        let wt_path = format!("docs/specs/{spec_path}");
        let old = target.as_ref().map(|t| self.old_text(t, &wt_path));
        let title = doc
            .title
            .as_ref()
            .map(|(t, _)| t.clone())
            .unwrap_or_else(|| doc.file_name().to_string());
        let (links, side) = self.beside(spec_path);
        let panel = self.code_panel(target.as_ref()).or(side);

        let (main, toc) = if source_view {
            let old_src = old.as_ref().and_then(|o| o.0.as_deref()).unwrap_or("");
            let lines = diff::lines(old_src, &doc.source);
            (
                html! { div .source { (page::code(&lines, "plaintext", &[])) } },
                vec![],
            )
        } else {
            let mut nodes = doc::render(&doc.source, spec_path, &self.snap.root);
            match &old {
                Some((Some(old_src), old_root)) => {
                    let old_nodes = doc::render(old_src, spec_path, old_root);
                    diff::mark(&old_nodes, &mut nodes);
                }
                // 比べる相手にない文書は、すべてが足されたもの。
                Some((None, _)) => {
                    for n in nodes.iter_mut() {
                        if let html::Node::Element(e) = n {
                            e.add_class("diff-ins");
                        }
                    }
                }
                None => {}
            }
            let counts = self.counts(doc);
            let plugins = self.inline_plugins(doc);
            let code = self.open_code();
            let keep = self.keep_query();
            let prefix = self.snap.prefix();
            let decor = doc::Decor {
                spec_path,
                prefix: &prefix,
                keep_query: &keep,
                counts: &counts,
                plugins: &plugins,
                open_code: code.as_ref().map(|(k, id)| (k.as_str(), id.as_str())),
            };
            let toc = doc::decorate(&mut nodes, &decor);
            let body = html::to_html(&nodes);
            (
                html! {
                    article .doc {
                        h1 { (title) }
                        (PreEscaped(body))
                    }
                },
                toc,
            )
        };
        self.frame_with_diff(
            title,
            parent(spec_path),
            Some(spec_path),
            toc,
            links,
            main,
            panel,
            branch,
            target.as_ref(),
        )
    }

    /// 比べる相手の版の中身（なければ `None`）と、include を読む直下。
    fn old_text(&self, target: &Target, wt_path: &str) -> (Option<String>, PathBuf) {
        match target {
            Target::Ref(r) => (
                repo::show(&self.snap.root, r, wt_path),
                self.snap.root.clone(),
            ),
            Target::Worktree(_, root) => {
                let text = std::fs::read_to_string(root.join(wt_path))
                    .ok()
                    .map(|t| t.replace("\r\n", "\n"));
                (text, root.clone())
            }
        }
    }

    /// 文書の要件ごとの、参照している設計、テスト、実装の数。
    fn counts(&self, doc: &owldex_model::Document) -> BTreeMap<String, doc::Counts> {
        let state = self.daemon.lock();
        let Some(wt) = state.worktrees.get(&self.snap.name) else {
            return BTreeMap::new();
        };
        doc.requirements()
            .map(|(id, _)| {
                let refs = wt.index.references(id);
                let count = |k: CodeRefKind| refs.code.iter().filter(|r| r.kind == k).count();
                (
                    id.to_string(),
                    doc::Counts {
                        design: refs.specs.len(),
                        test: count(CodeRefKind::Test),
                        impl_: count(CodeRefKind::Impl),
                    },
                )
            })
            .collect()
    }

    /// `?code=<test か impl>:<ID>`。
    fn open_code(&self) -> Option<(String, String)> {
        let (kind, id) = self.param("code")?.split_once(':')?;
        matches!(kind, "test" | "impl").then(|| (kind.to_string(), id.to_string()))
    }

    /// 右のパネルに開くコード。参照しているファイルが複数あれば、名前を並べて切り替える。
    fn code_panel(&self, target: Option<&Target>) -> Option<Panel> {
        let (kind, id) = self.open_code()?;
        let want = if kind == "test" {
            CodeRefKind::Test
        } else {
            CodeRefKind::Impl
        };
        let refs: Vec<(String, usize)> = {
            let state = self.daemon.lock();
            let wt = state.worktrees.get(&self.snap.name)?;
            wt.index
                .references(&id)
                .code
                .into_iter()
                .filter(|r| r.kind == want)
                .map(|r| (r.path, r.pos.line))
                .collect()
        };
        let mut files: Vec<&str> = refs.iter().map(|(p, _)| p.as_str()).collect();
        files.dedup();
        let current = self
            .param("file")
            .filter(|f| files.contains(f))
            .or(files.first().copied())?;
        let text = std::fs::read_to_string(self.snap.root.join(current))
            .ok()
            .filter(|_| self.snap.files.contains(current))
            .unwrap_or_default();
        let lines = match target {
            Some(t) => diff::lines(&self.old_text(t, current).0.unwrap_or_default(), &text),
            None => diff::plain_lines(&text),
        };
        let focus: Vec<usize> = refs
            .iter()
            .filter(|(p, _)| p == current)
            .map(|(_, l)| *l)
            .collect();
        let short = |p: &str| -> String {
            let parts: Vec<&str> = p.rsplitn(3, '/').collect();
            match parts.as_slice() {
                [f, d, _] => format!("{d}/{f}"),
                _ => p.to_string(),
            }
        };
        Some(Panel {
            tabs: files
                .iter()
                .map(|f| Item {
                    label: short(f),
                    url: self.url_with(&[("file", Some(f))]),
                    current: *f == current,
                })
                .collect(),
            close_url: self.url_with(&[("code", None), ("file", None)]),
            body: page::code(&lines, page::language(current), &focus),
        })
    }

    /// 文書の横に置くプラグインの表示への入り口と、開いているものの右のパネル。
    fn beside(&self, spec_path: &str) -> (Vec<Item>, Option<Panel>) {
        let mut links = self.page_links();
        let Some(host) = &self.snap.host else {
            return (links, None);
        };
        let open = self.param("side");
        let mut panel = None;
        let wt_path = format!("docs/specs/{spec_path}");
        for m in host.manifests() {
            if !m.ui.beside_document || !m.implements("render") {
                continue;
            }
            let target = RenderTarget::BesideDocument(wt_path.clone());
            let Some(fragment) = self.render_plugin(host, &m.name, &target) else {
                continue;
            };
            let current = open == Some(m.name.as_str());
            links.push(Item {
                label: plugin_title(&m.name),
                url: self.url_with(&[("side", if current { None } else { Some(&m.name) })]),
                current,
            });
            if current {
                panel = Some(Panel {
                    tabs: vec![],
                    close_url: self.url_with(&[("side", None)]),
                    body: html! { div .plugin-side { (fragment) } },
                });
            }
        }
        (links, panel)
    }

    /// プラグインのページへの入り口。
    fn page_links(&self) -> Vec<Item> {
        let Some(host) = &self.snap.host else {
            return vec![];
        };
        host.manifests()
            .flat_map(|m| {
                m.ui.pages.iter().map(move |p| {
                    let url = format!("{}/pages/{}/{}", self.snap.prefix(), m.name, p.name);
                    Item {
                        label: p.title.clone(),
                        current: self.rest == format!("/pages/{}/{}", m.name, p.name),
                        url,
                    }
                })
            })
            .collect()
    }

    /// プラグインの表示を HTML にする。誤りは表示の位置に短く示す。
    fn render_plugin(
        &self,
        host: &PluginHost,
        plugin: &str,
        target: &RenderTarget,
    ) -> Option<Markup> {
        let result = host.render(
            &self.snap.root,
            self.snap.files.clone(),
            self.snap.ws.clone(),
            self.snap.code.clone(),
            self.snap.others.clone(),
            plugin,
            target,
        );
        match result {
            Ok(Some(f)) => Some(fragment(host, plugin, f)),
            Ok(None) => None,
            Err(e) => Some(html! { p .plugin-error { (e.to_string()) } }),
        }
    }

    /// 本文の中で、付随ファイルを指す `image::` とブロックのマクロを置き換える表示（行ごと）。
    fn inline_plugins(&self, doc: &owldex_model::Document) -> BTreeMap<usize, String> {
        let mut out = BTreeMap::new();
        let Some(host) = &self.snap.host else {
            return out;
        };
        let macros: BTreeMap<String, String> = host
            .manifests()
            .filter(|m| m.implements("render"))
            .flat_map(|m| m.block_macros.iter().map(|b| (b.clone(), m.name.clone())))
            .collect();
        let forms: Vec<(String, String)> = host
            .manifests()
            .filter(|m| m.implements("render"))
            .flat_map(|m| {
                m.attached_forms
                    .iter()
                    .map(|f| (format!(".{}.{}", f.kind, f.extension), m.name.clone()))
            })
            .collect();
        if macros.is_empty() && forms.is_empty() {
            return out;
        }
        let names: Vec<String> = macros.keys().cloned().collect();
        let tree = tree::build(doc, &names);
        let wt_doc = format!("docs/specs/{}", doc.path);
        let mut calls = vec![];
        collect_calls(&tree.blocks, &mut calls);
        for b in calls {
            let call = |name: String, target: String| PlacedCall {
                document: wt_doc.clone(),
                start: (b.start.line as u32, b.start.col as u32),
                end: (b.end.line as u32, b.end.col as u32),
                name,
                target,
                attributes: b.attributes.clone(),
            };
            let (plugin, target) = match b.kind {
                BlockKind::BlockMacro => {
                    let name = b.macro_name.clone().unwrap_or_default();
                    let Some(plugin) = macros.get(&name) else {
                        continue;
                    };
                    let t = b.target.clone().unwrap_or_default();
                    (plugin.clone(), RenderTarget::BlockMacro(call(name, t)))
                }
                BlockKind::Image => {
                    let t = b.target.clone().unwrap_or_default();
                    let Some((_, plugin)) = forms
                        .iter()
                        .find(|(suffix, _)| t.ends_with(suffix.as_str()))
                    else {
                        continue;
                    };
                    let Ok(resolved) = normalize(parent(&doc.path), &t) else {
                        continue;
                    };
                    (
                        plugin.clone(),
                        RenderTarget::AttachedImage(call(
                            String::new(),
                            format!("docs/specs/{resolved}"),
                        )),
                    )
                }
                _ => continue,
            };
            if let Some(m) = self.render_plugin(host, &plugin, &target) {
                out.insert(b.start.line, m.into_string());
            }
        }
        out
    }

    fn search(&self) -> Response {
        let q = self.param("q").unwrap_or("").to_string();
        let results = if q.trim() == "?" {
            search_help()
        } else if q.trim().is_empty() {
            html! {}
        } else {
            match Query::parse(&q) {
                Err(e) => html! { p .search-error { (e.to_string()) } },
                Ok(query) => self.search_hits(&query),
            }
        };
        let main = html! {
            section .search-page {
                div #search-results { (results) }
            }
        };
        let mut f = self.base_frame(q.clone(), "", None, vec![], vec![], main, None);
        f.q = q;
        html_response(page::page(&f))
    }

    fn search_hits(&self, query: &Query) -> Markup {
        let state = self.daemon.lock();
        let mut indexes = BTreeMap::new();
        for w in state.worktrees.values() {
            if !w.name.is_empty() {
                indexes.insert(w.name.clone(), &w.index);
            }
        }
        if let Some(main) = state.worktrees.get("") {
            indexes.insert(MAIN_NAME.to_string(), &main.index);
        }
        let current = label_of(&self.snap.name);
        let hits = search_worktrees(&indexes, current, query);
        let rows: Vec<(String, String, String, &'static str)> = hits
            .into_iter()
            .take(200)
            .map(|(wt, hit)| {
                let u = &hit.unit;
                let name = if wt == MAIN_NAME { "" } else { wt };
                let anchor = match (&u.kind, &u.id) {
                    (UnitKind::Requirement, Some(id)) => format!("#{id}"),
                    (UnitKind::Section, _) => format!("#L{}", u.start.line),
                    _ => String::new(),
                };
                let url = format!("{}/specs/{}{anchor}", prefix_of(name), u.path);
                let mut place = parent(&u.path).to_string();
                if wt != current {
                    place = format!("{wt} / {place}");
                }
                let kind = match u.kind {
                    UnitKind::Document => "文書",
                    UnitKind::Section => "節",
                    UnitKind::Requirement => "要件",
                };
                (u.title.clone(), place, url, kind)
            })
            .collect();
        drop(state);
        html! {
            @if rows.is_empty() {
                p .empty { "0" }
            }
            @for (title, place, url, kind) in &rows {
                a .hit href=(url) title=(kind) {
                    span .t { (title) }
                    span .w { (place) }
                }
            }
        }
    }

    fn plugin_page(&self, plugin: &str, name: &str) -> Response {
        let Some(host) = self.snap.host.clone() else {
            return not_found();
        };
        let Some(m) = host.manifests().find(|m| m.name == plugin) else {
            return not_found();
        };
        let Some(p) = m.ui.pages.iter().find(|p| p.name == name) else {
            return not_found();
        };
        // ページでは、比べる相手を worktree だけから選ぶ。
        let target = self.target(None).ok().flatten();
        let against = match &target {
            Some(Target::Worktree(n, _)) => Some(label_of(n).to_string()),
            _ => None,
        };
        let body = self
            .render_plugin(
                &host,
                plugin,
                &RenderTarget::Page {
                    name: name.to_string(),
                    against,
                },
            )
            .unwrap_or_else(|| html! {});
        let main = html! {
            article .doc .plugin-page {
                h1 { (p.title) }
                (body)
            }
        };
        let links = self.page_links();
        self.frame_with_diff(
            p.title.clone(),
            "",
            None,
            vec![],
            links,
            main,
            None,
            None,
            target.as_ref(),
        )
    }

    /// `…/files/<パス>`。付随ファイルの表示を登録したプラグインがあればそれを、なければ中身を出す。
    fn file(&self, p: &str) -> Response {
        let wt_path = format!("docs/specs/{p}");
        if !self.snap.files.contains(&wt_path) {
            return not_found();
        }
        let full = self.snap.root.join(&wt_path);
        if self.param("raw").is_some() {
            return match std::fs::read(&full) {
                Ok(data) => ([(header::CONTENT_TYPE, content_type(p))], data).into_response(),
                Err(_) => not_found(),
            };
        }
        let viewer = self.snap.host.clone().and_then(|host| {
            let m = host.manifests().find(|m| {
                m.ui.attached_file_view
                    && m.implements("render")
                    && m.attached_forms
                        .iter()
                        .any(|f| p.ends_with(&format!(".{}.{}", f.kind, f.extension)))
            })?;
            let name = m.name.clone();
            self.render_plugin(
                &host,
                &name,
                &RenderTarget::AttachedFileView(wt_path.clone()),
            )
        });
        let body = match viewer {
            Some(v) => v,
            None => match std::fs::read_to_string(&full) {
                Ok(text) => page::code(&diff::plain_lines(&text), page::language(p), &[]),
                Err(_) => {
                    html! { img src={ (self.snap.prefix()) "/files/" (p) "?raw=1" } alt=(p); }
                }
            },
        };
        let name = p.rsplit('/').next().unwrap_or(p).to_string();
        let main = html! {
            article .doc .file {
                h1 { (name) }
                (body)
            }
        };
        let crumbs_doc = Some(p);
        let f = self.base_frame(
            name,
            parent(p),
            crumbs_doc,
            vec![],
            self.page_links(),
            main,
            None,
        );
        html_response(page::page(&f))
    }

    fn frame(
        &self,
        title: String,
        node: &str,
        doc: Option<&str>,
        toc: Vec<doc::TocEntry>,
        main: Markup,
        panel: Option<Panel>,
    ) -> Response {
        let f = self.base_frame(title, node, doc, toc, self.page_links(), main, panel);
        html_response(page::page(&f))
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_with_diff(
        &self,
        title: String,
        node: &str,
        doc: Option<&str>,
        toc: Vec<doc::TocEntry>,
        links: Vec<Item>,
        main: Markup,
        panel: Option<Panel>,
        branch: Option<(String, bool)>,
        target: Option<&Target>,
    ) -> Response {
        let mut f = self.base_frame(title, node, doc, toc, links, main, panel);
        f.diff = self.diff_menu(branch);
        f.diff_worktree = match target {
            Some(Target::Worktree(n, _)) => Some(n.clone()),
            _ => None,
        };
        html_response(page::page(&f))
    }

    #[allow(clippy::too_many_arguments)]
    fn base_frame(
        &self,
        title: String,
        node: &str,
        doc: Option<&str>,
        toc: Vec<doc::TocEntry>,
        links: Vec<Item>,
        main: Markup,
        panel: Option<Panel>,
    ) -> Frame {
        Frame {
            title,
            worktree: self.snap.name.clone(),
            diff_worktree: None,
            crumbs: self.crumbs(node, doc),
            toc,
            links,
            q: String::new(),
            prefix: self.snap.prefix(),
            diff: self.diff_menu(None),
            main,
            panel,
        }
    }

    fn diff_menu(&self, branch: Option<(String, bool)>) -> DiffMenu {
        let on = self.param("diff").is_some();
        let mut targets = vec![];
        if let Some((b, true)) = &branch {
            targets.push((format!("origin/{b}"), "push していない変更"));
        }
        let branch = branch.map(|(b, _)| b);
        for (n, _) in &self.snap.worktrees {
            if *n != self.snap.name {
                targets.push((label_of(n).to_string(), "worktree"));
            }
        }
        let current = self.param("diff");
        let targets: Vec<(String, &'static str, String, bool)> = targets
            .into_iter()
            .map(|(name, tip)| {
                let url = self.url_with(&[("diff", Some(&name))]);
                let selected = current == Some(name.as_str());
                (name, tip, url, selected)
            })
            .collect();
        let first = targets.first().map(|t| t.0.clone());
        let toggle_url = if on {
            self.url_with(&[("diff", None), ("view", None)])
        } else {
            match &first {
                Some(t) => self.url_with(&[("diff", Some(t))]),
                None => self.url_with(&[]),
            }
        };
        let diff_value = current.map(str::to_string).or(first);
        DiffMenu {
            on,
            branch: branch.unwrap_or_else(|| label_of(&self.snap.name).to_string()),
            toggle_url,
            targets,
            render_url: self.url_with(&[("diff", diff_value.as_deref()), ("view", None)]),
            source_url: self.url_with(&[("diff", diff_value.as_deref()), ("view", Some("source"))]),
            source: on && self.param("view") == Some("source"),
        }
    }

    /// worktree の名前、ノードのパス、文書の名前のパンくずリスト。
    fn crumbs(&self, node: &str, doc: Option<&str>) -> Vec<Crumb> {
        let ws = &self.snap.ws;
        let keep = self.keep_query();
        let here = doc.map_or_else(|| node.to_string(), str::to_string);
        let mut out = vec![Crumb {
            label: label_of(&self.snap.name).to_string(),
            tip: "worktree を切り替える",
            strong: true,
            menu: self
                .snap
                .worktrees
                .iter()
                .map(|(n, root)| {
                    let current = *n == self.snap.name;
                    // ほかの worktree は同じ場所を、今の worktree は正本の頭を開く。
                    let same = !current && root.join("docs/specs").join(&here).exists();
                    let path = if same { here.clone() } else { String::new() };
                    Item {
                        label: label_of(n).to_string(),
                        url: format!("{}/specs/{path}", prefix_of(n)),
                        current,
                    }
                })
                .collect(),
        }];
        let mut path = String::new();
        for seg in node.split('/').filter(|s| !s.is_empty()) {
            let parent_path = path.clone();
            path = owldex_model::join(&path, seg);
            let siblings = ws
                .node(&parent_path)
                .map(|n| n.children.clone())
                .unwrap_or_default();
            out.push(Crumb {
                label: seg.to_string(),
                tip: "ノードを切り替える",
                strong: false,
                menu: siblings
                    .iter()
                    .map(|c| Item {
                        label: c.clone(),
                        url: format!(
                            "{}/specs/{}/{keep}",
                            self.snap.prefix(),
                            owldex_model::join(&parent_path, c)
                        ),
                        current: *c == seg,
                    })
                    .collect(),
            });
        }
        // 下のノードと、同じノードのほかの文書。
        let docs: Vec<String> = ws
            .node(node)
            .map(|n| {
                n.files
                    .iter()
                    .filter(|f| f.ends_with(".adoc"))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let children: Vec<String> = ws
            .node(node)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        let file = doc.map(|d| d.rsplit('/').next().unwrap_or(d).to_string());
        let mut menu: Vec<Item> = docs
            .iter()
            .map(|f| Item {
                label: f.clone(),
                url: format!(
                    "{}/specs/{}{keep}",
                    self.snap.prefix(),
                    owldex_model::join(node, f)
                ),
                current: file.as_deref() == Some(f.as_str()),
            })
            .collect();
        menu.extend(children.iter().map(|c| Item {
            label: format!("{c}/"),
            url: format!(
                "{}/specs/{}/{keep}",
                self.snap.prefix(),
                owldex_model::join(node, c)
            ),
            current: false,
        }));
        if !menu.is_empty() {
            out.push(Crumb {
                label: file.unwrap_or_else(|| "…".to_string()),
                tip: "文書を切り替える",
                strong: false,
                menu,
            });
        }
        out
    }
}

fn collect_calls<'a>(blocks: &'a [Block], out: &mut Vec<&'a Block>) {
    for b in blocks {
        if matches!(b.kind, BlockKind::BlockMacro | BlockKind::Image) {
            out.push(b);
        }
        collect_calls(&b.children, out);
    }
}

/// プラグインの表示名。公式プラグインは日本語の名前にする。
fn plugin_title(name: &str) -> String {
    match name {
        "decisions" => "取捨選択の記録".to_string(),
        "plan" => "作業計画".to_string(),
        n => n.to_string(),
    }
}

/// プラグインが返した表示を HTML にする。
fn fragment(host: &PluginHost, plugin: &str, f: Fragment) -> Markup {
    match f {
        Fragment::Markup(m) => html! { div .plugin-markup { (PreEscaped(m)) } },
        Fragment::Table(t) => part::table(&t),
        Fragment::Diagram(svg) => part::diagram(&svg),
        Fragment::Custom { name, data } => {
            let scripts: Vec<String> = host
                .assets(plugin)
                .map(|a| {
                    a.into_iter()
                        .map(|(p, _)| p)
                        .filter(|p| p.ends_with(".js") || p.ends_with(".mjs"))
                        .collect()
                })
                .unwrap_or_default();
            let tag = if name.starts_with(&format!("{plugin}-")) {
                name
            } else {
                format!("{plugin}-part")
            };
            let open = format!("<{tag} data-json=\"{}\"></{tag}>", attr_escape(&data));
            html! {
                @for s in &scripts {
                    script type="module" src={ "/plugins/" (plugin) "/" (s) } {}
                }
                (PreEscaped(open))
            }
        }
    }
}

fn attr_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// 検索欄に `?` だけを入れたときに出す、条件の書き方と意味の一覧。
fn search_help() -> Markup {
    let rows: [(&str, &str); 9] = [
        ("語", "本文に部分一致で含む"),
        ("\"空白を含む語句\"", "本文に語句をそのまま含む"),
        ("-語", "本文に含むものを除く。どの条件にも付けられる"),
        (
            "kind:requirement",
            "要件、節（section）、文書（document）のどれを返すか",
        ),
        ("under:<ノードのパス>", "ノードのパスの前方一致"),
        (
            "refs:<要件の ID か文書のパス>",
            "指定した要件や文書を参照している",
        ),
        ("has:test", "テストのコードから参照されている要件"),
        ("has:impl", "実装のコードから参照されている要件"),
        (
            "worktree:<名前>",
            "探す worktree。省略すると今の worktree。メインの worktree は main",
        ),
    ];
    html! {
        table .help {
            @for (syntax, meaning) in rows {
                tr { td { code { (syntax) } } td { (meaning) } }
            }
        }
    }
}

fn html_response(m: Markup) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        m.into_string(),
    )
        .into_response()
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(b as char)
            }
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(v) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
