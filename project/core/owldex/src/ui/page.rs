//! 画面の枠（上の帯、左のサイドバー、本文、右のパネル）を作る。

use maud::{DOCTYPE, Markup, PreEscaped, html};

use super::{
    diff::{Line, Tag},
    doc::TocEntry,
    icons,
};

/// 画面に出すもの。
pub struct Frame {
    pub title: String,
    /// 今の worktree の名前（メインの worktree は空）。
    pub worktree: String,
    /// 比べている相手が worktree なら、その名前（メインの worktree は空）。
    pub diff_worktree: Option<String>,
    pub crumbs: Vec<Crumb>,
    /// パンくずリストの末尾のボタンで開く、下のノード。
    pub children: Vec<Item>,
    /// 上の帯で切り替える、正本全体の見せ方。
    pub views: Vec<Item>,
    /// 正本全体を開く、目次の一番上の項目。
    pub whole: TreeItem,
    /// 正本の目次。ルートのノード。
    pub tree: Option<TreeItem>,
    /// 文書の置き場ごとの目次。正本の目次の下に並べる。
    pub places: Vec<TreeItem>,
    pub tree_key: String,
    pub tree_current: Option<String>,
    /// 開いている文書の見出し。目次の中の、開いている文書の下に置く。
    pub toc: Vec<TocEntry>,
    /// プラグインのページと、文書の横の表示への入り口。
    pub links: Vec<Item>,
    pub q: String,
    pub prefix: String,
    pub diff: DiffMenu,
    pub export: ExportMenu,
    pub main: Markup,
    pub panel: Option<Panel>,
}

/// パンくずリストの 1 項目。`url` があればリンクに、なければ押すと `menu` を開くボタンにする。
pub struct Crumb {
    pub label: String,
    pub tip: &'static str,
    pub strong: bool,
    pub url: Option<String>,
    pub menu: Vec<Item>,
}

/// 正本の目次の 1 項目（ノードか文書）。ノードの `items` は、ノードの文書（`index.adoc` を除く）と下のノード。
pub struct TreeItem {
    pub label: String,
    pub url: String,
    /// 開いている文書か、ノードなら `index.adoc` を開いているか。
    pub current: bool,
    /// 開いている場所を含むノード。
    pub open: bool,
    /// 差分を出しているときの変更の数。ノードは下のものを合わせた数。
    pub changes: usize,
    pub items: Vec<TreeItem>,
}

pub struct Item {
    pub label: String,
    pub url: String,
    pub current: bool,
}

