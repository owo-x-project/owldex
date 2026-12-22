//! 検索の設計の「索引はメモリの上にだけ置く」を確かめる。

mod common;

use common::*;
use owldex_model::{Pos, Workspace, code_refs::CodeRefs, parse_document};
use owldex_search::Index;

// owldex-test: search.disposable-index
#[test]
fn 要件の表で_id_から見出しと本文と場所を引ける() {
    let index = index(&fixture("basic"));
    let found = index.requirement("ui.diff");
    assert_eq!(found.len(), 1);
    let r = &found[0];
    assert_eq!(r.heading, "差分を見せる");
    assert!(
        r.body
            .starts_with("正本の差分を、描画した文書の上で見せる。")
    );
    assert_eq!(r.path, "ui/index.adoc");
    assert_eq!(r.start, Pos::new(7, 1));
    assert!(index.requirement("ui.none").is_empty());
}

// owldex-test: search.disposable-index
#[test]
fn 文書を変えたら_その文書の分だけ作り直せば全部作り直したものと同じになる() {
    let root = copy_fixture("basic", "update");
    let mut index = index(&root);
    let path = root.join("docs/specs/ui/index.adoc");
    let changed = std::fs::read_to_string(&path).unwrap().replace(
        "[[ui.search-box]]検索欄を置く::\n画面の上に検索欄を置く。",
        "[[ui.history]]履歴を見せる::\n変更の履歴を見せる。\n参照: xref:../plugins/index.adoc#plugins.cache[キャッシュ]。",
    );
    std::fs::write(&path, &changed).unwrap();

    index.update_document(&parse_document("ui/index.adoc", changed));
    assert_eq!(index, Index::build(&Workspace::load(&root).unwrap()));
    assert!(index.requirement("ui.search-box").is_empty());
    assert_eq!(index.requirement("ui.history").len(), 1);
    assert_eq!(index.references("plugins.cache").specs.len(), 2);
}

// owldex-test: search.disposable-index
#[test]
fn 文書が消えたら_その文書の分を除けば全部作り直したものと同じになる() {
    let root = copy_fixture("basic", "remove");
    let mut index = index(&root);
    std::fs::remove_file(root.join("docs/specs/plugins/index.adoc")).unwrap();

    index.remove_document("plugins/index.adoc");
    assert_eq!(index, Index::build(&Workspace::load(&root).unwrap()));
    assert!(index.requirement("plugins.worktree").is_empty());
}

// owldex-test: search.disposable-index
#[test]
fn コードのファイルが変わったら_そのファイルの分だけ入れ替えれば全部作り直したものと同じになる() {
    let (dir, refs) = code_refs(
        "rescan",
        &[
            ("src/a.rs", &[("impl", "ui.diff")]),
            (
                "tests/a.rs",
                &[("test", "ui.diff"), ("test", "plugins.cache")],
            ),
        ],
    );
    let mut index = index(&fixture("basic"));
    index.set_code_refs(&refs);
    assert_eq!(index.code_refs("tests/a.rs").len(), 2);

    std::fs::write(dir.join("tests/a.rs"), "fn f() {}\n").unwrap();
    std::fs::write(
        dir.join("tests/b.rs"),
        format!("// owldex-{}: ui.search-box\n", "test"),
    )
    .unwrap();
    let mut rescanned = refs.clone();
    for path in ["tests/a.rs", "tests/b.rs"] {
        rescanned.rescan(&dir, path);
        index.update_code_file(path, rescanned.file(path));
    }

    let mut full = self::index(&fixture("basic"));
    full.set_code_refs(&CodeRefs::scan_files(
        &dir,
        ["src/a.rs", "tests/a.rs", "tests/b.rs"],
    ));
    assert_eq!(index, full);
    assert!(index.code_refs("tests/a.rs").is_empty());
    assert!(index.references("plugins.cache").code.is_empty());
}

// owldex-test: search.references
#[test]
fn 逆引きの表で要件を参照している正本の箇所とコードからの参照を引ける() {
    let (_, refs) = code_refs(
        "reverse",
        &[("tests/plugins.rs", &[("test", "plugins.worktree")])],
    );
    let mut index = index(&fixture("basic"));
    index.set_code_refs(&refs);

    let found = index.references("plugins.worktree");
    let specs: Vec<(&str, Pos)> = found
        .specs
        .iter()
        .map(|l| (l.path.as_str(), l.pos))
        .collect();
    assert_eq!(specs, [("ui/index.adoc", Pos::new(9, 9))]);
    let code: Vec<(&str, &str)> = found
        .code
        .iter()
        .map(|r| (r.path.as_str(), r.id.as_str()))
        .collect();
    assert_eq!(code, [("tests/plugins.rs", "plugins.worktree")]);

    // 同じ文書の中の参照も引ける。
    let same = index.references("plugins.cache").specs;
    let same: Vec<&str> = same.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(same, ["plugins/index.adoc"]);
}

// owldex-test: search.references
#[test]
fn 逆引きの表で文書を参照している箇所と_その文書の要件を指すコードからの参照を引ける() {
    let (_, refs) = code_refs(
        "reverse-doc",
        &[
            ("src/a.rs", &[("impl", "plugins.cache")]),
            ("src/b.rs", &[("impl", "ui.diff")]),
        ],
    );
    let mut index = index(&fixture("basic"));
    index.set_code_refs(&refs);

    let found = index.references("docs/specs/plugins/index.adoc");
    let paths: Vec<&str> = found.specs.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(paths, ["index.adoc", "plugins/index.adoc", "ui/index.adoc"]);
    let code: Vec<&str> = found.code.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(code, ["src/a.rs"]);
}
