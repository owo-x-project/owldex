//! 公式 database プラグイン

mod parser;
mod scope;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:database/database",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, command, exporter, manifest, render};
use bindings::owldex::plugin::{host, types};
use parser::{Definition, TableDef};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

struct Plugin;

const SUMMARY: &str = "DBML でデータベースの構造を管理し、テーブル定義と ER 図を表示する";
const WHEN: &str = "DB を設計・実装・変更するとき";

impl manifest::Guest for Plugin {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "database".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            directory: None,
            attached_forms: ["dbml"]
                .into_iter()
                .map(|extension| manifest::AttachedForm {
                    kind: "schema".into(),
                    extension: extension.into(),
                })
                .collect(),
            attributes: vec![],
            check_scope: manifest::CheckScope::ATTACHED_FILES
                | manifest::CheckScope::SPEC_DOCUMENTS,
            rules: vec![manifest::Rule {
                name: "invalid-definition".into(),
                description: "DBML の構文と参照を確かめる".into(),
            }],
            block_macros: vec!["database-index".into()],
            export_formats: [
                ("database-dbml", "DBML", "元の DBML 定義"),
                ("database-csv", "DB 一覧（CSV）", "DB のテーブルごとの CSV"),
                (
                    "database-markdown",
                    "テーブル一覧（Markdown）",
                    "テーブル一覧の Markdown",
                ),
                ("database-er-svg", "ER 図（SVG）", "DBML の関係図"),
            ]
            .into_iter()
            .map(|(name, label, description)| manifest::ExportFormat {
                name: name.into(),
                label: label.into(),
                description: description.into(),
                uses_target: true,
                uses_against: true,
            })
            .collect(),
            commands: [("list", "DB の一覧"), ("show", "DB の詳細")]
                .into_iter()
                .map(|(name, description)| manifest::Command {
                    name: name.into(),
                    description: description.into(),
                    input_schema: serde_json::json!({
                        "type":"object",
                        "properties":{
                            "target":{"type":"string","description":"worktree ルート相対のノード"},
                            "against":{"type":"string","description":"比べる worktree"},
                            "id":{"type":"string","description":"テーブル名 またはテーブルの識別子"}
                        },
                        "additionalProperties":false
                    })
                    .to_string(),
                })
                .collect(),
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![
                    manifest::Page {
                        name: "index".into(),
                        title: "テーブル一覧".into(),
                    },
                    manifest::Page {
                        name: "er".into(),
                        title: "ER 図".into(),
                    },
                ],
                attached_file_view: true,
                custom_elements: vec![],
            },
            instructions: Some(manifest::Instructions {
                summary: SUMMARY.into(),
                guides: vec![manifest::Guide {
                    when: WHEN.into(),
                    name: "writing".into(),
                    content: include_str!("writing.txt").into(),
                }],
                reads: vec![],
            }),
        }
    }

    fn assets() -> Vec<manifest::Asset> {
        vec![]
    }
}

enum Tree {
    Current,
    Other(host::Worktree),
}

impl Tree {
    fn files(&self) -> Result<Vec<String>, String> {
        let result = match self {
            Self::Current => host::list_files(scope::ROOT),
            Self::Other(other) => other.list_files(scope::ROOT),
        };
        result.map_err(|e| format!("正本を読めない: {e:?}"))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        let result = match self {
            Self::Current => host::read_text(path),
            Self::Other(other) => other.read_text(path),
        };
        result.map_err(|e| format!("{path} を読めない: {e:?}"))
    }

    fn references(&self) -> Vec<host::Reference> {
        match self {
            Self::Current => host::references(),
            Self::Other(other) => other.references(),
        }
    }
}

#[derive(Clone)]
struct Contract {
    owner: String,
    path: String,
    source: String,
    definition: Definition,
}

#[derive(Clone)]
struct Issue {
    path: String,
    line: u32,
    message: String,
}

#[derive(Default)]
struct Catalog {
    nodes: BTreeSet<String>,
    contracts: Vec<Contract>,
    issues: Vec<Issue>,
}