/// 差分の設定の小窓。
pub struct DiffMenu {
    pub on: bool,
    pub branch: String,
    /// 差分を出していないときにスイッチで移る先。出しているときは消す先。
    pub toggle_url: String,
    /// 比べる相手の名前、説明、選んだときの URL。
    pub targets: Vec<(String, &'static str, String, bool)>,
    pub render_url: String,
    pub source_url: String,
    pub source: bool,
}

/// 書き出しの小窓。
pub struct ExportMenu {
    /// `…/export/` までの URL。
    pub url: String,
    pub formats: Vec<ExportChoice>,
    /// 書き出す対象の名前と、worktree の直下からのパス（正本の全体は空）。
    pub targets: Vec<(&'static str, String)>,
    /// 比べている相手が worktree なら、その名前（メインの worktree は `main`）。
    pub against: Option<String>,
}

/// 小窓で選べる書き出しの形式。
pub struct ExportChoice {
    pub name: String,
    pub label: String,
    pub description: String,
    pub uses_target: bool,
    pub uses_against: bool,
}

/// 右のパネル。
pub struct Panel {
    pub tabs: Vec<Item>,
    pub close_url: String,
    pub body: Markup,
}

/// 選んだ表示（`owldex.theme` に `light` か `dark`）があればそれを、なければ OS の設定を `data-theme` にする。
/// 選んでいない間は、OS の設定が変わったら追う。
const THEME_SCRIPT: &str = "(()=>{const r=document.documentElement,m=matchMedia('(prefers-color-scheme: dark)');\
const pick=()=>{let t=null;try{t=localStorage.getItem('owldex.theme')}catch{}return t==='light'||t==='dark'?t:(m.matches?'dark':'light')};\
r.dataset.theme=pick();m.addEventListener('change',()=>{r.dataset.theme=pick()})})()";

/// 同梱した書体のディレクトリ。
const FONT_CSS: [&str; 3] = [
    "noto-sans-jp-5.3.1",
    "noto-serif-jp-5.3.1",
    "jetbrains-mono-5.3.0",
];

pub fn page(f: &Frame) -> Markup {
    let diff_wt = f.diff_worktree.clone();
    html! {
        (DOCTYPE)
        html lang="ja" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (f.title) }
                // 色を描く前に、選んだ表示か OS の設定に合わせて data-theme を付ける。
                script { (PreEscaped(THEME_SCRIPT)) }
                // 同梱した和文、明朝、等幅の書体。文字の範囲ごとに分けたファイルのうち、使う分だけを読む。
                @for font in FONT_CSS {
                    link rel="stylesheet" href={ "/assets/fonts/" (font) "/wght.css" };
                }
                link rel="stylesheet" href="/assets/app.css";
                script src="/assets/idiomorph.js" defer {}
                script src="/assets/highlight.js" defer {}
                script src="/assets/app.js" defer {}
            }
            body data-worktree=(f.worktree) data-diff-worktree=[diff_wt] {
                div #edge aria-hidden="true" {}
                nav #side aria-label="目次" {
                    div #spec-tree .tree data-tree-key=(f.tree_key) data-tree-current=[f.tree_current.as_deref()] data-tree-partial[f.tree.is_none()] {
                        @if let Some(tree) = &f.tree {
                            div .tree-item { (tree_link(&f.whole)) }
                            div .tree-item { (tree_link(tree)) (tree_toc(tree, &f.toc)) }
                            @for i in &tree.items {
                                (tree_item(i, &f.toc))
                            }
                            @for p in &f.places {
                                div .gap {}
                                (tree_item(p, &f.toc))
                            }
                        } @else {
                            (toc_markup(&f.toc))
                        }
                    }
                    div #side-links {
                        @if !f.links.is_empty() {
                            div .gap {}
                            @for l in &f.links {
                                a .current[l.current] href=(l.url) { (l.label) }
                            }
                        }
                    }
                }
                header #bar {
                    div .left {
                        button #side-toggle .ib type="button" aria-label="目次" title="目次" { (PreEscaped(icons::SIDEBAR)) }
                        nav .crumbs aria-label="場所" {
                            @for (i, c) in f.crumbs.iter().enumerate() {
                                @if i > 0 { span .sep aria-hidden="true" { "/" } }
                                @if let Some(url) = &c.url {
                                    a .crumb .strong[c.strong] href=(url) title=(c.tip) { (c.label) }
                                } @else {
                                    button .crumb .strong[c.strong] type="button" title=(c.tip) popovertarget={ "crumb-" (i) } { (c.label) }
                                    div .pop .menu id={ "crumb-" (i) } popover {
                                        @for m in &c.menu {
                                            a .current[m.current] href=(m.url) { (m.label) }
                                        }
                                    }
                                }
                            }
                            @if !f.children.is_empty() {
                                button .ib .crumb-more type="button" aria-label="下のノード" title="下のノード" popovertarget="crumb-children" { (PreEscaped(icons::CHEVRON)) }
                                div .pop .menu #crumb-children popover {
                                    @for m in &f.children {
                                        a href=(m.url) { (m.label) }
                                    }
                                }
                            }
                        }
                    }
                    div .right {
                        @if !f.views.is_empty() {
                            nav .seg .views aria-label="表示" {
                                @for v in &f.views {
                                    a .on[v.current] aria-current=[v.current.then_some("page")] href=(v.url) { (v.label) }
                                }
                            }
                        }
                        form .search action={ (f.prefix) "/search" } role="search" {
                            label {
                                (PreEscaped(icons::SEARCH))
                                input #q name="q" type="search" value=(f.q) autocomplete="off" aria-label="検索"
                                    title="語は空白で区切って AND。-語 で除く、\"…\" で語句、kind: under: in: refs: has: worktree: で絞る。? だけで条件の一覧";
                            }
                            div #results .pop hidden {}
                        }
                        button #theme-toggle .ib type="button" aria-label="明るい表示と暗い表示を切り替える" title="明るい表示と暗い表示を切り替える" {
                            span .theme-light { (PreEscaped(icons::MOON)) }
                            span .theme-dark { (PreEscaped(icons::SUN)) }
                        }
                        @if !f.export.formats.is_empty() {
                            button .ib type="button" aria-label="書き出し" title="書き出し" popovertarget="export-menu" { (PreEscaped(icons::DOWNLOAD)) }
                            (export_menu(&f.export))
                        }
                        button .ib .diff-btn .on[f.diff.on] type="button" aria-label="差分" title="差分" popovertarget="diff-menu" { (PreEscaped(icons::DIFF)) }
                        (diff_menu(&f.diff, f.views.is_empty()))
                    }
                }
                div #body {
                    div #main-region {
                        main #main { (f.main) }
                        (navigation_loading("main-loading"))
                    }
                    div #sep role="separator" aria-orientation="vertical" title="幅を変える" {}
                    (panel(f.panel.as_ref()))
                }
            }
        }
    }
}

