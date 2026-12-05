//! 標準の部品の表。UI の HTML と、`host` の Markdown の表が同じ形になるよう、書式をここにまとめる。

use crate::bindings::owldex::plugin::types as wit;

/// 列。
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub heading: String,
    /// 数値の列。右に寄せる。
    pub numeric: bool,
    /// 数値を示す小数の桁数。
    pub decimals: u8,
}

/// セル。
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
    /// 文字と行き先の URL。
    Link {
        text: String,
        href: String,
    },
}

/// 行の内訳。内訳の行はもう開けない。
#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
}

/// 行。
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub detail: Option<Detail>,
}

/// まとまり。まとめない表は、名前の空のまとまりを 1 つだけ持つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub rows: Vec<Row>,
    pub subtotal: Option<Vec<Cell>>,
}

/// 標準の部品の表。小計と合計はプラグインが計算して渡す。
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// 表の前に置く文。1 つを 1 行とする。
    pub lead: Vec<String>,
    pub columns: Vec<Column>,
    pub groups: Vec<Group>,
    pub totals: Vec<Vec<Cell>>,
}

impl Cell {
    /// セルに示す文字。数値は、列 `column` に決めた小数の桁数で示す。
    pub fn display(&self, column: Option<&Column>) -> String {
        match self {
            Cell::Text(t) => t.clone(),
            Cell::Number(n) => format_number(*n, column.map_or(0, |c| c.decimals)),
            Cell::Link { text, .. } => text.clone(),
        }
    }
}

/// 数値を小数の桁数 `decimals` で示す。
pub fn format_number(n: f64, decimals: u8) -> String {
    format!("{:.*}", decimals as usize, n)
}

impl From<wit::Column> for Column {
    fn from(c: wit::Column) -> Self {
        Self {
            heading: c.heading,
            numeric: c.numeric,
            decimals: c.decimals,
        }
    }
}

impl From<wit::Cell> for Cell {
    fn from(c: wit::Cell) -> Self {
        match c {
            wit::Cell::Text(t) => Cell::Text(t),
            wit::Cell::Number(n) => Cell::Number(n),
            wit::Cell::Link(l) => Cell::Link {
                text: l.text,
                href: l.href,
            },
        }
    }
}

fn cells(cells: Vec<wit::Cell>) -> Vec<Cell> {
    cells.into_iter().map(Cell::from).collect()
}

impl From<wit::Table> for Table {
    fn from(t: wit::Table) -> Self {
        Self {
            lead: t.lead,
            columns: t.columns.into_iter().map(Column::from).collect(),
            groups: t
                .groups
                .into_iter()
                .map(|g| Group {
                    name: g.name,
                    rows: g
                        .rows
                        .into_iter()
                        .map(|r| Row {
                            cells: cells(r.cells),
                            detail: r.detail.map(|d| Detail {
                                columns: d.columns.into_iter().map(Column::from).collect(),
                                rows: d.rows.into_iter().map(cells).collect(),
                            }),
                        })
                        .collect(),
                    subtotal: g.subtotal.map(cells),
                })
                .collect(),
            totals: t.totals.into_iter().map(cells).collect(),
        }
    }
}

// owldex-impl: ui.standard-table
/// 表を Markdown の表にする。表の前に置く文は、1 行ずつ段落にして先に置く。
/// まとまりごとに、名前を太字にした行、行、小計の行の順に並べ、最後に合計の行を置く。内訳は入れない。
pub fn markdown(t: &Table) -> String {
    let width = t.columns.len().max(1);
    let mut out = String::new();
    for l in &t.lead {
        out.push_str(l);
        out.push_str("\n\n");
    }
    let line = |out: &mut String, cells: Vec<String>| {
        let mut cells = cells;
        cells.resize(width, String::new());
        out.push('|');
        for c in cells {
            out.push(' ');
            out.push_str(&escape(&c));
            out.push_str(" |");
        }
        out.push('\n');
    };
    let row = |cells: &[Cell]| -> Vec<String> {
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| match c {
                Cell::Link { text, href } => format!("[{}]({})", text, href.replace(' ', "%20")),
                c => c.display(t.columns.get(i)),
            })
            .collect()
    };
    line(
        &mut out,
        t.columns.iter().map(|c| c.heading.clone()).collect(),
    );
    out.push('|');
    for i in 0..width {
        let numeric = t.columns.get(i).is_some_and(|c| c.numeric);
        out.push_str(if numeric { " ---: |" } else { " --- |" });
    }
    out.push('\n');
    for g in &t.groups {
        if !g.name.is_empty() {
            line(&mut out, vec![format!("**{}**", g.name)]);
        }
        for r in &g.rows {
            line(&mut out, row(&r.cells));
        }
        if let Some(sub) = &g.subtotal {
            line(&mut out, row(sub));
        }
    }
    for total in &t.totals {
        line(&mut out, row(total));
    }
    out
}

/// Markdown の表のセルの中で、列を区切らないようにする。
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace(['\r', '\n'], " ")
}
