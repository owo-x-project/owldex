//! コードからの参照の拾い方を確かめる。
//!
//! このリポジトリのファイルも走査の対象になるので、拾われる形の行を入力に書くときは、
//! 行頭が文字列の引用符になるように、`\n` でつないだ 1 行の文字列にする。

use std::path::PathBuf;

use owldex_model::{
    Pos,
    code_refs::{CodeRefKind, CodeRefs, parse_line, scan_bytes, scan_text},
};

fn ids(text: &str) -> Vec<String> {
    scan_text(text).into_iter().map(|(_, _, id)| id).collect()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("owldex-model-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// owldex-test: conventions.code-reference
#[test]
fn どのコメントの記号でも拾い_同じ記号を重ねたものも拾う() {
    let lines = [
        "// owldex-test: a.slashes",
        "/// owldex-test: a.doc-slashes",
        "# owldex-test: a.hash",
        "## owldex-test: a.hashes",
        "-- owldex-test: a.dashes",
        "--- owldex-test: a.more-dashes",
        "; owldex-test: a.semicolon",
        ";; owldex-test: a.semicolons",
        "% owldex-test: a.percent",
        "' owldex-test: a.quote",
        "/* owldex-test: a.block */",
        " * owldex-test: a.star",
        "<!-- owldex-test: a.html -->",
        "(* owldex-test: a.ml *)",
        "{- owldex-test: a.haskell -}",
    ];
    assert_eq!(
        ids(&lines.join("\n")),
        lines
            .iter()
            .map(|l| l.split_whitespace().nth(2).unwrap().to_string())
            .collect::<Vec<_>>()
    );
}

// owldex-test: conventions.code-reference
#[test]
fn 種類と_id_の先頭の位置を返す() {
    let found = scan_text("fn f() {}\n\t  // owldex-impl: a.impl\r\n# owldex-test:  a.test\n");
    assert_eq!(
        found,
        vec![
            (Pos::new(2, 20), CodeRefKind::Impl, "a.impl".to_string()),
            (Pos::new(3, 17), CodeRefKind::Test, "a.test".to_string()),
        ]
    );
    let (col, kind, id) = parse_line("-- owldex-test: a.line").unwrap();
    assert_eq!((col, kind, id), (17, CodeRefKind::Test, "a.line"));
}

// owldex-test: conventions.code-reference
#[test]
fn id_の後には空白と閉じの記号だけが続いてよい() {
    assert_eq!(
        ids(
            "/* owldex-test: a.one */  \n<!-- owldex-test: a.two-->\n(* owldex-test: a.three *)\t\n{- owldex-test: a.four -}"
        ),
        ["a.one", "a.two", "a.three", "a.four"]
    );
    assert_eq!(
        ids(
            "// owldex-test: a.one 説明\n// owldex-test: a.two a.three\n/* owldex-test: a.four */ x"
        ),
        Vec::<String>::new()
    );
}

// owldex-test: conventions.code-reference
#[test]
fn 文字列のリテラルの中とコードの後ろに続けたコメントは拾わない() {
    let text = "let s = \"// owldex-test: a.literal\";\n    \"// owldex-test: a.line-literal\",\nfoo(); // owldex-test: a.trailing\nx = 1  # owldex-test: a.trailing-hash\n";
    assert_eq!(ids(text), Vec::<String>::new());
}

// owldex-test: conventions.code-reference
#[test]
fn 形の違う行は拾わない() {
    let text = [
        "//owldex-test: a.no-space",
        "// owldex-test:a.no-space",
        "// owldex-test:",
        "// owldex-test: A.Upper",
        "// owldex-test: a..empty",
        "// owldex-tests: a.plural",
        "// see owldex-test: a.prefixed",
        "owldex-test: a.no-comment",
    ]
    .join("\n");
    assert_eq!(ids(&text), Vec::<String>::new());
}

// owldex-test: conventions.code-reference
#[test]
fn バイナリのファイルと_utf8_として読めないファイルは飛ばす() {
    let mut binary = b"// owldex-test: a.binary\n".to_vec();
    binary.push(0);
    assert_eq!(scan_bytes("bin", &binary), vec![]);

    let mut invalid = b"// owldex-test: a.invalid\n".to_vec();
    invalid.push(0xff);
    assert_eq!(scan_bytes("latin", &invalid), vec![]);

    // NUL を探すのは先頭の 8 KiB だけ。
    let mut late = b"// owldex-test: a.late\n".to_vec();
    late.extend(std::iter::repeat_n(b' ', 8 * 1024));
    late.push(0);
    assert_eq!(scan_bytes("late", &late).len(), 1);
}

// owldex-test: conventions.code-reference
#[test]
fn docs_の外のファイルだけを調べ_調べ直すと変わったかを返す() {
    let root = temp_dir("scan");
    std::fs::create_dir_all(root.join("docs/specs")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("docs/specs/x.rs"), "// owldex-test: a.in-docs\n").unwrap();
    std::fs::write(
        root.join("src/a.rs"),
        "// owldex-test: a.first\n// owldex-impl: a.impl\n",
    )
    .unwrap();
    std::fs::write(root.join("src/b.rs"), "fn main() {}\n").unwrap();

    let mut code = CodeRefs::scan(&root).unwrap();
    let all: Vec<(&str, usize, &str)> = code
        .iter()
        .map(|r| (r.path.as_str(), r.pos.line, r.id.as_str()))
        .collect();
    assert_eq!(all, [("src/a.rs", 1, "a.first"), ("src/a.rs", 2, "a.impl")]);
    assert_eq!(code.test_files().collect::<Vec<_>>(), ["src/a.rs"]);

    // owldex-impl: だけが変わっても、テストの一覧は変わらない。
    std::fs::write(
        root.join("src/a.rs"),
        "// owldex-test: a.first\n// owldex-impl: a.other\n",
    )
    .unwrap();
    let r = code.rescan(&root, "src/a.rs");
    assert!(r.changed && !r.tests_changed);

    std::fs::write(root.join("src/b.rs"), "// owldex-test: a.second\n").unwrap();
    let r = code.rescan(&root, "src/b.rs");
    assert!(r.changed && r.tests_changed);
    assert_eq!(code.tests().count(), 2);

    let r = code.rescan(&root, "src/b.rs");
    assert!(!r.changed && !r.tests_changed);

    std::fs::remove_file(root.join("src/b.rs")).unwrap();
    let r = code.rescan(&root, "src/b.rs");
    assert!(r.changed && r.tests_changed);
    assert!(code.file("src/b.rs").is_empty());

    assert!(!code.rescan(&root, "docs/specs/x.rs").changed);
}
