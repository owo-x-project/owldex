//! 判断のいらない問題を直す。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use owldex_model::{Document, Pos, ReferenceKind, Workspace, code_refs::CodeRefs};

use crate::{
    Finding, Registry, Severity, check,
    ids::{REQUIREMENTS_IN_INDEX, REQUIREMENTS_SECTION},
    paths::{Target, exists, relative, target_of},
    refs::{
        BROKEN_ANCHOR, BROKEN_REFERENCE, INDEX_LINK_ORDER, MISSING_INDEX_LINK, index_links,
        moved_home, requirement_homes,
    },
    spec_path,
    syntax::TOC_RULE,
};

/// 直せなかったときの誤り。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Model(#[from] owldex_model::Error),
    #[error("{path} を書けない: {source}")]
    Write {
        path: String,
        source: std::io::Error,
    },
}

/// 直した内容と、残った問題。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FixOutcome {
    pub fixed: Vec<Finding>,
    pub remaining: Vec<Finding>,
}

/// 1 回の直しで書き換える文書の中身。`docs/specs/` からのパスで持つ。
#[derive(Default)]
pub(crate) struct Edits {
    pub(crate) files: BTreeMap<String, Vec<String>>,
    pub(crate) fixed: Vec<Finding>,
    /// 新しく作るファイルのうち、改行を CRLF にするもの。
    crlf: BTreeSet<String>,
}

impl Edits {
    fn lines<'a>(&'a mut self, doc: &Document) -> &'a mut Vec<String> {
        self.files
            .entry(doc.path.clone())
            .or_insert_with(|| doc.source.lines().map(str::to_string).collect())
    }

    fn record(&mut self, path: &str, pos: Pos, rule: &str, message: String) {
        let mut finding = Finding::error(spec_path(path), pos, rule, message);
        finding.severity = Severity::Fixed;
        self.fixed.push(finding);
    }

    fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// 中身が変わらないファイルを外す。変わるファイルがなければ、直した記録も捨てる。
    fn changed_only(mut self, ws: &Workspace) -> Self {
        self.files.retain(|path, lines| match ws.document(path) {
            Some(doc) => !doc.source.lines().eq(lines.iter().map(String::as_str)),
            None => true,
        });
        if self.files.is_empty() {
            self.fixed.clear();
        }
        self
    }
}

/// `root` の下の `docs/` の、判断のいらない問題を直す。`code` は `root` のコードからの参照で、
/// 直したあとに残る問題を調べるのに使う。
pub fn fix(root: &Path, code: &CodeRefs, registry: &Registry) -> Result<FixOutcome, Error> {
    let mut fixed = vec![];
    // 直すたびに読み直す。直しが互いに作り出し合わないので、回数は小さく収まる。
    let mut previous: Vec<Finding> = vec![];
    for _ in 0..1000 {
        let ws = Workspace::load_with_places(root, &registry.places)?;
        if !ws.has_specs {
            break;
        }
        let steps: [fn(&Workspace) -> Edits; 4] =
            [move_requirements, moved_references, toc, index_link_lists];
        let Some(edits) = steps
            .iter()
            .map(|step| step(&ws).changed_only(&ws))
            .find(|e| !e.is_empty())
        else {
            break;
        };
        // 同じ直しを繰り返すなら、直しても問題が消えていないので止める。
        if edits.fixed == previous {
            break;
        }
        previous = edits.fixed.clone();
        for (path, lines) in &edits.files {
            let full = ws.specs_dir().join(path);
            // 元のファイルの改行の形を保つ。
            let crlf = match ws.document(path) {
                Some(doc) => doc.crlf,
                None => edits.crlf.contains(path),
            };
            let eol = if crlf { "\r\n" } else { "\n" };
            let mut text = lines.join(eol);
            text.push_str(eol);
            std::fs::write(&full, text).map_err(|source| Error::Write {
                path: spec_path(path),
                source,
            })?;
        }
        fixed.extend(edits.fixed);
    }
    let remaining = check(
        &Workspace::load_with_places(root, &registry.places)?,
        code,
        registry,
    );
    Ok(FixOutcome { fixed, remaining })
}

/// 行の中の `col` の桁から始まる参照（`xref:<対象>[`、`<<<対象>,`、`<<<対象>>>`、`include::<対象>[`、
/// `image::<対象>[`、`image:<対象>[`）の対象を、書かれたものが `old` と合うときだけ `new` に置き換える。
/// その桁で合わなければ、同じ行の中で `old` を対象に持つ最初の参照を置き換える。
pub(crate) fn replace_target(line: &mut String, col: usize, old: &str, new: &str) -> bool {
    let start = line
        .char_indices()
        .nth(col.saturating_sub(1))
        .map_or(line.len(), |(i, _)| i);
    if replace_at(line, start, old, new) {
        return true;
    }
    let starts: Vec<usize> = line
        .char_indices()
        .map(|(i, _)| i)
        .filter(|&i| i != start)
        .collect();
    starts.into_iter().any(|i| replace_at(line, i, old, new))
}

