---
name: diagram
description: docs/specs/ の正本に図を描く・直すとき（D2 の図と、そこから作る SVG）に使う。構成図、配置図、シーケンス図、フロー図、状態遷移図、システムの境界の図を描くときに使う
---

図の元は D2 で書き、正本からは D2 から作った SVG を `image::` で指す。D2 のファイルが図の正本で、SVG は D2 から作り直すものとして扱う。

## 置き場

- D2 のファイルは、使う正本と同じディレクトリに `<名前>.<図の種類>.d2` で置く。図の種類は `context`、`component`、`deployment`、`sequence`、`flow`、`state` のどれか
- SVG は `docs/shared/` の下に、`docs/specs/` からの D2 のパスと同じ形で、拡張子だけを `.svg` にして置く（例: `docs/specs/commerce/commerce.component.d2` の SVG は `docs/shared/commerce/commerce.component.svg`）
- 正本からは SVG を相対パスの `image::` で指す
- すでにある図を直すときは、`docs/specs/` を `rg '<名前>\.<図の種類>'` で探して、D2 と SVG の両方を見つけてから直す。D2 がなく SVG しかない図は、SVG の中身から D2 を書き起こして D2 の置き場に置き、以後は D2 を直す

## SVG を作る

D2 を直したら、同じ変更で SVG を作り直す。D2 だけを直して SVG を古いままにしない。

```sh
d2 --dark-theme 200 --layout tala docs/specs/commerce/commerce.component.d2 docs/shared/commerce/commerce.component.svg
```

- TALA が入っていなければ `--layout elk` を使う。D2 の中に `layout-engine` を書いた図は、`--layout` を付けない
- `--dark-theme 200` は、暗い表示でも読めるように足す。D2 の中に `dark-theme-id` を書いた図は付けない
- `d2` が入っていなければ、SVG を作らずに、`d2` を入れるか、手元で作り直すようユーザーに伝える。D2 の変更は残す
- `d2` が入っていれば、作る前に `d2 validate <D2 のファイル>` で構文を確かめる

## 書き方

- 構成・境界・依存・処理順序・分岐・状態遷移を文章だけで把握しにくい箇所には、目的に合う図を置く
  - `context`: システムの境界と利用者・外部サービスとの関係。ルートの architecture.adoc に置く
  - `component`: 構成要素の責務・依存・サービス間の関係。すべての architecture.adoc に置く
  - `deployment`: 実行環境、ネットワーク、プロセスの配置
  - `sequence`: API、認証、非同期通信など、参加者間のやり取りと実行順序
  - `flow`: 業務・処理の手順と条件分岐
  - `state`: 状態、遷移の条件、ライフサイクル
- 説明対象の節に図を置き、全体像と詳細は分ける。要素の責務と線の意味が分かる名前を付け、同じ関係を無意味に重複させない。属性や条件の比較には表を使う
- 構成図と配置図は平らに並べない。境界（クラウド、リージョン、ネットワーク、サブネット、システムの境界）は囲みの入れ子で表す。同じ層の要素は `grid-rows` と `grid-columns` で縦横にそろえる。名前の要らない、並べるだけの入れ物は、枠と塗りを透明にする
- 利用者、入口、アプリ、データの順に、一方向に並べる。AZ などの冗長な組は、同じ形を横に並べる
- AWS・GCP・Azure の構成図と、システムの境界の図（context と component）は、先にサンプルを読み、サンプルの枠のクラスと並べ方に合わせる
  - [references/sample-aws-web.md](references/sample-aws-web.md): AWS の Web 3 層
  - [references/sample-aws-serverless.md](references/sample-aws-serverless.md): AWS のサーバーレス
  - [references/sample-gcp-web.md](references/sample-gcp-web.md): GCP の Web 3 層
  - [references/sample-gcp-serverless.md](references/sample-gcp-serverless.md): GCP のサーバーレス
  - [references/sample-azure-web.md](references/sample-azure-web.md): Azure の Web 3 層
  - [references/sample-azure-serverless.md](references/sample-azure-serverless.md): Azure のサーバーレス
  - [references/sample-system.md](references/sample-system.md): クラウドに依らないシステムの境界（context と component）
- クラウドの構成図では、各社の作法の枠の色を、サンプルのクラスで直に書く。直に書くのは枠の色だけにして、塗りは書かない。塗りはテーマの色に任せて、明暗のどちらでも読めるようにする
- クラウドの構成図のサービスは、枠と塗りを透明にした箱に置き、アイコンを上、名前を下にする
- 構成図・配置図・システムと外部との関係を示す図では、要素を直感的に識別できるよう積極的にアイコンを使う。AWS・GCP・Azure・Cloudflare の基盤や個別サービス、ミドルウェア、SaaS には製品固有のアイコンを優先する
- AWS・GCP・Azure のアイコンは、各社の公式の配布物から要るものを取り出し、`docs/shared/icons/<クラウド>/` に置いて相対パスで指す。取得元と版は、同じ場所の `README.md` に書く。暗い表示でも見えるよう、色の付いた正方形のサービスのアイコンを優先する
- そのほかのアイコンは D2 の公式一覧（https://icons.d2lang.com/）から探し、なければ提供元の公式画像や役割に合う汎用アイコンを使う。実在する URL を確かめ、推測で書かない
- アイコンは D2 の `icon:` で指定し、サービス名・役割を併記する。明暗どちらの表示でも識別できるものを選び、装飾だけのアイコンは使わない
- オフラインでの閲覧や書き出しが必要な場合は、利用条件を確認した画像を `docs/shared/icons/` などに保存して再利用する
- 取り込むだけの D2 のファイルと、アイコンなどの画像は `docs/specs/` の外に置き、相対パスで指す。git が無視するファイルは使わない
- 配置の処理は TALA を既定にして、線を直角に引く。`layout-engine` は、ほかの処理がどうしても要るときだけ書く
- 原則として色とテーマを指定せず（クラウドの構成図の枠の色を除く）、役割に合う形を使う（人、データの円柱、分岐のひし形、手順・文書など）。既定の配色は明暗の表示で役割を区別する。色だけで意味を伝えない

## 例

`docs/specs/commerce/architecture.adoc` の中で図を示す

```asciidoc
image::../../shared/commerce/commerce.component.svg[決済の構成]
```

`docs/specs/commerce/commerce.component.d2`

```d2
customer: 利用者 {shape: person}
checkout: 決済 {
  api: 決済の API
  db: 注文 {shape: cylinder}
  api -> db: 注文を書く
}
psp: 決済代行
customer -> checkout.api: 注文を支払う
checkout.api -> psp: 与信を取る
```

## 検査

D2、SVG、正本を書いた直後に、次の検査の結果が返るので、見つかった問題を直す。

- すべての `architecture.adoc` が `component` の図を、ルートの `architecture.adoc` が `context` の図を示していること
- `docs/specs/` の `<名前>.<図の種類>.d2` に SVG があること。git の作業中の変更で、D2 を直したのに SVG を直していないことがないこと
- `d2` が入っていれば、D2 のファイルが `d2 validate` を通ること
