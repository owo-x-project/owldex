//! 工数の表と内訳を読み、要件ごとの工数を計算する。

use std::collections::{BTreeMap, BTreeSet};

use owldex_plugin_estimate::{
    breakdown,
    calc::{self, Change, Requirement, Side, Xref, ceil0, ceil1},
    rates::{self, Stage, default_phases},
};

const RATES: &str = r#"
unit = "人日"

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

[kinds.api]
label = "API"
design = 0.3
impl = 1.0
unit-test = 0.5
modify = 0.4
"#;

fn req(id: &str, path: &str, body: &str) -> Requirement {
    Requirement {
        id: id.to_string(),
        heading: format!("{id} の見出し"),
        body: body.to_string(),
        path: path.to_string(),
    }
}

fn counts(pairs: &[(&str, u64)]) -> BTreeMap<String, u64> {
    pairs.iter().map(|(k, n)| (k.to_string(), *n)).collect()
}

fn close(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len(), "{a:?} と {b:?}");
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() < 1e-9, "{a:?} と {b:?}");
    }
}

// owldex-test: plugins.estimate.rates
#[test]
fn 工数の表を読み_工程を書かなければ設計と実装と単体テストにする() {
    let r = rates::parse(RATES).unwrap();
    assert_eq!(r.unit, "人日");
    assert_eq!(r.phases, default_phases());
    assert_eq!(
        r.phases
            .iter()
            .map(|p| p.label.as_str())
            .collect::<Vec<_>>(),
        ["設計", "実装", "単体テスト"]
    );
    assert_eq!(
        (r.requirement_only, r.designed, r.implemented),
        (1.5, 1.2, 1.0)
    );
    let screen = &r.kinds["screen"];
    assert_eq!(screen.label, "画面");
    assert_eq!(screen.modify, 0.5);
    assert_eq!(screen.costs["impl"], 2.0);
}

// owldex-test: plugins.estimate.rates
#[test]
fn 足した工程は種類ごとに工数を書き_書き忘れや形の違いを問題にする() {
    let text = r#"
unit = "人日"

[[phases]]
id = "design"
label = "設計"

[[phases]]
id = "load-test"
label = "負荷テスト"

[factors]
requirement-only = 1.5
designed = 1.2
implemented = 1.0

[kinds.screen]
label = "画面"
design = 0.5
load-test = 0
modify = 0.5
"#;
    let r = rates::parse(text).unwrap();
    assert_eq!(
        r.phases.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["design", "load-test"]
    );
    assert_eq!(r.kinds["screen"].costs["load-test"], 0.0);

    // 足した工程の工数がない種類、係数の大小の逆転、知らない欄。
    let bad = r#"
unit = "人日"
extra = 1

[[phases]]
id = "load-test"
label = "負荷テスト"

[factors]
requirement-only = 1.0
designed = 1.2
implemented = 1.0

[kinds.screen]
label = "画面"
modify = 0.5
impl = 1
"#;
    let problems = rates::parse(bad).unwrap_err();
    let messages: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
    assert!(
        messages.iter().any(|m| m.contains("知らない欄 `extra`")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("`requirement-only`、`designed`、`implemented` の順に小さく")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("工程にない欄 `impl`")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("工程 `load-test` の工数")),
        "{messages:?}"
    );
    // 問題の行は元の文字列の行。
    let extra = problems
        .iter()
        .find(|p| p.message.contains("extra"))
        .unwrap();
    assert_eq!(extra.line, 3);
    let wrong = problems
        .iter()
        .find(|p| p.message.contains("工程にない欄"))
        .unwrap();
    assert_eq!(wrong.line, 17);

    let broken = rates::parse("unit = \n").unwrap_err();
    assert!(broken[0].message.starts_with("TOML として読めない"));
    assert_eq!(broken[0].line, 1);
}