fn replace_at(line: &mut String, start: usize, old: &str, new: &str) -> bool {
    let rest = &line[start..];
    let (from, len) = if let Some(after) = rest.strip_prefix("<<") {
        match after.find([',', '>']) {
            Some(n) => (start + 2, n),
            None => return false,
        }
    } else if let Some(prefix) = ["xref:", "include::", "image::", "image:"]
        .into_iter()
        .find(|p| rest.starts_with(p))
    {
        match rest[prefix.len()..].find('[') {
            Some(n) => (start + prefix.len(), n),
            None => return false,
        }
    } else {
        return false;
    };
    let written = &line[from..from + len];
    if written != old && written.strip_prefix('#') != Some(old) {
        return false;
    }
    line.replace_range(from..from + len, new);
    true
}

/// ほかの正本のファイルがあるノードの `index.adoc` の「== 要件」を `requirements.adoc` に移す。
/// 1 回に 1 つのノードだけ移す。
fn move_requirements(ws: &Workspace) -> Edits {
    let mut edits = Edits::default();
    for node in &ws.nodes {
        if !crate::SPEC_FILES[1..].iter().any(|f| node.has_file(f)) {
            continue;
        }
        let Some(index) = ws.document(&node.file_path("index.adoc")) else {
            continue;
        };
        let Some(h) = index
            .sections
            .iter()
            .position(|s| s.level == 1 && s.title.trim() == REQUIREMENTS_SECTION)
        else {
            continue;
        };
        // 節は、見出しの前の `[#id]` などの行から、次の節の最初の行の前まで。
        let first = index.sections[h].start_line;
        let start = index.sections[h].pos.line;
        let total = index.source.lines().count();
        let end = index.sections[h + 1..]
            .iter()
            .find(|s| s.level <= 1)
            .map_or(total, |s| s.start_line - 1);
        let moved: Vec<&str> = index
            .requirements()
            .filter(|(_, e)| e.pos.line > start && e.pos.line <= end)
            .map(|(id, _)| id)
            .collect();
        if moved.is_empty() {
            continue;
        }
        let req_path = node.file_path("requirements.adoc");

        // 移す要件を指す、正本と文書の置き場の文書の参照を書き換える。
        for doc in ws.documents.iter().chain(ws.place_documents()) {
            let mut refs: Vec<_> = doc
                .references
                .iter()
                .filter(|r| r.kind == ReferenceKind::Xref)
                .collect();
            refs.sort_by_key(|r| std::cmp::Reverse(r.pos));
            for r in refs {
                let anchor = match target_of(doc, r) {
                    Target::Spec {
                        path,
                        anchor: Some(a),
                    } if path == index.path => a,
                    Target::SameDocument(a)
                        if doc.path == index.path && (r.pos.line < first || r.pos.line > end) =>
                    {
                        a
                    }
                    _ => continue,
                };
                if !moved.contains(&anchor.as_str()) {
                    continue;
                }
                let new = format!("{}#{anchor}", relative(&doc.path, &req_path));
                let lines = edits.lines(doc);
                if let Some(line) = lines.get_mut(r.pos.line - 1)
                    && replace_target(line, r.pos.col, &r.target, &new)
                {
                    edits.record(
                        &doc.path,
                        r.pos,
                        BROKEN_ANCHOR,
                        format!("参照の先を `{new}` に書き換えた"),
                    );
                }
            }
        }

        let mut index_lines = edits.lines(index).clone();
        let mut body: Vec<String> = index_lines[start..end].to_vec();
        for s in &index.sections {
            if s.pos.line > start && s.pos.line <= end {
                let line = &mut body[s.pos.line - start - 1];
                if line.starts_with("==") {
                    line.remove(0);
                }
            }
        }
        trim_blank(&mut body);
        index_lines.drain(first - 1..end);
        join_blank_at(&mut index_lines, first - 1);
        trim_trailing_blank(&mut index_lines);
        edits.files.insert(index.path.clone(), index_lines);

        let req_lines = match ws.document(&req_path) {
            Some(req) => {
                let mut lines = edits.lines(req).clone();
                trim_trailing_blank(&mut lines);
                lines.push(String::new());
                lines.extend(body);
                lines
            }
            None => {
                let title = index
                    .title
                    .as_ref()
                    .map_or("要件".to_string(), |t| format!("{}の要件", t.0));
                let mut lines = vec![
                    format!("= {title}"),
                    format!(":description: {title}"),
                    ":toc: left".to_string(),
                    String::new(),
                ];
                lines.extend(body);
                lines
            }
        };
        if ws.document(&req_path).is_none() && index.crlf {
            edits.crlf.insert(req_path.clone());
        }
        edits.files.insert(req_path.clone(), req_lines);
        edits.record(
            &index.path,
            Pos::new(start, 1),
            REQUIREMENTS_IN_INDEX,
            format!("「== 要件」の節を `{}` に移した", spec_path(&req_path)),
        );
        return edits;
    }
    edits
}

