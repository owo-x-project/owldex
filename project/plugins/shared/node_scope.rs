//! 正本のノード範囲を扱う共通処理

pub const ROOT: &str = "docs/specs";

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

// ノードの名前の前方一致ではなく、ディレクトリの境界で判定する
pub fn contains(node: &str, owner: &str) -> bool {
    owner == node
        || owner
            .strip_prefix(node)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub fn section<'a>(node: &str, owner: &'a str) -> &'a str {
    let rest = owner.strip_prefix(node).unwrap_or(owner);
    rest.trim_start_matches('/').split('/').next().unwrap_or("")
}

pub fn resolve(document: &str, target: &str) -> Result<String, String> {
    if target.is_empty() || target.starts_with('/') || target.contains(['\\', ':', '?', '#', '\0'])
    {
        return Err(format!("worktree 内の相対パスではない: {target}"));
    }
    let mut parts: Vec<&str> = parent(document)
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("worktree の外を指している: {target}"));
                }
            }
            part => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_boundaries_and_sections() {
        assert!(contains("docs/specs/platform", "docs/specs/platform/api"));
        assert!(!contains(
            "docs/specs/platform",
            "docs/specs/platform-tools"
        ));
        assert!(!contains("docs/specs/platform", "docs/specs/dev/platform"));
        assert_eq!(section("docs/specs", "docs/specs/platform/api"), "platform");
        assert_eq!(section("docs/specs/platform", "docs/specs/platform"), "");
    }

    #[test]
    fn local_paths() {
        assert_eq!(
            resolve("docs/specs/a/index.adoc", "../../../project/openapi.yaml").unwrap(),
            "project/openapi.yaml"
        );
        assert!(resolve("docs/specs/index.adoc", "../../../outside.yaml").is_err());
        assert!(resolve("docs/specs/index.adoc", "https://example.org/api.yaml").is_err());
    }
}
