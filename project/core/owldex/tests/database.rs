//! database の WASM と CLI、MCP の結合テスト

mod common;

use common::{Mcp, git, git_repo, owldex, stdout};
use serde_json::json;
use std::path::{Path, PathBuf};

fn wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_DATABASE_WASM") {
        return path.into();
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/database");
    let status = std::process::Command::new(env!("CARGO"))
        .args([
            "build",
            "--locked",
            "--release",
            "--target",
            "wasm32-wasip2",
        ])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .unwrap();
    assert!(status.success());
    dir.join("target/wasm32-wasip2/release/owldex_plugin_database.wasm")
}

// owldex-test: plugins.database.contract
// owldex-test: plugins.database.scope
// owldex-test: plugins.database.guide
#[test]
fn database_wasm_list_and_export() {
    let root = git_repo("database", "database-wasm");
    std::fs::copy(wasm(), root.join("database.wasm")).unwrap();
    std::fs::write(root.join(".gitignore"), "/database.wasm\n/.owldex/\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let (mut mcp, _) = Mcp::start(&root);
    let resources = mcp.request("resources/list", json!({}));
    assert!(
        resources
            .to_string()
            .contains("owldex://guide/database/writing")
    );
    let list = mcp.text("database_list", json!({"target":"docs/specs/platform"}));
    assert!(list.contains("payments"), "{list}");
    assert!(!list.contains("tools"), "{list}");
    let detail = mcp.text("database_show", json!({"id":"public.payments"}));
    assert!(detail.contains("bigint"), "{detail}");
    mcp.close();

    for (format, file) in [
        ("database-csv", "database.csv"),
        ("database-er-svg", "database.svg"),
    ] {
        let result = owldex(
            &root,
            &["export", format, "--target", "docs/specs/platform"],
        );
        assert!(result.status.success(), "{result:?}");
        let data =
            std::fs::read_to_string(root.join(".owldex/out").join(format).join(file)).unwrap();
        assert!(data.contains("payments"));
        assert!(!data.contains("tools"));
    }
    let check = owldex(&root, &["check"]);
    assert!(!stdout(&check).contains("database/invalid-definition"));
}
