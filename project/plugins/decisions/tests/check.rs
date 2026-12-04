use owldex_plugin_decisions::rules::{Specs, check};
use std::collections::{BTreeMap, BTreeSet};

/// 正本の文書と、文書ごとの ID。
#[derive(Default)]
struct FakeSpecs(BTreeMap<String, BTreeSet<String>>);

impl FakeSpecs {
    fn with(mut self, path: &str, ids: &[&str]) -> Self {
        self.0.insert(
            path.to_string(),
            ids.iter().map(|id| id.to_string()).collect(),
        );
        self
    }
}

impl Specs for FakeSpecs {
    fn has_document(&self, path: &str) -> bool {
        self.0.contains_key(path)
    }

    fn has_id(&self, path: &str, id: &str) -> bool {
        self.0.get(path).is_some_and(|ids| ids.contains(id))
    }
}

fn specs() -> FakeSpecs {
    FakeSpecs::default()
        .with("docs/specs/index.adoc", &[])
        .with("docs/specs/search/design.adoc", &[])
        .with("docs/specs/check/index.adoc", &["check.move"])
}

fn line(about: &str) -> String {
    format!(r#"{{"id": "x", "about": "{about}", "rejected": "r", "reason": "y"}}"#)
}

// owldex-test: plugins.decisions.check
// owldex-test: plugins.decisions.jsonl
#[test]
fn 正本の文書と_id_を指す記録には問題がない() {
    let text = [
        line("index.adoc"),
        line("search/design.adoc"),
        line("check/index.adoc#check.move"),
        String::new(),
    ]
    .join("\n");
    let found = check(
        &[("docs/decisions/check.jsonl".to_string(), text)],
        &specs(),
    );
    assert_eq!(found, vec![]);
}

// owldex-test: plugins.decisions.check
#[test]
fn about_の指す文書と_id_がないものを位置付きで示す() {
    let text = [
        line("check/index.adoc#check.move"),
        line("nothing.adoc"),
        line("check/index.adoc#check.gone"),
        line("../README.md"),
        line("check/index.adoc#"),
        r#"{"id": "x", "rejected": "r", "reason": "y"}"#.to_string(),
        "{".to_string(),
    ]
    .join("\n");
    let found = check(
        &[("docs/decisions/check.jsonl".to_string(), text)],
        &specs(),
    );
    let at: Vec<_> = found
        .iter()
        .map(|f| (f.rule, f.line, f.column, f.message.as_str()))
        .collect();
    assert_eq!(
        at,
        vec![
            (
                "about-target",
                2,
                22,
                "`about` の指す文書 `docs/specs/nothing.adoc` がない"
            ),
            (
                "about-target",
                3,
                22,
                "ID `check.gone` が `docs/specs/check/index.adoc` にない"
            ),
            (
                "about-target",
                4,
                22,
                "`about` の `../README.md` は、`docs/specs/` からの相対パスで文書を指す"
            ),
            (
                "about-target",
                5,
                22,
                "`about` の `check/index.adoc#` の `#` の後ろに ID がない"
            ),
            ("about-target", 6, 1, "`about` を文字列で書いていない"),
            (
                "about-target",
                7,
                1,
                "行を JSON として読めず、`about` を確かめられない"
            ),
        ]
    );
}

// owldex-test: plugins.decisions.check
#[test]
fn jsonl_のほかのファイルは見ない() {
    let found = check(
        &[("docs/decisions/notes.md".to_string(), "{".to_string())],
        &specs(),
    );
    assert_eq!(found, vec![]);
}
