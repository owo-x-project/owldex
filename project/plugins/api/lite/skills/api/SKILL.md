---
name: api
description: OpenAPI の API 定義（*.openapi.yaml、*.openapi.json）で API の契約を設計・実装・変更するときに使う
---

API の契約を OpenAPI で管理する

- 既存の OpenAPI 定義があれば再利用し、同じ定義を正本に書き写さない。`rg --files -g '*.openapi.*' -g '*openapi*.yaml' -g '*openapi*.json'` で先に探す
- 定義がなければ責務を持つノードに `<名前>.openapi.yaml` を置き、正本から `link:<相対パス>[<名前>]` で指す
- 新規定義では OpenAPI 3.1 を使い、既存定義の版は理由なく変更しない
- 各操作に安定した operationId と、利用者から見た目的が分かる summary を付ける
- パラメータ、入出力、必須項目、制約、認証、正常時と異常時のレスポンスを記述する
- ページング、冪等性、競合時の振る舞いなど、利用者に影響する契約を記述する
- 共通スキーマ、認証、エラーレスポンスは components と $ref で再利用する
- 内部関数や実装の細部は記述せず、存在しない操作やレスポンスを推測で追加しない
- サンプルには秘密情報や実際の個人情報を含めない
- API の新設・変更・廃止時は対応する定義を更新し、検査の結果を直す。操作は `rg -n 'operationId: <名前>'` や `rg -n '^  /<パス>'` で探して、設計と実装と合っているかを確かめる

書き方と分け方
- 独立したサービスや API の契約境界ごとに定義を分け、単に操作数が多いという理由で分割しない
- 同じサービス内の機能分類は tags を使い、共通スキーマは再利用する
- 開発用の管理 API と本番用 API は責務と公開範囲が違う場合に別ノード・別定義にする
- バージョンが併存する場合は実際の公開契約に従って分け、利用者から見える変更を曖昧にしない
- HTTP メソッド・ステータスコード・スキーマ制約は意味に合うものを選び、正常系だけに偏らない

例: [assets/example.openapi.yaml](assets/example.openapi.yaml)。正本からは次のように指す

```asciidoc
link:payment.openapi.yaml[決済API]
link:../../../project/backend/openapi.yaml[バックエンドの API]
```

## 定義がまだないとき

1. `docs/specs/` がなければ、本体の Skill `owldex-lite:specs` に従って正本を作る
2. API の契約を受け持つノードを決め、[assets/example.openapi.yaml](assets/example.openapi.yaml) を `docs/specs/<ノード>/<名前>.openapi.yaml` に写し、`info` と `paths` を実際の契約に書き換える
3. そのノードの `design.adoc`（なければ `index.adoc`）の API を説明する節から `link:` で定義を指す

## 検査

定義を Edit と Write で書いた直後に、次のことを確かめた結果が返る。見つかった問題を直す
- `openapi` が 3.0 か 3.1 の版（`3.<0 か 1>.<数>`）であること、`info.title` と `info.version` があること、`paths` があること（3.1 で `components` だけの定義は除く）
- `webhooks`、`callbacks`、文書外への `$ref` を使っていないこと。同じ文書の中への `$ref` の先があること
- API のパスが `/` で始まること、Path Item に操作と `summary`、`description`、`servers`、`parameters` と `x-` の拡張のほかを書かないこと
- operationId が重ならないこと、各操作に `responses` があり、各レスポンスに `description` があること
- パラメータに `in` と `name` があって重ならないこと、path パラメータが `required: true` で、パスの `{名前}` のすべてに path パラメータがあること

YAML はブロックの形と入れ子のない簡単なフローの形だけを読む。アンカーと別名、複数行のフローの形は使わない

## 共通の書き方

- 正本のノードは責務と独立した要件で分け、利用するノードごとに同じ定義を書かない
- 本番機能と開発・保守専用機能は別ノードに置き、定義は責務を持つ最も適切なノードに置く
- 既存の対応形式を先に探し、再利用できるものを参照する
- 参照する既存定義がない場合だけ付随ファイルを作り、一覧や詳細表は手書きしない。一覧や詳細が要るときは定義のファイルを指す
- 正本には確定した仕様を書き、未決定の案や根拠のない値を追加しない
- 定義を変更したら関連する設計と実装の整合性を確認し、検査の指摘を直す
