//! 検索の設計の「条件は AND と除外だけで組み合わせる」を確かめる。

mod common;

use std::collections::BTreeMap;

use common::*;
use owldex_model::code_refs::CodeRefKind;
use owldex_search::{Condition, Index, Query, QueryError, Term, UnitKind, search_worktrees};

fn cond(negated: bool, term: Term) -> Condition {
    Condition { negated, term }
}

// owldex-test: search.conditions
#[test]
fn 本文の語を重ねるとすべてを含むものに絞る() {
    let index = index(&fixture("basic"));
    assert_eq!(
        requirement_ids(&search(&index, "worktree document")),
        ["plugins.worktree"]
    );
    assert_eq!(
        requirement_ids(&search(&index, "差分 worktree")),
        ["ui.diff"]
    );
}

// owldex-test: search.conditions
#[test]
fn 引用符で囲んだ語句は空白を含めて探す() {
    let index = index(&fixture("basic"));
    assert_eq!(
        requirement_ids(&search(&index, "the cache")),
        ["plugins.worktree", "plugins.cache"]
    );
    assert_eq!(
        requirement_ids(&search(&index, "\"the cache\"")),
        ["plugins.worktree"]
    );
}

// owldex-test: search.conditions
#[test]
fn 結果の単位を選べ_省略するとすべてを返す() {
    let index = index(&fixture("basic"));
    assert_eq!(
        names(&search(&index, "ガイド")),
        [
            "document ui/index.adoc UI",
            "section ui/index.adoc 設計",
            "section ui/index.adoc 差分の出し方",
        ]
    );
    assert_eq!(
        names(&search(&index, "ガイド kind:section")),
        [
            "section ui/index.adoc 設計",
            "section ui/index.adoc 差分の出し方"
        ]
    );
    assert_eq!(
        names(&search(&index, "kind:document")),
        [
            "document index.adoc 例の正本",
            "document plugins/index.adoc Plugins",
            "document ui/index.adoc UI",
        ]
    );
    assert_eq!(
        requirement_ids(&search(&index, "kind:requirement")),
        [
            "plugins.worktree",
            "plugins.cache",
            "ui.diff",
            "ui.search-box"
        ]
    );
}

// owldex-test: search.conditions
#[test]
fn 場所はノードのパスの前方一致で絞る() {
    let index = index(&fixture("basic"));
    assert_eq!(
        requirement_ids(&search(&index, "worktree under:ui/")),
        ["ui.diff"]
    );
    assert_eq!(
        requirement_ids(&search(
            &index,
            "kind:requirement under:docs/specs/plugins/"
        )),
        ["plugins.worktree", "plugins.cache"]
    );
}

// owldex-test: search.conditions
#[test]
fn 先頭に_minus_を付けた語や条件はそれに合うものを除く() {
    let index = index(&fixture("basic"));
    assert_eq!(
        requirement_ids(&search(&index, "worktree -under:plugins/")),
        ["ui.diff"]
    );
    assert_eq!(
        requirement_ids(&search(&index, "kind:requirement -worktree")),
        ["ui.search-box"]
    );
    assert_eq!(
        requirement_ids(&search(
            &index,
            "kind:requirement -\"the cache\" under:plugins/"
        )),
        ["plugins.cache"]
    );
    assert_eq!(
        names(&search(&index, "ガイド -kind:document -kind:requirement")),
        [
            "section ui/index.adoc 設計",
            "section ui/index.adoc 差分の出し方"
        ]
    );
}

// owldex-test: search.conditions
// owldex-test: search.references
#[test]
fn 参照先で絞ると_指定した要件や文書を参照しているものを返す() {
    let index = index(&fixture("basic"));
    assert_eq!(
        names(&search(&index, "refs:plugins.worktree")),
        [
            "document ui/index.adoc UI",
            "section ui/index.adoc 要件",
            "requirement ui/index.adoc ui.diff",
        ]
    );
    // 同じ文書の中からの参照も含む。
    assert_eq!(
        requirement_ids(&search(&index, "refs:plugins.cache")),
        ["plugins.worktree"]
    );
    assert_eq!(
        names(&search(&index, "refs:ui/index.adoc")),
        ["document index.adoc 例の正本", "section index.adoc ノード"]
    );
    assert_eq!(
        requirement_ids(&search(&index, "kind:requirement -refs:plugins/index.adoc")),
        ["plugins.cache", "ui.search-box"]
    );
}

