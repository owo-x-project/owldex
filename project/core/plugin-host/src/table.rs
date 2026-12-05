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
    /// 千以上の数値を、K、M、G を付けて縮めて示す。
    pub compact: bool,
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
    /// 要件。見出しを示し、ID は示さない。
    Requirement {
        id: String,
        heading: String,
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
            Cell::Number(n) => match column {
                Some(c) if c.compact => compact_number(*n, c.decimals),
                c => format_number(*n, c.map_or(0, |c| c.decimals)),
            },
            Cell::Link { text, .. } => text.clone(),
            Cell::Requirement { heading, .. } => heading.clone(),
        }
    }
}

/// 数値を小数の桁数 `decimals` で示す。
pub fn format_number(n: f64, decimals: u8) -> String {
    format!("{:.*}", decimals as usize, n)
}

/// 千以上の数値を、K（千）、M（百万）、G（十億）を付けて縮める。縮めたときは、10 未満を小数 1 桁、
/// それ以上を整数に丸めて示し、丸めて 1000 に届くときは 1 つ上の単位にする。千未満は `decimals` で示す。
pub fn compact_number(n: f64, decimals: u8) -> String {
    let sign = if n < 0.0 { "-" } else { "" };
    let a = n.abs();
    if a < 1000.0 {
        return format_number(n, decimals);
    }
    let units = [(1e9, "G"), (1e6, "M"), (1e3, "K")];
    let mut i = units.iter().position(|(u, _)| a >= *u).unwrap_or(2);
    loop {
        let (u, s) = units[i];
        let v = a / u;
        let text = if v < 10.0 {
            format!("{:.1}", v)
        } else {
            format!("{:.0}", v)
        };
        if text == "1000" && i > 0 {
            i -= 1;
            continue;
        }
        let text = text.strip_suffix(".0").unwrap_or(&text).to_string();
        return format!("{sign}{text}{s}");
    }
}

impl From<wit::Column> for Column {
    fn from(c: wit::Column) -> Self {
        Self {
            heading: c.heading,
            numeric: c.numeric,
            decimals: c.decimals,
            compact: c.compact,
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
            wit::Cell::Requirement(r) => Cell::Requirement {
                id: r.id,
                heading: r.heading,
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
/// 見出しの行の直後に合計の行を置き、まとまりごとに、名前を太字にした行、行、小計の行の順に並べる。内訳は入れない。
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
    for total in &t.totals {
        line(&mut out, row(total));
    }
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
    out
}

/// Markdown の表のセルの中で、列を区切らないようにする。
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::compact_number;

    #[test]
    fn compact_numbers() {
        assert_eq!(compact_number(999.0, 0), "999");
        assert_eq!(compact_number(1000.0, 0), "1K");
        assert_eq!(compact_number(1234.0, 0), "1.2K");
        assert_eq!(compact_number(12_345.0, 0), "12K");
        assert_eq!(compact_number(999_900.0, 0), "1M");
        assert_eq!(compact_number(2_500_000.0, 0), "2.5M");
        assert_eq!(compact_number(3_000_000_000.0, 0), "3G");
        assert_eq!(compact_number(-1500.0, 0), "-1.5K");
    }
}
