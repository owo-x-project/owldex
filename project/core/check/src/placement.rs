//! 配置の検査。`docs/` の直下、`docs/specs/` の中のファイル名、ノードの名前。

use owldex_model::{Pos, Workspace, join};

use crate::{Finding, Registry, SPEC_FILES, spec_path};

pub fn check(ws: &Workspace, registry: &Registry, out: &mut Vec<Finding>) {
    for entry in &ws.top_level {
        if !entry.is_dir && entry.name != "owldex.toml" {
            out.push(Finding::error(
                format!("docs/{}", entry.name),
                Pos::new(1, 1),
                "unknown-top-level-file",
                "`docs/` の直下に置けるファイルは `owldex.toml` だけ".to_string(),
            ));
        }
    }
    if !ws.has_specs {
        out.push(Finding::error(
            "docs".to_string(),
            Pos::new(1, 1),
            "missing-specs",
            "`docs/specs/` がない".to_string(),
        ));
        return;
    }

    for node in &ws.nodes {
        for child in &node.children {
            if !is_name(child) {
                out.push(Finding::error(
                    spec_path(&join(&node.path, child)),
                    Pos::new(1, 1),
                    "node-name",
                    format!(
                        "ノードの名前 `{child}` は、小文字の英字と数字をハイフンでつないだ形にする"
                    ),
                ));
            }
        }
        for file in &node.files {
            if SPEC_FILES.contains(&file.as_str()) {
                continue;
            }
            match registry.attached_name(file) {
                Some(name) if is_name(name) => {}
                Some(name) => out.push(Finding::error(
                    spec_path(&node.file_path(file)),
                    Pos::new(1, 1),
                    "attached-file-name",
                    format!(
                        "付随ファイルの名前 `{name}` は、小文字の英字と数字をハイフンでつないだ形にする"
                    ),
                )),
                None => out.push(Finding::error(
                    spec_path(&node.file_path(file)),
                    Pos::new(1, 1),
                    "unknown-file",
                    format!(
                        "`{file}` は正本の 4 種類のファイルでも、有効なプラグインが登録した付随ファイルの形でもない"
                    ),
                )),
            }
        }
    }
}

/// 小文字の英字と数字を、ハイフンでつないだ名前か。
pub fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}