/// 目次の 1 項目のリンク。
fn tree_link(t: &TreeItem) -> Markup {
    html! {
        a .tree-link .current[t.current] href=(t.url) {
            span .label { (t.label) }
            @if t.changes > 0 { span .chg title="変更の数" { (t.changes) } }
        }
    }
}

/// 開いている文書なら、その見出し。
fn tree_toc(t: &TreeItem, toc: &[TocEntry]) -> Markup {
    if t.current {
        toc_markup(toc)
    } else {
        html! {}
    }
}

fn toc_markup(toc: &[TocEntry]) -> Markup {
    html! {
        @if !toc.is_empty() {
            div .toc {
                @for e in toc {
                    a class={ "l" (e.level) } href={ "#" (e.id) } {
                        span .label { (e.title) }
                        @if e.changes > 0 { span .chg title="変更の数" { (e.changes) } }
                    }
                }
            }
        }
    }
}

/// 目次の 1 項目。中身のあるノードは開閉できるようにし、開いている場所を含むノードは開いておく。
fn tree_item(t: &TreeItem, toc: &[TocEntry]) -> Markup {
    html! {
        @if t.items.is_empty() {
            div .tree-item { (tree_link(t)) (tree_toc(t, toc)) }
        } @else {
            details .tree-item open[t.open] {
                summary { (tree_link(t)) }
                (tree_toc(t, toc))
                div .tree-items {
                    @for i in &t.items {
                        (tree_item(i, toc))
                    }
                }
            }
        }
    }
}

/// `source` なら、描画とソースを切り替えられる。
fn diff_menu(d: &DiffMenu, source: bool) -> Markup {
    html! {
        div #diff-menu .pop .diff-menu popover {
            div .row {
                span { "差分" }
                a .switch .on[d.on] role="switch" aria-checked=(if d.on { "true" } else { "false" }) aria-label="差分" href=(d.toggle_url) {
                    span .knob {}
                }
            }
            div .row .target .dim[!d.on] {
                span .branch { (d.branch) }
                (PreEscaped(icons::ARROW))
                select data-nav aria-label="比べる相手" title="比べる相手" {
                    @for (name, tip, url, selected) in &d.targets {
                        option value=(url) title=(tip) selected[*selected] { (name) }
                    }
                }
            }
            @if source {
                div .seg .dim[!d.on] {
                    a .on[!d.source] href=(d.render_url) { "描画" }
                    a .on[d.source] href=(d.source_url) { "ソース" }
                }
            }
        }
    }
}

