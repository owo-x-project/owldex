//! `owldex mv` を、実行ファイルを起動して確かめる。

mod common;

use common::{copy_fixture, owldex, stdout};

// owldex-test: check.move
#[test]
fn 今のディレクトリからのパスで移し_書き換えたファイルの一覧と検査の結果を出す() {
    let root = copy_fixture("move", "cli");
    let out = owldex(&root.join("docs/specs"), &["mv", "a", "b/a/"]);
    assert_eq!(
        stdout(&out),
        "moved: docs/specs/a -> docs/specs/b/a
rewritten: docs/specs/b/a/index.adoc
rewritten: docs/specs/b/index.adoc
rewritten: docs/specs/index.adoc
docs/specs/b/a/index.adoc:10:1: error[broken-reference]: 参照の先 `b/a/nothing.adoc` がない
"
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        std::fs::read_to_string(root.join("docs/specs/b/index.adoc"))
            .unwrap()
            .contains("[[b.two]]二つめ::\nxref:a/index.adoc#b.a.one[A の一つめ]")
    );
}

// owldex-test: check.move
#[test]
fn 断ったときは何も変えず_理由を示して終了コード_2_で終わる() {
    let root = copy_fixture("move", "cli-refuse");
    let before = std::fs::read_to_string(root.join("docs/specs/index.adoc")).unwrap();
    for (from, to, message) in [
        ("docs/specs/a", "docs/specs/b", "既にある"),
        ("docs/specs/a", "docs/specs/x/a", "親のノード"),
        ("docs/specs/a", "docs/a", "`docs/specs/` の中"),
        ("docs/specs/a", "../a", "`docs/specs/` の中"),
    ] {
        let out = owldex(&root, &["mv", from, to]);
        assert_eq!(out.status.code(), Some(2), "{from} -> {to}");
        assert_eq!(stdout(&out), "");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains(message), "{from} -> {to}: {err}");
    }
    assert!(root.join("docs/specs/a/index.adoc").is_file());
    assert_eq!(
        std::fs::read_to_string(root.join("docs/specs/index.adoc")).unwrap(),
        before
    );
}
