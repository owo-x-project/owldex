---
name: batch
description: 定期処理、非同期ジョブ、手動で動かす運用処理を設計・実装・変更するとき、その定義（*.batch.yaml）を書く・直すときに使う
---

定期処理、非同期ジョブ、手動実行する運用処理の仕様を管理する

- 責務を持つノードに `<名前>.batch.yaml` を置き、正本から `image::` で指す
- 処理ごとに安定した ID、名前、目的を記述する
- 定時、手動、キュー、イベント、先行処理の完了など、起動条件を明確にする
- 定時実行では5フィールドの Cron 式と IANA タイムゾーンを記述する。タイムゾーンは [references/timezones.txt](references/timezones.txt) の一覧にある名前を使う
- 入力、出力、対象データ、副作用、完了条件を必要に応じて記述する
- タイムアウト、再試行、並行実行の可否、冪等性など安全性に関わる仕様を明確にする
- 再試行回数は初回を含む最大試行回数として記述する
- 異常終了時のデータの状態、通知、再実行方法を記述する
- 他の処理への依存を明示し、循環する依存を作らない
- イベントの契約自体はイベント定義に委ね、重複して記述しない
- 実行環境や運用設定に存在しない値は推測で書かず、未記載にする
- 起動条件や処理仕様が変わったら定義を更新し、検査の結果と、下の「定義を探す・確かめる」の方法で確認する

書き方と分け方
- 独立して起動、再実行、監視できる処理を1ジョブとして記述する
- 1ジョブ内の内部関数や手順を別ジョブとして数えず、必要な処理の流れは設計文書で説明する
- 同じ責務・運用境界のジョブをまとめ、別の実行環境や所有責務の場合はノードを分ける
- 複数の起動条件が同じ処理を呼ぶ場合は同じ処理として識別できるようにし、起動契約が異なる場合だけ区別する
- 通常のリクエスト処理や利用者が知る必要のない内部関数は対象にしない
- 再試行や二重実行で副作用が重複する場合は、冪等性や排他の仕様を優先して明確にする

## 定義の形

- `version` は `1`、`jobs` はジョブの配列
- 各ジョブは `id`、`name`、`description`、`trigger` を必ず持ち、`id` はファイルの中で一意にし、小文字の英字、数字、ハイフンで書く
- `trigger.type` は `cron`、`manual`、`queue`、`event`、`after` のどれか。`cron` は `expression`（5 フィールドの式）と `timezone`（IANA の名前）を、`queue`、`event`、`after` は `source` を書く
- `inputs`、`outputs`、`targets`、`effects`、`completion`、`concurrency` は任意の文字列、`timeout` は正の整数と単位、`idempotent` は真偽値
- `retry` は `maxAttempts`（初回を含む正の整数）と `interval`（単位付きの時間）を書く。`failure` は `notification`、`recovery`、`dataState` の任意の文字列を持つ
- ほかの項目は書かない
- 依存先は同じファイルの ID または worktree 相対の定義パス#ID で指定する。`dependsOn` の並びと、`after` の `source` が依存先になる
- 時間の単位は ms、s、m、h、d、w を使う

例（[assets/example.batch.yaml](assets/example.batch.yaml)）

```yaml
version: 1
jobs:
  - id: expire-sessions
    name: 期限切れセッション削除
    description: 有効期限を過ぎたセッションを削除する
    trigger:
      type: cron
      expression: "0 3 * * *"
      timezone: Asia/Tokyo
    effects: 期限切れセッションを削除する
    completion: 対象の削除が完了する
    timeout: 300s
    concurrency: forbid
    idempotent: true
    retry:
      maxAttempts: 3
      interval: 60s
    failure:
      notification: 運用監視に通知する
      recovery: 原因解消後に再実行する
```

正本からの指し方

```asciidoc
image::maintenance.batch.yaml[定期メンテナンス]
batch-index::[]
batch-index::docs/specs/development[scope=node]
batch-index::../../../project/backend/maintenance.batch.yaml[]
```

- `image::` は同じノードの定義を指す。`batch-index::[]` はそのノードの配下のジョブの一覧、`scope=node` はノードを明示した一覧、文書からの相対パスを渡すと正本の外の定義を一覧に加える
- これらの一覧は owldex の batch のプラグインが表に描く。軽い版では描かれないが、同じ書き方で書き、一覧や詳細表を手書きしない

## 最初の定義を作るとき

- まず `rg --files -g '*.batch.yaml'` で既にある定義を探し、あれば書き足す
- なければ、ジョブの責務を持つノード（`docs/specs/<ノード>/`）に [assets/example.batch.yaml](assets/example.batch.yaml) を写して `<名前>.batch.yaml` とし、中身を書き換える。正本の文書から `image::<名前>.batch.yaml[<題>]` で指す

## 正本との関わり

- 正本のノードは責務と独立した要件で分け、利用するノードごとに同じ定義を書かない
- 本番機能と開発・保守専用機能は別ノードに置き、定義は責務を持つ最も適切なノードに置く
- 既存の対応形式を先に探し、再利用できるものを参照する
- 参照する既存定義がない場合だけ付随ファイルを作り、一覧や詳細表は手書きしない
- 正本には確定した仕様を書き、未決定の案や根拠のない値を追加しない
- 定義を変更したら関連する設計と実装の整合性を確認し、検査の指摘を直す

## 定義を探す・確かめる

- ジョブの一覧は `rg -n '^\s*- id:' -g '*.batch.yaml'`、1 つのジョブの詳細は `rg -n -A 30 'id: <ID>$' -g '*.batch.yaml'` で読む
- あるノードの配下に絞るときは、`rg` にそのノードのディレクトリを渡す
- 依存されているジョブは `rg -n '<ID>' -g '*.batch.yaml'` で探す
- `*.batch.yaml` を Edit と Write で書いた直後に、形、依存先、循環、cron の式、タイムゾーンの検査の結果が返るので、見つかった問題を直す。全体はプラグインの `scripts/check.sh` をリポジトリの直下で動かして確かめる（実際のパスはセッションの始めの案内にある）
