//! API の WASM と CLI、MCP の結合テスト

mod common;

use common::{Mcp, api_wasm, git, git_repo, owldex, stdout};
use serde_json::json;

// owldex-test: plugins.api.contract
// owldex-test: plugins.api.scope
// owldex-test: plugins.api.guide
#[test]
fn api_wasm_list_and_export() {
    let root = git_repo("api", "api-wasm");
    std::fs::copy(api_wasm(), root.join("api.wasm")).unwrap();
    std::fs::write(root.join(".gitignore"), "/api.wasm\n/.owldex/\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let (mut mcp, _) = Mcp::start(&root);
    let list = mcp.plugin_text("api", "list", json!({"target":"docs/specs/platform"}));
    let index = mcp.request("resources/read", json!({ "uri": "owldex://guide/index" }));
    assert!(
        index.to_string().contains("owldex://guide/api/writing"),
        "{index}"
    );
    assert!(list.contains("/payments"), "{list}");
    assert!(!list.contains("/tools"), "{list}");
    let detail = mcp.plugin_text("api", "show", json!({"id":"getPayment"}));
    assert!(detail.contains("responses"), "{detail}");
    let written = mcp.text(
        "export",
        json!({"format":"api-xlsx","target":"docs/specs/platform","out":".owldex/mcp-api"}),
    );
    assert!(written.contains("api.xlsx"), "{written}");
    let over_mcp = std::fs::read(root.join(".owldex/mcp-api/api.xlsx")).unwrap();
    assert!(common::xlsx_part(&over_mcp, "xl/workbook.xml").contains("操作一覧"));
    mcp.close();

    let result = owldex(
        &root,
        &["export", "api-xlsx", "--target", "docs/specs/platform"],
    );
    assert!(result.status.success(), "{result:?}");
    let book = std::fs::read(root.join(".owldex/out/api-xlsx/api.xlsx")).unwrap();
    let strings = common::xlsx_part(&book, "xl/sharedStrings.xml");
    assert!(strings.contains("/payments"));
    assert!(!strings.contains("/tools"));
    for internal in [
        "操作ID",
        "getPayment",
        "所属ノード",
        "定義元",
        "docs/specs/platform",
    ] {
        assert!(!strings.contains(internal), "{strings}");
    }
    let sheets = common::xlsx_part(&book, "xl/workbook.xml");
    assert!(sheets.contains("API概要") && sheets.contains("操作仕様"));
    let list = common::xlsx_part(&book, "xl/worksheets/sheet2.xml");
    assert!(list.contains("autoFilter") && list.contains("操作仕様"));
    let check = owldex(&root, &["check"]);
    assert!(!stdout(&check).contains("api/invalid-definition"));
}
