//! 文書の置き場（公式プラグイン `wiki`）を、検査、MCP の検索と一覧、取り外しで確かめる。

mod common;

use std::fs;

use common::{Mcp, git, owldex, stdout, wiki_repo};

fn check_lines(root: &std::path::Path) -> Vec<String> {
    stdout(&owldex(root, &["check"]))
        .lines()
        .filter(|l| !l.contains(": suggestion["))
        .map(str::to_string)
        .collect()
}

// owldex-test: plugin-host.document-place
// owldex-test: plugins.wiki.document-place
// owldex-test: check.scope
#[test]
fn 置き場の文書の参照を確かめ_正本から置き場を指すと示す() {
    let root = wiki_repo("check");
    assert_eq!(check_lines(&root), Vec::<String>::new());

    let doc = root.join("docs/wiki/aws/rotate-key.adoc");
    let text = fs::read_to_string(&doc).unwrap();
    fs::write(
        &doc,
        text.replace("#a.one", "#a.nothing")
            .replace("limits.adoc#quota", "limits.adoc#none")
            .replace(":wiki-type: task\n", ""),
    )
    .unwrap();
    let spec = root.join("docs/specs/b/index.adoc");
    let text = fs::read_to_string(&spec).unwrap();
    fs::write(
        &spec,
        format!("{text}\nxref:../../wiki/aws/limits.adoc[上限] も見る。\n"),
    )
    .unwrap();
    assert_eq!(
        check_lines(&root),
        vec![
            "docs/specs/b/index.adoc:12:1: error[place-reference]: 正本から文書の置き場の `docs/wiki/aws/limits.adoc` を指さない。正本は置き場がなくても読めるように書く",
            "docs/wiki/aws/rotate-key.adoc:1:1: error[wiki/missing-attribute]: 文書の頭に `:wiki-type:` を書く",
            "docs/wiki/aws/rotate-key.adoc:9:3: error[broken-anchor]: アンカー `a.nothing` が `docs/specs/a/index.adoc` にない",
            "docs/wiki/aws/rotate-key.adoc:10:3: error[broken-anchor]: アンカー `none` が `docs/wiki/aws/limits.adoc` にない",
        ]
    );
}

// owldex-test: search.places
// owldex-test: plugins.wiki.ls
#[test]
fn 正本と置き場をまとめて探し_置き場で絞れ_一覧を返す() {
    let root = wiki_repo("mcp");
    let (mut mcp, _) = Mcp::start(&root);

    let all = mcp.text(
        "search",
        serde_json::json!({ "text": "一つめ", "kind": "document" }),
    );
    assert!(
        all.contains("docs/specs/a/index.adoc:1:1: document"),
        "{all}"
    );
    assert!(
        all.contains("docs/wiki/aws/rotate-key.adoc:1:1: document"),
        "{all}"
    );

    let wiki = mcp.text(
        "search",
        serde_json::json!({ "text": "一つめ", "kind": "document", "in": "wiki" }),
    );
    assert!(!wiki.contains("docs/specs/"), "{wiki}");
    assert!(wiki.contains("docs/wiki/aws/rotate-key.adoc"), "{wiki}");

    let under = mcp.text(
        "search",
        serde_json::json!({ "text": "呼び出し", "kind": "document", "under": "docs/wiki/aws/" }),
    );
    assert!(
        under.starts_with("docs/wiki/aws/limits.adoc:1:1: document 呼び出しの上限"),
        "{under}"
    );
    assert_eq!(under.lines().count(), 1, "{under}");

    let refs = mcp.text("refs", serde_json::json!({ "target": "a.one" }));
    assert!(
        refs.contains("docs/wiki/aws/rotate-key.adoc:10:3: spec"),
        "{refs}"
    );

    let ls = mcp.plugin_text("wiki", "ls", serde_json::json!({}));
    assert!(ls.contains("| docs/wiki/aws/limits.adoc | reference | 呼び出しの上限 | API の呼び出しの上限 |  | 古い |"), "{ls}");
    assert!(
        ls.contains("| docs/wiki/aws/rotate-key.adoc | task | キーを入れ替える |"),
        "{ls}"
    );
    let tasks = mcp.plugin_text("wiki", "ls", serde_json::json!({ "type": "task" }));
    assert!(!tasks.contains("limits.adoc"), "{tasks}");
    mcp.close();
}

