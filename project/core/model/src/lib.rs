//! 文書モデル。`docs/` を読み、検査や検索が共有する形にする。

pub mod code_refs;
mod parse;
pub mod paths;
pub mod tree;

use std::path::{Path, PathBuf};

pub use parse::{parse_document, parse_document_in};

/// 文書モデルを作れなかったときの誤り。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path} を読めない: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// ファイルの中の位置。行と桁は 1 から数え、桁は文字の数で数える。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// `docs/` の直下にあるもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopEntry {
    pub name: String,
    pub is_dir: bool,
}

/// ノード（`docs/specs/` とその配下のディレクトリ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// `docs/specs/` からの相対パス。ルートは空の文字列。
    pub path: String,
    /// ノードに直接置かれたファイルの名前。名前の順。
    pub files: Vec<String>,
    /// 子のノードの名前。名前の順。
    pub children: Vec<String>,
}

impl Node {
    /// ノードの中のファイルの、`docs/specs/` からの相対パス。
    pub fn file_path(&self, name: &str) -> String {
        join(&self.path, name)
    }

    /// 要件の ID の前半になる、ノードのパスをドットでつないだもの。
    pub fn id_prefix(&self) -> String {
        self.path.replace('/', ".")
    }

    pub fn has_file(&self, name: &str) -> bool {
        self.files.iter().any(|f| f == name)
    }
}

/// 要件の ID の形（小文字の英字、数字、ハイフンからなる名前をドットでつないだもの）か。
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('.').all(|p| !p.is_empty())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}

/// `docs/specs/` を基準にした相対パスをつなぐ。
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// 相対パスの親のディレクトリ。ルートの直下なら空の文字列。
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// 文書の頭の属性。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub value: String,
    pub pos: Pos,
    /// 文書の頭ではなく本文に書かれた属性か。
    pub in_body: bool,
}

/// パーサーの警告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseWarning {
    pub message: String,
    pub pos: Pos,
    pub kind: WarningKind,
}

/// 検査がほかの規則で確かめる警告を見分けるための種類。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WarningKind {
    /// 同じ ID が文書の中で重なった。
    DuplicateId(String),
    /// 同じ文書の中の参照の先が見つからない。
    UnresolvedReference,
    Other,
}

/// セクションの見出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// `==` が 1、`===` が 2。
    pub level: usize,
    pub title: String,
    /// 見出しの行の位置。
    pub pos: Pos,
    /// 見出しの前の `[#id]` などの行を含めた、節の最初の行。
    pub start_line: usize,
}

/// 説明リストの項目。行頭が `[[<ID>]]` の項目は要件になる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListEntry {
    /// 行頭の `[[<ID>]]` の ID。
    pub id: Option<String>,
    pub pos: Pos,
    /// 項目を含む最上位（`==`）のセクションの見出し。
    pub top_section: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    Xref,
    Link,
    Include,
    Image,
}

/// ほかのファイルへの参照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub kind: ReferenceKind,
    /// 書かれたままの対象（`../check/index.adoc#check.scope` など）。
    pub target: String,
    pub pos: Pos,
}

impl Reference {
    /// 対象をパスとアンカーに分ける。パスが空なら同じ文書を指す。
    pub fn split_target(&self) -> (&str, Option<&str>) {
        match self.kind {
            ReferenceKind::Xref => match self.target.split_once('#') {
                Some((path, anchor)) => (path, Some(anchor)),
                None if self.target.ends_with(".adoc") => (self.target.as_str(), None),
                None => ("", Some(self.target.as_str())),
            },
            ReferenceKind::Link => self
                .target
                .split_once('#')
                .map_or((self.target.as_str(), None), |(p, a)| (p, Some(a))),
            _ => (self.target.as_str(), None),
        }
    }
}

