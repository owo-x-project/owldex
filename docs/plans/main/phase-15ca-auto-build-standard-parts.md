# 標準の部品の表と図を作り、作業計画の早見表を表で出す

## 開始時の指示

```text
docs/plans/main/phase-15ca-auto-build-standard-parts.md を読み、標準の部品の表と図を作り、作業計画の早見表を表で出して、フェーズを閉じる。
```

## 目的と前提

標準の部品は表と図とし、データの形は[プラグインホストの設計](../../specs/plugin-host/design.adoc)に、描き方と動きは[UI の設計](../../specs/ui/design.adoc)に書いてある。
今の本体は、標準の部品として返されたデータを描かずに、JSON のまま `<pre>` に出している。

[作業計画](../../specs/plugins/plan/index.adoc#plugins.plan.derived-status)の早見表と MCP のツール `plan_ls` はまだない。早見表を標準の部品の表で作り、表の最初の使い手にする。

## 作業

- WIT の `fragment` を、HTML の断片、表、図、独自の部品の 4 つにし、表の型と、`host` の表を Markdown にする関数を足す
- 本体で、表と図の HTML を `maud` で作る。JS で、並べ替え、絞り込み、行の開け閉め、図の拡大と移動を足し、描き直しても操作した状態を保つ
- 取捨選択の記録と作業計画のプラグインを、新しい WIT に合わせる
- 作業計画のプラグインに、早見表のページと `plan_ls` を作る。早見表は標準の部品の表で出し、`plan_ls` は `host` の関数で Markdown の表にして返す
- 図の部品は、図のプラグインがまだないので、テスト用のプラグインで確かめる
- 要件を `owldex-impl:` と `owldex-test:` で指し、テストを書く
- 早見表の列など、作りながら決めた細部を正本に書く

## 受け持つ置き場

- `project/plugins/wit/`、`project/plugins/plan/`、`project/plugins/decisions/` のうち WIT に合わせる所
- `project/core/plugin-host/`、`project/core/owldex/` の UI
- `docs/specs/ui/`、`docs/specs/plugin-host/`、`docs/specs/plugins/plan/`
- 見積もりのプラグインを作るフェーズとは、WIT とプラグインホストがぶつかる。このフェーズを先に閉じる

## 完了条件

標準の部品の表と図の要件、操作した状態を保つことが実装とテストで指され、`owldex check` が通る。UI で作業計画の早見表が表で出て、`plan_ls` が同じ形の表を返す。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