/// 参照の先の文書が移ったことが分かるとき、参照のパスを書き換える。
fn moved_references(ws: &Workspace) -> Edits {
    let homes = requirement_homes(ws);
    let mut edits = Edits::default();
    for doc in ws.documents.iter().chain(ws.place_documents()) {
        let mut refs: Vec<_> = doc
            .references
            .iter()
            .filter(|r| r.kind == ReferenceKind::Xref)
            .collect();
        refs.sort_by_key(|r| std::cmp::Reverse(r.pos));
        for r in refs {
            let target = target_of(doc, r);
            let anchor = match &target {
                Target::Spec {
                    path,
                    anchor: Some(a),
                } => {
                    let found =
                        exists(ws, &target) && ws.document(path).is_some_and(|d| d.has_anchor(a));
                    if found {
                        continue;
                    }
                    a.clone()
                }
                Target::SameDocument(a) if !doc.has_anchor(a) => a.clone(),
                _ => continue,
            };
            let Some(home) = moved_home(&homes, &anchor) else {
                continue;
            };
            let new = if home == doc.path {
                format!("#{anchor}")
            } else {
                format!("{}#{anchor}", relative(&doc.path, home))
            };
            let rule = if exists(ws, &target) {
                BROKEN_ANCHOR
            } else {
                BROKEN_REFERENCE
            };
            let lines = edits.lines(doc);
            if let Some(line) = lines.get_mut(r.pos.line - 1)
                && replace_target(line, r.pos.col, &r.target, &new)
            {
                edits.record(
                    &doc.path,
                    r.pos,
                    rule,
                    format!("参照の先を `{new}` に書き換えた"),
                );
            }
        }
    }
    edits
}

/// 文書の頭の `:toc: left` が欠けていれば足す。
fn toc(ws: &Workspace) -> Edits {
    let mut edits = Edits::default();
    for doc in &ws.documents {
        let current = doc
            .attributes
            .iter()
            .find(|a| !a.in_body && a.name == "toc");
        match current {
            Some(a) if a.value.trim() == "left" => {}
            Some(a) => {
                let line = a.pos.line;
                edits.lines(doc)[line - 1] = ":toc: left".to_string();
                edits.record(
                    &doc.path,
                    a.pos,
                    TOC_RULE,
                    "目次の指定を `:toc: left` にした".to_string(),
                );
            }
            None => {
                let at = doc.header_end_line;
                edits.lines(doc).insert(at, ":toc: left".to_string());
                edits.record(
                    &doc.path,
                    Pos::new(at + 1, 1),
                    TOC_RULE,
                    "文書の頭に `:toc: left` を足した".to_string(),
                );
            }
        }
    }
    edits
}

/// `index.adoc` の「文書」と「ノード」のリンクを、足りないものを足し、なくなった先を消し、規約の順に並べる。
fn index_link_lists(ws: &Workspace) -> Edits {
    let mut edits = Edits::default();
    for node in &ws.nodes {
        node_index_links(ws, node, &mut edits);
    }
    edits
}

