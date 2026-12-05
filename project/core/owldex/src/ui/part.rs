//! 標準の部品（表と図）の HTML。動き（並べ替え、絞り込み、行を開く、拡大と移動）は `app.js` が足す。

use maud::{Markup, PreEscaped, html};
use owldex_plugin_host::table::{Cell, Column, Table};

use super::icons;

/// 絞り込みの欄を置く、行の数の下限（これを超えたら置く）。
const FILTER_ROWS: usize = 10;

/// 折り返さない列の、セルの文字の数の上限。これより長いセルのない列は折り返さない。
const NOWRAP_CHARS: usize = 12;

/// 要件の ID から、その要件を開く URL。
pub type RequirementUrl<'a> = &'a dyn Fn(&str) -> Option<String>;

/// 列ごとに、どのセルも短くて折り返さない列か。
fn nowrap_columns(t: &Table) -> Vec<bool> {
    let mut longest = vec![0usize; t.columns.len()];
    let mut see = |cells: &[Cell]| {
        for (j, c) in cells.iter().enumerate() {
            if let Some(l) = longest.get_mut(j) {
                *l = (*l).max(c.display(t.columns.get(j)).chars().count());
            }
        }
    };
    for g in &t.groups {
        for r in &g.rows {
            see(&r.cells);
        }
        if let Some(s) = &g.subtotal {
            see(s);
        }
    }
    for total in &t.totals {
        see(total);
    }
    longest.iter().map(|l| *l <= NOWRAP_CHARS).collect()
}

// owldex-impl: ui.no-requirement-ids
// owldex-impl: ui.standard-table
/// 表。表の前に置く文を 1 行ずつ段落にし、合計の行を見出しの直後の `<tbody>` に置き、まとまりごとに `<tbody>` を分け、
/// 名前の行、行（内訳があればその直後に閉じた内訳の行）、小計の行を並べる。行の並べ替えに使う値は `data-sort`、
/// 描き直しで開いた行を見分ける最初のセルの文字は `data-key` に入れる。どのセルも短い列は折り返さない。
pub fn table(t: &Table, req_url: RequirementUrl) -> Markup {
    let width = t.columns.len().max(1);
    let rows: usize = t.groups.iter().map(|g| g.rows.len()).sum();
    let nowrap = nowrap_columns(t);
    let cell = |c: &Cell, column: Option<&Column>, j: usize, toggle: bool| {
        cell(
            c,
            column,
            nowrap.get(j).copied().unwrap_or(false),
            toggle,
            req_url,
        )
    };
    html! {
        div .std-table {
            @for l in &t.lead {
                p .std-lead { (l) }
            }
            @if rows > FILTER_ROWS {
                input .std-filter type="search" placeholder="絞り込む" aria-label="表を絞り込む";
            }
            table {
                thead {
                    tr {
                        @for (i, c) in t.columns.iter().enumerate() {
                            th class=[c.numeric.then_some("num")] data-col=(i) title="押すたびに昇順、降順、元の順" {
                                (c.heading)
                            }
                        }
                    }
                }
                @if !t.totals.is_empty() {
                    tbody .std-totals {
                        @for total in &t.totals {
                            tr .std-total {
                                @for (j, c) in total.iter().enumerate() {
                                    (cell(c, t.columns.get(j), j, false))
                                }
                            }
                        }
                    }
                }
                @for g in &t.groups {
                    tbody .std-group data-name=(g.name) {
                        @if !g.name.is_empty() {
                            tr .std-group-name { th colspan=(width) { (g.name) } }
                        }
                        @for (i, r) in g.rows.iter().enumerate() {
                            @let key = r.cells.first().map(|c| c.display(t.columns.first())).unwrap_or_default();
                            tr .std-row .has-detail[r.detail.is_some()] data-i=(i) data-key=(key) {
                                @for (j, c) in r.cells.iter().enumerate() {
                                    (cell(c, t.columns.get(j), j, j == 0 && r.detail.is_some()))
                                }
                            }
                            @if let Some(d) = &r.detail {
                                tr .std-detail hidden {
                                    td colspan=(width) {
                                        table {
                                            thead {
                                                tr {
                                                    @for c in &d.columns {
                                                        th class=[c.numeric.then_some("num")] { (c.heading) }
                                                    }
                                                }
                                            }
                                            tbody {
                                                @for dr in &d.rows {
                                                    tr {
                                                        @for (j, c) in dr.iter().enumerate() {
                                                            (self::cell(c, d.columns.get(j), false, false, req_url))
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        @if let Some(sub) = &g.subtotal {
                            tr .std-subtotal {
                                @for (j, c) in sub.iter().enumerate() {
                                    (cell(c, t.columns.get(j), j, false))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 1 つのセル。数値は右に寄せ、列に決めた小数の桁数で示す。要件は見出しを要件へのリンクにし、ID をコピーするボタンを添える。
fn cell(
    c: &Cell,
    column: Option<&Column>,
    nowrap: bool,
    toggle: bool,
    req_url: RequirementUrl,
) -> Markup {
    let numeric = matches!(c, Cell::Number(_)) || column.is_some_and(|c| c.numeric);
    let sort = match c {
        Cell::Number(n) => n.to_string(),
        c => c.display(column),
    };
    let class = match (c, numeric, nowrap) {
        (Cell::Requirement { .. }, _, _) => Some("req-cell"),
        (_, true, _) => Some("num"),
        (_, false, true) => Some("nw"),
        _ => None,
    };
    html! {
        td class=[class] data-sort=(sort) {
            @if toggle {
                span .std-toggle aria-hidden="true" {}
            }
            @match c {
                Cell::Link { text, href } => a href=(href) { (text) },
                Cell::Requirement { id, heading } => {
                    @match req_url(id) {
                        Some(url) => a href=(url) { (heading) },
                        None => (heading),
                    }
                    button .req-id type="button" data-copy=(id) title="ID をコピーする" aria-label="ID をコピーする" { (PreEscaped(icons::COPY)) }
                }
                c => (c.display(column)),
            }
        }
    }
}

// owldex-impl: ui.standard-diagram
/// 図。プラグインの返した SVG をそのまま埋め込み、拡大と移動は `app.js` が中の層に施す。
/// 右上に、拡大と移動ができると分かるよう、縮小、倍率、拡大、元に戻すのボタンと、移動の印を置く。
pub fn diagram(svg: &str) -> Markup {
    html! {
        div .std-diagram title="Ctrl か ⌘ を押しながらホイールで拡大、ドラッグで移動、ダブルクリックで元に戻す" {
            div .std-diagram-view { (PreEscaped(svg)) }
            div .std-diagram-tools {
                span .std-diagram-hint title="ドラッグで移動" { (PreEscaped(icons::MOVE)) "ドラッグで移動" }
                button .ib type="button" data-zoom="out" aria-label="縮小" title="縮小" { (PreEscaped(icons::MINUS)) }
                span .std-diagram-scale aria-live="polite" { "100%" }
                button .ib type="button" data-zoom="in" aria-label="拡大" title="拡大（Ctrl か ⌘ を押しながらホイールでも）" { (PreEscaped(icons::PLUS)) }
                button .ib type="button" data-zoom="reset" aria-label="元に戻す" title="元に戻す（ダブルクリックでも）" { (PreEscaped(icons::FIT)) }
            }
        }
    }
}
