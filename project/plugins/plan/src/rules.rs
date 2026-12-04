//! 作業計画のファイル名と見出しの検査。wasm の外でも確かめられるよう、host に頼らない。

use std::collections::{BTreeMap, BTreeSet};

/// 作業計画を置くディレクトリ。worktree の直下からのパス。
pub const PLANS_DIR: &str = "docs/plans";

/// 検査の規則の名前と説明。manifest でもこの一覧を申告する。
pub const RULES: [(&str, &str); 7] = [
    (
        "file-name",
        "docs/plans/<担当>/phase-<番号>-<種類>-<内容>[--after-<担当>-<番号>[+…]].md の形にする",
    ),
    ("duplicate-number", "同じ担当の中で番号を重ねない"),
    ("after-target", "--after- で指したフェーズがある"),
    (
        "after-same-assignee",
        "--after- に同じ担当のフェーズを書かない",
    ),
    ("after-cycle", "待ちが循環しない"),
    ("missing-heading", "フェーズの本文に必須の見出しがある"),
    ("carryover-section", "持ち越しを溜める節を置かない"),
];

/// フェーズの種類。
pub const KINDS: [&str; 3] = ["auto", "review", "built"];

/// すべてのフェーズに要る見出し。
const HEADINGS_ALWAYS: [&str; 3] = ["開始時の指示", "目的と前提", "完了条件"];
/// `review` のほかのフェーズに要る見出し。
const HEADINGS_UNLESS_REVIEW: [&str; 2] = ["作業", "受け持つ置き場"];
/// 本文の並びの順。
const HEADING_ORDER: [&str; 5] = [
    "開始時の指示",
    "目的と前提",
    "作業",
    "受け持つ置き場",
    "完了条件",
];

/// 持ち越しを溜める節と見なす見出しの言葉。
const CARRYOVER_WORDS: [&str; 8] = [
    "持ち越し",
    "積み残し",
    "残課題",
    "残作業",
    "今後の課題",
    "後回し",
    "宿題",
    "TODO",
];

/// 見つけた問題。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub rule: &'static str,
    pub message: String,
}

impl Finding {
    fn at(path: &str, line: u32, rule: &'static str, message: String) -> Self {
        Self {
            path: path.to_string(),
            line,
            column: 1,
            rule,
            message,
        }
    }
}

/// ファイル名から読んだフェーズ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phase {
    pub assignee: String,
    pub number: String,
    pub kind: String,
    pub content: String,
    /// `--after-` で待つ、ほかの担当のフェーズ（担当と番号）。
    pub after: Vec<(String, String)>,
}

/// 小文字の英字と数字を、ハイフンでつないだ名前か。
fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// 番号の形（数字に、枝番の小文字の英字を続けてよい）か。
fn is_number(s: &str) -> bool {
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && s[digits..].chars().all(|c| c.is_ascii_lowercase())
}

/// `<担当>/<ファイル名>` を読む。形が違えば理由を返す。
pub fn parse_phase(assignee: &str, file: &str) -> Result<Phase, String> {
    if !is_name(assignee) {
        return Err(format!(
            "担当の名前 `{assignee}` は、小文字の英字と数字をハイフンでつないだ形にする"
        ));
    }
    let Some(stem) = file.strip_suffix(".md") else {
        return Err("作業計画は Markdown（`.md`）で書く".to_string());
    };
    let (main, after) = match stem.split_once("--after-") {
        Some((main, after)) => (main, Some(after)),
        None => (stem, None),
    };
    let form = "`phase-<番号>-<種類>-<内容>[--after-<担当>-<番号>[+<担当>-<番号>…]].md` の形にする";
    let Some(rest) = main.strip_prefix("phase-") else {
        return Err(form.to_string());
    };
    let mut parts = rest.splitn(3, '-');
    let (Some(number), Some(kind), Some(content)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(form.to_string());
    };
    if !is_number(number) {
        return Err(format!(
            "番号 `{number}` は数字にする。間に足すときは `02a` のように枝番を付ける"
        ));
    }
    if !KINDS.contains(&kind) {
        return Err(format!(
            "種類 `{kind}` は `auto`、`review`、`built` のどれかにする"
        ));
    }
    if !is_name(content) {
        return Err(format!(
            "内容 `{content}` は、小文字の英字と数字をハイフンでつないだ形にする"
        ));
    }
    let mut waits = vec![];
    if let Some(after) = after {
        for item in after.split('+') {
            match item.rsplit_once('-') {
                Some((who, num)) if is_name(who) && is_number(num) => {
                    waits.push((who.to_string(), num.to_string()));
                }
                _ => {
                    return Err(format!(
                        "`--after-` の `{item}` は `<担当>-<番号>` の形にする"
                    ));
                }
            }
        }
    }
    Ok(Phase {
        assignee: assignee.to_string(),
        number: number.to_string(),
        kind: kind.to_string(),
        content: content.to_string(),
        after: waits,
    })
}

