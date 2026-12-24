//! 常駐プロセスが配る UI。URL を読み、正本の HTML を作って、画面の枠に入れて返す。
//!
//! HTML はふつうのページの配信の 1 通りだけで作る。ページの一部の差し替え、先読み、
//! SSE を受けての取り直しは、ブラウザの側で同じ HTML を取り、違う所だけを書き換える。

mod cache;
pub(crate) use cache::Cache;
mod diff;
mod doc;
mod html;
mod icons;
mod map;
mod outline;
mod page;
mod part;
mod prose;
mod reference;

use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use axum::{
    body::{Body, to_bytes},
    extract::{Query as AxQuery, State as AxState},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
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
use owldex_search::{Index, Query, UnitKind, search_worktrees};

use crate::{
    changes::{self, Place as CodePlace, Places, State},
    daemon::{Daemon, MAIN_NAME},
    repo,
};
use page::{Crumb, DiffMenu, ExportChoice, ExportMenu, Frame, Item, Panel, TreeItem};

const APP_JS: &str = include_str!("../../ui/app.js");
const APP_CSS: &str = include_str!("../../ui/app.css");
const IDIOMORPH_JS: &str = include_str!("../../ui/vendor/idiomorph-0.8.0/idiomorph.min.js");
const HIGHLIGHT_JS: &str = include_str!("../../ui/vendor/highlight.js-11.12.0/highlight.min.js");
include!(concat!(env!("OUT_DIR"), "/fonts.rs"));

/// 英数字を組む欧文の書体。Inter の可変フォントの、ラテン文字の範囲だけのもの。
const INTER_WOFF2: &[u8] =
    include_bytes!("../../ui/vendor/inter-5.3.0/inter-latin-wght-normal.woff2");

type Params = BTreeMap<String, String>;

/// `/events` と API のほかの、すべての GET を受ける。
pub async fn handle(
    AxState(daemon): AxState<Arc<Daemon>>,
    uri: Uri,
    AxQuery(params): AxQuery<Params>,
    headers: HeaderMap,
) -> Response {
    let path = percent_decode(uri.path());
    // JS の遷移と普通のブラウザの初回表示は図表を後で取得する。
    // JS のない環境では ?eager=1 で従来の完全な HTML を取得できる。
    let deferred = !params.contains_key("eager")
        && (headers.get("x-owldex-deferred").is_some_and(|v| v == "1")
            || headers
                .get("sec-fetch-dest")
                .is_some_and(|v| v == "document"));
    let cacheable = !path.contains("/export/");
    let tree = headers
        .get("x-owldex-tree")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let response = tokio::task::spawn_blocking(move || {
        serve(&daemon, &path, &params, deferred, tree.as_deref())
    })
    .await
    .unwrap_or_else(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response());
    if cacheable {
        conditional(response, &headers).await
    } else {
        response
    }
}

/// ブラウザの標準 HTTP キャッシュ。動的な HTML は必ず再検証し、同じ表現は 304 にする。
async fn conditional(response: Response, request: &HeaderMap) -> Response {
    if response.status() != StatusCode::OK
        || response
            .headers()
            .get(header::CACHE_CONTROL)
            .is_some_and(|v| v.to_str().is_ok_and(|s| s.contains("immutable")))
    {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let tag = format!("W/\"{:016x}\"", hash.finish());
    parts
        .headers
        .insert(header::ETAG, HeaderValue::from_str(&tag).expect("ETag"));
    parts.headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    parts.headers.insert(
        header::VARY,
        HeaderValue::from_static("X-Owldex-Deferred, X-Owldex-Tree, Sec-Fetch-Dest"),
    );
    if request
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .map(str::trim)
                .any(|t| t == "*" || t.trim_start_matches("W/") == tag.trim_start_matches("W/"))
        })
    {
        parts.status = StatusCode::NOT_MODIFIED;
        parts.headers.remove(header::CONTENT_LENGTH);
        return Response::from_parts(parts, Body::empty());
    }
    Response::from_parts(parts, Body::from(bytes))
}

