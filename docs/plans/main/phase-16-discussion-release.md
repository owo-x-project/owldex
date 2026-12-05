# リリースの手順と公開の前の確認を決める

## 開始時の指示

```text
docs/plans/main/phase-16-discussion-release.md を読み、何を決めるかをユーザーと確かめてから、案を示して話し合う。
```

## 目的と前提

リポジトリを公開して、GitHub Releases から実行ファイルと公式のプラグインを配る前に、出し方と確かめ方を決める。
公開するまで GitHub Actions は使わない。
Linux 向けの musl の静的なビルドは、`ring` のために musl 向けの C コンパイラ（`x86_64-unknown-linux-musl-gcc` など）を `CC_<ターゲット>` とリンカーに渡せばできることを、手元で確かめてある。

決めること:

- 実行ファイルと公式のプラグインの wasm をビルドして GitHub Releases に載せる手順と、版の番号とチェックサムを書き込む手順。書き込む先は、起動スクリプト（`project/claude-code/bin/owldex` の `version=` と `sha256_<ターゲット>=`、`owldex.cmd` の `OWLDEX_VERSION` と `OWLDEX_SHA256`）、`project/claude-code/.claude-plugin/plugin.json` の `version`、`project/claude-code/.mcp.json` の `command` の版
- 公開の前に CI で確かめること。Windows と macOS で動くこと、公式のプラグインが実際に GitHub Releases から取得できること
- Claude Code のプラグインとして入れる手順（marketplace の置き方）と、それを公開の前に通して確かめる方法
- 公開するときにリポジトリに置くもの。README、owldex 自身のライセンス、同梱しているもの（highlight.js、idiomorph、依存の crate、公式のプラグインのフォント、owldex 自身の図のアイコン）のライセンスの表示。図のアイコンは D2 のアイコンのサイト（icons.terrastruct.com）から取った `docs/shared/icons/` の `developer.svg`、`browser.svg`、`git.svg`、`github.svg` で、それぞれの利用条件を確かめる
- `docs/owldex.toml` の公式のプラグインの宣言を、手元でビルドした wasm を指す形から、公開した版を取得する形に切り替える時機
- 本体と公式のプラグインの版の組み合わせ。プラグインの口（`owldex:plugin/host`）を変えると、古い本体は新しいプラグインを読み込めず、宣言したプラグインがまるごと使えなくなる（MCP のツールと指示文からも消え、`check` だけが「読み込めない」と示す）
- 版の違う常駐プロセスにつないだときの扱い。常駐プロセスは使われなくなってから 10 秒で止まるので、その間に Claude Code を起動し直すと、新しい MCP サーバーが古い版の常駐プロセスにつながり、古い本体とプラグインが使われ続ける。同じリポジトリでほかの Claude Code が開いているときも同じで、版を上げても古い常駐プロセスが残る
- 公開の前に、公式のプラグインをほかのリポジトリで試す手段。owldex 以外のリポジトリで通して使ったときは、手元でビルドした wasm を取得済みの場所に写して代用した。取得済みの公式のプラグインは、wasm を置き換えても、コンパイル済みのキャッシュと記録した manifest がそのまま使われるので、作り直しを手で行った
- 導入の手引き（README）に書くこと。`docs/` の直下に owldex が扱わないファイルを置けないこと。見積もりのプラグインは、使わないなら宣言しないこと（宣言すると、すべての要件に内訳の提案が出る）
- 作るフェーズと確かめるフェーズをどう切るか

## 完了条件

リリースの手順と公開の前の確認にユーザーが合意し、その結論が正本に、採らなかった案が取捨選択の記録に書かれ、作るフェーズと確かめるフェーズが作業計画に足されている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
