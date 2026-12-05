//! `docs/estimates/` の検査。host に頼らない。

use std::collections::{BTreeMap, BTreeSet};

use crate::{breakdown, calc::top_node, rates};

pub const ESTIMATES_DIR: &str = "docs/estimates";
pub const RATES_PATH: &str = "docs/estimates/rates.toml";
pub const BREAKDOWNS_DIR: &str = "docs/estimates/breakdowns";

/// 規則の名前と説明。
pub const RULES: [(&str, &str); 4] = [
    (
        "invalid-file",
        "rates.toml と内訳のファイルが TOML として読め、決めた形であること。内訳のファイルの名前が最上位のノードの名前か index であること",
    ),
    ("unknown-kind", "内訳に書いた種類が工数の表にあること"),
    (
        "orphan-breakdown",
        "内訳を書いた要件が正本にあり、その最上位のノードのファイルに書いてあること",
    ),
    ("missing-breakdown", "すべての要件に内訳があること"),
];

/// 正本の要件の場所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequirementAt {
    pub id: String,
    /// worktree の直下からのパス
    pub path: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub error: bool,
    pub rule: &'static str,
    pub message: String,
}

/// 内訳のファイルの名前（`.toml` を除いたもの）。内訳のファイルでなければ `None`。
pub fn breakdown_name(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(BREAKDOWNS_DIR)?.strip_prefix('/')?;
    if rest.contains('/') {
        return None;
    }
    rest.strip_suffix(".toml")
}

// owldex-impl: plugins.estimate.check
/// `files`（`docs/estimates/` の下のパスと、読めれば中身）を、正本の要件と最上位のノードの名前と比べて検査する。
pub fn check(
    files: &[(String, Option<String>)],
    requirements: &[RequirementAt],
    top_nodes: &BTreeSet<String>,
) -> Vec<Finding> {
    let mut out = vec![];
    let invalid = |path: &str, line: u32, column: u32, message: String| Finding {
        path: path.to_string(),
        line,
        column,
        error: true,
        rule: "invalid-file",
        message,
    };

    // 工数の表。
    let mut kinds: Option<BTreeSet<String>> = None;
    let rates_file = files.iter().find(|(p, _)| p == RATES_PATH);
    match rates_file {
        Some((path, Some(text))) => match rates::parse(text) {
            Ok(r) => kinds = Some(r.kinds.keys().cloned().collect()),
            Err(problems) => out.extend(
                problems
                    .into_iter()
                    .map(|p| invalid(path, p.line, p.column, p.message)),
            ),
        },
        Some((path, None)) => out.push(invalid(
            path,
            1,
            1,
            "UTF-8 のテキストとして読めない".to_string(),
        )),
        None if !files.is_empty() => out.push(invalid(
            &files[0].0,
            1,
            1,
            format!("工数の表 `{RATES_PATH}` がない"),
        )),
        None => {}
    }

    // 要件の ID ごとの、書くべきファイルの名前。
    let expected: BTreeMap<&str, String> = requirements
        .iter()
        .map(|r| (r.id.as_str(), top_node(&r.path)))
        .collect();
    let mut written: BTreeSet<String> = BTreeSet::new();

    for (path, text) in files {
        if path == RATES_PATH {
            continue;
        }
        let Some(name) = breakdown_name(path) else {
            out.push(invalid(
                path,
                1,
                1,
                format!(
                    "`{ESTIMATES_DIR}/` に置けるのは `rates.toml` と `breakdowns/<最上位のノードの名前>.toml` だけ"
                ),
            ));
            continue;
        };
        if name != "index" && !top_nodes.contains(name) {
            out.push(invalid(
                path,
                1,
                1,
                format!("内訳のファイルの名前 `{name}` が、正本の最上位のノードの名前でも `index` でもない"),
            ));
        }
        let Some(text) = text else {
            out.push(invalid(
                path,
                1,
                1,
                "UTF-8 のテキストとして読めない".to_string(),
            ));
            continue;
        };
        let (entries, problems) = breakdown::parse(text);
        out.extend(
            problems
                .into_iter()
                .map(|p| invalid(path, p.line, p.column, p.message)),
        );
        for e in entries {
            written.insert(e.id.clone());
            match expected.get(e.id.as_str()) {
                None => out.push(Finding {
                    path: path.clone(),
                    line: e.line,
                    column: 1,
                    error: true,
                    rule: "orphan-breakdown",
                    message: format!("要件 `{}` が正本にない", e.id),
                }),
                Some(top) if top != name => out.push(Finding {
                    path: path.clone(),
                    line: e.line,
                    column: 1,
                    error: true,
                    rule: "orphan-breakdown",
                    message: format!(
                        "要件 `{}` の内訳は `{BREAKDOWNS_DIR}/{top}.toml` に書く",
                        e.id
                    ),
                }),
                Some(_) => {}
            }
            if let Some(kinds) = &kinds {
                for (kind, line) in &e.kind_lines {
                    if !kinds.contains(kind) {
                        out.push(Finding {
                            path: path.clone(),
                            line: *line,
                            column: 1,
                            error: true,
                            rule: "unknown-kind",
                            message: format!(
                                "作業の種類 `{kind}` が工数の表にない。要るなら、表に足すよう人に提案する"
                            ),
                        });
                    }
                }
            }
        }
    }

    for r in requirements {
        if !written.contains(&r.id) {
            out.push(Finding {
                path: r.path.clone(),
                line: r.line,
                column: r.column,
                error: false,
                rule: "missing-breakdown",
                message: format!(
                    "要件 `{}` の内訳が `{BREAKDOWNS_DIR}/{}.toml` にない。要件と設計を読んで内訳を下書きする",
                    r.id,
                    top_node(&r.path)
                ),
            });
        }
    }
    out.sort();
    out
}
