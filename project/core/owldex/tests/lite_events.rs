//! イベントの軽い版のフックと検査のスクリプトを、POSIX の sh で動かして確かめる。

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(project().join(path)).unwrap()
}

/// 文書の中で、`after` のあとに最初に現れる ```<lang> のコードブロックの中身。
fn block(text: &str, after: &str, lang: &str) -> String {
    let start = text.find(after).unwrap();
    let rest = &text[start..];
    let open = format!("```{lang}\n");
    let body = &rest[rest.find(&open).unwrap() + open.len()..];
    body[..body.find("```").unwrap()].to_string()
}

fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("owldex-lite-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

/// 検査を動かし、終了コードと出力の行を返す。
fn check(script: &str, root: &Path) -> (i32, Vec<String>) {
    let out = Command::new("sh")
        .arg(project().join(script))
        .arg(root)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    (
        out.status.code().unwrap(),
        text.lines().map(str::to_string).collect(),
    )
}

/// 編集の直後のフックに、編集したファイルを渡す。
fn hook(script: &str, root: &Path, file: &str) -> (i32, String) {
    let mut child = Command::new("sh")
        .arg(project().join(script))
        .env("CLAUDE_PROJECT_DIR", root)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input =
        serde_json::json!({"tool_name": "Edit", "tool_input": {"file_path": root.join(file)}});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// セッションの始めのフックの出力。
fn session(script: &str) -> String {
    let out = Command::new("sh")
        .arg(project().join(script))
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

const LITE: &str = "plugins/events/lite";

// owldex-test: lite.check
#[test]
fn 例とスキーマは元と同じで例は検査を通る() {
    let guide = read("plugins/events/src/guide.rs");
    let asyncapi = read("plugins/events/lite/skills/events/assets/example.asyncapi.yaml");
    let internal = read("plugins/events/lite/skills/events/assets/example.events.yaml");
    assert_eq!(asyncapi, block(&guide, "pub const MESSAGING", "yaml"));
    assert_eq!(internal, block(&guide, "pub const INTERNAL", "yaml"));
    assert_eq!(
        read("plugins/events/lite/skills/events/references/internal-v1.schema.json"),
        read("plugins/events/schema/internal-v1.schema.json")
    );
    // YAML と JSON を読む部分は API の軽い版と同じ中身を持つ
    assert_eq!(
        read("plugins/events/lite/scripts/tree.awk"),
        read("plugins/api/lite/scripts/tree.awk")
    );
    let root = repo(
        "events-example",
        &[
            ("docs/specs/a/pay.asyncapi.yaml", &asyncapi),
            ("docs/specs/a/ui.events.yaml", &internal),
        ],
    );
    assert_eq!(
        check(&format!("{LITE}/scripts/check.sh"), &root),
        (0, vec![])
    );
}

// owldex-test: lite.check
#[test]
fn イベントの軽い版は_asyncapi_の誤りを示す() {
    let root = repo(
        "events-asyncapi",
        &[
            (
                "docs/specs/a/bad.asyncapi.yaml",
                "asyncapi: 3.0.0
info:
  title: T
  version: 1.0.0
channels:
  c:
    address: c
    messages:
      m:
        $ref: '#/components/messages/M'
operations:
  o1:
    action: publish
    channel:
      $ref: '#/channels/nope'
  o2:
    action: send
    channel:
      $ref: '#/channels/c'
    messages:
      - $ref: '#/channels/c/messages/m'
      - $ref: '#/channels/c/messages/m'
      - $ref: '#/channels/c/messages/z'
    reply: {}
components:
  messages:
    M:
      traits: []
",
            ),
            ("docs/specs/a/old.asyncapi.yaml", "asyncapi: 2.6.0\n"),
            (
                "docs/specs/a/only.asyncapi.json",
                r#"{"asyncapi": "3.1.0", "info": {"title": "T", "version": "1"}, "channels": {"c": {"address": "c"}}}"#,
            ),
            ("docs/specs/a/kind.events.yaml", "asyncapi: 3.0.0\n"),
        ],
    );
    let (code, lines) = check(&format!("{LITE}/scripts/check.sh"), &root);
    assert_eq!(code, 1);
    for (file, needle) in [
        ("bad.asyncapi.yaml:15:", "参照先がない: /channels/nope"),
        (
            "bad.asyncapi.yaml:12:",
            "o1: action は send または receive にする",
        ),
        (
            "bad.asyncapi.yaml:14:",
            "o1: channel はルートの channels を参照する",
        ),
        (
            "bad.asyncapi.yaml:16:",
            "o2: 操作の traits と reply は未対応",
        ),
        ("bad.asyncapi.yaml:22:", "o2: メッセージが重複している"),
        (
            "bad.asyncapi.yaml:23:",
            "o2: チャネルのメッセージを参照する",
        ),
        (
            "bad.asyncapi.yaml:28:",
            "o2/m: メッセージの traits は未対応",
        ),
        (
            "old.asyncapi.yaml:1:",
            "対応する AsyncAPI は 3.0.0 と 3.1.0",
        ),
        ("only.asyncapi.json:", "チャネルだけの定義は未対応"),
        ("kind.events.yaml:1:", "ファイルの種類と定義が一致しない"),
    ] {
        assert!(
            lines
                .iter()
                .any(|l| l.contains(file) && l.contains(needle) && l.contains("error[contract]")),
            "{file} {needle}: {lines:?}"
        );
    }
}

// owldex-test: lite.check
#[test]
fn イベントの軽い版は内部イベントの誤りを示す() {
    let root = repo(
        "events-internal",
        &[(
            "docs/specs/a/bad.events.yaml",
            "version: 2
extra: 1
events:
  - name: a
    summary: s
    emitter: X
    listeners: [B, B]
    trigger: t
    payload: 3
    delivery: soon
    bubbles: maybe
  - name: a
    summary: s
    emitter: X
    listeners: []
    trigger: t
    payload: true
    delivery: unknown
    color: red
  - name: b
    emitter: X
    listeners: Y
    trigger: t
    payload: {}
    delivery: asynchronous
",
        )],
    );
    let (code, lines) = check(&format!("{LITE}/scripts/check.sh"), &root);
    assert_eq!(code, 1);
    for (line, needle) in [
        (":2:", "内部イベントのルートには version と events を書く"),
        (":1:", "内部イベントの version は 1 にする"),
        (":10:", "不明な delivery: soon"),
        (":7:", "a: listeners の受信先が重複している"),
        (":4:", "a: payload は JSON Schema にする"),
        (":11:", "a: bubbles は真偽値にする"),
        (":12:", "イベントが重複している: X/a"),
        (":12:", "a: 受信者が不特定の場合は description に契約を書く"),
        (":19:", "未対応のイベント項目: a"),
        (":20:", "b: summary は空でない文字列にする"),
        (":20:", "b: listeners は配列にする"),
    ] {
        assert!(
            lines.iter().any(|l| l.contains(line) && l.contains(needle)),
            "{line} {needle}: {lines:?}"
        );
    }
    assert!(!lines.iter().any(|l| l.contains("b: payload")), "{lines:?}");
}

// owldex-test: lite.check
#[test]
fn イベントの軽い版のフックは定義を直したときだけ問題を返す() {
    let root = repo(
        "events-hook",
        &[
            ("docs/specs/a/x.events.yaml", "version: 2\nevents: []\n"),
            ("docs/specs/a/index.adoc", "= A\n"),
        ],
    );
    let (code, err) = hook(
        &format!("{LITE}/scripts/post-edit.sh"),
        &root,
        "docs/specs/a/x.events.yaml",
    );
    assert_eq!(code, 2);
    assert!(err.contains("version は 1 にする"), "{err}");
    assert_eq!(
        hook(
            &format!("{LITE}/scripts/post-edit.sh"),
            &root,
            "docs/specs/a/index.adoc"
        )
        .0,
        0
    );
}

// owldex-test: lite.session
#[test]
fn イベントの軽い版はセッションの始めに_skill_を案内する() {
    let text = session(&format!("{LITE}/scripts/session-start.sh"));
    assert!(text.contains("owldex-lite-events:events"), "{text}");
    assert!(text.contains("/scripts/check.sh"), "{text}");
}
