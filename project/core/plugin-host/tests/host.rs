mod common;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use owldex_model::{Workspace, code_refs::CodeRefs};
use owldex_plugin_host::{Declaration, PluginHost, Source};

fn dump(root: &Path) -> Vec<String> {
    let host = common::load_with(root, &[("probe", &common::probe_wasm())]).unwrap();
    run_probe(&host, root)
}

fn run_probe(host: &PluginHost, root: &Path) -> Vec<String> {
    let ws = Arc::new(Workspace::load(root).unwrap());
    host.check(root, ws, Arc::new(CodeRefs::scan(root).unwrap()))
        .unwrap()
        .into_iter()
        .map(|f| {
            assert_eq!(f.rule, "probe/dump");
            assert!(!f.error);
            f.message
        })
        .collect()
}

fn section<'a>(lines: &'a [String], from: &str, to: &str) -> Vec<&'a str> {
    let start = lines.iter().position(|l| l.starts_with(from)).unwrap();
    let end = lines.iter().position(|l| l.starts_with(to)).unwrap();
    lines[start..end].iter().map(String::as_str).collect()
}

// owldex-test: plugin-host.no-writes
#[test]
fn ファイルは_host_を通して_worktree_の中だけを読める() {
    let root = common::temp_repo("probe");
    let lines = dump(&root);
    assert_eq!(
        section(&lines, "list docs", "node "),
        vec![
            r#"list docs Ok(["docs/probe/bin.dat", "docs/probe/note.txt", "docs/specs/design.adoc", "docs/specs/index.adoc", "docs/specs/refund.flow.d2"])"#,
            r#"list none Err(FileError { code: 0, name: "not-found", message: "ない" })"#,
            r#"list up Err(FileError { code: 1, name: "out-of-scope", message: "worktree の外か、git が無視している" })"#,
            r#"read text Ok("hello\n")"#,
            "read bytes Ok(6)",
            r#"read binary Err(FileError { code: 2, name: "not-text", message: "UTF-8 として読めない（read-text のみ）" })"#,
            r#"read missing Err(FileError { code: 0, name: "not-found", message: "ない" })"#,
            r#"read outside Err(FileError { code: 1, name: "out-of-scope", message: "worktree の外か、git が無視している" })"#,
            r#"read absolute Err(FileError { code: 1, name: "out-of-scope", message: "worktree の外か、git が無視している" })"#,
            // WASI のファイルシステムには、読めるディレクトリを 1 つも渡さない。
            "fs Err(NotFound)",
        ]
    );
}

#[test]
fn 検査には見る範囲にかかるファイルを渡す() {
    let root = common::temp_repo("probe");
    let lines = dump(&root);
    // 自分のディレクトリ、付随ファイル、正本の文書。wasm を置いた plugins/ はかからない。
    assert_eq!(
        lines[0],
        "changed docs/probe/bin.dat docs/probe/note.txt docs/specs/design.adoc docs/specs/index.adoc docs/specs/refund.flow.d2"
    );
}

#[test]
fn 規約で意味の付いたものを本体の検査と同じ解釈で渡す() {
    let root = common::temp_repo("probe");
    let lines = dump(&root);
    assert_eq!(
        section(&lines, "node ", "doc "),
        vec![
            "node docs/specs files=docs/specs/design.adoc,docs/specs/index.adoc,docs/specs/refund.flow.d2 children=",
            r#"req probe.first 9:1-12:48 heading=最初の要件 body="本文の 1 行目。\n+\n本文の 2 行目は xref:design.adoc#probe.anchor[設計] を指す。""#,
            r#"ref ReferenceKind::Xref docs/specs/index.adoc 12:11-12:34 design.adoc#probe.anchor -> Some("docs/specs/design.adoc") #Some("probe.anchor")"#,
            r#"ref ReferenceKind::Image docs/specs/index.adoc 16:1-16:14 refund.flow.d2 -> Some("docs/specs/refund.flow.d2") #None"#,
            "tests 0",
        ]
    );
}

