//! 公式プラグイン `plan`。`docs/plans/` の作業計画を、ファイル名、見出し、正本へのリンクで検査する。

pub mod overview;
pub mod rules;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:plan/plan",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, command, manifest, render};
use bindings::owldex::plugin::{host, types};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

struct Plan;

/// AI 向けの要約。
const SUMMARY: &str =
    "作業計画を `docs/plans/` に置き、ファイル名、見出し、正本へのリンクを検査する。";

/// 書き方 `writing` の中身。
const WRITING: &str = "\
作業計画は `docs/plans/<担当>/phase-<番号>-<種類>-<内容>[--after-<担当>-<番号>[+<担当>-<番号>…]].md` に Markdown で書く。
種類は `auto`（合意した内容を進める）、`review`（着手の前に方向を決める）、`built`（できたものを実物で確かめる）のどれか。
本文には `## 開始時の指示`、`## 目的と前提`、`## 作業`、`## 受け持つ置き場`、`## 完了条件` を書く。話し合う前の `review` は、開始時の指示、目的と前提、完了条件だけを書く。
完了したフェーズは、事実を正本に移し、採らなかった案のうち記録に書く基準を満たすものを取捨選択の記録に書き、後続の `--after-` を直してから消す。持ち越しを溜める節は置かない。";

impl manifest::Guest for Plan {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "plan".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            directory: Some("plans".to_string()),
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
            export_formats: vec![],
            commands: vec![manifest::Command {
                name: "ls".to_string(),
                description: "作業計画の早見表を、担当ごとに、番号、種類、内容、状態（着手できるか待ちか）、待つものの表で返す".to_string(),
                input_schema: r#"{"type":"object","properties":{},"additionalProperties":false}"#
                    .to_string(),
            }],
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![manifest::Page {
                    name: "overview".to_string(),
                    title: "早見表".to_string(),
                }],
                attached_file_view: false,
                custom_elements: vec![],
            },
            instructions: Some(manifest::Instructions {
                summary: SUMMARY.to_string(),
                guides: vec![manifest::Guide {
                    when: "作業計画を書く・直す・閉じるとき".to_string(),
                    name: "writing".to_string(),
                    content: WRITING.to_string(),
                }],
            }),
        }
    }

    fn assets() -> Vec<manifest::Asset> {
        vec![]
    }
}

impl check::Guest for Plan {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        // 状態を持たず、毎回 docs/plans/ の全体を見る。
        let files = plan_files()?;
        Ok(rules::check(&files, &HostSpecs::load()?)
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
                    rule: f.rule.to_string(),
                    message: f.message,
                }
            })
            .collect())
    }
}

/// `docs/plans/` のファイルを、パスと中身（Markdown のテキストだけ）の組で読む。
fn plan_files() -> Result<Vec<(String, Option<String>)>, String> {
    let paths = match host::list_files(rules::PLANS_DIR) {
        Ok(paths) => paths,
        Err(host::FileError::NotFound) => return Ok(vec![]),
        Err(e) => return Err(format!("{} を読めない: {e:?}", rules::PLANS_DIR)),
    };
    let mut files = vec![];
    for path in paths {
        let text = if path.ends_with(".md") {
            match host::read_text(&path) {
                Ok(text) => Some(text),
                Err(host::FileError::NotText) => None,
                Err(e) => return Err(format!("{path} を読めない: {e:?}")),
            }
        } else {
            None
        };
        files.push((path, text));
    }
    Ok(files)
}

/// 早見表を標準の部品の表にする。担当ごとのまとまりに分ける。
fn overview_table() -> Result<types::Table, String> {
    let text = |s: &str| types::Cell::Text(s.to_string());
    let column = |h: &str| types::Column {
        heading: h.to_string(),
        numeric: false,
        decimals: 0,
    };
    Ok(types::Table {
        lead: vec![],
        columns: overview::COLUMNS.iter().map(|h| column(h)).collect(),
        groups: overview::entries(&plan_files()?)
            .into_iter()
            .map(|(assignee, entries)| types::Group {
                name: assignee,
                rows: entries
                    .iter()
                    .map(|e| types::Row {
                        cells: vec![
                            text(&e.number),
                            text(&e.kind),
                            text(&e.title),
                            text(overview::status(e)),
                            text(&e.waits.join("、")),
                        ],
                        detail: None,
                    })
                    .collect(),
                subtotal: None,
            })
            .collect(),
        totals: vec![],
    })
}

impl command::Guest for Plan {
    fn run(name: String, _input: String) -> Result<String, String> {
        match name.as_str() {
            "ls" => Ok(host::table_markdown(&overview_table()?)),
            _ => Err(format!("コマンド `{name}` はない")),
        }
    }
}

impl render::Guest for Plan {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        match target {
            render::Target::Page(call) if call.name == "overview" => {
                Ok(Some(render::Fragment::Table(overview_table()?)))
            }
            _ => Ok(None),
        }
    }
}

/// host に問い合わせる正本の文書と ID。要件の ID は要件の問い合わせで引き、
/// それで見つからない ID だけ、その文書のブロックをたどって探す。
struct HostSpecs {
    documents: BTreeSet<String>,
    requirement_ids: BTreeMap<String, BTreeSet<String>>,
    block_ids: RefCell<BTreeMap<String, BTreeSet<String>>>,
}

impl HostSpecs {
    fn load() -> Result<Self, String> {
        let documents = match host::list_files(rules::SPECS_DIR) {
            Ok(paths) => paths.into_iter().collect(),
            Err(host::FileError::NotFound) => BTreeSet::new(),
            Err(e) => return Err(format!("{} を読めない: {e:?}", rules::SPECS_DIR)),
        };
        let mut requirement_ids: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for r in host::requirements() {
            requirement_ids.entry(r.path).or_default().insert(r.id);
        }
        Ok(Self {
            documents,
            requirement_ids,
            block_ids: RefCell::new(BTreeMap::new()),
        })
    }
}

fn collect_block_ids(blocks: Vec<host::Block>, out: &mut BTreeSet<String>) {
    for block in blocks {
        if let Some(id) = block.id() {
            out.insert(id);
        }
        collect_block_ids(block.children(), out);
    }
}

impl rules::Specs for HostSpecs {
    fn has_document(&self, path: &str) -> bool {
        self.documents.contains(path)
    }

    fn has_id(&self, path: &str, id: &str) -> bool {
        if self
            .requirement_ids
            .get(path)
            .is_some_and(|ids| ids.contains(id))
        {
            return true;
        }
        let mut cache = self.block_ids.borrow_mut();
        let ids = cache.entry(path.to_string()).or_insert_with(|| {
            let mut ids = BTreeSet::new();
            if let Some(doc) = host::find_document(path) {
                collect_block_ids(doc.blocks(), &mut ids);
            }
            ids
        });
        ids.contains(id)
    }
}

/// 生成された書き出しの口は unsafe を使うので、ここでだけ許す。
#[allow(unsafe_code)]
mod export {
    use super::Plan;
    crate::bindings::export!(Plan with_types_in crate::bindings);
}
