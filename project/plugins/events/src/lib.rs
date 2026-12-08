//! 公式 events プラグイン

mod guide;
pub mod model;
#[path = "../../shared/node_scope.rs"]
mod scope;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:events/events",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, command, exporter, manifest, render};
use bindings::owldex::plugin::{host, types};
use model::Event;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use scope::{ROOT, parent, resolve as resolve_path};
const SCHEMA: &str = r#"{"type":"object","properties":{"target":{"type":"string","description":"worktree ルートからのノードのパス"},"against":{"type":"string","description":"比べる worktree の名前"},"id":{"type":"string","description":"一覧で得たイベント識別子"}},"additionalProperties":false}"#;

struct Plugin;

impl manifest::Guest for Plugin {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "events".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            directory: None,
            attached_forms: [
                ("asyncapi", "yaml"),
                ("asyncapi", "json"),
                ("events", "yaml"),
            ]
            .into_iter()
            .map(|(kind, extension)| manifest::AttachedForm {
                kind: kind.into(),
                extension: extension.into(),
            })
            .collect(),
            attributes: vec![],
            check_scope: manifest::CheckScope::ATTACHED_FILES
                | manifest::CheckScope::SPEC_DOCUMENTS,
            rules: vec![manifest::Rule {
                name: "contract".into(),
                description: "イベント定義と参照の検査".into(),
            }],
            block_macros: vec!["events-index".into()],
            export_formats: [
                ("events-csv", "イベント一覧（CSV）"),
                ("events-markdown", "イベント一覧（Markdown）"),
                ("events-asyncapi", "AsyncAPI（元の定義）"),
                ("events-yaml", "内部イベント（元の YAML）"),
            ]
            .into_iter()
            .map(|(name, label)| manifest::ExportFormat {
                name: name.into(),
                label: label.into(),
                description: label.into(),
                uses_target: true,
                uses_against: true,
            })
            .collect(),
            commands: [
                ("list", "対象ノード配下のイベントを一覧する"),
                ("show", "一覧の識別子または名前からイベントの詳細を読む"),
            ]
            .into_iter()
            .map(|(name, description)| manifest::Command {
                name: name.into(),
                description: description.into(),
                input_schema: SCHEMA.into(),
            })
            .collect(),
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![manifest::Page {
                    name: "index".into(),
                    title: "イベント一覧".into(),
                }],
                attached_file_view: true,
                custom_elements: vec![],
            },
            instructions: Some(guide::instructions()),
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
            Self::Current => host::list_files(ROOT),
            Self::Other(other) => other.list_files(ROOT),
        };
        match result {
            Ok(files) => Ok(files),
            Err(host::FileError::NotFound) => Ok(vec![]),
            Err(e) => Err(format!("{ROOT}: {e:?}")),
        }
    }

    fn read(&self, path: &str) -> Result<String, String> {
        match self {
            Self::Current => host::read_text(path),
            Self::Other(other) => other.read_text(path),
        }
        .map_err(|e| format!("{path}: {e:?}"))
    }
}

fn attached(path: &str) -> bool {
    [".asyncapi.yaml", ".asyncapi.json", ".events.yaml"]
        .iter()
        .any(|suffix| path.ends_with(*suffix))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    owner: String,
    path: String,
    event: Event,
    change: String,
}

impl Entry {
    fn key(&self) -> String {
        serde_json::json!([self.owner, self.path, self.event.id]).to_string()
    }

    fn fields(&self) -> Vec<String> {
        vec![
            self.event.name.clone(),
            self.event.trigger.clone(),
            self.event.emitter.clone(),
            self.event.listeners.clone(),
            self.event.summary.clone(),
            self.event.category.clone(),
            self.owner.clone(),
            self.path.clone(),
            self.change.clone(),
            self.key(),
        ]
    }
}

#[derive(Default)]
struct Catalog {
    nodes: BTreeSet<String>,
    sources: BTreeMap<(String, String), String>,
    entries: Vec<Entry>,
    errors: Vec<(String, String, u32, String)>,
}