// owldex-test: plugin-host.block-macros
#[test]
fn 文書の木を決まった種類のブロックと平らにした文で渡す() {
    let root = common::temp_repo("probe");
    let lines = dump(&root);
    assert_eq!(
        section(&lines, "doc ", "find "),
        vec![
            r#"doc docs/specs/design.adoc title=Some("設計") attrs= source_lines=4"#,
            "  BlockKind::Section 3:1-4:4 id=probe.anchor title=節",
            r#"doc docs/specs/index.adoc title=Some("見本") attrs=description=説明,toc=left source_lines=36"#,
            "  BlockKind::Paragraph 5:1-5:25 content=前書きの *太字* と _強調_ と `コード`。",
            "  BlockKind::Section 7:1-12:48 title=要件",
            "    BlockKind::DescriptionList 9:1-12:48",
            "      BlockKind::DescriptionItem 9:1-12:48 term=最初の要件",
            "        BlockKind::Paragraph 10:1-10:9 content=本文の 1 行目。",
            "        BlockKind::Paragraph 12:1-12:48 content=本文の 2 行目は [設計](xref:docs/specs/design.adoc#probe.anchor) を指す。",
            "  BlockKind::Section 14:1-36:41 title=表示",
            "    BlockKind::Image 16:1-16:23 target=refund.flow.d2",
            // 登録した名前のマクロだけをブロックのマクロにし、ほかは段落のままにする。
            "    BlockKind::BlockMacro 18:1-18:25 macro=api-index target= @tag=a @2=b c",
            "    BlockKind::Paragraph 20:1-20:11 content=unknown::[]",
            "    BlockKind::Table 22:1-29:4 title=表の題 @cols=1,2",
            "      BlockKind::TableRow 25:2-25:7",
            "        BlockKind::TableCell 25:2-25:4 content=名前",
            "        BlockKind::TableCell 25:6-25:7 content=説明",
            "      BlockKind::TableRow 27:2-28:4",
            "        BlockKind::TableCell 27:2-27:2 content=a",
            "        BlockKind::TableCell 28:2-28:4 content=*b*",
            r#"    BlockKind::Listing 31:1-34:4 source="fn main() {}" @1=source @2=rust"#,
            "    BlockKind::UnorderedList 36:1-36:41",
            "      BlockKind::ListItem 36:1-36:41",
            "        BlockKind::Paragraph 36:3-36:41 content=項目 [リンク](https://example.com) footnote@2=注",
        ]
    );
    assert_eq!(
        &lines[lines.len() - 2..],
        [
            r#"find Some("docs/specs/design.adoc")"#.to_string(),
            "find missing true".to_string(),
        ]
    );
}

#[test]
fn git_が無視するファイルは読めず一覧にも出さない() {
    let root = common::temp_repo("probe");
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap()
            .status;
        assert!(status.success());
    };
    git(&["init", "-q"]);
    std::fs::write(root.join(".gitignore"), "docs/probe/note.txt\n").unwrap();
    let lines = dump(&root);
    assert!(lines.contains(
        &r#"list docs Ok(["docs/probe/bin.dat", "docs/specs/design.adoc", "docs/specs/index.adoc", "docs/specs/refund.flow.d2"])"#.to_string()
    ));
    assert!(lines.contains(
        &r#"read text Err(FileError { code: 1, name: "out-of-scope", message: "worktree の外か、git が無視している" })"#.to_string()
    ));
}

// owldex-test: conventions.code-reference
#[test]
fn コードのコメントをテストと実装に分けて一覧で渡し_テストのあるファイルを範囲に含める() {
    let root = common::temp_repo("probe");
    std::fs::create_dir_all(root.join("src")).unwrap();
    // 拾われる形の行をこのファイルに書かないよう、入力は 1 行の文字列にする。
    std::fs::write(
        root.join("src/lib.rs"),
        "// owldex-test: probe.first\n// owldex-impl: probe.first\nlet s = \"// owldex-test: probe.literal\";\n    # owldex-test: probe.second\n",
    )
    .unwrap();
    std::fs::write(root.join("src/impl.rs"), "// owldex-impl: probe.first\n").unwrap();
    let lines = dump(&root);
    assert_eq!(
        lines[0],
        "changed docs/probe/bin.dat docs/probe/note.txt docs/specs/design.adoc docs/specs/index.adoc docs/specs/refund.flow.d2 src/lib.rs"
    );
    assert_eq!(
        section(&lines, "tests ", "doc "),
        [
            "tests 2",
            "test src/lib.rs:1:17 probe.first",
            "test src/lib.rs:4:20 probe.second",
            "impl src/impl.rs:1:17 probe.first",
            "impl src/lib.rs:2:17 probe.first",
        ]
    );
}

/// このリポジトリの worktree の直下。
fn this_repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// owldex-test: conventions.code-reference
#[test]
fn このリポジトリのテストのコメントがすべてプラグインに渡る() {
    let repo = this_repo();
    // wasm と置き場は一時ディレクトリに置き、このリポジトリには書かない。
    let main = common::temp_repo("probe");
    std::fs::create_dir_all(main.join("plugins")).unwrap();
    std::fs::copy(common::probe_wasm(), main.join("plugins/probe.wasm")).unwrap();
    let host = PluginHost::load_declared(
        &main,
        &[Declaration {
            name: "probe".to_string(),
            source: Source::Path("plugins/probe.wasm".to_string()),
        }],
    )
    .unwrap();
    let passed: Vec<String> = run_probe(&host, &repo)
        .into_iter()
        .filter_map(|l| l.strip_prefix("test ").map(str::to_string))
        .collect();

    // 走査とは別に、git grep で `// owldex-test:` で始まる行を数える。
    // このリポジトリのコードは Rust なので、コメントはこの形だけで書いている。
    let out = std::process::Command::new("git")
        .args([
            "grep",
            "-n",
            "-I",
            "--untracked",
            "-e",
            "owldex-test:",
            "--",
            ":!docs",
        ])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(out.status.success());
    let expected: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, ':');
            let (path, line, text) = (parts.next()?, parts.next()?, parts.next()?);
            let id = text.trim_start().strip_prefix("// owldex-test: ")?;
            let col = text.len() - id.len() + 1;
            Some(format!("{path}:{line}:{col} {}", id.trim_end()))
        })
        .collect();
    assert!(expected.len() > 100, "{}", expected.len());
    let mut passed_sorted = passed.clone();
    passed_sorted.sort();
    let mut expected_sorted = expected;
    expected_sorted.sort();
    assert_eq!(passed_sorted, expected_sorted);
}
