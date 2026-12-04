# プラグインのデータの参照を検査する

## 開始時の指示

```text
docs/plans/main/phase-12b-auto-plugin-reference-checks.md を読み、作業計画と取捨選択の記録の検査に、正本への参照の検査を足す。
```

## 目的と前提

`owldex mv` はプラグインのディレクトリのファイルを書き換えないので、壊れた参照はプラグインの検査が示す（[検査](../../specs/check/index.adoc)の「ノードと文書を参照ごと移せる」）。
作業計画のプラグインに `spec-link` の規則を足し（[作業計画](../../specs/plugins/plan/index.adoc)）、取捨選択の記録のプラグインを検査だけの形で作って `about-target` の規則を入れる（[取捨選択の記録](../../specs/plugins/decisions/index.adoc)）。
要件の ID は `host` の要件の問い合わせで知る。UI に記録を示す表示は、UI のフェーズで足す。

## 作業

- 作業計画のプラグインの見る範囲に正本の文書を足し、`spec-link` の規則を作る。コードのブロックの中のリンクは数えない
- `project/plugins/decisions/` に取捨選択の記録のプラグインを作り、見る範囲を自分のディレクトリと正本の文書にして、`about-target` の規則を作る
- `.mise.toml` の公式プラグインのビルドとテストに、取捨選択の記録のプラグインを足す
- このリポジトリの `docs/owldex.toml` で、取捨選択の記録のプラグインを有効にする
- 規則ごとに、要件を指すテストで確かめる

## 受け持つ置き場

- `project/plugins/plan/` と `project/plugins/decisions/`
- `.mise.toml` と `docs/owldex.toml`
- WIT（`project/plugins/wit/plugin.wit`）は変えない

## 完了条件

このリポジトリで `owldex check` が両方のプラグインの規則を走らせて誤りを出さず、壊した参照を指摘することをテストで確かめ、`mise run check`、`mise run test`、`mise run lint` が通っている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
