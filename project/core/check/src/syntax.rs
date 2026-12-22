//! 構文の検査。パーサーの警告、タイトル、属性。

use owldex_model::{Pos, WarningKind, Workspace};

use crate::{CORE_ATTRIBUTES, Finding, Registry, spec_path};

pub const TOC_RULE: &str = "toc-left";

pub fn check(ws: &Workspace, registry: &Registry, out: &mut Vec<Finding>) {
    // 置き場の文書は、パーサーの警告とタイトルだけを確かめる。属性は置き場のプラグインが確かめる。
    for doc in ws.place_documents() {
        let path = spec_path(&doc.path);
        for w in &doc.warnings {
            if w.kind != WarningKind::Other {
                continue;
            }
            out.push(Finding::error(
                path.clone(),
                w.pos,
                "parser-warning",
                format!("パーサーの警告: {}", w.message),
            ));
        }
        if doc.title.is_none() {
            out.push(Finding::error(
                path.clone(),
                Pos::new(1, 1),
                "missing-title",
                "文書の頭に `= タイトル` がない".to_string(),
            ));
        }
    }
    for doc in &ws.documents {
        let path = spec_path(&doc.path);
        for w in &doc.warnings {
            // 参照の先と要件の ID の重なりは、参照と ID の規則で示す。
            let covered = match &w.kind {
                WarningKind::UnresolvedReference => true,
                // 要件どうしの重なりは duplicate-id で示す。要件とほかのアンカーの重なりはここで示す。
                WarningKind::DuplicateId(id) => {
                    doc.requirements().filter(|(r, _)| r == id).count() > 1
                }
                WarningKind::Other => false,
            };
            if covered {
                continue;
            }
            out.push(Finding::error(
                path.clone(),
                w.pos,
                "parser-warning",
                format!("パーサーの警告: {}", w.message),
            ));
        }
        if doc.title.is_none() {
            out.push(Finding::error(
                path.clone(),
                Pos::new(1, 1),
                "missing-title",
                "文書の頭に `= タイトル` がない".to_string(),
            ));
        }
        for (what, pos) in &doc.header_lines {
            out.push(Finding::error(
                path.clone(),
                *pos,
                "disallowed-header-line",
                format!("文書の頭に{what}は書けない。書けるのはタイトル、説明、目次の指定と、有効なプラグインが宣言した属性だけ"),
            ));
        }
        for attr in &doc.attributes {
            let allowed = CORE_ATTRIBUTES.contains(&attr.name.as_str())
                || registry.attributes.iter().any(|a| a == &attr.name);
            if !allowed || (attr.in_body && CORE_ATTRIBUTES.contains(&attr.name.as_str())) {
                out.push(Finding::error(
                    path.clone(),
                    attr.pos,
                    "disallowed-attribute",
                    format!(
                        "属性 `{}` は書けない。文書の頭に書けるのはタイトル、説明、目次の指定と、有効なプラグインが宣言した属性だけ",
                        attr.name
                    ),
                ));
            }
        }
        let toc = doc
            .attributes
            .iter()
            .find(|a| !a.in_body && a.name == "toc");
        match toc {
            Some(a) if a.value.trim() == "left" => {}
            Some(a) => out.push(Finding::error(
                path.clone(),
                a.pos,
                TOC_RULE,
                "目次の指定は `:toc: left` とする".to_string(),
            )),
            None => out.push(Finding::error(
                path.clone(),
                doc.title
                    .as_ref()
                    .map_or(Pos::new(1, 1), |t| Pos::new(t.1.line, 1)),
                TOC_RULE,
                "文書の頭に `:toc: left` がない".to_string(),
            )),
        }
    }
}
