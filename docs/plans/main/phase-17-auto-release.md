# リリースの仕組みを作り、公開して最初の版を届ける

## 開始時の指示

```text
docs/plans/main/phase-17-auto-release.md を読み、作業を進めて、フェーズを閉じる。
```

## 目的と前提

リリースに要る仕組みを作り、リポジトリを公開し、全 OS で確かめてから最初の版を利用者に届ける。
従う正本は次のとおり。

- [プラグインホストの要件](../../specs/plugin-host/requirements.adoc) の「公式のプラグインは本体と組になる版を使う」と、[プラグインホストの設計](../../specs/plugin-host/design.adoc) の「宣言」「公式のプラグインの組」「置き場」
- [常駐と worktree の要件](../../specs/workspace/requirements.adoc) の「新しい版の本体に入れ替わる」と、[常駐と worktree の設計](../../specs/workspace/design.adoc) の「版の入れ替わり」
- [配布の要件](../../specs/distribution/requirements.adoc) の「全 OS で確かめてから届ける」「同梱したもののライセンスを示す」と、[配布の設計](../../specs/distribution/design.adoc) の「リリース」「リリースの確認」
- [コードの規約](../../specs/code/index.adoc) の「リポジトリの直下に置くものを少なく保つ」「main に push するたびに CI を動かす」「出す前の公式プラグインはパスで宣言して試す」

Linux 向けの musl の静的なビルドは、`ring` のために musl 向けの C コンパイラ（`x86_64-unknown-linux-musl-gcc` など）を `CC_<ターゲット>` とリンカーに渡せばできることを、手元で確かめてある。
`.claude-plugin/marketplace.json` は置いてある。
Claude Code の公式以外の marketplace は既定で自動更新されず、更新は `plugin.json` の `version` が変わったときだけ届く。
非公開のリポジトリの Releases は認証なしでは取得できないので、Releases から取れることは公開した後に確かめる。

## 作業

公開の前に手元で行う。

- 本体に公式のプラグインの組の版の一覧を持たせ、版を書かない公式の宣言を読み、取得元の記録を `version` の欄で比べる。テストの fixture と、そのテストを直す
- `daemon.json` に版を書き、MCP サーバーと `owldex webui` がつなぐ前に比べ、常駐プロセスが古ければ `/api/shutdown` で止めて起動し直す。止まる常駐プロセスは `next-version` を残し、それより古い常駐プロセスは立たない。テストを書く
- 版の番号とチェックサムを、リリースから取って書き込む mise のタスクを作る
- Actions のワークフローを書く。普段の CI、`plugin-<名前>-v<版>` と `v<版>` のタグでのビルドとリリースへの載せ方、依存のライセンスの一覧づくり（crate は `cargo-about` など、Go のモジュールも同様の道具）、リリースの確認。まだ動かさない
- `LICENSE-MIT` と `LICENSE-APACHE` を置き、本体と公式プラグインの `license` を `MIT OR Apache-2.0` にする
- 図のアイコンの `docs/shared/icons/` の `developer.svg`、`browser.svg`、`git.svg`、`github.svg` の出典をたどる。D2 のアイコンのサイト（icons.terrastruct.com）には利用条件が書かれていない。条件がはっきりしなければ、条件の分かるアイコンに差し替える。GitHub のロゴは GitHub の商標の決まりにも従う
- `README.md` を日本語で書く。構成は次のとおり
  - owldex とは（数行）
  - 必要なもの（Claude Code だけ、対応する OS と CPU）
  - 入れ方と更新（`/plugin marketplace add owo-x-project/owldex`、`/plugin install owldex@owldex`、自動更新を有効にするか `claude plugin update owldex@owldex` で上げる）
  - 始め方（`docs/owldex.toml` の置き方と公式の宣言の例、`docs/` の直下には owldex が扱うものしか置けないこと）
  - 公式のプラグイン（5 つの一覧と一言。見積もりのプラグインは、使わないなら宣言しないこと。宣言すると、すべての要件に内訳の提案が出る）
  - UI の開き方（ステータスラインの URL と `owldex webui`）
  - 版を上げたとき（`/reload-plugins` か起動し直しで新しい版になり、古い常駐プロセスは入れ替わる）
  - ライセンス（`MIT OR Apache-2.0`、依存のライセンスの一覧はリリースに添えている）
- owldex 以外のリポジトリで、手元でビルドした wasm を git が無視する場所に写してパスで宣言し、公式プラグインを通して使う。README のとおりに進められるかをユーザーと一緒に見る

公開して届ける。

- リポジトリを公開する。公開する操作の直前に、AskUserQuestion であらためてユーザーの了承を得る
- 普段の CI を回し、macOS と Windows で見つかった問題を直す
- 公式プラグインと本体にタグを付けてリリースに載せ、mise のタスクで書き込んだブランチで、リリースの確認を通す
- Linux の手元で GitHub の marketplace から入れ、本物の Claude Code でフック、MCP、UI が動くことを確かめる
- 書き込みのコミットを main に入れる

## 受け持つ置き場

- `project/` の全体、`.github/`、`.mise.toml`、`README.md`、`LICENSE-MIT`、`LICENSE-APACHE`、`docs/shared/icons/`
- 正本の `docs/specs/plugin-host/`、`docs/specs/workspace/`、`docs/specs/distribution/`、`docs/specs/code/`
- ほかのフェーズはない

## 完了条件

最初の版が GitHub Releases に載り、全 OS のリリースの確認を通り、書き込みのコミットが main に入って、marketplace から入れた Claude Code で owldex が動く。
作業で分かった事実が正本に、採らなかった案が取捨選択の記録に書かれている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
