//! AI 向けの案内。

use owldex_plugin_estimate::guide::{BREAKDOWN, RATES, SUMMARY};

// owldex-test: plugins.estimate.ai-role
#[test]
fn 内訳は_ai_が書き_計算は_estimate_show_がすると案内する() {
    assert!(SUMMARY.contains("`estimate_show`"));
    assert!(BREAKDOWN.contains("工数は書かず、計算もしない"));
    assert!(BREAKDOWN.contains("種類を足さずに"));
    assert!(BREAKDOWN.contains("人が頼んだときだけ変える"));
    assert!(BREAKDOWN.contains("`against`"));
}

// owldex-test: plugins.estimate.function-point
#[test]
fn 工数の表をファンクションポイントの型と複雑さと標準の重みで作る手順を案内する() {
    for row in [
        "| 外部入力（EI） | 3 | 4 | 6 |",
        "| 外部出力（EO） | 4 | 5 | 7 |",
        "| 外部照会（EQ） | 3 | 4 | 6 |",
        "| 内部論理ファイル（ILF） | 7 | 10 | 15 |",
        "| 外部インターフェースファイル（EIF） | 5 | 7 | 10 |",
    ] {
        assert!(RATES.contains(row), "{row}");
    }
    assert!(RATES.contains("1 FP あたりの工数、工程ごとの割合（足すと 1）、改修の率"));
    assert!(RATES.contains("重み × 1 FP あたりの工数 × その工程の割合"));
}

// owldex-test: plugins.estimate.rates
#[test]
fn 工数の表の案内に実装ありの係数と_ai_の換算の比を書く() {
    assert!(RATES.contains("implemented = 1.0"));
    assert!(RATES.contains("ai-hours = 0.5"));
    assert!(RATES.contains("ai-tokens = 400000"));
    assert!(RATES.contains("2 つとも書く"));
}
