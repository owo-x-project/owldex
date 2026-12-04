//! 検索の設計の「本文の探し方」を確かめる。

mod common;

use std::{path::Path, time::Duration};

use common::*;
use owldex_model::Pos;

fn match_spans(index: &owldex_search::Index, query: &str) -> Vec<(Pos, Pos)> {
    let hits = search(index, &format!("{query} kind:document"));
    hits.iter()
        .flat_map(|h| h.matches.iter().map(|m| (m.start, m.end)))
        .collect()
}

// owldex-test: search.japanese
#[test]
fn 日本語の本文を語の区切りに頼らずに探す() {
    let index = index(&fixture("basic"));
    assert_eq!(requirement_ids(&search(&index, "差分")), ["ui.diff"]);
    // 「の差」は語の区切りをまたぐ。
    assert_eq!(requirement_ids(&search(&index, "正本の差")), ["ui.diff"]);
    assert_eq!(
        requirement_ids(&search(&index, "欄を置")),
        ["ui.search-box"]
    );
}

// owldex-test: search.japanese
#[test]
fn 空白で語を区切る言語では語の途中でも一致する() {
    let index = index(&fixture("basic"));
    assert_eq!(
        requirement_ids(&search(&index, "tree")),
        ["plugins.worktree", "plugins.cache", "ui.diff"]
    );
    assert_eq!(requirement_ids(&search(&index, "space")), ["plugins.cache"]);
}

// owldex-test: search.japanese
#[test]
fn 半角と全角の違いをならして探し_見つかった位置は元の位置で返す() {
    let index = index(&fixture("basic"));
    // ｶﾞｲﾄﾞ は 5 文字で、正規化するとガイドの 3 文字になる。
    assert_eq!(
        match_spans(&index, "ガイド"),
        [(Pos::new(18, 1), Pos::new(18, 5))]
    );
    assert_eq!(
        match_spans(&index, "ｶﾞｲﾄﾞ"),
        [(Pos::new(18, 1), Pos::new(18, 5))]
    );
    // Ｗｏｒｋｔｒｅｅ は全角で書いてある。
    assert!(match_spans(&index, "worktree").contains(&(Pos::new(18, 16), Pos::new(18, 23))));
}

// owldex-test: search.japanese
#[test]
fn 大文字と小文字を同じものとして扱う() {
    let index = index(&fixture("basic"));
    assert_eq!(
        match_spans(&index, "WORKTREE"),
        match_spans(&index, "worktree")
    );
    assert!(match_spans(&index, "WORKTREE").contains(&(Pos::new(8, 27), Pos::new(8, 34))));
}

// owldex-test: search.japanese
#[test]
fn アクセント付きの文字はアクセントのない文字と区別する() {
    let index = index(&fixture("basic"));
    assert_eq!(
        match_spans(&index, "café"),
        [(Pos::new(16, 3), Pos::new(16, 6))]
    );
    assert_eq!(
        match_spans(&index, "cafe"),
        [(Pos::new(16, 17), Pos::new(16, 20))]
    );
    // 結合文字で書いた語も、合成済みの文字と同じものとして探す。
    assert_eq!(
        match_spans(&index, "cafe\u{301}"),
        [(Pos::new(16, 3), Pos::new(16, 6))]
    );
}

// owldex-test: search.japanese
#[test]
fn 語の全体と一致したものを先に並べる() {
    let index = index(&fixture("basic"));
    // plugins.cache は worktrees の途中で一致するだけなので、後ろに回る。
    let hits = search(&index, "worktree kind:requirement");
    assert_eq!(
        requirement_ids(&hits),
        ["plugins.worktree", "ui.diff", "plugins.cache"]
    );
    assert!(hits[0].matches.iter().all(|m| m.whole_word));
    assert!(hits[2].matches.iter().all(|m| !m.whole_word));
}

// owldex-test: search.fast
#[test]
fn このリポジトリの正本をすぐに探せる() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let index = index(&root);
    for query in [
        "差分",
        "worktree",
        "の",
        "e",
        "-の kind:requirement",
        "refs:search/index.adoc",
    ] {
        let start = std::time::Instant::now();
        let hits = search(&index, query);
        let elapsed = start.elapsed();
        assert!(!hits.is_empty(), "{query}");
        assert!(elapsed < Duration::from_millis(100), "{query}: {elapsed:?}");
    }
}
