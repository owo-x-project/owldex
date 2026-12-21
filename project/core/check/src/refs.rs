//! 参照の検査。参照の先、`index.adoc` のリンク、孤立した文書と付随ファイル。

use std::collections::{BTreeMap, BTreeSet};

use owldex_model::{
    Document, Node, Pos, ReferenceKind, Workspace, code_refs::CodeRefs, join, split_place,
};

use crate::{
    Finding, Registry, SPEC_FILES,
    paths::{Target, exists, target_of},
    spec_path,
};

pub const BROKEN_REFERENCE: &str = "broken-reference";
pub const BROKEN_ANCHOR: &str = "broken-anchor";
pub const MISSING_INDEX_LINK: &str = "missing-index-link";
pub const INDEX_LINK_ORDER: &str = "index-link-order";
pub const BROKEN_CODE_REFERENCE: &str = "broken-code-reference";
pub const INCLUDE_TAG: &str = "include-tag";
pub const PLACE_REFERENCE: &str = "place-reference";

/// コードの `owldex-test:` と `owldex-impl:` のコメントが指す要件があるか。
pub fn check_code(ws: &Workspace, code: &CodeRefs, out: &mut Vec<Finding>) {
    let homes = requirement_homes(ws);
    for r in code.iter() {
        if !homes.contains_key(&r.id) {
            out.push(Finding::error(
                r.path.clone(),
                r.pos,
                BROKEN_CODE_REFERENCE,
                format!("`{}` が指す要件 `{}` がない", r.kind.marker(), r.id),
            ));
        }
    }
}

pub fn check(ws: &Workspace, registry: &Registry, out: &mut Vec<Finding>) {
    let requirement_homes = requirement_homes(ws);
    for doc in &ws.documents {
        check_references(ws, doc, &requirement_homes, out);
        for r in &doc.references {
            if let Target::Outside(p) = target_of(doc, r)
                && let Some((place, _)) = split_place(&p)
                && ws.place(place).is_some()
            {
                out.push(Finding::error(
                    spec_path(&doc.path),
                    r.pos,
                    PLACE_REFERENCE,
                    format!(
                        "正本から文書の置き場の `{}` を指さない。正本は置き場がなくても読めるように書く",
                        spec_path(&p)
                    ),
                ));
            }
        }
    }
    for doc in ws.place_documents() {
        check_references(ws, doc, &requirement_homes, out);
    }

    for node in &ws.nodes {
        if !node.has_file("index.adoc") {
            out.push(Finding::error(
                spec_path(&node.path),
                Pos::new(1, 1),
                "missing-index",
                "ノードに `index.adoc` がない".to_string(),
            ));
            continue;
        }
        let Some(plan) = index_links(ws, node) else {
            continue;
        };
        let path = spec_path(&node.file_path("index.adoc"));
        for section in &plan.sections {
            let at = Pos::new(section.heading_line.unwrap_or(1), 1);
            for e in section.expected.iter().filter(|e| e.required) {
                if !section
                    .items
                    .iter()
                    .any(|i| i.target.as_deref() == Some(&e.path))
                {
                    out.push(Finding::error(
                        path.clone(),
                        at,
                        MISSING_INDEX_LINK,
                        format!("「{}」の節に `{}` へのリンクがない", section.title, e.rel),
                    ));
                }
            }
            if let Some(line) = section.first_out_of_order() {
                out.push(Finding::error(
                    path.clone(),
                    Pos::new(line, 1),
                    INDEX_LINK_ORDER,
                    format!("「{}」の節のリンクが規約の順に並んでいない", section.title),
                ));
            }
        }
    }

    // ルートの index.adoc からたどって届く文書と、参照される付随ファイル。
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    let mut edges: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for doc in &ws.documents {
        for r in &doc.references {
            if let Target::Spec { path, .. } = target_of(doc, r) {
                if matches!(r.kind, ReferenceKind::Xref | ReferenceKind::Include)
                    && path.ends_with(".adoc")
                {
                    edges
                        .entry(doc.path.as_str())
                        .or_default()
                        .push(path.clone());
                }
                referenced.insert(path);
            }
        }
    }
    let mut reached: BTreeSet<String> = BTreeSet::new();
    let mut pending = vec!["index.adoc".to_string()];
    while let Some(p) = pending.pop() {
        if ws.document(&p).is_none() || !reached.insert(p.clone()) {
            continue;
        }
        if let Some(next) = edges.get(p.as_str()) {
            pending.extend(next.iter().cloned());
        }
    }
    for doc in &ws.documents {
        if !reached.contains(&doc.path) {
            out.push(Finding::error(
                spec_path(&doc.path),
                Pos::new(1, 1),
                "unreachable-document",
                "ルートの `index.adoc` からリンクをたどって届かない".to_string(),
            ));
        }
    }
    for node in &ws.nodes {
        for file in &node.files {
            if SPEC_FILES.contains(&file.as_str()) || registry.attached_name(file).is_none() {
                continue;
            }
            let p = node.file_path(file);
            if !referenced.contains(&p) {
                out.push(Finding::error(
                    spec_path(&p),
                    Pos::new(1, 1),
                    "unreferenced-attachment",
                    "どの正本からも参照されていない付随ファイル".to_string(),
                ));
            }
        }
    }
}

