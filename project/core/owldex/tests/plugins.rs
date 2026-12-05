//! 有効なプラグインを `owldex check` に組み込むことを、実行ファイルを起動して確かめる。

mod common;

use common::{copy_fixture_outside_git as copy_fixture, owldex, stdout};

// owldex-test: check.output-format
// owldex-test: plugins.plan.check
#[test]
fn プラグインの問題を本体の検査と同じ形で規則にプラグインの名前を付けて出す() {
    let root = copy_fixture("plugin-plan", "output");
    std::fs::copy(common::plan_wasm(), root.join("plan.wasm")).unwrap();
    let out = owldex(&root, &["check"]);
    assert_eq!(
        stdout(&out),
        "docs/plans/main/phase-01-later-a.md:1:1: error[plan/file-name]: 種類 `later` は `auto`、`discussion`、`review` のどれかにする\n"
    );
    assert_eq!(out.status.code(), Some(1));
}

// owldex-test: plugin-host.attached-files
// owldex-test: plugin-host.attributes
#[test]
fn 有効なプラグインが登録した付随ファイルの形と属性を本体の検査が受け付ける() {
    let root = copy_fixture("plugin-registry", "with");
    std::fs::copy(common::probe_wasm(), root.join("probe.wasm")).unwrap();
    let out = owldex(&root, &["check", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let errors: Vec<_> = json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["severity"] != "suggestion")
        .collect();
    assert_eq!(errors, Vec::<&serde_json::Value>::new());
    assert_eq!(out.status.code(), Some(0));

    // 宣言を外すと、同じ一式が誤りになる。
    std::fs::write(root.join("docs/owldex.toml"), "").unwrap();
    let out = owldex(&root, &["check"]);
    let text = stdout(&out);
    assert!(text.contains("error[unknown-file]"), "{text}");
    assert!(text.contains("probe-attr"), "{text}");
    assert_eq!(out.status.code(), Some(1));
}

// owldex-test: check.output-format
#[test]
fn プラグインを読み込めなければ終了コード_2_で止まる() {
    let root = copy_fixture("plugin-plan", "missing");
    let out = owldex(&root, &["check"]);
    assert_eq!(stdout(&out), "");
    assert!(String::from_utf8_lossy(&out.stderr).contains("plan.wasm"));
    assert_eq!(out.status.code(), Some(2));
}
