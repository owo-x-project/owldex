//! Claude Code プラグインの起動スクリプト（`project/claude-code/bin/`）を、ローカルの HTTP サーバーから
//! 取得させて確かめる。Linux の分だけを確かめる。

#![cfg(target_os = "linux")]

#[path = "../../plugin-host/tests/common/server.rs"]
mod server;

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, SystemTime},
};

use server::{Reply, Server};

/// 取得させる実行ファイルの代わり。受け取った引数を示す。
const FAKE: &str = "#!/bin/sh\necho \"ran $# $*\"\n";

fn target() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64-unknown-linux-musl",
        "aarch64" => "aarch64-unknown-linux-musl",
        arch => panic!("この CPU（{arch}）のテストはない"),
    }
}

fn sha256(data: &[u8]) -> String {
    use std::io::Write;
    let mut child = Command::new("sha256sum")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout).unwrap()[..64].to_string()
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("launcher-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 起動スクリプトを `dir/bin/` に写し、リリースの手順と同じく版の番号とチェックサムを書き込み、
/// 取得元をローカルの HTTP サーバーに向ける。
fn install(dir: &Path, server: &Server, version: &str, checksum: &str) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../claude-code/bin");
    let key = format!("sha256_{}=", target().replace('-', "_"));
    let script: String = std::fs::read_to_string(source.join("owldex"))
        .unwrap()
        .lines()
        .map(|line| {
            if line.starts_with("version=") {
                format!("version=\"{version}\"")
            } else if line.starts_with("base_url=") {
                format!("base_url=\"{}\"", server.url("").trim_end_matches('/'))
            } else if line.starts_with(&key) {
                format!("{key}\"{checksum}\"")
            } else {
                line.to_string()
            }
        })
        .map(|line| line + "\n")
        .collect();
    std::fs::write(bin.join("owldex"), script).unwrap();
    std::fs::copy(source.join("owldex.cmd"), bin.join("owldex.cmd")).unwrap();
    for name in ["owldex", "owldex.cmd"] {
        Command::new("chmod")
            .arg("755")
            .arg(bin.join(name))
            .status()
            .unwrap();
    }
    bin
}

/// フックのコマンドと同じく、`bin/` に移ってから `./<name>` で起動する。
fn run(bin: &Path, name: &str, cache: &Path, args: &[&str]) -> Output {
    Command::new("sh")
        .arg("-c")
        .arg(format!("cd \"$1\"; shift; ./{name} \"$@\""))
        .arg("sh")
        .arg(bin)
        .args(args)
        .env("XDG_CACHE_HOME", cache)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn age(path: &Path, days: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60))
        .unwrap();
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn route(server: &Server, version: &str) -> String {
    let path = format!("/v{version}/owldex-{}", target());
    server.route(&path, Reply::Body(FAKE.as_bytes().to_vec()));
    path
}

// owldex-test: distribution.own-platform-only
// owldex-test: distribution.verify
// owldex-test: distribution.launchers
#[test]
fn 自分のターゲットの実行ファイルを取得し_確かめて置き場に置き_次からは取得せずに起動する() {
    let server = Server::start();
    let path = route(&server, "1.2.3");
    let dir = scratch("fetch");
    let bin = install(&dir, &server, "1.2.3", &sha256(FAKE.as_bytes()));
    let cache = dir.join("cache");

    let out = run(&bin, "owldex", &cache, &["hook", "a b"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "ran 2 hook a b\n");
    assert_eq!(server.hits(&path), 1);
    let placed = cache.join("owldex/1.2.3");
    assert_eq!(entries(&placed), ["last-used", "owldex"]);

    // 置いてあれば取得せず、使ったことを記す。cmd の起動スクリプトも sh からは同じ働きをする。
    age(&placed.join("last-used"), 3);
    let out = run(&bin, "owldex.cmd", &cache, &["check"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "ran 1 check\n");
    let out = run(&bin, "owldex.cmd", &cache, &[]);
    assert_eq!(stdout(&out), "ran 0 \n");
    assert_eq!(server.hits(&path), 1);
    let modified = std::fs::metadata(placed.join("last-used"))
        .unwrap()
        .modified()
        .unwrap();
    assert!(modified.elapsed().unwrap() < Duration::from_secs(60));
}

// owldex-test: distribution.verify
#[test]
fn チェックサムが合わなければ取得したものを消して止まる() {
    let server = Server::start();
    route(&server, "1.2.4");
    let dir = scratch("mismatch");
    let bin = install(&dir, &server, "1.2.4", &"0".repeat(64));
    let cache = dir.join("cache");

    let out = run(&bin, "owldex", &cache, &["check"]);
    assert!(!out.status.success());
    assert_eq!(stdout(&out), "");
    assert!(
        stderr(&out).contains("チェックサムが合わない"),
        "{}",
        stderr(&out)
    );
    assert_eq!(entries(&cache.join("owldex/1.2.4")), ["last-used"]);

    // 取得できないときも止まる。
    let bin = install(&dir, &server, "9.9.9", &sha256(FAKE.as_bytes()));
    let out = run(&bin, "owldex", &cache, &["check"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("を取得できない"), "{}", stderr(&out));
    assert_eq!(entries(&cache.join("owldex/9.9.9")), ["last-used"]);
}

// owldex-test: distribution.no-stale-versions
#[test]
fn 取得したら_30_日より長く使われていない版と_last_used_のない版を片付ける() {
    let server = Server::start();
    route(&server, "2.0.0");
    let dir = scratch("clean");
    let bin = install(&dir, &server, "2.0.0", &sha256(FAKE.as_bytes()));
    let cache = dir.join("cache");
    let root = cache.join("owldex");
    for (version, days) in [("1.0.0", Some(31)), ("1.1.0", Some(29)), ("1.2.0", None)] {
        std::fs::create_dir_all(root.join(version)).unwrap();
        std::fs::write(root.join(version).join("owldex"), "").unwrap();
        if let Some(days) = days {
            std::fs::write(root.join(version).join("last-used"), "").unwrap();
            age(&root.join(version).join("last-used"), days);
        }
    }

    let out = run(&bin, "owldex", &cache, &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(entries(&root), ["1.1.0", "2.0.0"]);
}

#[test]
fn xdg_cache_home_がなければ_ホームの_cache_に置く() {
    let server = Server::start();
    route(&server, "3.0.0");
    let dir = scratch("home");
    let bin = install(&dir, &server, "3.0.0", &sha256(FAKE.as_bytes()));
    let home = dir.join("home");
    let out = Command::new("sh")
        .arg("-c")
        .arg("cd \"$1\"; ./owldex")
        .arg("sh")
        .arg(&bin)
        .env_remove("XDG_CACHE_HOME")
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(home.join(".cache/owldex/3.0.0/owldex").is_file());
}
