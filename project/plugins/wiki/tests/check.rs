use owldex_plugin_wiki::rules::{check, date_of, entries, header};

fn file(path: &str, source: &str) -> (String, String) {
    (path.to_string(), source.to_string())
}

const GOOD: &str = "= アクセスキーを入れ替える\n:description: キーを止めずに入れ替える\n:toc: left\n:wiki-type: task\n:wiki-verified: 2026-12-21 human\n:wiki-stale-after: 2027-06-30\n\n== 手順\n";

fn rules_of(files: &[(String, String)]) -> Vec<(String, &'static str, u32)> {
    check(files)
        .into_iter()
        .map(|f| (f.path, f.rule, f.line))
        .collect()
}

// owldex-test: plugins.wiki.check
#[test]
fn 決めた形の文書には問題がない() {
    let files = [file("docs/wiki/aws/rotate-access-key.adoc", GOOD)];
    assert_eq!(rules_of(&files), vec![]);
}

// owldex-test: plugins.wiki.layout
// owldex-test: plugins.wiki.check
#[test]
fn 名前と深さを確かめる() {
    let files = [
        file("docs/wiki/AWS/key.adoc", GOOD),
        file("docs/wiki/a/b/c/deep.adoc", GOOD),
        file("docs/wiki/aws/Image_1.png", ""),
        file("docs/wiki/ok/flow.flow.d2", ""),
    ];
    assert_eq!(
        rules_of(&files),
        vec![
            ("docs/wiki/AWS/key.adoc".to_string(), "file-name", 1),
            ("docs/wiki/a/b/c/deep.adoc".to_string(), "depth", 1),
        ]
    );
}

// owldex-test: plugins.wiki.header
// owldex-test: plugins.wiki.check
#[test]
fn 文書の頭の属性を確かめる() {
    let missing = "= 題\n:toc: left\n";
    let bad = "= 題\n:description: 説明\n:wiki-type: howto\n:wiki-verified: 2026-12-21\n:wiki-stale-after: 2027/06/30\n";
    let files = [
        file("docs/wiki/missing.adoc", missing),
        file("docs/wiki/bad.adoc", bad),
    ];
    assert_eq!(
        rules_of(&files),
        vec![
            ("docs/wiki/missing.adoc".to_string(), "missing-attribute", 1),
            ("docs/wiki/missing.adoc".to_string(), "missing-attribute", 1),
            ("docs/wiki/bad.adoc".to_string(), "attribute-value", 3),
            ("docs/wiki/bad.adoc".to_string(), "attribute-value", 4),
            ("docs/wiki/bad.adoc".to_string(), "attribute-value", 5),
        ]
    );
}

// owldex-test: plugins.wiki.check
#[test]
fn 置き換えた先があるかを確かめる() {
    let old =
        |to: &str| format!("{GOOD}:wiki-superseded-by: {to}\n").replacen("\n\n== 手順", "", 1);
    let files = [
        file("docs/wiki/aws/old.adoc", &old("new.adoc")),
        file("docs/wiki/aws/gone.adoc", &old("../nothing.adoc")),
        file("docs/wiki/aws/new.adoc", GOOD),
    ];
    assert_eq!(
        rules_of(&files),
        vec![("docs/wiki/aws/gone.adoc".to_string(), "superseded-by", 7)]
    );
}

// owldex-test: plugins.wiki.no-requirements
// owldex-test: plugins.wiki.check
#[test]
fn 要件の形の項目を示す() {
    let src = format!(
        "{GOOD}\n[[wiki.rule]]決まり::\n本文。\n\n----\n[[in.code]]例::\n----\n\n[[anchor]]\n用語:: 定義\n"
    );
    let files = [file("docs/wiki/a.adoc", &src)];
    assert_eq!(
        rules_of(&files),
        vec![("docs/wiki/a.adoc".to_string(), "requirement-form", 10)]
    );
}

// owldex-test: plugins.wiki.ls
#[test]
fn 一覧に状態を付ける() {
    let stale = GOOD.replace("2027-06-30", "2026-01-01");
    let replaced = GOOD.replacen(
        "\n\n== 手順",
        "\n:wiki-superseded-by: ../a.adoc\n\n== 手順",
        1,
    );
    let files = [
        file("docs/wiki/a.adoc", GOOD),
        file("docs/wiki/aws/b.adoc", &stale),
        file("docs/wiki/aws/c.adoc", &replaced),
        file("docs/wiki/aws/d.png", ""),
    ];
    let list = entries(&files);
    let summary: Vec<(&str, &str, &str, &str)> = list
        .iter()
        .map(|e| {
            (
                e.rel.as_str(),
                e.topic(),
                e.verified.as_str(),
                e.status("2026-12-21"),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("a.adoc", "", "2026-12-21", ""),
            ("aws/b.adoc", "aws", "2026-12-21", "古い"),
            ("aws/c.adoc", "aws", "2026-12-21", "置き換え済み"),
        ]
    );
    assert_eq!(list[0].title, "アクセスキーを入れ替える");
    assert_eq!(list[0].kind, "task");
    assert_eq!(list[0].verified_by, "human");
}

#[test]
fn 頭は最初の空行までを読む() {
    let h = header("// コメント\n= 題\n:a: 1\n\n:b: 2\n");
    assert_eq!(h.title.as_deref(), Some("題"));
    assert_eq!(h.get("a"), Some("1"));
    assert_eq!(h.get("b"), None);
}

#[test]
fn 日付を暦に直す() {
    assert_eq!(date_of(0), "1970-01-01");
    assert_eq!(date_of(1_798_243_200), "2026-12-26");
    assert_eq!(date_of(951_782_400), "2000-02-29");
}
