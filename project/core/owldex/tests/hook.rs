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
// owldex-test: plugin-host.runtime-change
#[test]
fn 起動時のフックは取得を待たず_まだのプラグインを準備中として案内し_用意できたら案内に載せる() {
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
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(json.get("systemMessage").is_none(), "{json}");
    let context = json["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(context.contains("[plan] 準備中"), "{context}");
    assert!(
        !context.contains("owldex://guide/plan/writing"),
        "{context}"
    );
    assert_eq!(server.hits("/plan.wasm"), 0);

    // 用意できたら、次の案内に載る。
    let out = owldex(&root, &["check"]);
    assert!(stdout(&out).contains("error[plan/file-name]"));
    assert_eq!(server.hits("/plan.wasm"), 1);
    let out = owldex(&root, &["hook", "session-start"]);
    assert!(stdout(&out).contains("owldex://guide/plan/writing"));
    assert!(!stdout(&out).contains("準備中"));
    assert_eq!(server.hits("/plan.wasm"), 1);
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

/// `owldex hook post-tool` に、ツールの名前 `tool`、その入力 `tool_input`、セッションのディレクトリ `dir` を
/// 標準入力の JSON で渡す。フックのコマンドと同じく、起動スクリプトのディレクトリで動かす。
fn post_tool(dir: &Path, tool: &str, tool_input: serde_json::Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(["hook", "post-tool"])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "tool_name": tool,
        "cwd": dir,
        "tool_input": tool_input,
        "duration_ms": 10,
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// Edit で `file` を編集した直後の `owldex hook post-tool`。
fn post_edit(dir: &Path, file: &Path) -> Output {
    post_tool(dir, "Edit", serde_json::json!({ "file_path": file }))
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
    declare(&root, "");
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
         docs/specs/b/index.adoc:10:1: error[broken-anchor]: アンカー `a.one` が `docs/specs/a/index.adoc` にない\n\
         \n\
         - 正本を書く・直すときは、owldex://guide/conventions を読んでから進める\n\
         - 要件を実装する・テストを書くときは、owldex://guide/code を読んでから進める\n\
         - フェーズを閉じる前と、プルリクエストを出す前に、変更が正本と合っているかを照合するときは、owldex://guide/verify を読んでから進める"
    );
    assert_eq!(std::fs::read_to_string(&a).unwrap(), text);
}

// owldex-test: check.after-edit
#[test]
fn 編集の直後のフックは_問題がなければ何も返さない() {
    let root = copy_fixture("move", "post-edit-clean");
    declare(&root, "");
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
        .args(["hook", "post-tool"])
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
#[test]
fn シェルのコマンドの直後のフックは_その間に書かれたファイルと消されたファイルの問題を返す() {
    let root = copy_fixture("move", "post-tool-bash");
    declare(&root, "");
    let a = root.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&a)
        .unwrap()
        .replace("[[a.one]]", "[[a.uno]]");
    std::fs::write(&a, text).unwrap();
    // コマンドにパスが書かれていなくても、更新されたファイルを見つける。
    let out = post_tool(
        &root,
        "Bash",
        serde_json::json!({ "command": "python3 fix.py" }),
    );
    let context = additional_context(&out);
    assert!(
        context.contains("docs/specs/b/index.adoc:10:1: error[broken-anchor]: アンカー `a.one`"),
        "{context}"
    );

    let root = copy_fixture("move", "post-tool-bash-rm");
    declare(&root, "");
    std::fs::remove_dir_all(root.join("docs/specs/b")).unwrap();
    let out = post_tool(
        &root,
        "Bash",
        serde_json::json!({ "command": "git rm -q docs/specs/b/index.adoc" }),
    );
    let context = additional_context(&out);
    assert!(
        context.contains(
            "docs/specs/index.adoc:10:3: error[broken-reference]: 参照の先 `b/index.adoc` がない"
        ),
        "{context}"
    );
}

// owldex-test: check.after-edit
#[test]
fn 読んだ直後のフックは_読んだファイルそのものの問題だけを返す() {
    let root = copy_fixture("plugin-plan", "post-tool-read");
    std::fs::copy(common::plan_wasm(), root.join("plan.wasm")).unwrap();
    let plan = "docs/plans/main/phase-01-later-a.md";
    let expected = format!(
        "{plan}:1:1: error[plan/file-name]: 種類 `later` は `auto`、`discussion`、`review` のどれかにする\n\
         \n\
         [plan]\n\
         - 作業計画を書く・直すときと、フェーズに着手する・閉じるときは、owldex://guide/plan/writing を読んでから進める"
    );
    // 作業計画に問題があっても、正本を読んだだけでは返さない。
    let out = post_tool(
        &root,
        "Read",
        serde_json::json!({ "file_path": root.join("docs/specs/index.adoc") }),
    );
    assert_eq!(stdout(&out), "");
    let out = post_tool(
        &root,
        "Read",
        serde_json::json!({ "file_path": root.join(plan) }),
    );
    assert_eq!(additional_context(&out), expected);
    // シェルで読んだファイルも、コマンドに書かれたパスから見つける。`*` は展開する。
    std::thread::sleep(std::time::Duration::from_millis(2100));
    let out = post_tool(
        &root,
        "Bash",
        serde_json::json!({ "command": "cat docs/plans/main/*.md" }),
    );
    assert_eq!(additional_context(&out), expected);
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
        "docs/plans/main/phase-01-later-a.md:1:1: error[plan/file-name]: 種類 `later` は `auto`、`discussion`、`review` のどれかにする\n\
         \n\
         [plan]\n\
         - 作業計画を書く・直すときと、フェーズに着手する・閉じるときは、owldex://guide/plan/writing を読んでから進める"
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
         src/main.rs:1:17: error[broken-code-reference]: `owldex-impl:` が指す要件 `a.one` がない\n\
         tests/main.rs:1:17: error[broken-code-reference]: `owldex-test:` が指す要件 `a.one` がない";
    assert_eq!(
        additional_context(&out),
        format!(
            "{expected}\n\n- 正本を書く・直すときは、owldex://guide/conventions を読んでから進める\n- 要件を実装する・テストを書くときは、owldex://guide/code を読んでから進める\n- フェーズを閉じる前と、プルリクエストを出す前に、変更が正本と合っているかを照合するときは、owldex://guide/verify を読んでから進める"
        )
    );
    // 常駐プロセスはもう読み直している。
    let check = mcp.text("check", serde_json::json!({}));
    assert_eq!(check, expected);
    assert_eq!(std::fs::read_to_string(&a).unwrap(), text);
    mcp.close();
}

/// `owldex hook session-start` を、フックと同じく起動スクリプトのディレクトリで、
/// プラグインのデータ用の場所 `data` を渡して動かす。
fn session_start(project: &Path, data: &Path) -> Output {
    session_start_with_release(project, data, env!("CARGO_PKG_VERSION"))
}

fn session_start_with_release(project: &Path, data: &Path, release: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(["hook", "session-start"])
        .env("OWLDEX_RELEASE_VERSION", release)
        .current_dir(std::env::temp_dir())
        .env("CLAUDE_PLUGIN_DATA", data)
        .env("CLAUDE_PROJECT_DIR", project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = serde_json::json!({ "hook_event_name": "SessionStart", "cwd": project });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// `path` の更新時刻を `days` 日前にする。
fn age(path: &Path, days: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(
        std::time::SystemTime::now() - std::time::Duration::from_secs(days * 24 * 60 * 60),
    )
    .unwrap();
}

// owldex-test: claude-code.prepare-on-start
// owldex-test: distribution.fetch-on-start
// owldex-test: distribution.no-stale-versions
#[test]
fn 起動時のフックは実行ファイルを版のつかない置き場に置き_つなぎ直しは示さない() {
    let project = copy_fixture("plugin-plan", "hook-place");
    std::fs::copy(common::plan_wasm(), project.join("plan.wasm")).unwrap();
    let data = project.join("plugin-data");
    let version = env!("CARGO_PKG_VERSION");
    let name = format!("owldex{}", std::env::consts::EXE_SUFFIX);
    // 使われなくなった版、使われている版、置きかけの版、起動スクリプトが置いた今の版。
    for old in ["0.0.1", "0.0.2", "0.0.3", version] {
        std::fs::create_dir_all(data.join(old)).unwrap();
        std::fs::write(data.join(old).join(&name), "").unwrap();
    }
    std::fs::write(data.join("0.0.1/last-used"), "").unwrap();
    age(&data.join("0.0.1/last-used"), 31);
    std::fs::write(data.join("0.0.2/last-used"), "").unwrap();
    age(&data.join("0.0.2/last-used"), 29);
    std::fs::write(data.join(version).join("last-used"), "").unwrap();
    age(&data.join(version).join("last-used"), 10);

    let out = session_start(&project, &data);
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(json.get("systemMessage").is_none(), "{json}");
    assert_eq!(json["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let context = json["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(!context.contains("/mcp"), "{context}");
    assert_eq!(
        std::fs::read(data.join(&name)).unwrap(),
        std::fs::read(env!("CARGO_BIN_EXE_owldex")).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(data.join("release")).unwrap(),
        version
    );
    let modified = std::fs::metadata(data.join(version).join("last-used"))
        .unwrap()
        .modified()
        .unwrap();
    assert!(modified.elapsed().unwrap() < std::time::Duration::from_secs(60));
    let mut left: Vec<String> = std::fs::read_dir(&data)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    let mut expected = vec![
        "0.0.2".to_string(),
        name.clone(),
        "release".to_string(),
        version.to_string(),
    ];
    expected.sort();
    assert_eq!(left, expected);

    // 置いてあれば置き直さない。
    let before = std::fs::metadata(data.join(&name))
        .unwrap()
        .modified()
        .unwrap();
    let out = session_start(&project, &data);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        std::fs::metadata(data.join(&name))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}

// owldex-test: distribution.mcp-always-current
#[test]
fn 置いた配布の版を記し_版が変われば置き直す() {
    let project = copy_fixture("plugin-plan", "hook-release-version");
    std::fs::copy(common::plan_wasm(), project.join("plan.wasm")).unwrap();
    let data = project.join("plugin-data");
    let name = format!("owldex{}", std::env::consts::EXE_SUFFIX);
    let out = session_start_with_release(&project, &data, "1.2.3");
    assert!(out.status.success(), "{out:?}");
    assert!(data.join(&name).is_file());
    assert_eq!(
        std::fs::read_to_string(data.join("release")).unwrap(),
        "1.2.3"
    );
    let out = session_start_with_release(&project, &data, "1.2.4");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        std::fs::read_to_string(data.join("release")).unwrap(),
        "1.2.4"
    );
}

// owldex-test: claude-code.mcp-instructions
#[test]
fn 圧縮後とサブエージェントに取得済みの案内を返す() {
    let root = copy_fixture("plugin-plan", "hook-guidance");
    std::fs::copy(common::plan_wasm(), root.join("plan.wasm")).unwrap();
    owldex(&root, &["check"]);
    let out = owldex(&root, &["hook", "session-start"]);
    assert!(stdout(&out).contains("owldex://guide/plan/writing"));
    let cache = common::cached(&root.join(".owldex/plugins"), "plan", ".cwasm").unwrap();
    let before = std::fs::metadata(&cache).unwrap().modified().unwrap();
    let declarations = std::fs::read_to_string(root.join("docs/owldex.toml")).unwrap();
    declare(
        &root,
        &format!("{declarations}\n[plugins.missing]\npath = \"missing.wasm\"\n"),
    );
    for (command, event) in [
        ("session-start", "SessionStart"),
        ("subagent-start", "SubagentStart"),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_owldex"))
            .args(["hook", command])
            .current_dir(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = serde_json::json!({"cwd": root, "source": "compact", "hook_event_name": event});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["hookSpecificOutput"]["hookEventName"], event);
        let context = json["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(context.contains("owldex://guide/plan/writing"));
        assert!(context.contains("owldex://guide/conventions"));
        assert!(json.get("systemMessage").is_none(), "{json}");
        assert!(context.contains("[missing] 準備中"), "{context}");
        assert!(common::cached(&root.join(".owldex/plugins"), "missing", ".cwasm").is_none());
        assert_eq!(
            std::fs::metadata(&cache).unwrap().modified().unwrap(),
            before
        );
    }
}