fn attached(path: &str) -> bool {
    path.ends_with(".schema.dbml")
}

fn document(path: &str) -> bool {
    matches!(
        path.rsplit('/').next(),
        Some("index.adoc" | "requirements.adoc" | "design.adoc" | "architecture.adoc")
    )
}

fn external_target(document: &str, target: &str) -> Result<String, String> {
    scope::resolve(document, target)
}

fn explicit_macros(source: &str) -> Vec<(u32, &str)> {
    let mut delimited = None;
    let mut out = Vec::new();
    for (i, line) in source.lines().enumerate() {
        let line = line.trim();
        if let Some(delimiter) = delimited {
            if delimiter == line {
                delimited = None;
            }
            continue;
        }
        if matches!(line, "----" | "...." | "////" | "++++") {
            delimited = Some(line);
            continue;
        }
        if let Some(call) = line.strip_prefix("database-index::")
            && let Some((target, attributes)) = call.split_once('[')
            && attributes.ends_with(']')
            && !target.is_empty()
            && !attributes
                .trim_end_matches(']')
                .split(',')
                .any(|a| a.trim() == "scope=node")
        {
            out.push((i as u32 + 1, target));
        }
    }
    out
}

impl Catalog {
    // owldex-impl: plugins.database.scope
    fn load(tree: &Tree) -> Result<Self, String> {
        let mut catalog = Self::default();
        let files = tree.files()?;
        catalog.nodes.insert(scope::ROOT.into());
        for path in files.iter().filter(|p| document(p)) {
            let mut owner = scope::parent(path);
            while scope::contains(scope::ROOT, owner) {
                catalog.nodes.insert(owner.into());
                if owner == scope::ROOT {
                    break;
                }
                owner = scope::parent(owner);
            }
        }
        if matches!(tree, Tree::Current) {
            catalog.nodes = host::nodes().into_iter().map(|n| n.path).collect();
            catalog.nodes.insert(scope::ROOT.into());
        }
        let mut registrations = BTreeSet::new();
        for reference in tree.references() {
            if matches!(reference.kind, host::ReferenceKind::Image)
                && let Some(path) = reference.resolved_path
                && attached(&path)
                && scope::contains(scope::ROOT, &path)
            {
                registrations.insert((scope::parent(&path).to_string(), path));
            }
        }
        for path in files.iter().filter(|p| document(p)) {
            let source = tree.read(path)?;
            for (line, target) in explicit_macros(&source) {
                match external_target(path, target) {
                    Ok(target) if target.ends_with(".dbml") => {
                        let owner = if attached(&target) && scope::contains(scope::ROOT, &target) {
                            scope::parent(&target)
                        } else {
                            scope::parent(path)
                        };
                        registrations.insert((owner.to_string(), target));
                    }
                    Ok(target) => catalog.issues.push(Issue {
                        path: path.clone(),
                        line,
                        message: format!("DBML ファイルではない: {target}"),
                    }),
                    Err(message) => catalog.issues.push(Issue {
                        path: path.clone(),
                        line,
                        message,
                    }),
                }
            }
        }
        for (owner, path) in registrations {
            let parsed = tree.read(&path).and_then(|source| {
                let mut definition = parser::parse(&source)?;
                if definition.title.is_empty() {
                    definition.title = path.clone();
                }
                Ok((source, definition))
            });
            match parsed {
                Ok((source, definition)) => catalog.contracts.push(Contract {
                    owner,
                    path,
                    source,
                    definition,
                }),
                Err(message) => catalog.issues.push(Issue {
                    path,
                    line: parser::error_line(&message),
                    message,
                }),
            }
        }
        Ok(catalog)
    }

    fn validate(&self) -> Result<(), String> {
        if let Some(issue) = self.issues.first() {
            return Err(format!("{}:{}: {}", issue.path, issue.line, issue.message));
        }
        Ok(())
    }

