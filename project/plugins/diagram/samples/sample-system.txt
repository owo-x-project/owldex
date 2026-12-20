クラウドに依らないシステムの境界の図のサンプル。`context` はシステムを 1 つの箱にして、利用者と外部のサービスとの関係を示す。`component` はシステムの中の構成要素と、その依存を示す
- `context` はルートの `architecture.adoc` に、`component` はすべての `architecture.adoc` に置く
- 名前と要素を自分のシステムに合わせて直す。既定の見た目で描くので、枠のクラスも色も書かない
- 囲みの中と外を結ぶ線が多い図は、grid で並べずに配置を TALA に任せる。grid で並べると、線が囲みの中を横切って読みにくくなる
- 外部のサービスに製品があるときは、製品のアイコンを `icon:` で足す

システムと外部との関係

`docs/specs/<名前>.context.d2`

```d2
direction: right

users: 利用者 {shape: person}
admin: 運用者 {shape: person}

system: 受注システム

payment: 決済代行\n外部のサービス
mail: メール配信\n外部のサービス

users -> system: 注文する
admin -> system: 商品を登録する
system -> payment: 与信を取る
system -> mail: 確認のメールを送る
```

構成要素と依存

`docs/specs/<名前>.component.d2`

```d2
direction: right

users: 利用者 {shape: person}

system: 受注システム {
  web: 画面\nブラウザーで動く
  api: API\n注文を受け付ける
  db: 注文 {shape: cylinder}
  queue: 後回しの処理 {shape: queue}
  worker: 後処理\n確認のメールを送る
}

payment: 決済代行\n外部のサービス
mail: メール配信\n外部のサービス

users -> system.web: 操作する
system.web -> system.api: 注文を送る
system.api -> system.db: 注文を書く
system.api -> system.queue: 後処理を積む
system.queue -> system.worker
system.worker -> system.db: 状態を書く
system.api -> payment: 与信を取る
system.worker -> mail: メールを送る
```
