//! テストで共有する道具。

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use owldex_check::{AttachedForm, Finding, Registry};

pub fn fixture(scene: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(scene)
}

/// fixture を書き換えてよい場所に写す。
pub fn copy_fixture(scene: &str, name: &str) -> PathBuf {
    let dest = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{scene}-{name}"));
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
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// D2 の図を付随ファイルとして登録したプラグインがある状態。
pub fn d2_registry() -> Registry {
    Registry {
        attached_forms: vec![AttachedForm {
            kind: "flow".into(),
            extension: "d2".into(),
        }],
        attributes: vec![],
        places: vec![],
    }
}

pub fn check(scene: &str) -> Vec<Finding> {
    check_with(scene, &Registry::default())
}

pub fn check_with(scene: &str, registry: &Registry) -> Vec<Finding> {
    owldex_check::check_dir(&fixture(scene), registry).unwrap()
}

/// `パス:行 規則` の形に縮めた一覧。
pub fn brief(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|f| format!("{}:{} {}", f.path, f.line, f.rule))
        .collect()
}

pub fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}