/// 1 つの AsciiDoc の文書を読んだ結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    /// `docs/specs/` からの相対パス。
    pub path: String,
    /// 文書の中身。改行は LF にそろえてある。
    pub source: String,
    /// 元のファイルの改行が CRLF か。
    pub crlf: bool,
    /// `= タイトル` の文字列と位置。
    pub title: Option<(String, Pos)>,
    pub attributes: Vec<Attribute>,
    /// 文書の頭の、属性ではない行（作成者の行、版の行）。
    pub header_lines: Vec<(String, Pos)>,
    /// 文書の頭の最後の行。頭がなければ 0。
    pub header_end_line: usize,
    pub warnings: Vec<ParseWarning>,
    pub sections: Vec<Section>,
    pub list_entries: Vec<ListEntry>,
    pub references: Vec<Reference>,
    /// 参照の先として使える ID（明示した ID とセクションの ID）。
    pub anchors: Vec<String>,
    /// include を読む worktree の直下。`None` なら include を展開しない。
    pub include_root: Option<std::path::PathBuf>,
}

impl Document {
    /// 行頭が `[[<ID>]]` の説明リストの項目（要件）。
    pub fn requirements(&self) -> impl Iterator<Item = (&str, &ListEntry)> {
        self.list_entries
            .iter()
            .filter_map(|e| e.id.as_deref().map(|id| (id, e)))
    }

    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn has_anchor(&self, id: &str) -> bool {
        self.anchors.iter().any(|a| a == id)
    }
}

/// 文書の置き場。有効なプラグインが文書の置き場として宣言した `docs/<名前>/`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// `docs/` の直下のディレクトリの名前。
    pub name: String,
    /// ディレクトリ。`path` は置き場からの相対パスで、置き場の直下は空の文字列。パスの順。
    pub nodes: Vec<Node>,
    /// 置き場の下の `.adoc` の文書。パスは `docs/specs/` からの相対パス（`../<名前>/…`）。パスの順。
    pub documents: Vec<Document>,
}

impl Place {
    /// 文書の置き場の中のパスを、`docs/specs/` からの相対パスにする。
    pub fn doc_path(&self, rel: &str) -> String {
        place_doc_path(&self.name, rel)
    }

    pub fn node(&self, path: &str) -> Option<&Node> {
        self.nodes
            .binary_search_by(|n| n.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.nodes[i])
    }
}

/// 置き場の名前と置き場の中のパスから、`docs/specs/` からの相対パス（`../<名前>/…`）を作る。
pub fn place_doc_path(place: &str, rel: &str) -> String {
    join(&format!("../{place}"), rel)
}

/// `docs/specs/` からの相対パスが置き場の文書なら、置き場の名前と置き場の中のパスに分ける。
pub fn split_place(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("../")?;
    let (name, rel) = rest.split_once('/').unwrap_or((rest, ""));
    // `docs/` の外（`../../…`）は置き場ではない。
    (!name.is_empty() && name != "..").then_some((name, rel))
}

/// `docs/specs/` からの相対パスを、worktree の直下からのパスにする。
pub fn worktree_path(path: &str) -> String {
    match path.strip_prefix("../") {
        // `docs/` の外は、worktree の直下からのパス。
        Some(rest) if rest.starts_with("../") => rest[3..].to_string(),
        Some(rest) => format!("docs/{rest}"),
        None if path.is_empty() => "docs/specs".to_string(),
        None => format!("docs/specs/{path}"),
    }
}

/// `docs/` を読んだ結果。
#[derive(Clone, Debug, Default)]
pub struct Workspace {
    /// `docs/` を含むディレクトリ。
    pub root: PathBuf,
    pub top_level: Vec<TopEntry>,
    /// `docs/specs/` があるか。
    pub has_specs: bool,
    /// ノード。パスの順。
    pub nodes: Vec<Node>,
    /// `docs/specs/` の中の `.adoc` の文書。パスの順。
    pub documents: Vec<Document>,
    /// 文書の置き場。名前の順。`set_places` で決める。
    pub places: Vec<Place>,
}

