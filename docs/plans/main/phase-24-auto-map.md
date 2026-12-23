# 正本全体の地図を作る

## 開始時の指示

```text
docs/plans/main/phase-24-auto-map.md を読み、作業を進めて、フェーズを閉じる。
```

## 目的と前提

[地図の要件](../../specs/ui/requirements.adoc#ui.map) と [島の場所の要件](../../specs/ui/requirements.adoc#ui.map-stable) を、[地図の設計](../../specs/ui/design.adoc#map) のとおりに作る。
見た目と動きの手本は、git で管理していない `.owldex/prototype/` の試作（`graph.html` が地図と進み具合、`index.html` が一覧）。ブラウザでそのまま開ける。試作は確かめるために急いで書いたものなので、コードは写さず、本体の書き方に合わせて作り直す。

## 作業

- `…/map` のページを足す。経路は `project/core/owldex/src/ui/mod.rs` の `serve` で分けている。点と線の計算は新しいファイルに分ける
- 島の配置を常駐プロセスで計算する。値は試作の `graph.js` の `home` と `world` が、測って選んだもの。ハッシュの計算も含めて同じ場所になるようにする
- 拡大と移動、見出しの出し入れ、点を選んだときの強調と右のパネルを作る。右のパネルは今あるコードのパネルの仕組みに合わせる
- サイドバーの一番上に「全体」を、上の帯に表示の切り替えを足す。まだない「進み具合」と「一覧」は、作ったフェーズで足す
- 正本が変わったときの更新で、拡大の具合と選んだ点を保つ
- 点が 1 つもない正本、ノードが 1 つの正本、キーボードでの操作、狭い画面、明暗の表示を確かめる
- テストに `owldex-test: ui.map` と `owldex-test: ui.map-stable` を付ける

## 受け持つ置き場

- `project/core/owldex/src/ui/`、`project/core/owldex/ui/app.css`、`project/core/owldex/ui/app.js`、`project/core/owldex/tests/ui.rs`

## 完了条件

owldex の正本を地図で開け、島も見出しも重ならず、要件を 1 つ足しても島がほとんど動かない。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
