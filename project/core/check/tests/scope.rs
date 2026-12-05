//! 検査の「範囲」の節の要件を確かめる。

mod common;

use common::{brief, check, check_with, d2_registry};
use owldex_check::{Registry, Severity};

// owldex-test: check.scope
// owldex-test: conventions.file-kinds
// owldex-test: conventions.small-node
// owldex-test: conventions.requirement-form
// owldex-test: conventions.xref
#[test]
fn 規約どおりの正本では問題を示さない() {
    assert_eq!(brief(&check("clean")), Vec::<String>::new());
}

// owldex-test: check.scope
// owldex-test: conventions.docs-top-level
#[test]
fn docs_の直下の知らないファイルを示し_知らないディレクトリは見ない() {
    let found = brief(&check("placement"));
    assert!(found.contains(&"docs/README.md:1 unknown-top-level-file".to_string()));
    assert!(!found.iter().any(|f| f.starts_with("docs/notes")));
}

// owldex-test: check.scope
#[test]
fn docs_specs_がなければ示す() {
    assert_eq!(brief(&check("no-specs")), vec!["docs:1 missing-specs"]);
}

// owldex-test: check.scope
// owldex-test: conventions.names
#[test]
fn ノードの名前の形を確かめる() {
    let found = brief(&check("placement"));
    assert!(found.contains(&"docs/specs/Bad_Node:1 node-name".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.file-kinds
// owldex-test: conventions.attached-files
#[test]
fn 正本の_4_種類でも登録された形でもないファイルを示す() {
    let found = brief(&check("placement"));
    assert!(found.contains(&"docs/specs/notes.txt:1 unknown-file".to_string()));

    let found = brief(&check("attached"));
    assert!(found.contains(&"docs/specs/refund.flow.d2:1 unknown-file".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.attached-files
// owldex-test: conventions.names
// owldex-test: conventions.no-orphans
#[test]
fn 登録された形の付随ファイルを認め_名前と参照を確かめる() {
    let found = brief(&check_with("attached", &d2_registry()));
    assert_eq!(
        found,
        vec![
            "docs/specs/Bad_Name.flow.d2:1 attached-file-name",
            "docs/specs/Bad_Name.flow.d2:1 unreferenced-attachment",
            "docs/specs/orphan.flow.d2:1 unreferenced-attachment",
        ]
    );
}

// owldex-test: check.scope
// owldex-test: conventions.header
#[test]
fn タイトルがない文書と許されていない属性を示す() {
    let found = brief(&check("syntax"));
    assert!(found.contains(&"docs/specs/requirements.adoc:1 missing-title".to_string()));
    for line in [4, 5, 7] {
        assert!(
            found.contains(&format!(
                "docs/specs/architecture.adoc:{line} disallowed-attribute"
            )),
            "{line} 行目の属性を示していない: {found:?}"
        );
    }
}

// owldex-test: check.scope
// owldex-test: conventions.header
#[test]
fn プラグインが宣言した属性は書いてよい() {
    let registry = Registry {
        attributes: vec!["author".into(), "revdate".into(), "status".into()],
        ..Registry::default()
    };
    let found = brief(&check_with("syntax", &registry));
    assert!(!found.iter().any(|f| f.ends_with("disallowed-attribute")));
}

// owldex-test: check.scope
// owldex-test: conventions.header
#[test]
fn 目次の指定がない文書を示す() {
    let found = brief(&check("syntax"));
    assert!(found.contains(&"docs/specs/design.adoc:1 toc-left".to_string()));
}

// owldex-test: check.scope
#[test]
fn パーサーの警告を示す() {
    let found = check("syntax");
    let warning = found
        .iter()
        .find(|f| f.rule == "parser-warning")
        .expect("パーサーの警告がない");
    assert_eq!(
        (warning.path.as_str(), warning.line),
        ("docs/specs/design.adoc", 4)
    );
    assert_eq!(warning.severity, Severity::Error);
}

// owldex-test: check.scope
// owldex-test: conventions.code-reference
#[test]
fn コードのコメントが指す要件がないことを示す() {
    // 拾われる形の行をこのファイルに書かないよう、入力は 1 行の文字列にする。
    let root = std::env::temp_dir().join(format!("owldex-check-{}-code", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for entry in std::fs::read_dir(common::fixture("clean")).unwrap() {
        let entry = entry.unwrap();
        copy(&entry.path(), &root.join(entry.file_name()));
    }
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/lib.rs"),
        "// owldex-test: shop.pay\n// owldex-impl: shop.pay\nfn f() {}\n    // owldex-test: shop.missing\n/* owldex-impl: shop.gone */\n",
    )
    .unwrap();
    let found = owldex_check::check_dir(&root, &Registry::default()).unwrap();
    let found: Vec<String> = found
        .iter()
        .map(|f| {
            format!(
                "{}:{}:{} {} {}",
                f.path, f.line, f.column, f.rule, f.message
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            "src/lib.rs:4:21 broken-code-reference `owldex-test:` が指す要件 `shop.missing` がない",
            "src/lib.rs:5:17 broken-code-reference `owldex-impl:` が指す要件 `shop.gone` がない",
        ]
    );
}

fn copy(from: &std::path::Path, to: &std::path::Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            copy(&entry.path(), &to.join(entry.file_name()));
        }
    } else {
        std::fs::copy(from, to).unwrap();
    }
}

// owldex-test: check.scope
// owldex-test: conventions.xref
#[test]
fn 参照の先のファイルとアンカーがないことを示す() {
    let found = brief(&check("references"));
    for expected in [
        "docs/specs/requirements.adoc:6 broken-reference",
        "docs/specs/requirements.adoc:6 broken-anchor",
        "docs/specs/requirements.adoc:8 broken-reference",
        "docs/specs/requirements.adoc:10 broken-reference",
    ] {
        assert!(
            found.contains(&expected.to_string()),
            "{expected} がない: {found:?}"
        );
    }
    let anchors: Vec<_> = check("references")
        .into_iter()
        .filter(|f| f.rule == "broken-anchor")
        .map(|f| f.column)
        .collect();
    // `a.nothing` と `<<nowhere>>` の 2 つで、自分自身への `#one` は正しい。
    assert_eq!(anchors.len(), 2);
}

// owldex-test: check.scope
// owldex-test: conventions.file-kinds
#[test]
fn index_adoc_のないノードを示す() {
    let found = brief(&check("references"));
    assert!(found.contains(&"docs/specs/b:1 missing-index".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.index-links
// owldex-test: conventions.order
#[test]
fn index_adoc_に並んでいない子のノードと順の乱れを示す() {
    let found = brief(&check("references"));
    assert!(found.contains(&"docs/specs/index.adoc:9 missing-index-link".to_string()));
    assert!(found.contains(&"docs/specs/index.adoc:12 index-link-order".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.root-index
// owldex-test: conventions.no-orphans
#[test]
fn ルートからたどって届かない文書を示す() {
    let found = brief(&check("references"));
    assert!(found.contains(&"docs/specs/c/index.adoc:1 unreachable-document".to_string()));
    assert!(!found.contains(&"docs/specs/a/index.adoc:1 unreachable-document".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.id-form
#[test]
fn 重なった_id_を両方の場所で示す() {
    let found = brief(&check("ids"));
    assert!(found.contains(&"docs/specs/x/requirements.adoc:5 duplicate-id".to_string()));
    assert!(found.contains(&"docs/specs/x/design.adoc:7 duplicate-id".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.id-form
#[test]
fn id_の形とファイルの場所との食い違いを示す() {
    let found = brief(&check("ids"));
    assert!(found.contains(&"docs/specs/requirements.adoc:8 id-form".to_string()));
    assert!(found.contains(&"docs/specs/requirements.adoc:11 id-location".to_string()));
    assert!(!found.contains(&"docs/specs/requirements.adoc:5 id-location".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.requirement-form
#[test]
fn requirements_adoc_の_id_のない項目を示す() {
    let found = brief(&check("ids"));
    assert!(found.contains(&"docs/specs/requirements.adoc:14 missing-id".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.requirement-form
#[test]
fn コードのブロックの中の書き方を要件や参照として扱わない() {
    let found = brief(&check("clean"));
    assert!(found.is_empty(), "{found:?}");
}

// owldex-test: check.scope
// owldex-test: conventions.small-node
#[test]
fn index_adoc_の要件の置き場を確かめる() {
    let found = brief(&check("ids"));
    assert!(found.contains(&"docs/specs/x/index.adoc:7 requirements-in-index".to_string()));
    assert!(found.contains(&"docs/specs/y/index.adoc:5 requirement-outside-section".to_string()));
    assert!(!found.contains(&"docs/specs/y/index.adoc:10 requirement-outside-section".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.header
#[test]
fn 文書の頭の作成者と版の行を示す() {
    let found = brief(&check("edge"));
    assert!(found.contains(&"docs/specs/index.adoc:2 disallowed-header-line".to_string()));
    assert!(found.contains(&"docs/specs/index.adoc:3 disallowed-header-line".to_string()));
}

// owldex-test: check.scope
// owldex-test: conventions.id-form
#[test]
fn 要件の_id_とほかのアンカーの重なりを示す() {
    let found = brief(&check("edge"));
    assert!(found.contains(&"docs/specs/index.adoc:12 parser-warning".to_string()));
}

// owldex-test: check.scope
#[test]
fn コメントの中の_include_と拡張子のない参照を誤って示さない() {
    let found = brief(&check("edge"));
    assert_eq!(
        found,
        vec![
            "docs/specs/index.adoc:2 disallowed-header-line",
            "docs/specs/index.adoc:3 disallowed-header-line",
            "docs/specs/index.adoc:12 parser-warning",
        ]
    );
}

// owldex-test: check.scope
#[test]
fn ソースのブロックの中の区切りでコメントと取り違えずに_include_を確かめる() {
    let found = brief(&check("include-in-listing"));
    assert_eq!(found, vec!["docs/specs/index.adoc:9 broken-reference"]);
}

// owldex-test: check.scope
// owldex-test: conventions.code-text
#[test]
fn include_が範囲をタグで指していなければ示す() {
    let found = brief(&check("include-tag"));
    assert_eq!(
        found,
        vec![
            "docs/specs/index.adoc:12 include-tag",
            "docs/specs/index.adoc:17 include-tag",
            "docs/specs/index.adoc:22 include-tag",
        ]
    );
}

// owldex-test: check.scope
// owldex-test: conventions.id-form
#[test]
fn 改行が_crlf_の文書でも要件を読む() {
    let found = brief(&check("crlf"));
    assert_eq!(found, vec!["docs/specs/index.adoc:7 id-location"]);
}
