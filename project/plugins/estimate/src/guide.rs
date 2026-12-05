//! AI 向けの案内。

/// 要約。
pub const SUMMARY: &str = "`docs/estimates/` の内訳と工数の表から要件ごとの工数を計算し、見積もり表を出す。計算は `estimate_show` がする。";

// owldex-impl: plugins.estimate.ai-role
/// 書き方 `breakdown` の中身。
pub const BREAKDOWN: &str = "\
内訳は、要件ごとに、どの作業の種類がいくつあるかを書く。工数は書かず、計算もしない。計算は `estimate_show` がする。

- 置き場は `docs/estimates/breakdowns/<最上位のノードの名前>.toml`。ルートのノードの要件は `index.toml` に書く
- 要件の ID ごとに表を 1 つ置き、考えた理由の短いメモを `note` に、作業の種類ごとの個数を整数で書く。種類の名前は `docs/estimates/rates.toml` の `[kinds.<名前>]` のもの

```toml
[\"commerce.checkout.card-payment\"]
note = \"入力画面と確認画面、3D セキュアの API\"
screen = 2
api = 1
```

- 要件と設計を読んで下書きし、要件や設計が変わったら直す。人は git の差分でレビューする
- 表にない種類が要るときは、種類を足さずに、足す種類と工数を人に提案する
- 工数の表と係数は、人が頼んだときだけ変える
- 差分の見積もりは `estimate_show` の `against` に比べる worktree の名前（メインは `main`）を渡す。正本で本文が変わった要件だけを数えるので、内訳だけ直しても数字は変わらない";

// owldex-impl: plugins.estimate.function-point
/// 書き方 `rates` の中身。
pub const RATES: &str = "\
工数の表は `docs/estimates/rates.toml` に書く。人が頼んだときだけ作り、直す。

```toml
unit = \"人日\"

[[phases]]          # 書かなければ 設計、実装、単体テスト の 3 つ
id = \"design\"
label = \"設計\"

[factors]           # 要件だけ、設計あり、実装ありの順に小さくする
requirement-only = 1.5
designed = 1.2
implemented = 1.0

[kinds.screen]      # 工程ごとの 1 つあたりの工数と、改修の率。当てはまらない工程は 0
label = \"画面\"
design = 0.5
modify = 0.5
ai-hours = 0.5      # AI で作るなら、人の工数 1 単位あたりの AI の時間とトークンを 2 つとも書く
ai-tokens = 400000
```

段階は、`owldex-impl:` のコメントで指された要件が「実装あり」、`design.adoc` か `architecture.adoc` から xref で示された要件が「設計あり」、ほかが「要件だけ」。
AI の換算の比 `ai-hours` と `ai-tokens` は、AI で作らない種類には書かない。その種類の工数は人に残る工数になる。どの種類にも書かなければ、AI の試算は出ない。

最初の表は、ファンクションポイント（IFPUG の方法）で作れる。合わないプロジェクト（道具やライブラリなど）では、チームと相談して種類を決める。

1. 人に、1 FP あたりの工数、工程ごとの割合（足すと 1）、改修の率、段階ごとの係数、AI で作るなら種類ごとの AI の換算の比を聞く
2. 種類を、型と複雑さの 15 の組（例: `ei-low`、`ilf-high`）にする。重みは次のとおり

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
   - EO と EQ: FTR 0〜1 なら DET 19 まで低、20 から中。FTR 2〜3 なら DET 5 まで低、6〜19 中、20 から高。FTR 4 からは DET 5 まで中、6 から高";
