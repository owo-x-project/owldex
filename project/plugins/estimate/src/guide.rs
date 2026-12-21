//! AI 向けの案内。

use crate::bindings::exports::owldex::plugin::manifest;

// tag::instructions[]
pub const SUMMARY: &str = "`docs/estimates/` の内訳と工数の表から、要件ごとの見積もりを出す。";

pub fn instructions() -> manifest::Instructions {
    manifest::Instructions {
        summary: SUMMARY.to_string(),
        guides: vec![
            manifest::Guide {
                when: "見積もりの内訳を書く・直すとき".to_string(),
                name: "breakdown".to_string(),
                content: BREAKDOWN.to_string(),
                indexed: true,
            },
            manifest::Guide {
                when: "工数の表を作る・直すとき".to_string(),
                name: "rates".to_string(),
                content: RATES.to_string(),
                indexed: true,
            },
        ],
        reads: vec![],
    }
}

// owldex-impl: plugins.estimate.ai-role
pub const BREAKDOWN: &str = r#"内訳は、要件ごとに、どの作業の種類がいくつあるかを書く。工数は書かず、計算もしない。計算は estimate の `show` コマンドがする。

- 置き場は `docs/estimates/breakdowns/<最上位のノードの名前>.toml`。ルートのノードの要件は `index.toml` に書く
- 要件の ID ごとに表を 1 つ置き、考えた理由の短いメモを `note` に必ず書き、作業の種類ごとの個数を 0 以上の整数で書く。種類の名前は `docs/estimates/rates.toml` の `[kinds.<名前>]` のもの

```toml
["commerce.checkout.card-payment"]
note = "入力画面と確認画面、3D セキュアの API"
screen = 2
api = 1
```

- 要件と設計を読んで下書きし、要件や設計が変わったら直す。人は git の差分でレビューする
- 表にない種類が要るときは、種類を足さずに、足す種類と工数を人に提案する
- 工数の表と係数は、人が頼んだときだけ変える
- 差分の見積もりは estimate の `show` コマンドの `against` に比べる worktree の名前（メインは `main`）を渡す。正本で本文が変わった要件だけを数えるので、内訳だけ直しても数字は変わらない"#;

// owldex-impl: plugins.estimate.function-point
pub const RATES: &str = r#"工数の表は `docs/estimates/rates.toml` に書く。人が頼んだときだけ作り、直す。

```toml
unit = "人日"

[[phases]]             # 書かなければ 設計、実装、単体テスト の 3 つ
id = "design"
label = "設計"

[[phases]]
id = "impl"
label = "実装"

[[phases]]
id = "unit-test"
label = "単体テスト"

[factors]              # 要件だけ、設計あり、実装ありの順に小さくする
requirement-only = 1.5
designed = 1.2
implemented = 1.0

[kinds.ei-mid]         # 工程ごとの 1 つあたりの工数と、改修の率。当てはまらない工程は 0
label = "外部入力（中）"
design = 0.6
impl = 0.8
unit-test = 0.6
modify = 0.5
ai-hours = 0.5         # AI で作るなら 2 つとも書き、作らないなら 2 つとも書かない
ai-tokens = 400000
```

段階は、`owldex-impl:` のコメントで指された要件が「実装あり」、`design.adoc` か `architecture.adoc` から xref で示された要件が「設計あり」、ほかが「要件だけ」。
AI の換算の比 `ai-hours` と `ai-tokens` は、AI で作らない種類には書かない。その種類の工数は人に残る工数になる。どの種類にも書かなければ、AI の試算は出ない。

最初の表は、ファンクションポイント（IFPUG の方法）で作れる。合わないプロジェクト（道具やライブラリなど）では、チームと相談して種類を決める。

1. 人に、1 FP あたりの工数、工程ごとの割合（足すと 1）、改修の率、段階ごとの係数、AI で作るなら種類ごとの AI の換算の比を聞く
2. 種類を、型と複雑さの 15 の組（例: `ei-low`、`ei-mid`、`ilf-high`）にする。重みは次のとおり

