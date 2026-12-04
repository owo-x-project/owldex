//! 公式プラグイン `decisions`。`docs/decisions/` の取捨選択の記録の `about` の先を検査する。

pub mod beside;
pub mod rules;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:decisions/decisions",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, manifest, render};
use bindings::owldex::plugin::{host, types};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

struct Decisions;

/// AI 向けの要約。
const SUMMARY: &str =
    "検討して採らなかった案を `docs/decisions/` に記録し、記録が指す正本を検査する。";

/// 書き方 `writing` の中身。
const WRITING: &str = "\
検討して採らなかった案は、次の 2 つをどちらも満たすものだけを `docs/decisions/<正本の最上位のノードの名前>.jsonl` に 1 行 1 件で書く。ルートの文書についての記録は `index.jsonl` に書く。
- 後から人や AI が、自然にまた同じ案を出しそうである
- 採らなかった理由が、正本とコードを読んでも分からない。OS や外部の道具の制約、ライブラリの性質、測った結果や試した結果、ユーザーの好みなどに理由がある
置き場や名前の細かい選択、理由が正本の要件の言い換えになる案、手間が増えることだけが理由の案は書かない。
1 行は `id`（リポジトリ全体で一意な、小文字の英字、数字、ハイフンの名前）、`about`（`docs/specs/` からの相対パスと、必要なら `#<ID>`）、`rejected`（採らなかった案）、`reason`（理由になった外の事実を具体的に、短く）だけを持つ JSON とする。";

impl manifest::Guest for Decisions {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "decisions".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            directory: Some("decisions".to_string()),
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
            commands: vec![],
            ui: manifest::Ui {
                beside_document: true,
                pages: vec![],
                attached_file_view: false,
                custom_elements: vec![],
            },
            instructions: Some(manifest::Instructions {
                summary: SUMMARY.to_string(),
                guides: vec![manifest::Guide {
                    when: "採らなかった案を記録するとき".to_string(),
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

/// `docs/decisions/` の下の `.jsonl` のパスと中身。
fn decision_files() -> Result<Vec<(String, String)>, String> {
    let paths = match host::list_files(rules::DECISIONS_DIR) {
        Ok(paths) => paths,
        Err(host::FileError::NotFound) => return Ok(vec![]),
        Err(e) => return Err(format!("{} を読めない: {e:?}", rules::DECISIONS_DIR)),
    };
    let mut files = vec![];
    for path in paths {
        if !path.ends_with(".jsonl") {
            continue;
        }
        match host::read_text(&path) {
            Ok(text) => files.push((path, text)),
            Err(host::FileError::NotText) => {}
            Err(e) => return Err(format!("{path} を読めない: {e:?}")),
        }
    }
    Ok(files)
}

impl render::Guest for Decisions {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        let render::Target::BesideDocument(document) = target else {
            return Ok(None);
        };
        let entries = beside::entries(&decision_files()?, &document);
        Ok(beside::markup(&entries).map(render::Fragment::Markup))
    }
}

impl check::Guest for Decisions {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        // 状態を持たず、毎回 docs/decisions/ の全体を見る。
        let files = decision_files()?;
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
    use super::Decisions;
    crate::bindings::export!(Decisions with_types_in crate::bindings);
}