fn index_calls(source: &str) -> Vec<(u32, &str, bool)> {
    let mut fence = None;
    let mut calls = Vec::new();
    for (i, line) in source.lines().enumerate() {
        let line = line.trim_end();
        if matches!(line, "----" | "...." | "////" | "++++") {
            if fence == Some(line) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(line);
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        if let Some((target, attrs)) = line
            .strip_prefix("events-index::")
            .and_then(|s| s.split_once('['))
            && attrs.ends_with(']')
        {
            let node = attrs
                .trim_end_matches(']')
                .split(',')
                .any(|a| a.trim() == "scope=node");
            calls.push((i as u32 + 1, target, node));
        }
    }
    calls
}

// owldex-impl: plugins.events.scope
impl Catalog {
    fn load(tree: &Tree) -> Result<Self, String> {
        let files = tree.files()?;
        let mut catalog = Self {
            nodes: match tree {
                Tree::Current => host::nodes().into_iter().map(|n| n.path).collect(),
                Tree::Other(_) => files
                    .iter()
                    .filter(|p| p.ends_with("/index.adoc"))
                    .map(|p| parent(p).to_string())
                    .collect(),
            },
            ..Self::default()
        };
        catalog.nodes.insert(ROOT.into());
        let mut registrations = BTreeSet::new();
        for path in &files {
            let owner = parent(path);
            if attached(path) && catalog.nodes.contains(owner) {
                registrations.insert((owner.to_string(), path.clone()));
            }
            if !path.ends_with(".adoc") || !catalog.nodes.contains(owner) {
                continue;
            }
            let source = tree.read(path)?;
            for (line, target, node) in index_calls(&source) {
                if target.is_empty() {
                    continue;
                }
                if node {
                    if !catalog.nodes.contains(target) {
                        catalog.errors.push((
                            owner.to_string(),
                            path.clone(),
                            line,
                            format!("ノードがない: {target}"),
                        ));
                    }
                    continue;
                }
                match resolve_path(path, target) {
                    Ok(resolved) => {
                        let registered_owner =
                            if attached(&resolved) && catalog.nodes.contains(parent(&resolved)) {
                                parent(&resolved).to_string()
                            } else {
                                owner.to_string()
                            };
                        registrations.insert((registered_owner, resolved));
                    }
                    Err(e) => catalog
                        .errors
                        .push((owner.to_string(), path.clone(), line, e)),
                }
            }
        }
        for (owner, path) in registrations {
            match tree.read(&path).and_then(|source| {
                let events = parse_file(&path, &source)?;
                Ok((source, events))
            }) {
                Ok((source, events)) => {
                    catalog
                        .sources
                        .insert((owner.clone(), path.clone()), source);
                    catalog
                        .entries
                        .extend(events.into_iter().map(|event| Entry {
                            owner: owner.clone(),
                            path: path.clone(),
                            event,
                            change: String::new(),
                        }));
                }
                Err(e) => catalog.errors.push((owner, path, diagnostic_line(&e), e)),
            }
        }
        catalog.entries.sort_by_key(Entry::key);
        Ok(catalog)
    }

    fn select(&self, target: &str) -> Vec<Entry> {
        let mut seen = BTreeSet::new();
        self.entries
            .iter()
            .filter(|e| scope::contains(target, &e.owner))
            .filter(|e| seen.insert((e.path.clone(), e.event.id.clone())))
            .cloned()
            .collect()
    }

    fn ensure_valid(&self, target: &str) -> Result<(), String> {
        if let Some((_, path, line, error)) = self
            .errors
            .iter()
            .find(|(owner, _, _, _)| scope::contains(target, owner))
        {
            return Err(format!("{path}:{line}: {error}"));
        }
        Ok(())
    }
}

fn diagnostic_line(error: &str) -> u32 {
    error
        .rsplit_once("line ")
        .and_then(|(_, tail)| tail.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

fn parse_file(path: &str, source: &str) -> Result<Vec<Event>, String> {
    if path.ends_with(".json") {
        serde_json::from_str::<Value>(source).map_err(|e| e.to_string())?;
    }
    let expected = if path.ends_with(".events.yaml") {
        Some(false)
    } else if path.ends_with(".asyncapi.yaml") || path.ends_with(".asyncapi.json") {
        Some(true)
    } else {
        None
    };
    model::parse_as(source, expected)
}

fn single(path: &str, owner: &str) -> Result<Vec<Entry>, String> {
    let source = Tree::Current.read(path)?;
    Ok(parse_file(path, &source)?
        .into_iter()
        .map(|event| Entry {
            owner: owner.into(),
            path: path.into(),
            event,
            change: String::new(),
        })
        .collect())
}

struct Selection {
    entries: Vec<Entry>,
    current: Catalog,
    previous: Option<Catalog>,
}

fn selection(target: &str, against: Option<&str>) -> Result<Selection, String> {
    let current = Catalog::load(&Tree::Current)?;
    current.ensure_valid(target)?;
    let previous = against
        .map(|name| {
            let tree =
                host::open_worktree(name).ok_or_else(|| format!("worktree がない: {name}"))?;
            Catalog::load(&Tree::Other(tree))
        })
        .transpose()?;
    if let Some(base) = &previous {
        base.ensure_valid(target)?;
    }
    if !current.nodes.contains(target)
        && !previous.as_ref().is_some_and(|c| c.nodes.contains(target))
    {
        return Err(format!("ノードがない: {target}"));
    }
    let mut entries = current.select(target);
    if let Some(base) = &previous {
        let mut old: BTreeMap<_, _> = base
            .select(target)
            .into_iter()
            .map(|e| (e.key(), e))
            .collect();
        entries.retain_mut(|entry| {
            entry.change = match old.remove(&entry.key()) {
                None => "追加",
                Some(before) if before.event != entry.event => "変更",
                Some(_) => return false,
            }
            .into();
            true
        });
        for (_, mut entry) in old {
            entry.change = "削除".into();
            entries.push(entry);
        }
        entries.sort_by_key(Entry::key);
    }
    Ok(Selection {
        entries,
        current,
        previous,
    })
}

const HEADINGS: [&str; 10] = [
    "イベント名",
    "発火条件",
    "発火元",
    "受信先",
    "概要",
    "分類",
    "所属ノード",
    "定義元",
    "差分",
    "識別子",
];

fn column(heading: &str) -> types::Column {
    types::Column {
        heading: heading.into(),
        numeric: false,
        decimals: 0,
        compact: false,
    }
}

fn text_cells(values: Vec<String>) -> Vec<types::Cell> {
    values.into_iter().map(types::Cell::Text).collect()
}

fn table(entries: &[Entry], target: &str) -> types::Table {
    let mut groups: BTreeMap<String, Vec<types::Row>> = BTreeMap::new();
    for e in entries {
        let detail = e.event.detail.as_object().map(|fields| types::Detail {
            columns: vec![column("項目"), column("内容")],
            rows: fields
                .iter()
                .map(|(k, v)| text_cells(vec![k.clone(), v.to_string()]))
                .collect(),
        });
        groups
            .entry(match scope::section(target, &e.owner) {
                "" => "選択ノード自身".to_string(),
                section => section.to_string(),
            })
            .or_default()
            .push(types::Row {
                cells: text_cells(e.fields()),
                detail,
            });
    }
    types::Table {
        lead: vec![format!("{target} — {} 件", entries.len())],
        columns: HEADINGS.iter().map(|h| column(h)).collect(),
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

/// ページ内のリンクは現在の worktree の URL を基準にする。
fn page_table(entries: &[Entry], target: &str) -> types::Table {
    let mut table = table(entries, target);
    for group in &mut table.groups {
        for row in &mut group.rows {
            if let types::Cell::Text(owner) = &row.cells[6]
                && let Some(relative) = owner.strip_prefix(ROOT)
            {
                let relative = relative.trim_start_matches('/');
                row.cells[6] = types::Cell::Link(types::LinkCell {
                    text: owner.clone(),
                    href: format!("../../specs/{relative}/"),
                });
            }
            if let types::Cell::Text(path) = &row.cells[7]
                && let Some(relative) = path.strip_prefix("docs/specs/")
            {
                row.cells[7] = types::Cell::Link(types::LinkCell {
                    text: path.clone(),
                    href: format!("../../files/{relative}"),
                });
            }
        }
    }
    table
}

fn csv(entries: &[Entry]) -> String {
    fn quote(s: &str) -> String {
        format!("\"{}\"", s.replace('"', "\"\""))
    }
    let mut output = HEADINGS.join(",");
    output.push('\n');
    for e in entries {
        output.push_str(
            &e.fields()
                .iter()
                .map(|s| quote(s))
                .collect::<Vec<_>>()
                .join(","),
        );
        output.push('\n');
    }
    output
}

impl check::Guest for Plugin {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        Ok(Catalog::load(&Tree::Current)?
            .errors
            .into_iter()
            .map(|(_, path, line, message)| {
                let pos = types::Position { line, column: 1 };
                check::Finding {
                    path,
                    span: types::Span {
                        start: pos,
                        end: pos,
                    },
                    severity: check::Severity::Error,
                    rule: "contract".into(),
                    message,
                }
            })
            .collect())
    }
}

fn arg<'a>(value: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match value.get(key) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("{key} は文字列にする")),
    }
}

impl command::Guest for Plugin {
    fn run(name: String, input: String) -> Result<String, String> {
        let args: Value = serde_json::from_str(&input).map_err(|e| e.to_string())?;
        let target = arg(&args, "target")?
            .filter(|s| !s.is_empty())
            .unwrap_or(ROOT);
        let s = selection(target, arg(&args, "against")?)?;
        match name.as_str() {
            "list" => Ok(host::table_markdown(&table(&s.entries, target))),
            "show" => {
                let id = arg(&args, "id")?.ok_or("id を指定する")?;
                let matches: Vec<_> = s
                    .entries
                    .iter()
                    .filter(|e| e.key() == id || e.event.name == id)
                    .collect();
                match matches.as_slice() {
                    [entry] => Ok(serde_json::to_string_pretty(&serde_json::json!({
                        "id": entry.key(),
                        "owner": entry.owner,
                        "path": entry.path,
                        "change": entry.change,
                        "definition": entry.event.detail,
                    }))
                    .map_err(|e| e.to_string())?),
                    [] => Err(format!("イベントがない: {id}")),
                    _ => Err(format!(
                        "イベントが曖昧: {}",
                        matches
                            .iter()
                            .map(|e| e.key())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                }
            }
            _ => Err(format!("コマンドがない: {name}")),
        }
    }
}

// owldex-impl: plugins.events.output
impl exporter::Guest for Plugin {
    fn build(
        format: String,
        target: Option<String>,
        against: Option<String>,
    ) -> Result<Vec<exporter::OutputFile>, String> {
        let target = target.as_deref().filter(|s| !s.is_empty()).unwrap_or(ROOT);
        let s = selection(target, against.as_deref())?;
        let output = |path: String, data: String| exporter::OutputFile {
            path,
            data: data.into_bytes(),
        };
        match format.as_str() {
            "events-csv" => Ok(vec![output("events.csv".into(), csv(&s.entries))]),
            "events-markdown" => Ok(vec![output(
                "events.md".into(),
                host::table_markdown(&table(&s.entries, target)),
            )]),
            "events-asyncapi" | "events-yaml" => {
                let mut files = BTreeMap::new();
                let mut add = |catalog: &Catalog, prefix: &str| {
                    for ((owner, path), text) in &catalog.sources {
                        if !scope::contains(target, owner) {
                            continue;
                        }
                        let Ok(value) = serde_yaml::from_str::<serde_yaml::Value>(text) else {
                            continue;
                        };
                        let asyncapi = value.get("asyncapi").is_some();
                        if asyncapi == (format == "events-asyncapi") {
                            files.insert(format!("{prefix}{path}"), text.clone());
                        }
                    }
                };
                if let Some(base) = &s.previous {
                    add(&s.current, "current/");
                    add(base, "against/");
                } else {
                    add(&s.current, "");
                }
                Ok(files
                    .into_iter()
                    .map(|(path, data)| output(path, data))
                    .collect())
            }
            _ => Err(format!("形式がない: {format}")),
        }
    }
}

impl render::Guest for Plugin {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        let (entries, scope) = match target {
            render::Target::Page(call) => {
                let scope = if call.name == "index" {
                    ROOT.to_string()
                } else if let Some(path) = call.name.strip_prefix("index/") {
                    path.to_string()
                } else {
                    return Ok(None);
                };
                let s = selection(&scope, call.against.as_deref())?;
                return Ok(Some(render::Fragment::Table(page_table(
                    &s.entries, &scope,
                ))));
            }
            render::Target::AttachedFileView(path) => {
                let scope = parent(&path).to_string();
                (single(&path, &scope)?, scope)
            }
            render::Target::AttachedImage(call) => {
                let scope = parent(&call.path).to_string();
                (single(&call.path, &scope)?, scope)
            }
            render::Target::BlockMacro(call) if call.name == "events-index" => {
                let scope = parent(&call.document).to_string();
                if call.target.is_empty() {
                    (selection(&scope, None)?.entries, scope)
                } else if call
                    .attributes
                    .iter()
                    .any(|a| a.name == "scope" && a.value == "node")
                {
                    let scope = call.target;
                    (selection(&scope, None)?.entries, scope)
                } else {
                    let path = resolve_path(&call.document, &call.target)?;
                    (single(&path, &scope)?, scope)
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(render::Fragment::Table(table(&entries, &scope))))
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

    // owldex-test: plugins.events.scope
    #[test]
    fn resolves_external_paths_and_scopes() {
        assert_eq!(
            resolve_path("docs/specs/a/index.adoc", "../../../app/asyncapi.yaml").unwrap(),
            "app/asyncapi.yaml"
        );
        assert!(resolve_path("docs/specs/index.adoc", "../../../bad.yaml").is_err());
        assert!(resolve_path("docs/specs/index.adoc", "https://example.com/a.yaml").is_err());
        let calls = index_calls(
            "----\nevents-index::fake[]\n----\nevents-index::[]\nevents-index::docs/specs/a[scope=node]\n",
        );
        assert_eq!(calls, vec![(4, "", false), (5, "docs/specs/a", true)]);
    }

    // owldex-test: plugins.events.guide
    #[test]
    fn instruction_budget() {
        let guide = guide::instructions();
        let mut text = format!("[events] {}", guide.summary);
        for g in guide.guides {
            text.push_str(&format!(
                "\n- {}は、owldex://guide/events/{} を読んでから進める",
                g.when, g.name
            ));
        }
        assert!(text.chars().count() <= 300);
    }

    // owldex-test: plugins.events.output
    #[test]
    fn empty_csv() {
        assert_eq!(csv(&[]), format!("{}\n", HEADINGS.join(",")));
    }
}
