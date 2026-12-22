//! 公式プラグイン `estimate`。`docs/estimates/` の内訳と工数の表から、要件ごとの工数を計算して見積もり表を出す。

mod workbook;
#[path = "../../shared/xlsx.rs"]
mod xlsx;

pub mod breakdown;
pub mod calc;
pub mod guide;
pub mod rates;
pub mod rules;
pub mod table;
pub mod toml_text;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:estimate/estimate",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use std::collections::{BTreeMap, BTreeSet};

use bindings::exports::owldex::plugin::{check, command, exporter, manifest, render};
use bindings::owldex::plugin::{host, types};

use crate::{
    calc::{Estimate, Requirement, Side, Xref},
    rates::Rates,
    rules::{ESTIMATES_DIR, RATES_PATH},
};

struct Plugin;

const AGAINST_SCHEMA: &str = r#"{"type":"object","properties":{"against":{"type":"string","description":"比べる worktree の名前。メインの worktree は main。指定すると、正本で追加、変更、削除された要件の新規分と改修分を出す"}},"additionalProperties":false}"#;

// tag::tools[]
fn export_formats() -> Vec<manifest::ExportFormat> {
    vec![
        manifest::ExportFormat {
            name: "estimate-xlsx".to_string(),
            label: "見積もり表（Excel）".to_string(),
            description: "概要・要件別・作業内訳を含む Excel ブック".to_string(),
            uses_target: false,
            uses_against: true,
        },
        manifest::ExportFormat {
            name: "estimate-markdown".to_string(),
            label: "見積もり表（Markdown）".to_string(),
            description: "UI と同じ形の見積もり表の Markdown".to_string(),
            uses_target: false,
            uses_against: true,
        },
    ]
}

fn commands() -> Vec<manifest::Command> {
    vec![manifest::Command {
        name: "show".to_string(),
        description: "要件ごとの工数と小計と合計の見積もり表を docs/specs/ の直下のディレクトリごとに返し、against で比べる worktree を指定すると差分の見積もりを返す".to_string(),
        input_schema: AGAINST_SCHEMA.to_string(),
    }]
}
// end::tools[]

impl manifest::Guest for Plugin {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "estimate".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            directory: Some("estimates".to_string()),
            documents: false,
            attached_forms: vec![],
            attributes: vec![],
            check_scope: manifest::CheckScope::OWN_DIRECTORY | manifest::CheckScope::SPEC_DOCUMENTS,
            rules: rules::RULES
                .iter()
                .map(|(name, description)| manifest::Rule {
                    name: name.to_string(),
                    description: description.to_string(),
                })
                .collect(),
            block_macros: vec![],
            export_formats: export_formats(),
            commands: commands(),
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![manifest::Page {
                    name: "table".to_string(),
                    title: "見積もり表".to_string(),
                }],
                attached_file_view: false,
                custom_elements: vec![],
            },
            instructions: Some(guide::instructions()),
        }
    }

    fn assets() -> Vec<manifest::Asset> {
        vec![]
    }
}

/// 今の worktree か、開いたほかの worktree。
enum Tree {
    Current,
    Other(host::Worktree),
}

impl Tree {
    fn list_files(&self, dir: &str) -> Result<Vec<String>, host::FileError> {
        match self {
            Tree::Current => host::list_files(dir),
            Tree::Other(w) => w.list_files(dir),
        }
    }

    fn read_text(&self, path: &str) -> Result<String, host::FileError> {
        match self {
            Tree::Current => host::read_text(path),
            Tree::Other(w) => w.read_text(path),
        }
    }

    fn requirements(&self) -> Vec<host::Requirement> {
        match self {
            Tree::Current => host::requirements(),
            Tree::Other(w) => w.requirements(),
        }
    }

    fn references(&self) -> Vec<host::Reference> {
        match self {
            Tree::Current => host::references(),
            Tree::Other(w) => w.references(),
        }
    }

    fn impl_references(&self) -> Vec<host::CodeReference> {
        match self {
            Tree::Current => host::impl_references(),
            Tree::Other(w) => w.impl_references(),
        }
    }

