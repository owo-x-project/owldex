//! MCP サーバー（`owldex mcp`）のツールを、Claude Code の代わりに起動して確かめる。

mod common;
#[path = "../../plugin-host/tests/common/server.rs"]
mod server;

use common::{Mcp, git_repo};
use serde_json::json;
use server::{Reply, Server};

// owldex-test: claude-code.mcp-server
// owldex-test: search.conditions
// owldex-test: search.references
#[test]
fn search_と_refs_がメモリの上の索引から結果を返す() {
    let main = git_repo("daemon", "search");
    let (mut mcp, _) = Mcp::start(&main);

    let out = mcp.text(
        "search",
        json!({ "text": "一つめ", "kind": "requirement", "not": { "under": "b/" } }),
    );
    assert_eq!(
        out,
        "docs/specs/a/index.adoc:9:1: requirement a.one 一つめ（一致: 9:10）"
    );

    let out = mcp.text("refs", json!({ "target": "a.one" }));
    assert_eq!(
        out,
        "docs/specs/b/index.adoc:10:1: spec\nsrc/main.rs:1:17: impl a.one\ntests/main.rs:1:17: test a.one"
    );

    // 条件の誤りはツールの誤りとして返す。
    let (out, is_error) = mcp.call("search", json!({ "kind": "nothing" }));
    assert!(is_error, "{out}");
    mcp.close();
}

// owldex-test: search.changes
// owldex-test: claude-code.mcp-read-only
#[test]
fn changes_は変わった要件と_それを指すコードが変わったかを返す() {
    let main = git_repo("daemon", "changes");
    let (mut mcp, _) = Mcp::start(&main);
    // 何も変えていなければ、何も出ない。
    let out = mcp.text("changes", json!({}));
    assert!(
        out.starts_with("比べる相手: main から分かれた所（"),
        "{out}"
    );
    assert!(
        out.ends_with("変わった要件\nなし\n\nコードだけが変わった要件\nなし"),
        "{out}"
    );

    // 要件だけを変える。コードには印の書き方だけの違いを入れる。
    let doc = main.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    let edited = format!(
        "{}\n\n[[a.new]]新しい要件::\n足した文。\n",
        text.trim_end().replacen("::\n", "::\n変えた文。\n", 1)
    );
    std::fs::write(&doc, &edited).unwrap();
    let mark = |kind: &str, id: &str| format!("// owldex-{kind}: {id}\n");
    std::fs::write(
        main.join("src/main.rs"),
        format!(
            "// 前に足した行\n{}\nfn main() {{}}\n",
            mark("impl", "a.one")
        ),
    )
    .unwrap();
    assert!(common::wait_until(10, || mcp
        .text("changes", json!({}))
        .contains("増えた")));
    let out = mcp.text("changes", json!({}));
    assert!(
        out.contains(
            "docs/specs/a/index.adoc:9:1: 変わった a.one 一つめ（指しているコードに変更なし）\n  src/main.rs:2:17: impl 変更なし\n  tests/main.rs:1:17: test 変更なし"
        ),
        "{out}"
    );
    assert!(
        out.contains(": 増えた a.new 新しい要件（コードからの印なし）"),
        "{out}"
    );
    assert!(out.ends_with("コードだけが変わった要件\nなし"), "{out}");

    // コードも変えれば、変更なしとは言わない。git に足していないファイルも見る。
    std::fs::write(
        main.join("src/other.rs"),
        format!("{}fn other() {{}}\n", mark("impl", "a.one")),
    )
    .unwrap();
    assert!(common::wait_until(10, || mcp
        .text("changes", json!({}))
        .contains("src/other.rs:1:17: impl 変更あり")));
    let out = mcp.text("changes", json!({}));
    assert!(!out.contains("指しているコードに変更なし"), "{out}");

    // 正本を戻せば、コードだけが変わった要件になる。
    std::fs::write(&doc, &text).unwrap();
    let last = "コードだけが変わった要件\ndocs/specs/a/index.adoc:9:1: a.one 一つめ\n  src/other.rs:1:17: impl 変更あり";
    assert!(common::wait_until(10, || mcp
        .text("changes", json!({ "against": "HEAD" }))
        .ends_with(last)));

    // 実装を印ごと消すと、印が消えたと示す。テストは残るので「印なし」とは言わない。
    std::fs::remove_file(main.join("src/other.rs")).unwrap();
    std::fs::write(main.join("src/main.rs"), "fn main() {}\n").unwrap();
    let last = "コードだけが変わった要件\ndocs/specs/a/index.adoc:9:1: a.one 一つめ\n  src/main.rs: impl 印が消えた";
    assert!(common::wait_until(10, || mcp
        .text("changes", json!({}))
        .ends_with(last)));
    std::fs::remove_file(main.join("tests/main.rs")).unwrap();
    std::fs::write(&doc, &edited).unwrap();
    assert!(common::wait_until(10, || {
        mcp
        .text("changes", json!({}))
        .contains("一つめ（コードからの印なし）\n  src/main.rs: impl 印が消えた\n  tests/main.rs: test 印が消えた")
    }));

    // 要件を消し、印だけを残す。
    std::fs::write(&doc, text.replace("[[a.one]]", "[[a.renamed]]")).unwrap();
    assert!(common::wait_until(10, || mcp
        .text("changes", json!({}))
        .contains("消えた a.one 一つめ")));

    let (out, is_error) = mcp.call("changes", json!({ "against": "nothing" }));
    assert!(is_error && out.contains("`nothing`"), "{out}");
    mcp.close();
}