// owldex-test: detach.handoff
// owldex-test: detach.attach
#[test]
fn 取り外すと_wiki_の書き方を_skill_に入れ_再導入で候補に出す() {
    let root = wiki_repo("detach");
    let out = owldex(&root, &["detach"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let skill =
        fs::read_to_string(root.join(".claude/skills/maintain-specifications/SKILL.md")).unwrap();
    assert!(skill.contains("## `docs/wiki/` の扱い"), "{skill}");
    assert!(
        skill.contains("### wiki の文書の置き場所と名前を決めるとき"),
        "{skill}"
    );
    assert!(skill.contains("rg '^:description:' docs/wiki"), "{skill}");
    // wiki の文書はそのまま残る。
    assert!(root.join("docs/wiki/aws/rotate-key.adoc").is_file());
    git(&root, &["add", "-A"]);

    let preview = stdout(&owldex(&root, &["attach", "--dry-run"]));
    assert!(preview.contains("プラグイン: wiki"), "{preview}");
}

// owldex-test: check.move
#[test]
fn 正本を移すと_置き場の文書の参照のパスと要件の_id_も書き換える() {
    let root = wiki_repo("mv");
    let out = owldex(&root, &["mv", "docs/specs/a", "docs/specs/b/a"]);
    let text = stdout(&out);
    assert!(
        text.contains("rewritten: docs/wiki/aws/rotate-key.adoc"),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc = fs::read_to_string(root.join("docs/wiki/aws/rotate-key.adoc")).unwrap();
    assert!(
        doc.contains("xref:../../specs/b/a/index.adoc#b.a.one[一つめ]"),
        "{doc}"
    );
    assert_eq!(check_lines(&root), Vec::<String>::new());
}

// owldex-test: check.after-edit
#[test]
fn 正本を編集した直後のフックは_それを指す置き場の文書の問題も返す() {
    use std::io::Write;
    let root = wiki_repo("post-edit");
    let a = root.join("docs/specs/a/index.adoc");
    let text = fs::read_to_string(&a)
        .unwrap()
        .replace("[[a.one]]", "[[a.uno]]");
    fs::write(&a, &text).unwrap();

    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(["hook", "post-tool"])
        .current_dir(std::env::temp_dir())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let input = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Edit",
        "cwd": root,
        "tool_input": { "file_path": a },
        "duration_ms": 10,
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let context = json["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        context.contains(
            "docs/wiki/aws/rotate-key.adoc:10:3: error[broken-anchor]: アンカー `a.one` が `docs/specs/a/index.adoc` にない"
        ),
        "{context}"
    );
}

// owldex-test: detach.handoff
// owldex-test: detach.views
#[test]
fn 取り外すと_wiki_の図も静的なファイルにし_既存の_skill_には節をまとめて足す() {
    let root = common::diagram_repo("detach-wiki");
    let spec = root.join("docs/specs/a/index.adoc");
    let text = fs::read_to_string(&spec)
        .unwrap()
        .replace("image::bad.flow.d2[描けない流れ]", "");
    fs::write(&spec, text).unwrap();
    fs::remove_file(root.join("docs/specs/a/bad.flow.d2")).unwrap();
    fs::copy(common::wiki_wasm(), root.join("wiki.wasm")).unwrap();
    let toml = root.join("docs/owldex.toml");
    let decl = fs::read_to_string(&toml).unwrap();
    fs::write(
        &toml,
        format!("{decl}\n[plugins.wiki]\npath = \"wiki.wasm\"\n"),
    )
    .unwrap();
    fs::create_dir_all(root.join("docs/wiki/release")).unwrap();
    fs::copy(
        root.join("docs/specs/a/order.flow.d2"),
        root.join("docs/wiki/release/order.flow.d2"),
    )
    .unwrap();
    let doc = root.join("docs/wiki/release/order.adoc");
    fs::write(
        &doc,
        "= 注文を流す\n:description: 注文を流す手順\n:toc: left\n:wiki-type: task\n\n== 手順\n\nimage::order.flow.d2[注文の流れ]\n",
    )
    .unwrap();
    // 前に取り外したときの Skill が残っている。
    let skill_path = root.join(".claude/skills/maintain-specifications/SKILL.md");
    fs::create_dir_all(skill_path.parent().unwrap()).unwrap();
    let old_skill = "---\nname: maintain-specifications\n\
description: 正本や関連する定義・記録を探す、読む、編集する作業に使う。\n---\n\n- 人が足した行。\n";
    fs::write(&skill_path, old_skill).unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "wiki"]);
    assert_eq!(check_lines(&root), Vec::<String>::new());

    let out = owldex(&root, &["detach"]);
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        stdout(&out)
    );
    let content = fs::read_to_string(&doc).unwrap();
    assert!(
        content.contains("image::../../shared/wiki/release/order.flow.svg[注文の流れ]"),
        "{content}"
    );
    assert!(
        root.join("docs/shared/wiki/release/order.flow.svg")
            .is_file()
    );
    assert!(!root.join("docs/wiki/release/order.flow.d2").exists());

    let skill = fs::read_to_string(&skill_path).unwrap();
    assert!(skill.starts_with(old_skill), "{skill}");
    // 節は空行を保ったまま足し、MCP を使う行と owldex のガイドへの参照を残さない。
    assert!(
        skill.contains("\n## `docs/wiki/` の扱い\n\n繰り返し使う手順"),
        "{skill}"
    );
    assert!(
        skill.contains("\n\n### wiki の文書の頭を書くとき\n\n"),
        "{skill}"
    );
    assert!(!skill.contains("MCP の"), "{skill}");
    assert!(!skill.contains("owldex://"), "{skill}");
    assert!(
        skill.contains(
            "置き場所と名前は下の「wiki の文書の置き場所と名前を決めるとき」を読んで決める"
        ),
        "{skill}"
    );
    // 箇条書きは最初の節の前に入る。
    let bullet = skill
        .find("- `docs/wiki/` は AsciiDoc の文書の置き場")
        .unwrap();
    assert!(bullet < skill.find("\n## ").unwrap(), "{skill}");
}

