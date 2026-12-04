use owldex_plugin_decisions::beside::{Entry, entries, markup};

fn files() -> Vec<(String, String)> {
    vec![(
        "docs/decisions/ui.jsonl".to_string(),
        [
            r#"{"id": "a", "about": "ui/design.adoc", "rejected": "案 <A>", "reason": "理由 A"}"#,
            r#"{"id": "b", "about": "ui/requirements.adoc#ui.diff", "rejected": "案 B", "reason": "理由 B"}"#,
            r#"{"id": "c", "about": "ui/design.adoc#ui.x", "rejected": "案 C", "reason": "理由 C"}"#,
            "読めない行",
        ]
        .join("\n"),
    )]
}

// owldex-test: plugins.decisions.show-beside-specs
#[test]
fn about_の指す文書の記録だけを順に返す() {
    let found = entries(&files(), "docs/specs/ui/design.adoc");
    assert_eq!(
        found,
        vec![
            Entry {
                id: "a".into(),
                anchor: None,
                rejected: "案 <A>".into(),
                reason: "理由 A".into(),
            },
            Entry {
                id: "c".into(),
                anchor: Some("ui.x".into()),
                rejected: "案 C".into(),
                reason: "理由 C".into(),
            },
        ]
    );
    assert!(entries(&files(), "docs/specs/ui/index.adoc").is_empty());
}

// owldex-test: plugins.decisions.show-beside-specs
#[test]
fn 記録を_html_の断片にし_なければ何も返さない() {
    let html = markup(&entries(&files(), "docs/specs/ui/design.adoc")).unwrap();
    assert!(html.contains("<h3>案 &lt;A&gt;</h3>"), "{html}");
    assert!(html.contains("<code>ui.x</code>"), "{html}");
    assert_eq!(markup(&[]), None);
}
