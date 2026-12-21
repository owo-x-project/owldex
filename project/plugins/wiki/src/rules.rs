//! `docs/wiki/` の文書を読み、文書の頭と置き方を確かめ、一覧を作る。host に頼らないので手元でテストできる。

use std::collections::BTreeSet;

/// wiki の置き場。worktree の直下からのパス。
pub const WIKI_DIR: &str = "docs/wiki";

/// 規則の名前と説明。
pub const RULES: &[(&str, &str)] = &[
    (
        "file-name",
        "ディレクトリと .adoc のファイルの名前が、小文字の英字、数字、ハイフンからなること",
    ),
    (
        "depth",
        "文書が docs/wiki/ から 2 段までのディレクトリにあること",
    ),
    (
        "missing-attribute",
        ":description: と :wiki-type: があること",
    ),
    (
        "attribute-value",
        ":wiki-type:、:wiki-verified:、:wiki-stale-after: の値が決めた形であること",
    ),
    (
        "superseded-by",
        ":wiki-superseded-by: の先が wiki の文書としてあること",
    ),
    ("requirement-form", "要件の形の項目がないこと"),
];

/// 文書の種類と、その説明。
pub const TYPES: &[(&str, &str)] = &[
    ("task", "手順"),
    ("troubleshooting", "症状、原因、対処"),
    ("reference", "調べて分かった外の事実"),
    ("concept", "背景や業務の知識"),
];

/// 見つけた問題。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub rule: &'static str,
    pub message: String,
}

/// 文書の頭の属性と、その行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub title: Option<String>,
    pub attributes: Vec<(String, String, u32)>,
}

impl Header {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, v, _)| v.as_str())
    }

    fn line(&self, name: &str) -> u32 {
        self.attributes
            .iter()
            .find(|(n, _, _)| n == name)
            .map_or(1, |(_, _, l)| *l)
    }
}

/// 文書の頭（最初の空行まで）から、タイトルと属性を読む。コメントの行は飛ばす。
pub fn header(source: &str) -> Header {
    let mut h = Header::default();
    let mut started = false;
    for (i, line) in source.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            if started {
                break;
            }
            continue;
        }
        started = true;
        if line.starts_with("//") {
            continue;
        }
        if let Some(title) = line.strip_prefix("= ") {
            h.title.get_or_insert_with(|| title.trim().to_string());
            continue;
        }
        if let Some(rest) = line.strip_prefix(':')
            && let Some((name, value)) = rest.split_once(':')
            && !name.is_empty()
            && !name.contains(' ')
        {
            h.attributes
                .push((name.to_string(), value.trim().to_string(), i as u32 + 1));
        }
    }
    h
}

/// 一覧の 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// worktree の直下からのパス。
    pub path: String,
    /// `docs/wiki/` からのパス。
    pub rel: String,
    pub title: String,
    pub description: String,
    pub kind: String,
    /// `:wiki-verified:` の日付。
    pub verified: String,
    /// `:wiki-verified:` の確かめた者（`human` か `ai`）。
    pub verified_by: String,
    pub stale_after: Option<String>,
    pub superseded_by: Option<String>,
}

impl Entry {
    /// 状態。置き換えた先があれば「置き換え済み」、確かめ直す日を過ぎていれば「古い」、ほかは空。
    pub fn status(&self, today: &str) -> &'static str {
        if self.superseded_by.is_some() {
            "置き換え済み"
        } else if self
            .stale_after
            .as_deref()
            .is_some_and(|d| is_date(d) && d < today)
        {
            "古い"
        } else {
            ""
        }
    }

    /// 最上位の主題。直下の文書は空。
    pub fn topic(&self) -> &str {
        self.rel.split_once('/').map_or("", |(t, _)| t)
    }
}

