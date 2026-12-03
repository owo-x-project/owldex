//! 検査の「自動の修正」の節の要件を確かめる。

mod common;

use common::{brief, copy_fixture, d2_registry, read};
use owldex_check::{Registry, fix};

// owldex: check.fix
// owldex: conventions.index-links
// owldex: conventions.order
// owldex: conventions.header
#[test]
fn リンクの漏れと切れと順と目次の指定を直す() {
    let root = copy_fixture("fix-links", "all");
    let outcome = fix(&root, &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert_eq!(
        read(&root, "docs/specs/index.adoc"),
        "= 例
:description: 例
:toc: left

例。

== 文書

* xref:requirements.adoc[例の要件]
* xref:architecture.adoc[例の構成]

== ノード

* xref:a/index.adoc[A]
* xref:b/index.adoc[B]
* xref:c/index.adoc[C]
"
    );
}

// owldex: check.fix
// owldex: check.output-format
#[test]
fn 直した内容をファイルの位置付きで示す() {
    let root = copy_fixture("fix-links", "report");
    let outcome = fix(&root, &Registry::default()).unwrap();
    let fixed = brief(&outcome.fixed);
    for expected in [
        "docs/specs/index.adoc:3 toc-left",
        "docs/specs/index.adoc:7 missing-index-link",
        "docs/specs/index.adoc:7 broken-reference",
        "docs/specs/index.adoc:7 index-link-order",
        "docs/specs/index.adoc:1 missing-index-link",
    ] {
        assert!(
            fixed.contains(&expected.to_string()),
            "{expected} がない: {fixed:?}"
        );
    }
}

// owldex: check.fix
// owldex: conventions.small-node
#[test]
fn ほかのファイルがあるノードの要件を_requirements_adoc_に移し参照を書き換える() {
    let root = copy_fixture("fix-move", "all");
    let outcome = fix(&root, &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert_eq!(
        read(&root, "docs/specs/shop/requirements.adoc"),
        "= 店の要件
:description: 店の要件
:toc: left

== 支払い

[[shop.pay]]払える::
カードで払える。

[[shop.refund]]返金できる::
返金できる。xref:#shop.pay[払える] の後で。
"
    );
    assert_eq!(
        read(&root, "docs/specs/shop/index.adoc"),
        "= 店
:description: 説明
:toc: left

店の正本。

== 文書

* xref:requirements.adoc[店の要件]
* xref:design.adoc[店の設計]
"
    );
    assert!(
        read(&root, "docs/specs/shop/design.adoc")
            .contains("xref:requirements.adoc#shop.refund[返金できる]")
    );
    assert!(
        read(&root, "docs/specs/requirements.adoc")
            .contains("xref:shop/requirements.adoc#shop.pay[払える]")
    );
}

// owldex: check.fix
#[test]
fn アンカーが別の文書で見つかれば参照のパスを書き換える() {
    let root = copy_fixture("fix-moved-ref", "all");
    let outcome = fix(&root, &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert!(read(&root, "docs/specs/requirements.adoc").contains(
        "xref:shop/index.adoc#shop.pay[払える] と xref:shop/index.adoc#shop.refund[返す]"
    ));
}

// owldex: check.fix-limits
#[test]
fn 判断のいる問題は直さずに示す() {
    let root = copy_fixture("fix-limits", "all");
    let before = read(&root, "docs/specs/requirements.adoc");
    let outcome = fix(&root, &d2_registry()).unwrap();
    assert!(outcome.fixed.is_empty(), "{:?}", outcome.fixed);
    assert_eq!(read(&root, "docs/specs/requirements.adoc"), before);
    assert_eq!(
        brief(&outcome.remaining),
        vec![
            "docs/specs/orphan.flow.d2:1 unreferenced-attachment",
            "docs/specs/requirements.adoc:5 duplicate-id",
            "docs/specs/requirements.adoc:8 duplicate-id",
        ]
    );
}

// owldex: check.fix
#[test]
fn 直す問題がなければファイルを書き換えない() {
    let root = copy_fixture("clean", "untouched");
    let before = read(&root, "docs/specs/shop/index.adoc");
    let outcome = fix(&root, &Registry::default()).unwrap();
    assert!(outcome.fixed.is_empty());
    assert_eq!(read(&root, "docs/specs/shop/index.adoc"), before);
}

// owldex: check.fix
// owldex: check.fix-limits
#[test]
fn 書き換えられない参照があってもほかの問題を直し終える() {
    let root = copy_fixture("fix-stuck", "all");
    let outcome = fix(&root, &Registry::default()).unwrap();
    let fixed = brief(&outcome.fixed);
    assert_eq!(fixed, vec!["docs/specs/index.adoc:4 toc-left"]);
    assert!(
        brief(&outcome.remaining).contains(&"docs/specs/index.adoc:6 broken-reference".to_string()),
        "{:?}",
        outcome.remaining
    );
}
