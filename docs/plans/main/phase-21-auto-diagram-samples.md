# 図のサンプルを作り、図の案内から読ませる

## 開始時の指示

```text
docs/plans/main/phase-21-auto-diagram-samples.md を読み、作業を進めて、フェーズを閉じる。
```

## 目的と前提

[図のプラグインの正本](../../specs/plugins/diagram/index.adoc) の「よくある形の図のサンプルを AI に渡す」と、[プラグインホストの設計](../../specs/plugin-host/design.adoc) の「コマンドと AI 向けの案内」の、インデクスに載せない書き方を作る。
図の書き方の案内の文面は、正本が取り込む `writing.txt` に合意したものを書いてある。

## 作業

- プラグインの型の書き方に、インデクスに載せるかを足し、本体のインデクスとリソースの一覧に反映する。Rust で作る公式プラグインの書き方には、載せると書く
- 図のプラグインに、7 つのサンプルを `samples/` の下のテキストのファイルで足し、インデクスに載せない書き方として出す
- クラウドのサンプルは、枠の色だけを直に書き、塗りはテーマに任せ、サービスは枠と塗りを透明にした箱に置く。GCP と Azure の枠の色は各社の基調の色から選ぶ
- サンプルの図が owldex で描けることをテストで確かめる。アイコンは同梱しないので、テストでは仮の画像を置く

## 受け持つ置き場

- `project/plugins/wit/plugin.wit`、`project/core/`、`project/plugins/`
- 正本の `docs/specs/plugins/diagram/`、`docs/specs/plugin-host/`、`docs/specs/claude-code/`

## 完了条件

7 つのサンプルが MCP のリソースとして読め、インデクスには出ず、図の書き方の案内から指されている。サンプルの図を owldex で描ける。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