    /// `docs/estimates/` の下のファイルを、パスと中身（読めれば）の組で読む。
    fn estimate_files(&self) -> Result<Vec<(String, Option<String>)>, String> {
        let paths = match self.list_files(ESTIMATES_DIR) {
            Ok(paths) => paths,
            Err(host::FileError::NotFound) => return Ok(vec![]),
            Err(e) => return Err(format!("{ESTIMATES_DIR} を読めない: {e:?}")),
        };
        let mut files = vec![];
        for path in paths {
            let text = match self.read_text(&path) {
                Ok(text) => Some(text),
                Err(host::FileError::NotText) => None,
                Err(e) => return Err(format!("{path} を読めない: {e:?}")),
            };
            files.push((path, text));
        }
        Ok(files)
    }

    /// 見積もりに使うもの。工数の表は、読めて形が合うときだけ返す。
    fn side(&self) -> Result<(Side, Option<Rates>), String> {
        let requirements: Vec<Requirement> = self
            .requirements()
            .into_iter()
            .map(|r| Requirement {
                id: r.id,
                heading: r.heading,
                body: r.body,
                path: r.path,
            })
            .collect();
        let xrefs: Vec<Xref> = self
            .references()
            .into_iter()
            .filter(|r| matches!(r.kind, host::ReferenceKind::Xref))
            .map(|r| Xref {
                path: r.path,
                resolved: r.resolved_path,
                anchor: r.anchor,
            })
            .collect();
        let designed = calc::designed(&requirements, &xrefs);
        let implemented = self.impl_references().into_iter().map(|r| r.id).collect();
        let mut rates = None;
        let mut breakdowns: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
        for (path, text) in self.estimate_files()? {
            let Some(text) = text else { continue };
            if path == RATES_PATH {
                rates = rates::parse(&text).ok();
            } else if rules::breakdown_name(&path).is_some() {
                for e in breakdown::parse(&text).0 {
                    breakdowns.insert(e.id, e.counts);
                }
            }
        }
        Ok((
            Side {
                requirements,
                designed,
                implemented,
                breakdowns,
            },
            rates,
        ))
    }
}

/// 見積もりを計算する。`against` を指定すれば、その worktree と比べた差分の見積もりにする。
fn compute(against: Option<&str>) -> Result<Estimate, String> {
    let (current, rates) = Tree::Current.side()?;
    let rates = rates.ok_or_else(|| {
        format!("工数の表 `{RATES_PATH}` がないか、形が違う。`check` の問題を直してから出す")
    })?;
    match against {
        None => Ok(calc::estimate(&current, &rates)),
        Some(name) => {
            let other =
                host::open_worktree(name).ok_or_else(|| format!("worktree `{name}` がない"))?;
            let (base, base_rates) = Tree::Other(other).side()?;
            Ok(calc::diff(
                &current,
                &rates,
                &base,
                base_rates.as_ref(),
                name,
            ))
        }
    }
}

fn wit_cell(c: &table::Cell) -> types::Cell {
    match c {
        table::Cell::Text(s) => types::Cell::Text(s.clone()),
        table::Cell::Number(n) => types::Cell::Number(*n),
        table::Cell::Requirement { id, heading } => {
            types::Cell::Requirement(types::RequirementCell {
                id: id.clone(),
                heading: heading.clone(),
            })
        }
    }
}

fn wit_cells(cells: &[table::Cell]) -> Vec<types::Cell> {
    cells.iter().map(wit_cell).collect()
}

fn wit_columns(columns: &[table::Column]) -> Vec<types::Column> {
    columns
        .iter()
        .map(|c| types::Column {
            heading: c.heading.clone(),
            numeric: c.numeric,
            decimals: c.decimals,
            compact: c.compact,
        })
        .collect()
}