// owldex-test: plugins.estimate.breakdown
#[test]
fn 内訳は要件の_id_ごとの表にメモと種類ごとの個数を書く() {
    let text = r#"
["shop.pay"]
note = "入力画面と確認画面、決済の API"
screen = 2
api = 1

["shop.cancel"]
screen = 1

["shop.list"]
note = "一覧"
screen = -1
"#;
    let (entries, problems) = breakdown::parse(text);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, "shop.pay");
    assert_eq!(entries[0].note, "入力画面と確認画面、決済の API");
    assert_eq!(entries[0].counts, counts(&[("api", 1), ("screen", 2)]));
    assert_eq!(entries[0].line, 2);
    assert_eq!(entries[0].kind_lines["api"], 5);
    let messages: Vec<(u32, &str)> = problems
        .iter()
        .map(|p| (p.line, p.message.as_str()))
        .collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages[0].1.contains("`note`") && messages[0].0 == 7,
        "{messages:?}"
    );
    assert!(
        messages[1].1.contains("0 以上の整数") && messages[1].0 == 12,
        "{messages:?}"
    );
}

// owldex-test: plugins.estimate.same-result
// owldex-test: plugins.estimate.all-requirements
// owldex-test: plugins.estimate.calculation
// owldex-test: plugins.estimate.kinds-only
#[test]
fn 内訳の個数と種類の工数を掛けて足し_段階の係数を掛け_内訳のない要件も数える() {
    let r = rates::parse(RATES).unwrap();
    let side = Side {
        requirements: vec![
            req("shop.pay", "docs/specs/shop/requirements.adoc", "支払う"),
            req("shop.list", "docs/specs/shop/requirements.adoc", "並べる"),
            req("top", "docs/specs/requirements.adoc", "全体"),
        ],
        designed: ["shop.pay".to_string()].into(),
        implemented: BTreeSet::new(),
        breakdowns: [("shop.pay".to_string(), counts(&[("screen", 2), ("api", 1)]))].into(),
    };
    let e = calc::estimate(&side, &r);
    assert_eq!(e.against, None);
    // 最上位のノードの名前の順にまとめ、ルートは index とする。
    let ids: Vec<(&str, &str)> = e
        .rows
        .iter()
        .map(|r| (r.group.as_str(), r.id.as_str()))
        .collect();
    assert_eq!(
        ids,
        [
            ("index", "top"),
            ("shop", "shop.pay"),
            ("shop", "shop.list")
        ]
    );

    let pay = &e.rows[1];
    assert_eq!(pay.stage, Stage::Designed);
    assert_eq!(pay.factor, 1.2);
    // (2 × 画面 + 1 × API) × 1.2
    close(
        &pay.costs(3),
        &[
            (2.0 * 0.5 + 0.3) * 1.2,
            (2.0 * 2.0 + 1.0) * 1.2,
            (2.0 * 1.0 + 0.5) * 1.2,
        ],
    );
    let labels: Vec<(&str, u64)> = pay
        .lines
        .iter()
        .map(|l| (l.label.as_str(), l.count))
        .collect();
    assert_eq!(labels, [("API", 1), ("画面", 2)]);

    // 内訳のない要件は工数 0 の行にし、要件だけの係数を掛ける。
    let list = &e.rows[2];
    assert_eq!(list.stage, Stage::RequirementOnly);
    assert_eq!(list.factor, 1.5);
    assert!(list.lines.is_empty());
    close(&list.costs(3), &[0.0, 0.0, 0.0]);

    // 同じファイルからは同じ数字になる。
    assert_eq!(calc::estimate(&side, &r), e);
}

#[test]
fn 示す値は小数第_1_位に切り上げ_浮動小数の誤差では切り上げない() {
    assert_eq!(ceil1(1.56), 1.6);
    assert_eq!(ceil1(1.51), 1.6);
    assert_eq!(ceil1(1.5), 1.5);
    assert_eq!(ceil1(0.1 * 3.0), 0.3);
    assert_eq!(ceil1(0.0).to_string(), "0");
}

