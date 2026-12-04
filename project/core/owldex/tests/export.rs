//! `owldex export` を、実行ファイルを起動して確かめる。

mod common;

use common::{copy_fixture_outside_git as copy_fixture, owldex, stdout};

// owldex-test: plugin-host.export-destination
#[test]
fn export_はプラグインの書き出しを既定か指定した書き出し先に書く() {
    let root = copy_fixture("daemon", "export");
    std::fs::copy(common::probe_wasm(), root.join("probe.wasm")).unwrap();
    std::fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.probe]\npath = \"probe.wasm\"\n",
    )
    .unwrap();

    let out = owldex(&root, &["export", "probe"]);
    assert_eq!(stdout(&out), "wrote: .owldex/out/probe/list.txt\n");
    assert_eq!(
        std::fs::read_to_string(root.join(".owldex/out/probe/list.txt")).unwrap(),
        "docs/specs/a/index.adoc\ndocs/specs/b/index.adoc\ndocs/specs/index.adoc"
    );

    let out = owldex(
        &root.join("docs"),
        &["export", "probe", "count", "--out", "../dist"],
    );
    assert_eq!(stdout(&out), "wrote: dist/count.txt\n");
    assert_eq!(
        std::fs::read_to_string(root.join("dist/count.txt")).unwrap(),
        "3"
    );

    let out = owldex(&root, &["export", "probe", "pdf"]);
    assert_eq!(out.status.code(), Some(2));
}
