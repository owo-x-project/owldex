//! テストで共有する道具。

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use owldex_model::{Workspace, code_refs::CodeRefs};
use owldex_search::{Hit, Index, Query, UnitKind};

pub fn fixture(scene: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(scene)
}

/// fixture を書き換えてよい場所に写す。
pub fn copy_fixture(scene: &str, name: &str) -> PathBuf {
    let dest = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("search-{scene}-{name}"));
    let _ = std::fs::remove_dir_all(&dest);
    copy_dir(&fixture(scene), &dest);
    dest
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub fn index(root: &Path) -> Index {
    Index::build(&Workspace::load(root).unwrap())
}

/// コードのファイルを書いて走査する。このリポジトリの走査に拾われないよう、
/// コメントの行はテストの中で組み立て、git の管理の外の一時ディレクトリに書く。
pub fn code_refs(name: &str, files: &[(&str, &[(&str, &str)])]) -> (PathBuf, CodeRefs) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("search-code-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, comments) in files {
        let text: String = comments
            .iter()
            .map(|(kind, id)| format!("// owldex-{kind}: {id}\nfn f() {{}}\n"))
            .collect();
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    let refs = CodeRefs::scan_files(&dir, files.iter().map(|(p, _)| *p));
    (dir, refs)
}

pub fn search(index: &Index, query: &str) -> Vec<Hit> {
    index.search(&Query::parse(query).unwrap())
}

/// 結果を「種類 パス ID か見出し」の文字列にする。
pub fn names(hits: &[Hit]) -> Vec<String> {
    hits.iter()
        .map(|h| {
            let u = &h.unit;
            let name = u.id.clone().unwrap_or_else(|| u.title.clone());
            format!("{} {} {name}", u.kind.name(), u.path)
        })
        .collect()
}

/// 要件の結果の ID だけを並べる。
pub fn requirement_ids(hits: &[Hit]) -> Vec<String> {
    hits.iter()
        .filter(|h| h.unit.kind == UnitKind::Requirement)
        .filter_map(|h| h.unit.id.clone())
        .collect()
}
