//! `docs/specs/` を基準にした相対パスの計算。

use crate::{Document, Reference, ReferenceKind, Workspace, parent};

/// 参照の先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// 同じ文書の中のアンカー。
    SameDocument(String),
    /// `docs/specs/` の中のパス。
    Spec {
        path: String,
        anchor: Option<String>,
    },
    /// `docs/specs/` の外のパス（`docs/specs/` からの相対パス）。
    Outside(String),
    /// URL など、検査しない先。
    External,
}

/// `base` のディレクトリから `rel` をたどったパスを、正規の形にする。
/// `base` は `docs/specs/` からの相対パスで、置き場の文書の `../<置き場>/…` でもよい。
/// `docs/specs/` の外に出たら `Err` に、`docs/specs/` からの `..` を含んだ形で返す。
pub fn normalize(base_dir: &str, rel: &str) -> Result<String, String> {
    // `docs/` からのパスでたどり、最後に `docs/specs/` からのパスに戻す。
    let mut parts: Vec<&str> = vec!["specs"];
    let mut up = 0usize;
    for seg in base_dir.split('/').chain(rel.split('/')) {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    up += 1;
                }
            }
            s => parts.push(s),
        }
    }
    if up == 0 && parts.first() == Some(&"specs") {
        return Ok(parts[1..].join("/"));
    }
    Err(format!("{}{}", "../".repeat(up + 1), parts.join("/")))
}

pub fn target_of(doc: &Document, r: &Reference) -> Target {
    if r.target.contains("://") || r.target.starts_with("mailto:") || r.target.is_empty() {
        return Target::External;
    }
    let (path, anchor) = r.split_target();
    if path.is_empty() {
        return match anchor {
            Some(a) => Target::SameDocument(a.to_string()),
            None => Target::External,
        };
    }
    let last = path.rsplit('/').next().unwrap_or(path);
    let path = if r.kind == ReferenceKind::Xref && !last.contains('.') {
        // `xref:foo#bar[]` は `foo.adoc` を指す。
        format!("{path}.adoc")
    } else {
        path.to_string()
    };
    match normalize(parent(&doc.path), &path) {
        Ok(p) => Target::Spec {
            path: p,
            anchor: anchor.map(str::to_string),
        },
        Err(p) => Target::Outside(p),
    }
}

/// `from` の文書から `to` を指す相対パス。どちらも `docs/specs/` からのパスで、
/// 置き場の文書の `../<置き場>/…` でもよい。
pub fn relative(from_doc: &str, to: &str) -> String {
    // `docs/` からのパスにそろえて比べる。
    let from_docs = docs_relative(from_doc);
    let to_docs = docs_relative(to);
    let from: Vec<&str> = parent(&from_docs)
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    let to_parts: Vec<&str> = to_docs.split('/').collect();
    let common = from
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = vec![".."; from.len() - common];
    out.extend(&to_parts[common..]);
    out.join("/")
}

/// `docs/specs/` からのパスを `docs/` からのパスにする。
fn docs_relative(path: &str) -> String {
    match path.strip_prefix("../") {
        Some(rest) => rest.to_string(),
        None => crate::join("specs", path),
    }
}

/// 参照の先のファイルがあるか。
pub fn exists(ws: &Workspace, target: &Target) -> bool {
    match target {
        Target::SameDocument(_) | Target::External => true,
        Target::Spec { path, .. } => ws.exists(path),
        Target::Outside(p) => ws.specs_dir().join(p).exists(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 親のディレクトリをたどって正規の形にする() {
        assert_eq!(
            normalize("a/b", "../c/index.adoc"),
            Ok("a/c/index.adoc".into())
        );
        assert_eq!(normalize("", "x.adoc"), Ok("x.adoc".into()));
        assert_eq!(normalize("a", "../../x"), Err("../x".into()));
        assert_eq!(normalize("", "../../x"), Err("../../x".into()));
    }

    #[test]
    fn 置き場の文書から正本と置き場をたどる() {
        assert_eq!(
            normalize("../wiki/aws", "../../specs/a/index.adoc"),
            Ok("a/index.adoc".into())
        );
        assert_eq!(
            normalize("../wiki/aws", "b.adoc"),
            Err("../wiki/aws/b.adoc".into())
        );
        assert_eq!(
            normalize("../wiki", "../../project/x.rs"),
            Err("../../project/x.rs".into())
        );
        assert_eq!(
            normalize("a", "../../wiki/b.adoc"),
            Err("../wiki/b.adoc".into())
        );
    }

    #[test]
    fn 文書から見た相対パスを作る() {
        assert_eq!(
            relative("a/b/index.adoc", "a/c/index.adoc"),
            "../c/index.adoc"
        );
        assert_eq!(relative("index.adoc", "a/index.adoc"), "a/index.adoc");
        assert_eq!(
            relative("a/index.adoc", "requirements.adoc"),
            "../requirements.adoc"
        );
        assert_eq!(relative("a/index.adoc", "a/design.adoc"), "design.adoc");
        assert_eq!(
            relative("../wiki/aws/x.adoc", "b/index.adoc"),
            "../../specs/b/index.adoc"
        );
        assert_eq!(
            relative("../wiki/aws/x.adoc", "../wiki/y.adoc"),
            "../y.adoc"
        );
        assert_eq!(
            relative("docs/specs/a/index.adoc", "project/x.rs"),
            "../../../project/x.rs"
        );
    }
}
