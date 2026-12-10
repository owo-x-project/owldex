//! コードからの参照。`docs/` の外のファイルから `owldex-test:` と `owldex-impl:` のコメントを拾う。
//!
//! 検索、UI、プラグインに渡す一覧、検査で同じものを使う。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use crate::{Error, Pos};

/// NUL のバイトを探す、ファイルの先頭の長さ。
const BINARY_PROBE: usize = 8 * 1024;

/// 行頭に来てよいコメントの記号。同じ記号を重ねたものも含む。
const OPENERS: [&str; 11] = [
    "//", "#", "--", ";", "%", "'", "/*", "*", "<!--", "(*", "{-",
];

/// ID の後に続いてよい、閉じのコメントの記号。
const CLOSERS: [&str; 4] = ["*/", "-->", "*)", "-}"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CodeRefKind {
    /// `owldex-test:`
    Test,
    /// `owldex-impl:`
    Impl,
}

impl CodeRefKind {
    pub fn marker(self) -> &'static str {
        match self {
            CodeRefKind::Test => "owldex-test:",
            CodeRefKind::Impl => "owldex-impl:",
        }
    }
}

/// 拾った 1 件のコメント。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CodeRef {
    /// 走査した直下からのパス。区切りは `/`。
    pub path: String,
    /// ID の最初の文字の位置。ID だけを書き換えるときは、ここから ID の文字数だけを置き換える。
    pub pos: Pos,
    pub kind: CodeRefKind,
    pub id: String,
}

/// 1 つのファイルを調べ直した結果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rescan {
    /// そのファイルのコメントの一覧が変わったか。
    pub changed: bool,
    /// そのファイルの `owldex-test:` の一覧が変わったか。
    pub tests_changed: bool,
}

/// ファイルごとのコードからの参照の一覧。ファイルの中身は持たない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeRefs {
    /// コメントのあるファイルだけを持つ。各ファイルの中は行の順。
    files: BTreeMap<String, Vec<CodeRef>>,
}

impl CodeRefs {
    /// `root` の下の、`docs/` の外にあって git が無視していないファイルをすべて調べる。
    pub fn scan(root: &Path) -> Result<Self, Error> {
        let files = tracked_files(root)?;
        Ok(Self::scan_files(
            root,
            files.iter().filter(|p| !in_docs(p)).map(String::as_str),
        ))
    }

    /// 指定したファイルを、ファイルごとにスレッドで並べて調べる。パスは `root` の直下から。
    pub fn scan_files<'a>(root: &Path, paths: impl IntoIterator<Item = &'a str>) -> Self {
        let paths: Vec<&str> = paths.into_iter().collect();
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(paths.len())
            .max(1);
        let next = AtomicUsize::new(0);
        let found: Vec<Vec<CodeRef>> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        let mut out = vec![];
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(path) = paths.get(i) else {
                                break;
                            };
                            out.extend(scan_file(root, path));
                        }
                        out
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        });
        let mut this = Self::default();
        for r in found.into_iter().flatten() {
            this.files.entry(r.path.clone()).or_default().push(r);
        }
        for refs in this.files.values_mut() {
            refs.sort();
        }
        this
    }

    /// 1 つのファイルを調べ直す。消えたファイルと `docs/` の中のファイルは、一覧から除く。
    pub fn rescan(&mut self, root: &Path, path: &str) -> Rescan {
        let new = if in_docs(path) {
            vec![]
        } else {
            scan_file(root, path)
        };
        let old = self.files.remove(path).unwrap_or_default();
        let tests = |refs: &[CodeRef]| -> Vec<(Pos, String)> {
            refs.iter()
                .filter(|r| r.kind == CodeRefKind::Test)
                .map(|r| (r.pos, r.id.clone()))
                .collect()
        };
        let result = Rescan {
            changed: old != new,
            tests_changed: tests(&old) != tests(&new),
        };
        if !new.is_empty() {
            self.files.insert(path.to_string(), new);
        }
        result
    }

    /// すべてのコメント。パスの順、ファイルの中は行の順。
    pub fn iter(&self) -> impl Iterator<Item = &CodeRef> {
        self.files.values().flatten()
    }

    /// `owldex-test:` のコメント。
    pub fn tests(&self) -> impl Iterator<Item = &CodeRef> {
        self.iter().filter(|r| r.kind == CodeRefKind::Test)
    }

    /// 1 つのファイルのコメント。
    pub fn file(&self, path: &str) -> &[CodeRef] {
        self.files.get(path).map_or(&[], Vec::as_slice)
    }

    /// `owldex-test:` のコメントがあるファイル。
    pub fn test_files(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .filter(|(_, refs)| refs.iter().any(|r| r.kind == CodeRefKind::Test))
            .map(|(p, _)| p.as_str())
    }
}

fn in_docs(path: &str) -> bool {
    path == "docs" || path.starts_with("docs/")
}

/// 1 つのファイルを読んで調べる。読めないファイル、バイナリのファイル、
/// UTF-8 として読めないファイルは、コメントがないものとする。
pub fn scan_file(root: &Path, path: &str) -> Vec<CodeRef> {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(root.join(path)) else {
        return vec![];
    };
    // バイナリのファイルを全部読まないよう、先頭を読んで NUL がないときだけ残りを読む。
    let mut bytes = vec![];
    let mut file = file;
    if (&mut file)
        .take(BINARY_PROBE as u64)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.contains(&0)
        || file.read_to_end(&mut bytes).is_err()
    {
        return vec![];
    }
    scan_bytes(path, &bytes)
}

