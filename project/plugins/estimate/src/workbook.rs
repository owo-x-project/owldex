use crate::{
    Tree,
    calc::{Change, Estimate, Line, ai_sum, ceil0, ceil1},
    host, table,
    xlsx::*,
};
use rust_xlsxwriter::Workbook;
use std::collections::BTreeMap;

pub(crate) fn build(estimate: &Estimate) -> std::result::Result<Vec<u8>, String> {
    save(render(estimate).map_err(error)?)
}

fn render(e: &Estimate) -> Result<Workbook> {
    const OVERVIEW: &str = "見積もり概要";
    const REQUIREMENTS: &str = "要件別";
    const WORK: &str = "作業内訳";
    const AI: &str = "AI試算";
    let theme = Theme(0x214D70);
    let mut book = Workbook::new();
    let mut overview = Overview::new(theme, OVERVIEW, e.against.as_deref())?;
    if let Some(s) = e.summary {
        overview.card(0, "残り", decimal(ceil1(s.remaining)))?;
        overview.card(1, "全体", decimal(ceil1(s.whole)))?;
        overview.card(2, "実装ありで補正した全体", decimal(ceil1(s.corrected)))?;
    } else {
        let new = e.total(|c| c == Some(Change::New));
        let modified = e.total(|c| matches!(c, Some(Change::Modify | Change::Delete)));
        overview.card(0, "新規分", decimal(ceil1(new.iter().sum())))?;
        overview.card(
            1,
            "改修分（削除を含む）",
            decimal(ceil1(modified.iter().sum())),
        )?;
        overview.card(2, "合計", decimal(ceil1(e.total(|_| true).iter().sum())))?;
    }
    let sheets = [REQUIREMENTS, WORK, AI];
    overview.nav(&sheets[..if e.ai { 3 } else { 2 }])?;
    overview.note(&format!(
        "工数単位  {}   /   要件  {} 件",
        e.unit,
        e.rows.len()
    ))?;
    let phases: Vec<_> = e
        .phases
        .iter()
        .zip(e.total(|_| true))
        .map(|(phase, n)| (phase.label.clone(), decimal(ceil1(n))))
        .collect();
    overview.bars("工程別の工数", &phases)?;
    let titles = group_titles(e);
    let totals = table::table(e);
    let groups: Vec<_> = totals
        .groups
        .iter()
        .filter_map(|group| {
            let cells = group.subtotal.as_ref()?;
            let table::Cell::Number(total) = cells.get(cells.len() - if e.ai { 4 } else { 1 })?
            else {
                return None;
            };
            Some((titles[group.name.as_str()].clone(), decimal(*total)))
        })
        .collect();
    overview.bars("大項目別の小計", &groups)?;
    if e.ai {
        let totals = ai_sum(e.rows.iter().flat_map(|r| r.lines.iter()));
        overview.section("AI試算")?;
        overview.note(&format!(
            "AI時間  {:.1} 時間   /   AIトークン  {:.0}   /   人に残る工数  {:.1} {}",
            ceil1(totals.hours),
            ceil0(totals.tokens),
            ceil1(totals.human),
            e.unit,
        ))?;
    }
    overview.finish(&mut book);

    let diff = e.against.is_some();
    let total_label = format!("合計（{}）", e.unit);
    let phase_columns = e
        .phases
        .iter()
        .map(|p| (p.label.as_str(), 14))
        .chain([(total_label.as_str(), 16)]);
    let mut requirement_columns = vec![("大項目", 20), ("要件", 45)];
    let mut work_columns = vec![("大項目", 20), ("中項目", 45), ("小項目", 25)];
    let mut ai_columns = vec![("大項目", 20), ("中項目", 45), ("作業種別", 25)];
    if diff {
        for columns in [&mut requirement_columns, &mut work_columns, &mut ai_columns] {
            columns.push(("区分", 11));
        }
    }
    requirement_columns.extend([("段階", 15), ("係数", 11)]);
    requirement_columns.extend(phase_columns.clone());
    requirement_columns.push(("内訳", 14));
    work_columns.extend([("個数", 11), ("段階", 15), ("係数", 11)]);
    work_columns.extend(phase_columns);
    let human_label = format!("人に残る工数（{}）", e.unit);
    ai_columns.extend([
        ("AI の時間", 15),
        ("AI のトークン", 20),
        (human_label.as_str(), 22),
    ]);
    let mut requirements =
        List::new(theme, REQUIREMENTS, OVERVIEW, &requirement_columns, 2)?.preserve_order();
    let mut work = List::new(theme, WORK, OVERVIEW, &work_columns, 2)?.preserve_order();
    let mut ai =
        e.ai.then(|| List::new(theme, AI, OVERVIEW, &ai_columns, 2))
            .transpose()?
            .map(List::preserve_order);
    let mut previous_group = None;
    for row in &e.rows {
        let repeated_group = usize::from(previous_group == Some(row.group.as_str()));
        previous_group = Some(row.group.as_str());
        let title = titles[row.group.as_str()].as_str();
        let mut cells = vec![title.into(), row.heading.as_str().into()];
        if diff {
            cells.push(change(row.change));
        }
        cells.extend([
            row.stage.label().into(),
            Cell::Number(row.factor, "0.0#####"),
        ]);
        cells.extend(costs(&row.costs(e.phases.len())));
        let mut write_line = |line: Option<&Line>, repeated: usize| -> Result<Jump> {
            let mut cells = vec![
                title.into(),
                row.heading.as_str().into(),
                line.map_or("", |l| l.label.as_str()).into(),
            ];
            if diff {
                cells.push(change(line.map_or(row.change, |l| l.change)));
            }
            let required = line.map_or(0, |l| l.count);
            let work_costs = line.map_or_else(|| vec![0.0; e.phases.len()], |l| l.costs.clone());
            if let Some(ai) = &mut ai {
                let mut trial = cells.clone();
                trial.extend(match line.and_then(|l| l.ai) {
                    Some(a) => [
                        decimal(ceil1(a.hours)),
                        Cell::Number(ceil0(a.tokens), "#,##0"),
                        decimal(0.0),
                    ],
                    None => [
                        Cell::Blank,
                        Cell::Blank,
                        decimal(ceil1(work_costs.iter().sum())),
                    ],
                });
                ai.grouped_row(trial, None, repeated)?;
            }
            cells.extend([
                if required < 1_000_000_000_000_000 {
                    Cell::Number(required as f64, "#,##0")
                } else {
                    required.to_string().into()
                },
                row.stage.label().into(),
                Cell::Number(row.factor, "0.0#####"),
            ]);
            cells.extend(costs(&work_costs));
            work.grouped_row(cells, None, repeated)
        };
        let jump = if let Some((first, rest)) = row.lines.split_first() {
            let jump = write_line(Some(first), repeated_group)?;
            for line in rest {
                write_line(Some(line), 2)?;
            }
            jump
        } else {
            write_line(None, repeated_group)?
        };
        requirements.grouped_row(cells, Some(("内訳へ →", &jump)), repeated_group)?;
    }
    requirements.finish(&mut book)?;
    work.finish(&mut book)?;
    if let Some(ai) = ai {
        ai.finish(&mut book)?;
    }
    Ok(book)
}