    fn scoped<'a>(&'a self, target: &str) -> impl Iterator<Item = &'a Contract> {
        let target = target.to_string();
        self.contracts
            .iter()
            .filter(move |c| scope::contains(&target, &c.owner))
    }
}

#[derive(Clone)]
struct Entry {
    owner: String,
    source: String,
    service: String,
    table_def: TableDef,
    change: &'static str,
}

impl Entry {
    fn key(&self) -> (String, String, String, String) {
        (
            self.owner.clone(),
            self.source.clone(),
            self.table_def.schema.clone(),
            self.table_def.name.clone(),
        )
    }

    fn identifier(&self) -> String {
        format!(
            "{} | {} | {}.{}",
            self.owner, self.source, self.table_def.schema, self.table_def.name
        )
    }
}

fn entries(contracts: impl Iterator<Item = impl std::borrow::Borrow<Contract>>) -> Vec<Entry> {
    let mut out = Vec::new();
    for c in contracts {
        let c = c.borrow();
        for table_def in &c.definition.tables {
            out.push(Entry {
                owner: c.owner.clone(),
                source: c.path.clone(),
                service: c.definition.title.clone(),
                table_def: table_def.clone(),
                change: "",
            });
        }
    }
    out
}

struct Selection {
    current: Catalog,
    previous: Option<Catalog>,
    target: String,
}

impl Selection {
    fn load(target: Option<&str>, against: Option<&str>) -> Result<Self, String> {
        let current = Catalog::load(&Tree::Current)?;
        current.validate()?;
        let previous = against
            .map(|name| {
                let tree =
                    host::open_worktree(name).ok_or_else(|| format!("worktree {name} がない"))?;
                let catalog = Catalog::load(&Tree::Other(tree))?;
                catalog.validate()?;
                Ok::<_, String>(catalog)
            })
            .transpose()?;
        let target = target.filter(|s| !s.is_empty()).unwrap_or(scope::ROOT);
        if !current.nodes.contains(target)
            && !previous.as_ref().is_some_and(|p| p.nodes.contains(target))
        {
            return Err(format!("ノードがない: {target}"));
        }
        Ok(Self {
            current,
            previous,
            target: target.to_string(),
        })
    }

    fn rows(&self) -> Vec<Entry> {
        let rows = entries(self.current.scoped(&self.target));
        let Some(previous) = &self.previous else {
            return rows;
        };
        let mut old: BTreeMap<_, _> = entries(previous.scoped(&self.target))
            .into_iter()
            .map(|r| (r.key(), r))
            .collect();
        let mut out = Vec::new();
        for mut row in rows {
            row.change = match old.remove(&row.key()) {
                None => "追加",
                Some(before)
                    if before.table_def != row.table_def || before.service != row.service =>
                {
                    "変更"
                }
                Some(_) => continue,
            };
            out.push(row);
        }
        out.extend(old.into_values().map(|mut row| {
            row.change = "削除";
            row
        }));
        out.sort_by_key(Entry::key);
        out
    }
}

fn columns(names: &[&str]) -> Vec<types::Column> {
    names
        .iter()
        .map(|name| types::Column {
            heading: (*name).into(),
            numeric: false,
            decimals: 0,
            compact: false,
        })
        .collect()
}

const HEADINGS: &[&str] = &[
    "DB",
    "スキーマ",
    "テーブル",
    "用途",
    "カラム数",
    "所属ノード",
    "定義元",
    "差分",
];

fn values(entry: &Entry) -> Vec<String> {
    vec![
        entry.service.clone(),
        entry.table_def.schema.clone(),
        entry.table_def.name.clone(),
        entry.table_def.summary.clone(),
        entry.table_def.count.to_string(),
        entry.owner.clone(),
        entry.source.clone(),
        entry.change.into(),
    ]
}

fn cells(values: Vec<String>) -> Vec<types::Cell> {
    values.into_iter().map(types::Cell::Text).collect()
}

