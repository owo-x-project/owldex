//! 判断のいらない問題を直す。

use std::{collections::BTreeMap, path::Path};

use owldex_model::{Document, Pos, ReferenceKind, Workspace};

use crate::{
    Finding, Registry, check,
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
struct Edits {
    files: BTreeMap<String, Vec<String>>,
    fixed: Vec<Finding>,
}

impl Edits {
    fn lines<'a>(&'a mut self, doc: &Document) -> &'a mut Vec<String> {
        self.files
            .entry(doc.path.clone())
            .or_insert_with(|| doc.source.lines().map(str::to_string).collect())
    }

    fn record(&mut self, path: &str, pos: Pos, rule: &str, message: String) {
        self.fixed
            .push(Finding::error(spec_path(path), pos, rule, message));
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

/// `root` の下の `docs/` の、判断のいらない問題を直す。
pub fn fix(root: &Path, registry: &Registry) -> Result<FixOutcome, Error> {
    let mut fixed = vec![];
    // 直すたびに読み直す。直しが互いに作り出し合わないので、回数は小さく収まる。
    for _ in 0..1000 {
        let ws = Workspace::load(root)?;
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
        for (path, lines) in &edits.files {
            let full = ws.specs_dir().join(path);
            let mut text = lines.join("\n");
            text.push('\n');
            std::fs::write(&full, text).map_err(|source| Error::Write {
                path: spec_path(path),
                source,
            })?;
        }
        fixed.extend(edits.fixed);
    }
    let remaining = check(&Workspace::load(root)?, registry);
    Ok(FixOutcome { fixed, remaining })
}

/// 参照の対象の文字列を、行の中の `col` の桁から探して置き換える。
fn replace_target(line: &mut String, col: usize, old: &str, new: &str) -> bool {
    let start = line
        .char_indices()
        .nth(col.saturating_sub(1))
        .map_or(line.len(), |(i, _)| i);
    match line[start..].find(old) {
        Some(i) => {
            line.replace_range(start + i..start + i + old.len(), new);
            true
        }
        None => false,
    }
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
        let start = index.sections[h].pos.line;
        let total = index.source.lines().count();
        let end = index.sections[h + 1..]
            .iter()
            .find(|s| s.level <= 1)
            .map_or(total, |s| s.pos.line - 1);
        let moved: Vec<&str> = index
            .requirements()
            .filter(|(_, e)| e.pos.line > start && e.pos.line <= end)
            .map(|(id, _)| id)
            .collect();
        if moved.is_empty() {
            continue;
        }
        let req_path = node.file_path("requirements.adoc");

        // 移す要件を指す参照を書き換える。
        for doc in &ws.documents {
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
                        if doc.path == index.path && (r.pos.line < start || r.pos.line > end) =>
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
        index_lines.drain(start - 1..end);
        join_blank_at(&mut index_lines, start - 1);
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
    for doc in &ws.documents {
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
        let Some(plan) = index_links(ws, node) else {
            continue;
        };
        let Some(doc) = ws.document(&plan.index_path) else {
            continue;
        };
        let original: Vec<String> = doc.source.lines().map(str::to_string).collect();
        let mut lines = original.clone();
        let mut fixed: Vec<(&str, Pos, String)> = vec![];
        // 下の節から直し、上の節の行の番号を変えない。
        for section in plan.sections.iter().rev() {
            if section.heading_line.is_none() && section.expected.is_empty() {
                continue;
            }
            let at_heading = Pos::new(section.heading_line.unwrap_or(1), 1);
            let mut section_fixed = vec![];
            let mut desired = vec![];
            for e in &section.expected {
                match section
                    .items
                    .iter()
                    .find(|i| i.target.as_deref() == Some(&e.path))
                {
                    Some(item) => desired.push(original[item.line - 1].clone()),
                    None => {
                        desired.push(format!("* xref:{}[{}]", e.rel, e.title));
                        section_fixed.push((
                            MISSING_INDEX_LINK,
                            format!("「{}」の節に `{}` へのリンクを足した", section.title, e.rel),
                        ));
                    }
                }
            }
            for item in &section.items {
                let expected = section
                    .expected
                    .iter()
                    .any(|e| item.target.as_deref() == Some(&e.path));
                if expected {
                    continue;
                }
                if item.exists {
                    desired.push(original[item.line - 1].clone());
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
            if section.first_out_of_order().is_some() {
                section_fixed.push((
                    INDEX_LINK_ORDER,
                    format!("「{}」の節のリンクを規約の順に並べ直した", section.title),
                ));
            }
            let current: Vec<String> = section
                .items
                .iter()
                .map(|i| original[i.line - 1].clone())
                .collect();
            if desired == current {
                continue;
            }
            fixed.extend(
                section_fixed
                    .into_iter()
                    .map(|(rule, message)| (rule, at_heading, message)),
            );
            match section.heading_line {
                Some(h) => {
                    let at = section.items.first().map_or(h, |i| i.line - 1);
                    for item in section.items.iter().rev() {
                        lines.remove(item.line - 1);
                    }
                    if section.items.is_empty() {
                        let mut block = vec![String::new()];
                        block.extend(desired);
                        lines.splice(h..h, block);
                    } else {
                        lines.splice(at..at, desired);
                    }
                }
                None => {
                    let mut block = vec![format!("== {}", section.title), String::new()];
                    block.extend(desired);
                    block.push(String::new());
                    let before = (section.title == "文書")
                        .then(|| plan.sections.iter().find(|s| s.title == "ノード"))
                        .flatten()
                        .and_then(|s| s.heading_line);
                    match before {
                        Some(line) => {
                            lines.splice(line - 1..line - 1, block);
                        }
                        None => {
                            trim_trailing_blank(&mut lines);
                            lines.push(String::new());
                            lines.extend(block);
                        }
                    }
                }
            }
        }
        if lines != original {
            trim_trailing_blank(&mut lines);
            edits.files.insert(doc.path.clone(), lines);
            for (rule, pos, message) in fixed {
                edits.record(&doc.path, pos, rule, message);
            }
        }
    }
    edits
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
