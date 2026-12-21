//! バッチの軽い版のフックと検査と資料を確かめる。

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("owldex-lite-batch-{name}-{}", std::process::id()));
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

// owldex-test: lite.check

/// セッションの始めのフックの出力。
fn session(script: &str) -> String {
    let out = Command::new("sh")
        .arg(project().join(script))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    String::from_utf8(out.stdout).unwrap()
}

fn read(path: &str) -> String {
    fs::read_to_string(project().join(path)).unwrap()
}

/// `text` の中の、`start` の行のあとで最初に出る ``` の囲みの中身。
fn fenced(text: &str, start: &str, fence: &str) -> String {
    let rest = &text[text.find(start).unwrap()..];
    let rest = &rest[rest.find(fence).unwrap() + fence.len() + 1..];
    let end = rest.find("\n```").unwrap();
    format!("{}\n", &rest[..end])
}

const CHECK: &str = "plugins/batch/lite/scripts/check.sh";
const HOOK: &str = "plugins/batch/lite/scripts/post-edit.sh";

const GOOD: &str = r#"version: 1
jobs:
  - id: expire-sessions
    name: 期限切れセッション削除
    description: 有効期限を過ぎたセッションを削除する
    trigger:
      type: cron
      expression: "0 3 * * MON-FRI"
      timezone: Asia/Tokyo
    timeout: 300s
    idempotent: true
    retry:
      maxAttempts: 3
      interval: 60s
    failure:
      notification: 運用監視に通知する
  - id: report
    name: 集計
    description: 削除の件数を集計する # コメント
    trigger:
      type: after
      source: expire-sessions
    dependsOn: [docs/specs/ops/other.batch.yaml#import]
"#;

const OTHER: &str = "version: 1\njobs:\n  - id: import\n    name: 取り込み\n    description: 取り込む\n    trigger:\n      type: manual\n";

// owldex-test: lite.check
#[test]
fn 正しい定義は検査を通る() {
    let root = repo(
        "good",
        &[
            ("docs/specs/ops/maintenance.batch.yaml", GOOD),
            ("docs/specs/ops/other.batch.yaml", OTHER),
        ],
    );
    assert_eq!(check(CHECK, &root), (0, vec![]));
    let (code, err) = hook(HOOK, &root, "docs/specs/ops/maintenance.batch.yaml");
    assert_eq!((code, err.as_str()), (0, ""));
}

// owldex-test: lite.check
#[test]
fn 形と依存と循環の誤りを示す() {
    let bad = r#"version: 2
jobs:
  - id: Bad_ID
    name: x
    description: y
    trigger:
      type: cron
      expression: "61 3 * *"
      timezone: Mars/Base
  - id: a
    name: a
    description: a
    color: red
    trigger:
      type: manual
    timeout: 0s
    idempotent: yes
    retry:
      maxAttempts: 0
      interval: 1s
    dependsOn:
      - b
      - missing
  - id: b
    name: b
    description: b
    trigger:
      type: after
      source: a
  - name: noid
    description: z
"#;
    let root = repo("bad", &[("docs/specs/ops/bad.batch.yaml", bad)]);
    let (code, lines) = check(CHECK, &root);
    assert_eq!(code, 1);
    let text = lines.join("\n");
    for want in [
        ":1: error[invalid-job]: 未対応の version",
        ":3: error[invalid-job]: id は小文字の英字・数字・ハイフンで書く",
        "cron は有効な5フィールド式",
        "timezone は IANA タイムゾーン名",
        ":13: error[invalid-job]: 未対応の項目 color",
        ":16: error[invalid-job]: timeout は正の単位付き時間",
        ":17: error[invalid-job]: idempotent は真偽値",
        "retry は初回を含む正の maxAttempts",
        ":30: error[invalid-job]: 必須項目 id がない",
        ":23: error[invalid-job]: 依存先がない: docs/specs/ops/bad.batch.yaml#missing",
        ":10: error[invalid-job]: 循環する依存",
        ":24: error[invalid-job]: 循環する依存",
    ] {
        assert!(text.contains(want), "{want} がない:\n{text}");
    }
    let (code, err) = hook(HOOK, &root, "docs/specs/ops/bad.batch.yaml");
    assert_eq!(code, 2);
    assert!(err.contains("循環する依存"), "{err}");
    let (code, _) = hook(HOOK, &root, "docs/specs/ops/index.adoc");
    assert_eq!(code, 0);
}

// owldex-test: lite.session
#[test]
fn セッションの始めに_skill_と検査を案内する() {
    let text = session("plugins/batch/lite/scripts/session-start.sh");
    assert!(text.contains("owldex-lite-batch:batch"), "{text}");
    assert!(text.contains("scripts/check.sh"), "{text}");
}

// owldex-test: lite.skills
#[test]
fn 資料は元のプラグインと同じ中身にする() {
    assert_eq!(
        read("plugins/batch/lite/skills/batch/references/timezones.txt"),
        read("plugins/batch/src/timezones.txt")
    );
    let guide = read("plugins/batch/src/writing.md");
    assert_eq!(
        read("plugins/batch/lite/skills/batch/assets/example.batch.yaml"),
        fenced(&guide, "例", "```yaml")
    );
    let skill = read("plugins/batch/lite/skills/batch/SKILL.md");
    for line in guide
        .lines()
        .filter(|l| l.starts_with("- ") && !l.contains("コマンド") && !l.contains("専用ページ"))
    {
        assert!(
            skill.contains(line.trim_end()),
            "Skill に元の案内の行がない: {line}"
        );
    }
    let root = repo(
        "example",
        &[(
            "docs/specs/ops/example.batch.yaml",
            &read("plugins/batch/lite/skills/batch/assets/example.batch.yaml"),
        )],
    );
    assert_eq!(check(CHECK, &root), (0, vec![]));
}