/// Markdown の見出し（コードのブロックの外）を、行、段、文字列で返す。
fn headings(text: &str) -> Vec<(u32, usize, String)> {
    let mut out = vec![];
    let mut fence: Option<(char, usize)> = None;
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if indent <= 3 {
            let c = trimmed.chars().next().unwrap_or(' ');
            if c == '`' || c == '~' {
                let n = trimmed.chars().take_while(|x| *x == c).count();
                if n >= 3 {
                    match fence {
                        Some((open, len))
                            if open == c && n >= len && trimmed[n..].trim().is_empty() =>
                        {
                            fence = None;
                        }
                        None => fence = Some((c, n)),
                        _ => {}
                    }
                    continue;
                }
            }
        }
        if fence.is_some() || indent > 3 {
            continue;
        }
        let level = trimmed.chars().take_while(|c| *c == '#').count();
        if !(1..=6).contains(&level) {
            continue;
        }
        let rest = &trimmed[level..];
        if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
            continue;
        }
        let title = rest.trim().trim_end_matches('#').trim_end().to_string();
        out.push((i as u32 + 1, level, title));
    }
    out
}

/// 本文の見出しを確かめる。
pub fn check_body(path: &str, phase: &Phase, text: &str, out: &mut Vec<Finding>) {
    let found = headings(text);
    let h2: BTreeSet<&str> = found
        .iter()
        .filter(|(_, level, _)| *level == 2)
        .map(|(_, _, t)| t.as_str())
        .collect();
    let review = phase.kind == "review";
    for name in HEADING_ORDER {
        let required =
            HEADINGS_ALWAYS.contains(&name) || (!review && HEADINGS_UNLESS_REVIEW.contains(&name));
        if required && !h2.contains(name) {
            out.push(Finding::at(
                path,
                1,
                "missing-heading",
                format!("見出し `## {name}` がない"),
            ));
        }
    }
    for (line, _, title) in &found {
        if let Some(word) = CARRYOVER_WORDS.iter().find(|w| title.contains(**w)) {
            out.push(Finding::at(
                path,
                *line,
                "carryover-section",
                format!(
                    "「{title}」は持ち越しを溜める節に見える（`{word}`）。後続のフェーズの作業に書き足すか、枝番のフェーズを挟むか、取捨選択の記録に書く"
                ),
            ));
        }
    }
}

