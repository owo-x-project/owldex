//! ノードと文書を、参照ごと移す。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use owldex_model::{
    Document, ReferenceKind, Workspace,
    code_refs::CodeRefs,
    join, parent,
    paths::{normalize, relative},
};

use crate::{
    fix::{Edits, node_index_links, replace_target},
    paths::{Target, target_of},
    refs::index_links,
    spec_path,
};

/// 移せなかったときの誤り。断ったときは、何も変えていない。
#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    #[error(transparent)]
    Model(#[from] owldex_model::Error),
    #[error("{0}")]
    Refused(String),
    #[error("{path} を書けない: {source}")]
    Write {
        path: String,
        source: std::io::Error,
    },
}

/// 移した結果。パスはリポジトリの直下から。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoveOutcome {
    pub from: String,
    pub to: String,
    /// 移したファイルの、移した先のパス。
    pub moved: Vec<String>,
    /// 中身を書き換えたファイル。移したファイルは移した先のパスで示す。
    pub rewritten: Vec<String>,
}

impl MoveOutcome {
    /// 移したファイルと、書き換えたファイル。移したあとの検査で、変わったファイルとして扱う。
    pub fn changed(&self) -> Vec<String> {
        let set: BTreeSet<&String> = self.moved.iter().chain(&self.rewritten).collect();
        set.into_iter().cloned().collect()
    }
}

/// 移すもの。パスは `docs/specs/` から。
enum Moving {
    Node,
    Document,
}