// owldex-test: search.changes
#[test]
fn changes_は_id_の書き換えと_ファイルの移動だけのコードを_変わったものとしない() {
    let main = git_repo("daemon", "changes-rename");
    let doc = main.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    // 正本に例として書いた印は、消してもコードの変更ではない。
    let example = format!("{text}\n----\n// owldex-{}: a.one\n----\n", "test");
    std::fs::write(&doc, example).unwrap();
    common::git(&main, &["commit", "-q", "-am", "example"]);
    std::fs::write(&doc, text.replace("[[a.one]]", "[[a.uno]]")).unwrap();
    // 実装は印の ID だけを書き換え、テストは別の名前のファイルにも移す。
    let renamed = |path: &str| {
        std::fs::read_to_string(main.join(path))
            .unwrap()
            .replace("a.one", "a.uno")
    };
    std::fs::write(main.join("src/main.rs"), renamed("src/main.rs")).unwrap();
    std::fs::write(main.join("tests/moved.rs"), renamed("tests/main.rs")).unwrap();
    std::fs::remove_file(main.join("tests/main.rs")).unwrap();
    let (mut mcp, _) = Mcp::start(&main);
    let out = mcp.text("changes", json!({}));
    assert!(
        out.contains(
            "a.uno 一つめ\n  src/main.rs:1:17: impl 変更なし\n  tests/moved.rs:1:17: test 変更なし"
        ),
        "{out}"
    );
    assert!(!out.contains("変更あり"), "{out}");
    assert!(!out.contains("a/index.adoc: test"), "{out}");
    mcp.close();
}