fn group_titles(e: &Estimate) -> BTreeMap<&str, String> {
    let base = e
        .against
        .as_deref()
        .and_then(host::open_worktree)
        .map(Tree::Other);
    let title = |tree: &Tree, path: &str| {
        let text = tree.read_text(path).ok()?;
        text.trim_start_matches('\u{feff}')
            .lines()
            .find_map(|line| {
                line.strip_prefix("= ")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .map(str::to_owned)
    };
    let mut titles = BTreeMap::new();
    for row in &e.rows {
        titles.entry(row.group.as_str()).or_insert_with(|| {
            let path = if row.group == "index" {
                "docs/specs/index.adoc".to_string()
            } else {
                format!("docs/specs/{}/index.adoc", row.group)
            };
            title(&Tree::Current, &path)
                .or_else(|| base.as_ref().and_then(|tree| title(tree, &path)))
                .unwrap_or_else(|| "名称未記載".to_string())
        });
    }
    titles
}

fn costs(values: &[f64]) -> impl Iterator<Item = Cell> {
    values
        .iter()
        .copied()
        .chain(std::iter::once(values.iter().sum()))
        .map(|n| decimal(ceil1(n)))
}

fn change(value: Option<Change>) -> Cell {
    value.map_or(Cell::Blank, |c| c.label().into())
}
