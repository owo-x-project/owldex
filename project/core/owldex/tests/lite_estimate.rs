//! 見積もりの軽い版のフックと検査と資料を確かめる。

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
    let root = std::env::temp_dir().join(format!(
        "owldex-lite-estimate-{name}-{}",
        std::process::id()
    ));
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

const CHECK: &str = "plugins/estimate/lite/scripts/check.sh";
const HOOK: &str = "plugins/estimate/lite/scripts/post-edit.sh";
const SPEC: &str = "= 決済\n:description: 決済\n:toc: left\n\n== 要件\n\n[[commerce.card]]カードで支払える::\n本文\n\n[[commerce.cash]]現金で支払える::\n本文\n\n----\n[[commerce.example]]例::\n----\n";
const ROOT: &str = "= ルート\n:description: ルート\n:toc: left\n";

// owldex-test: lite.check
#[test]
fn 雛形の工数の表と正しい内訳は検査を通る() {
    let rates = read("plugins/estimate/lite/skills/estimate/assets/rates.toml");
    let root = repo(
        "good",
        &[
            ("docs/specs/index.adoc", ROOT),
            ("docs/specs/commerce/index.adoc", SPEC),
            ("docs/estimates/rates.toml", &rates),
            (
                "docs/estimates/breakdowns/commerce.toml",
                "[\"commerce.card\"]\nnote = \"入力画面\" # メモ\nei-mid = 1\n\n[\"commerce.cash\"]\nnote = \"確認画面\"\nei-mid = 0\n",
            ),
        ],
    );
    assert_eq!(check(CHECK, &root), (0, vec![]));
    let (code, err) = hook(HOOK, &root, "docs/estimates/breakdowns/commerce.toml");
    assert_eq!((code, err.as_str()), (0, ""));
}

// owldex-test: lite.check
#[test]
fn 形と種類と要件との対応の誤りを示す() {
    let root = repo(
        "bad",
        &[
            ("docs/specs/index.adoc", ROOT),
            ("docs/specs/commerce/index.adoc", SPEC),
            (
                "docs/estimates/rates.toml",
                "unit = \"人日\"\n\n[kinds.screen]\nlabel = \"画面\"\ndesign = 0.5\nimpl = 2.0\nunit-test = 1.0\nai-hours = 0.5\n",
            ),
            (
                "docs/estimates/breakdowns/commerce.toml",
                "[\"commerce.card\"]\nnote = \"入力画面\"\nscreen = 2\napi = 1\n\n[\"commerce.gone\"]\nnote = \"\"\nscreen = -1\n",
            ),
            (
                "docs/estimates/breakdowns/other.toml",
                "[\"commerce.card\"]\nnote = \"x\"\n",
            ),
            ("docs/estimates/memo.md", ""),
        ],
    );
    let (code, lines) = check(CHECK, &root);
    assert_eq!(code, 1);
    let text = lines.join("\n");
    for want in [
        "rates.toml:3: error[invalid-file]: 作業の種類 `screen` の `ai-hours` と `ai-tokens`",
        "commerce.toml:4: error[unknown-kind]: 作業の種類 `api` が工数の表にない",
        "commerce.toml:6: error[orphan-breakdown]: 要件 `commerce.gone` が正本にない",
        "commerce.toml:8: error[invalid-file]: 要件 `commerce.gone` の作業の種類 `screen` には、個数を 0 以上の整数で書く",
        "commerce.toml:6: error[invalid-file]: 要件 `commerce.gone` の内訳に、考えた理由の短いメモを `note` で書く",
        "other.toml:1: error[invalid-file]: 内訳のファイルの名前 `other`",
        "other.toml:1: error[orphan-breakdown]: 要件 `commerce.card` の内訳は `docs/estimates/breakdowns/commerce.toml` に書く",
        "memo.md:1: error[invalid-file]",
        "docs/specs/commerce/index.adoc:10: warning[missing-breakdown]: 要件 `commerce.cash`",
    ] {
        assert!(text.contains(want), "{want} がない:\n{text}");
    }
    assert!(!text.contains("commerce.example"), "{text}");
    let (code, err) = hook(HOOK, &root, "docs/specs/commerce/index.adoc");
    assert_eq!(code, 2);
    assert!(err.contains("missing-breakdown"), "{err}");
}

// owldex-test: lite.check
#[test]
fn 見積もりを始めていなければ何も示さない() {
    let root = repo("none", &[("docs/specs/commerce/index.adoc", SPEC)]);
    assert_eq!(check(CHECK, &root), (0, vec![]));
}

// owldex-test: lite.session
#[test]
fn セッションの始めに_skill_と検査を案内する() {
    let text = session("plugins/estimate/lite/scripts/session-start.sh");
    assert!(text.contains("owldex-lite-estimate:estimate"), "{text}");
    assert!(text.contains("scripts/check.sh"), "{text}");
}

// owldex-test: lite.skills
#[test]
fn 資料は元のプラグインと同じ中身にする() {
    let guide = read("plugins/estimate/src/guide.rs");
    assert_eq!(
        read("plugins/estimate/lite/skills/estimate/assets/rates.toml"),
        fenced(&guide, "pub const RATES", "```toml")
    );
    let skill = read("plugins/estimate/lite/skills/estimate/SKILL.md")
        + &read("plugins/estimate/lite/skills/estimate/references/function-point.md");
    let body = &guide
        [guide.find("pub const BREAKDOWN").unwrap()..guide.find("// end::instructions[]").unwrap()];
    for line in body
        .lines()
        .filter(|l| {
            (l.starts_with("- ")
                || l.starts_with("   - ")
                || l.starts_with('|')
                || l.starts_with("1. "))
        })
        .filter(|l| !l.contains("`show`"))
    {
        assert!(
            skill.contains(line.trim_end()),
            "Skill に元の案内の行がない: {line}"
        );
    }
}
