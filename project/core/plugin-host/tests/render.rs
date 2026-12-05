//! プラグインの表示を、置く位置ごとに本体から呼べることを確かめる。

mod common;

use std::{path::Path, sync::Arc};

use owldex_model::{
    Workspace,
    code_refs::{CodeRefs, tracked_files},
};
use owldex_plugin_host::{
    Fragment, Others, PlacedCall, PluginHost, RenderTarget,
    table::{Cell, Table},
};

fn args(
    root: &Path,
) -> (
    std::collections::BTreeSet<String>,
    Arc<Workspace>,
    Arc<CodeRefs>,
) {
    (
        tracked_files(root).unwrap(),
        Arc::new(Workspace::load(root).unwrap()),
        Arc::new(CodeRefs::scan(root).unwrap()),
    )
}

fn probe(root: &Path) -> PluginHost {
    common::load_with(root, &[("probe", &common::probe_wasm())]).unwrap()
}

fn call(target: RenderTarget) -> Option<Fragment> {
    let root = common::temp_repo("probe");
    let host = probe(&root);
    let (files, ws, code) = args(&root);
    host.render(&root, files, ws, code, Others::none(), "probe", &target)
        .unwrap()
}

fn placed(name: &str, target: &str) -> PlacedCall {
    PlacedCall {
        document: "docs/specs/index.adoc".to_string(),
        start: (19, 1),
        end: (19, 30),
        name: name.to_string(),
        target: target.to_string(),
        attributes: vec![("tag".to_string(), "a".to_string())],
    }
}

// owldex-test: ui.plugin-tiers
// owldex-test: ui.plugin-placement
#[test]
fn 置く位置を渡して表示を呼び_静的な断片と標準の部品と独自の部品を受け取る() {
    assert_eq!(
        call(RenderTarget::AttachedImage(placed(
            "",
            "docs/specs/refund.flow.d2"
        ))),
        Some(Fragment::Markup(
            "<svg data-probe=\"image docs/specs/refund.flow.d2 19:1-19:30 tag=a\"></svg>"
                .to_string()
        ))
    );
    let Some(Fragment::Table(table)) = call(RenderTarget::BlockMacro(placed("api-index", "")))
    else {
        panic!("表を返す");
    };
    assert_eq!(
        table.groups[0].rows[0].cells[0],
        Cell::Text("api-index  19:1-19:30".to_string())
    );
    assert_eq!(
        call(RenderTarget::BesideDocument(
            "docs/specs/design.adoc".to_string()
        )),
        Some(Fragment::Custom {
            name: "probe-view".to_string(),
            data: r#"{"beside":"docs/specs/design.adoc"}"#.to_string(),
        })
    );
    assert_eq!(
        call(RenderTarget::BesideDocument(
            "docs/specs/index.adoc".to_string()
        )),
        None
    );
    assert_eq!(
        call(RenderTarget::Page {
            name: "overview".to_string(),
            against: None,
        }),
        Some(Fragment::Markup("<p>page overview</p>".to_string()))
    );
    assert_eq!(
        call(RenderTarget::Page {
            name: "overview".to_string(),
            against: Some("main".to_string()),
        }),
        Some(Fragment::Markup(
            "<p>page overview against main</p>".to_string()
        ))
    );
    assert_eq!(
        call(RenderTarget::AttachedFileView(
            "docs/specs/refund.flow.d2".to_string()
        )),
        Some(Fragment::Diagram(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400\" height=\"200\" data-probe=\"file docs/specs/refund.flow.d2\"><rect width=\"400\" height=\"200\" fill=\"none\" stroke=\"currentColor\"/></svg>".to_string()
        ))
    );
}

fn sample(root: &Path, host: &PluginHost) -> Table {
    let (files, ws, code) = args(root);
    let target = RenderTarget::BlockMacro(placed("api-index", ""));
    match host
        .render(root, files, ws, code, Others::none(), "probe", &target)
        .unwrap()
    {
        Some(Fragment::Table(t)) => t,
        other => panic!("表を返す: {other:?}"),
    }
}

// owldex-test: ui.standard-table
#[test]
fn 表の列とまとまりと小計と合計と内訳とセルの種類を受け取る() {
    let root = common::temp_repo("probe");
    let host = probe(&root);
    let t = sample(&root, &host);
    assert_eq!(
        t.columns
            .iter()
            .map(|c| (c.heading.as_str(), c.numeric, c.decimals))
            .collect::<Vec<_>>(),
        [("名前", false, 0), ("量", true, 2), ("先", false, 0)]
    );
    assert_eq!(t.groups.len(), 2);
    assert_eq!(t.groups[1].name, "改修");
    assert_eq!(t.groups[0].rows.len() + t.groups[1].rows.len(), 12);
    assert_eq!(
        t.groups[0].subtotal,
        Some(vec![Cell::Text("小計".to_string()), Cell::Number(21.0)])
    );
    assert_eq!(t.totals.len(), 2);
    let detail = t.groups[0].rows[1].detail.as_ref().unwrap();
    assert_eq!(detail.columns[1].decimals, 1);
    assert_eq!(detail.rows[1][1], Cell::Number(1.5));
    assert_eq!(
        t.groups[0].rows[2].cells[2],
        Cell::Link {
            text: "設計 | 本".to_string(),
            href: "/specs/a/design.adoc".to_string()
        }
    );
}

// owldex-test: ui.standard-table
#[test]
fn host_の関数で表を_markdown_にし_前の文とまとまりの名前と小計と合計を並べ_内訳を入れない() {
    let root = common::temp_repo("probe");
    let host = probe(&root);
    let (files, ws, code) = args(&root);
    let md = host
        .run_command(
            &root,
            files,
            ws,
            code,
            Others::none(),
            "probe",
            "echo",
            r#"{"say":"table"}"#,
        )
        .unwrap()
        .unwrap();
    let expected = "\
前の文 1

前の文 2

| 名前 | 量 | 先 |
| --- | ---: | --- |
| **新規** |  |  |
| a1 | 1.00 |  |
| a2 | 2.00 |  |
| a3 | 3.00 | [設計 \\| 本](/specs/a/design.adoc) |
| a4 | 4.00 |  |
| a5 | 5.00 |  |
| a6 | 6.00 |  |
| 小計 | 21.00 |  |
| **改修** |  |  |
| b1 | 10.00 |  |
| b2 | 20.00 |  |
| b3 | 30.00 |  |
| b4 | 40.00 |  |
| b5 | 50.00 |  |
| b6 | 60.00 |  |
| 小計 | 210.00 |  |
| 新規の合計 | 21.00 |  |
| 合計 | 231.00 |  |
";
    assert_eq!(md, expected);
    assert_eq!(
        md,
        owldex_plugin_host::table::markdown(&sample(&root, &host))
            .replace("api-index  19:1-19:30", "a1")
    );
}

// owldex-test: ui.plugin-tiers
#[test]
fn 独自の部品の_js_を返させる() {
    let root = common::temp_repo("probe");
    let host = probe(&root);
    let assets = host.assets("probe").unwrap();
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].0, "view.js");
    assert!(String::from_utf8_lossy(&assets[0].1).contains("probe-view"));
}