// owldex-test: search.changes
#[test]
fn changes_は_worktree_とも比べ_submodule_の中は比べられないと示す() {
    let main = git_repo("daemon", "changes-wt");
    // submodule は、`.git` を持つ入れ子のリポジトリとして足す。
    let sub = main.join("vendor/lib");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        sub.join("lib.rs"),
        format!("// owldex-{}: a.one\nfn lib() {{}}\n", "impl"),
    )
    .unwrap();
    common::git(&sub, &["init", "-q", "-b", "main"]);
    common::git(&sub, &["add", "-A"]);
    common::git(&sub, &["commit", "-q", "-m", "init"]);
    let wt = main.with_file_name(format!(
        "{}-wt",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&wt);
    common::git(
        &main,
        &["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()],
    );
    common::git(
        &main,
        &["-c", "advice.addEmbeddedRepo=false", "add", "vendor/lib"],
    );
    common::git(&main, &["commit", "-q", "-m", "sub"]);
    std::fs::write(
        main.join("tests/main.rs"),
        format!("// owldex-{}: a.one\n#[test]\nfn two() {{}}\n", "test"),
    )
    .unwrap();
    let (mut mcp, _) = Mcp::start(&main);
    let name = wt.file_name().unwrap().to_string_lossy().into_owned();
    let get = |mcp: &mut Mcp| mcp.text("changes", json!({ "against": name }));
    assert!(common::wait_until(10, || get(&mut mcp)
        .contains("tests/main.rs:1:17: test 変更あり")));
    let out = get(&mut mcp);
    assert!(out.starts_with(&format!("比べる相手: {name}\n")), "{out}");
    assert!(!out.contains("src/main.rs"), "{out}");
    let doc = main.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(&doc, text.replacen("::\n", "::\n変えた文。\n", 1)).unwrap();
    assert!(common::wait_until(10, || get(&mut mcp).contains(
        "vendor/lib/lib.rs:1:17: impl submodule の中なので比べられない"
    )));
    mcp.close();
}

// owldex-test: check.move
// owldex-test: claude-code.mcp-read-only
#[test]
fn mv_はノードを移して参照を書き換え_見張りを待たずに索引に反映する() {
    let main = git_repo("daemon", "mv");
    let (mut mcp, _) = Mcp::start(&main);

    let out = mcp.text(
        "mv",
        json!({ "from": "docs/specs/a", "to": "docs/specs/c" }),
    );
    assert_eq!(
        out,
        "moved: docs/specs/a -> docs/specs/c\nrewritten: docs/specs/b/index.adoc\nrewritten: docs/specs/c/index.adoc\nrewritten: docs/specs/index.adoc\nrewritten: src/main.rs\nrewritten: tests/main.rs"
    );
    assert!(main.join("docs/specs/c/index.adoc").is_file());
    assert_eq!(
        std::fs::read_to_string(main.join("src/main.rs")).unwrap(),
        "// owldex-impl: c.one\nfn main() {}\n"
    );
    // 呼んだ直後から、移した先で探せる。
    assert_eq!(
        mcp.text("refs", json!({ "target": "c.one" })),
        "docs/specs/b/index.adoc:10:1: spec\nsrc/main.rs:1:17: impl c.one\ntests/main.rs:1:17: test c.one"
    );
    assert_eq!(
        mcp.text("refs", json!({ "target": "a.one" })),
        "参照している箇所はない"
    );
    assert_eq!(mcp.text("check", json!({})), "問題はない");

    // 移せないものは、ツールの誤りとして返す。
    let (out, is_error) = mcp.call("mv", json!({ "from": "src", "to": "docs/specs/d" }));
    assert!(is_error, "{out}");
    mcp.close();
}

/// `resources/list` の URI の並び。
fn resource_uris(mcp: &mut Mcp) -> Vec<String> {
    mcp.request("resources/list", json!({}))["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap().to_string())
        .collect()
}

fn read_resource(mcp: &mut Mcp, uri: &str) -> String {
    let read = mcp.request("resources/read", json!({ "uri": uri }));
    assert_eq!(read["contents"][0]["uri"], uri);
    read["contents"][0]["text"].as_str().unwrap().to_string()
}

fn tool_names(mcp: &mut Mcp) -> Vec<String> {
    mcp.request("tools/list", json!({}))["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

/// 本体のリソース。
const CORE_RESOURCES: [&str; 6] = [
    "owldex://guide/conventions",
    "owldex://guide/code",
    "owldex://guide/verify",
    "owldex://guide/conversation",
    "owldex://guide/evidence",
    "owldex://guide/index",
];

// owldex-test: claude-code.mcp-instructions
// owldex-test: claude-code.writing-rules
// owldex-test: claude-code.no-ids-in-conversation
#[test]
fn 指示文に本体の要約とインデクスを載せ_正本の規約をリソースで渡す() {
    let main = git_repo("daemon", "guide");
    let (mut mcp, init) = Mcp::start(&main);
    assert!(init["capabilities"].get("resources").is_some(), "{init}");
    let fixed = init["instructions"].as_str().unwrap();
    assert!(fixed.contains("owldex://guide/index"));
    let instructions = read_resource(&mut mcp, "owldex://guide/index");
    assert!(
        instructions.contains("Edit と Write で書く"),
        "{instructions}"
    );
    assert!(
        instructions.contains("人向けでない識別子を使わない"),
        "{instructions}"
    );
    assert!(
        instructions.contains("必ず owldex://guide/conversation を読む"),
        "{instructions}"
    );
    assert!(
        instructions.ends_with(
            "\n- 正本を書く・直すときは、owldex://guide/conventions を読んでから進める\n- 要件を実装する・テストを書くときは、owldex://guide/code を読んでから進める\n- フェーズを閉じる前と、プルリクエストを出す前に、変更が正本と合っているかを照合するときは、owldex://guide/verify を読んでから進める"
        ),
        "{instructions}"
    );

    assert_eq!(resource_uris(&mut mcp), CORE_RESOURCES);
    let conventions = read_resource(&mut mcp, "owldex://guide/conventions");
    assert!(conventions.starts_with("正本は `docs/specs/` に AsciiDoc で書く。"));
    assert!(conventions.contains("合意したあるべき姿（仕様）だけ"));
    assert!(conventions.contains("開発・保守のためだけに必要な仕様"));
    assert!(conventions.contains("必ず別のノードに分ける"));
    assert!(conventions.contains("検証可能な単位"));
    assert!(
        read_resource(&mut mcp, "owldex://guide/conversation")
            .starts_with("ユーザーに伝えるときは、人が読んでも中身の分からない識別子を使わない")
    );
    assert!(read_resource(&mut mcp, "owldex://guide/code").contains("`owldex-impl: <要件の ID>`"));
    // ないリソースは誤りとして返す。
    let reply = mcp.request_raw("resources/read", json!({ "uri": "owldex://guide/nothing" }));
    assert!(reply.get("error").is_some(), "{reply}");
    mcp.close();
}

/// どのプロジェクトでも変わらないツールの一覧。
const TOOLS: [&str; 7] = [
    "check", "search", "refs", "changes", "export", "mv", "plugin",
];

// owldex-test: claude-code.mcp-instructions
// owldex-test: claude-code.runtime-plugin-change
// owldex-test: plugin-host.runtime-change
// owldex-test: plugin-host.subcommands
// owldex-test: plugin-host.ai-instructions
#[test]
fn 見せるものは固定で_つないでいる間に宣言したプラグインも起動し直さずに使える() {
    let main = git_repo("daemon", "plugins");
    let (mut mcp, init) = Mcp::start(&main);
    assert!(
        init["capabilities"]["tools"].get("listChanged").is_none(),
        "{init}"
    );
    let fixed = init["instructions"].as_str().unwrap().to_string();
    assert_eq!(tool_names(&mut mcp), TOOLS);
    assert!(!read_resource(&mut mcp, "owldex://guide/index").contains("[probe]"));
    let (out, is_error) = mcp.plugin("probe", "echo", json!({ "say": "hi" }));
    assert!(is_error);
    assert!(out.contains("プラグイン `probe` はない"), "{out}");

    // つないでいる間にプラグインを宣言すると、常駐プロセスが読み込み、そのまま呼べるようになる。
    std::fs::copy(common::probe_wasm(), main.join("probe.wasm")).unwrap();
    std::fs::write(
        main.join("docs/owldex.toml"),
        "[plugins.probe]\npath = \"probe.wasm\"\n",
    )
    .unwrap();
    assert!(common::wait_until(60, || !mcp
        .plugin("probe", "echo", json!({ "say": "hi" }))
        .1));
    // ツールの一覧は変わらず、変わったことも知らせない。リソースの一覧には、求めたときに用意できている書き方が載る。
    assert_eq!(tool_names(&mut mcp), TOOLS);
    assert_eq!(
        resource_uris(&mut mcp),
        [
            "owldex://guide/conventions",
            "owldex://guide/code",
            "owldex://guide/verify",
            "owldex://guide/conversation",
            "owldex://guide/evidence",
            "owldex://guide/index",
            "owldex://guide/probe/usage"
        ]
    );
    assert!(
        !mcp.notifications.iter().any(|n| n.contains("list_changed")),
        "{:?}",
        mcp.notifications
    );
    let templates = mcp.request("resources/templates/list", json!({}));
    assert_eq!(
        templates["resourceTemplates"][0]["uriTemplate"],
        "owldex://guide/{plugin}/{name}"
    );
    // 案内と書き方は、読んだときの宣言から作る。
    let index = read_resource(&mut mcp, "owldex://guide/index");
    assert!(index.contains("[probe] probe の要約"), "{index}");
    assert!(index.contains("owldex://guide/probe/usage"), "{index}");
    assert!(index.contains("docs/probe/ の記録"), "{index}");
    assert!(
        index.contains("- コマンド `echo`（plugin のツールで呼ぶ）"),
        "{index}"
    );
    assert!(
        index.contains("- 書き出しの形式 `count`: 文書の数"),
        "{index}"
    );
    assert_eq!(
        read_resource(&mut mcp, "owldex://guide/probe/usage"),
        "probe の書き方"
    );
    let out = mcp.plugin_text("probe", "echo", json!({ "say": "hi" }));
    assert_eq!(out, r#"echo {"say":"hi"} 3"#);
    let (out, is_error) = mcp.plugin("probe", "echo", json!({ "say": "fail" }));
    assert!(is_error);
    assert_eq!(out, "echo failed");
    // ないコマンドを呼ぶと、使えるコマンドと引数の形を返す。
    let (out, is_error) = mcp.plugin("probe", "nothing", json!({}));
    assert!(is_error);
    assert!(out.contains("使えるコマンド:\n- echo: "), "{out}");

    // 書き出しは形式で呼び、既定の書き出し先に書く。ない形式なら、使える形式を返す。
    let out = mcp.text("export", json!({ "format": "count" }));
    assert_eq!(out, "wrote: .owldex/out/count/count.txt");
    assert_eq!(
        std::fs::read_to_string(main.join(".owldex/out/count/count.txt")).unwrap(),
        "3"
    );
    let (out, is_error) = mcp.call("export", json!({ "format": "nothing" }));
    assert!(is_error);
    assert!(
        out.contains("使える形式:\n- list: 文書のパスの一覧"),
        "{out}"
    );

    // 次につなぐ MCP サーバーにも、同じものを見せる。
    let (mut other, init) = Mcp::start(&main);
    assert_eq!(tool_names(&mut other), TOOLS);
    assert_eq!(init["instructions"].as_str().unwrap(), fixed);
    other.close();
    mcp.close();
}

#[test]
fn 知らないツールは誤りとして返す() {
    let main = git_repo("daemon", "unknown");
    let (mut mcp, _) = Mcp::start(&main);
    let (out, is_error) = mcp.call("nothing", json!({}));
    assert!(is_error);
    assert_eq!(out, "ツール `nothing` はない");
    mcp.close();
}

// owldex-test: check.speed
#[test]
fn 見る範囲のファイルが消えると_プラグインの問題も消える() {
    let main = git_repo("plugin-plan", "plugin-removed");
    std::fs::copy(common::plan_wasm(), main.join("plan.wasm")).unwrap();
    let (mut mcp, _) = Mcp::start(&main);
    let out = mcp.text("check", json!({}));
    assert!(out.contains("error[plan/file-name]"), "{out}");

    std::fs::remove_file(main.join("docs/plans/main/phase-01-later-a.md")).unwrap();
    let mut out = String::new();
    // ほかのテストと並んで動くと、プラグインを読み込んだ検査が 1 回で数秒かかるので、長めに待つ。
    assert!(
        common::wait_until(30, || {
            out = mcp.text("check", json!({}));
            !out.contains("plan/file-name")
        }),
        "{out}"
    );
    mcp.close();
}

// owldex-test: plugins.plan.derived-status
// owldex-test: ui.standard-table
#[test]
fn plan_ls_は早見表を_ui_と同じ形の_markdown_の表で返す() {
    let main = git_repo("daemon", "plan-ls");
    std::fs::copy(common::plan_wasm(), main.join("plan.wasm")).unwrap();
    std::fs::write(
        main.join("docs/owldex.toml"),
        "[plugins.plan]\npath = \"plan.wasm\"\n",
    )
    .unwrap();
    for (assignee, file, text) in [
        ("main", "phase-01-auto-first.md", "# 最初 | 一つ目\n"),
        ("main", "phase-02-discussion-next.md", "# 次\n"),
        ("sub", "phase-01-review-x--after-main-02.md", "# 別の担当\n"),
    ] {
        std::fs::create_dir_all(main.join("docs/plans").join(assignee)).unwrap();
        std::fs::write(main.join("docs/plans").join(assignee).join(file), text).unwrap();
    }
    let (mut mcp, _) = Mcp::start(&main);
    assert_eq!(
        mcp.plugin_text("plan", "ls", json!({})),
        "\
| 番号 | 種類 | 内容 | 状態 | 待つもの |
| --- | --- | --- | --- | --- |
| **main** |  |  |  |  |
| 01 | auto | 最初 \\| 一つ目 | 着手できる |  |
| 02 | discussion | 次 | 待ち | 01 |
| **sub** |  |  |  |  |
| 01 | review | 別の担当 | 待ち | main-02 |
"
    );
    mcp.close();
}

// owldex-test: plugin-host.per-worktree
// owldex-test: plugin-host.storage
#[test]
fn メインの_worktree_に宣言がなくても_ほかの_worktree_は自分の宣言のプラグインを使う() {
    let main = git_repo("daemon", "per-worktree");
    let linked = main.with_file_name(format!(
        "{}-linked",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&linked);
    common::git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "owldex",
            linked.to_str().unwrap(),
        ],
    );
    // メインの worktree にはまだ owldex の宣言がない。
    std::fs::remove_file(main.join("docs/owldex.toml")).unwrap();
    std::fs::copy(common::probe_wasm(), linked.join("probe.wasm")).unwrap();
    std::fs::write(
        linked.join("docs/owldex.toml"),
        "[plugins.probe]\npath = \"probe.wasm\"\n",
    )
    .unwrap();

    let (mut wt, _) = Mcp::start(&linked);
    assert!(!wt.plugin("probe", "echo", json!({ "say": "hi" })).1);
    // メインの worktree には導入設定がないが、MCP サーバーはつながり、ツールは導入されていないと返す。
    let (mut other, _) = Mcp::start(&main);
    assert_eq!(tool_names(&mut other), TOOLS);
    let (out, is_error) = other.call("check", json!({}));
    assert!(is_error);
    assert!(out.contains("owldex が導入されていない"), "{out}");
    other.close();
    // プラグインは git の共通ディレクトリに置き、どちらの作業ツリーも汚さない。
    assert!(common::has_manifest(
        &main.join(".git/owldex/plugins"),
        "probe"
    ));
    assert!(!main.join(".owldex").exists());
    assert!(!linked.join(".owldex").exists());
    wt.close();
}

// owldex-test: claude-code.mcp-always-connects
#[test]
fn git_のリポジトリの外でも_つなぐときは何も待たずに答える() {
    let dir = std::env::temp_dir().join(format!("owldex-cli-mcp-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let started = std::time::Instant::now();
    let (mut mcp, init) = Mcp::start_cold(&dir);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(
        init["instructions"]
            .as_str()
            .unwrap()
            .contains("owldex://guide/index")
    );
    assert_eq!(tool_names(&mut mcp), TOOLS);
    assert!(read_resource(&mut mcp, "owldex://guide/index").contains("owldex は"));
    let (out, is_error) = mcp.call("search", json!({ "text": "a" }));
    assert!(is_error);
    assert!(out.contains("owldex が導入されていない"), "{out}");
    mcp.close();
}

// owldex-test: plugin-host.runtime-change
// owldex-test: plugin-host.custom
#[test]
fn 取得がまだのプラグインは準備中として扱い_常駐プロセスが裏で取得したら呼べる() {
    let server = Server::start();
    server.route(
        "/plan.wasm",
        Reply::Body(std::fs::read(common::plan_wasm()).unwrap()),
    );
    let main = git_repo("daemon", "plugin-fetch");
    std::fs::write(
        main.join("docs/owldex.toml"),
        format!("[plugins.plan]\nurl = \"{}\"\n", server.url("/plan.wasm")),
    )
    .unwrap();
    let (mut mcp, _) = Mcp::start(&main);
    assert!(common::wait_until(60, || !mcp
        .plugin("plan", "ls", json!({}))
        .1));
    assert_eq!(server.hits("/plan.wasm"), 1);
    assert!(!mcp.text("check", json!({})).contains("準備中"));
    assert!(read_resource(&mut mcp, "owldex://guide/index").contains("owldex://guide/plan/"));
    mcp.close();
}

// owldex-test: plugin-host.runtime-change
#[test]
fn 取得できないプラグインは検査の結果で知らせ_ほかの機能は使える() {
    let server = Server::start();
    let main = git_repo("daemon", "plugin-fetch-fail");
    let url = server.url("/missing.wasm");
    std::fs::write(
        main.join("docs/owldex.toml"),
        format!("[plugins.plan]\nurl = \"{url}\"\n"),
    )
    .unwrap();
    let (mut mcp, _) = Mcp::start(&main);
    let mut out = String::new();
    assert!(
        common::wait_until(60, || {
            out = mcp.text("check", json!({}));
            out.contains("状態 404 が返った")
        }),
        "{out}"
    );
    assert!(out.contains("準備中のプラグイン"), "{out}");
    let (reply, is_error) = mcp.plugin("plan", "ls", json!({}));
    assert!(is_error);
    assert!(reply.contains("準備中"), "{reply}");
    assert!(!mcp.call("search", json!({ "text": "a" })).1);
    mcp.close();
}

/// `exe` を MCP サーバーとして起動し、`initialize` の応答を返して終わらせる。
fn initialize_with(
    exe: &std::path::Path,
    project: &std::path::Path,
    envs: &[(&str, String)],
) -> serde_json::Value {
    use std::io::{BufRead, Write};
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("mcp")
        .env("CLAUDE_PROJECT_DIR", project)
        .current_dir(project)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"test","version":"0"}}}}}}"#
    )
    .unwrap();
    stdin.flush().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = std::io::BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send(line);
    });
    let line = rx
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("initialize に答えない");
    drop(stdin);
    let _ = child.wait();
    serde_json::from_str(&line).unwrap()
}

