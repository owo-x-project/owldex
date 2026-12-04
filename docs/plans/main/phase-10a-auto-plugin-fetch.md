# プラグインの取得を作る

## 開始時の指示

```text
docs/plans/main/phase-10a-auto-plugin-fetch.md を読み、プラグインホストの設計の「宣言」「取得」「置き場」に沿って、公式と URL のプラグインの取得を作る。
```

## 目的と前提

今は `path` のほかの宣言を書くと読み込みの誤りになる。[プラグインホストの設計](../../specs/plugin-host/design.adoc)の「宣言」「取得」「置き場」に沿って、公式の版と URL の宣言から wasm を取得して読み込めるようにする。
起動時のフックの `owldex hook session-start` はまだないので、このフェーズで作り、プラグインを先に取得する働きだけを入れる（[Claude Code との統合の設計](../../specs/claude-code/design.adoc)の「フック」）。実行ファイルを MCP サーバー用の置き場に置く働きは、配布の仕組みと一緒に作るので入れない。
公式のプラグインが実際に GitHub Releases から取れるかは、リポジトリを公開する前の CI で確かめる。

## 作業

- `ureq` を `owldex-plugin-host` の依存に足し、リダイレクトをたどり、プロキシの環境変数を使い、証明書を OS の証明書ストアで確かめる設定にする。musl の静的なビルドで動くことを確かめる
- 公式の版から GitHub Releases の URL を組み立てる
- `<名前>.manifest.json` に取得元を記録し、記録が宣言と合えば通信せずに置いたものを使い、違えば取得し直してコンパイルし直す
- 接続できない、200 のほかの状態、60 秒の時間切れを、名前、URL、原因を入れた読み込みの誤りにする。途中まで取ったファイルを残さない
- `owldex hook session-start` を作り、メインの worktree の宣言のプラグインの取得とコンパイルを済ませる。失敗しても止まらず、`systemMessage` でユーザーに示す
- テストの中で標準ライブラリの `TcpListener` でローカルの HTTP サーバーを立て、URL の取得、取り直さないこと、宣言が変わったときの取り直し、リダイレクト、失敗の扱いを、要件を指すテストで確かめる。公式の URL の組み立ては単体のテストで確かめる

## 受け持つ置き場

- `project/core/plugin-host/` とそのテスト
- `project/core/owldex/` の `hook session-start` のサブコマンドとそのテスト
- `project/core/Cargo.toml` の依存
- WIT（`project/plugins/wit/plugin.wit`）は変えない

## 完了条件

URL の宣言からプラグインを取得して読み込み、取得済みなら通信しないこと、宣言を変えたら取り直すこと、失敗が読み込みの誤りになること、`owldex hook session-start` が先に取得することをテストで確かめ、`mise run check`、`mise run test`、`mise run lint` が通っている。
