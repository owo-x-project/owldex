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
        "docs/specs/b/index.adoc:10:1: spec\nsrc/main.rs:1:17: impl a.one"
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
        "moved: docs/specs/a -> docs/specs/c\nrewritten: docs/specs/b/index.adoc\nrewritten: docs/specs/c/index.adoc\nrewritten: docs/specs/index.adoc\nrewritten: src/main.rs"
    );
    assert!(main.join("docs/specs/c/index.adoc").is_file());
    assert_eq!(
        std::fs::read_to_string(main.join("src/main.rs")).unwrap(),
        "// owldex-impl: c.one\nfn main() {}\n"
    );
    // 呼んだ直後から、移した先で探せる。
    assert_eq!(
        mcp.text("refs", json!({ "target": "c.one" })),
        "docs/specs/b/index.adoc:10:1: spec\nsrc/main.rs:1:17: impl c.one"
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

// owldex-test: claude-code.mcp-instructions
// owldex-test: plugin-host.subcommands
// owldex-test: plugin-host.ai-instructions
#[test]
fn 有効なプラグインの指示文とコマンドを出し_宣言が変わると一覧が変わったことを知らせる() {
    let main = git_repo("daemon", "plugins");
    let (mut mcp, init) = Mcp::start(&main);
    assert_eq!(init["capabilities"]["tools"]["listChanged"], true);
    assert!(init.get("instructions").is_none(), "{init}");
    let names = |mcp: &mut Mcp| -> Vec<String> {
        mcp.request("tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&mut mcp), ["check", "search", "refs", "export", "mv"]);

    // プラグインを宣言すると、ツールの一覧が変わったことを知らせる。
    std::fs::copy(common::probe_wasm(), main.join("probe.wasm")).unwrap();
    std::fs::write(
        main.join("docs/owldex.toml"),
        "[plugins.probe]\npath = \"probe.wasm\"\n",
    )
    .unwrap();
    assert!(mcp.wait_notification("notifications/tools/list_changed", 30));
    assert_eq!(
        names(&mut mcp),
        ["check", "search", "refs", "export", "mv", "probe_echo"]
    );
    let out = mcp.text("probe_echo", json!({ "say": "hi" }));
    assert_eq!(out, r#"echo {"say":"hi"} 3"#);
    let (out, is_error) = mcp.call("probe_echo", json!({ "say": "fail" }));
    assert!(is_error);
    assert_eq!(out, "echo failed");

    // 書き出しは、既定の書き出し先に書く。
    let out = mcp.text("export", json!({ "plugin": "probe", "format": "count" }));
    assert_eq!(out, "wrote: .owldex/out/probe/count.txt");
    assert_eq!(
        std::fs::read_to_string(main.join(".owldex/out/probe/count.txt")).unwrap(),
        "3"
    );

    // 次につなぐ MCP サーバーには、プラグインの指示文を渡す。
    let (other, init) = Mcp::start(&main);
    assert_eq!(init["instructions"], "probe の指示文");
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
    assert!(
        common::wait_until(10, || {
            out = mcp.text("check", json!({}));
            !out.contains("plan/file-name")
        }),
        "{out}"
    );
    mcp.close();
}