// owldex-test: search.conditions
#[test]
fn テストと実装の有無でコードから参照されている要件に絞る() {
    let (_, refs) = code_refs(
        "has",
        &[
            (
                "src/ui.rs",
                &[("impl", "ui.diff"), ("impl", "ui.search-box")],
            ),
            ("tests/ui.rs", &[("test", "ui.diff")]),
        ],
    );
    let mut index = index(&fixture("basic"));
    index.set_code_refs(&refs);
    assert_eq!(requirement_ids(&search(&index, "has:test")), ["ui.diff"]);
    assert_eq!(
        requirement_ids(&search(&index, "has:impl")),
        ["ui.diff", "ui.search-box"]
    );
    assert_eq!(
        requirement_ids(&search(&index, "has:impl -has:test")),
        ["ui.search-box"]
    );
    assert_eq!(
        requirement_ids(&search(&index, "kind:requirement -has:impl")),
        ["plugins.worktree", "plugins.cache"]
    );
    // テストと実装の有無は要件にだけ当てはまる。
    assert!(
        search(&index, "has:test")
            .iter()
            .all(|h| h.unit.kind == UnitKind::Requirement)
    );
}

// owldex-test: search.conditions
#[test]
fn worktree_を選んで探し_省略すると今の_worktree_を探す() {
    let main = index(&fixture("basic"));
    let root = copy_fixture("basic", "worktree");
    let path = root.join("docs/specs/ui/index.adoc");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("検索欄を置く。", "検索欄と履歴を置く。");
    std::fs::write(&path, text).unwrap();
    let topic = index(&root);
    let indexes = BTreeMap::from([("main".to_string(), main), ("topic".to_string(), topic)]);

    let found = |q: &str| -> Vec<(String, String)> {
        search_worktrees(&indexes, "main", &Query::parse(q).unwrap())
            .into_iter()
            .map(|(w, h)| (w.to_string(), h.unit.id.unwrap_or(h.unit.title)))
            .collect()
    };
    assert!(found("履歴").is_empty());
    assert_eq!(
        found("履歴 kind:requirement worktree:topic"),
        [("topic".to_string(), "ui.search-box".to_string())]
    );
    assert_eq!(
        found("差分 kind:requirement -worktree:main"),
        Vec::<(String, String)>::new()
    );
    assert_eq!(found("差分 kind:requirement").len(), 1);
}

// owldex-test: search.conditions
#[test]
fn 一行の文字列と_mcp_の引数の形から同じ条件を作る() {
    let from_args: Query = serde_json::from_str(
        r#"{
          "text": ["差分"],
          "under": "ui/",
          "not": { "text": ["worktree"], "under": "plugins/" }
        }"#,
    )
    .unwrap();
    assert_eq!(
        from_args,
        Query::parse("差分 under:ui/ -worktree -under:plugins/").unwrap()
    );
    assert_eq!(
        from_args.conditions,
        [
            cond(false, Term::Text("差分".into())),
            cond(false, Term::Under("ui/".into())),
            cond(true, Term::Text("worktree".into())),
            cond(true, Term::Under("plugins/".into())),
        ]
    );

    let from_args: Query = serde_json::from_value(serde_json::json!({
        "text": "the cache",
        "kind": "requirement",
        "refs": ["plugins.cache", "docs/specs/ui/index.adoc"],
        "has": "test",
        "worktree": "topic",
        "not": { "has": "impl", "kind": ["section"] }
    }))
    .unwrap();
    assert_eq!(
        from_args,
        Query::parse(
            "\"the cache\" kind:requirement refs:plugins.cache refs:ui/index.adoc has:test \
             worktree:topic -has:impl -kind:section"
        )
        .unwrap()
    );
    assert!(
        from_args
            .conditions
            .contains(&cond(true, Term::Has(CodeRefKind::Impl)))
    );
}

// owldex-test: search.conditions
#[test]
fn 条件の名前に引用符で囲んだ値を書ける_知らない名前の語は本文の語とする() {
    assert_eq!(
        Query::parse("under:\"a b/\" http://example.com -")
            .unwrap()
            .conditions,
        [
            cond(false, Term::Text("-".into())),
            cond(false, Term::Text("http://example.com".into())),
            cond(false, Term::Under("a b/".into())),
        ]
    );
}

// owldex-test: search.conditions
#[test]
fn 読めない条件は誤りとして返す() {
    assert!(matches!(
        Query::parse("kind:paragraph"),
        Err(QueryError::UnknownValue { key: "kind", .. })
    ));
    assert!(matches!(
        Query::parse("has:docs"),
        Err(QueryError::UnknownValue { key: "has", .. })
    ));
    assert!(matches!(
        Query::parse("差分 under:"),
        Err(QueryError::EmptyValue { key: "under" })
    ));
    assert!(serde_json::from_str::<Query>(r#"{"not": {"not": {"text": "a"}}}"#).is_err());
    assert!(serde_json::from_str::<Query>(r#"{"or": ["a"]}"#).is_err());
}

// owldex-test: search.conditions
#[test]
fn 条件のない検索はすべての単位を返す() {
    let index: Index = index(&fixture("basic"));
    let all = search(&index, "").len();
    let each: usize = ["document", "section", "requirement"]
        .iter()
        .map(|k| search(&index, &format!("kind:{k}")).len())
        .sum();
    assert_eq!(all, each);
    assert_eq!(all, 3 + 6 + 4);
}