/// 1 つの文書の参照の先とアンカー、include のタグを確かめる。
fn check_references(
    ws: &Workspace,
    doc: &Document,
    requirement_homes: &BTreeMap<String, Vec<String>>,
    out: &mut Vec<Finding>,
) {
    let path = spec_path(&doc.path);
    for r in &doc.references {
        if r.kind == ReferenceKind::Include && !include_by_tag(doc, r.pos.line) {
            out.push(Finding::error(
                path.clone(),
                r.pos,
                INCLUDE_TAG,
                "include は、コードの中のタグで囲んだ範囲を `tag=` で指す".to_string(),
            ));
        }
        let target = target_of(doc, r);
        if !exists(ws, &target) {
            let shown = match &target {
                Target::Spec { path, .. } => path.clone(),
                Target::Outside(path) if split_place(path).is_some() => spec_path(path),
                Target::Outside(path) => path.clone(),
                _ => r.target.clone(),
            };
            let mut message = format!("参照の先 `{shown}` がない");
            if let Target::Spec {
                anchor: Some(a), ..
            } = &target
                && let Some(home) = moved_home(requirement_homes, a)
            {
                message = format!("{message}。`{a}` は `{home}` にある");
            }
            out.push(Finding::error(
                path.clone(),
                r.pos,
                BROKEN_REFERENCE,
                message,
            ));
            continue;
        }
        let (target_doc, anchor) = match &target {
            Target::SameDocument(a) => (Some(doc), a.as_str()),
            Target::Spec {
                path: p,
                anchor: Some(a),
            } => (ws.document(p), a.as_str()),
            // 置き場の文書のアンカー。
            Target::Outside(p) if r.kind == ReferenceKind::Xref => match r.split_target().1 {
                Some(a) => (ws.document(p), a),
                None => continue,
            },
            _ => continue,
        };
        let Some(target_doc) = target_doc else {
            continue;
        };
        if !target_doc.has_anchor(anchor) {
            let mut message = format!(
                "アンカー `{anchor}` が `{}` にない",
                spec_path(&target_doc.path)
            );
            if let Some(home) = moved_home(requirement_homes, anchor) {
                message = format!("{message}。`{home}` にある");
            }
            out.push(Finding::error(path.clone(), r.pos, BROKEN_ANCHOR, message));
        }
    }
}

/// 要件の ID と、それを持つ文書。
pub fn requirement_homes(ws: &Workspace) -> BTreeMap<String, Vec<String>> {
    let mut homes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for doc in &ws.documents {
        for (id, _) in doc.requirements() {
            homes
                .entry(id.to_string())
                .or_default()
                .push(doc.path.clone());
        }
    }
    homes
}

/// ID を持つ文書が 1 つに決まれば、そのパスを返す。
pub fn moved_home<'a>(homes: &'a BTreeMap<String, Vec<String>>, id: &str) -> Option<&'a str> {
    match homes.get(id).map(Vec::as_slice) {
        Some([only]) => Some(only.as_str()),
        _ => None,
    }
}

/// `index.adoc` の「文書」と「ノード」の節にあるべきリンクと、今あるリンク。
pub struct IndexLinks {
    pub index_path: String,
    pub sections: Vec<LinkSection>,
}

pub struct LinkSection {
    pub title: &'static str,
    pub heading_line: Option<usize>,
    /// 見出しの前の `[#id]` などの行を含めた、節の最初の行。
    pub start_line: Option<usize>,
    pub items: Vec<LinkItem>,
    pub expected: Vec<Expected>,
}

