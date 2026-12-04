//! 検査の「自動の修正」の節の要件を確かめる。

mod common;

use common::{brief, copy_fixture, d2_registry, read};
use owldex_check::{Registry, fix};
use owldex_model::code_refs::CodeRefs;

// owldex-test: check.fix
// owldex-test: conventions.index-links
// owldex-test: conventions.order
// owldex-test: conventions.header
#[test]
fn リンクの漏れと切れと順と目次の指定を直す() {
    let root = copy_fixture("fix-links", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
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

// owldex-test: check.fix
#[test]
fn 直した内容をファイルの位置付きで示す() {
    let root = copy_fixture("fix-links", "report");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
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

// owldex-test: check.fix
// owldex-test: conventions.small-node
#[test]
fn ほかのファイルがあるノードの要件を_requirements_adoc_に移し参照を書き換える() {
    let root = copy_fixture("fix-move", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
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

// owldex-test: check.fix
#[test]
fn アンカーが別の文書で見つかれば参照のパスを書き換える() {
    let root = copy_fixture("fix-moved-ref", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert!(read(&root, "docs/specs/requirements.adoc").contains(
        "xref:shop/index.adoc#shop.pay[払える] と xref:shop/index.adoc#shop.refund[返す]"
    ));
}

// owldex-test: check.fix-limits
#[test]
fn 判断のいる問題は直さずに示す() {
    let root = copy_fixture("fix-limits", "all");
    let before = read(&root, "docs/specs/requirements.adoc");
    let outcome = fix(&root, &CodeRefs::default(), &d2_registry()).unwrap();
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

// owldex-test: check.fix
#[test]
fn 直す問題がなければファイルを書き換えない() {
    let root = copy_fixture("clean", "untouched");
    let before = read(&root, "docs/specs/shop/index.adoc");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert!(outcome.fixed.is_empty());
    assert_eq!(read(&root, "docs/specs/shop/index.adoc"), before);
}

// owldex-test: check.fix
// owldex-test: check.fix-limits
#[test]
fn 書き換えられない参照があってもほかの問題を直し終える() {
    let root = copy_fixture("fix-stuck", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    let fixed = brief(&outcome.fixed);
    assert_eq!(fixed, vec!["docs/specs/index.adoc:4 toc-left"]);
    assert!(
        brief(&outcome.remaining).contains(&"docs/specs/index.adoc:6 broken-reference".to_string()),
        "{:?}",
        outcome.remaining
    );
}

// owldex-test: check.fix
// owldex-test: conventions.small-node
#[test]
fn 同じ文書の中を指す参照も移した先へ書き換える() {
    let root = copy_fixture("fix-same-doc-ref", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert!(read(&root, "docs/specs/index.adoc").contains(
        "本文 xref:requirements.adoc#ref[参照] と <<requirements.adoc#ref,参照>> を見る。"
    ));
}

// owldex-test: check.fix
// owldex-test: conventions.index-links
#[test]
fn 節の並びが逆でも元の行の位置で直し本文を残す() {
    let root = copy_fixture("fix-section-order", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert_eq!(
        read(&root, "docs/specs/index.adoc"),
        "= 例
:description: 説明
:toc: left

== ノード

== 文書

大事な説明の段落。

* xref:requirements.adoc[要件]
* xref:architecture.adoc[構成]
"
    );
}

// owldex-test: check.fix
// owldex-test: conventions.small-node
#[test]
fn 見出しの前のアンカーの行を見出しと取り違えない() {
    let root = copy_fixture("fix-anchored-heading", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert_eq!(
        read(&root, "docs/specs/index.adoc"),
        "= 例
:description: 説明
:toc: left

[#nodes]
== ノード

* xref:shop/index.adoc[店]

本文の段落。
"
    );
    assert_eq!(
        read(&root, "docs/specs/shop/requirements.adoc"),
        "= 店の要件
:description: 店の要件
:toc: left

[[pay-group]]
== 支払い

[[shop.pay]]払える::
本文。
"
    );
}

// owldex-test: check.fix
// owldex-test: conventions.header
#[test]
fn 次の行に続く属性の後に目次の指定を足す() {
    let root = copy_fixture("fix-continued-header", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert_eq!(
        read(&root, "docs/specs/index.adoc"),
        "= 例\n:description: とても長い説明で \\\n2 行に分けて書く\n:toc: left\n\n本文。\n"
    );
}

// owldex-test: check.fix
// owldex-test: conventions.index-links
// owldex-test: conventions.order
#[test]
fn 文書とノードの節を規約の順で足し_改行の形を保つ() {
    let root = copy_fixture("fix-both-sections", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert_eq!(
        read(&root, "docs/specs/index.adoc"),
        "= 例\r\n:description: 説明\r\n:toc: left\r\n\r\n本文。\r\n\r\n== 文書\r\n\r\n* xref:requirements.adoc[例の要件]\r\n\r\n== ノード\r\n\r\n* xref:child/index.adoc[子]\r\n"
    );
    // 自分自身へのリンクを先頭に置いた並びは規約どおりなので、書き換えない。
    assert!(!outcome.fixed.iter().any(|f| f.path.contains("child")));
}

// owldex-test: check.fix
// owldex-test: check.fix-limits
// owldex-test: conventions.header
#[test]
fn 空行で終わらない文書の頭には目次の指定を一度だけ足す() {
    let root = copy_fixture("fix-header-no-blank", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(
        brief(&outcome.fixed),
        vec!["docs/specs/index.adoc:3 toc-left"]
    );
    assert_eq!(
        read(&root, "docs/specs/index.adoc"),
        "= 例\n:description: 説明\n:toc: left\n----\ncode\n----\n"
    );
    assert!(!outcome.remaining.is_empty());
}

// owldex-test: check.fix
// owldex-test: conventions.small-node
#[test]
fn 見出しの前のアンカーの行を節と一緒に扱う() {
    let root = copy_fixture("fix-section-anchors", "all");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert_eq!(brief(&outcome.remaining), Vec::<String>::new());
    assert_eq!(
        read(&root, "docs/specs/shop/index.adoc"),
        "= 店
:description: 説明
:toc: left

[#docs]
== 文書

* xref:requirements.adoc[店の要件]
* xref:design.adoc[店の設計]
"
    );
    assert_eq!(
        read(&root, "docs/specs/shop/requirements.adoc"),
        "= 店の要件\n:description: 店の要件\n:toc: left\n\n[[shop.pay]]払える::\n本文。\n"
    );
    assert!(
        read(&root, "docs/specs/index.adoc")
            .contains("* xref:requirements.adoc[例の要件]\n\n[#nodes]\n== ノード\n")
    );
}

// owldex-test: check.fix
// owldex-test: conventions.index-links
#[test]
fn 規約にない先のリンクは位置を変えない() {
    let root = copy_fixture("extra-link", "all");
    let before = read(&root, "docs/specs/index.adoc");
    let outcome = fix(&root, &CodeRefs::default(), &Registry::default()).unwrap();
    assert!(outcome.fixed.is_empty(), "{:?}", outcome.fixed);
    assert_eq!(read(&root, "docs/specs/index.adoc"), before);
}
