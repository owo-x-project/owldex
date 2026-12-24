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
                "= ルート\n:toc: left\n\n[[root-req]]要件::\nxref:a/index.adoc#a.ok[ok] xref:a/index.adoc#a.none[none] `xref:x.adoc[例]`\n\n----\n[[a.ok]]例\nxref:nothing.adoc[例]\n----\n\nimage::a/missing.svg[]\n",
            ),
            (
                "docs/specs/a/index.adoc",
                "= A\n:toc: left\n\n[[a.ok]]よい::\nx\n[[root-req]]重なり::\nx\n",
            ),
        ],
    );
    let (code, lines) = check("claude-code-lite/scripts/check.sh", &root);
    assert_eq!(code, 1);
    assert_eq!(
        lines,
        [
            "docs/specs/index.adoc:4: error[duplicate-id]: 要件の ID `root-req` が docs/specs/a/index.adoc:6 と重なっている",
            "docs/specs/index.adoc:5: error[xref-target]: `docs/specs/a/index.adoc` に ID `a.none` がない",
            "docs/specs/index.adoc:12: error[image-target]: `a/missing.svg` がない",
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
fn 本体の軽い版は文書の頭と名前と設計とコードからの参照を示す() {
    let root = repo(
        "shape",
        &[
            (
                "docs/specs/index.adoc",
                "= ルート\n:description: d\n:foo: x\n\n本文\n",
            ),
            ("docs/specs/Bad_Node/index.adoc", "見出しのない文書\n"),
            (
                "docs/specs/Bad_Node/requirements.adoc",
                "= 要件\n:description: d\n:toc: left\n\n[[x.designed]]設計あり::\na\n\n[[x.bare]]設計なし::\nb\n",
            ),
            (
                "docs/specs/Bad_Node/design.adoc",
                "= 設計\n:description: d\n:toc: right\n\nxref:requirements.adoc#x.designed[設計あり]\n",
            ),
            ("docs/specs/Pic.png", ""),
            ("docs/specs/memo.adoc", "= メモ\n:toc: left\n"),
            ("docs/wiki/a.adoc", "= 手順\n:wiki-type: task\n"),
            (
                "src/a.rs",
                "// owldex-impl: x.bare\n    # owldex-test: x.designed\nlet s = \"// owldex-impl: x.none\";\n/* owldex-impl: nope */\n",
            ),
        ],
    );
    let (code, mut lines) = check("claude-code-lite/scripts/check.sh", &root);
    assert_eq!(code, 1);
    lines.sort();
    assert_eq!(
        lines,
        [
            "docs/specs/Bad_Node/:1: error[node-name]: ノードの名前 `Bad_Node` は、小文字の英字と数字をハイフンでつないだ形にする",
            "docs/specs/Bad_Node/design.adoc:3: error[toc-left]: 目次の指定は `:toc: left` とする",
            "docs/specs/Bad_Node/index.adoc:1: error[missing-title]: 文書の頭に `= タイトル` がない",
            "docs/specs/Bad_Node/requirements.adoc:8: error[undesigned-requirement]: 要件 `x.bare` を `design.adoc` か `architecture.adoc` から参照していない。設計で足すことがなければ「要件のとおりに作るもの」の節に並べる",
            "docs/specs/Bad_Node/requirements.adoc:8: error[untested-requirement]: 要件 `x.bare` は `owldex-impl:` で実装から指されているが、`owldex-test:` で指すテストがない",
            "docs/specs/Pic.png:1: error[attached-file-name]: 付随ファイルの名前 `Pic.png` は、`<名前>.<種類>.<拡張子>` にし、名前は小文字の英字と数字をハイフンでつないだ形にする",
            "docs/specs/index.adoc:1: error[toc-left]: 文書の頭に `:toc: left` がない",
            "docs/specs/index.adoc:3: error[disallowed-attribute]: 属性 `foo` は書けない。文書の頭に書けるのはタイトル、説明、目次の指定だけ",
            "docs/specs/memo.adoc:1: error[unknown-file]: `memo.adoc` は正本の 4 種類のファイル（index、requirements、architecture、design）ではない",
            "src/a.rs:4: error[broken-code-reference]: `owldex-impl:` が指す要件 `nope` がない",
        ]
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
// owldex-test: plugins.decisions.sources
#[test]
fn 取捨選択の記録の軽い版は_sources_の形を示す() {
    let record = |id: &str, sources: &str| {
        format!(
            r#"{{"id": "{id}", "about": "index.adoc", "sources": {sources}, "rejected": "r", "reason": "y"}}"#
        )
    };
    let text = [
        record(
            "ok",
            r#"[{"title": "t, ]}", "url": "https://e.com"}, {"url":"http://e.com/a","title":"u"}]"#,
        ),
        record("empty", "[]"),
        record("text", r#""https://e.com""#),
        record("no-title", r#"[{"url": "https://e.com"}]"#),
        record(
            "extra",
            r#"[{"title": "t", "url": "https://e.com", "date": "x"}]"#,
        ),
        record("scheme", r#"[{"title": "t", "url": "docs/a.md"}]"#),
        record("open", r#"[{"title": "t""#),
    ]
    .join("\n");
    let root = repo(
        "sources",
        &[
            ("docs/specs/index.adoc", "= A\n"),
            ("docs/decisions/index.jsonl", &text),
        ],
    );
    let (code, lines) = check("plugins/decisions/lite/scripts/check.sh", &root);
    assert_eq!(code, 1);
    let form = "error[decisions/source-form]: `sources` の 1 件は、文字列の `title` と `url` だけを持つ形にする";
    let list = "error[decisions/source-form]: `sources` は 1 件以上の並びにする。資料がなければ `sources` を書かない";
    assert_eq!(
        lines,
        [
            format!("docs/decisions/index.jsonl:2: {list}"),
            format!("docs/decisions/index.jsonl:3: {list}"),
            format!("docs/decisions/index.jsonl:4: {form}"),
            format!("docs/decisions/index.jsonl:5: {form}"),
            "docs/decisions/index.jsonl:6: error[decisions/source-form]: `sources` の `url` は `https://` か `http://` で始める".to_string(),
            "docs/decisions/index.jsonl:7: error[decisions/invalid-record]: `sources` の値を閉じる".to_string(),
        ]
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

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// 変わった要件とコードの一覧を出し、終了コード、標準出力、標準エラーを返す。
fn changes(root: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new("sh")
        .arg(project().join("claude-code-lite/scripts/changes.sh"))
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

// owldex-test: lite.skills
// owldex-test: search.changes
#[test]
fn 本体の軽い版は変わった要件と_それを指すコードが変わったかを一覧にする() {
    let mark = |kind: &str, id: &str| format!("// owldex-{kind}: {id}\n");
    let spec = "= A\n:description: A\n:toc: left\n\n== 要件\n\n[[a.one]]一つめ::\n文。xref:b/index.adoc#b.one[B] を見る。\n\n[[a.two]]二つめ::\n文。\n\n[[a.gone]]消える::\n文。\n\n[[a.moved]]移る::\nxref:b/index.adoc#b.one[B]\n\n== ほか\n\n文。\n";
    let one = format!("{}fn one() {{}}\n", mark("impl", "a.one"));
    let two = format!("{}fn two() {{}}\n", mark("test", "a.two"));
    let root = repo(
        "changes",
        &[
            ("docs/specs/index.adoc", spec),
            ("src/一.rs", &format!("{one}\n{two}")),
        ],
    );
    let (code, _, err) = changes(&root, &[]);
    assert_eq!(code, 2, "git のリポジトリでなければ止まる: {err}");
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    let none = "変わった要件\nなし\n\nコードだけが変わった要件\nなし\n";
    let (code, out, _) = changes(&root, &[]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("比べる相手: main から分かれた所（"),
        "{out}"
    );
    assert!(out.ends_with(none), "{out}");

    // 要件を変え、足し、消し、ほかの文書へ移す。コードは、前に行を足し、二つめだけを変える。
    let edited = spec
        .replace("一つめ::\n文。", "一つめ::\n変えた文。")
        .replace(
            "[[a.gone]]消える::\n文。\n\n",
            "[[a.new]]増える::\n文。\n\n",
        )
        .replace("[[a.moved]]移る::\nxref:b/index.adoc#b.one[B]\n\n", "");
    fs::write(root.join("docs/specs/index.adoc"), edited).unwrap();
    fs::create_dir_all(root.join("docs/specs/c")).unwrap();
    fs::write(
        root.join("docs/specs/c/index.adoc"),
        "= C\n:description: C\n:toc: left\n\n== 要件\n\n[[a.moved]]移る::\nxref:../b/index.adoc#b.one[B]\n",
    )
    .unwrap();
    fs::write(
        root.join("src/一.rs"),
        format!("use x;\n\n{one}\n{}", two.replace("two()", "second()")),
    )
    .unwrap();
    let (code, out, _) = changes(&root, &["main"]);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "比べる相手: main\n\n変わった要件\n\
         docs/specs/index.adoc:7:1: 変わった a.one 一つめ（指しているコードに変更なし）\n  \
         src/一.rs:3:17: impl 変更なし\n\
         docs/specs/index.adoc:13:1: 増えた a.new 増える（コードからの印なし）\n\
         docs/specs/index.adoc: 消えた a.gone 消える\n\n\
         コードだけが変わった要件\n\
         docs/specs/index.adoc:10:1: a.two 二つめ\n  \
         src/一.rs:6:17: test 変更あり\n"
    );

    // ID の書き換えと、ファイルの移動だけなら、コードは変わったものとしない。
    fs::remove_dir_all(root.join("docs/specs/c")).unwrap();
    fs::write(
        root.join("docs/specs/index.adoc"),
        spec.replace("[[a.one]]", "[[a.uno]]"),
    )
    .unwrap();
    fs::remove_file(root.join("src/一.rs")).unwrap();
    fs::write(
        root.join("src/moved.rs"),
        format!("{one}\n{two}").replace("a.one", "a.uno"),
    )
    .unwrap();
    let (_, out, _) = changes(&root, &[]);
    assert!(
        out.contains("増えた a.uno 一つめ\n  src/moved.rs:1:17: impl 変更なし\n"),
        "{out}"
    );
    assert!(!out.contains("変更あり"), "{out}");

    // 印ごと消したコードも示す。
    fs::write(root.join("docs/specs/index.adoc"), spec).unwrap();
    fs::write(root.join("src/moved.rs"), &one).unwrap();
    let (_, out, _) = changes(&root, &[]);
    assert!(
        out.ends_with("コードだけが変わった要件\ndocs/specs/index.adoc:10:1: a.two 二つめ\n  src/一.rs: test 印が消えた\n"),
        "{out}"
    );

    let (code, _, err) = changes(&root, &["nothing"]);
    assert_eq!(code, 2);
    assert!(err.contains("`nothing`"), "{err}");
}

// owldex-test: lite.skills
#[test]
fn 変わった要件の一覧は_git_の設定と_無視したファイルと_リポジトリの途中の場所に左右されない() {
    let mark = |kind: &str, id: &str| format!("// owldex-{kind}: {id}\n");
    let spec = "= A\n:description: A\n:toc: left\n\n== 要件\n\n[[a.one]]一つめ::\n文。\n";
    let root = repo(
        "changes-config",
        &[
            (".gitignore", "gen.rs\n"),
            ("app/docs/specs/index.adoc", spec),
            (
                "app/src/a.rs",
                &format!("{}fn one() {{}}\n", mark("impl", "a.one")),
            ),
            (
                "app/src/gen.rs",
                &format!("{}fn gen() {{}}\n", mark("test", "a.one")),
            ),
        ],
    );
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "submodule.recurse", "true"]);
    git(&root, &["config", "color.ui", "always"]);
    git(&root, &["config", "color.grep", "always"]);
    git(&root, &["add", "-A"]);
    git(&root, &["add", "-f", "app/src/gen.rs"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    let app = root.join("app");
    fs::write(
        app.join("docs/specs/index.adoc"),
        spec.replace("文。", "変えた文。"),
    )
    .unwrap();
    fs::write(
        app.join("src/a.rs"),
        format!("use x;\n{}fn one() {{}}\n", mark("impl", "a.one")),
    )
    .unwrap();
    let (code, out, err) = changes(&app, &["main"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (
            0,
            "比べる相手: main\n\n変わった要件\n\
             docs/specs/index.adoc:7:1: 変わった a.one 一つめ（指しているコードに変更なし）\n  \
             src/a.rs:2:17: impl 変更なし\n  \
             src/gen.rs:1:17: test 変更なし\n\n\
             コードだけが変わった要件\nなし\n",
            ""
        )
    );
}
