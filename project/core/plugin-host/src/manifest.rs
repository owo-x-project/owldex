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

/// 名前と説明の組（規則、書き出しの形式）。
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

/// プラグインが何をするか。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    /// `docs/` の直下に持つディレクトリの名前
    pub directory: Option<String>,
    pub attached_forms: Vec<AttachedForm>,
    pub attributes: Vec<String>,
    pub check_scope: CheckScope,
    pub rules: Vec<Named>,
    pub block_macros: Vec<String>,
    pub export_formats: Vec<Named>,
    pub commands: Vec<Command>,
    pub ui: Ui,
    pub instructions: Option<String>,
    /// プラグインが実装しているインターフェース（`check` など）。`manifest` は含めない
    pub interfaces: Vec<String>,
}

impl Manifest {
    pub(crate) fn from_wit(info: wit::Info, interfaces: Vec<String>) -> Self {
        let scope = info.check_scope;
        Self {
            name: info.name,
            version: info.version,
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
                .map(|f| Named {
                    name: f.name,
                    description: f.description,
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
            instructions: info.instructions,
            interfaces,
        }
    }

    pub fn implements(&self, interface: &str) -> bool {
        self.interfaces.iter().any(|i| i == interface)
    }
}
