//! 正本の include を、worktree の中のファイルから読むことを確かめる。

use std::path::PathBuf;

use owldex_model::{Workspace, tree};

fn temp_repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("owldex-include-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("docs/specs/a")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("src/text.rs"),
        "fn x() {}\n// tag::words[]\nconst WORDS: &str = \"合意した文面\";\n// end::words[]\nfn y() {}\n",
    )
    .unwrap();
    dir
}

fn listing_text(root: &std::path::Path, path: &str) -> String {
    let ws = Workspace::load(root).unwrap();
    let doc = ws.documents.iter().find(|d| d.path == path).unwrap();
    let t = tree::build(doc, &[]);
    let mut out = String::new();
    let mut stack: Vec<&tree::Block> = t.blocks.iter().collect();
    while let Some(b) = stack.pop() {
        if b.kind == tree::BlockKind::Listing {
            out.push_str(&b.source);
        }
        stack.extend(b.children.iter());
    }
    out
}

// owldex-test: conventions.code-text
#[test]
fn 文書のディレクトリから相対で_worktree_の中のファイルのタグの範囲を取り込む() {
    let root = temp_repo("tag");
    std::fs::write(
        root.join("docs/specs/a/index.adoc"),
        "= A\n\n[source,rust]\n----\ninclude::../../../src/text.rs[tag=words]\n----\n",
    )
    .unwrap();
    assert_eq!(
        listing_text(&root, "a/index.adoc"),
        "const WORDS: &str = \"合意した文面\";"
    );
}

#[test]
fn worktree_の外のファイルは取り込まない() {
    let root = temp_repo("outside");
    let outside = root.with_extension("outside.rs");
    std::fs::write(&outside, "秘密\n").unwrap();
    let name = outside.file_name().unwrap().to_string_lossy().into_owned();
    std::fs::write(
        root.join("docs/specs/a/index.adoc"),
        format!("= A\n\n----\ninclude::../../../../{name}[]\n----\n"),
    )
    .unwrap();
    assert!(!listing_text(&root, "a/index.adoc").contains("秘密"));
}