// owldex-test: check.fix
#[test]
fn 直すと_移した要件を指す置き場の文書の参照も書き換える() {
    let root = wiki_repo("fix");
    // 要件 `a.one` を B の文書に移す。
    let a = root.join("docs/specs/a/index.adoc");
    let text = fs::read_to_string(&a).unwrap();
    fs::write(
        &a,
        text.replace("[[a.one]]一つめ::\n見張りで変わる文。\n", ""),
    )
    .unwrap();
    let b = root.join("docs/specs/b/index.adoc");
    let text = fs::read_to_string(&b).unwrap();
    fs::write(
        &b,
        format!("{text}\n[[a.one]]一つめ::\n見張りで変わる文。\n"),
    )
    .unwrap();
    let out = owldex(&root, &["check", "--fix"]);
    let doc = fs::read_to_string(root.join("docs/wiki/aws/rotate-key.adoc")).unwrap();
    assert!(
        doc.contains("xref:../../specs/b/index.adoc#a.one[一つめ]"),
        "{doc}\n{}",
        stdout(&out)
    );
    assert!(
        stdout(&out).contains("docs/wiki/aws/rotate-key.adoc:10:3: fixed[broken-anchor]"),
        "{}",
        stdout(&out)
    );
}

// owldex-test: search.places
// owldex-test: plugin-host.document-place
#[test]
fn 動いている間に足し_書き換え_消した_wiki_の文書を探せる() {
    let root = common::git_repo("daemon", "wiki-live");
    fs::copy(common::wiki_wasm(), root.join("wiki.wasm")).unwrap();
    fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.wiki]\npath = \"wiki.wasm\"\n",
    )
    .unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["add", "-f", "wiki.wasm"]);
    git(&root, &["commit", "-q", "-m", "wiki"]);
    let (mut mcp, _) = Mcp::start(&root);
    let search = |mcp: &mut Mcp, text: &str| {
        mcp.text(
            "search",
            serde_json::json!({ "text": text, "kind": "document", "in": "wiki" }),
        )
    };

    // まだ docs/wiki/ がない。
    assert_eq!(search(&mut mcp, "上限"), "見つからない");
    fs::create_dir_all(root.join("docs/wiki/aws")).unwrap();
    let limits = root.join("docs/wiki/aws/limits.adoc");
    fs::write(
        &limits,
        "= 呼び出しの上限\n:description: API の呼び出しの上限\n:toc: left\n:wiki-type: reference\n\n[#quota]\n== 上限\n\n1 時間に 5,000 回まで。\n",
    )
    .unwrap();
    assert!(
        common::wait_until(30, || search(&mut mcp, "5,000")
            .contains("docs/wiki/aws/limits.adoc")),
        "足した文書が見つからない"
    );
    let ls = mcp.plugin_text("wiki", "ls", serde_json::json!({}));
    assert!(ls.contains("docs/wiki/aws/limits.adoc"), "{ls}");

    fs::write(
        root.join("docs/wiki/aws/rotate-key.adoc"),
        "= キーを入れ替える\n:description: キーを入れ替える\n:toc: left\n:wiki-type: task\n\n== 手順\n\n. xref:limits.adoc#quota[上限] を見る\n",
    )
    .unwrap();
    assert!(
        common::wait_until(30, || {
            mcp.text(
                "refs",
                serde_json::json!({ "target": "docs/wiki/aws/limits.adoc" }),
            )
            .contains("docs/wiki/aws/rotate-key.adoc:8:3")
        }),
        "wiki から wiki への参照を逆引きできない"
    );

    fs::write(
        &limits,
        "= 呼び出しの上限\n:description: API の呼び出しの上限\n:toc: left\n:wiki-type: reference\n\n[#quota]\n== 上限\n\n1 分に 100 回まで。\n",
    )
    .unwrap();
    assert!(
        common::wait_until(30, || search(&mut mcp, "100 回").contains("limits.adoc")),
        "書き換えた語で見つからない"
    );
    assert!(!search(&mut mcp, "5,000").contains("limits.adoc"));

    fs::remove_file(&limits).unwrap();
    assert!(
        common::wait_until(30, || !search(&mut mcp, "100 回").contains("limits.adoc")),
        "消した文書が残る"
    );
    mcp.close();
}

// owldex-test: check.after-edit
#[test]
fn wiki_の文書を編集した直後のフックは_その文書の問題を返す() {
    use std::io::Write;
    let root = wiki_repo("post-edit-wiki");
    let doc = root.join("docs/wiki/aws/rotate-key.adoc");
    let text = fs::read_to_string(&doc)
        .unwrap()
        .replace("#quota", "#none")
        .replace(":wiki-type: task\n", ":wiki-type: howto\n");
    fs::write(&doc, &text).unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(["hook", "post-tool"])
        .current_dir(std::env::temp_dir())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let input = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Edit",
        "cwd": root,
        "tool_input": { "file_path": doc },
        "duration_ms": 10,
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let context = json["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        context.contains("docs/wiki/aws/rotate-key.adoc:11:3: error[broken-anchor]"),
        "{context}"
    );
    assert!(context.contains("error[wiki/attribute-value]"), "{context}");
}
