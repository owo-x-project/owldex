//! 見積もりを、標準の部品の表と CSV にする。host に頼らない。表は WIT の `table` と同じ形で、lib.rs が写す。

use crate::calc::{AiSum, Change, Estimate, Line, Row, ai_sum, ceil0, ceil1, sum};

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
    /// 要件の ID と見出し。表示では見出しだけを示す
    Requirement {
        id: String,
        heading: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub heading: String,
    pub numeric: bool,
    pub decimals: u8,
    /// 千以上の数値を K、M、G で縮めて示す
    pub compact: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableRow {
    pub cells: Vec<Cell>,
    pub detail: Option<Detail>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub rows: Vec<TableRow>,
    pub subtotal: Option<Vec<Cell>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// 表の前に置く文。1 つを 1 行とする
    pub lead: Vec<String>,
    pub columns: Vec<Column>,
    pub groups: Vec<Group>,
    pub totals: Vec<Vec<Cell>>,
}

fn text(s: &str) -> Cell {
    Cell::Text(s.to_string())
}

fn column(heading: &str, numeric: bool, decimals: u8) -> Column {
    Column {
        heading: heading.to_string(),
        numeric,
        decimals,
        compact: false,
    }
}

/// 係数を示す小数の桁数。少なくとも 1 桁とする。
fn factor_decimals(e: &Estimate) -> u8 {
    e.rows
        .iter()
        .map(|r| {
            let s = format!("{}", r.factor);
            s.split_once('.').map(|(_, d)| d.len()).unwrap_or(0)
        })
        .max()
        .unwrap_or(1)
        .clamp(1, 6) as u8
}

/// 工程ごとの工数と合計のセル。
fn cost_cells(costs: &[f64]) -> Vec<Cell> {
    let total: f64 = costs.iter().sum();
    costs
        .iter()
        .chain(std::iter::once(&total))
        .map(|c| Cell::Number(ceil1(*c)))
        .collect()
}

/// AI の試算の列。合計の後に置く。
fn ai_columns(e: &Estimate) -> Vec<Column> {
    vec![
        column("AI の時間", true, 1),
        Column {
            compact: true,
            ..column("AI のトークン", true, 0)
        },
        column(&format!("人に残る工数（{}）", e.unit), true, 1),
    ]
}

/// AI の時間、AI のトークン、人に残る工数のセル。
fn ai_cells(a: AiSum) -> Vec<Cell> {
    vec![
        Cell::Number(ceil1(a.hours)),
        Cell::Number(ceil0(a.tokens)),
        Cell::Number(ceil1(a.human)),
    ]
}

/// 作業の種類 1 つの AI の試算のセル。AI の換算の比のない種類は、AI の時間とトークンを空にする。
fn line_ai_cells(l: &Line) -> Vec<Cell> {
    match l.ai {
        Some(_) => ai_cells(l.ai_sum()),
        None => vec![text(""), text(""), Cell::Number(ceil1(l.total()))],
    }
}

fn detail(e: &Estimate, lines: &[Line]) -> Option<Detail> {
    if lines.is_empty() {
        return None;
    }
    let diff = e.against.is_some();
    let mut columns = vec![column("作業の種類", false, 0)];
    if diff {
        columns.push(column("区分", false, 0));
    }
    columns.push(column("個数", true, 0));
    columns.extend(e.phases.iter().map(|p| column(&p.label, true, 1)));
    columns.push(column("合計", true, 1));
    if e.ai {
        columns.extend(ai_columns(e));
    }
    let rows = lines
        .iter()
        .map(|l| {
            let mut cells = vec![text(&l.label)];
            if let Some(c) = l.change {
                cells.push(text(c.label()));
            }
            cells.push(Cell::Number(l.count as f64));
            cells.extend(cost_cells(&l.costs));
            if e.ai {
                cells.extend(line_ai_cells(l));
            }
            cells
        })
        .collect();
    Some(Detail { columns, rows })
}

/// 見出しのセルを `label` にし、ほかの文字の列を空にした行。`ai` は AI の試算を出すときの、その行の試算。
fn summary_cells(label: &str, text_columns: usize, costs: &[f64], ai: Option<AiSum>) -> Vec<Cell> {
    let mut cells = vec![text(label)];
    cells.extend((1..text_columns).map(|_| text("")));
    cells.extend(cost_cells(costs));
    if let Some(a) = ai {
        cells.extend(ai_cells(a));
    }
    cells
}

// owldex-impl: plugins.estimate.summary
/// 表の前に置く、3 つの合計の 2 行。差分の見積もりでは置かない。
pub fn lead(e: &Estimate) -> Vec<String> {
    match e.summary {
        Some(s) => vec![
            format!(
                "残り {:.1} / 全体 {:.1}",
                ceil1(s.remaining),
                ceil1(s.whole)
            ),
            format!("実装ありで補正した全体 {:.1}", ceil1(s.corrected)),
        ],
        None => vec![],
    }
}

// owldex-impl: plugins.estimate.table
/// 見積もり表。1 行を 1 要件とし、最上位のノードごとにまとめて小計を出す。
/// 差分の見積もりでは、要件ごとに新規、改修、削除のどれかを示し、新規分と改修分を分けて合計する。
pub fn table(e: &Estimate) -> Table {
    let diff = e.against.is_some();
    let n = e.phases.len();
    let mut columns = vec![column("要件", false, 0)];
    if diff {
        columns.push(column("区分", false, 0));
    }
    columns.push(column("段階", false, 0));
    columns.push(column("係数", true, factor_decimals(e)));
    columns.extend(e.phases.iter().map(|p| column(&p.label, true, 1)));
    columns.push(column(&format!("合計（{}）", e.unit), true, 1));
    // 小計と合計の行で空にする、工数の前の列の数。
    let text_columns = columns.len() - n - 1;
    if e.ai {
        columns.extend(ai_columns(e));
    }
    let ai = |lines: &mut dyn Iterator<Item = &Line>| e.ai.then(|| ai_sum(lines));

    let mut groups: Vec<Group> = vec![];
    let mut members: Vec<Vec<&Row>> = vec![];
    for r in &e.rows {
        match groups.last() {
            Some(g) if g.name == r.group => {}
            _ => {
                groups.push(Group {
                    name: r.group.clone(),
                    rows: vec![],
                    subtotal: None,
                });
                members.push(vec![]);
            }
        }
        let mut cells = vec![Cell::Requirement {
            id: r.id.clone(),
            heading: r.heading.clone(),
        }];
        if let Some(c) = r.change {
            cells.push(text(c.label()));
        }
        cells.push(text(r.stage.label()));
        cells.push(Cell::Number(r.factor));
        cells.extend(cost_cells(&r.costs(n)));
        if e.ai {
            cells.extend(ai_cells(ai_sum(r.lines.iter())));
        }
        groups.last_mut().expect("足した").rows.push(TableRow {
            cells,
            detail: detail(e, &r.lines),
        });
        members.last_mut().expect("足した").push(r);
    }
    for (g, rows) in groups.iter_mut().zip(&members) {
        let costs = sum(rows.iter().flat_map(|r| r.lines.iter()), n);
        let a = ai(&mut rows.iter().flat_map(|r| r.lines.iter()));
        g.subtotal = Some(summary_cells("小計", text_columns, &costs, a));
    }

    let total = |label: &str, pick: &dyn Fn(Option<Change>) -> bool| {
        let a = ai(&mut e
            .rows
            .iter()
            .flat_map(|r| r.lines.iter())
            .filter(|l| pick(l.change)));
        summary_cells(label, text_columns, &e.total(pick), a)
    };
    let totals = if diff {
        vec![
            total("新規分", &|c| c == Some(Change::New)),
            total("改修分（削除を含む）", &|c| {
                matches!(c, Some(Change::Modify | Change::Delete))
            }),
            total("合計", &|_| true),
        ]
    } else {
        vec![total("合計", &|_| true)]
    };
    Table {
        lead: lead(e),
        columns,
        groups,
        totals,
    }
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

// owldex-impl: plugins.estimate.export
/// CSV。1 行を「要件の中の 1 つの作業の種類」とする。内訳のない要件は、小項目を空にした 1 行にする。
/// 表計算ソフトが UTF-8 と分かるよう BOM を付け、行は CRLF で区切る。
pub fn csv(e: &Estimate) -> String {
    let diff = e.against.is_some();
    let mut header = vec!["大項目", "中項目", "小項目", "要件ID"];
    if diff {
        header.push("区分");
    }
    header.extend(["個数", "段階", "係数"]);
    let mut head: Vec<String> = header.iter().map(|s| s.to_string()).collect();
    head.extend(e.phases.iter().map(|p| p.label.clone()));
    head.push("合計".to_string());
    if e.ai {
        head.extend(["AI の時間", "AI のトークン", "人に残る工数"].map(String::from));
    }

    let mut out = String::from("\u{feff}");
    let mut push = |fields: Vec<String>| {
        let line: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    };
    push(head);
    let n = e.phases.len();
    for r in &e.rows {
        let mut lines = r.lines.clone();
        if lines.is_empty() {
            lines.push(Line {
                kind: String::new(),
                label: String::new(),
                change: r.change,
                count: 0,
                costs: vec![0.0; n],
                ai: None,
            });
        }
        for Line {
            label,
            change,
            count,
            costs,
            ai,
            ..
        } in lines
        {
            let mut fields = vec![r.group.clone(), r.heading.clone(), label, r.id.clone()];
            if diff {
                fields.push(change.map(|c| c.label().to_string()).unwrap_or_default());
            }
            fields.push(count.to_string());
            fields.push(r.stage.label().to_string());
            fields.push(format!("{}", r.factor));
            let total: f64 = costs.iter().sum();
            fields.extend(
                costs
                    .iter()
                    .chain(std::iter::once(&total))
                    .map(|c| format!("{:.1}", ceil1(*c))),
            );
            if e.ai {
                match ai {
                    Some(a) => fields.extend([
                        format!("{:.1}", ceil1(a.hours)),
                        format!("{}", ceil0(a.tokens)),
                        "0.0".to_string(),
                    ]),
                    None => fields.extend([
                        String::new(),
                        String::new(),
                        format!("{:.1}", ceil1(total)),
                    ]),
                }
            }
            push(fields);
        }
    }
    out
}
