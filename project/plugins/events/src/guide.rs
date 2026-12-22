use crate::bindings::exports::owldex::plugin::manifest;

// tag::instructions[]
pub const SUMMARY: &str =
    "AsyncAPI とイベント定義で、メッセージ通信やコンポーネント間のイベントを管理する";

// owldex-impl: plugins.events.guide
pub fn instructions() -> manifest::Instructions {
    manifest::Instructions {
        summary: SUMMARY.into(),
        guides: vec![
            manifest::Guide {
                when: "メッセージ通信を設計・実装・変更するとき".into(),
                name: "messaging".into(),
                content: format!("{MESSAGING}\n\n{COMMON}"),
                indexed: true,
            },
            manifest::Guide {
                when: "JavaScript などの内部イベントを設計・実装・変更するとき".into(),
                name: "internal".into(),
                content: format!("{INTERNAL}\n\n{COMMON}"),
                indexed: true,
            },
        ],
        reads: vec![],
    }
}

pub const MESSAGING: &str = r##"サービス間のイベントやメッセージ通信を AsyncAPI で管理する

- WebSocket、メッセージキュー、Pub/Sub などの通信契約に使う
- 既存定義を優先し、新規定義は AsyncAPI 3 系を使う
- 3.0 と 3.1 の基本的な送受信操作と同一ファイル内の参照に対応し、2 系、外部参照、traits、reply、操作を持たないチャネル定義は検査で示す
- 責務を持つノードに `<名前>.asyncapi.yaml` を置き、正本から `image::` で指す
- チャネル、メッセージ、送受信操作、ペイロードを分ける
- 送受信の方向は定義が対象とするアプリケーションを基準に書く
- 発行条件、受信側の責務、順序保証、重複配送、再送などの契約を記述する
- 共通メッセージやスキーマは参照で再利用する
- 保証されていない配送特性を推測で書かない
- 通信契約が変わったら定義を更新し、検査と events の `list`、`show` コマンドで確認する

書き方と分け方
- 独立したアプリケーションや通信の契約境界ごとに分ける
- メッセージの意味とチャネルのアドレスを混同せず、同じメッセージを利用する操作では参照を使う
- ネットワーク越しの通信は AsyncAPI、アプリケーション内部のイベントは内部イベント定義を使う
- ブローカーの実装詳細ではなく、送受信者が依存する契約を優先する

例

```yaml
asyncapi: 3.0.0
info:
  title: 決済イベント
  version: 1.0.0
channels:
  payments:
    address: payments.completed
    messages:
      completed:
        $ref: '#/components/messages/PaymentCompleted'
operations:
  publishPayment:
    action: send
    channel:
      $ref: '#/channels/payments'
    messages:
      - $ref: '#/channels/payments/messages/completed'
components:
  messages:
    PaymentCompleted:
      name: PaymentCompleted
      payload:
        type: object
        required: [orderId]
        properties:
          orderId:
            type: string
```"##;

pub const INTERNAL: &str = r##"アプリケーション内部で共有するイベントの契約を管理する

- 責務を持つノードに `<名前>.events.yaml` を置き、正本から `image::` で指す
- コンポーネント間、モジュール間、公開 JavaScript API など利用側が知る必要のあるイベントを記述する
- イベント名、目的、発火条件、発火元、受信先、ペイロードを明記する
- 同期・非同期（不明なら unknown）を記述し、必要に応じてキャンセル可否、バブリング、発火順序を記述する
- ペイロードには JSON Schema を使う
- 動的な購読者は固定の受信先を捏造せず、購読の契約を説明する
- DOM 標準イベントや内部だけで完結するクリック処理は原則として管理しない
- イベント契約が変わったら定義を更新し、検査と events の `list`、`show` コマンドで確認する

書き方と分け方
- 発火元の責務や公開イベントの契約境界で分け、購読者ごとに同じイベントを書かない
- DOM の標準イベントでも独自の公開契約として意味がある場合だけ記述する
- ネットワークイベントの受信から内部イベントを発火する場合は、別の契約として必要な場合だけ記述し、関係を設計文書で示す
- イベント名は実際の公開名を使い、状態変化や成立した事実と命令を混同しない

例

```yaml
version: 1
events:
  - name: purchaseCompleted
    summary: 決済完了
    emitter: Checkout
    listeners: [Inventory, Notification]
    trigger: 決済が正常に完了したとき
    payload:
      type: object
      required: [orderId]
      properties:
        orderId:
          type: string
    delivery: synchronous
```

```asciidoc
image::payment.asyncapi.yaml[決済メッセージ]
image::browser.events.yaml[ブラウザイベント]
events-index::[]
events-index::docs/specs/development[scope=node]
events-index::../../../project/backend/asyncapi.yaml[]
```"##;

pub const COMMON: &str = r##"共通の書き方
- 正本のノードは責務と独立した要件で分け、利用するノードごとに同じ定義を書かない
- 本番機能と開発・保守専用機能は別ノードに置き、定義は責務を持つ最も適切なノードに置く
- 既存の対応形式を先に探し、再利用できるものを参照する
- 参照する既存定義がない場合だけ付随ファイルを作り、一覧や詳細表は手書きしない
- 正本には確定した仕様を書き、未決定の案や根拠のない値を追加しない
- 定義を変更したら関連する設計と実装の整合性を確認し、検査の指摘を直す
- 専用ページの対象ノードと書き出しの範囲はノードツリーで選ぶ"##;
// end::instructions[]
