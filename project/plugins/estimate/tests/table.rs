//! 見積もりを、標準の部品の表と CSV にする。

use std::collections::BTreeMap;

use owldex_plugin_estimate::{
    calc::{self, Requirement, Side},
    rates,
    table::{self, Cell},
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
"#;

fn req(id: &str, path: &str, body: &str) -> Requirement {
    Requirement {
        id: id.to_string(),
        heading: format!("{id} の見出し"),
        body: body.to_string(),
        path: path.to_string(),
    }
}

fn side(reqs: Vec<Requirement>, designed: &[&str], counts: &[(&str, u64)]) -> Side {
    Side {
        requirements: reqs,
        designed: designed.iter().map(|s| s.to_string()).collect(),
        implemented: Default::default(),
        breakdowns: counts
            .iter()
            .map(|(id, n)| (id.to_string(), BTreeMap::from([("screen".to_string(), *n)])))
            .collect(),
    }
}

fn text(s: &str) -> Cell {
    Cell::Text(s.to_string())
}

fn n(x: f64) -> Cell {
    Cell::Number(x)
}

// owldex-test: plugins.estimate.table
#[test]
fn 一行を一要件とし最上位のノードごとにまとめて小計を出し_行を開くと種類ごとの工数が見える() {
    let r = rates::parse(RATES).unwrap();
    let s = side(
        vec![
            req("commerce.pay", "docs/specs/commerce/requirements.adoc", ""),
            req("commerce.list", "docs/specs/commerce/requirements.adoc", ""),
            req("top", "docs/specs/requirements.adoc", ""),
        ],
        &["commerce.pay"],
        &[("commerce.pay", 2), ("top", 1)],
    );
    let t = table::table(&calc::estimate(&s, &r));
    let headings: Vec<&str> = t.columns.iter().map(|c| c.heading.as_str()).collect();
    assert_eq!(
        headings,
        [
            "要件",
            "段階",
            "係数",
            "設計",
            "実装",
            "単体テスト",
            "合計（人日）"
        ]
    );
    assert!(t.columns[2].numeric && t.columns[3].numeric && !t.columns[1].numeric);
    assert_eq!(t.columns[3].decimals, 1);

    assert_eq!(t.groups.len(), 2);
    assert_eq!(t.groups[0].name, "commerce");
    assert_eq!(t.groups[1].name, "index");
    let pay = &t.groups[0].rows[0];
    // 2 × (0.5, 2.0, 1.0) × 1.2 = (1.2, 4.8, 2.4)、合計 8.4
    assert_eq!(
        pay.cells,
        [
            Cell::Requirement {
                id: "commerce.pay".to_string(),
                heading: "commerce.pay の見出し".to_string()
            },
            text("設計あり"),
            n(1.2),
            n(1.2),
            n(4.8),
            n(2.4),
            n(8.4),
        ]
    );
    let detail = pay.detail.as_ref().unwrap();
    assert_eq!(
        detail
            .columns
            .iter()
            .map(|c| c.heading.as_str())
            .collect::<Vec<_>>(),
        ["作業の種類", "個数", "設計", "実装", "単体テスト", "合計"]
    );
    assert_eq!(
        detail.rows,
        [vec![text("画面"), n(2.0), n(1.2), n(4.8), n(2.4), n(8.4)]]
    );
    // 内訳のない要件は、開けない工数 0 の行。
    let list = &t.groups[0].rows[1];
    assert_eq!(list.detail, None);
    assert_eq!(list.cells[1], text("要件だけ"));
    assert_eq!(list.cells[6], n(0.0));
    assert_eq!(
        t.groups[0].subtotal.as_ref().unwrap(),
        &[
            text("小計"),
            text(""),
            text(""),
            n(1.2),
            n(4.8),
            n(2.4),
            n(8.4)
        ]
    );
    // 1 × (0.5, 2.0, 1.0) × 1.5 = (0.75, 3.0, 1.5) を切り上げて示す。合計は丸めずに足してから切り上げる。
    assert_eq!(t.totals.len(), 1);
    assert_eq!(
        t.totals[0],
        [
            text("合計"),
            text(""),
            text(""),
            n(2.0),
            n(7.8),
            n(3.9),
            n(13.7)
        ]
    );
}

// owldex-test: plugins.estimate.table
#[test]
fn 差分の見積もりでは区分を示し_新規分と改修分を分けて合計する() {
    let r = rates::parse(RATES).unwrap();
    let path = "docs/specs/shop/requirements.adoc";
    let base = side(
        vec![req("shop.a", path, "前"), req("shop.gone", path, "")],
        &[],
        &[("shop.a", 1), ("shop.gone", 1)],
    );
    let current = side(
        vec![req("shop.a", path, "後"), req("shop.b", path, "")],
        &[],
        &[("shop.a", 2), ("shop.b", 1)],
    );
    let t = table::table(&calc::diff(&current, &r, &base, None, "main"));
    assert_eq!(t.columns[1].heading, "区分");
    let kinds: Vec<&Cell> = t.groups[0].rows.iter().map(|r| &r.cells[1]).collect();
    assert_eq!(kinds, [&text("改修"), &text("新規"), &text("削除")]);
    let detail = t.groups[0].rows[0].detail.as_ref().unwrap();
    assert_eq!(detail.columns[1].heading, "区分");
    assert_eq!(detail.rows[0][..3], [text("画面"), text("改修"), n(1.0)]);
    assert_eq!(detail.rows[1][..3], [text("画面"), text("新規"), n(1.0)]);
    let labels: Vec<&Cell> = t.totals.iter().map(|r| &r[0]).collect();
    assert_eq!(
        labels,
        [
            &text("新規分"),
            &text("改修分（削除を含む）"),
            &text("合計")
        ]
    );
    // 新規: 2 つの画面 × 3.5 × 1.5 = 10.5。改修: 2 つの画面 × 3.5 × 0.5 × 1.5 = 5.25
    assert_eq!(t.totals[0].last(), Some(&n(10.5)));
    assert_eq!(t.totals[1].last(), Some(&n(5.3)));
    assert_eq!(t.totals[2].last(), Some(&n(15.8)));
}

// owldex-test: plugins.estimate.export
#[test]
fn csv_は一行を要件の中の一つの作業の種類とし_差分では区分の列を足す() {
    let r = rates::parse(RATES).unwrap();
    let s = side(
        vec![
            req(
                "commerce.checkout.card-payment",
                "docs/specs/commerce/requirements.adoc",
                "",
            ),
            req("commerce.memo", "docs/specs/commerce/requirements.adoc", ""),
        ],
        &["commerce.checkout.card-payment"],
        &[("commerce.checkout.card-payment", 2)],
    );
    let mut e = calc::estimate(&s, &r);
    e.rows[0].heading = "カードで支払える, \"すぐに\"".to_string();
    let csv = table::csv(&e);
    assert!(csv.starts_with('\u{feff}'));
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(
        lines,
        [
            "大項目,中項目,小項目,要件ID,個数,段階,係数,設計,実装,単体テスト,合計",
            "commerce,\"カードで支払える, \"\"すぐに\"\"\",画面,commerce.checkout.card-payment,2,設計あり,1.2,1.2,4.8,2.4,8.4",
            "commerce,commerce.memo の見出し,,commerce.memo,0,要件だけ,1.5,0.0,0.0,0.0,0.0",
            "",
        ]
    );

    let path = "docs/specs/commerce/requirements.adoc";
    let base = side(
        vec![req("commerce.old", path, "")],
        &[],
        &[("commerce.old", 1)],
    );
    let csv = table::csv(&calc::diff(
        &side(vec![], &[], &[]),
        &r,
        &base,
        None,
        "main",
    ));
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(
        lines[0],
        "大項目,中項目,小項目,要件ID,区分,個数,段階,係数,設計,実装,単体テスト,合計"
    );
    assert_eq!(
        lines[1],
        "commerce,commerce.old の見出し,画面,commerce.old,削除,1,要件だけ,1.5,0.4,1.5,0.8,2.7"
    );
}

/// 画面に AI の換算の比があり、帳票にはない工数の表。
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

[kinds.report]
label = "帳票"
design = 1.0
impl = 1.0
unit-test = 1.0
modify = 0.5
"#;

/// 実装ありの `shop.done`（画面 1）、要件だけの `shop.todo`（画面 1、帳票 1）、内訳のない `shop.memo`。
fn ai_side() -> Side {
    let path = "docs/specs/shop/requirements.adoc";
    Side {
        requirements: vec![
            req("shop.done", path, ""),
            req("shop.todo", path, ""),
            req("shop.memo", path, ""),
        ],
        designed: Default::default(),
        implemented: ["shop.done".to_string()].into(),
        breakdowns: [
            (
                "shop.done".to_string(),
                BTreeMap::from([("screen".to_string(), 1)]),
            ),
            (
                "shop.todo".to_string(),
                BTreeMap::from([("screen".to_string(), 1), ("report".to_string(), 1)]),
            ),
        ]
        .into(),
    }
}

// owldex-test: plugins.estimate.summary
#[test]
fn 差分でない見積もりでは表の前に残りと全体と補正した全体を置く() {
    let r = rates::parse(AI_RATES).unwrap();
    let e = calc::estimate(&ai_side(), &r);
    let t = table::table(&e);
    // 残り: 要件だけの 1 つ (3.5 + 3.0) × 1.5 = 9.75。全体: 実装ありを要件だけとして 3.5 × 1.5 を足す。補正: 3.5 × 1.0 を足す。
    assert_eq!(
        t.lead,
        ["残り 9.8 / 全体 15.0", "実装ありで補正した全体 13.3"]
    );
    assert_eq!(table::lead(&e), t.lead);

    // 差分の見積もりでは置かない。
    let d = calc::diff(&ai_side(), &r, &Side::default(), None, "main");
    assert!(table::table(&d).lead.is_empty());
}

// owldex-test: plugins.estimate.table
// owldex-test: plugins.estimate.ai
#[test]
fn ai_の試算を出すときは合計の後に_ai_の時間とトークンと人に残る工数の列を足す() {
    let r = rates::parse(AI_RATES).unwrap();
    let t = table::table(&calc::estimate(&ai_side(), &r));
    let headings: Vec<&str> = t.columns.iter().map(|c| c.heading.as_str()).collect();
    assert_eq!(
        headings[6..],
        [
            "合計（人日）",
            "AI の時間",
            "AI のトークン",
            "人に残る工数（人日）"
        ]
    );
    assert_eq!((t.columns[7].decimals, t.columns[8].decimals), (1, 0));
    assert!(t.columns[8].compact && !t.columns[7].compact);
    let rows = &t.groups[0].rows;
    // 実装ありの画面 1 つ: 3.5 人日、AI 1.75 時間、140 万トークン。
    assert_eq!(rows[0].cells[1], text("実装あり"));
    assert_eq!(rows[0].cells[7..], [n(1.8), n(1_400_000.0), n(0.0)]);
    // 要件だけ: 画面 5.25 人日は AI に、帳票 4.5 人日は人に残る。
    assert_eq!(rows[1].cells[7..], [n(2.7), n(2_100_000.0), n(4.5)]);
    let detail = rows[1].detail.as_ref().unwrap();
    assert_eq!(
        detail.columns[5..]
            .iter()
            .map(|c| c.heading.as_str())
            .collect::<Vec<_>>(),
        ["合計", "AI の時間", "AI のトークン", "人に残る工数（人日）"]
    );
    // 内訳は種類の名前の順。比のない帳票は AI の列を空にする。
    assert_eq!(detail.rows[0][6..], [text(""), text(""), n(4.5)]);
    assert_eq!(detail.rows[1][6..], [n(2.7), n(2_100_000.0), n(0.0)]);
    // 内訳のない要件は 0。
    assert_eq!(rows[2].cells[7..], [n(0.0), n(0.0), n(0.0)]);
    // 小計と合計は丸めずに足してから切り上げる。
    assert_eq!(
        t.groups[0].subtotal.as_ref().unwrap()[7..],
        [n(4.4), n(3_500_000.0), n(4.5)]
    );
    assert_eq!(t.totals[0][7..], [n(4.4), n(3_500_000.0), n(4.5)]);

    // どの種類にも比がなければ列を出さない。
    let plain = table::table(&calc::estimate(&ai_side(), &rates::parse(RATES).unwrap()));
    assert_eq!(plain.columns.len(), 7);
    assert_eq!(plain.totals[0].len(), 7);
}

// owldex-test: plugins.estimate.export
// owldex-test: plugins.estimate.ai
#[test]
fn csv_は_ai_の試算の列を足し_比のある行は人に残る工数を_0_に_比のない行は_ai_の列を空にする() {
    let r = rates::parse(AI_RATES).unwrap();
    let csv = table::csv(&calc::estimate(&ai_side(), &r));
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(
        lines,
        [
            "大項目,中項目,小項目,要件ID,個数,段階,係数,設計,実装,単体テスト,合計,AI の時間,AI のトークン,人に残る工数",
            "shop,shop.done の見出し,画面,shop.done,1,実装あり,1,0.5,2.0,1.0,3.5,1.8,1400000,0.0",
            "shop,shop.todo の見出し,帳票,shop.todo,1,要件だけ,1.5,1.5,1.5,1.5,4.5,,,4.5",
            "shop,shop.todo の見出し,画面,shop.todo,1,要件だけ,1.5,0.8,3.0,1.5,5.3,2.7,2100000,0.0",
            "shop,shop.memo の見出し,,shop.memo,0,要件だけ,1.5,0.0,0.0,0.0,0.0,,,0.0",
            "",
        ]
    );
}
