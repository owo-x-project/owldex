#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

pub mod server;

use owldex_plugin_host::{Declaration, PluginHost, Source};

fn core_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

static BUILD: Mutex<()> = Mutex::new(());

/// Rust で作ったプラグインを wasm32-wasip2 でビルドし、wasm のパスを返す。
fn build(manifest_dir: &Path, target_dir: &Path, file: &str) -> PathBuf {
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
        .expect("cargo を起動できる");
    assert!(
        status.success(),
        "{} をビルドできない",
        manifest_dir.display()
    );
    target_dir.join("wasm32-wasip2/release").join(file)
}

/// 公式プラグイン `plan` の wasm。
pub fn plan_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_PLAN_WASM") {
        return PathBuf::from(path);
    }
    let dir = core_dir().join("../plugins/plan");
    build(&dir, &dir.join("target"), "owldex_plugin_plan.wasm")
}

/// host が渡すものを書き出すテスト用のプラグインの wasm。
pub fn probe_wasm() -> PathBuf {
    build(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/probe"),
        &core_dir().join("target/probe"),
        "owldex_plugin_probe.wasm",
    )
}

/// `tests/fixtures/<name>` を、git の管理の外の一時ディレクトリに写す。
pub fn temp_repo(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "owldex-plugin-host-{}-{name}",
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
        &dir,
    );
    dir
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

/// wasm を `root/plugins/<name>.wasm` に置き、パスで宣言して読み込む。
pub fn load_with(
    root: &Path,
    plugins: &[(&str, &Path)],
) -> Result<PluginHost, owldex_plugin_host::Error> {
    let mut decls = vec![];
    for (name, wasm) in plugins {
        let rel = format!("plugins/{name}.wasm");
        std::fs::create_dir_all(root.join("plugins")).unwrap();
        std::fs::copy(wasm, root.join(&rel)).unwrap();
        decls.push(Declaration {
            name: name.to_string(),
            source: Source::Path(rel),
        });
    }
    PluginHost::load_declared(root, &decls)
}

pub fn events_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_EVENTS_WASM") {
        return PathBuf::from(path);
    }
    let dir = core_dir().join("../plugins/events");
    build(&dir, &dir.join("target"), "owldex_plugin_events.wasm")
}