/// ファイルの中身を調べる。
pub fn scan_bytes(path: &str, bytes: &[u8]) -> Vec<CodeRef> {
    if bytes[..bytes.len().min(BINARY_PROBE)].contains(&0) {
        return vec![];
    }
    if !contains(bytes, CodeRefKind::Test.marker().as_bytes())
        && !contains(bytes, CodeRefKind::Impl.marker().as_bytes())
    {
        return vec![];
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return vec![];
    };
    scan_text(text)
        .into_iter()
        .map(|(pos, kind, id)| CodeRef {
            path: path.to_string(),
            pos,
            kind,
            id,
        })
        .collect()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// テキストから、決めた形の行だけを拾う。位置は ID の最初の文字。
pub fn scan_text(text: &str) -> Vec<(Pos, CodeRefKind, String)> {
    text.split('\n')
        .enumerate()
        .filter_map(|(i, line)| {
            let (col, kind, id) = parse_line(line)?;
            Some((Pos::new(i + 1, col), kind, id.to_string()))
        })
        .collect()
}

/// 1 行を調べる。合えば、ID の桁（文字の数で 1 から）、種類、ID を返す。
pub fn parse_line(line: &str) -> Option<(usize, CodeRefKind, &str)> {
    let rest = line.trim_start_matches(is_blank);
    let rest = strip_opener(rest)?;
    let after = rest.trim_start_matches(is_blank);
    if after.len() == rest.len() {
        return None;
    }
    let (kind, rest) = [CodeRefKind::Test, CodeRefKind::Impl]
        .into_iter()
        .find_map(|k| after.strip_prefix(k.marker()).map(|r| (k, r)))?;
    let id_start = rest.trim_start_matches(is_blank);
    if id_start.len() == rest.len() {
        return None;
    }
    let token_len = id_start.find(is_blank).unwrap_or(id_start.len());
    let (token, tail) = id_start.split_at(token_len);
    // 閉じの記号が ID に続けて書かれていれば、そこで ID を切る。
    let (id, tail) = CLOSERS
        .iter()
        .find_map(|c| {
            token
                .strip_suffix(c)
                .filter(|id| crate::is_id(id))
                .map(|id| (id, &id_start[id.len()..]))
        })
        .unwrap_or((token, tail));
    if !crate::is_id(id) {
        return None;
    }
    let tail = tail.trim_matches(is_blank);
    if !tail.is_empty() && !CLOSERS.contains(&tail) {
        return None;
    }
    let col = line[..line.len() - id_start.len()].chars().count() + 1;
    Some((col, kind, id))
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t' || c == '\r'
}

/// 行頭のコメントの記号を除く。1 種類の文字でできた記号（`//`、`#`、`--` など）は、
/// その文字をさらに重ねたもの（`///`、`##`、`---`）も含む。
fn strip_opener(s: &str) -> Option<&str> {
    OPENERS.iter().find_map(|o| {
        let mut rest = s.strip_prefix(o)?;
        let mut chars = o.chars();
        if let Some(c) = chars.next()
            && chars.all(|d| d == c)
        {
            rest = rest.trim_start_matches(c);
        }
        // 記号の直後に空白がないものは、ほかの記号として調べ直す。
        rest.starts_with(is_blank).then_some(rest)
    })
}

/// `root` の worktree で git が無視していないファイル。`root` の直下からのパス。
/// submodule の中は、その submodule で git が無視していないファイルを含める。
/// git の管理の外なら、`.git` を除くすべて。
pub fn tracked_files(root: &Path) -> Result<BTreeSet<String>, Error> {
    if let Some(files) = git_files(root) {
        return Ok(files);
    }
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Io { path, source }
    };
    let mut files = BTreeSet::new();
    let mut pending = vec![String::new()];
    while let Some(dir) = pending.pop() {
        let full = root.join(&dir);
        for entry in std::fs::read_dir(&full).map_err(io(&full))? {
            let entry = entry.map_err(io(&full))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            let path = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            let ty = entry.file_type().map_err(io(&full))?;
            if ty.is_dir() {
                pending.push(path);
            } else if ty.is_file() {
                files.insert(path);
            }
        }
    }
    Ok(files)
}

/// `git ls-files --cached --others --exclude-standard` の一覧。git の管理の外なら `None`。
/// `--recurse-submodules` は `--others` と一緒に使えないので、submodule ごとにその中で同じコマンドを動かし、
/// submodule の場所を前に付けて足す。中身を取得していない submodule は空として扱う。
// owldex-impl: workspace.submodules
fn git_files(root: &Path) -> Option<BTreeSet<String>> {
    let out = std::process::Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    let mut files = BTreeSet::new();
    for p in out
        .stdout
        .split(|b| *b == 0)
        .filter_map(|p| std::str::from_utf8(p).ok())
        .filter(|p| !p.is_empty())
    {
        let full = root.join(p);
        if full.is_file() {
            files.insert(p.to_string());
        } else if !p.ends_with('/') && full.is_dir() && full.join(".git").exists() {
            // 末尾に `/` のないディレクトリは、索引にある submodule。
            // 末尾に `/` のあるもの（管理されていない入れ子のリポジトリ）には入らない。
            if let Some(inner) = git_files(&full) {
                files.extend(inner.into_iter().map(|f| format!("{p}/{f}")));
            }
        }
    }
    Some(files)
}
