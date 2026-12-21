//! API の軽い版のフックと検査のスクリプトを、POSIX の sh で動かして確かめる。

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

fn has(lines: &[String], needle: &str) -> bool {
    lines.iter().any(|l| l.contains(needle))
}

const LITE: &str = "plugins/api/lite";

// owldex-test: lite.check
#[test]
fn 例の定義は元の案内の例と同じで検査を通る() {
    let example = read("plugins/api/lite/skills/api/assets/example.openapi.yaml");
    assert_eq!(
        example,
        block(&read("plugins/api/src/writing.txt"), "例", "yaml")
    );
    let root = repo(
        "api-example",
        &[("docs/specs/a/pay.openapi.yaml", &example)],
    );
    assert_eq!(
        check(&format!("{LITE}/scripts/check.sh"), &root),
        (0, vec![])
    );
}

// owldex-test: lite.check
#[test]
fn api_の軽い版は版と参照と操作の誤りを示す() {
    let root = repo(
        "api-bad",
        &[
            (
                "docs/specs/a/bad.openapi.yaml",
                "openapi: 3.1.0
info:
  title: 悪い
  version: 1.0.0
paths:
  /items/{id}:
    get:
      operationId: getItem
      responses:
        '200':
          $ref: '#/components/responses/Ok'
        '404':
          description: \"\"
    post:
      operationId: getItem
      parameters:
        - name: id
          in: path
      responses:
        '201': {description: 作った}
  items:
    get:
      responses:
        '200':
          $ref: '#/components/responses/Missing'
components:
  responses:
    Ok:
      description: 取得成功
  schemas:
    A:
      $ref: 'other.yaml#/A'
",
            ),
            (
                "docs/specs/b/j.openapi.json",
                r##"{
  "openapi": "3.0.3",
  "info": {"title": "J", "version": "1"},
  "paths": {
    "/a/{x}": {
      "parameters": [{"name": "x", "in": "path", "required": true}],
      "get": {"responses": {"200": {"$ref": "#/components/responses/R"}}}
    },
    "/b": {"get": {"responses": {"200": {"$ref": "#/components/responses/Nope"}}}}
  },
  "components": {"responses": {"R": {"description": "ok"}}}
}
"##,
            ),
            ("docs/specs/c/old.openapi.yaml", "openapi: 2.0.0\n"),
            (
                "docs/specs/c/noinfo.openapi.yaml",
                "openapi: 3.0.0\ninfo:\n  title: x\nwebhooks: {}\n",
            ),
        ],
    );
    let (code, lines) = check(&format!("{LITE}/scripts/check.sh"), &root);
    assert_eq!(code, 1);
    for (file, needle) in [
        (
            "bad.openapi.yaml:25:",
            "参照先がない: #/components/responses/Missing",
        ),
        ("bad.openapi.yaml:32:", "文書外の $ref は未対応"),
        ("bad.openapi.yaml:12:", "404 の description がない"),
        (
            "bad.openapi.yaml:7:",
            "get /items/{id}: path パラメータ id がない",
        ),
        (
            "bad.openapi.yaml:15:",
            "operationId が重複している: getItem",
        ),
        ("bad.openapi.yaml:17:", "path パラメータは必須"),
        (
            "bad.openapi.yaml:21:",
            "API パスが / で始まっていない: items",
        ),
        (
            "j.openapi.json:9:",
            "参照先がない: #/components/responses/Nope",
        ),
        ("old.openapi.yaml:1:", "対応していない OpenAPI の版: 2.0.0"),
        ("noinfo.openapi.yaml:", "info.title と info.version が必要"),
        ("noinfo.openapi.yaml:", "webhooks は未対応"),
        ("noinfo.openapi.yaml:1:", "paths がない"),
    ] {
        assert!(
            lines.iter().any(|l| l.contains(file)
                && l.contains(needle)
                && l.contains("error[invalid-definition]")),
            "{file} {needle}: {lines:?}"
        );
    }
    assert!(!has(&lines, "/b: 200 の description"), "{lines:?}");
    assert!(!has(&lines, "/a/{x}"), "{lines:?}");
}

// owldex-test: lite.check
#[test]
fn api_の軽い版のフックは定義を直したときだけ問題を返す() {
    let root = repo(
        "api-hook",
        &[
            ("docs/specs/a/x.openapi.yaml", "openapi: 9.0.0\n"),
            ("docs/specs/a/index.adoc", "= A\n"),
        ],
    );
    let (code, err) = hook(
        &format!("{LITE}/scripts/post-edit.sh"),
        &root,
        "docs/specs/a/x.openapi.yaml",
    );
    assert_eq!(code, 2);
    assert!(err.contains("対応していない OpenAPI の版"), "{err}");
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
fn api_の軽い版はセッションの始めに_skill_を案内する() {
    let text = session(&format!("{LITE}/scripts/session-start.sh"));
    assert!(text.contains("owldex-lite-api:api"), "{text}");
    assert!(text.contains("/scripts/check.sh"), "{text}");
}