// owldex-test: plugins.estimate.stage
#[test]
fn 設計の文書から_xref_で示された要件を設計ありとする() {
    let reqs = vec![
        req("a.one", "docs/specs/a/requirements.adoc", ""),
        req("a.two", "docs/specs/a/requirements.adoc", ""),
        req("a.three", "docs/specs/a/requirements.adoc", ""),
        req("top", "docs/specs/requirements.adoc", ""),
    ];
    let x = |from: &str, to: &str, anchor: &str| Xref {
        path: from.to_string(),
        resolved: Some(to.to_string()),
        anchor: Some(anchor.to_string()),
    };
    let xrefs = vec![
        x(
            "docs/specs/a/design.adoc",
            "docs/specs/a/requirements.adoc",
            "a.one",
        ),
        x(
            "docs/specs/architecture.adoc",
            "docs/specs/requirements.adoc",
            "top",
        ),
        // 要件の文書からの参照は数えない。
        x(
            "docs/specs/a/requirements.adoc",
            "docs/specs/a/requirements.adoc",
            "a.two",
        ),
        // 解決した先が要件の文書と違えば数えない。
        x(
            "docs/specs/a/design.adoc",
            "docs/specs/b/requirements.adoc",
            "a.three",
        ),
    ];
    assert_eq!(
        calc::designed(&reqs, &xrefs),
        BTreeSet::from(["a.one".to_string(), "top".to_string()])
    );
}

// owldex-test: plugins.estimate.diff
#[test]
fn 正本の差分で数える要件を決め_新規と改修と削除を数える() {
    let r = rates::parse(RATES).unwrap();
    let path = "docs/specs/shop/requirements.adoc";
    let base = Side {
        requirements: vec![
            req("shop.same", path, "変わらない"),
            req("shop.changed", path, "前の本文"),
            req("shop.gone", path, "消える"),
            req("shop.recount", path, "変わらない"),
        ],
        designed: ["shop.gone".to_string()].into(),
        implemented: BTreeSet::new(),
        breakdowns: [
            ("shop.same".to_string(), counts(&[("screen", 1)])),
            (
                "shop.changed".to_string(),
                counts(&[("screen", 2), ("api", 1)]),
            ),
            ("shop.gone".to_string(), counts(&[("api", 2)])),
            ("shop.recount".to_string(), counts(&[("screen", 1)])),
        ]
        .into(),
    };
    let current = Side {
        requirements: vec![
            req("shop.same", path, "変わらない"),
            req("shop.changed", path, "新しい本文"),
            req("shop.recount", path, "変わらない"),
            req("shop.added", path, "足した"),
        ],
        designed: BTreeSet::new(),
        implemented: BTreeSet::new(),
        breakdowns: [
            ("shop.same".to_string(), counts(&[("screen", 1)])),
            ("shop.changed".to_string(), counts(&[("screen", 3)])),
            // 内訳だけの変化は数えない。
            ("shop.recount".to_string(), counts(&[("screen", 5)])),
            ("shop.added".to_string(), counts(&[("api", 1)])),
        ]
        .into(),
    };
    let e = calc::diff(&current, &r, &base, None, "main");
    assert_eq!(e.against.as_deref(), Some("main"));
    let rows: Vec<(&str, Option<Change>)> =
        e.rows.iter().map(|r| (r.id.as_str(), r.change)).collect();
    assert_eq!(
        rows,
        [
            ("shop.changed", Some(Change::Modify)),
            ("shop.added", Some(Change::New)),
            ("shop.gone", Some(Change::Delete)),
        ]
    );

    // 変わった要件: 比べる側の個数に改修の率を掛けたものと、増えた個数の新規。今の段階（要件だけ）の係数。
    let changed = &e.rows[0];
    assert_eq!(changed.factor, 1.5);
    let lines: Vec<(&str, Option<Change>, u64)> = changed
        .lines
        .iter()
        .map(|l| (l.kind.as_str(), l.change, l.count))
        .collect();
    assert_eq!(
        lines,
        [
            ("api", Some(Change::Modify), 1),
            ("screen", Some(Change::Modify), 2),
            ("screen", Some(Change::New), 1),
        ]
    );
    close(
        &changed.lines[0].costs,
        &[0.3 * 0.4 * 1.5, 1.0 * 0.4 * 1.5, 0.5 * 0.4 * 1.5],
    );
    close(&changed.lines[2].costs, &[0.5 * 1.5, 2.0 * 1.5, 1.0 * 1.5]);

    // 消えた要件: 比べる側の内訳に改修の率を掛け、比べる側の段階（設計あり）の係数。
    let gone = &e.rows[2];
    assert_eq!(gone.stage, Stage::Designed);
    assert_eq!(gone.factor, 1.2);
    close(
        &gone.lines[0].costs,
        &[
            2.0 * 0.3 * 0.4 * 1.2,
            2.0 * 1.0 * 0.4 * 1.2,
            2.0 * 0.5 * 0.4 * 1.2,
        ],
    );

    // 新規分と、改修分（削除を含む）を分けて合計する。
    let new = e.total(|c| c == Some(Change::New));
    close(
        &new,
        &[(0.5 + 0.3) * 1.5, (2.0 + 1.0) * 1.5, (1.0 + 0.5) * 1.5],
    );
    let modify = e.total(|c| matches!(c, Some(Change::Modify | Change::Delete)));
    close(
        &modify,
        &[
            (0.3 * 0.4 + 2.0 * 0.5 * 0.5) * 1.5 + 2.0 * 0.3 * 0.4 * 1.2,
            (1.0 * 0.4 + 2.0 * 2.0 * 0.5) * 1.5 + 2.0 * 1.0 * 0.4 * 1.2,
            (0.5 * 0.4 + 2.0 * 1.0 * 0.5) * 1.5 + 2.0 * 0.5 * 0.4 * 1.2,
        ],
    );
}

