//! 検査の「出し方」の節の要件を、実行ファイルを起動して確かめる。

mod common;

use std::{
    path::Path,
    time::{Duration, Instant},
};

use common::{fixture, owldex, stdout};

// owldex-test: check.output-format
#[test]
fn 問題がなければ何も出さずに成功する() {
    let out = owldex(&fixture("clean"), &["check"]);
    assert_eq!(stdout(&out), "");
    assert_eq!(out.status.code(), Some(0));
}

// owldex-test: check.output-format
#[test]
fn 見つけた問題をファイルの位置付きの_1_行で出し失敗する() {
    let out = owldex(&fixture("broken"), &["check"]);
    assert_eq!(
        stdout(&out),
        "docs/specs/requirements.adoc:6:9: error[broken-reference]: 参照の先 `gone.adoc` がない\n"
    );
    assert_eq!(out.status.code(), Some(1));
}

// owldex-test: check.output-format
#[test]
fn 下のディレクトリから動かしても_docs_を見つける() {
    let out = owldex(&fixture("broken").join("docs/specs"), &["check"]);
    assert!(stdout(&out).starts_with("docs/specs/requirements.adoc:6:9: "));
}

// owldex-test: check.output-format
#[test]
fn json_を付けると_json_で出す() {
    let out = owldex(&fixture("broken"), &["check", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "findings": [{
                "path": "docs/specs/requirements.adoc",
                "line": 6,
                "column": 9,
                "severity": "error",
                "rule": "broken-reference",
                "message": "参照の先 `gone.adoc` がない",
            }],
            "fixed": [],
        })
    );
    assert_eq!(out.status.code(), Some(1));
}

// owldex-test: check.speed
#[test]
fn 千個のファイルを常駐プロセスなしで検査できる() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-speed");
    let _ = std::fs::remove_dir_all(&root);
    let specs = root.join("docs/specs");
    let header = |t: &str| format!("= {t}\n:description: 説明\n:toc: left\n\n");
    let mut root_index = header("例") + "== ノード\n\n";
    // 250 個のノードに、4 種類のファイルを 1 つずつ置く。
    for i in 0..250 {
        let name = format!("node-{i:03}");
        let dir = specs.join(&name);
        std::fs::create_dir_all(&dir).unwrap();
        root_index += &format!("* xref:{name}/index.adoc[ノード {i}]\n");
        let p = format!("node-{i:03}");
        std::fs::write(
            dir.join("index.adoc"),
            header(&format!("ノード {i}"))
                + "範囲。\n\n== 文書\n\n* xref:requirements.adoc[要件]\n* xref:architecture.adoc[構成]\n* xref:design.adoc[設計]\n",
        )
        .unwrap();
        let mut req = header("要件");
        for j in 0..10 {
            req += &format!(
                "[[{p}.r{j}]]要件 {j}::\n本文。関連: xref:design.adoc#_設計の{j}[設計]。\n\n"
            );
        }
        std::fs::write(dir.join("requirements.adoc"), req).unwrap();
        std::fs::write(
            dir.join("architecture.adoc"),
            header("構成") + "== 構成\n\n本文。\n",
        )
        .unwrap();
        let mut design = header("設計");
        for j in 0..10 {
            design +=
                &format!("== 設計の{j}\n\nxref:requirements.adoc#{p}.r{j}[要件] を満たす。\n\n");
        }
        std::fs::write(dir.join("design.adoc"), design).unwrap();
    }
    std::fs::write(specs.join("index.adoc"), root_index).unwrap();

    let start = Instant::now();
    let out = owldex(&root, &["check"]);
    let elapsed = start.elapsed();
    assert_eq!(stdout(&out), "");
    assert_eq!(out.status.code(), Some(0));
    // 最適化していないビルドでは時間を確かめない。目標の 1 秒は `--release` で確かめる。
    if !cfg!(debug_assertions) {
        assert!(elapsed < Duration::from_secs(1), "{elapsed:?} かかった");
    }
}

// owldex-test: check.output-format
#[test]
fn docs_specs_を持つディレクトリを根にする() {
    let out = owldex(&fixture("nested").join("sub/docs"), &["check"]);
    assert_eq!(
        stdout(&out),
        "docs/specs/index.adoc:5:4: error[broken-reference]: 参照の先 `gone.adoc` がない\n"
    );
}
