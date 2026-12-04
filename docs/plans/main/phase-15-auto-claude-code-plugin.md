# Claude Code プラグインと起動スクリプトを作る

## 開始時の指示

```text
docs/plans/main/phase-15-auto-claude-code-plugin.md を読み、配布の設計と Claude Code との統合の設計に沿って、Claude Code プラグインと起動スクリプトを作る。
```

## 目的と前提

[配布の設計](../../specs/distribution/design.adoc)と[Claude Code との統合の設計](../../specs/claude-code/design.adoc)に沿って、owldex を Claude Code プラグインとして入れられる形にする。
置き場は[コードの規約](../../specs/code/index.adoc)の `.claude-plugin/marketplace.json` と `claude-code/` による。
`owldex hook session-start` はプラグインの取得のフェーズで作ったものに、実行ファイルを MCP サーバー用の置き場に置く働きを足す。
リポジトリを公開するまで GitHub Releases はないので、起動スクリプトの取得は、ローカルの HTTP サーバーで確かめる。起動スクリプトに書き込む版の番号とチェックサムは、リリースの手順で書き込む。

## 作業

- `.claude-plugin/marketplace.json` と、`claude-code/` の Claude Code プラグインの定義を置く
- `claude-code/bin/` に sh の `owldex` と cmd の `owldex.cmd` を置き、ターゲットの判定、取得、チェックサムの確認、置き場、古い版の片付けを作る
- フックの定義（`session-start` と `post-edit`）と MCP サーバーの宣言を置く
- `owldex hook session-start` に、実行ファイルを MCP サーバー用の置き場に置き、新しく置いたときにつなぎ直すよう示す働きを足す
- skill を置き、[Claude Code との統合の要件](../../specs/claude-code/requirements.adoc)の「skill」のとおりに正本の書き方を AI に示す
- Linux で、起動スクリプトの取得、チェックサムが合わないとき、置き場、片付けを、ローカルの HTTP サーバーを使ったテストで確かめる。Windows と macOS の分は実機で確かめない

## 受け持つ置き場

- `.claude-plugin/` と `claude-code/`
- `project/core/owldex/` の `hook session-start` とそのテスト
- WIT（`project/plugins/wit/plugin.wit`）は変えない

## 完了条件

このリポジトリを marketplace として Claude Code に入れ、手元でビルドした実行ファイルで MCP サーバーとフックが動くことを確かめ、起動スクリプトのテストと、`mise run check`、`mise run test`、`mise run lint` が通っている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
