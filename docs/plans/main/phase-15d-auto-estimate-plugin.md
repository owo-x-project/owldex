# 見積もりのプラグインを作り、UI に出す

## 開始時の指示

```text
docs/plans/main/phase-15d-auto-estimate-plugin.md を読み、見積もりのプラグインを作って UI に出し、フェーズを閉じる。
```

## 目的と前提

[見積もり](../../specs/plugins/estimate/index.adoc)の要件のとおりに、公式プラグインの `estimate` を作る。
UI の表は、前のフェーズで作った標準の部品の表で描く。MCP のツールと Markdown の書き出しの表は、本体の `host` が持つ、表を Markdown にする関数で作る（[プラグインホストの設計](../../specs/plugin-host/design.adoc)）。
今のプラグインは自分の worktree のファイルしか読めないので、[差分の見積もり](../../specs/plugins/estimate/index.adoc#plugins.estimate.diff)のために、比べる側の worktree の正本と `docs/estimates/` をプラグインに渡す口を本体に足す。

## 作業

- プラグインホストに、比べる側の worktree の正本と見積もりの前提をプラグインに渡す口を足し、WIT と[プラグインホストの設計](../../specs/plugin-host/design.adoc)に書く
- `project/plugins/estimate/` に、`rates.toml` と内訳を読んで計算する処理、検査の 4 つの規則、MCP のツール `estimate_show`（比べる worktree を指定できる）、CSV と Markdown への書き出しを作る
- ファンクションポイントで工数の表を作る手順を含む、AI 向けの案内を書く
- UI に見積もり表を、標準の部品の表で出す。差分の見積もりも UI から出せるようにする
- 要件を `owldex-impl:` と `owldex-test:` で指し、テストを書く
- 作りながら決めた細部を[見積もり](../../specs/plugins/estimate/index.adoc)の正本に書く

## 受け持つ置き場

- `project/plugins/estimate/`、`project/plugins/wit/`
- `project/core/plugin-host/` と UI のうち、比べる側の worktree を渡す口と見積もり表の表示にかかる所
- `docs/specs/plugins/estimate/`、`docs/specs/plugin-host/`

## 完了条件

見積もりの要件がすべて実装とテストで指され、`owldex check` が通り、UI で見積もり表と差分の見積もりが出せる。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