fn table(rows: &[Entry], target: &str) -> types::Table {
    let mut groups: BTreeMap<String, Vec<types::Row>> = BTreeMap::new();
    for entry in rows {
        let section = scope::section(target, &entry.owner);
        let name = if section.is_empty() {
            "選択ノード自身"
        } else {
            section
        };
        let detail = entry
            .table_def
            .detail
            .as_object()
            .map(|fields| types::Detail {
                columns: columns(&["項目", "定義"]),
                rows: fields
                    .iter()
                    .map(|(key, value)| cells(vec![key.clone(), value.to_string()]))
                    .collect(),
            });
        groups.entry(name.into()).or_default().push(types::Row {
            cells: cells(values(entry)),
            detail,
        });
    }
    types::Table {
        lead: vec![format!("{target} — {} 件", rows.len())],
        columns: columns(HEADINGS),
        groups: groups
            .into_iter()
            .map(|(name, rows)| types::Group {
                name,
                rows,
                subtotal: None,
            })
            .collect(),
        totals: vec![],
    }
}

fn page_table(rows: &[Entry], target: &str) -> types::Table {
    let mut table = table(rows, target);
    for row in table.groups.iter_mut().flat_map(|g| &mut g.rows) {
        if let types::Cell::Text(owner) = &row.cells[5]
            && let Some(relative) = owner.strip_prefix(scope::ROOT)
        {
            let relative = relative.trim_start_matches('/');
            row.cells[5] = types::Cell::Link(types::LinkCell {
                text: owner.clone(),
                href: format!("../../specs/{relative}/"),
            });
        }
        if let types::Cell::Text(path) = &row.cells[6]
            && let Some(relative) = path.strip_prefix("docs/specs/")
        {
            row.cells[6] = types::Cell::Link(types::LinkCell {
                text: path.clone(),
                href: format!("../../files/{relative}"),
            });
        }
    }
    table
}

fn csv(rows: &[Entry]) -> String {
    fn line(values: impl IntoIterator<Item = String>) -> String {
        values
            .into_iter()
            .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(",")
            + "\r\n"
    }
    let mut out = "\u{feff}".to_string();
    out.push_str(&line(HEADINGS.iter().map(|s| (*s).into())));
    for row in rows {
        out.push_str(&line(values(row)));
    }
    out
}

impl check::Guest for Plugin {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        Ok(Catalog::load(&Tree::Current)?
            .issues
            .into_iter()
            .map(|issue| {
                let position = types::Position {
                    line: issue.line,
                    column: 1,
                };
                check::Finding {
                    path: issue.path,
                    span: types::Span {
                        start: position,
                        end: position,
                    },
                    severity: check::Severity::Error,
                    rule: "invalid-definition".into(),
                    message: issue.message,
                }
            })
            .collect())
    }
}

