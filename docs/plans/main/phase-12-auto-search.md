# 検索を作る

## 開始時の指示

```text
docs/plans/main/phase-12-auto-search.md を読み、検索の設計に沿って owldex-search を作る。
```

## 目的と前提

[検索の設計](../../specs/search/design.adoc)に沿って、文書モデルとコードからの参照から、メモリの上の索引で正本を探す crate `owldex-search` を作る。
MCP の `search` と `refs` のツール、UI の検索欄からは、常駐プロセスと UI を作るフェーズでつなぐ。

## 作業

- 要件の表、逆引きの表、コードからの参照の一覧を作り、1 つのファイルの分だけ作り直せるようにする
- 本文を部分一致で探す。NFKC の正規化に使う crate を選び、[コードの規約](../../specs/code/index.adoc)の crate の表に足す
- 見つかった位置を、正規化する前の元の位置に戻す
- 語の全体と一致したものを先に並べる
- 条件（本文の語、結果の単位、場所、参照先、テストと実装の有無、worktree）と、`-` による除外、`"…"` の語句を、1 行の文字列と、MCP の引数の形の両方から受け付ける
- 日本語と空白で区切る言語の両方で、要件を指すテストで確かめる

## 受け持つ置き場

- `project/core/search/`（新しく作る）
- `project/core/Cargo.toml` のワークスペースの members と依存

## 完了条件

`owldex-search` が検索の設計のすべての条件をテストで満たし、`mise run check`、`mise run test`、`mise run lint` が通っている。
