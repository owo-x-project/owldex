use owldex_plugin_plan::rules::{self, Finding, Specs};
use std::collections::{BTreeMap, BTreeSet};

const FULL: &str =
    "# x\n\n## 開始時の指示\n\n## 目的と前提\n\n## 作業\n\n## 受け持つ置き場\n\n## 完了条件\n";
const DISCUSSION: &str = "# x\n\n## 開始時の指示\n\n## 目的と前提\n\n## 完了条件\n";

fn files(items: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
    items
        .iter()
        .map(|(p, t)| (format!("docs/plans/{p}"), Some(t.to_string())))
        .collect()
}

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

fn check(files: &[(String, Option<String>)]) -> Vec<Finding> {
    rules::check(files, &FakeSpecs::default())
}

fn rules(found: &[Finding]) -> Vec<(String, &'static str)> {
    found.iter().map(|f| (f.path.clone(), f.rule)).collect()
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.layout
#[test]
fn 規約どおりの作業計画には問題がない() {
    let found = check(&files(&[
        ("main/phase-01-auto-a.md", FULL),
        ("main/phase-02a-discussion-b.md", DISCUSSION),
        ("main/phase-03-review-c--after-side-01.md", FULL),
        ("side/phase-01-auto-d--after-main-01.md", FULL),
    ]));
    assert_eq!(found, vec![]);
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.layout
#[test]
fn ファイル名の形が違うものを示す() {
    let found = check(&files(&[
        ("phase-01-auto-a.md", FULL),
        ("main/phase-01-fix-a.md", FULL),
        ("main/phase-x-auto-a.md", FULL),
        ("main/phase-02-auto-Big.md", FULL),
        ("main/notes.md", FULL),
        ("main/phase-03-auto-a.txt", FULL),
        ("Main/phase-01-auto-a.md", FULL),
        ("main/sub/phase-01-auto-a.md", FULL),
        ("main/phase-04-auto-a--after-x.md", FULL),
    ]));
    let file_name: Vec<_> = found
        .iter()
        .filter(|f| f.rule == "file-name")
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(
        file_name,
        vec![
            "docs/plans/Main/phase-01-auto-a.md",
            "docs/plans/main/notes.md",
            "docs/plans/main/phase-01-fix-a.md",
            "docs/plans/main/phase-02-auto-Big.md",
            "docs/plans/main/phase-03-auto-a.txt",
            "docs/plans/main/phase-04-auto-a--after-x.md",
            "docs/plans/main/phase-x-auto-a.md",
            "docs/plans/main/sub/phase-01-auto-a.md",
            "docs/plans/phase-01-auto-a.md",
        ]
    );
}

// owldex-test: plugins.plan.check
#[test]
fn 番号が重なるフェーズを示す() {
    let found = check(&files(&[
        ("main/phase-01-auto-a.md", FULL),
        ("main/phase-01-auto-b.md", FULL),
    ]));
    assert_eq!(
        rules(&found),
        vec![(
            "docs/plans/main/phase-01-auto-b.md".to_string(),
            "duplicate-number"
        )]
    );
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.layout
#[test]
fn after_の指す先がないものと同じ担当を指すものを示す() {
    let found = check(&files(&[
        ("main/phase-01-auto-a--after-side-09.md", FULL),
        ("main/phase-02-auto-b--after-main-01.md", FULL),
        ("side/phase-02-auto-c.md", FULL),
    ]));
    assert_eq!(
        rules(&found),
        vec![
            (
                "docs/plans/main/phase-01-auto-a--after-side-09.md".to_string(),
                "after-target"
            ),
            (
                "docs/plans/main/phase-02-auto-b--after-main-01.md".to_string(),
                "after-same-assignee"
            ),
        ]
    );
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.derived-status
#[test]
fn 同じ担当の順と_after_を合わせた循環を示す() {
    // main-02 は side-02 を待ち、side-02 の後の side-03 は main-01 を待つだけなので循環しない。
    let ok = check(&files(&[
        ("main/phase-01-auto-a.md", FULL),
        ("main/phase-02-auto-b--after-side-02.md", FULL),
        ("side/phase-02-auto-c.md", FULL),
        ("side/phase-03-auto-d--after-main-01.md", FULL),
    ]));
    assert_eq!(ok, vec![]);

    // main-02 → side-02 → side-01 → main-03 → main-02 と回る。
    let found = check(&files(&[
        ("main/phase-01-auto-a.md", FULL),
        ("main/phase-02-auto-b--after-side-02.md", FULL),
        ("main/phase-03-auto-c.md", FULL),
        ("side/phase-01-auto-d--after-main-03.md", FULL),
        ("side/phase-02-auto-e.md", FULL),
    ]));
    assert_eq!(
        rules(&found),
        vec![
            (
                "docs/plans/main/phase-02-auto-b--after-side-02.md".to_string(),
                "after-cycle"
            ),
            (
                "docs/plans/main/phase-03-auto-c.md".to_string(),
                "after-cycle"
            ),
            (
                "docs/plans/side/phase-01-auto-d--after-main-03.md".to_string(),
                "after-cycle"
            ),
            (
                "docs/plans/side/phase-02-auto-e.md".to_string(),
                "after-cycle"
            ),
        ]
    );
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.layout
#[test]
fn main_以外の担当の_01_の分かれ目の書き漏れを示す() {
    let found = check(&files(&[
        ("main/phase-03-auto-a.md", FULL),
        ("side/phase-01-auto-b.md", FULL),
        ("web/phase-01a-auto-c.md", FULL),
    ]));
    assert_eq!(
        rules(&found),
        vec![(
            "docs/plans/side/phase-01-auto-b.md".to_string(),
            "branch-point"
        )]
    );

    // main がすべて閉じていれば、分かれ目はない。
    assert_eq!(check(&files(&[("side/phase-01-auto-b.md", FULL)])), vec![]);
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.layout
#[test]
fn 分かれ目が閉じても担当が進んでも_main_が続く間に問題を示さない() {
    // main-03 から分かれ、main-05 で合流する。
    let mut plan = vec![
        ("main/phase-03-auto-a.md", FULL),
        ("main/phase-04-auto-b.md", FULL),
        ("main/phase-05-auto-c--after-side-02.md", FULL),
        ("side/phase-01-auto-d--after-main-03.md", FULL),
        ("side/phase-02-auto-e.md", FULL),
    ];
    assert_eq!(check(&files(&plan)), vec![]);

    // 分かれ目の main-03 を閉じても、side-01 の `--after-` は残してよい。
    plan.remove(0);
    assert_eq!(check(&files(&plan)), vec![]);

    // side-01 を閉じると、side-02 は分かれ目を書かなくてよい。
    plan.retain(|(p, _)| !p.starts_with("side/phase-01"));
    assert_eq!(check(&files(&plan)), vec![]);

    // 01 のほかの `--after-` の先がなければ、今のとおり示す。
    let found = check(&files(&[
        ("main/phase-04-auto-b.md", FULL),
        ("side/phase-02-auto-e--after-main-03.md", FULL),
    ]));
    assert_eq!(
        rules(&found),
        vec![(
            "docs/plans/side/phase-02-auto-e--after-main-03.md".to_string(),
            "after-target"
        )]
    );
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.sections
#[test]
fn 種類ごとに必須の見出しが欠けたものを示す() {
    let found = check(&files(&[
        ("main/phase-01-auto-a.md", DISCUSSION),
        (
            "main/phase-02-discussion-b.md",
            "# x\n\n## 目的と前提\n\n```\n## 開始時の指示\n```\n\n## 完了条件\n",
        ),
    ]));
    let messages: Vec<_> = found
        .iter()
        .map(|f| (f.path.as_str(), f.rule, f.message.as_str()))
        .collect();
    assert_eq!(
        messages,
        vec![
            (
                "docs/plans/main/phase-01-auto-a.md",
                "missing-heading",
                "見出し `## 作業` がない"
            ),
            (
                "docs/plans/main/phase-01-auto-a.md",
                "missing-heading",
                "見出し `## 受け持つ置き場` がない"
            ),
            (
                "docs/plans/main/phase-02-discussion-b.md",
                "missing-heading",
                "見出し `## 開始時の指示` がない"
            ),
        ]
    );
}

// owldex-test: plugins.plan.check
// owldex-test: plugins.plan.no-carryover
#[test]
fn 持ち越しを溜める節を位置付きで示す() {
    let text = format!("{FULL}\n## 持ち越し\n\n### 残課題の一覧\n");
    let found = check(&files(&[("main/phase-01-auto-a.md", &text)]));
    let at: Vec<_> = found.iter().map(|f| (f.rule, f.line)).collect();
    assert_eq!(
        at,
        vec![("carryover-section", 13), ("carryover-section", 15)]
    );
}

// owldex-test: plugins.plan.check
#[test]
fn 正本の中を指すリンクの先の文書と_id_がないものを位置付きで示す() {
    let specs = FakeSpecs::default()
        .with("docs/specs/check/index.adoc", &["check.move"])
        .with("docs/specs/index.adoc", &[]);
    let text = format!(
        "{FULL}\n\
         [検査](../../specs/check/index.adoc#check.move) と [正本](../../specs/index.adoc)\n\
         [ない文書](../../specs/nothing.adoc) と [ない ID](../../specs/check/index.adoc#check.gone)\n\
         ```text\n[コードのブロック](../../specs/nothing.adoc)\n```\n\
         `[コードのスパン](../../specs/nothing.adoc)` と [外](https://example.com/specs/x.adoc)\n\
         [ほかの計画](phase-02-auto-b.md) と [作業計画の外](../../../README.md)\n\
         [def]: ../../specs/gone/index.adoc\n"
    );
    let found = rules::check(&files(&[("main/phase-01-auto-a.md", &text)]), &specs);
    let at: Vec<_> = found
        .iter()
        .map(|f| (f.rule, f.line, f.column, f.message.as_str()))
        .collect();
    assert_eq!(
        at,
        vec![
            (
                "spec-link",
                14,
                8,
                "リンクの先の文書 `docs/specs/nothing.adoc` がない"
            ),
            (
                "spec-link",
                14,
                44,
                "ID `check.gone` が `docs/specs/check/index.adoc` にない"
            ),
            (
                "spec-link",
                20,
                8,
                "リンクの先の文書 `docs/specs/gone/index.adoc` がない"
            ),
        ]
    );
}

// owldex-test: plugins.plan.check
#[test]
fn ファイル名の形が違う作業計画でもリンクを確かめる() {
    let found = check(&files(&[("main/notes.md", "[x](../../specs/a.adoc)\n")]));
    assert_eq!(
        rules(&found),
        vec![
            ("docs/plans/main/notes.md".to_string(), "file-name"),
            ("docs/plans/main/notes.md".to_string(), "spec-link"),
        ]
    );
}
