//! プラグインの `manifest` の結果。キャッシュに JSON で保存し、プラグインを実行せずに使う。

use serde::{Deserialize, Serialize};

use crate::bindings::exports::owldex::plugin::manifest as wit;

/// 付随ファイルの形（`<名前>.<種類>.<拡張子>` の種類と拡張子）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachedForm {
    pub kind: String,
    pub extension: String,
}

/// 検査が見る範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckScope {
    pub own_directory: bool,
    pub attached_files: bool,
    pub spec_documents: bool,
    pub test_code: bool,
}

/// 名前と説明の組（規則）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub name: String,
    pub description: String,
    /// 引数の JSON Schema
    pub input_schema: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ui {
    pub beside_document: bool,
    pub pages: Vec<Page>,
    pub attached_file_view: bool,
    pub custom_elements: Vec<String>,
}

/// AI 向けの書き方。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guide {
    /// 何をするときに読むか
    pub when: String,
    pub name: String,
    pub content: String,
    /// インデクスに載せるか。載せないものもリソースとして出す
    pub indexed: bool,
}

/// リソースでないものを読ませるインデクスの組。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Read {
    /// 何をするときに読むか
    pub when: String,
    /// 読むもの
    pub target: String,
}

/// AI 向けの案内。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instructions {
    pub summary: String,
    pub guides: Vec<Guide>,
    pub reads: Vec<Read>,
}

/// 書き方のリソースの URI。本体の書き方は `plugin` を `None` にする。
pub fn guide_uri(plugin: Option<&str>, name: &str) -> String {
    match plugin {
        Some(p) => format!("owldex://guide/{p}/{name}"),
        None => format!("owldex://guide/{name}"),
    }
}

/// リソースを読ませるインデクスの 1 行（`- <何をするとき>は、<リソースの名前> を読んでから進める`）。
pub fn index_line(when: &str, uri: &str) -> String {
    format!("- {when}は、{uri} を読んでから進める")
}

/// リソースでないものを読ませるインデクスの 1 行（`- <何をするとき>は、<読むもの>を読んでから進める`）。
pub fn read_line(when: &str, target: &str) -> String {
    format!("- {when}は、{target}を読んでから進める")
}

/// 書き出しの形式。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportFormat {
    pub name: String,
    /// UI の選択肢に出す、何を書き出すかの短い名前
    pub label: String,
    pub description: String,
    /// `build` で書き出す対象を使うか
    pub uses_target: bool,
    /// `build` で比べる相手の worktree を使うか
    pub uses_against: bool,
}

/// プラグインが何をするか。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    /// `docs/` の直下に持つディレクトリの名前
    pub directory: Option<String>,
    /// `directory` を文書の置き場にするか
    #[serde(default)]
    pub documents: bool,
    pub attached_forms: Vec<AttachedForm>,
    pub attributes: Vec<String>,
    pub check_scope: CheckScope,
    pub rules: Vec<Named>,
    pub block_macros: Vec<String>,
    pub export_formats: Vec<ExportFormat>,
    pub commands: Vec<Command>,
    pub ui: Ui,
    pub instructions: Option<Instructions>,
    /// プラグインが実装しているインターフェース（`check` など）。`manifest` は含めない
    pub interfaces: Vec<String>,
}

impl Manifest {
    pub(crate) fn from_wit(info: wit::Info, interfaces: Vec<String>) -> Self {
        let scope = info.check_scope;
        Self {
            name: info.name,
            version: info.version,
            documents: info.documents && info.directory.is_some(),
            directory: info.directory,
            attached_forms: info
                .attached_forms
                .into_iter()
                .map(|f| AttachedForm {
                    kind: f.kind,
                    extension: f.extension,
                })
                .collect(),
            attributes: info.attributes,
            check_scope: CheckScope {
                own_directory: scope.contains(wit::CheckScope::OWN_DIRECTORY),
                attached_files: scope.contains(wit::CheckScope::ATTACHED_FILES),
                spec_documents: scope.contains(wit::CheckScope::SPEC_DOCUMENTS),
                test_code: scope.contains(wit::CheckScope::TEST_CODE),
            },
            rules: info
                .rules
                .into_iter()
                .map(|r| Named {
                    name: r.name,
                    description: r.description,
                })
                .collect(),
            block_macros: info.block_macros,
            export_formats: info
                .export_formats
                .into_iter()
                .map(|f| ExportFormat {
                    name: f.name,
                    label: f.label,
                    description: f.description,
                    uses_target: f.uses_target,
                    uses_against: f.uses_against,
                })
                .collect(),
            commands: info
                .commands
                .into_iter()
                .map(|c| Command {
                    name: c.name,
                    description: c.description,
                    input_schema: c.input_schema,
                })
                .collect(),
            ui: Ui {
                beside_document: info.ui.beside_document,
                pages: info
                    .ui
                    .pages
                    .into_iter()
                    .map(|p| Page {
                        name: p.name,
                        title: p.title,
                    })
                    .collect(),
                attached_file_view: info.ui.attached_file_view,
                custom_elements: info.ui.custom_elements,
            },
            instructions: info.instructions.map(|i| Instructions {
                summary: i.summary,
                guides: i
                    .guides
                    .into_iter()
                    .map(|g| Guide {
                        when: g.when,
                        name: g.name,
                        content: g.content,
                        indexed: g.indexed,
                    })
                    .collect(),
                reads: i
                    .reads
                    .into_iter()
                    .map(|r| Read {
                        when: r.when,
                        target: r.target,
                    })
                    .collect(),
            }),
            interfaces,
        }
    }

