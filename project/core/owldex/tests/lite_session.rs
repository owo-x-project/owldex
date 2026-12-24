//! 軽い版のセッションの始めの案内と、作業計画の早見表のスクリプトを、POSIX の sh で動かして確かめる。

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("owldex-lite-session-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

/// スクリプトを動かし、終了コードと標準出力を返す。
fn run(script: &str, args: &[&Path]) -> (i32, String) {
    let out = Command::new("sh")
        .arg(project().join(script))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

/// 案内が、使う Skill の名前と、検査のスクリプトの実際のパスを出すことを確かめる。
fn assert_session(plugin_dir: &str, skill: &str) {
    let (code, out) = run(&format!("{plugin_dir}/scripts/session-start.sh"), &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("`{skill}`")), "{out}");
    // Windows の Git Bash は `/d/a/...` の形で出すので、プロジェクトからのパスの部分で比べる。
    assert!(
        out.contains(&format!("/{plugin_dir}/scripts/check.sh\"")),
        "{out}"
    );
}

// owldex-test: lite.session
#[test]
fn 本体の軽い版はセッションの始めに_skill_と検査の場所を案内する() {
    assert_session("claude-code-lite", "owldex-lite:specs");
    let (_, out) = run("claude-code-lite/scripts/session-start.sh", &[]);
    assert!(out.contains("`owldex-lite:code`"), "{out}");
    assert!(out.contains("`owldex-lite:verify`"), "{out}");
    assert!(
        out.contains("/claude-code-lite/scripts/changes.sh\""),
        "{out}"
    );
}

// owldex-test: lite.session
#[test]
fn 作業計画の軽い版はセッションの始めに_skill_と検査の場所を案内する() {
    assert_session("plugins/plan/lite", "owldex-lite-plan:plan");
    let (_, out) = run("plugins/plan/lite/scripts/session-start.sh", &[]);
    assert!(out.contains("/plugins/plan/lite/scripts/ls.sh"), "{out}");
}

// owldex-test: lite.session
#[test]
fn 取捨選択の記録の軽い版はセッションの始めに_skill_と検査の場所を案内する() {
    assert_session("plugins/decisions/lite", "owldex-lite-decisions:decisions");
}

// owldex-test: lite.skills
#[test]
fn 作業計画の軽い版は担当ごとの早見表で着手できるフェーズを示す() {
    let root = repo(
        "plan-ls",
        &[
            (
                "docs/plans/main/phase-03-auto-card-payment.md",
                "# カードで支払う\n",
            ),
            (
                "docs/plans/main/phase-04-review-check--after-web-ui-01.md",
                "",
            ),
            (
                "docs/plans/web-ui/phase-01-auto-screen--after-main-03.md",
                "# 画面\n",
            ),
            ("docs/plans/main/notes.md", "形の違うファイルは載せない\n"),
        ],
    );
    let (code, out) = run("plugins/plan/lite/scripts/ls.sh", &[&root]);
    assert_eq!(code, 0, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines.contains(&"## main"), "{out}");
    assert!(
        lines.contains(&"| 03 | auto | カードで支払う | 着手できる |  |"),
        "{out}"
    );
    assert!(
        lines.contains(&"| 04 | review | check | 待ち | 03, web-ui-01 |"),
        "{out}"
    );
    assert!(lines.contains(&"## web-ui"), "{out}");
    assert!(
        lines.contains(&"| 01 | auto | 画面 | 待ち | main-03 |"),
        "{out}"
    );
    assert!(!out.contains("notes"), "{out}");

    let empty = repo("plan-ls-empty", &[]);
    let (code, out) = run("plugins/plan/lite/scripts/ls.sh", &[&empty]);
    assert_eq!(code, 0);
    assert!(out.contains("docs/plans/ がない"), "{out}");
}
