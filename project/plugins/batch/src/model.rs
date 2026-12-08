//! ジョブの契約を解析・検査する。実行はしない。
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const ROOT: &str = "docs/specs";
pub const SUFFIX: &str = ".batch.yaml";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub node: String,
    pub path: String,
    pub id: String,
    pub data: Value,
    pub line: u32,
}

impl Job {
    pub fn key(&self) -> String {
        format!("{}#{}", self.path, self.id)
    }

    pub fn field(&self, field: &str) -> String {
        display(&self.data[field])
    }

    pub fn trigger(&self) -> String {
        display(&self.data["trigger"]["type"])
    }

    pub fn interval(&self) -> String {
        display(&self.data["trigger"]["expression"])
    }
}

pub fn display(v: &Value) -> String {
    match v {
        Value::Null => "未記載".into(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub message: String,
}

pub fn within(node: &str, target: &str) -> bool {
    node == target
        || node
            .strip_prefix(target)
            .is_some_and(|s| s.starts_with('/'))
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

// owldex-impl: plugins.batch.scope
pub fn resolve(document: &str, target: &str) -> Result<String, String> {
    if target.starts_with('/') || target.contains(['\\', ':']) {
        return Err(format!("worktree 相対の参照ではない: {target}"));
    }
    let mut parts: Vec<&str> = parent(document).split('/').collect();
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("worktree の外: {target}"));
                }
            }
            _ => parts.push(p),
        }
    }
    Ok(parts.join("/"))
}

fn text(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.trim().is_empty())
}

fn fields(v: &Value, required: &[&str], optional: &[&str]) -> Result<(), String> {
    let obj = v.as_object().ok_or("マッピングが必要")?;
    for k in required {
        if !obj.contains_key(*k) {
            return Err(format!("必須項目 {k} がない"));
        }
    }
    for k in obj.keys() {
        if !required.contains(&k.as_str()) && !optional.contains(&k.as_str()) {
            return Err(format!("未対応の項目 {k}"));
        }
    }
    Ok(())
}

fn duration(v: &Value) -> bool {
    let Some(s) = v.as_str() else { return false };
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    n > 0
        && s[..n].parse::<u64>().is_ok_and(|n| n > 0)
        && matches!(&s[n..], "ms" | "s" | "m" | "h" | "d" | "w")
}

fn cron_field(s: &str, min: u32, max: u32, names: &[&str]) -> bool {
    let num = |s: &str| {
        s.parse::<u32>()
            .ok()
            .or_else(|| {
                names
                    .iter()
                    .position(|n| n.eq_ignore_ascii_case(s))
                    .map(|n| n as u32 + min)
            })
            .filter(|n| (min..=max).contains(n))
    };
    s.split(',').all(|part| {
        let base = if let Some((b, step)) = part.split_once('/') {
            if !step
                .parse::<u32>()
                .is_ok_and(|n| n > 0 && n <= max - min + 1)
            {
                return false;
            }
            b
        } else {
            part
        };
        base == "*"
            || if let Some((a, b)) = base.split_once('-') {
                num(a).zip(num(b)).is_some_and(|(a, b)| a <= b)
            } else {
                num(base).is_some()
            }
    })
}

fn cron(s: &str) -> bool {
    let parts: Vec<_> = s.split_whitespace().collect();
    parts.len() == 5
        && cron_field(parts[0], 0, 59, &[])
        && cron_field(parts[1], 0, 23, &[])
        && cron_field(parts[2], 1, 31, &[])
        && cron_field(
            parts[3],
            1,
            12,
            &[
                "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
            ],
        )
        && cron_field(
            parts[4],
            0,
            7,
            &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"],
        )
}

