# 見積もりに実装ありの段階と AI で作る場合の試算を足す

## 開始時の指示

```text
docs/plans/main/phase-15eb-auto-estimate-stage-and-ai.md を読み、見積もりのプラグインに実装ありの段階と AI の試算を足し、フェーズを閉じる。
```

## 目的と前提

見積もりの正本に合意した、実装ありの段階、表の前の 3 つの合計、AI で作る場合の時間とトークンの試算を、見積もりのプラグインに作る。
正本は [見積もり](../../specs/plugins/estimate/index.adoc) にある。

## 作業

- `owldex-impl:` のコメントで指された要件を「実装あり」とし、`rates.toml` の係数 `implemented` を読む。差分の見積もりでは、比べる側の worktree のコードからもコメントを拾う
- 差分でない見積もりで、残り、全体、実装ありで補正した全体の 3 つの合計を、UI、`estimate_show`、Markdown の書き出しの表の前に出す
- 作業の種類ごとの `ai-hours` と `ai-tokens` を読み、AI の時間、AI のトークン、人に残る工数を計算して、表と CSV と Markdown に列を足す。どの種類にも比がなければ列を出さない
- 新しい欄の形の誤りを `invalid-file` で示す
- AI 向けの案内の `rates.toml` の例と説明を、新しい係数と比に合わせる
- 正本の要件ごとに `owldex-test:` で指すテストを足す

## 受け持つ置き場

- `project/plugins/estimate/`
- 食い違いを直すときは `docs/specs/plugins/estimate/`

## 完了条件

正本の見積もりの要件のとおりに、実装ありの段階、3 つの合計、AI の試算が UI、`estimate_show`、書き出しに出て、テストが通っている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
