//! DB の軽い版のフックと検査のスクリプトを、POSIX の sh で動かして確かめる。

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

const LITE: &str = "plugins/database/lite";

// owldex-test: lite.check
#[test]
fn 例の定義は元の案内の例と同じで検査を通る() {
    let example = read("plugins/database/lite/skills/database/assets/example.schema.dbml");
    assert_eq!(
        example,
        block(&read("plugins/database/src/writing.txt"), "例", "dbml")
    );
    let root = repo(
        "database-example",
        &[("docs/specs/a/c.schema.dbml", &example)],
    );
    assert_eq!(
        check(&format!("{LITE}/scripts/check.sh"), &root),
        (0, vec![])
    );
}

// owldex-test: lite.check
#[test]
fn db_の軽い版はテーブルと列の重なりと参照の誤りを示す() {
    let root = repo(
        "database-bad",
        &[
            (
                "docs/specs/a/bad.schema.dbml",
                "Project a { database_type: 'PostgreSQL' }
Project b { }
Table users as U {
  id bigint [pk]
  id int
  Note: '''
  複数行 { の文字列
  '''
}
Table \"sales\".\"orders\" {
  id bigint [pk]
  user_id bigint [ref: > U.id, note: 'x']
  owner_id bigint [ref: > users.owner]
  indexes {
    (id, user_id) [unique]
  }
}
Table users {
  x int
}
Ref: sales.orders.user_id > users.id
Ref fk {
  sales.orders.(id, user_id) - nothing.(a, b)
}
Ref: orders.id > users.id // public.orders がない
",
            ),
            ("docs/specs/a/open.schema.dbml", "Table t {\n  id int\n"),
        ],
    );
    let (code, lines) = check(&format!("{LITE}/scripts/check.sh"), &root);
    assert_eq!(code, 1);
    for (file, needle) in [
        ("bad.schema.dbml:2:", "複数の Project は別ファイルに分ける"),
        ("bad.schema.dbml:5:", "列 public.users.id が重なっている"),
        (
            "bad.schema.dbml:18:",
            "テーブル public.users が重なっている",
        ),
        ("bad.schema.dbml:13:", "列 public.users.owner がない"),
        ("bad.schema.dbml:23:", "テーブル public.nothing がない"),
        ("bad.schema.dbml:25:", "テーブル public.orders がない"),
        ("open.schema.dbml:2:", "{ と } の数が合わない"),
    ] {
        assert!(
            lines.iter().any(|l| l.contains(file)
                && l.contains(needle)
                && l.contains("error[invalid-definition]")),
            "{file} {needle}: {lines:?}"
        );
    }
    assert_eq!(lines.len(), 7, "{lines:?}");
}

// owldex-test: lite.check
#[test]
fn db_の軽い版のフックは定義を直したときだけ問題を返す() {
    let root = repo(
        "database-hook",
        &[
            ("docs/specs/a/x.schema.dbml", "Ref: a.b > c.d\n"),
            ("docs/specs/a/index.adoc", "= A\n"),
        ],
    );
    let (code, err) = hook(
        &format!("{LITE}/scripts/post-edit.sh"),
        &root,
        "docs/specs/a/x.schema.dbml",
    );
    assert_eq!(code, 2);
    assert!(err.contains("テーブル public.a がない"), "{err}");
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
fn db_の軽い版はセッションの始めに_skill_を案内する() {
    let text = session(&format!("{LITE}/scripts/session-start.sh"));
    assert!(text.contains("owldex-lite-database:database"), "{text}");
    assert!(text.contains("/scripts/check.sh"), "{text}");
}
