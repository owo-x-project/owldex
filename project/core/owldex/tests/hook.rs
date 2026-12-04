//! Claude Code のフック `owldex hook session-start` を、実行ファイルを起動して確かめる。

mod common;
#[path = "../../plugin-host/tests/common/server.rs"]
mod server;

use common::{copy_fixture_outside_git as copy_fixture, owldex, stdout};
use server::{Reply, Server};

fn declare(root: &std::path::Path, toml: &str) {
    std::fs::write(root.join("docs/owldex.toml"), toml).unwrap();
}

// owldex-test: plugin-host.custom
#[test]
fn 起動時のフックが宣言されたプラグインを先に取得し_あとの検査は通信しない() {
    let server = Server::start();
    server.route(
        "/plan.wasm",
        Reply::Body(std::fs::read(common::plan_wasm()).unwrap()),
    );
    let root = copy_fixture("plugin-plan", "hook-fetch");
    declare(
        &root,
        &format!("[plugins.plan]\nurl = \"{}\"\n", server.url("/plan.wasm")),
    );

    let out = owldex(&root, &["hook", "session-start"]);
    assert_eq!(stdout(&out), "");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(server.hits("/plan.wasm"), 1);
    assert!(root.join(".owldex/plugins/plan.cwasm").is_file());

    let out = owldex(&root, &["check"]);
    assert!(stdout(&out).contains("error[plan/file-name]"));
    assert_eq!(server.hits("/plan.wasm"), 1);
}

// owldex-test: plugin-host.custom
#[test]
fn 起動時のフックは取得に失敗しても止めず_ユーザーへのメッセージで知らせる() {
    let server = Server::start();
    let root = copy_fixture("plugin-plan", "hook-fail");
    let url = server.url("/missing.wasm");
    declare(&root, &format!("[plugins.plan]\nurl = \"{url}\"\n"));

    let out = owldex(&root, &["hook", "session-start"]);
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let message = json["systemMessage"].as_str().unwrap();
    assert!(message.contains("プラグイン `plan`"), "{message}");
    assert!(message.contains(&url), "{message}");
    assert!(message.contains("状態 404 が返った"), "{message}");
}

#[test]
fn 起動時のフックは_docs_がなければ何もしない() {
    let dir = std::env::temp_dir().join(format!("owldex-cli-hook-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = owldex(&dir, &["hook", "session-start"]);
    assert_eq!(stdout(&out), "");
    assert_eq!(out.status.code(), Some(0));
    assert!(!dir.join(".owldex").exists());
}
