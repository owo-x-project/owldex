//! 内訳と工数の表と係数から、要件ごとの工数を計算する。host に頼らない。

use std::collections::{BTreeMap, BTreeSet};

use crate::rates::{Kind, Phase, Rates, Stage};

/// 正本の要件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    pub heading: String,
    pub body: String,
    /// 要件を書いた文書の、worktree の直下からのパス
    pub path: String,
}

/// 1 つの worktree の、見積もりに使うもの。
#[derive(Clone, Debug, Default)]
pub struct Side {
    /// 正本の順の要件
    pub requirements: Vec<Requirement>,
    /// 設計から参照された要件の ID
    pub designed: BTreeSet<String>,
    /// 実装のコードの `owldex-impl:` のコメントが指した要件の ID
    pub implemented: BTreeSet<String>,
    /// 要件の ID ごとの、作業の種類ごとの個数
    pub breakdowns: BTreeMap<String, BTreeMap<String, u64>>,
}

impl Side {
    // owldex-impl: plugins.estimate.stage
    /// 要件の段階。実装から指されていれば「実装あり」、設計から参照されていれば「設計あり」、ほかは「要件だけ」。
    pub fn stage(&self, id: &str) -> Stage {
        if self.implemented.contains(id) {
            Stage::Implemented
        } else {
            self.stage_without_impl(id)
        }
    }

    /// `owldex-impl:` のコメントがないものとした段階。
    pub fn stage_without_impl(&self, id: &str) -> Stage {
        if self.designed.contains(id) {
            Stage::Designed
        } else {
            Stage::RequirementOnly
        }
    }
}

/// 要件を書いた文書のパスから、最上位のノードの名前。ルートのノードは `index`。
pub fn top_node(path: &str) -> String {
    let rest = path.strip_prefix("docs/specs/").unwrap_or(path);
    match rest.split_once('/') {
        Some((top, _)) => top.to_string(),
        None => "index".to_string(),
    }
}

/// 正本の中の xref。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xref {
    /// xref を書いた文書の、worktree の直下からのパス
    pub path: String,
    /// 解決した先の文書のパス
    pub resolved: Option<String>,
    pub anchor: Option<String>,
}

/// いずれかの `design.adoc` か `architecture.adoc` から xref で示された要件の ID。
pub fn designed(requirements: &[Requirement], xrefs: &[Xref]) -> BTreeSet<String> {
    let at: BTreeMap<&str, &str> = requirements
        .iter()
        .map(|r| (r.id.as_str(), r.path.as_str()))
        .collect();
    xrefs
        .iter()
        .filter(|x| {
            let name = x.path.rsplit('/').next().unwrap_or(&x.path);
            name == "design.adoc" || name == "architecture.adoc"
        })
        .filter_map(|x| {
            let id = x.anchor.as_deref()?;
            (at.get(id).copied() == x.resolved.as_deref()).then(|| id.to_string())
        })
        .collect()
}

/// 差分の見積もりでの数え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    New,
    Modify,
    Delete,
}

impl Change {
    pub fn label(self) -> &'static str {
        match self {
            Change::New => "新規",
            Change::Modify => "改修",
            Change::Delete => "削除",
        }
    }
}

/// 要件の中の、1 つの作業の種類（差分では、種類と数え方の組）。
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: String,
    pub label: String,
    pub change: Option<Change>,
    pub count: u64,
    /// 工程ごとの工数。係数と改修の率を掛けたもの。丸めない
    pub costs: Vec<f64>,
    /// AI で作る場合の時間とトークン。種類に AI の換算の比がなければ `None`
    pub ai: Option<AiCost>,
}

/// AI で作る場合の時間とトークン。丸めない。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCost {
    pub hours: f64,
    pub tokens: f64,
}

/// 作業の AI の試算。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiSum {
    pub hours: f64,
    pub tokens: f64,
    /// 人に残る工数
    pub human: f64,
}

impl Line {
    pub fn total(&self) -> f64 {
        self.costs.iter().sum()
    }

    /// AI の時間とトークンと、人に残る工数。
    pub fn ai_sum(&self) -> AiSum {
        match self.ai {
            Some(a) => AiSum {
                hours: a.hours,
                tokens: a.tokens,
                human: 0.0,
            },
            None => AiSum {
                human: self.total(),
                ..AiSum::default()
            },
        }
    }
}

/// 行の AI の試算を足す。
pub fn ai_sum<'a>(lines: impl Iterator<Item = &'a Line>) -> AiSum {
    let mut out = AiSum::default();
    for l in lines {
        let a = l.ai_sum();
        out.hours += a.hours;
        out.tokens += a.tokens;
        out.human += a.human;
    }
    out
}

