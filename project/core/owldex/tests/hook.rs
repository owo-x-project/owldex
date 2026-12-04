//! Claude Code のフック `owldex hook session-start` を、実行ファイルを起動して確かめる。

mod common;
#[path = "../../plugin-host/tests/common/server.rs"]
mod server;

use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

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

/// `owldex hook post-edit` に、編集したファイルのパスを標準入力の JSON で渡す。
fn post_edit(dir: &Path, file: &Path) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(["hook", "post-edit"])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Edit",
        "tool_input": { "file_path": file },
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn additional_context(out: &Output) -> String {
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["hookSpecificOutput"]["hookEventName"], "PostToolUse");
    json["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .to_string()
}

// owldex-test: check.after-edit
// owldex-test: claude-code.check-after-edit
#[test]
fn 編集の直後のフックは_編集したファイルとそれを参照するファイルの問題を_check_と同じ形で返し_直さない()
 {
    let root = copy_fixture("move", "post-edit");
    // A の一つめを消すと、B の参照が切れる。
    let a = root.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&a)
        .unwrap()
        .replace("[[a.one]]", "[[a.uno]]");
    std::fs::write(&a, &text).unwrap();

    let out = post_edit(&root.join("docs"), &a);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        additional_context(&out),
        "docs/specs/a/index.adoc:10:1: error[broken-reference]: 参照の先 `a/nothing.adoc` がない\n\
         docs/specs/b/index.adoc:10:1: error[broken-anchor]: アンカー `a.one` が `docs/specs/a/index.adoc` にない"
    );
    assert_eq!(std::fs::read_to_string(&a).unwrap(), text);
}

// owldex-test: check.after-edit
#[test]
fn 編集の直後のフックは_問題がなければ何も返さない() {
    let root = copy_fixture("move", "post-edit-clean");
    let a = root.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&a)
        .unwrap()
        .replace("xref:nothing.adoc[ない文書] を指す。", "何も指さない。");
    std::fs::write(&a, text).unwrap();
    let out = post_edit(&root, &a);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), "");
    // `docs/` の外のファイルでも、その中に入れ子になった `docs/specs/` のファイルでも何も返さない。
    let out = post_edit(&root, &root.join("README.md"));
    assert_eq!(stdout(&out), "");
    let nested = root.join("tests/fixtures/broken/docs/specs");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("index.adoc"), "xref:nothing.adoc[]\n").unwrap();
    let out = post_edit(&root, &nested.join("index.adoc"));
    assert_eq!(stdout(&out), "");
    // 標準入力が JSON でなくても止めない。
    let mut child = Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(["hook", "post-edit"])
        .current_dir(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"not json").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), "");
}

// owldex-test: check.after-edit
// owldex-test: plugins.plan.check
#[test]
fn 編集の直後のフックは_見る範囲にかかるプラグインの問題も返す() {
    let root = copy_fixture("plugin-plan", "post-edit");
    std::fs::copy(common::plan_wasm(), root.join("plan.wasm")).unwrap();
    let out = post_edit(&root, &root.join("docs/plans/main/phase-01-later-a.md"));
    assert_eq!(
        additional_context(&out),
        "docs/plans/main/phase-01-later-a.md:1:1: error[plan/file-name]: 種類 `later` は `auto`、`review`、`built` のどれかにする"
    );
}

// owldex-test: check.after-edit
// owldex-test: claude-code.check-after-edit
#[test]
fn 常駐プロセスが動いていれば_編集の直後の検査を常駐プロセスに頼み_見張りを待たずに読み直させる() {
    let root = common::git_repo("daemon", "post-edit-daemon");
    let (mut mcp, _) = common::Mcp::start(&root);
    let a = root.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&a)
        .unwrap()
        .replace("[[a.one]]", "[[a.uno]]");
    std::fs::write(&a, &text).unwrap();

    let out = post_edit(&root, &a);
    assert_eq!(out.status.code(), Some(0));
    let expected = "docs/specs/b/index.adoc:10:1: error[broken-anchor]: アンカー `a.one` が `docs/specs/a/index.adoc` にない\n\
         src/main.rs:1:17: error[broken-code-reference]: `owldex-impl:` が指す要件 `a.one` がない";
    assert_eq!(additional_context(&out), expected);
    // 常駐プロセスはもう読み直している。
    let check = mcp.text("check", serde_json::json!({}));
    assert_eq!(check, expected);
    assert_eq!(std::fs::read_to_string(&a).unwrap(), text);
    mcp.close();
}
