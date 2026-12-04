//! 公式プラグイン `plan`。`docs/plans/` の作業計画を、ファイル名と見出しで検査する。

pub mod rules;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:plan/plan",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, manifest};
use bindings::owldex::plugin::{host, types};

struct Plan;

const INSTRUCTIONS: &str = "\
作業計画は `docs/plans/<担当>/phase-<番号>-<種類>-<内容>[--after-<担当>-<番号>[+<担当>-<番号>…]].md` に Markdown で書く。
種類は `auto`（合意した内容を進める）、`review`（着手の前に方向を決める）、`built`（できたものを実物で確かめる）のどれか。
本文には `## 開始時の指示`、`## 目的と前提`、`## 作業`、`## 受け持つ置き場`、`## 完了条件` を書く。話し合う前の `review` は、開始時の指示、目的と前提、完了条件だけを書く。
完了したフェーズは、事実を正本に、採らなかった案を取捨選択の記録に移し、後続の `--after-` を直してから消す。持ち越しを溜める節は置かない。";

impl manifest::Guest for Plan {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "plan".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            directory: Some("plans".to_string()),
            attached_forms: vec![],
            attributes: vec![],
            check_scope: manifest::CheckScope::OWN_DIRECTORY,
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
                beside_document: false,
                pages: vec![],
                attached_file_view: false,
                custom_elements: vec![],
            },
            instructions: Some(INSTRUCTIONS.to_string()),
        }
    }

    fn assets() -> Vec<manifest::Asset> {
        vec![]
    }
}

impl check::Guest for Plan {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        // 状態を持たず、毎回 docs/plans/ の全体を見る。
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
        Ok(rules::check(&files)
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

/// 生成された書き出しの口は unsafe を使うので、ここでだけ許す。
#[allow(unsafe_code)]
mod export {
    use super::Plan;
    crate::bindings::export!(Plan with_types_in crate::bindings);
}
