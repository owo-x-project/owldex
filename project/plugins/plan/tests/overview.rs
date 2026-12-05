//! 作業計画の早見表を、ファイル名から計算する。

use owldex_plugin_plan::overview::{Entry, entries, status};

fn file(path: &str, text: Option<&str>) -> (String, Option<String>) {
    (path.to_string(), text.map(str::to_string))
}

// owldex-test: plugins.plan.derived-status
#[test]
fn 担当ごとにファイル名の順で並べ_番号と_after_から状態と待つものを計算する() {
    let files = vec![
        file(
            "docs/plans/main/phase-02-auto-b.md",
            Some("# 二つ目\n\n本文\n"),
        ),
        file(
            "docs/plans/main/phase-01-discussion-a.md",
            Some("# 一つ目\n"),
        ),
        file("docs/plans/main/phase-01a-review-c.md", None),
        file(
            "docs/plans/sub/phase-01-auto-x--after-main-02.md",
            Some("本文だけ\n"),
        ),
        file(
            "docs/plans/sub/phase-02-auto-y--after-main-09.md",
            Some("# y\n"),
        ),
        file("docs/plans/main/Bad.md", Some("# 形が違う\n")),
        file("docs/plans/README.md", Some("# 担当の外\n")),
    ];
    let all = entries(&files);
    let e = |assignee: &str, number: &str, kind: &str, title: &str, waits: &[&str]| Entry {
        assignee: assignee.to_string(),
        number: number.to_string(),
        kind: kind.to_string(),
        title: title.to_string(),
        waits: waits.iter().map(|w| w.to_string()).collect(),
    };
    assert_eq!(
        all["main"],
        [
            e("main", "01", "discussion", "一つ目", &[]),
            e("main", "01a", "review", "c", &["01"]),
            e("main", "02", "auto", "二つ目", &["01a"]),
        ]
    );
    // ほかの担当の待ちは `<担当>-<番号>` で示し、もうないフェーズは待たない。
    assert_eq!(
        all["sub"],
        [
            e("sub", "01", "auto", "x", &["main-02"]),
            e("sub", "02", "auto", "y", &["01"]),
        ]
    );
    assert_eq!(all.len(), 2);
    assert_eq!(status(&all["main"][0]), "着手できる");
    assert_eq!(status(&all["main"][1]), "待ち");
}
