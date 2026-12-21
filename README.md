# owldex

owldex は、リポジトリの正本（合意したあるべき姿を書いた仕様）を `docs/specs/` に AsciiDoc で置き、検査、検索、専用の UI での閲覧と差分の確認をできるようにする Claude Code のプラグインです。
AI は普段の作業と同じく grep と Edit で正本を読み書きし、owldex は書いた直後に規約と参照の誤りを知らせます。
人は UI から正本を調べ、worktree ごとの違いを見比べられます。

## 必要なもの

Claude Code だけです。owldex の実行ファイルは、初めて使うときに自分の OS の分だけを GitHub Releases から取得します。

| OS | CPU |
|---|---|
| Linux | x86_64、aarch64 |
| macOS | Intel、Apple シリコン |
| Windows | x64（Arm の Windows でも x64 のエミュレーションで動きます） |

## 入れ方と更新

Claude Code の中で、marketplace を足してからプラグインを入れます。

```text
/plugin marketplace add owo-x-project/owldex
/plugin install owldex@owldex
```

公式のもの以外の marketplace は、既定では自動で更新されません。
`/plugin` の Marketplaces のタブで owldex の marketplace を選んで自動更新を有効にするか、新しい版が出たときに次のコマンドで上げてください。

```sh
claude plugin marketplace update owldex
claude plugin update owldex@owldex
```

## 始め方

使うリポジトリに `docs/owldex.toml` を置き、使う公式のプラグインを宣言します。
公式のプラグインは名前だけを書き、版は書きません。owldex の本体が自分と同じ版を取得します。

```toml
[plugins.plan]

[plugins.decisions]

[plugins.diagram]
```

正本は `docs/specs/` に置きます。
`docs/` の直下に置けるファイルは `owldex.toml` だけです。
直下のディレクトリのうち owldex が扱うのは `specs/` と宣言したプラグインのディレクトリ（`plans/` など）です。正本が参照する静的な図表は `shared/` に置けます。

## 導入を外す・やり直す

`owldex detach --dry-run` で変更内容を確認し、`owldex detach` でプロジェクトから導入物を外します。正本と定義は元の場所に残り、変換した図表は `docs/shared/` から参照します。プロジェクトの `.claude/settings.json` は owldex を止めて軽い版（`owldex-lite` と、使っていた公式プラグインごとの `owldex-lite-<名前>`）を有効にする形になり、軽い版を入れると、POSIX の sh と awk だけで書き方の案内と編集の直後の検査が動きます。Windows では Git Bash が要ります。

導入をやり直すときは `owldex attach` を実行します。軽い版の指定は取り除かれます。外部プラグインの宣言を渡す場合は `owldex attach --config <ファイル>` を使います。取り外し中に編集した文書と静的な図表を引き継ぎます。

## 公式のプラグイン

| 名前 | できること |
|---|---|
| `plan` | AI に書かせる作業計画を `docs/plans/` で管理する |
| `decisions` | 検討して採らなかった案を `docs/decisions/` に積み重ねる |
| `estimate` | 要件ごとの工数を見積もり、見積もり表を書き出す |
| `api` | OpenAPI 3.0 / 3.1 の API 一覧・詳細をノード別に表示し、書き出す |
| `events` | AsyncAPI と内部イベント定義の検査、ノード別一覧、詳細、書き出し |
| `diagram` | D2 で描いた図を正本の中に表示する |
| `pdf` | 正本を PDF に書き出す |
| `batch` | 定期処理と非同期ジョブの契約を YAML で管理する |
| `database` | DBML によるテーブル一覧、詳細、ER 図とノード別書き出し |
| `wiki` | 繰り返し使う手順と、あるべき姿に関わらない知識を `docs/wiki/` に AsciiDoc で置く |

見積もりのプラグインは、使わないなら宣言しないでください。宣言すると、すべての要件に内訳の提案が出ます。

`[plugins.api]` を宣言すると、`*.openapi.yaml` / `*.openapi.json` を正本から参照できます。`api-index::[]` でノード配下の一覧を表示します。専用ページからノードを選び、`owldex export api-xlsx --target docs/specs/platform` のように書き出せます。

`[plugins.database]` を宣言し、`*.schema.dbml` を正本から参照できます。`database-index::[]` で一覧を表示します。`owldex export database-xlsx --target docs/specs/platform` で範囲を指定できます。

## UI の開き方

Claude Code を使っている間は、ステータスラインに UI の URL が出ます。
Claude Code の外からは、リポジトリの中で `owldex webui` を打つとブラウザーで開きます。

## 版を上げたとき

`/reload-plugins` を打つか Claude Code を起動し直すと、新しい版の owldex が使われます。
古い版の常駐プロセスが動いていれば、新しい版のものに入れ替わります。

## ライセンス

`MIT OR Apache-2.0`（[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のどちらかを選べます）。
実行ファイルと公式のプラグインに入れた依存のライセンスの一覧は、それぞれのリリースに添えています。

### イベント契約

`docs/owldex.toml` に `[plugins.events]` を追加すると、ほかのプラグインなしで有効にできます。
AsyncAPI 3.0・3.1 と内部イベント v1 を責務のノードに置き、`image::payment.asyncapi.yaml[決済イベント]` または `events-index::[]` で表示します。
専用ページで対象ノードを選び、Excel、Markdown、元の定義を出力できます。MCP では `events_list`、`events_show` を使用します。

見積もり、API、DB、イベント、バッチの Excel ブックは、それぞれ `estimate-xlsx`、`api-xlsx`、`database-xlsx`、`events-xlsx`、`batch-xlsx` で書き出せます。各ブックの先頭に概要と一覧・詳細へのリンクがあります。 Excel には人が読む名称や説明を載せます。見積もりの大項目・中項目は、それぞれのまとまりの先頭行に表示します。
AsyncAPI 2 系、外部スキーマ参照、traits、reply、チャネルだけの定義は現在未対応です。
