//! CLI のテストで共有する道具。

#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

pub fn fixture(scene: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(scene)
}

pub fn owldex(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// fixture を書き換えてよい場所に写す。
pub fn copy_fixture(scene: &str, name: &str) -> PathBuf {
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
    let dest = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{scene}-{name}"));
    let _ = std::fs::remove_dir_all(&dest);
    copy_dir(&fixture(scene), &dest);
    dest
}