impl Workspace {
    /// `root` の下の `docs/` を読む。
    pub fn load(root: &Path) -> Result<Self, Error> {
        let mut ws = Self::scan(root)?;
        let paths = ws.document_paths();
        ws.documents = parse_all(root, &ws.specs_dir(), &paths, None)?;
        Ok(ws)
    }

    /// `root` の下の `docs/` を、文書の置き場 `places` と合わせて読む。
    // owldex-impl: plugin-host.document-place
    pub fn load_with_places(root: &Path, places: &[String]) -> Result<Self, Error> {
        let mut ws = Self::load(root)?;
        ws.set_places(places)?;
        Ok(ws)
    }

    /// `changed`（`root` の直下からのパス）のファイルだけを読み直す。ディレクトリのパスなら、
    /// その中の文書をすべて読み直す。ノードと `docs/` の直下の一覧は、文書を読まずに作り直す。
    /// 読み直したか消した文書の、`docs/specs/` からのパスを返す。
    pub fn refresh(&mut self, changed: &[String]) -> Result<Vec<String>, Error> {
        let specs_changed: Vec<&str> = changed
            .iter()
            .filter_map(|p| {
                if p == "docs" || p == "docs/specs" {
                    Some("")
                } else {
                    p.strip_prefix("docs/specs/")
                }
            })
            .collect();
        let touched = |path: &str| {
            specs_changed.iter().any(|c| {
                c.is_empty()
                    || path == *c
                    || path
                        .strip_prefix(*c)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
        };
        let names: Vec<String> = self.places.iter().map(|p| p.name.clone()).collect();
        let mut places = std::mem::take(&mut self.places);
        let place_changed = refresh_places(&self.root, &names, &mut places, changed)?;
        let mut next = Self::scan(&self.root)?;
        next.places = places;
        let paths = next.document_paths();
        let mut old: std::collections::BTreeMap<String, Document> =
            std::mem::take(&mut self.documents)
                .into_iter()
                .map(|d| (d.path.clone(), d))
                .collect();
        let mut reread = vec![];
        let mut kept = vec![];
        for p in &paths {
            match old.remove(p) {
                Some(doc) if !touched(p) => kept.push(doc),
                _ => reread.push(p.clone()),
            }
        }
        let mut out: Vec<String> = old.into_keys().collect();
        let parsed = parse_all(&next.root, &next.specs_dir(), &reread, None)?;
        out.extend(reread);
        kept.extend(parsed);
        kept.sort_by(|a, b| a.path.cmp(&b.path));
        next.documents = kept;
        *self = next;
        out.extend(place_changed);
        out.sort();
        Ok(out)
    }

    /// 文書の置き場を `names` にする。今と同じなら何もせず `false` を返す。
    /// 変わったら置き場をすべて読み直して `true` を返す。
    pub fn set_places(&mut self, names: &[String]) -> Result<bool, Error> {
        let mut names: Vec<String> = names.to_vec();
        names.sort();
        names.dedup();
        let now: Vec<&str> = self.places.iter().map(|p| p.name.as_str()).collect();
        if now == names.iter().map(String::as_str).collect::<Vec<_>>() {
            return Ok(false);
        }
        let mut places = vec![];
        for name in names {
            places.push(load_place(&self.root, &name)?);
        }
        self.places = places;
        Ok(true)
    }

    /// 文書の置き場の文書。置き場の名前の順、パスの順。
    pub fn place_documents(&self) -> impl Iterator<Item = &Document> {
        self.places.iter().flat_map(|p| &p.documents)
    }

    pub fn place(&self, name: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.name == name)
    }

    /// `docs/` の直下とノードの一覧を、文書を読まずに作る。
    fn scan(root: &Path) -> Result<Self, Error> {
        let docs = root.join("docs");
        let mut ws = Workspace {
            root: root.to_path_buf(),
            ..Default::default()
        };
        for (name, is_dir) in read_dir_sorted(&docs)? {
            ws.top_level.push(TopEntry { name, is_dir });
        }
        let specs = docs.join("specs");
        ws.has_specs = specs.is_dir();
        if !ws.has_specs {
            return Ok(ws);
        }
        let mut pending = vec![String::new()];
        while let Some(path) = pending.pop() {
            let dir = if path.is_empty() {
                specs.clone()
            } else {
                specs.join(&path)
            };
            let mut node = Node {
                path: path.clone(),
                files: vec![],
                children: vec![],
            };
            for (name, is_dir) in read_dir_sorted(&dir)? {
                if is_dir {
                    pending.push(join(&path, &name));
                    node.children.push(name);
                } else {
                    node.files.push(name);
                }
            }
            ws.nodes.push(node);
        }
        ws.nodes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(ws)
    }

    /// ノードの中の `.adoc` の文書の、`docs/specs/` からのパス。
    fn document_paths(&self) -> Vec<String> {
        self.nodes
            .iter()
            .flat_map(|n| {
                n.files
                    .iter()
                    .filter(|f| f.ends_with(".adoc"))
                    .map(|f| n.file_path(f))
            })
            .collect()
    }

    pub fn specs_dir(&self) -> PathBuf {
        self.root.join("docs").join("specs")
    }

    /// `docs/specs/` からの相対パスで文書を探す。`../<置き場>/…` なら置き場の文書を探す。
    pub fn document(&self, path: &str) -> Option<&Document> {
        if let Some((place, _)) = split_place(path) {
            let place = self.place(place)?;
            return place
                .documents
                .binary_search_by(|d| d.path.as_str().cmp(path))
                .ok()
                .map(|i| &place.documents[i]);
        }
        self.documents
            .binary_search_by(|d| d.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.documents[i])
    }

    pub fn node(&self, path: &str) -> Option<&Node> {
        self.nodes
            .binary_search_by(|n| n.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.nodes[i])
    }

    /// `docs/specs/` の中のファイルか、ノードのディレクトリがあるか。
    pub fn exists(&self, path: &str) -> bool {
        if let Some(node) = self.node(path) {
            return !node.path.is_empty() || path.is_empty();
        }
        self.node(parent(path))
            .is_some_and(|n| n.has_file(path.rsplit('/').next().unwrap_or(path)))
    }
}

/// 置き場を読む。ディレクトリがなければ空の置き場にする。
fn load_place(root: &Path, name: &str) -> Result<Place, Error> {
    let mut place = scan_place(root, name)?;
    let paths = place_paths(&place);
    place.documents = parse_all(root, &root.join("docs").join(name), &paths, Some(name))?;
    Ok(place)
}

/// 置き場のディレクトリの一覧を、文書を読まずに作る。
fn scan_place(root: &Path, name: &str) -> Result<Place, Error> {
    let base = root.join("docs").join(name);
    let mut place = Place {
        name: name.to_string(),
        ..Default::default()
    };
    if !base.is_dir() {
        return Ok(place);
    }
    let mut pending = vec![String::new()];
    while let Some(path) = pending.pop() {
        let dir = if path.is_empty() {
            base.clone()
        } else {
            base.join(&path)
        };
        let mut node = Node {
            path: path.clone(),
            files: vec![],
            children: vec![],
        };
        for (entry, is_dir) in read_dir_sorted(&dir)? {
            if entry.starts_with('.') {
                continue;
            }
            if is_dir {
                pending.push(join(&path, &entry));
                node.children.push(entry);
            } else {
                node.files.push(entry);
            }
        }
        place.nodes.push(node);
    }
    place.nodes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(place)
}

/// 置き場の中の `.adoc` の文書の、置き場からのパス。
fn place_paths(place: &Place) -> Vec<String> {
    place
        .nodes
        .iter()
        .flat_map(|n| {
            n.files
                .iter()
                .filter(|f| f.ends_with(".adoc"))
                .map(|f| n.file_path(f))
        })
        .collect()
}

/// 変わったファイルにかかる置き場を読み直す。読み直したか消した文書の、`docs/specs/` からのパスを返す。
fn refresh_places(
    root: &Path,
    names: &[String],
    places: &mut [Place],
    changed: &[String],
) -> Result<Vec<String>, Error> {
    let mut out = vec![];
    for name in names {
        let prefix = format!("docs/{name}");
        let within: Vec<&str> = changed
            .iter()
            .filter_map(|p| {
                if p == "docs" || *p == prefix {
                    Some("")
                } else {
                    p.strip_prefix(&prefix).and_then(|r| r.strip_prefix('/'))
                }
            })
            .collect();
        if within.is_empty() {
            continue;
        }
        let touched = |rel: &str| {
            within.iter().any(|c| {
                c.is_empty()
                    || rel == *c
                    || rel
                        .strip_prefix(*c)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
        };
        let Some(i) = places.iter().position(|p| &p.name == name) else {
            continue;
        };
        let mut next = scan_place(root, name)?;
        let mut old: std::collections::BTreeMap<String, Document> =
            std::mem::take(&mut places[i].documents)
                .into_iter()
                .map(|d| (d.path.clone(), d))
                .collect();
        let mut kept = vec![];
        let mut reread = vec![];
        for rel in place_paths(&next) {
            let path = place_doc_path(name, &rel);
            match old.remove(&path) {
                Some(doc) if !touched(&rel) => kept.push(doc),
                _ => reread.push(rel),
            }
        }
        out.extend(old.into_keys());
        let parsed = parse_all(root, &root.join("docs").join(name), &reread, Some(name))?;
        for d in parsed {
            out.push(d.path.clone());
            kept.push(d);
        }
        kept.sort_by(|a, b| a.path.cmp(&b.path));
        next.documents = kept;
        places[i] = next;
    }
    Ok(out)
}

fn read_dir_sorted(dir: &Path) -> Result<Vec<(String, bool)>, Error> {
    let io = |source| Error::Io {
        path: dir.to_path_buf(),
        source,
    };
    let mut entries = vec![];
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let entry = entry.map_err(io)?;
        let is_dir = entry.file_type().map_err(io)?.is_dir();
        entries.push((entry.file_name().to_string_lossy().into_owned(), is_dir));
    }
    entries.sort();
    Ok(entries)
}

/// 文書を並列に読む。
/// `place` があれば、`paths` は置き場の中のパスで、文書のパスを `../<place>/…` にする。
fn parse_all(
    root: &Path,
    specs: &Path,
    paths: &[String],
    place: Option<&str>,
) -> Result<Vec<Document>, Error> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(paths.len().max(1));
    let chunk = paths.len().div_ceil(threads).max(1);
    let results: Vec<Result<Vec<Document>, Error>> = std::thread::scope(|s| {
        let handles: Vec<_> = paths
            .chunks(chunk)
            .map(|part| {
                s.spawn(move || {
                    part.iter()
                        .map(|p| {
                            let full = specs.join(p);
                            let source =
                                std::fs::read_to_string(&full).map_err(|source| Error::Io {
                                    path: full.clone(),
                                    source,
                                })?;
                            let path = place.map_or_else(|| p.clone(), |n| place_doc_path(n, p));
                            Ok(parse_document_in(root, &path, source))
                        })
                        .collect()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    let mut docs = vec![];
    for r in results {
        docs.extend(r?);
    }
    docs.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(docs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 置き場の文書のパスを分け_docs_の外は置き場にしない() {
        assert_eq!(
            split_place("../wiki/aws/x.adoc"),
            Some(("wiki", "aws/x.adoc"))
        );
        assert_eq!(split_place("../wiki"), Some(("wiki", "")));
        assert_eq!(split_place("../../project/x.rs"), None);
        assert_eq!(split_place("a/index.adoc"), None);
    }

    #[test]
    fn worktree_の直下からのパスにする() {
        assert_eq!(worktree_path("a/index.adoc"), "docs/specs/a/index.adoc");
        assert_eq!(worktree_path(""), "docs/specs");
        assert_eq!(worktree_path("../wiki/x.adoc"), "docs/wiki/x.adoc");
        assert_eq!(worktree_path("../../project/x.rs"), "project/x.rs");
    }
}