/// MCP サーバー用の置き場を、`release` の版の実行ファイルを置いた形で作る。
fn plugin_data(name: &str, release: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let data = std::env::temp_dir().join(format!("owldex-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let exe = data.join(format!("owldex{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_owldex"), &exe).unwrap();
    std::fs::write(data.join("release"), release).unwrap();
    (data, exe)
}

// owldex-test: distribution.mcp-always-current
#[test]
fn 置いた版が宣言の版と違えば_宣言の版の実行ファイルを置き直して起動し直す() {
    let (data, exe) = plugin_data("mcp-current", "0.0.1");
    let versioned = data.join("9.9.9");
    std::fs::create_dir_all(&versioned).unwrap();
    std::fs::copy(
        env!("CARGO_BIN_EXE_owldex"),
        versioned.join(format!("owldex{}", std::env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    let reply = initialize_with(&exe, &data, &[("OWLDEX_RELEASE_VERSION", "9.9.9".into())]);
    assert_eq!(reply["id"], 1, "{reply}");
    assert!(reply["result"]["instructions"].is_string(), "{reply}");
    assert_eq!(
        std::fs::read_to_string(data.join("release")).unwrap(),
        "9.9.9"
    );
    assert!(versioned.join("last-used").is_file());
}

// owldex-test: distribution.mcp-always-current
// owldex-test: distribution.verify
#[test]
fn 宣言の版を用意できなくても_置いてある版のまま答える() {
    let (data, exe) = plugin_data("mcp-fallback", "0.0.1");
    // 起動スクリプトがなく、チェックサムを読めないので、取得しない。
    let reply = initialize_with(
        &exe,
        &data,
        &[
            ("OWLDEX_RELEASE_VERSION", "9.9.9".into()),
            (
                "OWLDEX_PLUGIN_ROOT",
                data.join("nothing").to_string_lossy().into_owned(),
            ),
        ],
    );
    assert_eq!(reply["id"], 1, "{reply}");
    assert!(reply["result"]["instructions"].is_string(), "{reply}");
    assert_eq!(
        std::fs::read_to_string(data.join("release")).unwrap(),
        "0.0.1"
    );
    assert!(!data.join("9.9.9").join("owldex").exists());
}
