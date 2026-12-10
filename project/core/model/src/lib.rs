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
}

impl Workspace {
    /// `root` の下の `docs/` を読む。
    pub fn load(root: &Path) -> Result<Self, Error> {
        let mut ws = Self::scan(root)?;
        let paths = ws.document_paths();
        ws.documents = parse_all(root, &ws.specs_dir(), &paths)?;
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
        let mut next = Self::scan(&self.root)?;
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
        let parsed = parse_all(&next.root, &next.specs_dir(), &reread)?;
        out.extend(reread);
        kept.extend(parsed);
        kept.sort_by(|a, b| a.path.cmp(&b.path));
        next.documents = kept;
        *self = next;
        out.sort();
        Ok(out)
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

    pub fn document(&self, path: &str) -> Option<&Document> {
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
fn parse_all(root: &Path, specs: &Path, paths: &[String]) -> Result<Vec<Document>, Error> {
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
                            Ok(parse_document_in(root, p, source))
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