    /// インデクスの行。インデクスに載せる書き方の組、リソースでないものの組の順。案内がなければ空。
    pub fn index(&self) -> Vec<String> {
        let Some(i) = &self.instructions else {
            return vec![];
        };
        let guides = i
            .guides
            .iter()
            .filter(|g| g.indexed)
            .map(|g| index_line(&g.when, &guide_uri(Some(&self.name), &g.name)));
        let reads = i.reads.iter().map(|r| read_line(&r.when, &r.target));
        guides.chain(reads).collect()
    }

    /// AI に渡す見出し、要約、インデクス。案内がなければ `None`。
    pub fn instructions_text(&self) -> Option<String> {
        let i = self.instructions.as_ref()?;
        let mut lines = vec![format!("[{}] {}", self.name, i.summary.trim())];
        lines.extend(self.index());
        Some(lines.join("\n"))
    }

    /// AI 向けの案内の誤り。
    pub(crate) fn instructions_error(&self) -> Option<String> {
        let i = self.instructions.as_ref()?;
        if i.summary.trim().is_empty() {
            return Some("AI 向けの案内の要約が空".to_string());
        }
        for (n, g) in i.guides.iter().enumerate() {
            if !crate::declaration::is_name(&g.name) {
                return Some(format!(
                    "書き方の名前 `{}` は、小文字の英字と数字をハイフンでつないだ形にする",
                    g.name
                ));
            }
            if i.guides[..n].iter().any(|o| o.name == g.name) {
                return Some(format!("書き方の名前 `{}` が重なる", g.name));
            }
        }
        None
    }

    pub fn implements(&self, interface: &str) -> bool {
        self.interfaces.iter().any(|i| i == interface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(summary: &str, guides: &[(&str, &str)]) -> Manifest {
        Manifest {
            name: "p".to_string(),
            version: "0.1.0".to_string(),
            directory: None,
            documents: false,
            attached_forms: vec![],
            attributes: vec![],
            check_scope: CheckScope::default(),
            rules: vec![],
            block_macros: vec![],
            export_formats: vec![],
            commands: vec![],
            ui: Ui::default(),
            instructions: Some(Instructions {
                summary: summary.to_string(),
                guides: guides
                    .iter()
                    .map(|(when, name)| Guide {
                        when: when.to_string(),
                        name: name.to_string(),
                        content: "中身".to_string(),
                        indexed: true,
                    })
                    .collect(),
                reads: vec![],
            }),
            interfaces: vec![],
        }
    }

    #[test]
    fn 案内が_300_文字を超えても受け付ける() {
        assert_eq!(
            with(&"あ".repeat(10000), &[("書くとき", "writing")]).instructions_error(),
            None
        );
    }

    #[test]
    fn インデクスは書き方の組_リソースでないものの組の順に並べる() {
        let mut m = with("要約", &[("書くとき", "writing")]);
        m.instructions.as_mut().unwrap().reads.push(Read {
            when: "案を出すとき".to_string(),
            target: "docs/x/ の記録".to_string(),
        });
        assert_eq!(
            m.index(),
            vec![
                "- 書くときは、owldex://guide/p/writing を読んでから進める",
                "- 案を出すときは、docs/x/ の記録を読んでから進める",
            ]
        );
    }

    // owldex-test: plugin-host.ai-instructions
    #[test]
    fn インデクスに載せない書き方はインデクスに出さない() {
        let mut m = with(
            "要約",
            &[("書くとき", "writing"), ("例を写すとき", "sample")],
        );
        m.instructions.as_mut().unwrap().guides[1].indexed = false;
        assert_eq!(
            m.index(),
            vec!["- 書くときは、owldex://guide/p/writing を読んでから進める"]
        );
    }

    #[test]
    fn 要約が空か_書き方の名前が形に合わないか重なれば誤りにする() {
        assert!(with(" ", &[]).instructions_error().is_some());
        assert!(
            with("要約", &[("書くとき", "Writing")])
                .instructions_error()
                .is_some()
        );
        assert!(
            with("要約", &[("書くとき", "w"), ("直すとき", "w")])
                .instructions_error()
                .is_some()
        );
        assert_eq!(
            with("要約", &[("書くとき", "w")]).instructions_error(),
            None
        );
    }
}
