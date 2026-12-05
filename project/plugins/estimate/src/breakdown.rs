//! `docs/estimates/breakdowns/<ノードの名前>.toml` の内訳を読む。host に頼らない。

use std::collections::BTreeMap;

use crate::toml_text::{Problem, line_of_key, line_of_table, parse_table};

/// 1 つの要件の内訳。
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub note: String,
    /// 作業の種類ごとの個数
    pub counts: BTreeMap<String, u64>,
    /// 表の見出しの行
    pub line: u32,
    /// 作業の種類ごとの、個数を書いた行
    pub kind_lines: BTreeMap<String, u32>,
}

// owldex-impl: plugins.estimate.breakdown
/// 内訳のファイルの中身を読む。形の違う要件は除き、問題として返す。
pub fn parse(text: &str) -> (Vec<Entry>, Vec<Problem>) {
    let table = match parse_table(text) {
        Ok(t) => t,
        Err(p) => return (vec![], vec![p]),
    };
    let mut entries = vec![];
    let mut problems = vec![];
    for (id, v) in table {
        let line = line_of_table(text, &[&id]);
        let problem = |message: String| Problem {
            line,
            column: 1,
            message,
        };
        let toml::Value::Table(t) = v else {
            problems.push(problem(format!(
                "要件 `{id}` の内訳は `[\"{id}\"]` の表で書く"
            )));
            continue;
        };
        let note = match t.get("note") {
            Some(toml::Value::String(s)) if !s.trim().is_empty() => s.clone(),
            _ => {
                problems.push(problem(format!(
                    "要件 `{id}` の内訳に、考えた理由の短いメモを `note` で書く"
                )));
                continue;
            }
        };
        let mut counts = BTreeMap::new();
        let mut kind_lines = BTreeMap::new();
        let mut ok = true;
        for (kind, c) in &t {
            if kind == "note" {
                continue;
            }
            let kline = line_of_key(text, &[&id], kind);
            match c {
                toml::Value::Integer(n) if *n >= 0 => {
                    counts.insert(kind.clone(), *n as u64);
                    kind_lines.insert(kind.clone(), kline);
                }
                _ => {
                    ok = false;
                    problems.push(Problem {
                        line: kline,
                        column: 1,
                        message: format!(
                            "要件 `{id}` の作業の種類 `{kind}` には、個数を 0 以上の整数で書く"
                        ),
                    });
                }
            }
        }
        if ok {
            entries.push(Entry {
                id,
                note,
                counts,
                line,
                kind_lines,
            });
        }
    }
    entries.sort_by_key(|e| e.line);
    problems.sort_by_key(|p| p.line);
    (entries, problems)
}