/// 見積もり表の 1 行。
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// 最上位のノードの名前
    pub group: String,
    pub id: String,
    pub heading: String,
    pub stage: Stage,
    pub factor: f64,
    pub change: Option<Change>,
    pub lines: Vec<Line>,
}

impl Row {
    /// 工程ごとの工数。
    pub fn costs(&self, phases: usize) -> Vec<f64> {
        sum(self.lines.iter(), phases)
    }
}

/// 行の工数を工程ごとに足す。
pub fn sum<'a>(lines: impl Iterator<Item = &'a Line>, phases: usize) -> Vec<f64> {
    let mut out = vec![0.0; phases];
    for line in lines {
        for (o, c) in out.iter_mut().zip(&line.costs) {
            *o += c;
        }
    }
    out
}

/// 見積もり。
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub unit: String,
    pub phases: Vec<Phase>,
    /// 比べた相手。差分の見積もりでなければ `None`
    pub against: Option<String>,
    /// AI の試算を出すか。いずれかの種類に AI の換算の比があれば出す
    pub ai: bool,
    /// 表の前に示す 3 つの合計。差分の見積もりでは `None`
    pub summary: Option<Summary>,
    pub rows: Vec<Row>,
}

/// 差分でない見積もりで表の前に示す、3 つの合計。丸めない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// 「実装あり」でない要件だけの合計
    pub remaining: f64,
    /// すべての要件の合計。「実装あり」の要件は、`owldex-impl:` のコメントがないものとした段階の係数で計算する
    pub whole: f64,
    /// すべての要件を今の段階の係数で計算した合計
    pub corrected: f64,
}

impl Estimate {
    /// 数え方が `pick` に合う工程ごとの工数。
    pub fn total(&self, pick: impl Fn(Option<Change>) -> bool) -> Vec<f64> {
        sum(
            self.rows
                .iter()
                .flat_map(|r| r.lines.iter())
                .filter(|l| pick(l.change)),
            self.phases.len(),
        )
    }
}

/// 種類を工数の表から引く。今の表になければ、比べる側の表から引く。
fn kind<'a>(rates: &'a Rates, fallback: Option<&'a Rates>, id: &str) -> Option<&'a Kind> {
    rates
        .kinds
        .get(id)
        .or_else(|| fallback.and_then(|f| f.kinds.get(id)))
}

fn line(
    rates: &Rates,
    fallback: Option<&Rates>,
    kind_id: &str,
    count: u64,
    factor: f64,
    change: Option<Change>,
) -> Option<Line> {
    let k = kind(rates, fallback, kind_id)?;
    let rate = if matches!(change, Some(Change::Modify | Change::Delete)) {
        k.modify
    } else {
        1.0
    };
    let costs: Vec<f64> = rates
        .phases
        .iter()
        .map(|p| count as f64 * k.costs.get(&p.id).copied().unwrap_or(0.0) * rate * factor)
        .collect();
    let total: f64 = costs.iter().sum();
    Some(Line {
        kind: kind_id.to_string(),
        label: k.label.clone(),
        change,
        count,
        ai: k.ai.map(|a| AiCost {
            hours: total * a.hours,
            tokens: total * a.tokens,
        }),
        costs,
    })
}

/// 内訳の種類は、種類の名前の順に並べる。
fn lines_of(
    rates: &Rates,
    counts: &BTreeMap<String, u64>,
    factor: f64,
    change: Option<Change>,
) -> Vec<Line> {
    counts
        .iter()
        .filter_map(|(k, n)| line(rates, None, k, *n, factor, change))
        .collect()
}

// owldex-impl: plugins.estimate.same-result
// owldex-impl: plugins.estimate.all-requirements
// owldex-impl: plugins.estimate.calculation
// owldex-impl: plugins.estimate.kinds-only
// owldex-impl: plugins.estimate.ai
// owldex-impl: plugins.estimate.summary
/// すべての要件の工数を計算する。内訳のない要件も、工数 0 の行にする。
pub fn estimate(side: &Side, rates: &Rates) -> Estimate {
    let empty = BTreeMap::new();
    let total = |lines: &[Line]| -> f64 { lines.iter().map(Line::total).sum() };
    let mut summary = Summary {
        remaining: 0.0,
        whole: 0.0,
        corrected: 0.0,
    };
    let rows = side
        .requirements
        .iter()
        .map(|r| {
            let stage = side.stage(&r.id);
            let factor = rates.factor(stage);
            let counts = side.breakdowns.get(&r.id).unwrap_or(&empty);
            let lines = lines_of(rates, counts, factor, None);
            let cost = total(&lines);
            summary.corrected += cost;
            if stage == Stage::Implemented {
                let plain = rates.factor(side.stage_without_impl(&r.id));
                summary.whole += total(&lines_of(rates, counts, plain, None));
            } else {
                summary.remaining += cost;
                summary.whole += cost;
            }
            Row {
                group: top_node(&r.path),
                id: r.id.clone(),
                heading: r.heading.clone(),
                stage,
                factor,
                change: None,
                lines,
            }
        })
        .collect();
    Estimate {
        unit: rates.unit.clone(),
        phases: rates.phases.clone(),
        against: None,
        ai: rates.has_ai(),
        summary: Some(summary),
        rows: group_rows(rows),
    }
}

