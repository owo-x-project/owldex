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
    assert!(!root.join("docs/specs/a/order.flow.d2").exists());
    assert!(!root.join("diagram.wasm").exists());
    assert!(!root.join(".owldex/plugins").exists());
    assert!(!root.join("docs/owldex.toml").exists());
    assert!(!root.join(".mcp.json").exists());
    assert!(
        root.join(".claude/skills/maintain-specifications/SKILL.md")
            .is_file()
    );

    let edited = svg.replace("</svg>", "<!-- 更新した図 --></svg>");
    fs::write(&svg_path, &edited).unwrap();
    ok(owldex(&root, &["detach"]));
    ok(owldex(&root, &["attach"]));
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
    assert!(
        !root
            .join(".claude/skills/maintain-specifications/SKILL.md")
            .exists()
    );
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
