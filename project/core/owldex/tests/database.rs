//! database の WASM と CLI、MCP の結合テスト

mod common;

use common::{Mcp, database_wasm, git, git_repo, owldex, stdout};
use serde_json::json;

// owldex-test: plugins.database.contract
// owldex-test: plugins.database.scope
// owldex-test: plugins.database.guide
#[test]
fn database_wasm_list_and_export() {
    let root = git_repo("database", "database-wasm");
    std::fs::copy(database_wasm(), root.join("database.wasm")).unwrap();
    std::fs::write(root.join(".gitignore"), "/database.wasm\n/.owldex/\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let (mut mcp, _) = Mcp::start(&root);
    let index = mcp.request("resources/read", json!({ "uri": "owldex://guide/index" }));
    assert!(
        index
            .to_string()
            .contains("owldex://guide/database/writing"),
        "{index}"
    );
    let list = mcp.plugin_text("database", "list", json!({"target":"docs/specs/platform"}));
    assert!(list.contains("payments"), "{list}");
    assert!(!list.contains("tools"), "{list}");
    let detail = mcp.plugin_text("database", "show", json!({"id":"public.payments"}));
    assert!(detail.contains("bigint"), "{detail}");
    mcp.close();

    for (format, file) in [
        ("database-xlsx", "database.xlsx"),
        ("database-er-svg", "database.svg"),
    ] {
        let result = owldex(
            &root,
            &["export", format, "--target", "docs/specs/platform"],
        );
        assert!(result.status.success(), "{result:?}");
        let bytes = std::fs::read(root.join(".owldex/out").join(format).join(file)).unwrap();
        let data = if format == "database-xlsx" {
            let sheets = common::xlsx_part(&bytes, "xl/workbook.xml");
            assert!(sheets.contains("カラム定義") && sheets.contains("テーブル関連"));
            let list = common::xlsx_part(&bytes, "xl/worksheets/sheet2.xml");
            assert!(list.contains("カラム定義") && list.contains(r#"<c r="D5" s=""#));
            let strings = common::xlsx_part(&bytes, "xl/sharedStrings.xml");
            for internal in [
                "スキーマ",
                "public.payments",
                "DBML 定義",
                "所属ノード",
                "定義元",
                "docs/specs/platform",
            ] {
                assert!(!strings.contains(internal), "{strings}");
            }
            strings
        } else {
            String::from_utf8(bytes).unwrap()
        };
        assert!(data.contains("payments"));
        assert!(!data.contains("tools"));
    }
    let check = owldex(&root, &["check"]);
    assert!(!stdout(&check).contains("database/invalid-definition"));
}
