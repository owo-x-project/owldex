//! 公式 batch プラグイン。
pub mod model;
use model::{Finding, Job, ROOT, SUFFIX};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:batch/batch",
        path: ["../wit", "wit"],
        generate_all,
    });
}
use bindings::exports::owldex::plugin::{check, command, exporter, manifest, render};
use bindings::owldex::plugin::{host, types};
struct Plugin;

pub const SUMMARY: &str = "定期実行や非同期ジョブの起動条件、処理仕様、運用上の制約を管理する";
pub const WHEN: &str = "バッチや非同期ジョブを設計・実装・変更するとき";
pub const GUIDE: &str = include_str!("writing.md");

impl manifest::Guest for Plugin {
    // owldex-impl: plugins.batch.guide
    fn get() -> manifest::Info {
        manifest::Info {
            name: "batch".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            directory: None,
            attached_forms: vec![manifest::AttachedForm { kind: "batch".into(), extension: "yaml".into() }],
            attributes: vec![],
            check_scope: manifest::CheckScope::ATTACHED_FILES | manifest::CheckScope::SPEC_DOCUMENTS,
            rules: vec![manifest::Rule { name: "invalid-job".into(), description: "ジョブの定義と依存を検査する".into() }],
            block_macros: vec!["batch-index".into()],
            export_formats: ["yaml", "csv", "markdown"].into_iter().map(|f| manifest::ExportFormat {
                name: format!("batch-{f}"),
                label: format!("バッチ（{f}）"),
                description: "指定したノード配下のジョブを書き出す".into(),
                uses_target: true,
                uses_against: true,
            }).collect(),
            commands: ["list", "show"].into_iter().map(|name| manifest::Command {
                name: name.into(),
                description: if name == "list" { "ジョブの一覧を返す".into() } else { "ジョブの詳細を返す".into() },
                input_schema: json!({"type":"object","properties":{"target":{"type":"string"},"against":{"type":"string"},"id":{"type":"string"}},"additionalProperties":false}).to_string(),
            }).collect(),
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![manifest::Page { name: "nodes".into(), title: "バッチ・非同期ジョブ".into() }],
                attached_file_view: true,
                custom_elements: vec![],
            },
            instructions: Some(manifest::Instructions {
                summary: SUMMARY.into(),
                guides: vec![manifest::Guide { when: WHEN.into(), name: "writing".into(), content: GUIDE.into() }],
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
        match match self {
            Self::Current => host::list_files(ROOT),
            Self::Other(w) => w.list_files(ROOT),
        } {
            Ok(files) => Ok(files),
            Err(host::FileError::NotFound) => Ok(vec![]),
            Err(e) => Err(format!("{e:?}")),
        }
    }
    fn read(&self, p: &str) -> Result<String, String> {
        match self {
            Self::Current => host::read_text(p),
            Self::Other(w) => w.read_text(p),
        }
        .map_err(|e| format!("{p}: {e:?}"))
    }
    fn refs(&self) -> Vec<host::Reference> {
        match self {
            Self::Current => host::references(),
            Self::Other(w) => w.references(),
        }
    }
    fn nodes(&self, files: &[String]) -> BTreeSet<String> {
        match self {
            Self::Current => host::nodes().into_iter().map(|n| n.path).collect(),
            Self::Other(_) => files
                .iter()
                .filter(|p| p.ends_with("/index.adoc"))
                .map(|p| model::parent(p).to_string())
                .collect(),
        }
    }
}

struct Catalog {
    nodes: BTreeSet<String>,
    jobs: Vec<Job>,
    definitions: BTreeMap<String, String>,
    findings: Vec<Finding>,
}

fn macros(blocks: Vec<host::Block>, document: &str, result: &mut Vec<(String, String)>) {
    for b in blocks {
        if b.macro_name().as_deref() == Some("batch-index")
            && let Some(t) = b.target()
            && t.ends_with(SUFFIX)
            && !b
                .attributes()
                .iter()
                .any(|a| a.name == "scope" && a.value == "node")
        {
            result.push((document.into(), t));
        }
        macros(b.children(), document, result);
    }
}

fn other_macros(source: &str, path: &str, out: &mut Vec<(String, String)>) {
    // 比較側は文書ブロックのホスト API がない。リテラル・ソースブロックを除く。
    let mut fence = None;
    for line in source.lines() {
        let l = line.trim();
        if let Some(f) = fence {
            if l == f {
                fence = None;
            }
            continue;
        }
        if matches!(l, "----" | "...." | "++++" | "////") {
            fence = Some(l);
            continue;
        }
        if let Some((t, _)) = l
            .strip_prefix("batch-index::")
            .and_then(|s| s.split_once('['))
            && l.ends_with(']')
            && t.ends_with(SUFFIX)
        {
            out.push((path.into(), t.into()));
        }
    }
}

// owldex-impl: plugins.batch.scope
fn load(tree: &Tree) -> Result<Catalog, String> {
    let files = tree.files()?;
    let mut nodes = tree.nodes(&files);
    nodes.insert(ROOT.into());
    let mut registered = BTreeMap::new();
    for path in &files {
        if path.ends_with(SUFFIX) {
            let node = model::parent(path);
            if nodes.contains(node) {
                registered.insert(path.clone(), node.to_string());
            }
        }
    }
    let mut findings = Vec::new();
    let mut used = BTreeSet::new();
    for r in tree.refs() {
        if matches!(r.kind, host::ReferenceKind::Image)
            && r.target.ends_with(SUFFIX)
            && let Some(p) = r.resolved_path
        {
            used.insert(p);
        }
    }
    let mut calls = Vec::new();
    match tree {
        Tree::Current => {
            for d in host::documents() {
                macros(d.blocks(), &d.path(), &mut calls);
            }
        }
        Tree::Other(_) => {
            for p in files.iter().filter(|p| p.ends_with(".adoc")) {
                other_macros(&tree.read(p)?, p, &mut calls);
            }
        }
    }
    for (doc, target) in calls {
        let node = model::parent(&doc);
        match model::resolve(&doc, &target) {
            Ok(p) => {
                used.insert(p.clone());
                registered.entry(p).or_insert_with(|| node.into());
            }
            Err(message) => findings.push(Finding {
                path: doc,
                line: 1,
                column: 1,
                message,
            }),
        }
    }
    let mut jobs = Vec::new();
    let mut definitions = BTreeMap::new();
    for (path, node) in registered {
        if !used.contains(&path) {
            findings.push(Finding {
                path: path.clone(),
                line: 1,
                column: 1,
                message: "付随ファイルが正本から参照されていない".into(),
            });
        }
        match tree.read(&path) {
            Ok(s) => match model::parse(&node, &path, &s) {
                Ok(mut parsed) => {
                    definitions.insert(path, s);
                    jobs.append(&mut parsed);
                }
                Err(e) => findings.push(e),
            },
            Err(message) => findings.push(Finding {
                path,
                line: 1,
                column: 1,
                message,
            }),
        }
    }
    findings.extend(model::check_dependencies(&jobs));
    Ok(Catalog {
        nodes,
        jobs,
        definitions,
        findings,
    })
}

fn checked(tree: &Tree) -> Result<Catalog, String> {
    let c = load(tree)?;
    if let Some(f) = c.findings.first() {
        return Err(format!("{}:{}: {}", f.path, f.line, f.message));
    }
    Ok(c)
}

#[derive(Clone)]
struct Entry {
    job: Job,
    change: &'static str,
}
fn selected(
    target: Option<&str>,
    against: Option<&str>,
) -> Result<(Vec<Entry>, BTreeMap<String, String>), String> {
    let current = checked(&Tree::Current)?;
    let mut nodes = current.nodes;
    let mut definitions = current.definitions;
    let now = current.jobs;
    let Some(a) = against else {
        return Ok((
            model::scope(now, &nodes, target)?
                .into_iter()
                .map(|job| Entry { job, change: "" })
                .collect(),
            definitions,
        ));
    };
    let old = checked(&Tree::Other(
        host::open_worktree(a).ok_or_else(|| format!("worktree がない: {a}"))?,
    ))?;
    nodes.extend(old.nodes);
    for (p, s) in old.definitions {
        definitions.entry(p).or_insert(s);
    }
    let before: BTreeMap<_, _> = model::scope(old.jobs, &nodes, target)?
        .into_iter()
        .map(|j| ((j.node.clone(), j.key()), j))
        .collect();
    let after: BTreeMap<_, _> = model::scope(now, &nodes, target)?
        .into_iter()
        .map(|j| ((j.node.clone(), j.key()), j))
        .collect();
    let mut entries = Vec::new();
    for (key, j) in &after {
        let change = match before.get(key) {
            None => "追加",
            Some(old) if old.data != j.data => "変更",
            _ => continue,
        };
        entries.push(Entry {
            job: j.clone(),
            change,
        });
    }
    for (key, j) in before {
        if !after.contains_key(&key) {
            entries.push(Entry {
                job: j,
                change: "削除",
            });
        }
    }
    Ok((entries, definitions))
}

fn text(s: impl Into<String>) -> types::Cell {
    types::Cell::Text(s.into())
}
fn columns(names: &[&str]) -> Vec<types::Column> {
    names
        .iter()
        .map(|s| types::Column {
            heading: (*s).into(),
            numeric: false,
            decimals: 0,
            compact: false,
        })
        .collect()
}
fn values(e: &Entry) -> Vec<String> {
    let j = &e.job;
    vec![
        j.key(),
        j.field("name"),
        j.field("description"),
        j.trigger(),
        j.interval(),
        j.node.clone(),
        j.path.clone(),
        e.change.into(),
    ]
}
const HEADINGS: &[&str] = &[
    "ID",
    "処理名",
    "目的",
    "起動条件",
    "実行間隔",
    "所属ノード",
    "定義元",
    "変更",
];
const DETAILS: &[(&str, &str)] = &[
    ("入力", "inputs"),
    ("出力", "outputs"),
    ("対象", "targets"),
    ("副作用", "effects"),
    ("完了条件", "completion"),
    ("タイムアウト", "timeout"),
    ("排他", "concurrency"),
    ("冪等性", "idempotent"),
    ("再試行", "retry"),
    ("依存", "dependsOn"),
    ("異常時処理", "failure"),
    ("起動契約", "trigger"),
];

// owldex-impl: plugins.batch.views
fn table(entries: &[Entry], target: &str) -> types::Table {
    let mut groups: BTreeMap<String, Vec<types::Row>> = BTreeMap::new();
    for e in entries {
        let j = &e.job;
        let cells = values(e).into_iter().map(text).collect();
        let detail = types::Detail {
            columns: columns(&["項目", "仕様"]),
            rows: DETAILS
                .iter()
                .map(|(label, field)| vec![text(*label), text(j.field(field))])
                .collect(),
        };
        groups
            .entry(model::section(&j.node, target))
            .or_default()
            .push(types::Row {
                cells,
                detail: Some(detail),
            });
    }
    types::Table {
        lead: vec![format!("{target} — {} 件", entries.len())],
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

fn arg<'a>(v: &'a Value, k: &str) -> Result<Option<&'a str>, String> {
    match v.get(k) {
        None => Ok(None),
        Some(x) => x.as_str().map(Some).ok_or_else(|| format!("{k} は文字列")),
    }
}
impl command::Guest for Plugin {
    fn run(name: String, input: String) -> Result<String, String> {
        let args: Value = serde_json::from_str(&input).map_err(|e| e.to_string())?;
        let target = arg(&args, "target")?;
        let against = arg(&args, "against")?;
        let (mut entries, _) = selected(target, against)?;
        match name.as_str() {
            "list" => Ok(host::table_markdown(&table(
                &entries,
                target.unwrap_or(ROOT),
            ))),
            "show" => {
                let id = arg(&args, "id")?.ok_or("id が必要")?;
                entries.retain(|e| {
                    e.job.id == id
                        || e.job.key() == id
                        || format!("{}:{}", e.job.node, e.job.key()) == id
                });
                if entries.len() != 1 {
                    return Err(format!(
                        "該当 {} 件: {}",
                        entries.len(),
                        entries
                            .iter()
                            .map(|e| format!("{}:{}", e.job.node, e.job.key()))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                Ok(entries[0].job.data.to_string())
            }
            _ => Err(format!("コマンドがない: {name}")),
        }
    }
}

impl check::Guest for Plugin {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        Ok(load(&Tree::Current)?
            .findings
            .into_iter()
            .map(|f| {
                let pos = types::Position {
                    line: f.line,
                    column: f.column,
                };
                check::Finding {
                    path: f.path,
                    span: types::Span {
                        start: pos,
                        end: pos,
                    },
                    severity: check::Severity::Error,
                    rule: "invalid-job".into(),
                    message: f.message,
                }
            })
            .collect())
    }
}

fn file_entries(path: &str) -> Result<Vec<Entry>, String> {
    let c = checked(&Tree::Current)?;
    if !c.definitions.contains_key(path) {
        return Err(format!("定義が登録されていない: {path}"));
    }
    Ok(c.jobs
        .into_iter()
        .filter(|j| j.path == path)
        .map(|job| Entry { job, change: "" })
        .collect())
}

impl render::Guest for Plugin {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        let (entries, scope) = match target {
            render::Target::Page(c) if c.name == "nodes" || c.name.starts_with("nodes:") => {
                let scope = c.name.strip_prefix("nodes:").unwrap_or(ROOT);
                let (entries, _) = selected(Some(scope), c.against.as_deref())?;
                let mut table = table(&entries, scope);
                for row in table.groups.iter_mut().flat_map(|g| &mut g.rows) {
                    if let types::Cell::Text(node) = &row.cells[5] {
                        let path = node
                            .strip_prefix(ROOT)
                            .unwrap_or_default()
                            .trim_start_matches('/');
                        row.cells[5] = types::Cell::Link(types::LinkCell {
                            text: node.clone(),
                            href: format!("../../specs/{path}"),
                        });
                    }
                    if let types::Cell::Text(path) = &row.cells[6]
                        && let Some(rel) = path.strip_prefix("docs/specs/")
                    {
                        row.cells[6] = types::Cell::Link(types::LinkCell {
                            text: path.clone(),
                            href: format!("../../files/{rel}"),
                        });
                    }
                }
                return Ok(Some(render::Fragment::Table(table)));
            }
            render::Target::AttachedImage(c) => (file_entries(&c.path)?, ROOT.into()),
            render::Target::AttachedFileView(p) => (file_entries(&p)?, ROOT.into()),
            render::Target::BlockMacro(c) if c.name == "batch-index" => {
                if c.target.is_empty()
                    || c.attributes
                        .iter()
                        .any(|a| a.name == "scope" && a.value == "node")
                {
                    let scope = if c.target.is_empty() {
                        model::parent(&c.document).to_string()
                    } else {
                        c.target
                    };
                    (selected(Some(&scope), None)?.0, scope)
                } else {
                    let p = model::resolve(&c.document, &c.target)?;
                    (file_entries(&p)?, ROOT.into())
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(render::Fragment::Table(table(&entries, &scope))))
    }
}

fn csv_cell(s: &str) -> String {
    // 表計算ソフトで式として解釈されないようにする。
    let prefix = if s.trim_start().starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", s.replace('"', "\"\""))
}

// owldex-impl: plugins.batch.export
impl exporter::Guest for Plugin {
    fn build(
        format: String,
        target: Option<String>,
        against: Option<String>,
    ) -> Result<Vec<exporter::OutputFile>, String> {
        let (entries, definitions) = selected(target.as_deref(), against.as_deref())?;
        let file = |path: String, data: String| exporter::OutputFile {
            path,
            data: data.into_bytes(),
        };
        match format.as_str() {
            "batch-markdown" => Ok(vec![file(
                "batch.md".into(),
                host::table_markdown(&table(
                    &entries,
                    target.as_deref().filter(|s| !s.is_empty()).unwrap_or(ROOT),
                )),
            )]),
            "batch-csv" => {
                let mut rows = vec![
                    HEADINGS
                        .iter()
                        .copied()
                        .chain(DETAILS.iter().map(|(s, _)| *s))
                        .map(csv_cell)
                        .collect::<Vec<_>>()
                        .join(","),
                ];
                for e in &entries {
                    let mut v = values(e);
                    v.extend(DETAILS.iter().map(|(_, k)| e.job.field(k)));
                    rows.push(v.iter().map(|s| csv_cell(s)).collect::<Vec<_>>().join(","));
                }
                Ok(vec![file(
                    "batch.csv".into(),
                    format!("\u{feff}{}\r\n", rows.join("\r\n")),
                )])
            }
            "batch-yaml" => {
                let paths: BTreeSet<_> = entries.iter().map(|e| e.job.path.clone()).collect();
                if against.is_none() {
                    return Ok(paths
                        .into_iter()
                        .filter_map(|p| definitions.get(&p).map(|s| file(p.clone(), s.clone())))
                        .collect());
                }
                let mut grouped: BTreeMap<(String, &str), Vec<Value>> = BTreeMap::new();
                for e in entries {
                    grouped
                        .entry((e.job.path, e.change))
                        .or_default()
                        .push(e.job.data);
                }
                grouped
                    .into_iter()
                    .map(|((p, change), jobs)| {
                        let data = serde_yaml_ng::to_string(&json!({"version":1,"jobs":jobs}))
                            .map_err(|e| e.to_string())?;
                        Ok(file(format!("{change}/{p}"), data))
                    })
                    .collect()
            }
            _ => Err(format!("未対応の形式: {format}")),
        }
    }
}

#[allow(unsafe_code)]
mod export {
    use super::Plugin;
    crate::bindings::export!(Plugin with_types_in crate::bindings);
}
