# UI を作る

## 開始時の指示

```text
docs/plans/main/phase-14-auto-ui.md を読み、UI の設計に沿って、常駐プロセスが配る UI を作る。
```

## 目的と前提

[UI の設計](../../specs/ui/design.adoc)に沿って、常駐プロセスが localhost で配る UI を作る。
画面の割り付けと動きは、デザインの検討で合意した試作（[デザイン案のキャンバス](https://claude.ai/artifact/LXznEUfL2cLRMq8CkZcfyA)の「案 B 改：動く試作」）に合わせる。

## 作業

- 常駐プロセスの `axum` の待ち受けにある `/` の仮のページを UI のページに置き換え、HTML の外側を `maud` で作る。SSE の `/events` は常駐プロセスのフェーズで作ったもので、`changed`、`tools`、`worktrees` を知らせる
- URL の形と、worktree の名前の付け方を設計どおりにする
- 上の帯（サイドバーの印、パンくずリスト、検索欄、差分の印）、左のサイドバー、本文、右のパネルを作り、開閉と幅の変更に動きを付ける
- 検索欄に `?` だけを入力したときに、[検索の設計](../../specs/search/design.adoc)の条件の書き方と意味の一覧を出す
- 要件の見出しに、設計、テスト、実装の数を印と一緒に出し、テストと実装のコードを右のパネルに開く
- `idiomorph` と `highlight.js` を `project/core/owldex/ui/vendor/` に版を固定して置き、ライセンスの文面を添える
- リンクの横取り、先読み、SSE を受けての取り直しを素の JavaScript で書く
- 描画した文書の上の差分を、`source_locations` と `similar` で作る。`git show <ref>:<パス>` で比べる相手の版を読む
- プラグインの表示を、本文の中、右のパネル、プラグインのページ、付随ファイルのページに置く
- 取捨選択の記録のプラグインに、記録を `about` の指す正本の横に示す表示を足す

## 受け持つ置き場

- `project/core/owldex/` の UI の配信のコードと `ui/`
- `project/plugins/decisions/` の表示
- 常駐プロセスの起動と止まり方は、常駐プロセスのフェーズで作ったものを使う

## 完了条件

このリポジトリの正本を UI で読め、worktree の切り替え、検索、コードの表示、差分の強調、ファイルの変更の反映が動くことを確かめ、`mise run check`、`mise run test`、`mise run lint` が通っている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