/// `docs/plans/` の下のファイルを検査する。`files` は worktree の直下からのパスと、
/// Markdown なら中身（読めなければ `None`）の組。
pub fn check(files: &[(String, Option<String>)]) -> Vec<Finding> {
    let mut out = vec![];
    // 担当ごとに、ファイル名の順に並べたフェーズ。
    let mut phases: BTreeMap<String, Vec<(String, Phase)>> = BTreeMap::new();
    let prefix = format!("{PLANS_DIR}/");
    for (path, text) in files {
        let Some(rel) = path.strip_prefix(&prefix) else {
            continue;
        };
        let Some((assignee, file)) = rel.split_once('/') else {
            out.push(Finding::at(
                path,
                1,
                "file-name",
                "作業計画は `docs/plans/<担当>/` に置く".to_string(),
            ));
            continue;
        };
        if file.contains('/') {
            out.push(Finding::at(
                path,
                1,
                "file-name",
                "担当のディレクトリの下に、さらにディレクトリを作らない".to_string(),
            ));
            continue;
        }
        match parse_phase(assignee, file) {
            Ok(phase) => {
                if let Some(text) = text {
                    check_body(path, &phase, text, &mut out);
                }
                phases
                    .entry(assignee.to_string())
                    .or_default()
                    .push((path.clone(), phase));
            }
            Err(message) => out.push(Finding::at(path, 1, "file-name", message)),
        }
    }
    for list in phases.values_mut() {
        list.sort_by(|a, b| a.0.cmp(&b.0));
    }

    // 番号の重なり。
    for list in phases.values() {
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        for (path, phase) in list {
            if let Some(first) = seen.get(phase.number.as_str()) {
                out.push(Finding::at(
                    path,
                    1,
                    "duplicate-number",
                    format!("番号 `{}` が `{first}` と重なる", phase.number),
                ));
            } else {
                seen.insert(&phase.number, path);
            }
        }
    }

    // `--after-` の参照先。
    let exists = |who: &str, num: &str| {
        phases
            .get(who)
            .is_some_and(|l| l.iter().any(|(_, p)| p.number == num))
    };
    for list in phases.values() {
        for (path, phase) in list {
            for (who, num) in &phase.after {
                if *who == phase.assignee {
                    out.push(Finding::at(
                        path,
                        1,
                        "after-same-assignee",
                        format!(
                            "`--after-{who}-{num}` は同じ担当を指す。同じ担当の前のフェーズは書かない"
                        ),
                    ));
                } else if !exists(who, num) {
                    out.push(Finding::at(
                        path,
                        1,
                        "after-target",
                        format!("`--after-{who}-{num}` の指すフェーズがない"),
                    ));
                }
            }
        }
    }

    // 待ちの循環。同じ担当の前のフェーズと、`--after-` の先を待つ。
    let key = |who: &str, num: &str| format!("{who}-{num}");
    let mut edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut path_of: BTreeMap<String, String> = BTreeMap::new();
    for list in phases.values() {
        let mut prev: Option<String> = None;
        for (path, phase) in list {
            let k = key(&phase.assignee, &phase.number);
            path_of.entry(k.clone()).or_insert_with(|| path.clone());
            let deps = edges.entry(k.clone()).or_default();
            if let Some(p) = prev.take()
                && p != k
            {
                deps.push(p);
            }
            for (who, num) in &phase.after {
                if *who != phase.assignee && exists(who, num) {
                    deps.push(key(who, num));
                }
            }
            prev = Some(k);
        }
    }
    for k in in_cycles(&edges) {
        if let Some(path) = path_of.get(&k) {
            out.push(Finding::at(
                path,
                1,
                "after-cycle",
                "待ちが循環していて、着手できない".to_string(),
            ));
        }
    }

    out.sort();
    out.dedup();
    out
}

/// 循環に含まれるノード。強連結成分（Tarjan）のうち、2 つ以上か自分を待つもの。
fn in_cycles(edges: &BTreeMap<String, Vec<String>>) -> BTreeSet<String> {
    struct State<'a> {
        edges: &'a BTreeMap<String, Vec<String>>,
        index: BTreeMap<&'a str, usize>,
        low: BTreeMap<&'a str, usize>,
        stack: Vec<&'a str>,
        on_stack: BTreeSet<&'a str>,
        next: usize,
        found: BTreeSet<String>,
    }
    fn visit<'a>(s: &mut State<'a>, v: &'a str) {
        s.index.insert(v, s.next);
        s.low.insert(v, s.next);
        s.next += 1;
        s.stack.push(v);
        s.on_stack.insert(v);
        let edges = s.edges;
        for w in edges.get(v).into_iter().flatten() {
            let w = w.as_str();
            if !s.index.contains_key(w) {
                if !edges.contains_key(w) {
                    continue;
                }
                visit(s, w);
                let lw = s.low[w];
                let lv = s.low.get_mut(v).expect("訪れた");
                *lv = (*lv).min(lw);
            } else if s.on_stack.contains(w) {
                let iw = s.index[w];
                let lv = s.low.get_mut(v).expect("訪れた");
                *lv = (*lv).min(iw);
            }
        }
        if s.low[v] == s.index[v] {
            let mut component = vec![];
            while let Some(w) = s.stack.pop() {
                s.on_stack.remove(w);
                component.push(w);
                if w == v {
                    break;
                }
            }
            let self_loop = edges.get(v).is_some_and(|d| d.iter().any(|d| d == v));
            if component.len() > 1 || self_loop {
                s.found.extend(component.into_iter().map(str::to_string));
            }
        }
    }
    let mut s = State {
        edges,
        index: BTreeMap::new(),
        low: BTreeMap::new(),
        stack: vec![],
        on_stack: BTreeSet::new(),
        next: 0,
        found: BTreeSet::new(),
    };
    for v in edges.keys() {
        if !s.index.contains_key(v.as_str()) {
            visit(&mut s, v);
        }
    }
    s.found
}
