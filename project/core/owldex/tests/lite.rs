//! 軽い版の検査のスクリプトを、POSIX の sh で動かして確かめる。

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

// owldex-test: lite.check
#[test]
fn 本体の軽い版は_id_の重なりと参照の行き先を示す() {
    let root = repo(
        "core",
        &[
            (
                "docs/specs/index.adoc",
                "= ルート\n\n[[root-req]]要件::\nxref:a/index.adoc#a.ok[ok] xref:a/index.adoc#a.none[none] `xref:x.adoc[例]`\n\n----\n[[a.ok]]例\nxref:nothing.adoc[例]\n----\n\nimage::a/missing.svg[]\n",
            ),
            (
                "docs/specs/a/index.adoc",
                "= A\n\n[[a.ok]]よい::\nx\n[[root-req]]重なり::\nx\n",
            ),
        ],
    );
    let (code, lines) = check("claude-code-lite/scripts/check.sh", &root);
    assert_eq!(code, 1);
    assert_eq!(
        lines,
        [
            "docs/specs/index.adoc:3: error[duplicate-id]: 要件の ID `root-req` が docs/specs/a/index.adoc:5 と重なっている",
            "docs/specs/index.adoc:4: error[xref-target]: `docs/specs/a/index.adoc` に ID `a.none` がない",
            "docs/specs/index.adoc:11: error[image-target]: `a/missing.svg` がない",
        ]
    );

    let (code, message) = hook(
        "claude-code-lite/scripts/post-edit.sh",
        &root,
        "docs/specs/index.adoc",
    );
    assert_eq!(code, 2);
    assert!(message.contains("error[xref-target]"), "{message}");
    assert_eq!(
        hook(
            "claude-code-lite/scripts/post-edit.sh",
            &root,
            "src/main.rs"
        )
        .0,
        0
    );
}

// owldex-test: lite.check
#[test]
fn このリポジトリの文書と記録は軽い版の検査を通る() {
    let root = project().join("..");
    assert!(root.join("docs/specs").is_dir());
    assert_eq!(
        check("claude-code-lite/scripts/check.sh", &root),
        (0, vec![])
    );
    assert_eq!(
        check("plugins/decisions/lite/scripts/check.sh", &root),
        (0, vec![])
    );
}

// owldex-test: lite.check
#[test]
fn 作業計画の軽い版はファイル名と待つ先と見出しを示す() {
    let full = "# x\n## 開始時の指示\n## 目的と前提\n## 作業\n## 受け持つ置き場\n## 完了条件\n";
    let root = repo(
        "plan",
        &[
            ("docs/plans/main/phase-01-auto-good.md", full),
            (
                "docs/plans/main/phase-01-discussion-dup.md",
                "# x\n## 開始時の指示\n## 目的と前提\n```\n## 完了条件\n```\n## 持ち越し\n",
            ),
            ("docs/plans/main/phase-02-later-bad.md", full),
            (
                "docs/plans/web/phase-01-auto-screen--after-main-09.md",
                full,
            ),
            (
                "docs/plans/web/phase-02-auto-more--after-main-07+web-01.md",
                full,
            ),
        ],
    );
    let (code, lines) = check("plugins/plan/lite/scripts/check.sh", &root);
    assert_eq!(code, 1);
    assert_eq!(
        lines,
        [
            "docs/plans/main/phase-01-discussion-dup.md:1: error[plan/duplicate-number]: 担当 `main` の番号 `01` が docs/plans/main/phase-01-auto-good.md と重なっている",
            "docs/plans/main/phase-02-later-bad.md:1: error[plan/file-name]: 種類 `later` は `auto`、`discussion`、`review` のどれかにする",
            "docs/plans/main/phase-01-discussion-dup.md:7: error[plan/carryover-section]: 持ち越しを溜める節「持ち越し」を置かない。後続のフェーズか枝番のフェーズに振り分ける",
            "docs/plans/main/phase-01-discussion-dup.md:1: error[plan/missing-heading]: `## 完了条件` の見出しがない",
            "docs/plans/web/phase-02-auto-more--after-main-07+web-01.md:1: error[plan/after-target]: `--after-` の `main-07` のフェーズがない",
            "docs/plans/web/phase-02-auto-more--after-main-07+web-01.md:1: error[plan/after-same-assignee]: `--after-` に同じ担当のフェーズ `web-01` を書かない",
        ]
    );
    assert_eq!(
        hook(
            "plugins/plan/lite/scripts/post-edit.sh",
            &root,
            "docs/plans/main/phase-01-auto-good.md"
        )
        .0,
        2
    );
}

// owldex-test: lite.check
#[test]
fn 取捨選択の記録の軽い版は形と_id_と行き先を示す() {
    let root = repo(
        "decisions",
        &[
            ("docs/specs/a/index.adoc", "= A\n\n[[a.x]]x::\ny\n"),
            (
                "docs/decisions/a.jsonl",
                concat!(
                    r#"{"id": "one", "about": "a/index.adoc#a.x", "rejected": "案 \"引用\"", "reason": "理由"}"#,
                    "\n",
                    r#"{"id": "one", "about": "a/index.adoc#a.y", "rejected": "x", "reason": "y"}"#,
                    "\n",
                    r#"{"id": "two", "about": "a/index.adoc", "rejected": "x"}"#,
                    "\n",
                    "not json\n",
                ),
            ),
        ],
    );
    let (code, lines) = check("plugins/decisions/lite/scripts/check.sh", &root);
    assert_eq!(code, 1);
    assert_eq!(
        lines,
        [
            "docs/decisions/a.jsonl:2: error[decisions/duplicate-id]: `id` の `one` が docs/decisions/a.jsonl:1 と重なっている",
            "docs/decisions/a.jsonl:2: error[decisions/about-target]: `docs/specs/a/index.adoc` に ID `a.y` がない",
            "docs/decisions/a.jsonl:3: error[decisions/invalid-record]: `reason` を書く",
            "docs/decisions/a.jsonl:4: error[decisions/invalid-record]: JSON のオブジェクトにする",
        ]
    );
    assert_eq!(
        hook(
            "plugins/decisions/lite/scripts/post-edit.sh",
            &root,
            "docs/decisions/a.jsonl"
        )
        .0,
        2
    );
}
