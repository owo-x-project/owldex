//! `docs/estimates/rates.toml` の工数の表を読む。host に頼らない。

use std::collections::{BTreeMap, BTreeSet};

use crate::toml_text::{Problem, line_of_key, line_of_table, parse_table};

/// 工程。
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    pub id: String,
    pub label: String,
}

/// 作業の種類。
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub id: String,
    pub label: String,
    /// 工程の ID ごとの、1 つあたりの工数
    pub costs: BTreeMap<String, f64>,
    /// 改修の率
    pub modify: f64,
    /// AI の換算の比。AI で作らない種類は `None`
    pub ai: Option<Ai>,
}

/// AI の換算の比。人の工数 1 単位あたりの、AI の時間とトークン。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ai {
    /// 時間
    pub hours: f64,
    pub tokens: f64,
}

/// 要件がどこまで進んでいるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    RequirementOnly,
    Designed,
    Implemented,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::RequirementOnly => "要件だけ",
            Stage::Designed => "設計あり",
            Stage::Implemented => "実装あり",
        }
    }
}

/// 工数の表。
#[derive(Clone, Debug, PartialEq)]
pub struct Rates {
    pub unit: String,
    pub phases: Vec<Phase>,
    /// 「要件だけ」の係数
    pub requirement_only: f64,
    /// 「設計あり」の係数
    pub designed: f64,
    /// 「実装あり」の係数
    pub implemented: f64,
    pub kinds: BTreeMap<String, Kind>,
}

impl Rates {
    pub fn factor(&self, stage: Stage) -> f64 {
        match stage {
            Stage::RequirementOnly => self.requirement_only,
            Stage::Designed => self.designed,
            Stage::Implemented => self.implemented,
        }
    }

    /// いずれかの種類に AI の換算の比があるか。
    pub fn has_ai(&self) -> bool {
        self.kinds.values().any(|k| k.ai.is_some())
    }
}

/// 工程を書かなければ使う工程。
pub fn default_phases() -> Vec<Phase> {
    [
        ("design", "設計"),
        ("impl", "実装"),
        ("unit-test", "単体テスト"),
    ]
    .into_iter()
    .map(|(id, label)| Phase {
        id: id.to_string(),
        label: label.to_string(),
    })
    .collect()
}

/// 種類の表で、工程の ID に使えない名前。
const KIND_KEYS: [&str; 4] = ["label", "modify", "ai-hours", "ai-tokens"];

/// 段階ごとの係数の欄。大きい順。
const FACTOR_KEYS: [&str; 3] = ["requirement-only", "designed", "implemented"];

