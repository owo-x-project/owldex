//! 標準の部品（表と図）の HTML。動き（並べ替え、絞り込み、行を開く、拡大と移動）は `app.js` が足す。

use maud::{Markup, PreEscaped, html};
use owldex_plugin_host::table::{Cell, Column, Table};

/// 絞り込みの欄を置く、行の数の下限（これを超えたら置く）。
const FILTER_ROWS: usize = 10;

// owldex-impl: ui.standard-table
/// 表。表の前に置く文を 1 行ずつ段落にし、まとまりごとに `<tbody>` を分け、名前の行、行（内訳があればその直後に閉じた内訳の行）、
/// 小計の行を並べ、合計の行は `<tfoot>` に置く。行の並べ替えに使う値は `data-sort`、
/// 描き直しで開いた行を見分ける最初のセルの文字は `data-key` に入れる。
pub fn table(t: &Table) -> Markup {
    let width = t.columns.len().max(1);
    let rows: usize = t.groups.iter().map(|g| g.rows.len()).sum();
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
                @for g in &t.groups {
                    tbody .std-group data-name=(g.name) {
                        @if !g.name.is_empty() {
                            tr .std-group-name { th colspan=(width) { (g.name) } }
                        }
                        @for (i, r) in g.rows.iter().enumerate() {
                            @let key = r.cells.first().map(|c| c.display(t.columns.first())).unwrap_or_default();
                            tr .std-row .has-detail[r.detail.is_some()] data-i=(i) data-key=(key) {
                                @for (j, c) in r.cells.iter().enumerate() {
                                    (cell(c, t.columns.get(j), j == 0 && r.detail.is_some()))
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
                                                            (cell(c, d.columns.get(j), false))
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
                                    (cell(c, t.columns.get(j), false))
                                }
                            }
                        }
                    }
                }
                @if !t.totals.is_empty() {
                    tfoot {
                        @for total in &t.totals {
                            tr .std-total {
                                @for (j, c) in total.iter().enumerate() {
                                    (cell(c, t.columns.get(j), false))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 1 つのセル。数値は右に寄せ、列に決めた小数の桁数で示す。
fn cell(c: &Cell, column: Option<&Column>, toggle: bool) -> Markup {
    let numeric = matches!(c, Cell::Number(_)) || column.is_some_and(|c| c.numeric);
    let sort = match c {
        Cell::Number(n) => n.to_string(),
        c => c.display(column),
    };
    html! {
        td class=[numeric.then_some("num")] data-sort=(sort) {
            @if toggle {
                span .std-toggle aria-hidden="true" {}
            }
            @match c {
                Cell::Link { text, href } => a href=(href) { (text) },
                c => (c.display(column)),
            }
        }
    }
}

// owldex-impl: ui.standard-diagram
/// 図。プラグインの返した SVG をそのまま埋め込み、拡大と移動は `app.js` が中の層に施す。
pub fn diagram(svg: &str) -> Markup {
    html! {
        div .std-diagram title="Ctrl か ⌘ を押しながらホイールで拡大、ドラッグで移動、ダブルクリックで元に戻す" {
            div .std-diagram-view { (PreEscaped(svg)) }
        }
    }
}
