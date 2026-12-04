# 常駐プロセスと MCP サーバーを作る

## 開始時の指示

```text
docs/plans/main/phase-13-auto-daemon.md を読み、常駐と worktree の設計と Claude Code との統合の設計に沿って、常駐プロセスと MCP サーバーを作る。
```

## 目的と前提

[常駐と worktree の設計](../../specs/workspace/design.adoc)と[Claude Code との統合の設計](../../specs/claude-code/design.adoc)に沿って、リポジトリごとに 1 つ動く常駐プロセスと、それにつなぐ `owldex mcp` を作る。
UI はこの常駐プロセスが配るので、UI より先に作る。

## 作業

- 錠と状態のファイルで、常駐プロセスを 1 つだけ動かす
- MCP サーバーと UI の接続がなくなったら止まる
- worktree の追加と削除に追従し、worktree ごとに文書モデル、コードからの参照、検索の索引を持つ
- [常駐と worktree の設計](../../specs/workspace/design.adoc)の「ファイルの見張り」に沿って、git が無視していないファイルがあるディレクトリだけを `notify` と `notify-debouncer-mini` で見張る
- 変わったファイルだけを読み直し、文書モデル全体を検査し直す。プラグインの検査は見る範囲にかかったときだけ呼ぶ
- `owldex hook post-edit` に、常駐プロセスが動いていれば `daemon.json` のポートの HTTP にパスを送って検査を頼む形を足す。常駐プロセスは見張りを待たずにそのファイルを読み直す
- MCP の `mv` のツールを、常駐プロセスでノードを移す処理につなぐ
- MCP のツールを常駐プロセスに取り次ぐ。`search` と `refs` は `owldex-search` につなぐ
- `owldex webui` で常駐プロセスを起動し、既定のブラウザで開く入り口を作る（ページの中身は UI のフェーズで作る）

## 受け持つ置き場

- `project/core/owldex/` の常駐プロセスと MCP サーバーのコード
- `owldex hook post-edit` と、ノードを移す処理は、その前のフェーズで作ったものを使う

## 完了条件

複数の worktree から `owldex mcp` を起動しても常駐プロセスが 1 つだけ動き、MCP の `search` と `refs` と `mv` が結果を返し、ファイルの変更と編集の直後のフックの頼みで検査の結果が変わり、接続がなくなると止まることをテストで確かめ、`mise run check`、`mise run test`、`mise run lint` が通っている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
