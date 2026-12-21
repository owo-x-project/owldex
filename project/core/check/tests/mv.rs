//! 「ノードと文書を参照ごと移せる」と、変わったファイルにかかる問題の取り出しを確かめる。
//!
//! このリポジトリのファイルもコードからの参照の走査の対象になるので、拾われる形の行は、
//! 行頭が文字列の引用符になるように書く。

mod common;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use common::{brief, copy_fixture, d2_registry, read};
use owldex_check::{MoveError, Registry, Severity, check, move_path, related};
use owldex_model::{Workspace, code_refs::CodeRefs};

/// テストのたびに作るコードのファイル。
fn write_code(root: &Path, text: &str) -> CodeRefs {
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/t.rs"), text).unwrap();
    CodeRefs::scan_files(root, ["src/t.rs"])
}

fn findings(root: &Path, registry: &Registry) -> Vec<String> {
    let ws = Workspace::load(root).unwrap();
    let code = CodeRefs::scan_files(root, ["src/t.rs"]);
    brief(&check(&ws, &code, registry))
}

/// ディレクトリの下のファイルと中身。
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(d) = pending.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                pending.push(e.path());
            } else {
                out.insert(e.path(), std::fs::read(e.path()).unwrap());
            }
        }
    }
    out
}

// owldex-test: check.move
#[test]
fn ノードを移すと_下のものと_要件の_id_と_参照と_コードのコメントをまとめて書き換える() {
    let root = copy_fixture("move", "node");
    let code = write_code(
        &root,
        concat!(
            "fn f() {}\r\n",
            "// owldex-test: a.c.deep\r\n",
            "/* owldex-impl: a.one */\r\n",
            "// owldex-test: a.one\r\n",
            "// owldex-test: b.two\r\n",
        ),
    );
    assert_eq!(findings(&root, &d2_registry()), Vec::<String>::new());

    let outcome = move_path(&root, &code, "docs/specs/a", "docs/specs/b/a", &[]).unwrap();

    assert_eq!(outcome.from, "docs/specs/a");
    assert_eq!(outcome.to, "docs/specs/b/a");
    assert_eq!(
        outcome.moved,
        [
            "docs/specs/b/a/c/deep.flow.d2",
            "docs/specs/b/a/c/index.adoc",
            "docs/specs/b/a/index.adoc",
        ]
    );
    assert_eq!(
        outcome.rewritten,
        [
            "docs/specs/b/a/c/index.adoc",
            "docs/specs/b/a/index.adoc",
            "docs/specs/b/index.adoc",
            "docs/specs/index.adoc",
            "src/t.rs",
        ]
    );
    assert!(!root.join("docs/specs/a").exists());
    assert_eq!(
        read(&root, "docs/specs/b/a/index.adoc"),
        "= A
:description: A
:toc: left

A のノード。

== 要件

[[b.a.one]]一つめ::
同じ文書の <<b.a.one>> と、xref:../index.adoc#b.two[B の二つめ] を指す。

== ノード

* xref:c/index.adoc[C]
"
    );
    assert_eq!(
        read(&root, "docs/specs/b/a/c/index.adoc"),
        "= C
:description: C
:toc: left

C のノード。

== 要件

[[b.a.c.deep]]深い::
xref:../index.adoc#b.a.one[A の一つめ] と xref:../../index.adoc#b.two[B の二つめ] を指す。
+
.流れ
[#deep-flow]
image::deep.flow.d2[]
"
    );
    assert_eq!(
        read(&root, "docs/specs/b/index.adoc"),
        "= B
:description: B
:toc: left

B のノード。

== 要件

[[b.two]]二つめ::
xref:a/index.adoc#b.a.one[A の一つめ] と xref:a/c/index.adoc#b.a.c.deep[C の深い] を指す。

== ノード

* xref:a/index.adoc[A]
"
    );
    assert_eq!(
        read(&root, "docs/specs/index.adoc"),
        "= 例
:description: 例
:toc: left

例の正本。

== ノード

* xref:b/index.adoc[B]
* xref:d/index.adoc[D]
* xref:e/index.adoc[E]
"
    );
    assert_eq!(
        read(&root, "src/t.rs"),
        concat!(
            "fn f() {}\r\n",
            "// owldex-test: b.a.c.deep\r\n",
            "/* owldex-impl: b.a.one */\r\n",
            "// owldex-test: b.a.one\r\n",
            "// owldex-test: b.two\r\n",
        )
    );
    assert_eq!(findings(&root, &d2_registry()), Vec::<String>::new());
}

// owldex-test: check.move
#[test]
fn 文書だけをほかのノードに移すと_参照のパスと両方の親のリンクを書き換える() {
    let root = copy_fixture("move", "document");
    let code = write_code(&root, "");

    let outcome = move_path(
        &root,
        &code,
        "docs/specs/d/design.adoc",
        "docs/specs/e/design.adoc",
        &[],
    )
    .unwrap();

    assert_eq!(outcome.moved, ["docs/specs/e/design.adoc"]);
    assert_eq!(
        outcome.rewritten,
        [
            "docs/specs/d/index.adoc",
            "docs/specs/d/requirements.adoc",
            "docs/specs/e/design.adoc",
            "docs/specs/e/index.adoc",
            "docs/specs/e/requirements.adoc",
        ]
    );
    assert!(root.join("docs/specs/d/design.flow.d2").is_file());
    assert_eq!(
        read(&root, "docs/specs/e/design.adoc"),
        "= D の設計
:description: D の設計
:toc: left

xref:../d/requirements.adoc#d.x[エックス] と xref:../e/requirements.adoc#e.y[ワイ] を満たす。

.流れ
image::../d/design.flow.d2[]
"
    );
    assert_eq!(
        read(&root, "docs/specs/d/index.adoc"),
        "= D
:description: D
:toc: left

D のノード。

== 文書

* xref:requirements.adoc[D の要件]
"
    );
    assert_eq!(
        read(&root, "docs/specs/e/index.adoc"),
        "= E
:description: E
:toc: left

E のノード。

== 文書

* xref:requirements.adoc[E の要件]
* xref:design.adoc[D の設計]
"
    );
    assert!(
        read(&root, "docs/specs/d/requirements.adoc").contains("xref:../e/design.adoc[D の設計]")
    );
    assert!(read(&root, "docs/specs/e/requirements.adoc").contains("xref:design.adoc[D の設計]"));
    assert_eq!(findings(&root, &d2_registry()), Vec::<String>::new());
}

// owldex-test: check.move
#[test]
fn 移す先が既にあるとき_親のノードがないとき_docs_specs_の外を指すときは何も変えずに断る() {
    let root = copy_fixture("move", "refuse");
    let code = write_code(&root, "// owldex-test: a.one\n");
    let before = snapshot(&root);
    for (from, to, message) in [
        ("docs/specs/a", "docs/specs/b", "既にある"),
        (
            "docs/specs/d/design.adoc",
            "docs/specs/e/requirements.adoc",
            "既にある",
        ),
        ("docs/specs/a", "docs/specs/x/a", "親のノード"),
        ("docs/specs/a", "docs/a", "`docs/specs/` の中"),
        ("docs/specs/a", "docs/specs/../../a", "`docs/specs/` の中"),
        ("docs/plans", "docs/specs/plans", "`docs/specs/` の中"),
        ("docs/specs/a", "docs/specs/a/c/a", "それ自身の中"),
        ("docs/specs/zzz", "docs/specs/b/zzz", "ない"),
    ] {
        match move_path(&root, &code, from, to, &[]) {
            Err(MoveError::Refused(m)) => assert!(m.contains(message), "{from} -> {to}: {m}"),
            other => panic!("{from} -> {to} を断らなかった: {other:?}"),
        }
        assert_eq!(snapshot(&root), before, "{from} -> {to} で何かが変わった");
    }
}

// owldex-test: check.after-edit
#[test]
fn 変わったファイルと_それを参照するファイルの問題だけを取り出す() {
    let root = copy_fixture("move", "related");
    let code = write_code(&root, "// owldex-impl: a.one\n// owldex-impl: d.x\n");
    // A の一つめを消し、関係のない E にも誤りを作る。
    let a = read(&root, "docs/specs/a/index.adoc").replace("[[a.one]]", "[[a.uno]]");
    std::fs::write(root.join("docs/specs/a/index.adoc"), a).unwrap();
    let e = read(&root, "docs/specs/e/requirements.adoc").replace("design.adoc", "nothing.adoc");
    std::fs::write(root.join("docs/specs/e/requirements.adoc"), e).unwrap();

    let ws = Workspace::load(&root).unwrap();
    let all = check(&ws, &code, &d2_registry());
    let picked = related(&ws, &code, &all, &["docs/specs/a/index.adoc".to_string()]);
    assert_eq!(
        brief(&picked),
        [
            "docs/specs/a/c/index.adoc:10 broken-anchor",
            "docs/specs/a/index.adoc:10 broken-anchor",
            "docs/specs/b/index.adoc:10 broken-anchor",
            "src/t.rs:1 broken-code-reference",
        ]
    );
    assert!(brief(&all).contains(&"docs/specs/e/requirements.adoc:6 broken-reference".to_string()));
}

// owldex-test: check.move
#[test]
fn このリポジトリの写しのノードを移しても_本体の規則の誤りが増えない() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("move-repo");
    let _ = std::fs::remove_dir_all(&root);
    copy_dir(&repo.join("docs"), &root.join("docs"));
    let code = write_code(
        &root,
        "// owldex-test: check.move\n// owldex-impl: check.after-edit\n",
    );
    let errors = |root: &Path| -> Vec<String> {
        let ws = Workspace::load(root).unwrap();
        let code = CodeRefs::scan_files(root, ["src/t.rs"]);
        check(&ws, &code, &Registry::default())
            .into_iter()
            .filter(|f| f.severity == Severity::Error)
            .map(|f| f.rule)
            .collect()
    };
    let before = errors(&root);

    let outcome = move_path(
        &root,
        &code,
        "docs/specs/check",
        "docs/specs/workspace/check",
        &[],
    )
    .unwrap();
    assert!(outcome.rewritten.contains(&"src/t.rs".to_string()));
    assert!(read(&root, "src/t.rs").contains("workspace.check.move"));
    let after = errors(&root);
    assert!(
        after.len() <= before.len(),
        "{before:?} から {after:?} に増えた"
    );

    // 戻しても増えない。
    let code = CodeRefs::scan_files(&root, ["src/t.rs"]);
    move_path(
        &root,
        &code,
        "docs/specs/workspace/check",
        "docs/specs/check",
        &[],
    )
    .unwrap();
    assert!(errors(&root).len() <= before.len());
    assert!(read(&root, "src/t.rs").contains("owldex-test: check.move"));
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}