/// `from` のノードか文書を `to` に移す（どちらもリポジトリの直下からのパス）。
/// 移したものの中の要件の ID、正本の中の参照のパスとアンカー、元の親と新しい親の `index.adoc` のリンク、
/// コードの `owldex-test:` と `owldex-impl:` のコメントの ID を書き換える。
/// `code` は `root` のコードからの参照。
/// `places` は文書の置き場の名前で、置き場の文書の中の、移したものへの参照も書き換える。
pub fn move_path(
    root: &Path,
    code: &CodeRefs,
    from: &str,
    to: &str,
    places: &[String],
) -> Result<MoveOutcome, MoveError> {
    let refuse = |m: String| Err(MoveError::Refused(m));
    let ws = Workspace::load_with_places(root, places)?;
    let from = from.trim_end_matches('/');
    let to = to.trim_end_matches('/');
    let (Some(src), Some(dst)) = (in_specs(from), in_specs(to)) else {
        return refuse(format!(
            "`docs/specs/` の中のノードか文書しか移せない: `{from}` から `{to}`"
        ));
    };
    if !ws.has_specs {
        return refuse("`docs/specs/` がない".to_string());
    }
    let moving = if ws.node(&src).is_some() {
        Moving::Node
    } else if ws.document(&src).is_some() {
        Moving::Document
    } else if ws.exists(&src) {
        return refuse(format!("`{from}` はノードでも文書でもない"));
    } else {
        return refuse(format!("移す元 `{from}` がない"));
    };
    if dst == src || dst.starts_with(&format!("{src}/")) {
        return refuse(format!("`{from}` をそれ自身の中に移せない"));
    }
    if ws.specs_dir().join(&dst).exists() {
        return refuse(format!("移す先 `{to}` が既にある"));
    }
    if ws.node(parent(&dst)).is_none() {
        return refuse(format!(
            "移す先の親のノード `{}` がない",
            spec_path(parent(&dst))
        ));
    }

    let map = |p: &str| -> Option<String> {
        match moving {
            Moving::Node => {
                if p == src {
                    Some(dst.clone())
                } else {
                    p.strip_prefix(&format!("{src}/"))
                        .map(|rest| format!("{dst}/{rest}"))
                }
            }
            Moving::Document => (p == src).then(|| dst.clone()),
        }
    };

    // 移したものの中の要件の ID。前半がファイルの場所と合うものだけを、新しい場所に合わせる。
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    for doc in &ws.documents {
        let Some(new_path) = map(&doc.path) else {
            continue;
        };
        let old_prefix = parent(&doc.path).replace('/', ".");
        let new_prefix = parent(&new_path).replace('/', ".");
        for (id, _) in doc.requirements() {
            let (head, name) = id.rsplit_once('.').unwrap_or(("", id));
            if head == old_prefix && old_prefix != new_prefix {
                let new_id = if new_prefix.is_empty() {
                    name.to_string()
                } else {
                    format!("{new_prefix}.{name}")
                };
                ids.insert(id.to_string(), new_id);
            }
        }
    }

    // 元の親の `index.adoc` の、移したものへのリンクの行。書き換えずに消す。
    let moved_index = match moving {
        Moving::Node => join(&src, "index.adoc"),
        Moving::Document => src.clone(),
    };
    let old_parent = ws.node(parent(&src)).expect("移す元の親のノードはある");
    let mut dropped: BTreeSet<usize> = BTreeSet::new();
    if let Some(plan) = index_links(&ws, old_parent) {
        for section in &plan.sections {
            for item in &section.items {
                if item.target.as_deref() == Some(moved_index.as_str()) {
                    dropped.insert(item.line);
                }
            }
        }
    }
    let old_parent_index = old_parent.file_path("index.adoc");

    // 文書ごとに書き換える。キーは移した先の `docs/specs/` からのパス。
    let mut files: BTreeMap<String, (Vec<String>, bool)> = BTreeMap::new();
    for doc in ws.documents.iter().chain(ws.place_documents()) {
        let new_path = map(&doc.path).unwrap_or_else(|| doc.path.clone());
        let skip = if doc.path == old_parent_index {
            &dropped
        } else {
            &BTreeSet::new()
        };
        let (mut lines, mut changed) = rewrite_document(doc, &new_path, &map, &ids, skip);
        if doc.path == old_parent_index && !dropped.is_empty() {
            for line in dropped.iter().rev() {
                lines.remove(line - 1);
            }
            changed = true;
        }
        if changed {
            files.insert(new_path, (lines, doc.crlf));
        }
    }

    // コードのコメントの ID。
    let mut code_files: BTreeMap<String, String> = BTreeMap::new();
    for r in code.iter().filter(|r| ids.contains_key(&r.id)) {
        let text = match code_files.get(&r.path) {
            Some(t) => t.clone(),
            None => {
                std::fs::read_to_string(root.join(&r.path)).map_err(|source| MoveError::Write {
                    path: r.path.clone(),
                    source,
                })?
            }
        };
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        if let Some(line) = lines.get_mut(r.pos.line - 1)
            && let Some(start) = line.char_indices().nth(r.pos.col - 1).map(|(i, _)| i)
            && line[start..].starts_with(r.id.as_str())
        {
            line.replace_range(start..start + r.id.len(), &ids[&r.id]);
        }
        code_files.insert(r.path.clone(), lines.join("\n"));
    }

    // ここから書く。
    let specs = ws.specs_dir();
    std::fs::rename(specs.join(&src), specs.join(&dst)).map_err(|source| MoveError::Write {
        path: spec_path(&src),
        source,
    })?;
    let mut rewritten: BTreeSet<String> = BTreeSet::new();
    for (path, (lines, crlf)) in &files {
        write_lines(&specs.join(path), lines, *crlf, path)?;
        rewritten.insert(spec_path(path));
    }
    for (path, text) in &code_files {
        std::fs::write(root.join(path), text).map_err(|source| MoveError::Write {
            path: path.clone(),
            source,
        })?;
        rewritten.insert(path.clone());
    }

    // 新しい親の `index.adoc` に、移したものへのリンクを足す。
    let ws = Workspace::load(root)?;
    if let Some(new_parent) = ws.node(parent(&dst)) {
        let mut edits = Edits::default();
        node_index_links(&ws, new_parent, &mut edits);
        for (path, lines) in &edits.files {
            let crlf = ws.document(path).is_some_and(|d| d.crlf);
            write_lines(&specs.join(path), lines, crlf, path)?;
            rewritten.insert(spec_path(path));
        }
    }

    let moved = ws
        .documents
        .iter()
        .map(|d| d.path.clone())
        .chain(
            ws.nodes
                .iter()
                .flat_map(|n| n.files.iter().map(|f| n.file_path(f))),
        )
        .filter(|p| p == &dst || p.starts_with(&format!("{dst}/")))
        .map(|p| spec_path(&p))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Ok(MoveOutcome {
        from: spec_path(&src),
        to: spec_path(&dst),
        moved,
        rewritten: rewritten.into_iter().collect(),
    })
}

