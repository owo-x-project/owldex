//! `docs/specs/` を基準にした相対パスの計算。

use owldex_model::{Document, Reference, ReferenceKind, Workspace, parent};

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
/// `docs/specs/` より上に出たら `Err` に、`..` を含んだ形で返す。
pub fn normalize(base_dir: &str, rel: &str) -> Result<String, String> {
    let mut parts: Vec<&str> = base_dir.split('/').filter(|p| !p.is_empty()).collect();
    let mut up = 0usize;
    for seg in rel.split('/') {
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
    let joined = parts.join("/");
    if up > 0 {
        Err(format!("{}{joined}", "../".repeat(up)))
    } else {
        Ok(joined)
    }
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

/// `from` の文書から `to` を指す相対パス。
pub fn relative(from_doc: &str, to: &str) -> String {
    let from: Vec<&str> = parent(from_doc)
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    let to_parts: Vec<&str> = to.split('/').collect();
    let common = from
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = vec![".."; from.len() - common];
    out.extend(&to_parts[common..]);
    out.join("/")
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
    }
}
