//! DBML の AST を一覧・詳細・ER 図に変換する

use dbml_rs::ast::{RefIdent, TableBlock};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableDef {
    pub id: String,
    pub schema: String,
    pub name: String,
    pub summary: String,
    pub count: usize,
    pub columns: Vec<String>,
    pub relations: Vec<(String, String)>,
    pub detail: Value,
}

#[derive(Clone)]
pub struct Definition {
    pub title: String,
    pub tables: Vec<TableDef>,
}

fn qualified(schema: Option<&dbml_rs::ast::Ident>, name: &str) -> String {
    format!(
        "{}.{name}",
        schema.map_or("public", |s| s.to_string.as_str())
    )
}

fn table_id(t: &TableBlock) -> String {
    qualified(t.ident.schema.as_ref(), &t.ident.name.to_string)
}

fn ref_id(r: &RefIdent, aliases: &BTreeMap<String, String>) -> String {
    if r.schema.is_none()
        && let Some(id) = aliases.get(&r.table.to_string)
    {
        return id.clone();
    }
    qualified(r.schema.as_ref(), &r.table.to_string)
}

pub fn error_line(message: &str) -> u32 {
    message
        .lines()
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1)
}

// owldex-impl: plugins.database.contract
pub fn parse(source: &str) -> Result<Definition, String> {
    let ast = dbml_rs::parse_dbml(source).map_err(|e| {
        let line = match e.line_col {
            pest::error::LineColLocation::Pos((line, _))
            | pest::error::LineColLocation::Span((line, _), _) => line,
        };
        format!("{line}\n{e}")
    })?;
    let projects = ast.projects();
    if projects.len() > 1 {
        return Err("1\n複数の Project は別ファイルに分ける".into());
    }
    let title = projects
        .first()
        .map_or_else(String::new, |p| p.ident.to_string.clone());
    let tables = ast.tables();
    let aliases: BTreeMap<_, _> = tables
        .iter()
        .filter_map(|t| {
            t.ident
                .alias
                .as_ref()
                .map(|a| (a.to_string.clone(), table_id(t)))
        })
        .collect();
    let mut out = Vec::new();
    for t in tables {
        let id = table_id(t);
        let schema = t
            .ident
            .schema
            .as_ref()
            .map_or("public", |s| s.to_string.as_str())
            .to_owned();
        let summary = t
            .note
            .as_ref()
            .map_or("", |n| &source[n.span_range.clone()])
            .to_owned();
        let mut relations = Vec::new();
        let mut relation_details = Vec::new();
        for r in ast.refs() {
            let lhs = ref_id(&r.lhs, &aliases);
            let rhs = ref_id(&r.rhs, &aliases);
            if lhs == id || rhs == id {
                relation_details.push(source[r.span_range.clone()].to_owned());
            }
            if lhs == id {
                relations.push((rhs, source[r.span_range.clone()].trim().to_owned()));
            }
        }
        let mut columns = Vec::new();
        let mut column_details = Vec::new();
        for c in &t.cols {
            columns.push(format!("{} {}", c.name.to_string, c.r#type.raw));
            let mut detail = json!({"物理名":c.name.to_string,"型":c.r#type.raw,"NULL":"指定なし","PK":false,"一意":false});
            if let Some(s) = &c.settings {
                detail["PK"] = json!(s.is_pk);
                detail["一意"] = json!(s.is_unique);
                detail["NULL"] = json!(format!("{:?}", s.nullable));
                detail["デフォルト"] = json!(format!("{:?}", s.default));
                detail["説明"] = json!(s.note);
                detail["設定"] = json!(source[s.span_range.clone()]);
                for r in &s.refs {
                    relations.push((
                        ref_id(&r.rhs, &aliases),
                        format!("{} {:?}", c.name.to_string, r.rel),
                    ));
                }
            }
            column_details.push(detail);
        }
        relations.sort();
        relations.dedup();
        let detail = json!({"カラム":column_details, "参照":relation_details, "インデックス":t.indexes.as_ref().map(|i| &source[i.span_range.clone()]), "説明":summary,"定義":source[t.span_range.clone()]});
        out.push(TableDef {
            id,
            schema,
            name: t.ident.name.to_string.clone(),
            summary,
            count: columns.len(),
            columns,
            relations,
            detail,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Definition { title, tables: out })
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: plugins.database.contract
    #[test]
    fn parses_guide() {
        let example = include_str!("writing.txt")
            .split("```dbml\n")
            .nth(1)
            .unwrap()
            .split("\n```")
            .next()
            .unwrap();
        let schema = parse(example).unwrap();
        assert_eq!(schema.title, "commerce");
        assert_eq!(schema.tables.len(), 2);
        assert_eq!(schema.tables[0].relations[0].0, "public.users");
        assert!(parse("Table broken {").is_err());
        assert!(parse("Table x { id int }\nRef: x.id > missing.id").is_err());
    }
}