fn export_menu(m: &ExportMenu) -> Markup {
    let first = m.formats.first();
    html! {
        div #export-menu .pop .export-menu popover data-url=(m.url) {
            div .row {
                span { "書き出すもの" }
                select name="format" aria-label="書き出すもの" title=[first.map(|f| &f.description)] {
                    @for f in &m.formats {
                        option value=(f.name) title=(f.description) data-target[f.uses_target] data-against[f.uses_against] { (f.label) }
                    }
                }
            }
            div .row .export-target hidden[!first.is_some_and(|f| f.uses_target)] {
                span { "対象" }
                select name="target" aria-label="書き出す対象" {
                    @for (label, path) in &m.targets {
                        option value=(path) { (label) }
                    }
                }
            }
            @if let Some(a) = &m.against {
                div .row .export-against data-against=(a) hidden[!first.is_some_and(|f| f.uses_against)] {
                    span .against { (a) " と比べる" }
                }
            }
            p .export-error role="alert" hidden {}
            button .export-go type="button" { "書き出す" }
        }
    }
}

fn navigation_loading(id: &str) -> Markup {
    html! {
        div id=(id) .navigation-loading role="status" {
            span .navigation-spinner aria-hidden="true" {}
            "読み込み中…"
        }
    }
}

fn panel(p: Option<&Panel>) -> Markup {
    html! {
        aside #panel .open[p.is_some()] aria-label="横のパネル" {
            @if let Some(p) = p {
                div .panel-inner {
                    div .panel-head {
                        div .tabs {
                            @for t in &p.tabs {
                                a .current[t.current] href=(t.url) { (t.label) }
                            }
                        }
                        a .ib .close href=(p.close_url) aria-label="閉じる" title="閉じる" { (PreEscaped(icons::CLOSE)) }
                    }
                    div .panel-body { (p.body) }
                }
            }
            (navigation_loading("panel-loading"))
        }
    }
}

/// 行の並びを、行の番号と一緒にコードとして出す。行の印は `data-lines` に、
/// 目立たせる行は `data-focus` に入れ、色分けのあとに UI が別の層で付ける。
pub fn code(lines: &[Line], lang: &str, focus: &[usize]) -> Markup {
    let marks: String = lines.iter().map(|l| l.tag.code()).collect();
    let has_marks = lines.iter().any(|l| l.tag != Tag::Same);
    // 目立たせる行は、新しい版の行の番号から、並びの中の位置にする。
    let focus_at: Vec<String> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.number.is_some_and(|n| focus.contains(&n)))
        .map(|(i, _)| i.to_string())
        .collect();
    let numbers: String = lines
        .iter()
        .map(|l| l.number.map(|n| n.to_string()).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    let text: String = lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let class = if lang.is_empty() {
        String::new()
    } else {
        format!("language-{lang}")
    };
    html! {
        div .code {
            pre .gutter aria-hidden="true" { (numbers) }
            pre .src data-lines=[has_marks.then_some(&marks)] data-focus=[(!focus_at.is_empty()).then(|| focus_at.join(","))] {
                code class=(class) { (text) }
            }
        }
    }
}

/// ファイルの拡張子から、highlight.js の言語の名前。分からなければ空（推定させる）。
pub fn language(path: &str) -> &'static str {
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    match ext {
        "rs" => "rust",
        "toml" | "ini" => "ini",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "tsx" => "typescript",
        "py" => "python",
        "sh" | "bash" => "bash",
        "json" | "jsonl" => "json",
        "yaml" | "yml" => "yaml",
        "md" => "markdown",
        "html" | "xml" | "svg" => "xml",
        "css" => "css",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "c" | "h" => "c",
        "cpp" | "cc" | "hpp" => "cpp",
        "cs" => "csharp",
        "rb" => "ruby",
        "swift" => "swift",
        "sql" => "sql",
        "lua" => "lua",
        "php" => "php",
        "adoc" | "wit" | "txt" | "d2" => "plaintext",
        _ => "",
    }
}