#[test]
fn 今の工数の表にない種類は比べる側の表から引く() {
    let r = rates::parse(RATES).unwrap();
    let mut old = r.clone();
    old.kinds.insert(
        "batch".to_string(),
        rates::Kind {
            id: "batch".to_string(),
            label: "バッチ".to_string(),
            costs: [
                ("design".to_string(), 1.0),
                ("impl".to_string(), 1.0),
                ("unit-test".to_string(), 1.0),
            ]
            .into(),
            modify: 0.5,
            ai: None,
        },
    );
    let path = "docs/specs/shop/requirements.adoc";
    let base = Side {
        requirements: vec![req("shop.gone", path, "")],
        designed: BTreeSet::new(),
        implemented: BTreeSet::new(),
        breakdowns: [("shop.gone".to_string(), counts(&[("batch", 1)]))].into(),
    };
    let e = calc::diff(&Side::default(), &r, &base, Some(&old), "main");
    assert_eq!(e.rows[0].lines[0].label, "バッチ");
    close(&e.rows[0].lines[0].costs, &[0.75, 0.75, 0.75]);
}

/// AI の換算の比のある工数の表。画面だけに比がある。
const AI_RATES: &str = r#"
unit = "人日"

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
ai-hours = 0.5
ai-tokens = 400000

[kinds.api]
label = "API"
design = 0.3
impl = 1.0
unit-test = 0.5
modify = 0.4
"#;

// owldex-test: plugins.estimate.rates
#[test]
fn 係数は三つとも書いて順に小さくし_ai_の比は二つとも_0_以上で書く() {
    let r = rates::parse(AI_RATES).unwrap();
    let screen = r.kinds["screen"].ai.unwrap();
    assert_eq!((screen.hours, screen.tokens), (0.5, 400000.0));
    assert_eq!(r.kinds["api"].ai, None);
    assert!(r.has_ai());
    assert!(!rates::parse(RATES).unwrap().has_ai());

    let messages = |text: &str| -> Vec<String> {
        rates::parse(text)
            .unwrap_err()
            .into_iter()
            .map(|p| p.message)
            .collect()
    };
    let head = "unit = \"人日\"\n[factors]\nrequirement-only = 1.5\ndesigned = 1.2\n";
    // implemented がない。
    let m = messages(head);
    assert!(m.iter().any(|m| m.contains("`implemented` を")), "{m:?}");
    // 設計ありより大きい。
    let m = messages(&format!("{head}implemented = 1.2\n"));
    assert!(m.iter().any(|m| m.contains("順に小さく")), "{m:?}");

    let kind = |extra: &str| {
        format!(
            "{head}implemented = 1.0\n[kinds.screen]\nlabel = \"画面\"\ndesign = 0\nimpl = 1\nunit-test = 0\nmodify = 0.5\n{extra}"
        )
    };
    let m = messages(&kind("ai-hours = 0.5\n"));
    assert!(m.iter().any(|m| m.contains("2 つとも書く")), "{m:?}");
    let m = messages(&kind("ai-hours = -1\nai-tokens = 10\n"));
    assert!(m.iter().any(|m| m.contains("0 以上の数で書く")), "{m:?}");
    let m = messages(&kind("ai-hours = 1\nai-tokens = \"多い\"\n"));
    assert!(m.iter().any(|m| m.contains("0 以上の数で書く")), "{m:?}");
    // 比の欄は工程にない欄として扱わない。
    assert!(rates::parse(&kind("ai-hours = 0\nai-tokens = 0\n")).is_ok());
}