| 型 | 低 | 中 | 高 |
|---|---|---|---|
| 外部入力（EI） | 3 | 4 | 6 |
| 外部出力（EO） | 4 | 5 | 7 |
| 外部照会（EQ） | 3 | 4 | 6 |
| 内部論理ファイル（ILF） | 7 | 10 | 15 |
| 外部インターフェースファイル（EIF） | 5 | 7 | 10 |

3. 種類の工程ごとの工数を「重み × 1 FP あたりの工数 × その工程の割合」で計算して書く
4. 内訳では、要件ごとに型と複雑さを決めて数える。複雑さは次で決める（DET はデータ項目、RET はレコード種別、FTR は参照するファイルの数）
   - ILF と EIF: RET 1 なら DET 50 まで低、51 から中。RET 2〜5 なら DET 19 まで低、20〜50 中、51 から高。RET 6 からは DET 19 まで中、20 から高
   - EI: FTR 0〜1 なら DET 15 まで低、16 から中。FTR 2 なら DET 4 まで低、5〜15 中、16 から高。FTR 3 からは DET 4 まで中、5 から高
   - EO と EQ: FTR 0〜1 なら DET 19 まで低、20 から中。FTR 2〜3 なら DET 5 まで低、6〜19 中、20 から高。FTR 4 からは DET 5 まで中、6 から高

数字の決め方
- 1 FP あたりの工数: 過去の案件の実績工数を、その案件の FP の数で割って出す（例: 120 FP の案件に 60 人日かかったなら 0.5 人日）。実績がなければ、チームがよく知る小さな機能を 1 つ選び、その FP の数と、かかると思う工数から逆算して仮に決める
- 工程ごとの割合: 過去の案件の工程ごとの実績から出す。実績がなければ、設計 0.3、実装 0.4、単体テスト 0.3 のように仮に置き、実績が出たら直す
- 改修の率: 既にあるものを直すときに、新しく作るときの何割かかるか。影響の調べと回帰の確かめも含めて考える（例: 0.5）
- 段階ごとの係数: 要件しかないものほど、後から作業が見つかって増えやすいので大きくする（例: 要件だけ 1.5、設計あり 1.2、実装あり 1.0）
- AI の換算の比: その種類の作業を 1 つ AI に作らせ、かかった時間とトークンを測り、人の工数 1 単位あたりに直す（例: 人の工数 1 人日の画面に AI が 0.5 時間と 40 万トークンを使ったなら、ai-hours = 0.5、ai-tokens = 400000）

計算の例（1 FP あたり 0.5 人日、設計 0.3、実装 0.4、単体テスト 0.3）
- `ei-mid`（重み 4）: 設計 4 × 0.5 × 0.3 = 0.6、実装 4 × 0.5 × 0.4 = 0.8、単体テスト 4 × 0.5 × 0.3 = 0.6
- 要件「カードで支払える」: カードの入力（EI、FTR 2、DET 8 で中）を 1、注文の確認画面（EO、FTR 2、DET 12 で中）を 1 と数え、`ei-mid = 1`、`eo-mid = 1` と書く

```toml
["commerce.checkout.card-payment"]
note = "カードの入力（EI、FTR 2、DET 8）、注文の確認画面（EO、FTR 2、DET 12）"
ei-mid = 1
eo-mid = 1
```

ベストプラクティス
- FP は、利用者から見える機能とデータで数え、作り方（画面の枚数やクラスの数）では数えない
- 1 つのデータ（ILF、EIF）は、それを持つ要件 1 つだけで数え、使う要件ごとに数え直さない
- 外部出力（EO）と外部照会（EQ）は、計算や加工した値を出すかで分ける。出すなら EO、保存した値をそのまま出すなら EQ
- 余裕は内訳の個数に足さず、段階ごとの係数で持つ
- フェーズや案件が終わったら、見積もりと実績を比べ、ずれは 1 FP あたりの工数と工程ごとの割合で直す。要件ごとの内訳の個数を、実績に合わせて書き換えない
- 工数の表を直したら、estimate の `show` コマンドで全体の数字がどう変わったかを人に示す"#;
// end::instructions[]