/// 標準の部品の表にする。
fn wit_table(t: &table::Table) -> types::Table {
    types::Table {
        lead: t.lead.clone(),
        columns: wit_columns(&t.columns),
        groups: t
            .groups
            .iter()
            .map(|g| types::Group {
                name: g.name.clone(),
                rows: g
                    .rows
                    .iter()
                    .map(|r| types::Row {
                        cells: wit_cells(&r.cells),
                        detail: r.detail.as_ref().map(|d| types::Detail {
                            columns: wit_columns(&d.columns),
                            rows: d.rows.iter().map(|r| wit_cells(r)).collect(),
                        }),
                    })
                    .collect(),
                subtotal: g.subtotal.as_ref().map(|s| wit_cells(s)),
            })
            .collect(),
        totals: t.totals.iter().map(|r| wit_cells(r)).collect(),
    }
}

/// MCP のツールと Markdown の書き出しの文字列。見出しの行と、UI と同じ形の表。
fn markdown(e: &Estimate) -> String {
    let title = match &e.against {
        Some(a) => format!("差分の見積もり（`{a}` と比べる、単位: {}）", e.unit),
        None => format!("見積もり（単位: {}）", e.unit),
    };
    format!(
        "{title}\n\n{}",
        host::table_markdown(&wit_table(&table::table(e)))
    )
}

impl check::Guest for Plugin {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        // 状態を持たず、毎回 docs/estimates/ と正本の全体を見る。
        let files = Tree::Current.estimate_files()?;
        let requirements: Vec<rules::RequirementAt> = host::requirements()
            .into_iter()
            .map(|r| rules::RequirementAt {
                id: r.id,
                path: r.path,
                line: r.span.start.line,
                column: r.span.start.column,
            })
            .collect();
        let top_nodes: BTreeSet<String> = host::nodes()
            .into_iter()
            .filter_map(|n| {
                let name = n.path.strip_prefix("docs/specs/")?;
                (!name.contains('/')).then(|| name.to_string())
            })
            .collect();
        Ok(rules::check(&files, &requirements, &top_nodes)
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
                    severity: if f.error {
                        check::Severity::Error
                    } else {
                        check::Severity::Suggestion
                    },
                    rule: f.rule.to_string(),
                    message: f.message,
                }
            })
            .collect())
    }
}

impl command::Guest for Plugin {
    fn run(name: String, input: String) -> Result<String, String> {
        match name.as_str() {
            "show" => {
                let args: serde_json::Value =
                    serde_json::from_str(&input).map_err(|e| format!("引数を読めない: {e}"))?;
                let against = match args.get("against") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(serde_json::Value::String(s)) => Some(s.as_str()),
                    Some(_) => {
                        return Err("`against` には worktree の名前を文字列で書く".to_string());
                    }
                };
                Ok(markdown(&compute(against)?))
            }
            _ => Err(format!("コマンド `{name}` はない")),
        }
    }
}

// owldex-impl: plugins.estimate.export
impl exporter::Guest for Plugin {
    fn build(
        format: String,
        _target: Option<String>,
        against: Option<String>,
    ) -> Result<Vec<exporter::OutputFile>, String> {
        let e = compute(against.as_deref())?;
        let stem = match &against {
            Some(a) => format!("estimate-against-{a}"),
            None => "estimate".to_string(),
        };
        let (path, data) = match format.as_str() {
            "estimate-xlsx" => (format!("{stem}.xlsx"), workbook::build(&e)?),
            "estimate-markdown" => (format!("{stem}.md"), markdown(&e).into_bytes()),
            f => return Err(format!("書き出しの形式 `{f}` はない")),
        };
        Ok(vec![exporter::OutputFile { path, data }])
    }
}

impl render::Guest for Plugin {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        match target {
            render::Target::Page(call) if call.name == "table" => {
                let e = compute(call.against.as_deref())?;
                Ok(Some(render::Fragment::Table(wit_table(&table::table(&e)))))
            }
            _ => Ok(None),
        }
    }
}

/// 生成された書き出しの口は unsafe を使うので、ここでだけ許す。
#[allow(unsafe_code)]
mod export {
    use super::Plugin;
    crate::bindings::export!(Plugin with_types_in crate::bindings);
}