// owldex-test: plugins.estimate.stage
#[test]
fn 実装から指された要件を実装ありとし_設計ありより先に決める() {
    let side = Side {
        designed: ["a.both".to_string(), "a.designed".to_string()].into(),
        implemented: ["a.both".to_string(), "a.implemented".to_string()].into(),
        ..Side::default()
    };
    assert_eq!(side.stage("a.both"), Stage::Implemented);
    assert_eq!(side.stage("a.implemented"), Stage::Implemented);
    assert_eq!(side.stage("a.designed"), Stage::Designed);
    assert_eq!(side.stage("a.none"), Stage::RequirementOnly);
    assert_eq!(side.stage_without_impl("a.both"), Stage::Designed);
    assert_eq!(
        side.stage_without_impl("a.implemented"),
        Stage::RequirementOnly
    );

    let r = rates::parse(RATES).unwrap();
    assert_eq!(r.factor(Stage::Implemented), 1.0);
    let side = Side {
        requirements: vec![req("a.implemented", "docs/specs/a/requirements.adoc", "")],
        breakdowns: [("a.implemented".to_string(), counts(&[("screen", 1)]))].into(),
        ..side
    };
    let e = calc::estimate(&side, &r);
    assert_eq!(e.rows[0].stage, Stage::Implemented);
    assert_eq!(e.rows[0].factor, 1.0);
    close(&e.rows[0].costs(3), &[0.5, 2.0, 1.0]);
}

// owldex-test: plugins.estimate.diff
#[test]
fn 差分の見積もりの段階は_今ある要件は今の_消えた要件は比べる側の実装のコメントで決める() {
    let r = rates::parse(RATES).unwrap();
    let path = "docs/specs/shop/requirements.adoc";
    let base = Side {
        requirements: vec![req("shop.changed", path, "前"), req("shop.gone", path, "")],
        designed: BTreeSet::new(),
        implemented: ["shop.gone".to_string()].into(),
        breakdowns: [
            ("shop.changed".to_string(), counts(&[("screen", 1)])),
            ("shop.gone".to_string(), counts(&[("screen", 1)])),
        ]
        .into(),
    };
    let current = Side {
        requirements: vec![req("shop.changed", path, "後")],
        designed: BTreeSet::new(),
        implemented: ["shop.changed".to_string()].into(),
        breakdowns: [("shop.changed".to_string(), counts(&[("screen", 1)]))].into(),
    };
    let e = calc::diff(&current, &r, &base, None, "main");
    let stages: Vec<(&str, Stage, f64)> = e
        .rows
        .iter()
        .map(|r| (r.id.as_str(), r.stage, r.factor))
        .collect();
    assert_eq!(
        stages,
        [
            ("shop.changed", Stage::Implemented, 1.0),
            ("shop.gone", Stage::Implemented, 1.0),
        ]
    );
    // 差分の見積もりには 3 つの合計を出さない。
    assert_eq!(e.summary, None);
}

