//! MCP サーバー（`owldex mcp`）のツールを、Claude Code の代わりに起動して確かめる。

mod common;

use common::{Mcp, git_repo};
use serde_json::json;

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
const CORE_RESOURCES: [&str; 4] = [
    "owldex://guide/conventions",
    "owldex://guide/code",
    "owldex://guide/conversation",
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
            "\n- 正本を書く・直すときは、owldex://guide/conventions を読んでから進める\n- 要件を実装する・テストを書くときは、owldex://guide/code を読んでから進める"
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

// owldex-test: claude-code.mcp-instructions
// owldex-test: claude-code.restart-on-plugin-change
// owldex-test: plugin-host.subcommands
// owldex-test: plugin-host.ai-instructions
#[test]
fn 有効なプラグインの指示文とコマンドとリソースは_つないだときの宣言で決まり_つないでいる間は変わらない()
 {
    let main = git_repo("daemon", "plugins");
    let (mut mcp, init) = Mcp::start(&main);
    assert!(
        init["capabilities"]["tools"].get("listChanged").is_none(),
        "{init}"
    );
    let core_instructions = init["instructions"].as_str().unwrap().to_string();
    assert_eq!(
        tool_names(&mut mcp),
        ["check", "search", "refs", "export", "mv"]
    );

    // つないでいる間にプラグインを宣言しても、一覧は変わらず、変わったことも知らせない。
    std::fs::copy(common::probe_wasm(), main.join("probe.wasm")).unwrap();
    std::fs::write(
        main.join("docs/owldex.toml"),
        "[plugins.probe]\npath = \"probe.wasm\"\n",
    )
    .unwrap();
    // 常駐プロセスが宣言を読み直し、プラグインのコマンドを呼べるようになるのを待つ。
    assert!(common::wait_until(60, || !mcp
        .call("probe_echo", json!({ "say": "hi" }))
        .1));
    assert_eq!(
        tool_names(&mut mcp),
        ["check", "search", "refs", "export", "mv"]
    );
    assert_eq!(resource_uris(&mut mcp), CORE_RESOURCES);
    assert!(
        !mcp.notifications.iter().any(|n| n.contains("list_changed")),
        "{:?}",
        mcp.notifications
    );

    // 次につなぐ MCP サーバーには、プラグインのコマンド、指示文、書き方を渡す。
    let (mut other, init) = Mcp::start(&main);
    assert_eq!(
        tool_names(&mut other),
        [
            "check",
            "search",
            "refs",
            "export",
            "mv",
            "probe_echo",
            "probe_open"
        ]
    );
    assert_eq!(init["instructions"].as_str().unwrap(), core_instructions);
    let index = read_resource(&mut other, "owldex://guide/index");
    assert!(index.contains("[probe] probe の要約"));
    assert!(index.contains("owldex://guide/probe/usage"));
    assert!(index.contains("docs/probe/ の記録"));
    assert!(!read_resource(&mut mcp, "owldex://guide/index").contains("[probe]"));
    assert_eq!(
        resource_uris(&mut other),
        [
            "owldex://guide/conventions",
            "owldex://guide/code",
            "owldex://guide/conversation",
            "owldex://guide/index",
            "owldex://guide/probe/usage"
        ]
    );
    assert_eq!(
        read_resource(&mut other, "owldex://guide/probe/usage"),
        "probe の書き方"
    );
    let out = other.text("probe_echo", json!({ "say": "hi" }));
    assert_eq!(out, r#"echo {"say":"hi"} 3"#);
    let (out, is_error) = other.call("probe_echo", json!({ "say": "fail" }));
    assert!(is_error);
    assert_eq!(out, "echo failed");

    // 書き出しは形式で呼び、既定の書き出し先に書く。形式は引数で選べる値とその説明で示す。
    let tools = other.request("tools/list", json!({}));
    let format = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "export")
        .unwrap()["inputSchema"]["properties"]["format"]
        .clone();
    assert_eq!(format["enum"], json!(["list", "count", "views"]));
    assert_eq!(
        format["description"],
        "書き出しの形式\n- list: 文書のパスの一覧\n- count: 文書の数\n- views: ほかのプラグインの表示"
    );
    let out = other.text("export", json!({ "format": "count" }));
    assert_eq!(out, "wrote: .owldex/out/count/count.txt");
    assert_eq!(
        std::fs::read_to_string(main.join(".owldex/out/count/count.txt")).unwrap(),
        "3"
    );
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
    assert!(tool_names(&mut mcp).contains(&"plan_ls".to_string()));
    assert_eq!(
        mcp.text("plan_ls", json!({})),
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
    assert!(tool_names(&mut wt).contains(&"probe_echo".to_string()));
    assert!(!wt.call("probe_echo", json!({ "say": "hi" })).1);
    // メインの worktree には導入設定がないので、MCP サーバーは何も出さずに終わる。
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_owldex"))
        .arg("mcp")
        .env("CLAUDE_PROJECT_DIR", &main)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success() && out.stdout.is_empty());
    // プラグインは git の共通ディレクトリに置き、どちらの作業ツリーも汚さない。
    assert!(common::has_manifest(
        &main.join(".git/owldex/plugins"),
        "probe"
    ));
    assert!(!main.join(".owldex").exists());
    assert!(!linked.join(".owldex").exists());
    wt.close();
}
