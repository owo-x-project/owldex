//! 公式プラグイン `diagram` を、本体の検査と書き出しから使えることを確かめる。

mod common;

use common::{diagram_repo, owldex, stdout};

// owldex-test: plugins.diagram.errors
// owldex-test: plugins.diagram.suggest
// owldex-test: plugins.diagram.imports
#[test]
fn 描けない図を行と文字の数の桁で示し_足りない図を提案する() {
    let main = diagram_repo("diagram-check");
    let out = owldex(&main, &["check"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    // 「2」は、文字で数えると 21 桁目、UTF-8 のバイトで数えると 25 桁目。
    // ルートの architecture.adoc は context の図を指しているので、component だけを提案する。
    assert_eq!(
        stdout(&out),
        "docs/specs/a/bad.flow.d2:2:21: error[diagram/invalid-diagram]: expected \"opacity\" to be a number between 0.0 and 1.0\n\
         docs/specs/architecture.adoc:1:1: suggestion[diagram/missing-diagram]: 構成要素とその依存の関係を描く component の図を、`<名前>.component.d2` に書いて image:: で指す\n"
    );

    // docs/specs/ の外の取り込みが worktree の外を指せば、読めない誤りにする。
    std::fs::write(
        main.join("docs/specs/a/bad.flow.d2"),
        "...@../../../../outside.d2\n",
    )
    .unwrap();
    let text = stdout(&owldex(&main, &["check"]));
    assert!(
        text.starts_with(
            "docs/specs/a/bad.flow.d2:1:1: error[diagram/invalid-diagram]: failed to import"
        ),
        "{text}"
    );
    assert!(
        text.contains("worktree の外か、git が無視しているので読めない"),
        "{text}"
    );
}

// owldex-test: plugins.diagram.export
#[test]
fn d2_のファイルごとに_svg_を書き出し_描けない図があれば書き出さない() {
    let main = diagram_repo("diagram-export");
    let out = owldex(&main, &["export", "diagram"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("docs/specs/a/bad.flow.d2:2:21: expected \"opacity\""),
        "{err}"
    );
    assert!(!main.join(".owldex/out/diagram").exists());

    std::fs::remove_file(main.join("docs/specs/a/bad.flow.d2")).unwrap();
    let out = owldex(&main, &["export", "diagram"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        stdout(&out),
        "wrote: .owldex/out/diagram/a/order.flow.svg\nwrote: .owldex/out/diagram/system.context.svg\n"
    );
    let svg = std::fs::read_to_string(main.join(".owldex/out/diagram/system.context.svg")).unwrap();
    assert!(svg.starts_with("<?xml"), "{svg}");
    // docs/specs/ の外から取り込んだ人と、手元の画像を埋め込んだもの。
    assert!(svg.contains("開発者"));
    assert!(svg.contains("<image href=\"data:image/svg+xml;base64,"));
}

// owldex-test: plugins.diagram.imports
#[test]
fn docs_specs_の外の取り込んだファイルだけを書き換えても_常駐プロセスは検査を呼び直す() {
    let main = diagram_repo("diagram-reads");
    let (mut mcp, _) = common::Mcp::start(&main);
    let before = mcp.text("check", serde_json::json!({}));
    assert!(!before.contains("docs/shared/"), "{before}");

    // 取り込んだファイルは docs/specs/ の外なので見る範囲にかからないが、前回の検査で読んだので呼び直す。
    std::fs::write(main.join("docs/shared/people.d2"), "dev -> \n").unwrap();
    let mut after = String::new();
    let found = common::wait_until(10, || {
        after = mcp.text("check", serde_json::json!({}));
        after.contains("docs/shared/people.d2:1:1: error[diagram/invalid-diagram]: connection missing destination（docs/specs/system.context.d2 が取り込む）")
    });
    assert!(found, "{after}");

    std::fs::write(main.join("docs/shared/people.d2"), "dev: 開発者\n").unwrap();
    let found = common::wait_until(10, || {
        after = mcp.text("check", serde_json::json!({}));
        !after.contains("docs/shared/")
    });
    assert!(found, "{after}");
    mcp.close();
}
