//! プロジェクトから取り外す前後の、正本と導入物を確かめる。

mod common;

use std::{fs, path::Path, process::Output};

use common::{diagram_repo, git, git_repo, owldex, stdout};

fn ok(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        stdout(&output)
    );
    stdout(&output)
}

/// 取り外しで残した D2 があるので、付け直しは図のプラグインを選ぶ。手元でビルドした wasm を宣言して付け直す。
fn attach_local(root: &Path, args: &[&str]) -> Output {
    fs::copy(common::diagram_wasm(), root.join("diagram.wasm")).unwrap();
    let config = std::env::temp_dir().join(format!(
        "owldex-attach-{}-{}.toml",
        root.file_name().unwrap().to_string_lossy(),
        std::process::id()
    ));
    fs::write(&config, "[plugins.diagram]\npath = \"diagram.wasm\"\n").unwrap();
    let mut all = vec!["attach", "--config", config.to_str().unwrap()];
    all.extend_from_slice(args);
    owldex(root, &all)
}

fn git_index(root: &Path) -> Vec<u8> {
    fs::read(root.join(".git/index")).unwrap()
}

// owldex-test: detach.handoff
// owldex-test: detach.views
// owldex-test: detach.attach
// owldex-test: detach.preview
#[test]
fn 図を変換して導入物を外し_編集した静的な図を再導入後も使える() {
    let root = diagram_repo("detach");
    let node = root.join("docs/specs/a/index.adoc");
    let before = fs::read_to_string(&node)
        .unwrap()
        .replace("image::bad.flow.d2[描けない流れ]", "");
    fs::write(&node, &before).unwrap();
    fs::remove_file(root.join("docs/specs/a/bad.flow.d2")).unwrap();
    fs::write(
        root.join(".mcp.json"),
        r#"{"mcpServers":{"owldex":{"command":"owldex","args":["mcp"]}}}"#,
    )
    .unwrap();

    let index = git_index(&root);
    let preview = ok(owldex(&root, &["detach", "--dry-run"]));
    assert!(
        preview.contains("docs/shared/a/order.flow.svg"),
        "{preview}"
    );
    assert_eq!(fs::read_to_string(&node).unwrap(), before);
    assert!(root.join("docs/owldex.toml").is_file());
    assert!(!root.join("docs/shared/a/order.flow.svg").exists());

    ok(owldex(&root, &["detach"]));
    assert_eq!(git_index(&root), index);
    let content = fs::read_to_string(&node).unwrap();
    assert!(
        content.contains("image::../../shared/a/order.flow.svg[注文の流れ]"),
        "{content}"
    );
    let svg_path = root.join("docs/shared/a/order.flow.svg");
    let svg = fs::read_to_string(&svg_path).unwrap();
    assert!(svg.contains("<svg"));
    assert!(root.join("docs/specs/a/order.flow.d2").is_file());
    assert!(!root.join("diagram.wasm").exists());
    assert!(!root.join(".owldex/plugins").exists());
    assert!(!root.join("docs/owldex.toml").exists());
    assert!(!root.join(".mcp.json").exists());
    assert!(!root.join(".claude/skills").exists());

    let edited = svg.replace("</svg>", "<!-- 更新した図 --></svg>");
    fs::write(&svg_path, &edited).unwrap();
    ok(owldex(&root, &["detach"]));
    ok(attach_local(&root, &[]));
    assert_eq!(fs::read_to_string(&node).unwrap(), content);
    assert_eq!(fs::read_to_string(&svg_path).unwrap(), edited);
    assert_eq!(git_index(&root), index);
}

// owldex-test: detach.views
#[test]
fn api_の一覧を静的な表にして利用元の定義をその場に残す() {
    let root = git_repo("api", "detach-api");
    fs::copy(common::api_wasm(), root.join("api.wasm")).unwrap();
    let definition = root.join("docs/specs/platform/service.openapi.yaml");
    let before = fs::read(&definition).unwrap();
    ok(owldex(&root, &["detach"]));
    let doc = fs::read_to_string(root.join("docs/specs/index.adoc")).unwrap();
    assert!(
        doc.contains("link:../shared/index/api-index-5.md[api-index]"),
        "{doc}"
    );
    let table = fs::read_to_string(root.join("docs/shared/index/api-index-5.md")).unwrap();
    assert!(table.contains("/payments"), "{table}");
    assert_eq!(fs::read(&definition).unwrap(), before);
}

