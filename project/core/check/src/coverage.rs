//! 反映の検査。次の段階に入った要件が、その段階に反映されているか。

use std::collections::BTreeSet;

use owldex_model::{
    Workspace,
    code_refs::{CodeRefKind, CodeRefs},
    parent,
};

use crate::{
    Finding,
    paths::{Target, target_of},
    spec_path,
};

pub const UNDESIGNED_REQUIREMENT: &str = "undesigned-requirement";
pub const UNTESTED_REQUIREMENT: &str = "untested-requirement";

// owldex-impl: check.coverage
pub fn check(ws: &Workspace, code: &CodeRefs, out: &mut Vec<Finding>) {
    // 設計の文書が xref で指す（文書, アンカー）。
    let mut designed: BTreeSet<(String, String)> = BTreeSet::new();
    for doc in &ws.documents {
        if !matches!(doc.file_name(), "design.adoc" | "architecture.adoc") {
            continue;
        }
        for r in &doc.references {
            match target_of(doc, r) {
                Target::Spec {
                    path,
                    anchor: Some(a),
                } => {
                    designed.insert((path, a));
                }
                Target::SameDocument(a) => {
                    designed.insert((doc.path.clone(), a));
                }
                _ => {}
            }
        }
    }

    let implemented: BTreeSet<&str> = code
        .iter()
        .filter(|r| r.kind == CodeRefKind::Impl)
        .map(|r| r.id.as_str())
        .collect();
    let tested: BTreeSet<&str> = code.tests().map(|r| r.id.as_str()).collect();

    for doc in &ws.documents {
        let node = ws.node(parent(&doc.path));
        let has_design = node.is_some_and(|n| n.has_file("design.adoc"));
        for (id, entry) in doc.requirements() {
            if has_design && !designed.contains(&(doc.path.clone(), id.to_string())) {
                out.push(Finding::suggestion(
                    spec_path(&doc.path),
                    entry.pos,
                    UNDESIGNED_REQUIREMENT,
                    format!(
                        "要件 `{id}` を `design.adoc` か `architecture.adoc` から参照していない。設計で足すことがなければ「要件のとおりに作るもの」の節に並べる"
                    ),
                ));
            }
            if implemented.contains(id) && !tested.contains(id) {
                out.push(Finding::suggestion(
                    spec_path(&doc.path),
                    entry.pos,
                    UNTESTED_REQUIREMENT,
                    format!("要件 `{id}` は `owldex-impl:` で実装から指されているが、`owldex-test:` で指すテストがない"),
                ));
            }
        }
    }
}
