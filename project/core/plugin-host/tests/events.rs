//! events の WASM とホストの接続を確かめる

mod common;

use owldex_model::{
    Workspace,
    code_refs::{CodeRefs, tracked_files},
};
use owldex_plugin_host::Others;
use std::sync::Arc;

// owldex-test: plugins.events.messaging
// owldex-test: plugins.events.internal
// owldex-test: plugins.events.scope
// owldex-test: plugins.events.output
#[test]
fn events_without_other_plugins() {
    let root = common::temp_repo("probe");
    for node in ["platform", "platform/deep", "platform-tools"] {
        let directory = root.join("docs/specs").join(node);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("index.adoc"),
            "= Events\n\nimage::test.events.yaml[Events]\n",
        )
        .unwrap();
        std::fs::write(
            directory.join("test.events.yaml"),
            format!(
                "version: 1\nevents:\n  - name: {}\n    summary: Changed\n    emitter: Source\n    listeners: [Receiver]\n    trigger: Change\n    payload: {{type: object}}\n    delivery: synchronous\n",
                node.replace('/', "-")
            ),
        )
        .unwrap();
    }
    let host = common::load_with(&root, &[("events", &common::events_wasm())]).unwrap();
    let files = tracked_files(&root).unwrap();
    let ws = Arc::new(Workspace::load(&root).unwrap());
    let code = Arc::new(CodeRefs::scan(&root).unwrap());
    let out = host
        .run_command(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            Others::none(),
            "events",
            "list",
            r#"{"target":"docs/specs/platform"}"#,
        )
        .unwrap()
        .unwrap();
    assert!(out.contains("platform-deep"), "{out}");
    assert!(!out.contains("platform-tools"), "{out}");
    let out = host
        .export(
            &root,
            files,
            ws,
            code,
            Others::none(),
            "events-yaml",
            Some("docs/specs/platform"),
            None,
        )
        .unwrap();
    assert_eq!(out.len(), 2);
    assert!(
        out.iter()
            .all(|(p, _)| p.starts_with("docs/specs/platform/"))
    );
}