// owldex-test: detach.views
#[test]
fn 書き出せない図があると参照も導入物も変えない() {
    let root = diagram_repo("detach-invalid");
    let node = root.join("docs/specs/a/index.adoc");
    let before = fs::read(&node).unwrap();
    assert!(!owldex(&root, &["detach"]).status.success());
    assert_eq!(fs::read(&node).unwrap(), before);
    assert!(root.join("docs/owldex.toml").is_file());
    assert!(root.join("diagram.wasm").is_file());
    assert!(!root.join(".claude/settings.json").exists());
}

/// 描けない図を外した、取り外せるリポジトリ。
fn detachable_repo(name: &str) -> std::path::PathBuf {
    let root = diagram_repo(name);
    let node = root.join("docs/specs/a/index.adoc");
    let text = fs::read_to_string(&node)
        .unwrap()
        .replace("image::bad.flow.d2[描けない流れ]", "");
    fs::write(&node, text).unwrap();
    fs::remove_file(root.join("docs/specs/a/bad.flow.d2")).unwrap();
    root
}

fn settings(root: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(root.join(".claude/settings.json")).unwrap()).unwrap()
}

// owldex-test: detach.lite
// owldex-test: detach.attach
// owldex-test: detach.preview
#[test]
fn 取り外すと軽い版に切り替え_付け直すと戻す() {
    let root = detachable_repo("detach-lite");
    fs::create_dir_all(root.join(".claude")).unwrap();
    let before = serde_json::json!({
        "permissions": {"allow": ["Bash(ls)"]},
        "enabledPlugins": {"owldex@owldex": true, "other@elsewhere": true},
        "extraKnownMarketplaces": {"owldex": {"source": {"source": "directory", "path": "../owldex"}}},
    });
    fs::write(
        root.join(".claude/settings.json"),
        serde_json::to_vec_pretty(&before).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join(".claude/settings.local.json"),
        r#"{"enabledPlugins":{"owldex@owldex":true}}"#,
    )
    .unwrap();

    let preview = ok(owldex(&root, &["detach", "--dry-run"]));
    assert!(preview.contains("更新: .claude/settings.json"), "{preview}");
    assert_eq!(settings(&root), before);

    ok(owldex(&root, &["detach"]));
    let detached = settings(&root);
    assert_eq!(
        detached["enabledPlugins"],
        serde_json::json!({
            "owldex@owldex": false,
            "other@elsewhere": true,
            "owldex-lite@owldex": true,
            "owldex-lite-diagram@owldex": true,
        })
    );
    // 自分で宣言した marketplace の取得元は書き換えない。
    assert_eq!(
        detached["extraKnownMarketplaces"],
        before["extraKnownMarketplaces"]
    );
    assert_eq!(detached["permissions"], before["permissions"]);
    assert!(!root.join(".claude/settings.local.json").exists());
    // 外したあとにもう一度外しても、軽い版の設定は変えない。
    ok(owldex(&root, &["detach"]));
    assert_eq!(settings(&root), detached);

    let preview = ok(attach_local(&root, &["--dry-run"]));
    assert!(preview.contains("更新: .claude/settings.json"), "{preview}");
    assert_eq!(settings(&root), detached);

    ok(attach_local(&root, &[]));
    let attached = settings(&root);
    assert_eq!(
        attached["enabledPlugins"],
        serde_json::json!({"other@elsewhere": true})
    );
    assert_eq!(
        attached["extraKnownMarketplaces"],
        before["extraKnownMarketplaces"]
    );
}

// owldex-test: detach.lite
#[test]
fn 設定がなければ作り_marketplace_を宣言する() {
    let root = detachable_repo("detach-lite-new");
    ok(owldex(&root, &["detach"]));
    let detached = settings(&root);
    assert_eq!(
        detached["extraKnownMarketplaces"]["owldex"]["source"],
        serde_json::json!({"source": "github", "repo": "owo-x-project/owldex"})
    );
    assert_eq!(detached["enabledPlugins"]["owldex@owldex"], false);
}

// owldex-test: detach.integration
#[test]
fn 別の_worktree_の導入設定を変えない() {
    let root = git_repo("daemon", "detach-worktree");
    let other = root.with_extension("other");
    let _ = fs::remove_dir_all(&other);
    git(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            other.to_str().unwrap(),
        ],
    );
    let index = git_index(&root);
    ok(owldex(&other, &["detach"]));
    assert!(!other.join("docs/owldex.toml").exists());
    assert!(root.join("docs/owldex.toml").is_file());
    assert_eq!(git_index(&root), index);
    assert!(ok(owldex(&other, &["hook", "session-start"])).is_empty());
    assert!(ok(owldex(&other, &["mcp"])).is_empty());
    ok(owldex(&other, &["attach"]));
    assert!(other.join("docs/owldex.toml").is_file());
}