// owldex-impl: plugins.estimate.diff
/// 今の worktree（`current` と `rates`）を、比べる側（`base` と `base_rates`）と比べ、
/// 正本で追加、変更、削除された要件だけを数える。
pub fn diff(
    current: &Side,
    rates: &Rates,
    base: &Side,
    base_rates: Option<&Rates>,
    against: &str,
) -> Estimate {
    let empty = BTreeMap::new();
    let base_reqs: BTreeMap<&str, &Requirement> = base
        .requirements
        .iter()
        .map(|r| (r.id.as_str(), r))
        .collect();
    let current_ids: BTreeSet<&str> = current.requirements.iter().map(|r| r.id.as_str()).collect();
    let mut rows = vec![];
    for r in &current.requirements {
        let stage = current.stage(&r.id);
        let factor = rates.factor(stage);
        let counts = current.breakdowns.get(&r.id).unwrap_or(&empty);
        let (change, lines) = match base_reqs.get(r.id.as_str()) {
            None => (
                Change::New,
                lines_of(rates, counts, factor, Some(Change::New)),
            ),
            Some(b) if b.heading == r.heading && b.body == r.body => continue,
            Some(_) => {
                let before = base.breakdowns.get(&r.id).unwrap_or(&empty);
                let kinds: BTreeSet<&String> = before.keys().chain(counts.keys()).collect();
                let mut lines = vec![];
                for k in kinds {
                    let old = before.get(k).copied().unwrap_or(0);
                    let new = counts.get(k).copied().unwrap_or(0);
                    if old > 0 {
                        lines.extend(line(
                            rates,
                            base_rates,
                            k,
                            old,
                            factor,
                            Some(Change::Modify),
                        ));
                    }
                    if new > old {
                        lines.extend(line(
                            rates,
                            base_rates,
                            k,
                            new - old,
                            factor,
                            Some(Change::New),
                        ));
                    }
                }
                (Change::Modify, lines)
            }
        };
        rows.push(Row {
            group: top_node(&r.path),
            id: r.id.clone(),
            heading: r.heading.clone(),
            stage,
            factor,
            change: Some(change),
            lines,
        });
    }
    for b in &base.requirements {
        if current_ids.contains(b.id.as_str()) {
            continue;
        }
        let stage = base.stage(&b.id);
        let factor = rates.factor(stage);
        let counts = base.breakdowns.get(&b.id).unwrap_or(&empty);
        rows.push(Row {
            group: top_node(&b.path),
            id: b.id.clone(),
            heading: b.heading.clone(),
            stage,
            factor,
            change: Some(Change::Delete),
            lines: counts
                .iter()
                .filter_map(|(k, n)| line(rates, base_rates, k, *n, factor, Some(Change::Delete)))
                .collect(),
        });
    }
    Estimate {
        unit: rates.unit.clone(),
        phases: rates.phases.clone(),
        against: Some(against.to_string()),
        ai: rates.has_ai(),
        summary: None,
        rows: group_rows(rows),
    }
}

/// 最上位のノードの名前の順に並べ、まとまりの中は元の順を保つ。
fn group_rows(mut rows: Vec<Row>) -> Vec<Row> {
    rows.sort_by(|a, b| a.group.cmp(&b.group));
    rows
}

/// 表と書き出しで示す値。小数第 1 位に切り上げる。浮動小数の誤差で切り上がらないよう、わずかに引いてから切り上げる。
pub fn ceil1(x: f64) -> f64 {
    ((x * 10.0 - 1e-9).ceil() / 10.0) + 0.0
}

/// トークンを示す値。整数に切り上げる。値が大きいので、引く量を値に比べて決める。
pub fn ceil0(x: f64) -> f64 {
    (x - x.abs() * 1e-12 - 1e-9).ceil() + 0.0
}
