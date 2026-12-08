//! 公式プラグイン `estimate` を、MCP のツール、人が打つ書き出し、検査から使えることを確かめる。

mod common;

use common::{Mcp, estimate_repo, owldex, stdout};
use serde_json::json;

// owldex-test: plugins.estimate.table
// owldex-test: plugins.estimate.diff
// owldex-test: plugins.estimate.summary
// owldex-test: plugins.estimate.ai
#[test]
fn estimate_show_は見積もり表を返し_against_で比べる_worktree_を指定できる() {
    let (_main, wt, _) = estimate_repo("estimate-mcp");
    let (mut mcp, init) = Mcp::start(&wt);
    let instructions = init["instructions"].as_str().unwrap();
    assert!(
        instructions.contains("owldex://guide/index"),
        "{instructions}"
    );
    assert!(!instructions.contains("[estimate]"), "{instructions}");

    let out = mcp.text("estimate_show", json!({}));
    // 表の前に 3 つの合計を置く。残りは a.one の画面 3 × 3.5 × 1.2。
    // a.three は実装ありで、全体では要件だけの係数 1.5、補正した全体では 1.0 で数える。
    assert!(
        out.starts_with(
            "見積もり（単位: 人日）\n\n残り 12.6 / 全体 17.9\n\n実装ありで補正した全体 16.1\n\n| 要件 |"
        ),
        "{out}"
    );
    assert!(out.contains("| 実装あり |"), "{out}");
    assert!(
        out.contains("| AI の時間 | AI のトークン | 人に残る工数（人日） |"),
        "{out}"
    );
    assert!(out.contains("| **a** |"), "{out}");
    assert!(
        out.contains("| 三つめ | 実装あり |") && !out.contains("a.three"),
        "{out}"
    );

    let out = mcp.text("estimate_show", json!({ "against": "main" }));
    assert!(
        out.starts_with("差分の見積もり（`main` と比べる、単位: 人日）"),
        "{out}"
    );
    for line in ["| 新規分 |", "| 改修分（削除を含む） |", "| 合計 |"] {
        assert!(out.contains(line), "{line}: {out}");
    }
    assert!(out.contains("| 削除 |"), "{out}");
    // 差分の見積もりには 3 つの合計を置かない。
    assert!(!out.contains("残り "), "{out}");
    // 新規: a.one の増えた画面 1 × 3.5 × 1.2 と、実装ありの a.three の画面 1 × 3.5 × 1.0
    assert!(
        out.contains("| 新規分 |  |  |  | 1.1 | 4.4 | 2.2 | 7.7 | 3.9 | 3.1M | 0.0 |"),
        "{out}"
    );

    let (out, is_error) = mcp.call("estimate_show", json!({ "against": "nothing" }));
    assert!(is_error);
    assert!(out.contains("worktree `nothing` がない"), "{out}");
    mcp.close();
}

// owldex-test: plugins.estimate.export
// owldex-test: plugins.estimate.stage
#[test]
fn csv_と_markdown_に書き出し_差分は比べる_worktree_を指定して書き出す() {
    let (main, wt, _) = estimate_repo("estimate-export");

    let out = owldex(&main, &["export", "estimate-csv"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        stdout(&out),
        "wrote: .owldex/out/estimate-csv/estimate.csv\n"
    );
    let csv = std::fs::read_to_string(main.join(".owldex/out/estimate-csv/estimate.csv")).unwrap();
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(
        lines,
        [
            "大項目,中項目,小項目,要件ID,個数,段階,係数,設計,実装,単体テスト,合計,AI の時間,AI のトークン,人に残る工数",
            "a,一つめ,画面,a.one,2,設計あり,1.2,1.2,4.8,2.4,8.4,4.2,3360000,0.0",
            "a,二つめ,画面,a.two,1,実装あり,1,0.5,2.0,1.0,3.5,1.8,1400000,0.0",
        ]
    );

    let out = owldex(&main, &["export", "estimate-markdown"]);
    assert!(out.status.success(), "{out:?}");
    let md =
        std::fs::read_to_string(main.join(".owldex/out/estimate-markdown/estimate.md")).unwrap();
    assert!(
        md.starts_with(
            "見積もり（単位: 人日）\n\n残り 8.4 / 全体 13.7\n\n実装ありで補正した全体 11.9\n\n"
        ),
        "{md}"
    );
    assert!(md.contains("| 合計 |"), "{md}");

    let out = owldex(&wt, &["export", "estimate-csv", "--against", "main"]);
    assert!(out.status.success(), "{out:?}");
    let csv =
        std::fs::read_to_string(wt.join(".owldex/out/estimate-csv/estimate-against-main.csv"))
            .unwrap();
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(
        lines,
        [
            "大項目,中項目,小項目,要件ID,区分,個数,段階,係数,設計,実装,単体テスト,合計,AI の時間,AI のトークン,人に残る工数",
            "a,一つめ,画面,a.one,改修,2,設計あり,1.2,0.6,2.4,1.2,4.2,2.1,1680000,0.0",
            "a,一つめ,画面,a.one,新規,1,設計あり,1.2,0.6,2.4,1.2,4.2,2.1,1680000,0.0",
            // 今の worktree のコードで実装あり。
            "a,三つめ,画面,a.three,新規,1,実装あり,1,0.5,2.0,1.0,3.5,1.8,1400000,0.0",
            // 消えた要件は、比べる側の worktree のコードで実装あり。
            "a,二つめ,画面,a.two,削除,1,実装あり,1,0.3,1.0,0.5,1.8,0.9,700000,0.0",
        ]
    );

    let out = owldex(&wt, &["export", "estimate-csv", "--against", "nothing"]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("worktree `nothing` がない"),
        "{out:?}"
    );
}

// owldex-test: plugins.estimate.check
#[test]
fn 検査で内訳と正本のずれを示す() {
    let (main, _wt, _) = estimate_repo("estimate-check");
    // UI の fixture は本体の検査の問題を含むので、見積もりの規則の問題だけを見る。
    let out = owldex(&main, &["check"]);
    assert!(!stdout(&out).contains("estimate/"), "{}", stdout(&out));

    std::fs::write(
        main.join("docs/estimates/breakdowns/a.toml"),
        "[\"a.one\"]\nnote = \"帳票\"\nreport = 1\n",
    )
    .unwrap();
    let text = stdout(&owldex(&main, &["check"]));
    assert!(
        text.contains("docs/estimates/breakdowns/a.toml:3:1: error[estimate/unknown-kind]"),
        "{text}"
    );
    assert!(
        text.contains("docs/specs/a/index.adoc:13:1: suggestion[estimate/missing-breakdown]"),
        "{text}"
    );
}