impl command::Guest for Plugin {
    fn run(name: String, input: String) -> Result<String, String> {
        let args: Value = serde_json::from_str(&input).map_err(|e| e.to_string())?;
        let target = args.get("target").and_then(Value::as_str);
        let against = args.get("against").and_then(Value::as_str);
        let selection = Selection::load(target, against)?;
        let rows = selection.rows();
        match name.as_str() {
            "list" => {
                let mut output = host::table_markdown(&table(&rows, &selection.target));
                for row in rows {
                    output.push_str(&format!(
                        "\n- {} — {}\n",
                        row.identifier(),
                        row.table_def.id
                    ));
                }
                Ok(output)
            }
            "show" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or("id を指定する")?;
                let matches: Vec<_> = rows
                    .iter()
                    .filter(|r| {
                        r.table_def.id == id || r.table_def.name == id || r.identifier() == id
                    })
                    .collect();
                match matches.as_slice() {
                    [row] => Ok(format!(
                        "{}\n{}\n",
                        row.identifier(),
                        serde_json::to_string_pretty(&row.table_def.detail)
                            .map_err(|e| e.to_string())?
                    )),
                    [] => Err(format!("テーブルがない: {id}")),
                    _ => Err(format!(
                        "テーブルを一意に選べない:\n{}",
                        matches
                            .iter()
                            .map(|r| r.identifier())
                            .collect::<Vec<_>>()
                            .join("\n")
                    )),
                }
            }
            _ => Err(format!("コマンドがない: {name}")),
        }
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn diagram(rows: &[Entry]) -> String {
    use std::fmt::Write as _;
    let width = 1200;
    let mut positions = BTreeMap::new();
    let mut y = 20;
    for row in rows {
        let height = 54 + 20 * (row.table_def.columns.len() + row.table_def.relations.len());
        positions.insert(
            (
                row.owner.clone(),
                row.source.clone(),
                row.table_def.id.clone(),
            ),
            (y, height),
        );
        y += height + 34;
    }
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {}\" role=\"img\" aria-label=\"ER 図\"><title>ER 図</title>",
        y.max(70)
    );
    for row in rows {
        let (y, height) = positions[&(
            row.owner.clone(),
            row.source.clone(),
            row.table_def.id.clone(),
        )];
        let _ = write!(
            out,
            "<rect x=\"20\" y=\"{y}\" width=\"580\" height=\"{height}\" rx=\"5\" fill=\"#f0f4fa\" stroke=\"#52647a\"/><text x=\"30\" y=\"{}\" font-size=\"15\" font-weight=\"bold\" fill=\"#18283c\">{}</text>",
            y + 22,
            xml(&format!("{} / {}", row.service, row.table_def.id))
        );
        for (i, column) in row.table_def.columns.iter().enumerate() {
            let _ = write!(
                out,
                "<text x=\"30\" y=\"{}\" font-size=\"13\" fill=\"#18283c\">{}</text>",
                y + 44 + i * 20,
                xml(column)
            );
        }
        for (i, (target, label)) in row.table_def.relations.iter().enumerate() {
            let start = y + 44 + 20 * (row.table_def.columns.len() + i);
            let lane = 640 + (i % 12) * 20;
            let _ = write!(
                out,
                "<text x=\"30\" y=\"{start}\" font-size=\"12\" fill=\"#52647a\">{}</text>",
                xml(&format!("{label} → {target}"))
            );
            if let Some((end, _)) =
                positions.get(&(row.owner.clone(), row.source.clone(), target.clone()))
            {
                let end = end + 18;
                let _ = write!(
                    out,
                    "<path d=\"M600 {start} H{lane} V{end} H600\" fill=\"none\" stroke=\"#52647a\"/>"
                );
            } else {
                let _ = write!(
                    out,
                    "<path d=\"M600 {start} H{lane}\" stroke=\"#52647a\" stroke-dasharray=\"4 3\"/><text x=\"{}\" y=\"{}\" font-size=\"12\">{} (外部参照)</text>",
                    lane + 5,
                    start,
                    xml(target)
                );
            }
        }
    }
    out.push_str("</svg>");
    out
}

impl exporter::Guest for Plugin {
    fn build(
        format: String,
        target: Option<String>,
        against: Option<String>,
    ) -> Result<Vec<exporter::OutputFile>, String> {
        let selection = Selection::load(target.as_deref(), against.as_deref())?;
        let rows = selection.rows();
        let file = |path: String, data: String| exporter::OutputFile {
            path,
            data: data.into_bytes(),
        };
        match format.as_str() {
            "database-csv" => Ok(vec![file("database.csv".into(), csv(&rows))]),
            "database-markdown" => Ok(vec![file(
                "database.md".into(),
                host::table_markdown(&table(&rows, &selection.target)),
            )]),
            "database-er-svg" => Ok(vec![file("database.svg".into(), diagram(&rows))]),
            "database-dbml" => {
                let mut files = BTreeMap::new();
                let catalogs = [
                    ("current", Some(&selection.current)),
                    ("against", selection.previous.as_ref()),
                ];
                for (side, catalog) in catalogs {
                    if let Some(catalog) = catalog {
                        for contract in catalog.scoped(&selection.target) {
                            let path = if selection.previous.is_some() {
                                format!("{side}/{}", contract.path)
                            } else {
                                contract.path.clone()
                            };
                            files.insert(path, contract.source.clone());
                        }
                    }
                }
                Ok(files
                    .into_iter()
                    .map(|(path, source)| file(path, source))
                    .collect())
            }
            _ => Err(format!("書き出し形式がない: {format}")),
        }
    }
}