pub struct LinkItem {
    pub line: usize,
    /// 指す先の `docs/specs/` からのパス。
    pub target: Option<String>,
    pub exists: bool,
}

pub struct Expected {
    pub path: String,
    /// 必ず並べるものか。`index.adoc` 自身へのリンクは、あれば先頭に置くが、なくてもよい。
    pub required: bool,
    /// `index.adoc` から見た相対パス。
    pub rel: String,
    pub title: String,
}

impl LinkSection {
    /// 規約で並べる先なら、その順位。規約にない先は `None`。
    pub fn rank(&self, item: &LinkItem) -> Option<usize> {
        self.expected
            .iter()
            .position(|e| item.target.as_deref() == Some(&e.path))
    }

    /// 規約の順に並んでいない最初のリンクの行。規約にない先のリンクは、位置を問わない。
    pub fn first_out_of_order(&self) -> Option<usize> {
        let mut last = 0;
        for item in &self.items {
            let Some(rank) = self.rank(item) else {
                continue;
            };
            if rank < last {
                return Some(item.line);
            }
            last = rank;
        }
        None
    }
}

pub fn index_links(ws: &Workspace, node: &Node) -> Option<IndexLinks> {
    let index_path = node.file_path("index.adoc");
    let doc = ws.document(&index_path)?;
    let total_lines = doc.source.lines().count();
    let title_of = |p: &str, fallback: &str| {
        ws.document(p)
            .and_then(|d| d.title.as_ref().map(|t| t.0.clone()))
            .unwrap_or_else(|| fallback.to_string())
    };
    let docs: Vec<Expected> = SPEC_FILES
        .iter()
        .filter(|f| node.has_file(f))
        .map(|f| {
            let path = node.file_path(f);
            Expected {
                title: title_of(&path, f),
                rel: f.to_string(),
                required: *f != "index.adoc",
                path,
            }
        })
        .collect();
    let children: Vec<Expected> = node
        .children
        .iter()
        .filter_map(|c| {
            let path = join(&join(&node.path, c), "index.adoc");
            ws.document(&path)?;
            Some(Expected {
                required: true,
                title: title_of(&path, c),
                rel: format!("{c}/index.adoc"),
                path,
            })
        })
        .collect();

    let mut sections = vec![];
    for (title, expected) in [("文書", docs), ("ノード", children)] {
        let heading = doc
            .sections
            .iter()
            .position(|s| s.level == 1 && s.title.trim() == title);
        let heading_line = heading.map(|i| doc.sections[i].pos.line);
        let start_line = heading.map(|i| doc.sections[i].start_line);
        let end_line = heading
            .and_then(|i| {
                doc.sections[i + 1..]
                    .iter()
                    .find(|s| s.level <= 1)
                    .map(|s| s.start_line - 1)
            })
            .unwrap_or(total_lines);
        let mut items = vec![];
        if let Some(h) = heading_line {
            let lines: Vec<&str> = doc.source.lines().collect();
            for r in &doc.references {
                if r.kind != ReferenceKind::Xref || r.pos.line <= h || r.pos.line > end_line {
                    continue;
                }
                let text = lines.get(r.pos.line - 1).copied().unwrap_or("");
                if !(text.starts_with("* ") || text.starts_with("- ")) {
                    continue;
                }
                if items.iter().any(|i: &LinkItem| i.line == r.pos.line) {
                    continue;
                }
                let target = target_of(doc, r);
                let exists = exists(ws, &target);
                items.push(LinkItem {
                    line: r.pos.line,
                    target: match target {
                        Target::Spec { path, .. } => Some(path),
                        _ => None,
                    },
                    exists,
                });
            }
        }
        sections.push(LinkSection {
            title,
            heading_line,
            start_line,
            items,
            expected,
        });
    }
    Some(IndexLinks {
        index_path,
        sections,
    })
}

/// `line` 行目の include が、範囲をタグ（`tag=`）で指しているか。
fn include_by_tag(doc: &owldex_model::Document, line: usize) -> bool {
    doc.source
        .lines()
        .nth(line - 1)
        .and_then(|l| l.split_once('['))
        .is_some_and(|(_, attrs)| {
            attrs
                .trim_end()
                .trim_end_matches(']')
                .split(',')
                .any(|a| a.trim().starts_with("tag="))
        })
}