fn validate(v: &Value) -> Result<(), String> {
    fields(
        v,
        &["id", "name", "description", "trigger"],
        &[
            "inputs",
            "outputs",
            "targets",
            "effects",
            "completion",
            "timeout",
            "concurrency",
            "idempotent",
            "retry",
            "dependsOn",
            "failure",
        ],
    )?;
    let id = v["id"].as_str().ok_or("id は文字列")?;
    if id.is_empty()
        || id.split('-').any(|part| {
            part.is_empty()
                || !part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
    {
        return Err("id は小文字の英字・数字・ハイフンで書く".into());
    }
    for k in ["name", "description"] {
        if !text(&v[k]) {
            return Err(format!("{k} は空でない文字列"));
        }
    }
    let t = &v["trigger"];
    match t["type"].as_str() {
        Some("cron") => {
            fields(t, &["type", "expression", "timezone"], &[])?;
            if !t["expression"].as_str().is_some_and(cron) {
                return Err("cron は有効な5フィールド式".into());
            }
            if !t["timezone"]
                .as_str()
                .is_some_and(|s| include_str!("timezones.txt").lines().any(|z| z == s))
            {
                return Err("timezone は IANA タイムゾーン名".into());
            }
        }
        Some("queue" | "event" | "after") => {
            fields(t, &["type", "source"], &[])?;
            if !text(&t["source"]) {
                return Err("source は空でない文字列".into());
            }
        }
        Some("manual") => fields(t, &["type"], &[])?,
        _ => return Err("未対応の trigger.type".into()),
    }
    for k in [
        "inputs",
        "outputs",
        "targets",
        "effects",
        "completion",
        "concurrency",
    ] {
        if v.get(k).is_some_and(|x| !text(x)) {
            return Err(format!("{k} は空でない文字列"));
        }
    }
    if v.get("timeout").is_some_and(|x| !duration(x)) {
        return Err("timeout は正の単位付き時間".into());
    }
    if v.get("idempotent").is_some_and(|x| !x.is_boolean()) {
        return Err("idempotent は真偽値".into());
    }
    if let Some(r) = v.get("retry") {
        fields(r, &["maxAttempts", "interval"], &[])?;
        if !r["maxAttempts"].as_u64().is_some_and(|n| n > 0) || !duration(&r["interval"]) {
            return Err("retry は初回を含む正の maxAttempts と単位付き interval が必要".into());
        }
    }
    if let Some(r) = v.get("failure") {
        fields(r, &[], &["notification", "recovery", "dataState"])?;
        if r.as_object().is_some_and(|o| o.values().any(|x| !text(x))) {
            return Err("failure の各項目は空でない文字列".into());
        }
    }
    if let Some(d) = v.get("dependsOn") {
        let d = d.as_array().ok_or("dependsOn は文字列の配列")?;
        let mut seen = BTreeSet::new();
        if d.iter().any(|v| !text(v) || !seen.insert(v.as_str())) {
            return Err("dependsOn に空または重複した参照がある".into());
        }
    }
    Ok(())
}

// owldex-impl: plugins.batch.contract
pub fn parse(node: &str, path: &str, source: &str) -> Result<Vec<Job>, Finding> {
    let err = |line, column, message| Finding {
        path: path.into(),
        line,
        column,
        message,
    };
    let yaml: serde_yaml_ng::Value = serde_yaml_ng::from_str(source).map_err(|e| {
        let loc = e.location();
        err(
            loc.as_ref().map_or(1, |l| l.line() as u32),
            loc.as_ref().map_or(1, |l| l.column() as u32),
            e.to_string(),
        )
    })?;
    let data = serde_json::to_value(yaml).map_err(|e| err(1, 1, e.to_string()))?;
    fields(&data, &["version", "jobs"], &[]).map_err(|e| err(1, 1, e))?;
    if data["version"].as_u64() != Some(1) {
        return Err(err(1, 1, "未対応の version".into()));
    }
    let list = data["jobs"]
        .as_array()
        .ok_or_else(|| err(1, 1, "jobs は配列".into()))?;
    let mut jobs = Vec::new();
    let mut ids = BTreeSet::new();
    let lines: Vec<_> = source
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().trim_start_matches("- ").starts_with("id:"))
        .map(|(i, _)| i as u32 + 1)
        .collect();
    for (i, v) in list.iter().enumerate() {
        let line = lines.get(i).copied().unwrap_or(1);
        validate(v).map_err(|e| err(line, 1, e))?;
        let id = v["id"].as_str().unwrap_or_default();
        if !ids.insert(id) {
            return Err(err(line, 1, format!("重複した id: {id}")));
        }
        jobs.push(Job {
            node: node.into(),
            path: path.into(),
            id: id.into(),
            data: v.clone(),
            line,
        });
    }
    Ok(jobs)
}

fn dependencies(j: &Job) -> Vec<String> {
    let mut refs: Vec<_> = j.data["dependsOn"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if j.trigger() == "after" {
        refs.extend(j.data["trigger"]["source"].as_str());
    }
    refs.into_iter()
        .map(|r| {
            if r.contains('#') {
                r.to_string()
            } else {
                format!("{}#{r}", j.path)
            }
        })
        .collect()
}

// owldex-impl: plugins.batch.dependencies
pub fn check_dependencies(jobs: &[Job]) -> Vec<Finding> {
    let graph: BTreeMap<_, _> = jobs.iter().map(|j| (j.key(), dependencies(j))).collect();
    let mut out = Vec::new();
    for j in jobs {
        let make = |message| Finding {
            path: j.path.clone(),
            line: j.line,
            column: 1,
            message,
        };
        let start = j.key();
        let mut stack = graph[&start].clone();
        for key in &stack {
            if !graph.contains_key(key) {
                out.push(make(format!("依存先がない: {key}")));
            }
        }
        let mut seen = BTreeSet::new();
        while let Some(key) = stack.pop() {
            if key == start {
                out.push(make("循環する依存".into()));
                break;
            }
            if seen.insert(key.clone())
                && let Some(next) = graph.get(&key)
            {
                stack.extend(next.iter().cloned());
            }
        }
    }
    out
}

pub fn scope(
    jobs: Vec<Job>,
    nodes: &BTreeSet<String>,
    target: Option<&str>,
) -> Result<Vec<Job>, String> {
    let target = target.filter(|t| !t.is_empty()).unwrap_or(ROOT);
    if !nodes.contains(target) {
        return Err(format!("ノードがない: {target}"));
    }
    Ok(jobs
        .into_iter()
        .filter(|j| within(&j.node, target))
        .collect())
}

pub fn section(node: &str, target: &str) -> String {
    if node == target {
        return target.into();
    }
    let tail = node
        .strip_prefix(target)
        .unwrap_or_default()
        .trim_start_matches('/');
    format!("{target}/{}", tail.split('/').next().unwrap_or_default())
}
