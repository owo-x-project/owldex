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

/// fixture を書き換えてよい場所に写す。
pub fn copy_fixture(scene: &str, name: &str) -> PathBuf {
    let dest = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{scene}-{name}"));
    let _ = std::fs::remove_dir_all(&dest);
    copy_dir(&fixture(scene), &dest);
    dest
}

/// fixture を git の管理の外の一時ディレクトリに写す。プラグインは git が無視するファイルを読めないので、
/// git が無視する `target/` の下では試せない。
pub fn copy_fixture_outside_git(scene: &str, name: &str) -> PathBuf {
    let dest =
        std::env::temp_dir().join(format!("owldex-cli-{}-{scene}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    copy_dir(&fixture(scene), &dest);
    dest
}

static BUILD: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Rust で作ったプラグインを wasm32-wasip2 でビルドし、wasm のパスを返す。
fn build_plugin(manifest_dir: &Path, target_dir: &Path, file: &str) -> PathBuf {
    let _guard = BUILD.lock().unwrap_or_else(|e| e.into_inner());
    let status = Command::new(env!("CARGO"))
        .args(["build", "--release", "--quiet", "--target", "wasm32-wasip2"])
        .arg("--manifest-path")
        .arg(manifest_dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target_dir)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .unwrap();
    assert!(
        status.success(),
        "{} をビルドできない",
        manifest_dir.display()
    );
    target_dir.join("wasm32-wasip2/release").join(file)
}

/// 公式プラグイン `plan` の wasm。
pub fn plan_wasm() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/plan");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_plan.wasm")
}

/// host が渡すものを書き出す、テスト用のプラグインの wasm。
pub fn probe_wasm() -> PathBuf {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    build_plugin(
        &core.join("plugin-host/tests/probe"),
        &core.join("target/probe"),
        "owldex_plugin_probe.wasm",
    )
}