/// 1 つのノードの `index.adoc` の「文書」と「ノード」のリンクを直す。
pub(crate) fn node_index_links(ws: &Workspace, node: &owldex_model::Node, edits: &mut Edits) {
    let Some(plan) = index_links(ws, node) else {
        return;
    };
    let Some(doc) = ws.document(&plan.index_path) else {
        return;
    };
    let original: Vec<String> = doc.source.lines().map(str::to_string).collect();
    // 元の行の番号のまま、消す行と、元の行の前に入れる行を集め、最後に 1 度で組み直す。
    let mut removed: BTreeSet<usize> = BTreeSet::new();
    let mut inserted: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut fixed: Vec<(&str, Pos, String)> = vec![];
    for section in &plan.sections {
        let required = section.expected.iter().any(|e| e.required);
        if section.heading_line.is_none() && !required {
            continue;
        }
        let at_heading = Pos::new(section.heading_line.unwrap_or(1), 1);
        let mut section_fixed = vec![];
        // 残すリンクと足すリンクを、規約の順に並べる。同じ順位なら元の順を保つ。
        let mut kept = vec![];
        for item in &section.items {
            if item.exists {
                kept.push((section.rank(item), original[item.line - 1].clone()));
            } else {
                section_fixed.push((
                    BROKEN_REFERENCE,
                    format!(
                        "「{}」の節から、なくなった先へのリンク `{}` を消した",
                        section.title,
                        original[item.line - 1].trim()
                    ),
                ));
            }
        }
        // 規約で並べる先のリンクだけを、それらが占めていた位置の中で並べ直す。
        let mut ranked: Vec<(Option<usize>, String)> =
            kept.iter().filter(|(r, _)| r.is_some()).cloned().collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        let mut ranked = ranked.into_iter();
        let sorted: Vec<(Option<usize>, String)> = kept
            .iter()
            .map(|item| match item.0 {
                Some(_) => ranked.next().unwrap_or_else(|| item.clone()),
                None => item.clone(),
            })
            .collect();
        if sorted != kept {
            section_fixed.push((
                INDEX_LINK_ORDER,
                format!("「{}」の節のリンクを規約の順に並べ直した", section.title),
            ));
        }
        let mut desired = sorted;
        for (rank, e) in section.expected.iter().enumerate() {
            let linked = section
                .items
                .iter()
                .any(|i| i.target.as_deref() == Some(&e.path));
            if e.required && !linked {
                // 順位が後ろのリンクの前に入れる。なければ末尾に足す。
                let at = desired
                    .iter()
                    .position(|(k, _)| k.is_some_and(|k| k > rank))
                    .unwrap_or(desired.len());
                desired.insert(at, (Some(rank), format!("* xref:{}[{}]", e.rel, e.title)));
                section_fixed.push((
                    MISSING_INDEX_LINK,
                    format!("「{}」の節に `{}` へのリンクを足した", section.title, e.rel),
                ));
            }
        }
        let desired: Vec<String> = desired.into_iter().map(|(_, l)| l).collect();
        if section_fixed.is_empty() {
            continue;
        }
        fixed.extend(
            section_fixed
                .into_iter()
                .map(|(rule, message)| (rule, at_heading, message)),
        );
        match section.heading_line {
            Some(h) => match section.items.first() {
                Some(first) => {
                    removed.extend(section.items.iter().map(|i| i.line - 1));
                    inserted.entry(first.line - 1).or_default().extend(desired);
                }
                None => {
                    // 見出しの直後に入れる。後ろに本文が続くなら空行で分ける。
                    let mut block = vec![String::new()];
                    block.extend(desired);
                    if original.get(h).is_some_and(|l| !l.trim().is_empty()) {
                        block.push(String::new());
                    }
                    inserted.entry(h).or_default().extend(block);
                }
            },
            None => {
                let before = (section.title == "文書")
                    .then(|| plan.sections.iter().find(|s| s.title == "ノード"))
                    .flatten()
                    .and_then(|s| s.start_line);
                let mut block = vec![];
                let at = match before {
                    Some(line) => line - 1,
                    None => {
                        block.push(String::new());
                        original.len()
                    }
                };
                block.push(format!("== {}", section.title));
                block.push(String::new());
                block.extend(desired);
                if before.is_some() {
                    block.push(String::new());
                }
                inserted.entry(at).or_default().extend(block);
            }
        }
    }
    if fixed.is_empty() {
        return;
    }
    let mut lines = vec![];
    for i in 0..=original.len() {
        if let Some(block) = inserted.remove(&i) {
            if i == original.len() {
                trim_trailing_blank(&mut lines);
            }
            lines.extend(block);
        }
        if i < original.len() && !removed.contains(&i) {
            // 消した行の跡で空行が続くなら、1 行にまとめる。
            let after_removed = i > 0 && removed.contains(&(i - 1));
            let blank = original[i].trim().is_empty();
            if after_removed && blank && lines.last().is_some_and(|l: &String| l.trim().is_empty())
            {
                continue;
            }
            lines.push(original[i].clone());
        }
    }
    trim_trailing_blank(&mut lines);
    edits.files.insert(doc.path.clone(), lines);
    for (rule, pos, message) in fixed {
        edits.record(&doc.path, pos, rule, message);
    }
}

fn trim_blank(lines: &mut Vec<String>) {
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    trim_trailing_blank(lines);
}

fn trim_trailing_blank(lines: &mut Vec<String>) {
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
}

/// 行を取り除いた所で、前後の空行が続いたら 1 行にまとめる。
fn join_blank_at(lines: &mut Vec<String>, at: usize) {
    while at > 0
        && at < lines.len()
        && lines[at].trim().is_empty()
        && lines[at - 1].trim().is_empty()
    {
        lines.remove(at);
    }
}
