//! DBML の AST を一覧・詳細・ER 図に変換する

use dbml_rs::ast::{IndexesColumnType, Nullable, RefIdent, Relation, TableBlock};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableDef {
    pub id: String,
    pub schema: String,
    pub name: String,
    pub summary: String,
    pub count: usize,
    pub columns: Vec<Column>,
    pub indexes: Vec<String>,
    pub relations: Vec<Reference>,
    pub detail: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub data_type: String,
    pub display_type: String,
    pub primary: bool,
    pub nullable: Option<bool>,
    pub default: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Endpoint {
    pub table: String,
    pub name: String,
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Reference {
    pub left: Endpoint,
    pub right: Endpoint,
    pub left_many: bool,
    pub right_many: bool,
    // Inline one-to-one references declare the foreign key on the inline column.
    pub foreign_on_left: Option<bool>,
}

impl Reference {
    fn new(left: Endpoint, right: Endpoint, relation: &Relation, inline: bool) -> Self {
        Self {
            left,
            right,
            left_many: matches!(relation, Relation::Many2One | Relation::Many2Many),
            right_many: matches!(relation, Relation::One2Many | Relation::Many2Many),
            foreign_on_left: match relation {
                Relation::Many2One => Some(true),
                Relation::One2Many => Some(false),
                Relation::One2One => Some(inline),
                _ => None,
            },
        }
    }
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

fn endpoint(r: &RefIdent, aliases: &BTreeMap<String, &TableBlock>) -> Endpoint {
    let alias = r
        .schema
        .is_none()
        .then(|| aliases.get(&r.table.to_string))
        .flatten();
    Endpoint {
        table: alias.map_or_else(
            || qualified(r.schema.as_ref(), &r.table.to_string),
            |t| table_id(t),
        ),
        name: alias.map_or_else(
            || r.table.to_string.clone(),
            |t| t.ident.name.to_string.clone(),
        ),
        columns: r.compositions.iter().map(|c| c.to_string.clone()).collect(),
    }
}

fn unqualified_type(column: &dbml_rs::ast::ColumnType) -> String {
    let name_end = column.raw.find(['(', '[']).unwrap_or(column.raw.len());
    let (name, suffix) = column.raw.split_at(name_end);
    name.rsplit_once('.').map_or_else(
        || column.raw.clone(),
        |(_, name)| format!("{}{suffix}", name.trim().trim_matches('"')),
    )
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
        .filter_map(|t| t.ident.alias.as_ref().map(|a| (a.to_string.clone(), *t)))
        .collect();
    let refs = ast.refs();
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
        for r in &refs {
            let lhs = endpoint(&r.lhs, &aliases);
            let rhs = endpoint(&r.rhs, &aliases);
            if lhs.table == id || rhs.table == id {
                relation_details.push(source[r.span_range.clone()].to_owned());
            }
            if lhs.table == id {
                relations.push(Reference::new(lhs, rhs, &r.rel, false));
            }
        }
        let indexed_pk: Vec<_> = t
            .indexes
            .iter()
            .flat_map(|i| &i.defs)
            .filter(|i| i.settings.as_ref().is_some_and(|s| s.is_pk))
            .flat_map(|i| &i.cols)
            .filter_map(|c| match c {
                IndexesColumnType::String(name) => Some(&name.to_string),
                IndexesColumnType::Expr(_) => None,
            })
            .collect();
        let indexes = t
            .indexes
            .iter()
            .flat_map(|block| &block.defs)
            .map(|index| {
                let columns = index
                    .cols
                    .iter()
                    .map(|col| match col {
                        IndexesColumnType::String(name) => name.to_string.as_str(),
                        IndexesColumnType::Expr(_) => "式",
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let kind = match &index.settings {
                    Some(s) if s.is_pk => "主キー",
                    Some(s) if s.is_unique => "一意",
                    _ => "インデックス",
                };
                format!("{columns}（{kind}）")
            })
            .collect();
        let mut columns = Vec::new();
        let mut column_details = Vec::new();
        for c in &t.cols {
            let settings = c.settings.as_ref();
            columns.push(Column {
                name: c.name.to_string.clone(),
                data_type: c.r#type.raw.clone(),
                display_type: unqualified_type(&c.r#type),
                primary: indexed_pk.contains(&&c.name.to_string)
                    || settings.is_some_and(|s| s.is_pk),
                nullable: settings
                    .and_then(|s| s.nullable.as_ref())
                    .map(|nullable| matches!(nullable, Nullable::Null)),
                default: settings
                    .and_then(|s| s.default.as_ref())
                    .map(|value| match value {
                        dbml_rs::ast::Value::Expr(_) => "式で設定".into(),
                        value => value.to_string(),
                    }),
            });
            let mut detail = json!({"物理名":c.name.to_string,"型":c.r#type.raw,"NULL":"指定なし","PK":false,"一意":false});
            if let Some(s) = &c.settings {
                detail["PK"] = json!(s.is_pk);
                detail["一意"] = json!(s.is_unique);
                detail["NULL"] = json!(format!("{:?}", s.nullable));
                detail["デフォルト"] = json!(format!("{:?}", s.default));
                detail["説明"] = json!(s.note);
                detail["設定"] = json!(source[s.span_range.clone()]);
                for r in &s.refs {
                    relations.push(Reference::new(
                        Endpoint {
                            table: id.clone(),
                            name: t.ident.name.to_string.clone(),
                            columns: vec![c.name.to_string.clone()],
                        },
                        endpoint(&r.rhs, &aliases),
                        &r.rel,
                        true,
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
            indexes,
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
        assert_eq!(schema.tables[0].relations[0].right.table, "public.users");
        assert!(parse("Table broken {").is_err());
        assert!(parse("Table x { id int }\nRef: x.id > missing.id").is_err());
    }
}
