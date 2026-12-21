---
name: database
description: DBML の DB 定義（*.schema.dbml）を設計・実装・変更するときに使う
---

データベースの構造を DBML で管理する

- 既存スキーマを先に調べ、既存の DBML があれば参照する
- SQL や ORM しかない場合は別の正本として無条件に転記せず、どちらを正本とするか決める
- 新規設計では責務を持つノードに `<名前>.schema.dbml` を置き、正本から `image::` で指す
- 使用する DB 製品、スキーマ、テーブルとカラムの物理名、用途を記述する
- データ型、長さ、NULL の許容、デフォルト、主キー、一意性、外部キー、インデックスを設計に合わせて記述する
- テーブルとカラムの意味は Note や note で説明する
- 物理的な参照制約は Ref で示し、論理的な関係と混同しない
- 削除時の動作、データの整合性、制約を明確にする
- DBML で表現できない製品固有の仕様は設計文書に記述する
- テーブルやマイグレーションを変更したら対応する定義も更新し

書き方と分け方
- 物理的な DB や独立したデータ所有境界で分ける
- 同じ DB の関連するテーブルは参照関係を把握できる単位でまとめ、テーブルごとに無意味にファイルを分けない
- 別サービスのテーブルを参照するだけならコピーせず、境界を設計文書で説明する
- 型や制約は実際の DB 製品に合わせ、推測で外部キーやインデックスを追加しない
- ER 図は DBML から生成し、同じ関係を D2 で手書きしない

例

```dbml
Project commerce {
  database_type: 'PostgreSQL'
}

Table users {
  id bigint [pk, increment]
  email varchar(255) [not null, unique, note: 'メールアドレス']

  Note: '利用者'
}

Table orders {
  id bigint [pk, increment]
  user_id bigint [not null]
  status varchar(32) [not null]

  Note: '注文'

  indexes {
    user_id
  }
}

Ref: orders.user_id > users.id
```

```asciidoc
image::commerce.schema.dbml[注文DB]
database-index::[]
database-index::docs/specs/development[scope=node]
database-index::../../../project/backend/schema.dbml[]
```

共通の書き方
- 正本のノードは責務と独立した要件で分け、利用するノードごとに同じ定義を書かない
- 本番機能と開発・保守専用機能は別ノードに置き、定義は責務を持つ最も適切なノードに置く
- 既存の対応形式を先に探し、再利用できるものを参照する
- 参照する既存定義がない場合だけ付随ファイルを作り、一覧や詳細表は手書きしない
- 正本には確定した仕様を書き、未決定の案や根拠のない値を追加しない
- 定義を変更したら関連する設計と実装の整合性を確認する