fn serve(
    daemon: &Daemon,
    path: &str,
    params: &Params,
    deferred: bool,
    tree_request: Option<&str>,
) -> Response {
    if let Some(rest) = path.strip_prefix("/assets/") {
        return asset(rest);
    }
    let (worktree, rest) = match path.strip_prefix("/w/") {
        Some(r) => match r.split_once('/') {
            Some((name, rest)) => (name.to_string(), format!("/{rest}")),
            None => (r.to_string(), "/".to_string()),
        },
        None => (String::new(), path.to_string()),
    };
    if !daemon.lock().worktrees.contains_key(&worktree) {
        crate::daemon::discover_worktrees(daemon);
    }
    let Some(snap) = Snap::take(daemon, &worktree) else {
        return not_found();
    };
    if let Some(rest) = rest.strip_prefix("/plugins/") {
        return plugin_asset(snap.host.as_deref(), rest);
    }
    let ctx = Ctx {
        daemon,
        snap,
        params,
        rest: rest.clone(),
        deferred,
        tree_request,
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
    if rest == "/map" {
        return ctx.map();
    }
    if rest == "/outline" {
        return ctx.outline();
    }
    if let Some(p) = rest.strip_prefix("/places/") {
        return ctx.place(p);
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
    if let Some(p) = rest.strip_prefix("/shared/") {
        return ctx.shared(p);
    }
    if let Some(format) = rest.strip_prefix("/export/") {
        return ctx.export(format);
    }
    not_found()
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "見つからない").into_response()
}

/// 文書（`docs/specs/` からのパス）を開く URL。置き場の文書は `…/places/<置き場>/<パス>` にする。
fn doc_url(prefix: &str, path: &str) -> String {
    match owldex_model::split_place(path) {
        Some((place, rel)) => format!("{prefix}/places/{place}/{rel}"),
        None => format!("{prefix}/specs/{path}"),
    }
}

fn asset(name: &str) -> Response {
    let (body, ty) = match name {
        "app.js" => (APP_JS, "text/javascript; charset=utf-8"),
        "app.css" => (APP_CSS, "text/css; charset=utf-8"),
        "idiomorph.js" => (IDIOMORPH_JS, "text/javascript; charset=utf-8"),
        "highlight.js" => (HIGHLIGHT_JS, "text/javascript; charset=utf-8"),
        n if n.starts_with("fonts/") => {
            let Some((name, data)) = FONTS
                .iter()
                .find(|(f, _)| Some(*f) == n.strip_prefix("fonts/"))
            else {
                return not_found();
            };
            let ty = if name.ends_with(".css") {
                "text/css; charset=utf-8"
            } else {
                "font/woff2"
            };
            return (
                [
                    (header::CONTENT_TYPE, ty),
                    (header::CACHE_CONTROL, "max-age=31536000, immutable"),
                ],
                *data,
            )
                .into_response();
        }
        "inter.woff2" => {
            return (
                [
                    (header::CONTENT_TYPE, "font/woff2"),
                    (header::CACHE_CONTROL, "max-age=31536000, immutable"),
                ],
                INTER_WOFF2,
            )
                .into_response();
        }
        _ => return not_found(),
    };
    ([(header::CONTENT_TYPE, ty)], body).into_response()
}

/// プラグインの独自の部品の JS と CSS。
fn plugin_asset(host: Option<&PluginHost>, rest: &str) -> Response {
    let Some((plugin, path)) = rest.split_once('/') else {
        return not_found();
    };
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
        "zip" => "application/zip",
        "csv" => "text/csv; charset=utf-8",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "md" => "text/markdown; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    }
}

/// 頼みを受けた時点の worktree の写し。錠を離してから HTML を作るために取る。
struct Snap {
    generation: u64,
    name: String,
    root: PathBuf,
    ws: Arc<Workspace>,
    code: Arc<CodeRefs>,
    files: Arc<BTreeSet<String>>,
    index: Arc<Index>,
    host: Option<Arc<PluginHost>>,
    /// プラグインがほかの worktree を開く口。
    others: Others,
    /// すべての worktree の名前と直下。
    worktrees: Vec<(String, PathBuf)>,
    /// すべての worktree の名前と正本。
    specs: BTreeMap<String, Arc<Workspace>>,
    /// すべての worktree の名前と、コードからの参照。
    codes: BTreeMap<String, Arc<CodeRefs>>,
}

impl Snap {
    fn take(daemon: &Daemon, name: &str) -> Option<Self> {
        let state = daemon.lock();
        let wt = state.worktrees.get(name)?;
        if !crate::detach::attached(&wt.root) {
            return None;
        }
        Some(Self {
            generation: daemon.ui_cache.generation(),
            name: name.to_string(),
            root: wt.root.clone(),
            ws: wt.ws.clone(),
            code: wt.code.clone(),
            files: wt.files.clone(),
            index: wt.index.clone(),
            host: wt.host.clone(),
            others: state.others(),
            worktrees: state
                .worktrees
                .values()
                .map(|w| (w.name.clone(), w.root.clone()))
                .collect(),
            specs: state
                .worktrees
                .values()
                .map(|w| (w.name.clone(), w.ws.clone()))
                .collect(),
            codes: state
                .worktrees
                .values()
                .map(|w| (w.name.clone(), w.code.clone()))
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

impl Target {
    /// 結果を使い回すときの鍵。Git の比較元は解決済みコミット ID なので、ref が移動したら別の鍵になる。
    fn key(&self) -> String {
        match self {
            Target::Worktree(name, _) => format!("worktree:{name}"),
            Target::Ref(rev) => format!("commit:{rev}"),
        }
    }
}

// owldex-impl: search.changes
/// MCP の `changes` の答え。UI の差分と同じ対応付けで、変わった要件と、それを指すコードを並べる。
pub(crate) fn changes(
    daemon: &Daemon,
    name: &str,
    against: Option<&str>,
) -> Result<String, String> {
    let snap = Snap::take(daemon, name).ok_or("この worktree を読めない")?;
    let (target, label) = match against {
        None => {
            let (rev, branch) = changes::fork_point(&snap.root).ok_or(
                "既定のブランチが分からない。`against` に、worktree の名前か git の ref を渡す",
            )?;
            let label = format!("{branch} から分かれた所（{}）", &rev[..rev.len().min(7)]);
            (Target::Ref(rev), label)
        }
        Some(a) => {
            let wanted = if a == MAIN_NAME { "" } else { a };
            let other = snap
                .worktrees
                .iter()
                .find(|(n, _)| n == wanted && *n != snap.name);
            let target = match other {
                Some((n, root)) => Target::Worktree(n.clone(), root.clone()),
                None => repo::resolve_rev(&snap.root, a)
                    .map(Target::Ref)
                    .ok_or_else(|| format!("`{a}` という worktree も git の ref もない"))?,
            };
            (target, a.to_string())
        }
    };
    let params = Params::new();
    let ctx = Ctx {
        daemon,
        snap,
        params: &params,
        rest: String::new(),
        deferred: false,
        tree_request: None,
    };
    let map = ctx.map_of(Some(&target));
    let places = ctx.read_places(&target);
    Ok(changes_text(&ctx.snap.ws, &map, &places, &label))
}

fn changes_text(ws: &Workspace, map: &map::Map, places: &Places, against: &str) -> String {
    let line = |p: &map::Point| {
        let at = ws
            .document(&p.doc)
            .and_then(|d| d.requirements().find(|(id, _)| *id == p.id))
            .map(|(_, e)| format!(":{}:{}", e.pos.line, e.pos.col))
            .unwrap_or_default();
        format!("{}{at}", owldex_model::worktree_path(&p.doc))
    };
    let code = |found: &[CodePlace], out: &mut Vec<String>| {
        for c in found {
            let kind = if c.test { "test" } else { "impl" };
            let state = match c.state {
                State::Gone => {
                    out.push(format!("  {}: {kind} 印が消えた", c.path));
                    continue;
                }
                State::Same => "変更なし",
                State::Changed => "変更あり",
                State::Unknown => "submodule の中なので比べられない",
            };
            out.push(format!("  {}:{}:{}: {kind} {state}", c.path, c.line, c.col));
        }
    };
    let of = |p: &map::Point| places.get(&p.id).map_or(&[][..], Vec::as_slice);
    let mut out = vec![format!("比べる相手: {against}"), String::new()];
    out.push("変わった要件".to_string());
    let head = out.len();
    for p in map.points.iter().filter(|p| p.requirement) {
        let Some(change) = p.change else { continue };
        let found = of(p);
        let word = match change {
            diff::Change::Added => "増えた",
            diff::Change::Modified => "変わった",
            diff::Change::Gone => "消えた",
        };
        let note = match change {
            diff::Change::Gone => "",
            _ if changes::unmarked(found) => "（コードからの印なし）",
            diff::Change::Modified if changes::all_same(found) => "（指しているコードに変更なし）",
            _ => "",
        };
        out.push(format!("{}: {word} {} {}{note}", line(p), p.id, p.label));
        code(found, &mut out);
    }
    if out.len() == head {
        out.push("なし".to_string());
    }
    out.extend([String::new(), "コードだけが変わった要件".to_string()]);
    let head = out.len();
    for p in map.points.iter() {
        let found: Vec<CodePlace> = of(p)
            .iter()
            .filter(|c| matches!(c.state, State::Changed | State::Gone))
            .cloned()
            .collect();
        if p.requirement && p.change.is_none() && !found.is_empty() {
            out.push(format!("{}: {} {}", line(p), p.id, p.label));
            code(&found, &mut out);
        }
    }
    if out.len() == head {
        out.push("なし".to_string());
    }
    out.join("\n")
}

/// 文書のパスと、描画した本文の並び。
type Rendered = Vec<(String, Vec<html::Node>)>;

/// 文書のパスと `id` から、地図の点か一覧の項目の URL と名前を返す。
type Place<'a> = dyn Fn(&str, &str) -> Option<(String, String)> + 'a;

struct Ctx<'a> {
    daemon: &'a Daemon,
    snap: Snap,
    params: &'a Params,
    /// worktree の頭を除いた URL のパス。
    rest: String,
    deferred: bool,
    tree_request: Option<&'a str>,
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
        if self.param("diff").is_some() {
            return self.read_branch();
        }
        let key = format!("branch:{:?}", self.snap.name);
        self.daemon
            .ui_cache
            .get(self.snap.generation, key, Duration::from_secs(5), || {
                serde_json::to_string(&self.read_branch()).ok()
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .flatten()
    }

    fn read_branch(&self) -> Option<(String, bool)> {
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
            return repo::resolve_rev(&self.snap.root, t)
                .map(|rev| Some(Target::Ref(rev)))
                .ok_or(());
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
        self.url_at(&self.rest, set)
    }

    fn url_at(&self, rest: &str, set: &[(&str, Option<&str>)]) -> String {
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
        let path = format!("{}{rest}", self.snap.prefix());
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

    // owldex-impl: ui.spec-tree
    /// `/places/<置き場>/<パス>`。文書なら正本と同じ形で、ディレクトリなら下の文書を並べ、ほかのファイルは中身を出す。
    fn place(&self, p: &str) -> Response {
        let ws = self.snap.ws.clone();
        let (name, rel) = p.split_once('/').unwrap_or((p, ""));
        let rel = rel.trim_end_matches('/');
        let Some(place) = ws.place(name) else {
            return not_found();
        };
        if let Some(node) = place.node(rel) {
            let prefix = self.snap.prefix();
            let dir_url =
                |d: &str| format!("{prefix}/places/{name}/{}", owldex_model::join(rel, d));
            let main = html! {
                article .doc {
                    h1 { (if rel.is_empty() { name.to_string() } else { format!("{name}/{rel}") }) }
                    ul .listing {
                        @for c in &node.children {
                            li { a href={ (dir_url(c)) "/" } { (c) "/" } }
                        }
                        @for f in node.files.iter().filter(|f| f.ends_with(".adoc")) {
                            @let doc = ws.document(&place.doc_path(&owldex_model::join(rel, f)));
                            li {
                                a href=(dir_url(f)) {
                                    (doc.and_then(|d| d.title.as_ref().map(|(t, _)| t.clone())).unwrap_or_else(|| f.clone()))
                                }
                                @if let Some(d) = doc.and_then(|d| d.attributes.iter().find(|a| a.name == "description")) {
                                    " — " (d.value)
                                }
                            }
                        }
                    }
                }
            };
            let node_path = place.doc_path(rel);
            return self.frame(
                if rel.is_empty() {
                    name.to_string()
                } else {
                    rel.to_string()
                },
                &node_path,
                None,
                vec![],
                main,
                None,
            );
        }
        let doc_path = place.doc_path(rel);
        if ws.document(&doc_path).is_some() {
            return self.document(&doc_path);
        }
        let wt_path = format!("docs/{name}/{rel}");
        if self.snap.files.contains(&wt_path) {
            return self.file_at(&wt_path, rel, &format!("{}/places/{p}", self.snap.prefix()));
        }
        not_found()
    }

    fn document(&self, spec_path: &str) -> Response {
        let doc = self
            .snap
            .ws
            .document(spec_path)
            .expect("あると確かめた文書");
        if let Some(line) = self.param("part") {
            let Ok(line) = line.parse::<usize>() else {
                return not_found();
            };
            return self.document_part(doc, line);
        }
        let build = || self.document_markup(spec_path).map(Markup::into_string);
        // Git の ref と監視対象外の include は、短時間でも古い表示を固定しない。
        let result = if self.param("diff").is_some() || doc.source.contains("include::") {
            build()
        } else {
            let key = format!(
                "page:{:?}:{spec_path:?}:{:?}:{:?}:{}:{}",
                self.snap.name,
                self.rest,
                self.params,
                self.deferred,
                self.reuse_tree()
            );
            self.daemon
                .ui_cache
                .get(self.snap.generation, key, Duration::from_secs(5), build)
        };
        result.map_or_else(not_found, |html| html_response(PreEscaped(html)))
    }

    fn document_markup(&self, spec_path: &str) -> Option<Markup> {
        let ws = self.snap.ws.clone();
        let doc = ws.document(spec_path)?;
        let branch = self.branch();
        let target = self.target(branch.as_ref()).ok()?;
        let source_view = target.is_some() && self.param("view") == Some("source");
        let wt_path = owldex_model::worktree_path(spec_path);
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
            let mut nodes = self.rendered(doc);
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
            let mut toc = self.decorate(doc, &mut nodes);
            if old.is_some() {
                let changes = diff::section_changes(&nodes);
                for e in toc.iter_mut() {
                    e.changes = changes.get(&e.id).copied().unwrap_or(0);
                }
            }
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
        Some(self.frame_with_diff(
            title,
            parent(spec_path),
            Some(spec_path),
            toc,
            links,
            main,
            panel,
            branch,
            target.as_ref(),
        ))
    }

    /// 文書の本文の HTML の木。飾る前のもの。
    fn rendered(&self, doc: &owldex_model::Document) -> Vec<html::Node> {
        if doc.source.contains("include::") {
            return doc::render(&doc.source, &doc.path, &self.snap.root);
        }
        let key = format!("document:{:?}:{:?}", self.snap.name, doc.path);
        let raw = self
            .daemon
            .ui_cache
            .get(self.snap.generation, key, Duration::from_secs(60), || {
                Some(doc::render_html(&doc.source, &doc.path, &self.snap.root))
            })
            .unwrap_or_default();
        doc::parse(&raw)
    }

    /// 文書の本文か、その一部を飾る。
    fn decorate(
        &self,
        doc: &owldex_model::Document,
        nodes: &mut Vec<html::Node>,
    ) -> Vec<doc::TocEntry> {
        self.decorate_at(
            &doc.path,
            &self.counts(doc),
            &self.inline_plugins(doc),
            nodes,
        )
    }

    /// 今の版にない文書でも使える `decorate`。
    fn decorate_at(
        &self,
        spec_path: &str,
        counts: &BTreeMap<String, doc::Counts>,
        plugins: &BTreeMap<usize, String>,
        nodes: &mut Vec<html::Node>,
    ) -> Vec<doc::TocEntry> {
        let code = self.open_code();
        let places: Vec<String> = self.snap.ws.places.iter().map(|p| p.name.clone()).collect();
        doc::decorate(
            nodes,
            &doc::Decor {
                spec_path,
                prefix: &self.snap.prefix(),
                keep_query: &self.keep_query(),
                counts,
                plugins,
                open_code: code.as_ref().map(|(k, id)| (k.as_str(), id.as_str())),
                terms: &self.terms(parent(spec_path)),
                nodes: &self.node_hues(),
                places: &places,
            },
        )
    }

    // owldex-impl: ui.map
    /// `…/map`。正本全体の地図。`?at=` の点があれば、右のパネルに中身を開く。
    /// `?diff=` があれば差分を、なければ `?color=code` でコードからの印を重ねる。
    fn map(&self) -> Response {
        let branch = self.branch();
        let Ok(target) = self.target(branch.as_ref()) else {
            return not_found();
        };
        let map = self.map_of(target.as_ref());
        let overlay = match self.param("diff") {
            Some(against) => map::Overlay::Diff(against.to_string()),
            None if self.param("color") == Some("code") => {
                map::Overlay::Code(map.points.iter().map(|p| self.marks(p)).collect())
            }
            None => map::Overlay::None,
        };
        let hues = self.node_hues();
        let looks: Vec<map::Look> = map
            .isles
            .iter()
            .map(|s| {
                let top = s.path.split('/').next().unwrap_or("");
                map::Look {
                    name: self.node_title(&s.path),
                    description: self.node_description(&s.path),
                    hue: hues.get(top).map_or(220, |(_, h)| *h),
                }
            })
            .collect();
        let selected = self
            .param("at")
            .and_then(|k| map.points.iter().position(|p| p.key == k));
        let main = map::draw(
            &map,
            &looks,
            &overlay,
            &|key| self.map_url(key),
            selected.map(|i| map.points[i].key.as_str()),
        );
        let panel =
            selected.and_then(|i| self.point_panel(&map, i, &overlay, target.as_ref(), &hues));
        let mut f = self.base_frame(
            "全体".to_string(),
            "",
            None,
            vec![],
            self.page_links(),
            main,
            panel,
            target.as_ref(),
        );
        self.show_diff(&mut f, branch, target.as_ref());
        f.views = self.views(if matches!(overlay, map::Overlay::Code(_)) {
            "進み具合"
        } else {
            "地図"
        });
        html_response(page::page(&f))
    }

    /// 正本全体の見せ方の切り替え。
    fn views(&self, current: &str) -> Vec<Item> {
        // 進み具合には差分がないので、比べる相手を外す。
        [
            ("地図", "/map", None, self.param("diff")),
            ("進み具合", "/map", Some("code"), None),
            ("一覧", "/outline", None, self.param("diff")),
        ]
        .into_iter()
        .map(|(label, rest, color, diff)| {
            // 選んだ点は、地図と進み具合の間でだけ保つ。
            let at = self.param("at").filter(|_| rest == "/map");
            Item {
                label: label.to_string(),
                url: self.url_at(
                    rest,
                    &[("color", color), ("diff", diff), ("view", None), ("at", at)],
                ),
                current: label == current,
            }
        })
        .collect()
    }

    /// 正本全体を見せるページか。
    fn is_whole(&self) -> bool {
        matches!(self.rest.as_str(), "/map" | "/outline")
    }

    // owldex-impl: ui.outline
    /// `…/outline`。正本全体の見出しの一覧。`?item=<項目>` なら、その項目の本文だけを返す。
    fn outline(&self) -> Response {
        let branch = self.branch();
        let Ok(target) = self.target(branch.as_ref()) else {
            return not_found();
        };
        let map = self.map_of(target.as_ref());
        let o = self.outline_of(target.as_ref());
        let page = self.url_at("/outline", &[("item", None)]);
        let item_url = |key: &str| format!("{page}#{}", url_encode(&format!("item:{key}")));
        let place = |path: &str, id: &str| {
            let key = &map.points[map.at_place(path, id)?].key;
            Some((item_url(key), key.clone()))
        };
        let contents = |e: &outline::Entry| {
            let gone = e.change == Some(diff::Change::Gone);
            let (_, mut body) =
                self.contents(&e.doc, &e.id, e.requirement, e.marked.as_ref(), gone)?;
            self.link_places(&place, &mut body, &e.doc);
            Some(body)
        };
        let doc = |body: &[html::Node]| {
            html! {
                div .doc {
                    @if html::is_blank(body) { p .outline-note { "この節の直下に文はない" } }
                    @else { (PreEscaped(html::to_html(body))) }
                }
            }
        };
        if let Some(key) = self.param("item") {
            let body = o.entries.iter().find(|e| e.key == key).and_then(contents);
            return body.map_or_else(not_found, |b| html_response(doc(&b)));
        }
        let places = target.as_ref().map(|t| self.code_places(t));
        // 変わり方が `change` の要件のうち、指すコードが `want` に合うもの。
        let marked = |change: diff::Change, want: &dyn Fn(&[CodePlace]) -> bool| {
            let Some(places) = &places else {
                return vec![];
            };
            o.entries
                .iter()
                .filter(|e| e.requirement && e.change == Some(change))
                .filter_map(|e| {
                    let found = places.get(&e.id).map_or(&[][..], Vec::as_slice);
                    want(found).then(|| (e, self.code_links(&e.doc, &e.id, found)))
                })
                .collect::<Vec<_>>()
        };
        let look = outline::Look {
            node: &|path| (self.node_title(path), self.node_description(path)),
            changed: &|e| {
                let body = contents(e).unwrap_or_default();
                match partly_changed(&body) {
                    Some(blocks) => (doc(&blocks), true),
                    // 見出しだけが変わったときは、本文を開いて出さない。
                    None if e.change == Some(diff::Change::Modified)
                        && !body.iter().any(diff::is_marked) =>
                    {
                        (html! {}, !html::is_blank(&body))
                    }
                    None => (doc(&body), false),
                }
            },
            body_url: &|key| self.url_at("/outline", &[("item", Some(key))]),
            doc_url: &|e| {
                self.snap.ws.document(&e.doc)?;
                let gone = e.id.is_empty() || e.change == Some(diff::Change::Gone);
                let anchor = if gone {
                    String::new()
                } else {
                    format!("#{}", e.id)
                };
                Some(format!(
                    "{}{}{anchor}",
                    doc_url(&self.snap.prefix(), &e.doc),
                    self.keep_query()
                ))
            },
            item_url: &item_url,
            source_url: &|d| self.url_at(&doc_url("", d), &[("view", Some("source"))]),
            against: self.param("diff"),
            stale: marked(diff::Change::Modified, &|p| changes::all_same(p)),
            unmarked: marked(diff::Change::Added, &changes::unmarked)
                .into_iter()
                .chain(marked(diff::Change::Modified, &changes::unmarked))
                .map(|(e, _)| e)
                .collect(),
            review: map
                .candidates()
                .iter()
                .filter_map(|(at, to)| {
                    let key = &map.points[*at].key;
                    let entry = o.entries.iter().find(|e| e.key == *key)?;
                    let to = to.iter().map(|t| &map.points[*t]);
                    Some((
                        entry,
                        to.map(|p| (p.key.clone(), p.label.clone())).collect(),
                    ))
                })
                .collect(),
        };
        let mut f = self.base_frame(
            "全体".to_string(),
            "",
            None,
            vec![],
            self.page_links(),
            outline::draw(&o, &look),
            None,
            target.as_ref(),
        );
        self.show_diff(&mut f, branch, target.as_ref());
        f.views = self.views("一覧");
        html_response(page::page(&f))
    }

    /// 一覧の項目。地図と同じく、同じ世代の間は使い回す。
    fn outline_of(&self, target: Option<&Target>) -> outline::Outline {
        let key = format!("outline:{:?}:{:?}", self.snap.name, target.map(Target::key));
        self.daemon
            .ui_cache
            .get(self.snap.generation, key, Duration::from_secs(30), || {
                let (docs, gone) = self.all_documents(target);
                let mut o = outline::Outline::build(&docs, &gone);
                for d in &self.snap.ws.documents {
                    let title = d.title.as_ref().map_or(d.path.as_str(), |(t, _)| t);
                    o.titles.insert(d.path.clone(), title.to_string());
                }
                // 図などはほかのファイルから描くので、本文が同じでも、正本が変わるたびに取り直す。
                for d in &self.snap.ws.documents {
                    let lines: Vec<usize> = self.plugin_calls(d).into_iter().map(|c| c.0).collect();
                    o.refresh_at(&d.path, &lines, self.snap.generation);
                }
                if let Some(target) = target {
                    self.compare_heads(&mut o, &docs, &gone, target);
                }
                serde_json::to_string(&o).ok()
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// 文書の頭の題と属性を比べ、見た目に出ない変更だけの文書も拾う。
    fn compare_heads(
        &self,
        o: &mut outline::Outline,
        docs: &Rendered,
        gone: &Rendered,
        target: &Target,
    ) {
        for (path, _) in docs.iter().chain(gone) {
            let (old, _) = self.old_text(target, &owldex_model::worktree_path(path));
            let new = self.snap.ws.document(path);
            if old.as_deref() == new.map(|d| d.source.as_str()) {
                continue;
            }
            let old = old.map(|t| owldex_model::parse_document(path, t));
            let (was, now) = (old.as_ref().map(head_of), new.map(head_of));
            let (was, now) = (was.unwrap_or_default(), now.unwrap_or_default());
            let mut names: Vec<&String> = was.iter().chain(&now).map(|(n, _)| n).collect();
            names.sort_by_key(|n| (*n != "文書の題", *n != "文書の説明"));
            names.dedup();
            let value = |head: &[(String, String)], name: &str| {
                head.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
            };
            let mut rows: Vec<(String, Option<String>, Option<String>)> = vec![];
            for name in names {
                let (a, b) = (value(&was, name), value(&now, name));
                if a != b && rows.iter().all(|r| r.0 != *name) {
                    rows.push((name.clone(), a, b));
                }
            }
            if !rows.is_empty() {
                o.heads.push(outline::Head {
                    doc: path.clone(),
                    rows,
                });
            } else if !o
                .entries
                .iter()
                .any(|e| e.doc == *path && e.change.is_some())
            {
                o.silent.push(path.clone());
            }
        }
    }

    /// 要件を指すコードが、比べる相手から変わったか。
    fn code_places(&self, target: &Target) -> Places {
        let key = format!("places:{:?}:{}", self.snap.name, target.key());
        // 印の変わらないコードの変更では世代が進まないので、短い間だけ使い回す。
        self.daemon
            .ui_cache
            .get(self.snap.generation, key, Duration::from_secs(5), || {
                serde_json::to_string(&self.read_places(target)).ok()
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn read_places(&self, target: &Target) -> Places {
        let none = Arc::default();
        let old = match target {
            Target::Ref(rev) => changes::Old::Commit(rev),
            Target::Worktree(name, root) => {
                changes::Old::Worktree(root, self.snap.codes.get(name).unwrap_or(&none))
            }
        };
        changes::places(&self.snap.root, &self.snap.code, &old)
    }

    /// 要件を指すコードを、文書の横に開くリンク。同じファイルの同じ種類の印は 1 つにまとめる。
    fn code_links(&self, doc: &str, id: &str, places: &[CodePlace]) -> Vec<Item> {
        let mut seen = BTreeSet::new();
        places
            .iter()
            .filter(|p| seen.insert((&p.path, p.test)))
            .map(|p| {
                let (kind, name) = if p.test {
                    ("test", "テスト")
                } else {
                    ("impl", "実装")
                };
                let unknown = if p.state == State::Unknown {
                    "（submodule の中なので比べられない）"
                } else {
                    ""
                };
                let keep = self.keep_query();
                Item {
                    label: format!("{name} {}{unknown}", p.path),
                    url: format!(
                        "{}{keep}{}code={}&file={}#{id}",
                        doc_url(&self.snap.prefix(), doc),
                        if keep.is_empty() { "?" } else { "&" },
                        url_encode(&format!("{kind}:{id}")),
                        url_encode(&p.path)
                    ),
                    current: false,
                }
            })
            .collect()
    }

    /// 点の要件を指す、テストと実装の数。
    fn marks(&self, point: &map::Point) -> map::Marks {
        if !point.requirement {
            return map::Marks::default();
        }
        let counts = self.count(&point.id);
        map::Marks {
            test: counts.test,
            impl_: counts.impl_,
        }
    }

    /// 地図で点を選んだ URL。
    fn map_url(&self, key: &str) -> String {
        self.url_at("/map", &[("at", Some(key))])
    }

    /// 地図の点と線と場所。すべての文書を描画するので、同じ世代の間は使い回す。
    fn map_of(&self, target: Option<&Target>) -> map::Map {
        let against = target.map(Target::key);
        let key = format!("map:{:?}:{against:?}", self.snap.name);
        self.daemon
            .ui_cache
            .get(self.snap.generation, key, Duration::from_secs(30), || {
                let (docs, gone) = self.all_documents(target);
                serde_json::to_string(&map::Map::build(&docs, &gone)).ok()
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// 描画したすべての文書と、今の版にない文書。比べる相手があれば、差分の印を付ける。
    fn all_documents(&self, target: Option<&Target>) -> (Rendered, Rendered) {
        let mut docs: Rendered = self
            .snap
            .ws
            .documents
            .iter()
            .map(|d| {
                let nodes = doc::render(&d.source, &d.path, &self.snap.root);
                (d.path.clone(), nodes)
            })
            .collect();
        let gone = target.map_or(vec![], |t| self.mark_changes(&mut docs, t));
        (docs, gone)
    }

    // owldex-impl: ui.map-diff
    /// 描画したすべての文書に差分の印を付け、今の版にない文書を返す。
    /// 要件は文書をまたいで対応付け、ほかの文書へ移っただけのものを消えて足されたものとしない。
    fn mark_changes(&self, docs: &mut Rendered, target: &Target) -> Rendered {
        let now = docs.len();
        for path in self.old_documents(target) {
            if self.snap.ws.document(&path).is_none() {
                docs.push((path, vec![]));
            }
        }
        let mut old: Vec<Vec<html::Node>> = docs
            .iter()
            .map(|(path, nodes)| {
                let (text, root) = self.old_text(target, &owldex_model::worktree_path(path));
                match (text, self.snap.ws.document(path)) {
                    // 取り込むファイルは変わりうるので、include のある文書は、同じ中身でも描画し直す。
                    (Some(text), Some(d)) if text == d.source && !text.contains("include::") => {
                        nodes.clone()
                    }
                    (Some(text), _) => doc::render(&text, path, &root),
                    (None, _) => vec![],
                }
            })
            .collect();
        // リンクの書き方の違いだけで変わったものとしないように、両方の版で同じ形にする。
        for (old, (path, new)) in old.iter_mut().zip(docs.iter_mut()) {
            for n in old.iter_mut().chain(new.iter_mut()) {
                if let html::Node::Element(e) = n {
                    doc::rebase_links(e, path, path, &BTreeMap::new(), &BTreeSet::new());
                }
            }
        }
        let mut places: BTreeMap<String, String> = BTreeMap::new();
        let mut links: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (path, n) in docs.iter() {
            for (id, (dt, dd)) in diff::requirements(n) {
                let of = links.entry(id.clone()).or_default();
                std::iter::once(&dt)
                    .chain(&dd)
                    .for_each(|e| doc::links(e, of));
                places.insert(id, path.clone());
            }
        }
        let mut old_reqs = BTreeMap::new();
        for (old, (path, _)) in old.iter().zip(docs.iter()) {
            for (id, (mut dt, mut dd)) in diff::requirements(old) {
                if let Some(now) = places.get(&id).filter(|now| *now != path) {
                    for e in std::iter::once(&mut dt).chain(&mut dd) {
                        doc::rebase_links(e, path, now, &places, &links[&id]);
                    }
                }
                old_reqs.insert(id, (dt, dd));
            }
        }
        let new_reqs = places.into_keys().collect();
        for (old, (_, new)) in old.iter().zip(docs.iter_mut()) {
            diff::mark_among(old, new, &old_reqs, &new_reqs);
            diff::unwrap_marks(new);
        }
        docs.split_off(now)
    }

    /// 比べる相手の版の、正本の文書。`docs/specs/` からのパス。
    fn old_documents(&self, target: &Target) -> Vec<String> {
        match target {
            Target::Ref(rev) => repo::files_at(&self.snap.root, rev, "docs/specs")
                .iter()
                .filter_map(|p| p.strip_prefix("docs/specs/"))
                .filter(|p| p.ends_with(".adoc"))
                .map(str::to_string)
                .collect(),
            Target::Worktree(name, _) => self
                .snap
                .specs
                .get(name)
                .map(|ws| ws.documents.iter().map(|d| d.path.clone()).collect())
                .unwrap_or_default(),
        }
    }

    /// 要件か節の、見出しと、飾った本文。`marked` は差分の印を付けた見出しと本文。
    fn contents(
        &self,
        path: &str,
        id: &str,
        requirement: bool,
        marked: Option<&(String, String)>,
        gone: bool,
    ) -> Option<(Vec<html::Node>, Vec<html::Node>)> {
        let doc = self.snap.ws.document(path);
        let (title, mut body) = match marked {
            Some((title, body)) => (doc::parse(title), doc::parse(body)),
            None => {
                let nodes = self.rendered(doc?);
                let unit = map::units(&nodes)
                    .into_iter()
                    .find(|u| u.id == id && u.requirement == requirement)?;
                let own = |ns: &[&html::Node]| -> Vec<html::Node> {
                    ns.iter().map(|n| (*n).clone()).collect()
                };
                (own(&unit.title), own(&unit.body))
            }
        };
        match doc {
            Some(doc) if !gone => {
                self.decorate(doc, &mut body);
            }
            // 消えた中身の行の番号は古い版のものなので、今の版の図などを当てはめない。
            _ => {
                self.decorate_at(path, &BTreeMap::new(), &BTreeMap::new(), &mut body);
            }
        }
        Some((title, body))
    }

    /// 選んだ点の、見出し、本文、参照している所、参照されている所。
    fn point_panel(
        &self,
        map: &map::Map,
        at: usize,
        overlay: &map::Overlay,
        target: Option<&Target>,
        hues: &BTreeMap<String, (String, u16)>,
    ) -> Option<Panel> {
        let point = &map.points[at];
        let doc = self.snap.ws.document(&point.doc);
        let gone = point.change == Some(diff::Change::Gone);
        let (title, mut body) = self.contents(
            &point.doc,
            &point.id,
            point.requirement,
            point.marked.as_ref(),
            gone,
        )?;
        let place = |path: &str, id: &str| {
            let key = &map.points[map.at_place(path, id)?].key;
            Some((self.map_url(key), key.clone()))
        };
        self.link_places(&place, &mut body, &point.doc);
        let changed = partly_changed(&body).unwrap_or_default();
        let doc_title = doc
            .and_then(|d| d.title.as_ref())
            .map_or_else(|| point.doc.clone(), |(t, _)| t.clone());
        let anchor = if point.id.is_empty() || gone {
            String::new()
        } else {
            format!("#{}", point.id)
        };
        let candidates = match overlay {
            map::Overlay::Diff(_) => map.candidates(),
            _ => BTreeMap::new(),
        };
        let candidate = candidates.get(&at);
        // 増えたか変わった要件の、指しているコード。
        let code = target
            .filter(|_| {
                let changed = [Some(diff::Change::Added), Some(diff::Change::Modified)];
                point.requirement && changed.contains(&point.change)
            })
            .map(|t| self.code_places(t).remove(&point.id).unwrap_or_default());
        let stale = code
            .as_ref()
            .filter(|p| point.change == Some(diff::Change::Modified) && changes::all_same(p));
        let class =
            |i: usize| map::mark_class(&map.points[i], i, overlay, candidates.contains_key(&i));
        let list = |name: &str, points: &[usize]| {
            html! {
                @if !points.is_empty() {
                    h3 { (name) }
                    ul .point-links {
                        @for (i, p) in points.iter().map(|i| (*i, &map.points[*i])) {
                            @let top = p.doc.split_once('/').map_or("", |(t, _)| t);
                            li {
                                a class=[class(i)] href=(self.map_url(&p.key)) data-point=(p.key)
                                    title=(self.node_title(parent(&p.doc)))
                                    style={ "--node-hue: " (hues.get(top).map_or(220, |(_, h)| *h)) } { (p.label) }
                            }
                        }
                    }
                }
            }
        };
        Some(Panel {
            tabs: vec![],
            close_url: self.url_with(&[("at", None)]),
            body: html! {
                div .point-panel {
                    @if doc.is_some() {
                        a .point-doc title="文書で開く" href={ (doc_url(&self.snap.prefix(), &point.doc)) (self.keep_query()) (anchor) } { (doc_title) }
                    } @else {
                        span .point-doc { (doc_title) }
                    }
                    h2 { @if title.is_empty() { (point.label) } @else { (PreEscaped(html::to_html(&title))) } }
                    (map::state(point, at, overlay, candidate.is_some()))
                    @if code.as_ref().is_some_and(|p| changes::unmarked(p)) { p .point-state { "コードからの印なし" } }
                    @if let Some(places) = stale {
                        h3 { "指しているコードに変更なし" }
                        ul .point-links {
                            @for c in self.code_links(&point.doc, &point.id, places) {
                                li { a .candidate href=(c.url) { (c.label) } }
                            }
                        }
                    }
                    (list("変わったか消えた参照先", candidate.map_or(&[], Vec::as_slice)))
                    @if !changed.is_empty() {
                        div .doc { (PreEscaped(html::to_html(&changed))) }
                        h3 { "全文" }
                    } @else if candidate.is_some() {
                        h3 { "本文" }
                    }
                    div .doc { (PreEscaped(html::to_html(&body))) }
                    (list("ここが参照している", &point.to))
                    (list("ここを参照している", &point.from))
                }
            },
        })
    }

    /// 本文の中のリンクのうち、地図の点か一覧の項目を指すものを、`place` の返す URL にする。
    /// `place` は、文書のパスと `id` から、URL と点の名前を返す。
    fn link_places(&self, place: &Place, nodes: &mut [html::Node], doc: &str) {
        let specs = format!("{}/specs/", self.snap.prefix());
        html::walk_mut(nodes, &mut |e| {
            if e.name != "a" {
                return;
            }
            let Some(href) = e.attr("href") else { return };
            let (path, id) = href.split_once('#').unwrap_or((href, ""));
            let path = match path.strip_prefix(&specs) {
                Some(p) => p.split('?').next().unwrap_or(p),
                None if path.is_empty() => doc,
                None => return,
            };
            let to_doc = href.starts_with('#') && !id.is_empty();
            if let Some((url, key)) = place(path, id) {
                e.set_attr("href", &url);
                e.set_attr("data-point", &key);
            } else if to_doc && self.snap.ws.document(doc).is_some() {
                // 点にしない見出しへのリンクは、このページに先がないので、文書で開く。
                let url = format!(
                    "{}{}#{id}",
                    doc_url(&self.snap.prefix(), doc),
                    self.keep_query()
                );
                e.set_attr("href", &url);
            }
        });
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
        doc.requirements()
            .map(|(id, _)| (id.to_string(), self.count(id)))
            .collect()
    }

    fn count(&self, id: &str) -> doc::Counts {
        let refs = self.snap.index.references(id);
        let count = |k: CodeRefKind| refs.code.iter().filter(|r| r.kind == k).count();
        doc::Counts {
            design: refs.specs.len(),
            test: count(CodeRefKind::Test),
            impl_: count(CodeRefKind::Impl),
        }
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
            self.snap
                .index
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
        // submodule の中は、コミットの版と比べない（git の履歴から submodule の版をたどらない）。
        let lines = match target {
            Some(Target::Ref(_)) if repo::in_submodule(&self.snap.root, current) => {
                diff::plain_lines(&text)
            }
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
        // 置き場の文書は正本ではないので、文書の横の表示を置かない。
        if owldex_model::split_place(spec_path).is_some() {
            return (links, None);
        }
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
                m.ui.pages
                    .iter()
                    .filter(|p| m.name != "database" || p.name != "er")
                    .map(move |p| {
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

    /// ノード `node` の文書で使える用語と定義。ルートから `node` までの各ノードの `index.adoc` の
    /// `== 用語` の節から集め、同じ用語は下のノードの定義を使う。
    fn terms(&self, node: &str) -> Vec<(String, String)> {
        let mut paths = vec![String::new()];
        let mut path = String::new();
        for seg in node.split('/').filter(|s| !s.is_empty()) {
            path = owldex_model::join(&path, seg);
            paths.push(path.clone());
        }
        let mut out: Vec<(String, String)> = vec![];
        for p in paths {
            let Some(d) = self.snap.ws.document(&owldex_model::join(&p, "index.adoc")) else {
                continue;
            };
            for (term, def) in prose::glossary(&d.source) {
                out.retain(|(t, _)| *t != term);
                out.push((term, def));
            }
        }
        out
    }

    /// 最上位のノード（ルートは空の名前）ごとの、名前と、参照の印に使う色相。色相は名前の順に黄金角ずつずらす。
    fn node_hues(&self) -> BTreeMap<String, (String, u16)> {
        let mut out = BTreeMap::new();
        out.insert(String::new(), (self.node_title(""), 220));
        if let Some(root) = self.snap.ws.node("") {
            for (i, c) in root.children.iter().enumerate() {
                let hue = ((i as f64 + 1.0) * 137.508).rem_euclid(360.0) as u16;
                out.insert(c.clone(), (self.node_title(c), hue));
            }
        }
        out
    }

    /// 要件を開く URL。要件を書いた文書がなければ `None`。
    fn requirement_url(&self, id: &str) -> Option<String> {
        let doc = self.snap.index.requirement(id).first()?;
        Some(format!(
            "{}/specs/{}{}#{id}",
            self.snap.prefix(),
            doc.path,
            self.keep_query()
        ))
    }

    /// プラグインの表示を HTML にする。誤りは表示の位置に短く示す。
    fn render_plugin(
        &self,
        host: &PluginHost,
        plugin: &str,
        target: &RenderTarget,
    ) -> Option<Markup> {
        let key = format!(
            "render:{:?}:{plugin:?}:{target:?}:{:?}",
            self.snap.name,
            self.keep_query()
        );
        let rendered =
            self.daemon
                .ui_cache
                .get(self.snap.generation, key, Duration::from_secs(60), || {
                    let result = host.render_shared(
                        &self.snap.root,
                        self.snap.files.clone(),
                        self.snap.ws.clone(),
                        self.snap.code.clone(),
                        self.snap.others.clone(),
                        plugin,
                        target,
                    );
                    match result {
                        Ok(Some(f)) => {
                            Some(
                                if let (
                                    RenderTarget::Page { .. },
                                    Fragment::Table(table),
                                    Some(kind),
                                ) = (target, &f, reference::Kind::of(plugin))
                                {
                                    reference::catalog(kind, table)
                                } else {
                                    fragment(host, plugin, f, &self.snap.prefix(), &|id| {
                                        self.requirement_url(id)
                                    })
                                }
                                .into_string(),
                            )
                        }
                        Ok(None) => None,
                        Err(e) => Some(html! { p .plugin-error { (e.to_string()) } }.into_string()),
                    }
                });
        rendered.map(PreEscaped)
    }

    /// 本文の中で、付随ファイルを指す `image::` とブロックのマクロを置き換える表示（行ごと）。
    fn plugin_calls(&self, doc: &owldex_model::Document) -> Vec<(usize, String, RenderTarget)> {
        let mut out = vec![];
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
        let wt_doc = owldex_model::worktree_path(&doc.path);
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
                    let resolved = match normalize(parent(&doc.path), &t) {
                        Ok(r) => r,
                        // 置き場の文書の、同じ置き場の付随ファイル。
                        Err(r)
                            if owldex_model::split_place(&doc.path)
                                .zip(owldex_model::split_place(&r))
                                .is_some_and(|((a, _), (b, _))| a == b) =>
                        {
                            r
                        }
                        Err(_) => continue,
                    };
                    (
                        plugin.clone(),
                        RenderTarget::AttachedImage(call(
                            String::new(),
                            owldex_model::worktree_path(&resolved),
                        )),
                    )
                }
                _ => continue,
            };
            out.push((b.start.line, plugin, target));
        }
        out
    }

    /// 遅延取得できる標準図表。独自 Web Components は従来どおり描画する。
    fn inline_plugins(&self, doc: &owldex_model::Document) -> BTreeMap<usize, String> {
        let Some(host) = &self.snap.host else {
            return BTreeMap::new();
        };
        let mut out = BTreeMap::new();
        // 地図の右のパネルにも本文を出すので、今のページではなく文書の URL から取る。
        let page = doc_url("", &doc.path);
        for (line, plugin, target) in self.plugin_calls(doc) {
            let markup = if self.deferred && matches!(plugin.as_str(), "diagram" | "estimate") {
                let number = line.to_string();
                let url = self.url_at(
                    &page,
                    &[
                        ("part", Some(&number)),
                        ("side", None),
                        ("code", None),
                        ("file", None),
                        ("at", None),
                    ],
                );
                let eager =
                    self.url_at(&page, &[("eager", Some("1")), ("part", None), ("at", None)]);
                Some(html! {
                    div .plugin-pending data-part-url=(url) role="status" {
                        "図表を読み込み中…"
                        noscript { a href=(eager) { "図表を表示する" } }
                    }
                })
            } else {
                self.render_plugin(host, &plugin, &target)
            };
            if let Some(m) = markup {
                out.insert(line, m.into_string());
            }
        }
        out
    }

    /// 文書上に実在するプラグイン呼び出しだけを取得できる。
    fn document_part(&self, doc: &owldex_model::Document, line: usize) -> Response {
        let Some(host) = &self.snap.host else {
            return not_found();
        };
        let Some((_, plugin, target)) = self
            .plugin_calls(doc)
            .into_iter()
            .find(|(n, plugin, _)| *n == line && matches!(plugin.as_str(), "diagram" | "estimate"))
        else {
            return not_found();
        };
        html_response(self.render_plugin(host, &plugin, &target).unwrap_or_else(
            || html! { p .plugin-error { "図表を表示する内容が返されませんでした" } },
        ))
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
        let mut f = self.base_frame(q.clone(), "", None, vec![], vec![], main, None, None);
        f.q = q;
        html_response(page::page(&f))
    }

    fn search_hits(&self, query: &Query) -> Markup {
        let state = self.daemon.lock();
        let mut indexes = BTreeMap::new();
        for w in state.worktrees.values() {
            if !w.name.is_empty() {
                indexes.insert(w.name.clone(), w.index.clone());
            }
        }
        if let Some(main) = state.worktrees.get("") {
            indexes.insert(MAIN_NAME.to_string(), main.index.clone());
        }
        drop(state);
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
                let url = format!("{}{anchor}", doc_url(&prefix_of(name), &u.path));
                let mut place = match owldex_model::split_place(&u.path) {
                    Some((p, rel)) => owldex_model::join(p, parent(rel)),
                    None => parent(&u.path).to_string(),
                };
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
        if plugin == "database" && name == "er" && m.ui.pages.iter().any(|p| p.name == "index") {
            return Redirect::temporary(
                &self.url_at("/pages/database/index", &[("db-view", Some("er"))]),
            )
            .into_response();
        }
        let Some(p) = m.ui.pages.iter().find(|p| p.name == name) else {
            return not_found();
        };
        let database = plugin == "database" && name == "index";
        let er = database && self.param("db-view") == Some("er");
        // ページでは、比べる相手を worktree だけから選ぶ。
        let target = self.target(None).ok().flatten();
        let against = match &target {
            Some(Target::Worktree(n, _)) => Some(label_of(n).to_string()),
            _ => None,
        };
        // 対象を持つ一覧・ER 図では同じノード選択を使う。
        let scoped = name == "index" && m.export_formats.iter().any(|f| f.uses_target);
        let node = if scoped {
            self.param("scope").unwrap_or_default()
        } else {
            ""
        };
        let mut nodes = BTreeMap::new();
        if scoped {
            nodes.insert(String::new(), self.node_title(""));
            for n in &self.snap.ws.nodes {
                nodes.insert(n.path.clone(), self.node_title(&n.path));
            }
            if let Some(Target::Worktree(n, _)) = &target
                && let Some(other) = Snap::take(self.daemon, n)
            {
                for n in &other.ws.nodes {
                    nodes
                        .entry(n.path.clone())
                        .or_insert_with(|| n.path.clone());
                }
            }
            if !nodes.contains_key(node) {
                return not_found();
            }
        }
        let view = if er { "er" } else { name };
        let render_name = if scoped && !node.is_empty() {
            format!("{view}/docs/specs/{node}")
        } else {
            view.to_string()
        };
        let body = self
            .render_plugin(
                &host,
                plugin,
                &RenderTarget::Page {
                    name: render_name,
                    against,
                },
            )
            .unwrap_or_else(|| html! {});
        let main = html! {
            article .doc .plugin-page .reference-page[reference::Kind::of(plugin).is_some()] .estimate-page[plugin == "estimate"] {
                header .plugin-page-head {
                    h1 { (p.title) }
                    @if scoped || database {
                        div .plugin-page-controls {
                            @if database {
                                nav .seg aria-label="データベースの表示" {
                                    a .on[!er] aria-current=[(!er).then_some("page")] href=(self.url_with(&[("db-view", None)])) { "テーブル一覧" }
                                    a .on[er] aria-current=[er.then_some("page")] href=(self.url_with(&[("db-view", Some("er"))])) { "ER 図" }
                                }
                            }
                            @if scoped {
                                label {
                                    span { "対象ノード" }
                                    select data-nav aria-label="対象ノード" {
                                        @for (path, title) in &nodes {
                                            option value=(self.url_with(&[("scope", Some(path))])) selected[path == node] {
                                                @if path.is_empty() { "全体" }
                                                @else { (path) " — " (title) }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                (body)
            }
        };
        let links = self.page_links();
        html_response(self.frame_with_diff(
            p.title.clone(),
            node,
            None,
            vec![],
            links,
            main,
            None,
            None,
            target.as_ref(),
        ))
    }

    /// `…/export/<形式>`。書き出しを呼び、ファイルを書かずに返す。
    /// 1 つならそのファイルを、複数なら `<形式>.zip` にまとめて、ダウンロードさせる。
    fn export(&self, format: &str) -> Response {
        let failed = |m: String| (StatusCode::UNPROCESSABLE_ENTITY, m).into_response();
        let Some(host) = self.snap.host.clone() else {
            return failed("プラグインを読み込めていない".to_string());
        };
        let files = match host.export(
            &self.snap.root,
            self.snap.files.as_ref().clone(),
            self.snap.ws.clone(),
            self.snap.code.clone(),
            self.snap.others.clone(),
            format,
            self.param("target"),
            self.param("against"),
        ) {
            Ok(f) => f,
            Err(e) => return failed(e.to_string()),
        };
        let (name, data) = match files.len() {
            0 => return failed("書き出すものはなかった".to_string()),
            1 => {
                let (rel, data) = files.into_iter().next().unwrap_or_default();
                (rel.rsplit('/').next().unwrap_or(&rel).to_string(), data)
            }
            _ => match crate::report::zip_export(format, files) {
                Ok(data) => (format!("{format}.zip"), data),
                Err(e) => return failed(format!("{e:#}")),
            },
        };
        let disposition = format!(
            "attachment; filename=\"{}\"; filename*=UTF-8''{}",
            name.replace(['"', '\\'], "_"),
            url_encode(&name)
        );
        (
            [
                (header::CONTENT_TYPE, content_type(&name).to_string()),
                (header::CONTENT_DISPOSITION, disposition),
            ],
            data,
        )
            .into_response()
    }

    fn shared(&self, p: &str) -> Response {
        let wt_path = format!("docs/shared/{p}");
        let content_type = content_type(p);
        if !matches!(
            content_type,
            "image/svg+xml"
                | "image/png"
                | "image/jpeg"
                | "image/gif"
                | "image/webp"
                | "text/markdown; charset=utf-8"
        ) || !self.snap.files.contains(&wt_path)
        {
            return not_found();
        }
        let shared = self.snap.root.join("docs/shared");
        let path = shared.join(p);
        let (Ok(shared), Ok(path)) = (shared.canonicalize(), path.canonicalize()) else {
            return not_found();
        };
        if !path.starts_with(shared) {
            return not_found();
        }
        match std::fs::read(path) {
            Ok(bytes) => (
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::CONTENT_SECURITY_POLICY, "sandbox"),
                ],
                bytes,
            )
                .into_response(),
            Err(_) => not_found(),
        }
    }

    /// `…/files/<パス>`。付随ファイルの表示を登録したプラグインがあればそれを、なければ中身を出す。
    fn file(&self, p: &str) -> Response {
        let wt_path = format!("docs/specs/{p}");
        if !self.snap.files.contains(&wt_path) {
            return not_found();
        }
        self.file_at(&wt_path, p, &format!("{}/files/{p}", self.snap.prefix()))
    }

    /// worktree の直下からのパス `wt_path` のファイルを出す。`p` は見出しに使う名前、`url` はこのファイルの URL。
    fn file_at(&self, wt_path: &str, p: &str, url: &str) -> Response {
        let wt_path = wt_path.to_string();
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
                    html! { img src={ (url) "?raw=1" } alt=(p); }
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
        let f = self.base_frame(title, node, doc, toc, self.page_links(), main, panel, None);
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
    ) -> Markup {
        let mut f = self.base_frame(title, node, doc, toc, links, main, panel, target);
        self.show_diff(&mut f, branch, target);
        page::page(&f)
    }

    /// 差分の設定の小窓と、比べている相手を入れる。
    fn show_diff(&self, f: &mut Frame, branch: Option<(String, bool)>, target: Option<&Target>) {
        f.diff = self.diff_menu(branch);
        f.diff_worktree = match target {
            Some(Target::Worktree(n, _)) => Some(n.clone()),
            _ => None,
        };
        f.export.against = f.diff_worktree.as_deref().map(|n| label_of(n).to_string());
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
        target: Option<&Target>,
    ) -> Frame {
        let tree = if self.reuse_tree() && target.is_none() {
            None
        } else {
            let changes = target.map(|t| self.doc_changes(t)).unwrap_or_default();
            Some(self.tree("", node, doc, &changes))
        };
        let places = if tree.is_none() {
            vec![]
        } else {
            let changes = target.map(|t| self.doc_changes(t)).unwrap_or_default();
            self.snap
                .ws
                .places
                .iter()
                .map(|p| self.place_tree(p, "", node, doc, &changes))
                .collect()
        };
        let tree_current = match doc {
            Some(p) if p.rsplit('/').next() == Some("index.adoc") => Some(self.node_url(parent(p))),
            Some(p) if p.ends_with(".adoc") => Some(format!(
                "{}{}",
                doc_url(&self.snap.prefix(), p),
                self.keep_query()
            )),
            None if self.rest.starts_with("/specs") => Some(self.node_url(node)),
            None if self.is_whole() => Some(self.whole_url()),
            _ => None,
        };
        Frame {
            title,
            worktree: self.snap.name.clone(),
            diff_worktree: None,
            crumbs: self.crumbs(node, doc),
            children: if self.is_whole() {
                vec![]
            } else {
                self.child_nodes(node)
            },
            views: vec![],
            whole: TreeItem {
                label: "全体".to_string(),
                url: self.whole_url(),
                current: self.is_whole(),
                open: false,
                changes: 0,
                items: vec![],
            },
            tree,
            places,
            tree_key: self.tree_key(),
            tree_current,
            toc,
            links,
            q: String::new(),
            prefix: self.snap.prefix(),
            diff: self.diff_menu(None),
            export: self.export_menu(node, doc),
            main,
            panel,
        }
    }

    /// 正本全体を見る地図の URL。
    fn whole_url(&self) -> String {
        format!("{}/map{}", self.snap.prefix(), self.keep_query())
    }

    /// 同じ世代・worktree・表示条件の目次はブラウザで保持する。
    fn tree_key(&self) -> String {
        let mut hash = DefaultHasher::new();
        std::process::id().hash(&mut hash);
        self.snap.generation.hash(&mut hash);
        self.snap.name.hash(&mut hash);
        self.snap.root.hash(&mut hash);
        self.keep_query().hash(&mut hash);
        format!("{:016x}", hash.finish())
    }

    fn reuse_tree(&self) -> bool {
        self.deferred
            && self.param("diff").is_none()
            && self.tree_request.is_some_and(|key| key == self.tree_key())
    }

    /// 書き出しの小窓。対象は、今の文書、今のノード、正本の全体のうち、そのページで選べるもの。
    fn export_menu(&self, node: &str, doc: Option<&str>) -> ExportMenu {
        let formats = self
            .snap
            .host
            .iter()
            .flat_map(|h| h.export_formats())
            .map(|f| ExportChoice {
                name: f.name.clone(),
                label: f.label.clone(),
                description: f.description.clone(),
                uses_target: f.uses_target,
                uses_against: f.uses_against,
            })
            .collect();
        let mut targets = vec![];
        if let Some(d) = doc.filter(|d| self.snap.ws.document(d).is_some()) {
            targets.push(("今の文書", owldex_model::worktree_path(d)));
        }
        if !node.is_empty() {
            targets.push(("今のノード", owldex_model::worktree_path(node)));
        }
        targets.push(("正本の全体", String::new()));
        ExportMenu {
            url: format!("{}/export/", self.snap.prefix()),
            formats,
            targets,
            against: None,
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

    /// ノードの名前。`index.adoc` のタイトル、なければディレクトリの名前。
    fn node_title(&self, path: &str) -> String {
        self.snap
            .ws
            .document(&owldex_model::join(path, "index.adoc"))
            .and_then(|d| d.title.as_ref().map(|(t, _)| t.clone()))
            .unwrap_or_else(|| {
                if path.is_empty() {
                    "docs/specs".to_string()
                } else {
                    path.rsplit('/').next().unwrap_or(path).to_string()
                }
            })
    }

    /// ノードの説明。`index.adoc` の `description`。
    fn node_description(&self, path: &str) -> String {
        self.snap
            .ws
            .document(&owldex_model::join(path, "index.adoc"))
            .and_then(|d| d.attributes.iter().find(|a| a.name == "description"))
            .map(|a| a.value.clone())
            .unwrap_or_default()
    }

    /// ノードを開く URL。
    fn node_url(&self, path: &str) -> String {
        let slash = if path.is_empty() { "" } else { "/" };
        format!(
            "{}/specs/{path}{slash}{}",
            self.snap.prefix(),
            self.keep_query()
        )
    }

    // owldex-impl: ui.spec-tree
    /// worktree の名前と、ルートから今のノードまでのノードのパンくずリスト。ノードはタイトルで示す。
    fn crumbs(&self, node: &str, doc: Option<&str>) -> Vec<Crumb> {
        let here = doc.map_or_else(|| node.to_string(), str::to_string);
        let whole = self.is_whole();
        let mut out = vec![Crumb {
            label: label_of(&self.snap.name).to_string(),
            tip: "worktree を切り替える",
            strong: true,
            url: None,
            menu: self
                .snap
                .worktrees
                .iter()
                .map(|(n, root)| {
                    let current = *n == self.snap.name;
                    // ほかの worktree は同じ場所を、今の worktree は正本の頭を開く。
                    let same = !current && root.join(owldex_model::worktree_path(&here)).exists();
                    let path = if same { here.clone() } else { String::new() };
                    Item {
                        label: label_of(n).to_string(),
                        url: if whole {
                            format!("{}/map", prefix_of(n))
                        } else {
                            doc_url(&prefix_of(n), &path)
                        },
                        current,
                    }
                })
                .collect(),
        }];
        if whole {
            out.push(Crumb {
                label: "全体".to_string(),
                tip: "正本の全体を見る",
                strong: false,
                url: Some(self.whole_url()),
                menu: vec![],
            });
            return out;
        }
        if let Some((place, rel)) = owldex_model::split_place(node) {
            let mut path = String::new();
            out.push(Crumb {
                label: place.to_string(),
                tip: "置き場を開く",
                strong: false,
                url: Some(format!("{}/places/{place}/", self.snap.prefix())),
                menu: vec![],
            });
            for seg in rel.split('/').filter(|s| !s.is_empty()) {
                path = owldex_model::join(&path, seg);
                out.push(Crumb {
                    label: seg.to_string(),
                    tip: "ディレクトリを開く",
                    strong: false,
                    url: Some(format!("{}/places/{place}/{path}/", self.snap.prefix())),
                    menu: vec![],
                });
            }
            return out;
        }
        if !self.snap.ws.has_specs {
            return out;
        }
        let mut path = String::new();
        out.push(Crumb {
            label: self.node_title(""),
            tip: "ノードを開く",
            strong: false,
            url: Some(self.node_url("")),
            menu: vec![],
        });
        for seg in node.split('/').filter(|s| !s.is_empty()) {
            path = owldex_model::join(&path, seg);
            out.push(Crumb {
                label: self.node_title(&path),
                tip: "ノードを開く",
                strong: false,
                url: Some(self.node_url(&path)),
                menu: vec![],
            });
        }
        out
    }

    /// パンくずリストの末尾のボタンで開く、今のノードの下のノード。
    fn child_nodes(&self, node: &str) -> Vec<Item> {
        self.snap
            .ws
            .node(node)
            .map(|n| {
                n.children
                    .iter()
                    .map(|c| {
                        let p = owldex_model::join(node, c);
                        Item {
                            label: self.node_title(&p),
                            url: self.node_url(&p),
                            current: false,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    // owldex-impl: ui.spec-tree
    /// 正本の目次。`doc` は開いている文書、`node` は開いているノード。`changes` は文書ごとの変更の数。
    fn tree(
        &self,
        path: &str,
        node: &str,
        doc: Option<&str>,
        changes: &BTreeMap<String, usize>,
    ) -> TreeItem {
        let ws = &self.snap.ws;
        let index = owldex_model::join(path, "index.adoc");
        let on_specs = self.rest.starts_with("/specs");
        let current = doc == Some(index.as_str()) || (on_specs && doc.is_none() && node == path);
        let open = path.is_empty() || node == path || node.starts_with(&format!("{path}/"));
        let mut items = vec![];
        let mut total = changes.get(&index).copied().unwrap_or(0);
        if let Some(n) = ws.node(path) {
            for f in n
                .files
                .iter()
                .filter(|f| f.ends_with(".adoc") && *f != "index.adoc")
            {
                let p = owldex_model::join(path, f);
                let label = ws
                    .document(&p)
                    .and_then(|d| d.title.as_ref().map(|(t, _)| t.clone()))
                    .unwrap_or_else(|| f.clone());
                let c = changes.get(&p).copied().unwrap_or(0);
                total += c;
                items.push(TreeItem {
                    label,
                    url: format!("{}/specs/{p}{}", self.snap.prefix(), self.keep_query()),
                    current: doc == Some(p.as_str()),
                    open: false,
                    changes: c,
                    items: vec![],
                });
            }
            for c in &n.children {
                let child = self.tree(&owldex_model::join(path, c), node, doc, changes);
                total += child.changes;
                items.push(child);
            }
        }
        TreeItem {
            label: self.node_title(path),
            url: self.node_url(path),
            current,
            open,
            changes: total,
            items,
        }
    }

    // owldex-impl: ui.spec-tree
    /// 文書の置き場の目次。`path` は置き場の中のディレクトリ。置き場には index の文書がないので、ディレクトリは名前で示す。
    fn place_tree(
        &self,
        place: &owldex_model::Place,
        path: &str,
        node: &str,
        doc: Option<&str>,
        changes: &BTreeMap<String, usize>,
    ) -> TreeItem {
        let here = place.doc_path(path);
        let url = format!(
            "{}/places/{}/{}",
            self.snap.prefix(),
            place.name,
            if path.is_empty() {
                String::new()
            } else {
                format!("{path}/")
            }
        );
        let inside = |p: &str| p == here || p.starts_with(&format!("{here}/"));
        let open = node == here || inside(node) || doc.is_some_and(inside);
        let mut items = vec![];
        let mut total = 0;
        if let Some(n) = place.node(path) {
            for f in n.files.iter().filter(|f| f.ends_with(".adoc")) {
                let p = place.doc_path(&owldex_model::join(path, f));
                let label = self
                    .snap
                    .ws
                    .document(&p)
                    .and_then(|d| d.title.as_ref().map(|(t, _)| t.clone()))
                    .unwrap_or_else(|| f.clone());
                let c = changes.get(&p).copied().unwrap_or(0);
                total += c;
                items.push(TreeItem {
                    label,
                    url: format!("{}{}", doc_url(&self.snap.prefix(), &p), self.keep_query()),
                    current: doc == Some(p.as_str()),
                    open: false,
                    changes: c,
                    items: vec![],
                });
            }
            for c in &n.children {
                let child =
                    self.place_tree(place, &owldex_model::join(path, c), node, doc, changes);
                total += child.changes;
                items.push(child);
            }
        }
        TreeItem {
            label: if path.is_empty() {
                place.name.clone()
            } else {
                path.rsplit('/').next().unwrap_or(path).to_string()
            },
            url,
            current: doc.is_none() && node == here,
            open,
            changes: total,
            items,
        }
    }

    /// 文書ごとの、比べる相手からの変更の数（行の比べで、続いて変わった行のまとまりの数）。
    fn doc_changes(&self, target: &Target) -> BTreeMap<String, usize> {
        let key = format!("diff-counts:{:?}:{:?}", self.snap.name, target.key());
        self.daemon
            .ui_cache
            .get(self.snap.generation, key, Duration::from_secs(30), || {
                serde_json::to_string(&self.compute_doc_changes(target)).ok()
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn compute_doc_changes(&self, target: &Target) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for d in self
            .snap
            .ws
            .documents
            .iter()
            .chain(self.snap.ws.place_documents())
        {
            let (old, _) = self.old_text(target, &owldex_model::worktree_path(&d.path));
            let n = diff::change_count(old.as_deref().unwrap_or(""), &d.source);
            if n > 0 {
                out.insert(d.path.clone(), n);
            }
        }
        out
    }
}

/// 本文の一部だけが変わったなら、変わったブロック。
fn partly_changed(body: &[html::Node]) -> Option<Vec<html::Node>> {
    let partly = body
        .iter()
        .any(|n| matches!(n, html::Node::Element(e) if diff::change_of(e).is_none()));
    let blocks = if partly {
        diff::marked_blocks(body)
    } else {
        vec![]
    };
    (!blocks.is_empty()).then_some(blocks)
}

/// 文書の頭の、題と属性。
fn head_of(d: &owldex_model::Document) -> Vec<(String, String)> {
    let title = d
        .title
        .iter()
        .map(|(t, _)| ("文書の題".to_string(), t.clone()));
    let attributes = d.attributes.iter().map(|a| {
        let name = match a.name.as_str() {
            "description" => "文書の説明",
            n => n,
        };
        (name.to_string(), a.value.clone())
    });
    title.chain(attributes).collect()
}

pub(crate) fn collect_calls<'a>(blocks: &'a [Block], out: &mut Vec<&'a Block>) {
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
fn fragment(
    host: &PluginHost,
    plugin: &str,
    f: Fragment,
    prefix: &str,
    req_url: part::RequirementUrl,
) -> Markup {
    match f {
        Fragment::Markup(m) => html! { div .plugin-markup { (PreEscaped(m)) } },
        Fragment::Table(t) => part::table(&t, req_url),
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
                    script type="module" src={ (prefix) "/plugins/" (plugin) "/" (s) } {}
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
    let rows: [(&str, &str); 10] = [
        ("語", "本文に部分一致で含む"),
        ("\"空白を含む語句\"", "本文に語句をそのまま含む"),
        ("-語", "本文に含むものを除く。どの条件にも付けられる"),
        (
            "kind:requirement",
            "要件、節（section）、文書（document）のどれを返すか",
        ),
        ("under:<ノードのパス>", "ノードのパスの前方一致"),
        (
            "in:specs",
            "正本だけを探す。in:wiki のように文書の置き場の名前で、その置き場だけを探す",
        ),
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
