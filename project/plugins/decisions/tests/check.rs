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

fn line(id: &str, about: &str) -> String {
    format!(r#"{{"id": "{id}", "about": "{about}", "rejected": "r", "reason": "y"}}"#)
}

// owldex-test: plugins.decisions.check
// owldex-test: plugins.decisions.jsonl
#[test]
fn 正本の文書と_id_を指す記録には問題がない() {
    let text = [
        line("a", "index.adoc"),
        line("b", "search/design.adoc"),
        line("c", "check/index.adoc#check.move"),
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
        line("d", "check/index.adoc#check.move"),
        line("e", "nothing.adoc"),
        line("f", "check/index.adoc#check.gone"),
        line("g", "../README.md"),
        line("h", "check/index.adoc#"),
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

// owldex-test: plugins.decisions.check
// owldex-test: plugins.decisions.jsonl
#[test]
fn ほかのファイルにもある_id_を後から出た方の位置で示す() {
    let found = check(
        &[
            (
                "docs/decisions/index.jsonl".to_string(),
                [line("same", "index.adoc"), line("other", "index.adoc")].join("\n"),
            ),
            (
                "docs/decisions/check.jsonl".to_string(),
                line("same", "check/index.adoc#check.move"),
            ),
        ],
        &specs(),
    );
    let at: Vec<_> = found
        .iter()
        .map(|f| {
            (
                f.path.as_str(),
                f.rule,
                f.line,
                f.column,
                f.message.as_str(),
            )
        })
        .collect();
    assert_eq!(
        at,
        vec![(
            "docs/decisions/index.jsonl",
            "duplicate-id",
            1,
            8,
            "id `same` は `docs/decisions/check.jsonl` の 1 行目にもある"
        )]
    );
}

// owldex-test: plugins.decisions.sources
// owldex-test: plugins.decisions.check
#[test]
fn sources_は書かなくてよく_書くなら題と_url_だけにする() {
    let record = |id: &str, sources: &str| {
        format!(
            r#"{{"id": "{id}", "about": "index.adoc", "rejected": "r", "reason": "y", "sources": {sources}}}"#
        )
    };
    let text = [
        line("none", "index.adoc"),
        record("ok", r#"[{"title": "t", "url": "https://e.com"}]"#),
        record("empty", "[]"),
        record("text", r#""https://e.com""#),
        record("no-title", r#"[{"url": "https://e.com"}]"#),
        record(
            "extra",
            r#"[{"title": "t", "url": "https://e.com", "date": "x"}]"#,
        ),
        record("scheme", r#"[{"title": "t", "url": "docs/a.md"}]"#),
    ]
    .join("\n");
    let found = check(
        &[("docs/decisions/index.jsonl".to_string(), text)],
        &specs(),
    );
    let at: Vec<_> = found.iter().map(|f| (f.rule, f.line)).collect();
    assert_eq!(
        at,
        [3, 4, 5, 6, 7].map(|line| ("source-form", line)).to_vec()
    );
}
