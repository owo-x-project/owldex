---
name: api
description: OpenAPI の API 定義（*.openapi.yaml、*.openapi.json）を設計・実装・変更するときに使う
---

API の契約を OpenAPI で管理する

- 既存の OpenAPI 定義があれば再利用し、同じ定義を正本に書き写さない
- 定義がなければ責務を持つノードに `<名前>.openapi.yaml` を置き、正本から `image::` で指す
- 新規定義では OpenAPI 3.1 を使い、既存定義の版は理由なく変更しない
- 各操作に安定した operationId と、利用者から見た目的が分かる summary を付ける
- パラメータ、入出力、必須項目、制約、認証、正常時と異常時のレスポンスを記述する
- ページング、冪等性、競合時の振る舞いなど、利用者に影響する契約を記述する
- 共通スキーマ、認証、エラーレスポンスは components と $ref で再利用する
- 内部関数や実装の細部は記述せず、存在しない操作やレスポンスを推測で追加しない
- サンプルには秘密情報や実際の個人情報を含めない
- API の新設・変更・廃止時は対応する定義を更新し

書き方と分け方
- 独立したサービスや API の契約境界ごとに定義を分け、単に操作数が多いという理由で分割しない
- 同じサービス内の機能分類は tags を使い、共通スキーマは再利用する
- 開発用の管理 API と本番用 API は責務と公開範囲が違う場合に別ノード・別定義にする
- バージョンが併存する場合は実際の公開契約に従って分け、利用者から見える変更を曖昧にしない
- HTTP メソッド・ステータスコード・スキーマ制約は意味に合うものを選び、正常系だけに偏らない

例

```asciidoc
image::payment.openapi.yaml[決済API]
api-index::[]
api-index::docs/specs/development[scope=node]
api-index::../../../project/backend/openapi.yaml[]
```

```yaml
openapi: 3.1.0
info:
  title: 決済API
  version: 1.0.0
paths:
  /payments/{id}:
    get:
      operationId: getPayment
      summary: 決済を取得する
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
      responses:
        '200':
          description: 取得成功
        '404':
          description: 決済が存在しない
```

共通の書き方
- 正本のノードは責務と独立した要件で分け、利用するノードごとに同じ定義を書かない
- 本番機能と開発・保守専用機能は別ノードに置き、定義は責務を持つ最も適切なノードに置く
- 既存の対応形式を先に探し、再利用できるものを参照する
- 参照する既存定義がない場合だけ付随ファイルを作り、一覧や詳細表は手書きしない
- 正本には確定した仕様を書き、未決定の案や根拠のない値を追加しない
- 定義を変更したら関連する設計と実装の整合性を確認する
