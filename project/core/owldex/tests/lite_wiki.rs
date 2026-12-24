//! wiki の軽い版のフックと検査と一覧と雛形を確かめる。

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
    let root = std::env::temp_dir().join(format!("owldex-lite-wiki-{name}-{}", std::process::id()));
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

const CHECK: &str = "plugins/wiki/lite/scripts/check.sh";
const HOOK: &str = "plugins/wiki/lite/scripts/post-edit.sh";
const KINDS: [&str; 5] = ["task", "troubleshooting", "research", "limits", "concept"];

fn asset(kind: &str) -> String {
    read(&format!("plugins/wiki/lite/skills/wiki/assets/{kind}.adoc"))
}

// owldex-test: lite.check
#[test]
fn 雛形から書いた文書は検査を通る() {
    let files: Vec<(String, String)> = KINDS
        .iter()
        .map(|k| (format!("docs/wiki/topic/{k}.adoc"), asset(k)))
        .collect();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let root = repo("good", &refs);
    assert_eq!(check(CHECK, &root), (0, vec![]));
    let (code, err) = hook(HOOK, &root, "docs/wiki/topic/task.adoc");
    assert_eq!((code, err.as_str()), (0, ""));
}

// owldex-test: lite.check
#[test]
fn 名前と深さと文書の頭と要件の形の誤りを示す() {
    let root = repo(
        "bad",
        &[
            (
                "docs/wiki/aws/a/b/deep.adoc",
                "= x\n:wiki-type: memo\n:wiki-verified: 2026-1-1 bob\n:wiki-stale-after: soon\n:wiki-superseded-by: ../nope.adoc\n\n[[a.b]]要件::\n本文\n----\n[[c.d]]例::\n----\n",
            ),
            (
                "docs/wiki/Bad/x.adoc",
                "= y\n:description: d\n:wiki-type: task\n",
            ),
        ],
    );
    let (code, lines) = check(CHECK, &root);
    assert_eq!(code, 1);
    let text = lines.join("\n");
    for want in [
        "docs/wiki/Bad/x.adoc:1: error[file-name]",
        "deep.adoc:1: error[depth]",
        "deep.adoc:7: error[requirement-form]",
        "deep.adoc:1: error[missing-attribute]: 文書の頭に `:description:` を書く",
        "deep.adoc:2: error[attribute-value]: `:wiki-type:`",
        "deep.adoc:3: error[attribute-value]: `:wiki-verified:`",
        "deep.adoc:4: error[attribute-value]: `:wiki-stale-after:`",
        "deep.adoc:5: error[superseded-by]",
    ] {
        assert!(text.contains(want), "{want} がない:\n{text}");
    }
    assert!(!text.contains("deep.adoc:10:"), "{text}");
    let (code, err) = hook(HOOK, &root, "docs/wiki/Bad/x.adoc");
    assert_eq!(code, 2);
    assert!(err.contains("file-name"), "{err}");
}

// owldex-test: lite.skills
#[test]
fn 一覧は種類と状態で絞れる() {
    let root = repo(
        "list",
        &[
            (
                "docs/wiki/aws/old.adoc",
                "= 古い\n:description: 古い事実\n:wiki-type: reference\n:wiki-stale-after: 2000-01-01\n",
            ),
            (
                "docs/wiki/aws/moved.adoc",
                "= 移した\n:description: 移した\n:wiki-type: task\n:wiki-superseded-by: old.adoc\n",
            ),
            (
                "docs/wiki/dev/setup.adoc",
                "= 作る\n:description: 作る\n:wiki-type: task\n",
            ),
        ],
    );
    let list = |args: &[&str]| {
        let out = Command::new("sh")
            .arg(project().join("plugins/wiki/lite/scripts/list.sh"))
            .arg(&root)
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let all = list(&[]);
    assert_eq!(all.lines().count(), 3, "{all}");
    assert!(
        all.contains("docs/wiki/aws/old.adoc\treference\t\t古い\t古い\t古い事実"),
        "{all}"
    );
    assert!(
        all.contains("docs/wiki/aws/moved.adoc\ttask\t\t置き換え済み"),
        "{all}"
    );
    assert_eq!(list(&["aws", "task"]).lines().count(), 1);
    assert_eq!(list(&["", "task"]).lines().count(), 2);
}

// owldex-test: lite.session
#[test]
fn セッションの始めに_skill_と一覧と検査を案内する() {
    let text = session("plugins/wiki/lite/scripts/session-start.sh");
    assert!(text.contains("owldex-lite-wiki:wiki"), "{text}");
    assert!(text.contains("scripts/list.sh"), "{text}");
    assert!(text.contains("scripts/check.sh"), "{text}");
}

// owldex-test: lite.skills
#[test]
fn 雛形と案内は元のプラグインと同じ中身にする() {
    let source = read("plugins/wiki/src/lib.rs");
    let skill = read("plugins/wiki/lite/skills/wiki/SKILL.md");
    for kind in KINDS {
        let example = &source[source
            .find(&format!("const EXAMPLE_{}", kind.to_uppercase()))
            .unwrap()..];
        assert_eq!(
            asset(kind),
            fenced(example, "見本", "```asciidoc"),
            "{kind}"
        );
        let how = &example[example.find("書き方").unwrap()..example.find("\n\n見本").unwrap()];
        let reference = read(&format!(
            "plugins/wiki/lite/skills/wiki/references/{kind}.md"
        ));
        assert!(reference.starts_with(&format!("{how}\n\n")), "{kind}");
        assert!(skill.contains(&format!("(references/{kind}.md)")), "{kind}");
    }
    let guides =
        &source[source.find("const WRITING").unwrap()..source.find("const EXAMPLE_TASK").unwrap()];
    for line in guides
        .lines()
        .filter(|l| l.starts_with("- ") || l.starts_with("  - ") || l.starts_with("| "))
        .filter(|l| {
            !l.contains("owldex://")
                && !l.contains("MCP")
                && !l.contains("owldex がない")
                && !l.contains("UI の目次")
        })
    {
        assert!(
            skill.contains(line.trim_end().trim_end_matches("\"#;")),
            "Skill に元の案内の行がない: {line}"
        );
    }
}
