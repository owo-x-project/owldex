//! API の WASM と CLI、MCP の結合テスト

mod common;

use common::{Mcp, git, git_repo, owldex, stdout};
use serde_json::json;
use std::path::{Path, PathBuf};

fn wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_API_WASM") {
        return path.into();
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/api");
    let status = std::process::Command::new(env!("CARGO"))
        .args(["build", "--release", "--target", "wasm32-wasip2"])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .unwrap();
    assert!(status.success());
    dir.join("target/wasm32-wasip2/release/owldex_plugin_api.wasm")
}

// owldex-test: plugins.api.contract
// owldex-test: plugins.api.scope
// owldex-test: plugins.api.guide
#[test]
fn api_wasm_list_and_export() {
    let root = git_repo("api", "api-wasm");
    std::fs::copy(wasm(), root.join("api.wasm")).unwrap();
    std::fs::write(root.join(".gitignore"), "/api.wasm\n/.owldex/\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let (mut mcp, _) = Mcp::start(&root);
    let resources = mcp.request("resources/list", json!({}));
    assert!(resources.to_string().contains("owldex://guide/api/writing"));
    let list = mcp.text("api_list", json!({"target":"docs/specs/platform"}));
    assert!(list.contains("/payments"), "{list}");
    assert!(!list.contains("/tools"), "{list}");
    let detail = mcp.text("api_show", json!({"id":"getPayment"}));
    assert!(detail.contains("responses"), "{detail}");
    mcp.close();

    let result = owldex(
        &root,
        &["export", "api-csv", "--target", "docs/specs/platform"],
    );
    assert!(result.status.success(), "{result:?}");
    let csv = std::fs::read_to_string(root.join(".owldex/out/api-csv/api.csv")).unwrap();
    assert!(csv.contains("/payments"));
    assert!(!csv.contains("/tools"));
    let check = owldex(&root, &["check"]);
    assert!(!stdout(&check).contains("api/invalid-definition"));
}