/// `docs/wiki/` の下の文書の一覧。`files` はパスと中身の組で、`.adoc` だけを使う。パスの順。
pub fn entries(files: &[(String, String)]) -> Vec<Entry> {
    let mut out: Vec<Entry> = files
        .iter()
        .filter(|(p, _)| p.ends_with(".adoc"))
        .filter_map(|(path, source)| {
            let rel = path.strip_prefix(WIKI_DIR)?.strip_prefix('/')?.to_string();
            let h = header(source);
            let (verified, verified_by) = h
                .get("wiki-verified")
                .and_then(|v| v.split_once(' '))
                .map_or((String::new(), String::new()), |(d, by)| {
                    (d.to_string(), by.trim().to_string())
                });
            Some(Entry {
                path: path.clone(),
                title: h.title.clone().unwrap_or_else(|| rel.clone()),
                description: h.get("description").unwrap_or_default().to_string(),
                kind: h.get("wiki-type").unwrap_or_default().to_string(),
                verified,
                verified_by,
                stale_after: h.get("wiki-stale-after").map(str::to_string),
                superseded_by: h.get("wiki-superseded-by").map(str::to_string),
                rel,
            })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// `docs/wiki/` の下のファイル（パスと、`.adoc` なら中身）を検査する。
pub fn check(files: &[(String, String)]) -> Vec<Finding> {
    let mut out = vec![];
    let docs: BTreeSet<&str> = files
        .iter()
        .map(|(p, _)| p.as_str())
        .filter(|p| p.ends_with(".adoc"))
        .collect();
    for (path, source) in files {
        let Some(rel) = path
            .strip_prefix(WIKI_DIR)
            .and_then(|r| r.strip_prefix('/'))
        else {
            continue;
        };
        let parts: Vec<&str> = rel.split('/').collect();
        let (dirs, file) = parts.split_at(parts.len() - 1);
        let is_doc = path.ends_with(".adoc");
        let mut names: Vec<&str> = dirs.to_vec();
        if is_doc {
            names.push(file[0].trim_end_matches(".adoc"));
        }
        if let Some(bad) = names.iter().find(|n| !is_name(n)) {
            out.push(finding(
                path,
                1,
                "file-name",
                format!("名前 `{bad}` は、小文字の英字、数字、ハイフンで書く"),
            ));
        }
        if !is_doc {
            continue;
        }
        if dirs.len() > 2 {
            out.push(finding(
                path,
                1,
                "depth",
                "主題のディレクトリは 2 段までにする".to_string(),
            ));
        }
        check_document(path, source, &docs, &mut out);
    }
    out
}

fn check_document(path: &str, source: &str, docs: &BTreeSet<&str>, out: &mut Vec<Finding>) {
    let h = header(source);
    for name in ["description", "wiki-type"] {
        if h.get(name).is_none_or(str::is_empty) {
            out.push(finding(
                path,
                1,
                "missing-attribute",
                format!("文書の頭に `:{name}:` を書く"),
            ));
        }
    }
    if let Some(kind) = h.get("wiki-type")
        && !kind.is_empty()
        && !TYPES.iter().any(|(t, _)| *t == kind)
    {
        let names: Vec<String> = TYPES.iter().map(|(t, _)| format!("`{t}`")).collect();
        out.push(finding(
            path,
            h.line("wiki-type"),
            "attribute-value",
            format!("`:wiki-type:` は {} のどれかにする", names.join("、")),
        ));
    }
    if let Some(v) = h.get("wiki-verified") {
        let ok = v
            .split_once(' ')
            .is_some_and(|(d, by)| is_date(d) && matches!(by.trim(), "human" | "ai"));
        if !ok {
            out.push(finding(
                path,
                h.line("wiki-verified"),
                "attribute-value",
                "`:wiki-verified:` は `YYYY-MM-DD human` か `YYYY-MM-DD ai` と書く".to_string(),
            ));
        }
    }
    if let Some(v) = h.get("wiki-stale-after")
        && !is_date(v)
    {
        out.push(finding(
            path,
            h.line("wiki-stale-after"),
            "attribute-value",
            "`:wiki-stale-after:` は `YYYY-MM-DD` と書く".to_string(),
        ));
    }
    if let Some(target) = h.get("wiki-superseded-by") {
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        let resolved = resolve(dir, target);
        if !resolved.as_deref().is_some_and(|p| docs.contains(p)) {
            out.push(finding(
                path,
                h.line("wiki-superseded-by"),
                "superseded-by",
                format!("置き換えた先 `{target}` が wiki の文書にない"),
            ));
        }
    }
    let mut fence: Option<&str> = None;
    for (i, line) in source.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if let Some(f) = fence {
            if line == f {
                fence = None;
            }
            continue;
        }
        if matches!(line, "----" | "...." | "++++" | "////") {
            fence = Some(line);
            continue;
        }
        if is_requirement_form(line) {
            out.push(finding(
                path,
                i as u32 + 1,
                "requirement-form",
                "wiki に要件の形（行頭が `[[<ID>]]` の説明リストの項目）を書かない。決まりは正本に書く"
                    .to_string(),
            ));
        }
    }
}

/// 行頭が `[[<ID>]]` の説明リストの項目か。
fn is_requirement_form(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("[[") else {
        return false;
    };
    let Some((_, after)) = rest.split_once("]]") else {
        return false;
    };
    after
        .split_once("::")
        .is_some_and(|(_, tail)| tail.is_empty() || tail.starts_with(' '))
}

/// `dir` から `rel` をたどったパス。worktree の外に出たら `None`。
fn resolve(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// `YYYY-MM-DD` の形で、月と日がありうる値か。
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| s[r].bytes().all(|c| c.is_ascii_digit());
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let month: u32 = s[5..7].parse().unwrap_or(0);
    let day: u32 = s[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// UNIX 時刻の秒から、UTC の `YYYY-MM-DD`。
pub fn date_of(secs: u64) -> String {
    // 1970-01-01 からの日数を暦の日付にする（Howard Hinnant の civil_from_days）。
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn finding(path: &str, line: u32, rule: &'static str, message: String) -> Finding {
    Finding {
        path: path.to_string(),
        line,
        column: 1,
        rule,
        message,
    }
}