fn file_rows(path: &str, owner: &str) -> Result<Vec<Entry>, String> {
    let source = Tree::Current.read(path)?;
    let mut definition = parser::parse(&source)?;
    if definition.title.is_empty() {
        definition.title = path.into();
    }
    Ok(entries(std::iter::once(&Contract {
        owner: owner.into(),
        path: path.into(),
        source,
        definition,
    })))
}

impl render::Guest for Plugin {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        let output = match target {
            render::Target::Page(call) => {
                let node = call
                    .name
                    .strip_prefix("index/")
                    .or_else(|| call.name.strip_prefix("er/"))
                    .unwrap_or(scope::ROOT);
                let selection = Selection::load(Some(node), call.against.as_deref())?;
                if call.name == "er" || call.name.starts_with("er/") {
                    return Ok(Some(render::Fragment::Diagram(diagram(&selection.rows()))));
                }
                page_table(&selection.rows(), node)
            }
            render::Target::BlockMacro(call) => {
                let owner = scope::parent(&call.document);
                if call.target.is_empty()
                    || call
                        .attributes
                        .iter()
                        .any(|a| a.name == "scope" && a.value == "node")
                {
                    let node = if call.target.is_empty() {
                        owner
                    } else {
                        &call.target
                    };
                    let selection = Selection::load(Some(node), None)?;
                    table(&selection.rows(), node)
                } else {
                    let path = external_target(&call.document, &call.target)?;
                    table(&file_rows(&path, owner)?, owner)
                }
            }
            render::Target::AttachedImage(call) => {
                let owner = scope::parent(&call.path);
                return Ok(Some(render::Fragment::Diagram(diagram(&file_rows(
                    &call.path, owner,
                )?))));
            }
            render::Target::AttachedFileView(path) => {
                let owner = scope::parent(&path);
                table(&file_rows(&path, owner)?, owner)
            }
            _ => return Ok(None),
        };
        Ok(Some(render::Fragment::Table(output)))
    }
}

#[allow(unsafe_code)]
mod export {
    use super::Plugin;
    crate::bindings::export!(Plugin with_types_in crate::bindings);
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: plugins.database.scope
    #[test]
    fn nested_scope_and_empty_node() {
        let mut catalog = Catalog {
            nodes: [
                "docs/specs",
                "docs/specs/a",
                "docs/specs/a/empty",
                "docs/specs/ab",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            ..Catalog::default()
        };
        for owner in ["docs/specs/a", "docs/specs/a/deep", "docs/specs/ab"] {
            catalog.contracts.push(Contract {
                owner: owner.into(),
                path: format!("{owner}/test.schema.dbml"),
                source: String::new(),
                definition: Definition {
                    title: "DB".into(),
                    tables: vec![],
                },
            });
        }
        assert_eq!(catalog.scoped("docs/specs/a").count(), 2);
        assert_eq!(catalog.scoped("docs/specs/a/empty").count(), 0);
        assert_eq!(
            explicit_macros("database-index::docs/specs/a[scope=node]\ndatabase-index::x.dbml[]"),
            [(2, "x.dbml")]
        );
    }

    // owldex-test: plugins.database.guide
    #[test]
    fn instructions_fit_and_have_no_final_punctuation() {
        let index = format!(
            "[database]\n{SUMMARY}\n- {WHEN}は、owldex://guide/database/writing を読んでから進める"
        );
        assert!(index.chars().count() <= 300);
        for line in include_str!("writing.txt").lines() {
            assert!(!line.ends_with(['。', '、']));
        }
    }
}
