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
- [Claude Code との統合の設計](../../specs/claude-code/design.adoc)の「指示文とリソース」のとおりに、MCP サーバーの指示文を本体と有効なプラグインの要約とインデクスにし、書き方をリソース（`resources/list` と `resources/read`）で出す。正本の規約の文書をビルドのときに埋め込み、`owldex://guide/conventions` で出す。本体の分が 1,000 文字に収まることをテストで確かめる
- WIT の `manifest` の AI 向けの指示文を、要約と書き方の並び（何をするときに読むか、名前、中身）に変え、プラグインの分が 300 文字を超えたときと、11 個以上のプラグインを宣言したときを誤りにする。作業計画と取捨選択の記録のプラグインを新しい形に直す
- MCP サーバーが、つないだときに受け取ったツールの一覧、指示文、リソースの一覧を返し続けるようにし、`notifications/tools/list_changed` と SSE の `tools` の知らせを外す
- `owldex hook post-edit` で問題を返すとき、問題を出した本体かプラグインのインデクスの組を添える
- Claude Code の中で、AI がリソースを読む道具を最初から使えるか、ツールを探してから使う形かを実物で確かめる
- Linux で、起動スクリプトの取得、チェックサムが合わないとき、置き場、片付けを、ローカルの HTTP サーバーを使ったテストで確かめる。Windows と macOS の分は実機で確かめない

## 受け持つ置き場

- `.claude-plugin/` と `claude-code/`
- `project/core/owldex/` の `hook session-start`、`hook post-edit`、MCP サーバー、常駐プロセスのツールと指示文とリソース、それらのテスト
- `project/core/plugin-host/` の manifest の読み込み
- WIT（`project/plugins/wit/plugin.wit`）の `manifest` の AI 向けの案内
- `project/plugins/plan/` と `project/plugins/decisions/` の AI 向けの案内

## 完了条件

このリポジトリを marketplace として Claude Code に入れ、手元でビルドした実行ファイルで MCP サーバーとフックが動くことを確かめ、起動スクリプトのテストと、`mise run check`、`mise run test`、`mise run lint` が通っている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
