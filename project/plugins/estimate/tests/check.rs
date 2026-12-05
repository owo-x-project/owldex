//! `docs/estimates/` の内訳と正本のずれを検査する。

use std::collections::BTreeSet;

use owldex_plugin_estimate::rules::{RequirementAt, check};

const RATES: &str = r#"unit = "人日"

[factors]
requirement-only = 1.5
designed = 1.2
implemented = 1.0

[kinds.screen]
label = "画面"
design = 0.5
impl = 2.0
unit-test = 1.0
modify = 0.5
"#;

fn file(path: &str, text: &str) -> (String, Option<String>) {
    (path.to_string(), Some(text.to_string()))
}

fn at(id: &str, path: &str, line: u32) -> RequirementAt {
    RequirementAt {
        id: id.to_string(),
        path: path.to_string(),
        line,
        column: 1,
    }
}

fn tops() -> BTreeSet<String> {
    ["shop".to_string(), "ui".to_string()].into()
}

fn reqs() -> Vec<RequirementAt> {
    vec![
        at("shop.pay", "docs/specs/shop/requirements.adoc", 7),
        at("shop.list", "docs/specs/shop/requirements.adoc", 10),
        at("top", "docs/specs/requirements.adoc", 5),
    ]
}

/// 規則、パス、行、重さ（error なら true）。
fn summary(files: &[(String, Option<String>)]) -> Vec<(String, String, u32, bool)> {
    check(files, &reqs(), &tops())
        .into_iter()
        .map(|f| (f.rule.to_string(), f.path, f.line, f.error))
        .collect()
}

fn r(rule: &str, path: &str, line: u32, error: bool) -> (String, String, u32, bool) {
    (rule.to_string(), path.to_string(), line, error)
}

// owldex-test: plugins.estimate.check
#[test]
fn 内訳がそろっていれば問題はない() {
    let files = vec![
        file("docs/estimates/rates.toml", RATES),
        file(
            "docs/estimates/breakdowns/shop.toml",
            "[\"shop.pay\"]\nnote = \"画面 2 つ\"\nscreen = 2\n\n[\"shop.list\"]\nnote = \"なし\"\n",
        ),
        file(
            "docs/estimates/breakdowns/index.toml",
            "[top]\nnote = \"画面\"\nscreen = 1\n",
        ),
    ];
    assert_eq!(summary(&files), []);
}

// owldex-test: plugins.estimate.check
#[test]
fn 読めないファイルと形の違うファイルと名前の違うファイルを_invalid_file_にする() {
    let files = vec![
        file(
            "docs/estimates/rates.toml",
            "unit = \"人日\"\n[factors]\nrequirement-only = 1\ndesigned = 1.2\nimplemented = 1.0\n",
        ),
        file("docs/estimates/breakdowns/shop.toml", "[\"shop.pay\"\n"),
        file("docs/estimates/breakdowns/orders.toml", ""),
        file("docs/estimates/notes.md", "メモ"),
        ("docs/estimates/breakdowns/ui.toml".to_string(), None),
    ];
    let found = summary(&files);
    let invalid: Vec<&(String, String, u32, bool)> =
        found.iter().filter(|f| f.0 == "invalid-file").collect();
    let paths: Vec<&str> = invalid.iter().map(|f| f.1.as_str()).collect();
    assert_eq!(
        paths,
        [
            "docs/estimates/breakdowns/orders.toml",
            "docs/estimates/breakdowns/shop.toml",
            "docs/estimates/breakdowns/ui.toml",
            "docs/estimates/notes.md",
            "docs/estimates/rates.toml",
        ]
    );
    assert!(invalid.iter().all(|f| f.3));
    // 内訳の形が違えば、その要件の内訳はないものとして示す。
    assert!(found.contains(&r(
        "missing-breakdown",
        "docs/specs/shop/requirements.adoc",
        7,
        false
    )));

    // 工数の表がないのに内訳があれば示す。
    let files = vec![file(
        "docs/estimates/breakdowns/index.toml",
        "[top]\nnote = \"x\"\n",
    )];
    let found = check(&files, &reqs(), &tops());
    assert!(
        found
            .iter()
            .any(|f| f.rule == "invalid-file" && f.message.contains("rates.toml` がない"))
    );
}

// owldex-test: plugins.estimate.check
// owldex-test: plugins.estimate.kinds-only
#[test]
fn 表にない種類と_正本にないか置き場の違う要件の内訳と_内訳のない要件を示す() {
    let files = vec![
        file("docs/estimates/rates.toml", RATES),
        file(
            "docs/estimates/breakdowns/shop.toml",
            "[\"shop.pay\"]\nnote = \"画面と帳票\"\nscreen = 1\nreport = 2\n\n[\"shop.gone\"]\nnote = \"消えた\"\n\n[top]\nnote = \"置き場が違う\"\n",
        ),
    ];
    assert_eq!(
        summary(&files),
        [
            r(
                "unknown-kind",
                "docs/estimates/breakdowns/shop.toml",
                4,
                true
            ),
            r(
                "orphan-breakdown",
                "docs/estimates/breakdowns/shop.toml",
                6,
                true
            ),
            r(
                "orphan-breakdown",
                "docs/estimates/breakdowns/shop.toml",
                9,
                true
            ),
            // 置き場の違う内訳は、置き場の問題だけを示す。
            r(
                "missing-breakdown",
                "docs/specs/shop/requirements.adoc",
                10,
                false
            ),
        ]
    );
    let found = check(&files, &reqs(), &tops());
    let misplaced = found.iter().find(|f| f.line == 9).unwrap();
    assert!(
        misplaced
            .message
            .contains("docs/estimates/breakdowns/index.toml"),
        "{}",
        misplaced.message
    );
}

// owldex-test: plugins.estimate.check
// owldex-test: plugins.estimate.rates
#[test]
fn 実装ありの係数と_ai_の換算の比の形の誤りを_invalid_file_にする() {
    let head = "unit = \"人日\"\n[factors]\nrequirement-only = 1.5\ndesigned = 1.2\n";
    let kind =
        "[kinds.screen]\nlabel = \"画面\"\ndesign = 0\nimpl = 1\nunit-test = 0\nmodify = 0.5\n";
    for (rates, line) in [
        (format!("{head}{kind}"), 2),
        (format!("{head}implemented = 0\n{kind}"), 2),
        (
            format!("{head}implemented = 1.0\n{kind}ai-tokens = 10\n"),
            6,
        ),
        (
            format!("{head}implemented = 1.0\n{kind}ai-hours = -0.5\nai-tokens = 10\n"),
            6,
        ),
    ] {
        let files = vec![
            file("docs/estimates/rates.toml", &rates),
            file(
                "docs/estimates/breakdowns/index.toml",
                "[top]\nnote = \"画面\"\nscreen = 1\n",
            ),
        ];
        let found = summary(&files);
        assert!(
            found.contains(&r("invalid-file", "docs/estimates/rates.toml", line, true)),
            "{rates}\n{found:?}"
        );
    }
}
