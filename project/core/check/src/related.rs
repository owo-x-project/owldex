//! 変わったファイルにかかる問題を、検査の結果から取り出す。編集の直後の検査と、移したあとの検査が使う。

use std::collections::BTreeSet;

use owldex_model::{Workspace, code_refs::CodeRefs, parent, split_place, worktree_path};

use crate::{
    Finding,
    paths::{Target, target_of},
    refs::requirement_homes,
    spec_path,
};

/// `findings` から、`changed`（リポジトリの直下からのパス）のファイルと、それを参照するファイルの問題を取り出す。
///
/// 参照するファイルは、変わった文書を xref、include、画像で指す正本の文書と、変わった文書の要件を
/// `owldex-test:` か `owldex-impl:` で指すコードのファイルとする。要件が消えたときも拾えるよう、
/// コードのコメントは、指す ID の前半が変わった文書のノードと合うものも含める。
/// 変わった文書のノードのディレクトリそのものにかかる問題（`index.adoc` がないなど）も含める。
pub fn related(
    ws: &Workspace,
    code: &CodeRefs,
    findings: &[Finding],
    changed: &[String],
) -> Vec<Finding> {
    let changed: BTreeSet<&str> = changed.iter().map(String::as_str).collect();
    let mut paths: BTreeSet<String> = changed.iter().map(|p| p.to_string()).collect();

    // 変わった正本のファイルの、`docs/specs/` からのパスと、そのノードの ID の前半。
    let spec_changed: Vec<&str> = changed
        .iter()
        .filter_map(|p| p.strip_prefix("docs/specs/"))
        .collect();
    let mut prefixes: BTreeSet<String> = BTreeSet::new();
    for p in &spec_changed {
        let node = parent(p);
        paths.insert(spec_path(node));
        prefixes.insert(node.replace('/', "."));
    }

    // 正本の文書と文書の置き場の文書のうち、変わった文書を指すもの。
    for doc in ws.documents.iter().chain(ws.place_documents()) {
        let points_at_changed = doc.references.iter().any(|r| match target_of(doc, r) {
            Target::Spec { path, .. } => changed.contains(spec_path(&path).as_str()),
            Target::Outside(path)
                if split_place(&path).is_some_and(|(place, _)| ws.place(place).is_some()) =>
            {
                changed.contains(worktree_path(&path).as_str())
            }
            _ => false,
        });
        if points_at_changed {
            paths.insert(worktree_path(&doc.path));
        }
    }

    let homes = requirement_homes(ws);
    for r in code.iter() {
        let home_changed = homes
            .get(&r.id)
            .is_some_and(|hs| hs.iter().any(|h| changed.contains(spec_path(h).as_str())));
        let head = r.id.rsplit_once('.').map_or("", |(h, _)| h);
        let in_changed_node = !homes.contains_key(&r.id) && prefixes.contains(head);
        if home_changed || in_changed_node {
            paths.insert(r.path.clone());
        }
    }

    findings
        .iter()
        .filter(|f| paths.contains(&f.path))
        .cloned()
        .collect()
}
