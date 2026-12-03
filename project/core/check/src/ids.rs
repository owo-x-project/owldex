//! ID の検査。一意であること、形、場所、要件を書く所。

use std::collections::BTreeMap;

use owldex_model::{Pos, Workspace, parent};

use crate::{Finding, SPEC_FILES, placement::is_name, spec_path};

pub const REQUIREMENTS_IN_INDEX: &str = "requirements-in-index";
pub const REQUIREMENTS_SECTION: &str = "要件";

pub fn check(ws: &Workspace, out: &mut Vec<Finding>) {
    let mut seen: BTreeMap<&str, Vec<(&str, Pos)>> = BTreeMap::new();
    for doc in &ws.documents {
        for (id, entry) in doc.requirements() {
            seen.entry(id).or_default().push((&doc.path, entry.pos));
        }
    }
    for (id, places) in &seen {
        if places.len() < 2 {
            continue;
        }
        for (i, (path, pos)) in places.iter().enumerate() {
            let others: Vec<String> = places
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, (p, q))| format!("{}:{}", spec_path(p), q.line))
                .collect();
            out.push(Finding::error(
                spec_path(path),
                *pos,
                "duplicate-id",
                format!("ID `{id}` が {} にもある", others.join("、")),
            ));
        }
    }

    for doc in &ws.documents {
        let path = spec_path(&doc.path);
        let node_path = parent(&doc.path);
        let prefix = node_path.replace('/', ".");
        for (id, entry) in doc.requirements() {
            if !is_id(id) {
                out.push(Finding::error(
                    path.clone(),
                    entry.pos,
                    "id-form",
                    format!("ID `{id}` に使えるのは、小文字の英字、数字、ハイフン、ドットだけ"),
                ));
                continue;
            }
            let (head, name) = id.rsplit_once('.').unwrap_or(("", id));
            if head != prefix || !is_name(name) {
                let expected = if prefix.is_empty() {
                    "<名前>".to_string()
                } else {
                    format!("{prefix}.<名前>")
                };
                out.push(Finding::error(
                    path.clone(),
                    entry.pos,
                    "id-location",
                    format!("ID `{id}` がファイルの場所と合わない。`{expected}` の形にする"),
                ));
            }
        }

        match doc.file_name() {
            "requirements.adoc" => {
                for entry in doc.list_entries.iter().filter(|e| e.id.is_none()) {
                    out.push(Finding::error(
                        path.clone(),
                        entry.pos,
                        "missing-id",
                        "`requirements.adoc` の説明リストの項目に `[[<ID>]]` がない".to_string(),
                    ));
                }
            }
            "index.adoc" => {
                let node = ws.node(node_path);
                let others = node.is_some_and(|n| SPEC_FILES[1..].iter().any(|f| n.has_file(f)));
                for (_, entry) in doc.requirements() {
                    if others {
                        out.push(Finding::error(
                            path.clone(),
                            entry.pos,
                            REQUIREMENTS_IN_INDEX,
                            "ほかの正本のファイルがあるノードでは、要件を `requirements.adoc` に書く"
                                .to_string(),
                        ));
                    } else if entry.top_section.as_deref().map(str::trim)
                        != Some(REQUIREMENTS_SECTION)
                    {
                        out.push(Finding::error(
                            path.clone(),
                            entry.pos,
                            "requirement-outside-section",
                            "要件は「== 要件」の節の中に書く".to_string(),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

/// 小文字の英字、数字、ハイフン、ドットだけからなる ID か。
fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('.').all(|p| !p.is_empty())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}
