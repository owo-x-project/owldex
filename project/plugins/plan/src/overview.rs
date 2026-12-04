//! 作業計画の早見表。UI のページと `plan_ls` が同じものを使う。wasm の外でも確かめられるよう、host に頼らない。

use std::collections::BTreeMap;

use crate::rules::{PLANS_DIR, Phase, parse_phase};

/// 早見表の 1 行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub assignee: String,
    pub number: String,
    pub kind: String,
    /// ファイルの `# ` の見出し。なければファイル名の内容
    pub title: String,
    /// 待つフェーズ。同じ担当の前のフェーズは番号、ほかの担当のものは `<担当>-<番号>`
    pub waits: Vec<String>,
}

impl Entry {
    /// 待つものがなければ着手できる。
    pub fn ready(&self) -> bool {
        self.waits.is_empty()
    }
}

/// 列の見出し。
pub const COLUMNS: [&str; 5] = ["番号", "種類", "内容", "状態", "待つもの"];

/// 状態の文字。
pub fn status(e: &Entry) -> &'static str {
    if e.ready() {
        "着手できる"
    } else {
        "待ち"
    }
}

// owldex-impl: plugins.plan.derived-status
/// `files`（worktree の直下からのパスと中身の組）から、担当ごとにファイル名の順で並べた早見表を作る。
/// 着手できるのは、担当の中で最も早く、`--after-` で待つフェーズがもうないもの。
/// ファイル名の形が違うものは載せない。
pub fn entries(files: &[(String, Option<String>)]) -> BTreeMap<String, Vec<Entry>> {
    let prefix = format!("{PLANS_DIR}/");
    // 担当ごとの、ファイル名、フェーズ、中身。
    type Listed<'a> = Vec<(String, Phase, Option<&'a str>)>;
    let mut phases: BTreeMap<String, Listed> = BTreeMap::new();
    for (path, text) in files {
        let Some((assignee, file)) = path.strip_prefix(&prefix).and_then(|r| r.split_once('/'))
        else {
            continue;
        };
        if file.contains('/') {
            continue;
        }
        if let Ok(phase) = parse_phase(assignee, file) {
            phases.entry(assignee.to_string()).or_default().push((
                file.to_string(),
                phase,
                text.as_deref(),
            ));
        }
    }
    for list in phases.values_mut() {
        list.sort_by(|a, b| a.0.cmp(&b.0));
    }
    let exists = |who: &str, num: &str| {
        phases
            .get(who)
            .is_some_and(|l| l.iter().any(|(_, p, _)| p.number == num))
    };
    phases
        .iter()
        .map(|(assignee, list)| {
            let entries = list
                .iter()
                .enumerate()
                .map(|(i, (_, phase, text))| {
                    let mut waits = vec![];
                    if i > 0 {
                        waits.push(list[i - 1].1.number.clone());
                    }
                    for (who, num) in &phase.after {
                        if who != assignee && exists(who, num) {
                            waits.push(format!("{who}-{num}"));
                        }
                    }
                    Entry {
                        assignee: assignee.clone(),
                        number: phase.number.clone(),
                        kind: phase.kind.clone(),
                        title: text
                            .and_then(title)
                            .unwrap_or_else(|| phase.content.clone()),
                        waits,
                    }
                })
                .collect();
            (assignee.clone(), entries)
        })
        .collect()
}

/// Markdown の最初の `# ` の見出し。
fn title(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}
