//! 正本の形式と参照を確かめる検査。中身の正しさは確かめない。

mod coverage;
mod fix;
mod ids;
mod mv;
mod related;
use owldex_model::paths;
mod placement;
mod refs;
mod syntax;

use std::path::Path;

use owldex_model::{Pos, Workspace, code_refs::CodeRefs};
use serde::Serialize;

pub use fix::{FixOutcome, fix};
pub use mv::{MoveError, MoveOutcome, move_path};
pub use related::related;

/// 正本の 4 種類のファイル。並べる順でもある。
pub const SPEC_FILES: [&str; 4] = [
    "index.adoc",
    "requirements.adoc",
    "architecture.adoc",
    "design.adoc",
];

/// 文書の頭に書いてよい、本体が決めた属性。
pub const CORE_ATTRIBUTES: [&str; 2] = ["description", "toc"];

/// 見つけた問題の重さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Suggestion,
    /// `--fix` で直した内容。重さの代わりに示す。
    Fixed,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Suggestion => "suggestion",
            Severity::Fixed => "fixed",
        }
    }
}

/// 見つけた問題。誤りではなく、ふつうのデータとして返す。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Finding {
    /// リポジトリの直下からのパス。区切りは `/`。
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub severity: Severity,
    /// 規則の名前。プラグインの規則は `<プラグインの名前>/<規則>`。
    pub rule: String,
    pub message: String,
}

impl Finding {
    pub(crate) fn error(path: String, pos: Pos, rule: &str, message: String) -> Self {
        Self {
            path,
            line: pos.line.max(1),
            column: pos.col.max(1),
            severity: Severity::Error,
            rule: rule.to_string(),
            message,
        }
    }

    pub(crate) fn suggestion(path: String, pos: Pos, rule: &str, message: String) -> Self {
        Self {
            severity: Severity::Suggestion,
            ..Self::error(path, pos, rule, message)
        }
    }
}

/// 付随ファイルの形（`<名前>.<種類>.<拡張子>` の種類と拡張子）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachedForm {
    pub kind: String,
    pub extension: String,
}

/// 有効なプラグインが宣言したもの。検査はこれを入力として受け取る。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registry {
    pub attached_forms: Vec<AttachedForm>,
    pub attributes: Vec<String>,
    /// 文書の置き場の名前（`docs/` の直下のディレクトリの名前）。
    pub places: Vec<String>,
}

impl Registry {
    /// ファイルの名前が登録された付随ファイルの形か。合えば `<名前>` を返す。
    pub fn attached_name<'a>(&self, file: &'a str) -> Option<&'a str> {
        let (rest, ext) = file.rsplit_once('.')?;
        let (name, kind) = rest.rsplit_once('.')?;
        self.attached_forms
            .iter()
            .any(|f| f.kind == kind && f.extension == ext)
            .then_some(name)
    }
}

/// 検査に使う、`docs/specs/` の中のパスをリポジトリの直下からのパスにする。
pub(crate) fn spec_path(path: &str) -> String {
    owldex_model::worktree_path(path)
}

/// 読んだ `docs/` と、同じ worktree のコードからの参照を検査する。
pub fn check(ws: &Workspace, code: &CodeRefs, registry: &Registry) -> Vec<Finding> {
    let mut findings = vec![];
    placement::check(ws, registry, &mut findings);
    if ws.has_specs {
        syntax::check(ws, registry, &mut findings);
        refs::check(ws, registry, &mut findings);
        refs::check_code(ws, code, &mut findings);
        ids::check(ws, &mut findings);
        coverage::check(ws, code, &mut findings);
    }
    findings.sort();
    findings.dedup();
    findings
}

/// `root` の下の `docs/` とコードを読んで検査する。
pub fn check_dir(root: &Path, registry: &Registry) -> Result<Vec<Finding>, owldex_model::Error> {
    let ws = Workspace::load_with_places(root, &registry.places)?;
    let code = CodeRefs::scan(root)?;
    Ok(check(&ws, &code, registry))
}