fn is_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn number(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Float(f) if f.is_finite() => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

// owldex-impl: plugins.estimate.rates
/// `rates.toml` の中身を読む。決めた形でなければ、問題をすべて返す。
pub fn parse(text: &str) -> Result<Rates, Vec<Problem>> {
    let table = parse_table(text).map_err(|p| vec![p])?;
    let mut problems = vec![];
    let mut problem = |line: u32, message: String| {
        problems.push(Problem {
            line,
            column: 1,
            message,
        })
    };

    for key in table.keys() {
        if !["unit", "phases", "factors", "kinds"].contains(&key.as_str()) {
            problem(
                line_of_key(text, &[], key),
                format!("知らない欄 `{key}` がある"),
            );
        }
    }

    let unit = match table.get("unit") {
        Some(toml::Value::String(s)) if !s.trim().is_empty() => s.clone(),
        Some(_) => {
            problem(
                line_of_key(text, &[], "unit"),
                "`unit` には工数の単位を文字列で書く".to_string(),
            );
            String::new()
        }
        None => {
            problem(1, "工数の単位 `unit` がない".to_string());
            String::new()
        }
    };

    let phases = match table.get("phases") {
        None => default_phases(),
        Some(toml::Value::Array(items)) => {
            let mut phases = vec![];
            let mut seen = BTreeSet::new();
            for (i, item) in items.iter().enumerate() {
                let line = nth_array_table_line(text, "phases", i);
                let toml::Value::Table(t) = item else {
                    problem(line, "工程は `[[phases]]` の表で書く".to_string());
                    continue;
                };
                let id = t.get("id").and_then(toml::Value::as_str);
                let label = t.get("label").and_then(toml::Value::as_str);
                for key in t.keys() {
                    if key != "id" && key != "label" {
                        problem(line, format!("工程に知らない欄 `{key}` がある"));
                    }
                }
                match (id, label) {
                    (Some(id), Some(label)) if is_name(id) && !label.trim().is_empty() => {
                        if KIND_KEYS.contains(&id) {
                            problem(line, format!("工程の `id` に `{id}` は使えない"));
                        } else if !seen.insert(id.to_string()) {
                            problem(line, format!("工程 `{id}` が重なっている"));
                        } else {
                            phases.push(Phase {
                                id: id.to_string(),
                                label: label.to_string(),
                            });
                        }
                    }
                    _ => problem(
                        line,
                        "工程には、小文字の英字と数字をハイフンでつないだ `id` と、名前の `label` を書く"
                            .to_string(),
                    ),
                }
            }
            if items.is_empty() {
                problem(
                    line_of_key(text, &[], "phases"),
                    "工程を 1 つ以上書く".to_string(),
                );
            }
            phases
        }
        Some(_) => {
            problem(
                line_of_key(text, &[], "phases"),
                "工程は `[[phases]]` の表で書く".to_string(),
            );
            vec![]
        }
    };

    let (mut requirement_only, mut designed, mut implemented) = (0.0, 0.0, 0.0);
    match table.get("factors") {
        Some(toml::Value::Table(f)) => {
            let line = line_of_table(text, &["factors"]);
            for key in f.keys() {
                if !FACTOR_KEYS.contains(&key.as_str()) {
                    problem(
                        line_of_key(text, &["factors"], key),
                        format!("係数に知らない欄 `{key}` がある"),
                    );
                }
            }
            let get = |key: &str| f.get(key).and_then(number).filter(|v| *v > 0.0);
            match (get("requirement-only"), get("designed"), get("implemented")) {
                (Some(r), Some(d), Some(i)) => {
                    if r <= d || d <= i {
                        problem(
                            line,
                            "係数は `requirement-only`、`designed`、`implemented` の順に小さくする"
                                .to_string(),
                        );
                    }
                    requirement_only = r;
                    designed = d;
                    implemented = i;
                }
                _ => problem(
                    line,
                    "係数には `requirement-only` と `designed` と `implemented` を、0 より大きい数で書く"
                        .to_string(),
                ),
            }
        }
        Some(_) => problem(
            line_of_key(text, &[], "factors"),
            "係数は `[factors]` の表で書く".to_string(),
        ),
        None => problem(1, "段階ごとの係数 `[factors]` がない".to_string()),
    }

    let mut kinds = BTreeMap::new();
    match table.get("kinds") {
        Some(toml::Value::Table(k)) => {
            for (id, v) in k {
                let line = line_of_table(text, &["kinds", id]);
                if !is_name(id) {
                    problem(
                        line,
                        format!(
                            "作業の種類の名前 `{id}` は、小文字の英字と数字をハイフンでつないだ形にする"
                        ),
                    );
                    continue;
                }
                let toml::Value::Table(t) = v else {
                    problem(
                        line,
                        format!("作業の種類 `{id}` は `[kinds.{id}]` の表で書く"),
                    );
                    continue;
                };
                let key_line = |key: &str| line_of_key(text, &["kinds", id], key);
                for key in t.keys() {
                    if !KIND_KEYS.contains(&key.as_str()) && !phases.iter().any(|p| &p.id == key) {
                        problem(
                            key_line(key),
                            format!("作業の種類 `{id}` に、工程にない欄 `{key}` がある"),
                        );
                    }
                }
                let label = match t.get("label").and_then(toml::Value::as_str) {
                    Some(l) if !l.trim().is_empty() => l.to_string(),
                    _ => {
                        problem(line, format!("作業の種類 `{id}` に名前の `label` がない"));
                        continue;
                    }
                };
                let modify = match t.get("modify").and_then(number) {
                    Some(m) if m >= 0.0 => m,
                    _ => {
                        problem(
                            line,
                            format!("作業の種類 `{id}` に、改修の率 `modify` を 0 以上の数で書く"),
                        );
                        continue;
                    }
                };
                let ai = match (t.get("ai-hours"), t.get("ai-tokens")) {
                    (None, None) => None,
                    (Some(h), Some(k)) => match (number(h), number(k)) {
                        (Some(hours), Some(tokens)) if hours >= 0.0 && tokens >= 0.0 => {
                            Some(Ai { hours, tokens })
                        }
                        _ => {
                            problem(
                                line,
                                format!(
                                    "作業の種類 `{id}` の AI の換算の比 `ai-hours` と `ai-tokens` は 0 以上の数で書く"
                                ),
                            );
                            continue;
                        }
                    },
                    _ => {
                        problem(
                            line,
                            format!(
                                "作業の種類 `{id}` の AI の換算の比は、`ai-hours` と `ai-tokens` を 2 つとも書く"
                            ),
                        );
                        continue;
                    }
                };
                let mut costs = BTreeMap::new();
                let mut ok = true;
                for phase in &phases {
                    match t.get(&phase.id).and_then(number) {
                        Some(c) if c >= 0.0 => {
                            costs.insert(phase.id.clone(), c);
                        }
                        _ => {
                            ok = false;
                            problem(
                                line,
                                format!(
                                    "作業の種類 `{id}` に、工程 `{}` の工数を 0 以上の数で書く。当てはまらなければ 0 にする",
                                    phase.id
                                ),
                            );
                        }
                    }
                }
                if ok {
                    kinds.insert(
                        id.clone(),
                        Kind {
                            id: id.clone(),
                            label,
                            costs,
                            modify,
                            ai,
                        },
                    );
                }
            }
        }
        Some(_) => problem(
            line_of_key(text, &[], "kinds"),
            "作業の種類は `[kinds.<名前>]` の表で書く".to_string(),
        ),
        None => {}
    }

    if problems.is_empty() {
        Ok(Rates {
            unit,
            phases,
            requirement_only,
            designed,
            implemented,
            kinds,
        })
    } else {
        problems.sort_by_key(|p| p.line);
        Err(problems)
    }
}

/// `i` 番目の `[[name]]` の行。見つからなければ 1。
fn nth_array_table_line(text: &str, name: &str, i: usize) -> u32 {
    let header = format!("[[{name}]]");
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.trim() == header)
        .nth(i)
        .map(|(n, _)| n as u32 + 1)
        .unwrap_or(1)
}