// owldex-test: plugins.estimate.summary
#[test]
fn 残りと全体と実装ありで補正した全体を計算する() {
    let r = rates::parse(RATES).unwrap();
    let path = "docs/specs/shop/requirements.adoc";
    let side = Side {
        requirements: vec![
            req("shop.done", path, ""),
            req("shop.done-designed", path, ""),
            req("shop.designed", path, ""),
            req("shop.todo", path, ""),
        ],
        designed: [
            "shop.done-designed".to_string(),
            "shop.designed".to_string(),
        ]
        .into(),
        implemented: ["shop.done".to_string(), "shop.done-designed".to_string()].into(),
        breakdowns: [
            "shop.done",
            "shop.done-designed",
            "shop.designed",
            "shop.todo",
        ]
        .into_iter()
        .map(|id| (id.to_string(), counts(&[("screen", 1)])))
        .collect(),
    };
    let e = calc::estimate(&side, &r);
    let s = e.summary.unwrap();
    // 画面 1 つは 3.5。
    let screen = 3.5;
    // 残り: 設計ありと要件だけの 2 つ。
    assert!(
        (s.remaining - (screen * 1.2 + screen * 1.5)).abs() < 1e-9,
        "{s:?}"
    );
    // 全体: 実装ありの 2 つを、コメントがないものとした段階（要件だけ、設計あり）で数える。
    assert!(
        (s.whole - (screen * 1.5 + screen * 1.2 + screen * 1.2 + screen * 1.5)).abs() < 1e-9,
        "{s:?}"
    );
    // 補正した全体: 今の段階の係数で数える。
    assert!(
        (s.corrected - (screen * 1.0 + screen * 1.0 + screen * 1.2 + screen * 1.5)).abs() < 1e-9,
        "{s:?}"
    );
}

// owldex-test: plugins.estimate.ai
#[test]
fn ai_の比のある種類は工数に比を掛けて時間とトークンを出し_比のない種類は人に残る() {
    let r = rates::parse(AI_RATES).unwrap();
    let side = Side {
        requirements: vec![req("shop.pay", "docs/specs/shop/requirements.adoc", "")],
        designed: ["shop.pay".to_string()].into(),
        implemented: BTreeSet::new(),
        breakdowns: [("shop.pay".to_string(), counts(&[("screen", 2), ("api", 1)]))].into(),
    };
    let e = calc::estimate(&side, &r);
    assert!(e.ai);
    let lines = &e.rows[0].lines;
    // 画面 2 つ: 2 × 3.5 × 1.2 = 8.4 人日。AI の時間 8.4 × 0.5、トークン 8.4 × 400000。
    let screen = lines.iter().find(|l| l.kind == "screen").unwrap();
    let ai = screen.ai.unwrap();
    assert!((ai.hours - 8.4 * 0.5).abs() < 1e-9);
    assert!((ai.tokens - 8.4 * 400000.0).abs() < 1e-6);
    assert_eq!(screen.ai_sum().human, 0.0);
    // API 1 つ: 1.8 × 1.2 = 2.16 人日が人に残る。
    let api = lines.iter().find(|l| l.kind == "api").unwrap();
    assert_eq!(api.ai, None);
    let sum = calc::ai_sum(lines.iter());
    assert!((sum.hours - 4.2).abs() < 1e-9);
    assert!((sum.tokens - 3_360_000.0).abs() < 1e-6);
    assert!((sum.human - 2.16).abs() < 1e-9);

    // 改修の率を掛けた後の工数に比を掛ける。
    let path = "docs/specs/shop/requirements.adoc";
    let base = Side {
        requirements: vec![req("shop.gone", path, "")],
        breakdowns: [("shop.gone".to_string(), counts(&[("screen", 1)]))].into(),
        ..Side::default()
    };
    let e = calc::diff(&Side::default(), &r, &base, None, "main");
    let gone = e.rows[0].lines[0].ai.unwrap();
    assert!((gone.hours - 3.5 * 0.5 * 1.5 * 0.5).abs() < 1e-9);

    // どの種類にも比がなければ試算を出さない。
    assert!(!calc::estimate(&side, &rates::parse(RATES).unwrap()).ai);
}

#[test]
fn トークンは整数に切り上げ_浮動小数の誤差では切り上げない() {
    assert_eq!(ceil0(1.2), 2.0);
    assert_eq!(ceil0(3.0), 3.0);
    assert_eq!(ceil0(0.1 * 3.0 * 400000.0), 120000.0);
    assert_eq!(ceil0(8.4 * 400000.0), 3_360_000.0);
    assert_eq!(ceil0(0.0).to_string(), "0");
}
