//! 検査の「反映」の区分の要件を確かめる。

mod common;

use common::copy_fixture;
use owldex_check::{Finding, Registry, Severity, check};
use owldex_model::{Workspace, code_refs::CodeRefs};

/// fixture を写し、要件を指すコードのコメントを書いて検査する。
/// このリポジトリの検査が拾わないよう、コメントは 1 行の文字列で書く。
fn check_with_code(name: &str, code: &str, tests: &str) -> Vec<Finding> {
    let root = copy_fixture("coverage", name);
    for (path, text) in [("src/lib.rs", code), ("tests/t.rs", tests)] {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), text).unwrap();
    }
    let ws = Workspace::load(&root).unwrap();
    let code = CodeRefs::scan_files(&root, ["src/lib.rs", "tests/t.rs"]);
    check(&ws, &code, &Registry::default())
}

fn brief_of(findings: &[Finding], rule: &str) -> Vec<String> {
    findings
        .iter()
        .filter(|f| f.rule == rule)
        .map(|f| {
            assert_eq!(f.severity, Severity::Suggestion);
            format!("{}:{}", f.path, f.line)
        })
        .collect()
}

// owldex-test: check.coverage
// owldex-test: conventions.design-form
#[test]
fn 設計のあるノードで_設計の文書から参照されていない要件を提案として示す() {
    let found = check_with_code("undesigned", "", "");
    assert_eq!(
        brief_of(&found, "undesigned-requirement"),
        ["docs/specs/a/requirements.adoc:14"]
    );
    // 設計のないノード b の要件には何も言わない。
    assert!(found.iter().all(|f| f.severity == Severity::Suggestion));
}

// owldex-test: check.coverage
#[test]
fn 実装から指されているのにテストから指されていない要件を提案として示す() {
    let found = check_with_code(
        "untested",
        "// owldex-impl: b.tested\n// owldex-impl: b.untested\nfn f() {}\n",
        "// owldex-test: b.tested\n#[test]\nfn t() {}\n",
    );
    // 実装のない b.unimplemented には何も言わない。
    assert_eq!(
        brief_of(&found, "untested-requirement"),
        ["docs/specs/b/index.adoc:12"]
    );
    let message = &found
        .iter()
        .find(|f| f.rule == "untested-requirement")
        .unwrap()
        .message;
    assert!(message.contains("`b.untested`"), "{message}");
}

// owldex-test: check.coverage
#[test]
fn 設計とテストの両方に反映されていない要件は_両方の規則で示す() {
    let found = check_with_code("only-suggestions", "// owldex-impl: a.forgotten\n", "");
    assert_eq!(
        found
            .iter()
            .map(|f| format!("{}:{} {}", f.path, f.line, f.rule))
            .collect::<Vec<_>>(),
        [
            "docs/specs/a/requirements.adoc:14 undesigned-requirement",
            "docs/specs/a/requirements.adoc:14 untested-requirement",
        ]
    );
}
