---
name: estimate
description: docs/estimates/ の見積もりの内訳（breakdowns/*.toml）と工数の表（rates.toml）を書く・直すとき、要件を足したり変えたりして内訳の下書きが要るときに使う
---

`docs/estimates/` の内訳と工数の表から、要件ごとの見積もりを出す。

この軽い版は、内訳と工数の表を書き、直し、形を確かめるところまでを受け持つ。工数の計算はしない。要件ごとの工数と合計は、owldex の見積もりのプラグイン（estimate の `show` コマンド）が同じファイルから計算する。

## 見積もりの内訳を書く・直すとき

内訳は、要件ごとに、どの作業の種類がいくつあるかを書く。工数は書かず、計算もしない。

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
- 要件は、正本の行頭が `[[<ID>]]` の説明リストの項目。内訳のない要件は `rg -o '^\[\[[a-z0-9.-]+\]\]' docs/specs` と `rg '^\["' docs/estimates/breakdowns` を見比べるか、検査の `missing-breakdown` で分かる
- 差分の見積もり（比べる worktree との違いだけを数えるもの）も owldex の estimate の `show` コマンドが計算する。正本で本文が変わった要件だけを数えるので、内訳だけ直しても数字は変わらない

## 工数の表を作る・直すとき

工数の表は `docs/estimates/rates.toml` に書く。人が頼んだときだけ作り、直す。雛形は [assets/rates.toml](assets/rates.toml)。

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

- 工程の `id` と作業の種類の名前は、小文字の英字と数字をハイフンでつないで書く。工数、改修の率、AI の換算の比は 0 以上の数、係数は 0 より大きい数にする。決めた欄のほかは書かない
- 要件定義、内部結合テスト、外部結合テスト、障害試験、負荷テストなどの工程は、`[[phases]]` に足せば使える。足した工程にも種類ごとに工数を書き、当てはまらない種類は 0 にする

段階は、`owldex-impl:` のコメントで指された要件が「実装あり」、`design.adoc` か `architecture.adoc` から xref で示された要件が「設計あり」、ほかが「要件だけ」。
AI の換算の比 `ai-hours` と `ai-tokens` は、AI で作らない種類には書かない。その種類の工数は人に残る工数になる。どの種類にも書かなければ、AI の試算は出ない。

最初の表は、ファンクションポイント（IFPUG の方法）で作れる。作り方、重み、複雑さの決め方、数字の決め方、計算の例、ベストプラクティスは [references/function-point.md](references/function-point.md) を読む。

## 見積もりを始めるとき

- `docs/estimates/` がまだないときは、人に見積もりを始めるかを確かめる。始めるなら、人と工数の表の数字を決め（[references/function-point.md](references/function-point.md)）、[assets/rates.toml](assets/rates.toml) を `docs/estimates/rates.toml` に写して書き換える
- 次に、正本の最上位のノードごとに `docs/estimates/breakdowns/<ノードの名前>.toml` を作り、要件ごとの内訳を下書きする
- 見積もりを使わないなら `docs/estimates/` を作らない。作ると、すべての要件に内訳が求められる

## 確かめる

`docs/estimates/` と正本を Edit と Write で書いた直後に、次の検査の結果が返るので、見つかった問題を直す。全体はプラグインの `scripts/check.sh` をリポジトリの直下で動かして確かめる（実際のパスはセッションの始めの案内にある）。

- 工数の表と内訳が決めた形であること。内訳のファイルの名前が最上位のノードの名前か `index` であること
- 内訳に書いた種類が工数の表にあること
- 内訳を書いた要件が正本にあり、その最上位のノードのファイルに書いてあること
- すべての要件に内訳があること（warning。内訳を下書きする）
