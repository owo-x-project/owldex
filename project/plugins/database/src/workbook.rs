use crate::{Entry, xlsx::*};
use rust_xlsxwriter::Workbook;
use std::collections::BTreeSet;

pub(super) fn build(rows: &[Entry], against: Option<&str>) -> std::result::Result<Vec<u8>, String> {
    save(render(rows, against).map_err(error)?)
}

fn render(rows: &[Entry], against: Option<&str>) -> Result<Workbook> {
    const OVERVIEW: &str = "DB概要";
    const LIST: &str = "テーブル一覧";
    const COLUMNS: &str = "カラム定義";
    const RELATIONS: &str = "テーブル関連";
    let theme = Theme(0x226050);
    let mut book = Workbook::new();
    let dbs = tally(rows.iter().map(|r| r.service.as_str()));
    let mut overview = Overview::new(theme, OVERVIEW, against)?;
    overview.card(0, "テーブル", integer(rows.len()))?;
    overview.card(1, "DB", integer(dbs.len()))?;
    overview.card(
        2,
        "カラム",
        integer(rows.iter().map(|r| r.table_def.count).sum()),
    )?;
    overview.nav(&[LIST, COLUMNS, RELATIONS])?;
    overview.changes(against, rows.iter().map(|r| r.change))?;
    overview.counts("DB別のテーブル", &dbs)?;
    overview.finish(&mut book);

    let columns = [
        ("DB", 20),
        ("テーブル", 26),
        ("用途", 38),
        ("カラム数", 12),
        ("差分", 10),
        ("定義", 14),
    ];
    let mut list = List::new(theme, LIST, OVERVIEW, &columns, 2)?;
    let mut details = Details::new(theme, COLUMNS, OVERVIEW)?;
    let mut relations = List::new(
        theme,
        RELATIONS,
        OVERVIEW,
        &[
            ("DB", 18),
            ("参照元テーブル", 26),
            ("参照元カラム", 27),
            ("関係", 12),
            ("参照先テーブル", 26),
            ("参照先カラム", 27),
            ("テーブル差分", 13),
        ],
        2,
    )?;
    let mut seen = BTreeSet::new();
    for entry in rows {
        let table = &entry.table_def;
        let metadata = [
            fact("DB", &entry.service),
            fact("用途", &table.summary),
            fact("差分", entry.change),
            fact("インデックス", table.indexes.join("\n")),
        ];
        let mut fields = Vec::new();
        for (index, col) in table.columns.iter().enumerate() {
            let detail = &table.detail["カラム"][index];
            let mut properties = vec![col.display_type.clone()];
            if col.primary {
                properties.push("主キー".into());
            }
            if detail["一意"].as_bool() == Some(true) {
                properties.push("一意".into());
            }
            let nullable = match col.nullable {
                Some(false) => "NOT NULL",
                Some(true) => "NULL可",
                None => "NULL指定なし",
            };
            properties.push(nullable.into());
            if let Some(default) = &col.default {
                properties.push(format!("既定値 {default}"));
            }
            let mut text = properties.join("  /  ");
            if let Some(description) = detail["説明"].as_str() {
                text.push('\n');
                text.push_str(description);
            }
            fields.push(fact(&col.name, text));
        }
        let jump = details.block(&table.name, &Jump::top(LIST), &fields, &metadata)?;
        list.row(
            vec![
                entry.service.as_str().into(),
                table.name.as_str().into(),
                table.summary.as_str().into(),
                integer(table.count),
                entry.change.into(),
            ],
            Some(("定義へ →", &jump)),
        )?;
        for reference in &table.relations {
            if !seen.insert((&entry.source, reference, entry.change)) {
                continue;
            }
            let (from, to, a, b) = if reference.foreign_on_left == Some(false) {
                (
                    &reference.right,
                    &reference.left,
                    reference.right_many,
                    reference.left_many,
                )
            } else {
                (
                    &reference.left,
                    &reference.right,
                    reference.left_many,
                    reference.right_many,
                )
            };
            let separator = if reference.foreign_on_left.is_some() {
                "→"
            } else {
                "↔"
            };
            let relation = format!(
                "{} {separator} {}",
                if a { "多" } else { "1" },
                if b { "多" } else { "1" }
            );
            relations.row(
                text_rows(vec![
                    entry.service.clone(),
                    from.name.clone(),
                    from.columns.join(", "),
                    relation,
                    to.name.clone(),
                    to.columns.join(", "),
                    entry.change.into(),
                ]),
                None,
            )?;
        }
    }
    list.finish(&mut book)?;
    details.finish(&mut book)?;
    relations.finish(&mut book)?;
    Ok(book)
}
