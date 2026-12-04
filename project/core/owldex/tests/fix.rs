//! 検査の「自動の修正」の節の要件を、実行ファイルを起動して確かめる。

mod common;

use common::{copy_fixture, owldex, stdout};

// owldex-test: check.fix
#[test]
fn fix_は直した内容を同じ形で出し_残りがなければ成功する() {
    let root = copy_fixture("fixable", "fix");
    let out = owldex(&root, &["check", "--fix"]);
    assert_eq!(
        stdout(&out),
        "docs/specs/index.adoc:3:1: fixed[toc-left]: 文書の頭に `:toc: left` を足した\n\
         docs/specs/index.adoc:1:1: fixed[missing-index-link]: 「文書」の節に `requirements.adoc` へのリンクを足した\n"
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&owldex(&root, &["check"])), "");
}

// owldex-test: check.fix
// owldex-test: check.output-format
#[test]
fn fix_の_json_は直した内容を_fixed_に重さ_fixed_で並べる() {
    let root = copy_fixture("fixable", "json");
    let out = owldex(&root, &["check", "--fix", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    let fixed = value["fixed"].as_array().unwrap();
    assert_eq!(fixed.len(), 2);
    assert!(fixed.iter().all(|f| f["severity"] == "fixed"));
    assert_eq!(value["findings"], serde_json::json!([]));
}
