//! 公式 api プラグイン

mod parser;
#[path = "../../shared/node_scope.rs"]
mod scope;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:api/api",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, command, exporter, manifest, render};
use bindings::owldex::plugin::{host, types};
use parser::{Definition, Operation};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

struct Plugin;

const SUMMARY: &str = "OpenAPI で API の契約を管理し、一覧と詳細を表示する";
const WHEN: &str = "API を設計・実装・変更するとき";

impl manifest::Guest for Plugin {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "api".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            directory: None,
            attached_forms: ["yaml", "json"]
                .into_iter()
                .map(|extension| manifest::AttachedForm {
                    kind: "openapi".into(),
                    extension: extension.into(),
                })
                .collect(),
            attributes: vec![],
            check_scope: manifest::CheckScope::ATTACHED_FILES
                | manifest::CheckScope::SPEC_DOCUMENTS,
            rules: vec![manifest::Rule {
                name: "invalid-definition".into(),
                description: "OpenAPI の構文と参照を確かめる".into(),
            }],
            block_macros: vec!["api-index".into()],
            export_formats: [
                ("api-openapi", "OpenAPI", "元の OpenAPI 定義"),
                ("api-csv", "API 一覧（CSV）", "API の操作ごとの CSV"),
                (
                    "api-markdown",
                    "API 一覧（Markdown）",
                    "API 一覧の Markdown",
                ),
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
            commands: [("list", "API の一覧"), ("show", "API の詳細")]
                .into_iter()
                .map(|(name, description)| manifest::Command {
                    name: name.into(),
                    description: description.into(),
                    input_schema: serde_json::json!({
                        "type":"object",
                        "properties":{
                            "target":{"type":"string","description":"worktree ルート相対のノード"},
                            "against":{"type":"string","description":"比べる worktree"},
                            "id":{"type":"string","description":"operationId または操作の識別子"}
                        },
                        "additionalProperties":false
                    })
                    .to_string(),
                })
                .collect(),
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![manifest::Page {
                    name: "index".into(),
                    title: "API 一覧".into(),
                }],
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
    path.ends_with(".openapi.yaml") || path.ends_with(".openapi.json")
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
        if let Some(call) = line.strip_prefix("api-index::")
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
    // owldex-impl: plugins.api.scope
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
                    Ok(target) => {
                        let owner = if attached(&target) && scope::contains(scope::ROOT, &target) {
                            scope::parent(&target)
                        } else {
                            scope::parent(path)
                        };
                        registrations.insert((owner.to_string(), target));
                    }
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
                let root = parser::parse_value(&source)?;
                let definition = parser::parse(&root)?;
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
                    line: 1,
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
    operation: Operation,
    change: &'static str,
}

impl Entry {
    fn key(&self) -> (String, String, String, String) {
        (
            self.owner.clone(),
            self.source.clone(),
            self.operation.method.clone(),
            self.operation.path.clone(),
        )
    }

    fn identifier(&self) -> String {
        format!(
            "{} | {} | {} {}",
            self.owner, self.source, self.operation.method, self.operation.path
        )
    }
}

fn entries(contracts: impl Iterator<Item = impl std::borrow::Borrow<Contract>>) -> Vec<Entry> {
    let mut out = Vec::new();
    for c in contracts {
        let c = c.borrow();
        for operation in &c.definition.operations {
            out.push(Entry {
                owner: c.owner.clone(),
                source: c.path.clone(),
                service: c.definition.title.clone(),
                operation: operation.clone(),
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
                    if before.operation != row.operation || before.service != row.service =>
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
    "サービス",
    "タグ",
    "メソッド",
    "パス",
    "概要",
    "所属ノード",
    "定義元",
    "差分",
];

fn values(entry: &Entry) -> Vec<String> {
    vec![
        entry.service.clone(),
        entry.operation.tags.clone(),
        entry.operation.method.clone(),
        entry.operation.path.clone(),
        entry.operation.summary.clone(),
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
            .operation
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
                        row.operation.id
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
                    .filter(|r| r.operation.id == id || r.identifier() == id)
                    .collect();
                match matches.as_slice() {
                    [row] => Ok(format!(
                        "{}\n{}\n",
                        row.identifier(),
                        serde_json::to_string_pretty(&row.operation.detail)
                            .map_err(|e| e.to_string())?
                    )),
                    [] => Err(format!("操作がない: {id}")),
                    _ => Err(format!(
                        "操作を一意に選べない:\n{}",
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
            "api-csv" => Ok(vec![file("api.csv".into(), csv(&rows))]),
            "api-markdown" => Ok(vec![file(
                "api.md".into(),
                host::table_markdown(&table(&rows, &selection.target)),
            )]),
            "api-openapi" => {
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
    let definition = parser::parse(&parser::parse_value(&source)?)?;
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
                let node = call.name.strip_prefix("index/").unwrap_or(scope::ROOT);
                let selection = Selection::load(Some(node), call.against.as_deref())?;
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
                table(&file_rows(&call.path, owner)?, owner)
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

    // owldex-test: plugins.api.scope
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
                path: format!("{owner}/test.openapi.yaml"),
                source: String::new(),
                definition: Definition {
                    title: "API".into(),
                    operations: vec![],
                },
            });
        }
        assert_eq!(catalog.scoped("docs/specs/a").count(), 2);
        assert_eq!(catalog.scoped("docs/specs/a/empty").count(), 0);
        assert_eq!(
            explicit_macros("api-index::docs/specs/a[scope=node]\napi-index::x.yaml[]"),
            [(2, "x.yaml")]
        );
    }

    // owldex-test: plugins.api.guide
    #[test]
    fn instructions_fit_and_have_no_final_punctuation() {
        let index =
            format!("[api]\n{SUMMARY}\n- {WHEN}は、owldex://guide/api/writing を読んでから進める");
        assert!(index.chars().count() <= 300);
        for line in include_str!("writing.txt").lines() {
            assert!(!line.ends_with(['。', '、']));
        }
    }
}