/// リポジトリの直下からのパスが `docs/specs/` の中なら、`docs/specs/` からのパス。
fn in_specs(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let p = normalize("", &path).ok()?;
    let rest = p.strip_prefix("docs/specs/")?;
    (!rest.is_empty()).then(|| rest.to_string())
}

fn write_lines(full: &Path, lines: &[String], crlf: bool, path: &str) -> Result<(), MoveError> {
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut text = lines.join(eol);
    text.push_str(eol);
    std::fs::write(full, text).map_err(|source| MoveError::Write {
        path: spec_path(path),
        source,
    })
}

/// 1 つの文書の、要件の ID と参照を書き換えた行と、変わったか。
/// `skip` の行の参照は書き換えない。
fn rewrite_document(
    doc: &Document,
    new_path: &str,
    map: &dyn Fn(&str) -> Option<String>,
    ids: &BTreeMap<String, String>,
    skip: &BTreeSet<usize>,
) -> (Vec<String>, bool) {
    let self_moved = new_path != doc.path;
    let mut lines: Vec<String> = doc.source.lines().map(str::to_string).collect();
    let mut changed = false;

    if self_moved {
        for (id, entry) in doc.requirements() {
            let Some(new_id) = ids.get(id) else {
                continue;
            };
            if let Some(line) = lines.get_mut(entry.pos.line - 1) {
                let old = format!("[[{id}");
                if let Some(at) = line.find(&old)
                    && line[at + old.len()..].starts_with([']', ','])
                {
                    line.replace_range(at + 2..at + old.len(), new_id);
                    changed = true;
                }
            }
        }
    }

    let mut refs: Vec<_> = doc.references.iter().collect();
    refs.sort_by_key(|r| std::cmp::Reverse(r.pos));
    for r in refs {
        if skip.contains(&r.pos.line) {
            continue;
        }
        let (written_path, anchor) = r.split_target();
        let (new_written_path, target_moved) = match target_of(doc, r) {
            Target::External => continue,
            Target::SameDocument(_) => (String::new(), self_moved),
            Target::Spec { path, .. } => {
                let target_new = map(&path);
                let moved = target_new.is_some();
                let target_new = target_new.unwrap_or(path);
                let p = if resolves_to(new_path, written_path, r.kind, &target_new) {
                    written_path.to_string()
                } else {
                    relative(new_path, &target_new)
                };
                (p, moved)
            }
            Target::Outside(p) => {
                if !self_moved {
                    continue;
                }
                // `docs/specs/` の外は、リポジトリの直下からのパスで計算する。
                let Ok(full) = normalize("docs/specs", &p) else {
                    continue;
                };
                let new_full = format!("docs/specs/{new_path}");
                let rel = relative(&new_full, &full);
                (rel, false)
            }
        };
        let new_anchor = anchor.map(|a| match ids.get(a) {
            Some(n) if target_moved => n.as_str(),
            _ => a,
        });
        let new_target = match (new_written_path.is_empty(), new_anchor) {
            (true, Some(a)) if r.target.starts_with('#') => format!("#{a}"),
            (true, Some(a)) => a.to_string(),
            (true, None) => continue,
            (false, Some(a)) => format!("{new_written_path}#{a}"),
            (false, None) => new_written_path,
        };
        if new_target == r.target {
            continue;
        }
        // ブロックの画像は、位置が見出しや属性の行を指すことがあるので、続く数行も探す。
        let last = if r.kind == ReferenceKind::Image {
            r.pos.line + 5
        } else {
            r.pos.line
        };
        for n in r.pos.line..=last.min(lines.len()) {
            let col = if n == r.pos.line { r.pos.col } else { 1 };
            if replace_target(&mut lines[n - 1], col, &r.target, &new_target) {
                changed = true;
                break;
            }
        }
    }
    (lines, changed)
}

/// 書かれたパスを `doc` の場所から読んだ先が、`target`（`docs/specs/` からのパス）か。
fn resolves_to(doc: &str, written: &str, kind: ReferenceKind, target: &str) -> bool {
    let last = written.rsplit('/').next().unwrap_or(written);
    let written = if kind == ReferenceKind::Xref && !last.contains('.') {
        format!("{written}.adoc")
    } else {
        written.to_string()
    };
    normalize(parent(doc), &written).is_ok_and(|p| p == target)
}
