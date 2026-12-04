# 常駐プロセスと MCP サーバーを作る

## 開始時の指示

```text
docs/plans/main/phase-13-auto-daemon.md を読み、常駐と worktree の設計と Claude Code との統合の設計に沿って、常駐プロセスと MCP サーバーを作る。
```

## 目的と前提

[常駐と worktree の設計](../../specs/workspace/design.adoc)と[Claude Code との統合の設計](../../specs/claude-code/design.adoc)に沿って、リポジトリごとに 1 つ動く常駐プロセスと、それにつなぐ `owldex mcp` を作る。
UI はこの常駐プロセスが配るので、UI より先に作る。
ファイルの見張り方と、常駐プロセスでの検査は、編集の直後の検査を決めるフェーズの結論に従う。

## 作業

- 錠と状態のファイルで、常駐プロセスを 1 つだけ動かす
- MCP サーバーと UI の接続がなくなったら止まる
- worktree の追加と削除に追従し、worktree ごとに文書モデル、コードからの参照、検索の索引を持つ
- MCP のツールを常駐プロセスに取り次ぐ。`search` と `refs` は `owldex-search` につなぐ
- `owldex webui` で常駐プロセスを起動し、既定のブラウザで開く入り口を作る（ページの中身は UI のフェーズで作る）

## 受け持つ置き場

- `project/core/owldex/` の常駐プロセスと MCP サーバーのコード
- 編集の直後の検査と `owldex mv` の作り方は、それを決めるフェーズの結論に従う

## 完了条件

複数の worktree から `owldex mcp` を起動しても常駐プロセスが 1 つだけ動き、MCP の `search` と `refs` が結果を返し、接続がなくなると止まることをテストで確かめ、`mise run check`、`mise run test`、`mise run lint` が通っている。
