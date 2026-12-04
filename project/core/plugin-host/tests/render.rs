//! プラグインの表示を、置く位置ごとに本体から呼べることを確かめる。

mod common;

use std::{path::Path, sync::Arc};

use owldex_model::{
    Workspace,
    code_refs::{CodeRefs, tracked_files},
};
use owldex_plugin_host::{Fragment, PlacedCall, PluginHost, RenderTarget};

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
    host.render(&root, files, ws, code, "probe", &target)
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
    assert_eq!(
        call(RenderTarget::BlockMacro(placed("api-index", ""))),
        Some(Fragment::Standard {
            name: "table".to_string(),
            data: r#"{"macro":"api-index","target":"","at":"19:1-19:30"}"#.to_string(),
        })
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
        call(RenderTarget::Page("overview".to_string())),
        Some(Fragment::Markup("<p>page overview</p>".to_string()))
    );
    assert_eq!(
        call(RenderTarget::AttachedFileView(
            "docs/specs/refund.flow.d2".to_string()
        )),
        Some(Fragment::Markup(
            "<p>file docs/specs/refund.flow.d2</p>".to_string()
        ))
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
