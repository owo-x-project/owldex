//! 図の軽い版のフックと検査と資料を確かめる。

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
        std::env::temp_dir().join(format!("owldex-lite-diagram-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

/// 動かない `d2` を先に見つかる場所に置いた PATH。手元に入っている `d2` を使わずに確かめる。
fn path_without_d2(root: &Path) -> String {
    let bin = root.join(".bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("d2"), "#!/bin/sh\nexit 127\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(bin.join("d2"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    format!("{}{sep}{path}", bin.display())
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// 検査を動かし、終了コードと出力の行を返す。
fn check(root: &Path) -> (i32, Vec<String>) {
    let out = Command::new("sh")
        .arg(project().join("plugins/diagram/lite/scripts/check.sh"))
        .arg(root)
        .env("PATH", path_without_d2(root))
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    (
        out.status.code().unwrap(),
        text.lines().map(str::to_string).collect(),
    )
}

fn hook(root: &Path, file: &str) -> i32 {
    let mut child = Command::new("sh")
        .arg(project().join("plugins/diagram/lite/scripts/post-edit.sh"))
        .env("CLAUDE_PROJECT_DIR", root)
        .env("PATH", path_without_d2(root))
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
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
    child.wait().unwrap().code().unwrap()
}

// owldex-test: lite.check
#[test]
fn 図の軽い版は要る図と_svg_の古さを示す() {
    let root = repo(
        "check",
        &[
            (
                "docs/specs/architecture.adoc",
                "= 構成\n\nimage::../shared/sys.component.svg[構成]\n\n----\nimage::x.context.svg[例]\n----\n",
            ),
            (
                "docs/specs/a/architecture.adoc",
                "= A\n\nimage::../../shared/a/a.component.svg[構成]\n",
            ),
            (
                "docs/specs/b/architecture.adoc",
                "= B\n\n`image::b.component.svg[例]`\n",
            ),
            ("docs/specs/sys.component.d2", "a -> b\n"),
            ("docs/shared/sys.component.svg", "<svg/>"),
            ("docs/specs/a/a.component.d2", "a -> b\n"),
            ("docs/shared/a/a.component.svg", "<svg/>"),
            ("docs/specs/a/notes.d2", "a\n"),
            (".gitignore", "/.bin/\n"),
            ("docs/specs/c/c.flow.d2", "a -> b\n"),
        ],
    );
    // clone した直後のように時刻が D2 の方が新しくても、変更がなければ示さない。
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-qm",
            "x",
        ],
    );
    fs::write(root.join("docs/specs/sys.component.d2"), "a -> b\n").unwrap();
    // D2 を直して SVG を直していない。
    fs::write(root.join("docs/specs/a/a.component.d2"), "a -> c\n").unwrap();

    let (code, lines) = check(&root);
    assert_eq!(code, 1);
    assert_eq!(
        lines,
        [
            "docs/specs/architecture.adoc:1: error[missing-diagram]: システムと外部（利用者、外部のサービス）との関係を描く context の図を、`<名前>.context.d2` に書き、SVG にして image:: で指す",
            "docs/specs/b/architecture.adoc:1: error[missing-diagram]: 構成要素とその依存の関係を描く component の図を、`<名前>.component.d2` に書き、SVG にして image:: で指す",
            "docs/specs/a/a.component.d2:1: error[stale-svg]: D2 を直したが、SVG の `docs/shared/a/a.component.svg` を作り直していない。`d2` で作り直す",
            "docs/specs/c/c.flow.d2:1: error[missing-svg]: SVG の `docs/shared/c/c.flow.svg` がない。`d2` で作る",
        ]
    );
    assert_eq!(hook(&root, "docs/specs/a/a.component.d2"), 2);
    assert_eq!(hook(&root, "src/main.rs"), 0);
}

// owldex-test: lite.session
#[test]
fn 図の軽い版はセッションの始めに_skill_を案内する() {
    let out = Command::new("sh")
        .arg(project().join("plugins/diagram/lite/scripts/session-start.sh"))
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("owldex-lite-diagram:diagram"), "{text}");
    assert!(
        text.contains("plugins/diagram/lite/scripts/check.sh"),
        "{text}"
    );
}

// owldex-test: lite.skills
#[test]
fn 図の軽い版のサンプルと書き方は図のプラグインと同じ中身にする() {
    let dir = project().join("plugins/diagram");
    let skill = fs::read_to_string(dir.join("lite/skills/diagram/SKILL.md")).unwrap();
    for entry in fs::read_dir(dir.join("samples")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let Some(stem) = name.strip_suffix(".txt") else {
            continue;
        };
        let copy = dir.join(format!("lite/skills/diagram/references/{stem}.md"));
        assert_eq!(
            fs::read_to_string(&copy).unwrap(),
            fs::read_to_string(&path).unwrap(),
            "{}",
            copy.display()
        );
        assert!(skill.contains(&format!("references/{stem}.md")), "{stem}");
    }
    // サンプルの案内の行のほかは、図のプラグインの書き方の行がそのまま Skill にある。
    let writing =
        fs::read_to_string(dir.join("export_owldex_plugin_manifest/writing.txt")).unwrap();
    for line in writing.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.contains("owldex://")
            || line.starts_with("tag::")
            || line.starts_with("end::")
            || line.starts_with("image::")
            || line.contains("worktree の外")
            || line.contains("配置の処理は TALA")
            || line.starts_with("図は D2 で書き")
            || line == "例"
            || line.starts_with('`')
        {
            continue;
        }
        assert!(skill.contains(line), "Skill にない: {line}");
    }
}
