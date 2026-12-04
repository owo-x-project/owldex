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
    pub toc: Vec<TocEntry>,
    /// プラグインのページと、文書の横の表示への入り口。
    pub links: Vec<Item>,
    pub q: String,
    pub prefix: String,
    pub diff: DiffMenu,
    pub main: Markup,
    pub panel: Option<Panel>,
}

/// パンくずリストの 1 項目と、押すと開く、同じ階層のほかの項目。
pub struct Crumb {
    pub label: String,
    pub tip: &'static str,
    pub strong: bool,
    pub menu: Vec<Item>,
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

/// 右のパネル。
pub struct Panel {
    pub tabs: Vec<Item>,
    pub close_url: String,
    pub body: Markup,
}

pub fn page(f: &Frame) -> Markup {
    let diff_wt = f.diff_worktree.clone();
    html! {
        (DOCTYPE)
        html lang="ja" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (f.title) }
                link rel="stylesheet" href="/assets/app.css";
                script src="/assets/idiomorph.js" defer {}
                script src="/assets/highlight.js" defer {}
                script src="/assets/app.js" defer {}
            }
            body data-worktree=(f.worktree) data-diff-worktree=[diff_wt] {
                div #edge aria-hidden="true" {}
                nav #side aria-label="目次" {
                    @for t in &f.toc {
                        a class={ "toc l" (t.level) } href={ "#" (t.id) } { (t.title) }
                    }
                    @if !f.links.is_empty() {
                        div .gap {}
                        @for l in &f.links {
                            a .current[l.current] href=(l.url) { (l.label) }
                        }
                    }
                }
                header #bar {
                    div .left {
                        button #side-toggle .ib type="button" aria-label="目次" title="目次" { (PreEscaped(icons::SIDEBAR)) }
                        nav .crumbs aria-label="場所" {
                            @for (i, c) in f.crumbs.iter().enumerate() {
                                @if i > 0 { span .sep aria-hidden="true" { "/" } }
                                button .crumb .strong[c.strong] type="button" title=(c.tip) popovertarget={ "crumb-" (i) } { (c.label) }
                                div .pop .menu id={ "crumb-" (i) } popover {
                                    @for m in &c.menu {
                                        a .current[m.current] href=(m.url) { (m.label) }
                                    }
                                }
                            }
                        }
                    }
                    div .right {
                        form .search action={ (f.prefix) "/search" } role="search" {
                            label {
                                (PreEscaped(icons::SEARCH))
                                input #q name="q" type="search" value=(f.q) autocomplete="off" aria-label="検索"
                                    title="語は空白で区切って AND。-語 で除く、\"…\" で語句、kind: under: refs: has: worktree: で絞る。? だけで条件の一覧";
                            }
                            div #results .pop hidden {}
                        }
                        button .ib .diff-btn .on[f.diff.on] type="button" aria-label="差分" title="差分" popovertarget="diff-menu" { (PreEscaped(icons::DIFF)) }
                        (diff_menu(&f.diff))
                    }
                }
                div #body {
                    main #main { (f.main) }
                    div #sep role="separator" aria-orientation="vertical" title="幅を変える" {}
                    (panel(f.panel.as_ref()))
                }
            }
        }
    }
}

fn diff_menu(d: &DiffMenu) -> Markup {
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
            div .seg .dim[!d.on] {
                a .on[!d.source] href=(d.render_url) { "描画" }
                a .on[d.source] href=(d.source_url) { "ソース" }
            }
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
