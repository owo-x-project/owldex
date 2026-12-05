# PDF のプラグインを作り、owldex 自身の正本を書き出して確かめる

## 開始時の指示

```text
docs/plans/main/phase-15ga-auto-pdf-plugin.md を読み、本体の口と PDF のプラグインを作って owldex 自身の正本を PDF に書き出し、見た目をユーザーと一緒に見て整えてから、フェーズを閉じる。
```

## 目的と前提

[PDF](../../specs/plugins/pdf/index.adoc)の要件と、[構成](../../specs/architecture.adoc)の技術の選定（Typst で組み、Noto Sans JP の Regular と Bold、DejaVu Sans Mono を同梱する）に従って、PDF の公式プラグインを作る。
ほかのプラグインの表示を受け取る口と、書き出す対象を渡す口は、[プラグインホストの設計](../../specs/plugin-host/design.adoc)の「ほかのプラグインの表示」と「書き出し」、[Claude Code との統合の設計](../../specs/claude-code/design.adoc)のとおりに本体に足す。

作り方を決めたときの試作で、次のことを確かめた。

- Typst 0.15.1 を wasm32-wasip2 のコンポーネントにし、Noto Sans JP の Regular と Bold を埋め込んだ wasm は 49.1 MB、可変フォントを埋め込んだものは 49.5 MB、フォントを埋め込まないものは 30.2 MB だった。Typst の同梱フォントを全部入れると約 10 MB 増える
- コンパイル済みのキャッシュは約 82 MB で、初回のコンパイルは並列で約 1 秒、キャッシュの読み込みは約 0.02 秒だった
- 図のない 7 ページの文書を、wasm の中で初回約 85 ms で PDF にできた
- 図のプラグインが書き出した今の構成図の SVG（TALA の配置、アイコン入り）は、Typst の `image` でそのまま PDF に入り、日本語もアイコンも描けた。ただしこれはネイティブで確かめたもので、wasm の中で図を入れて組むことは確かめていない
- 可変フォントでは、SVG の中の字に既定の太さ（100）しか使われなかった。静的な Regular と Bold にし、D2 の SVG の `.text` と `.text-bold` のフォントの名前を Noto Sans JP（太字は `font-weight:700`）に書き換えると、本家の D2 と同じ太さになった
- D2 の SVG は、フォントの名前を書き換えないと、日本語の字は文書のフォントに落ちるが、英字だけの名前は文書のフォントの並びの先頭の欧文フォントで描かれた
- SVG の暗い表示の色の切り替えは、Typst では使われず、明るい色で描かれた

## 作業

- WIT に、書き出す対象のパスを `exporter` の `build` に渡す引数と、ほかのプラグインの表示を受け取る `host` の関数を足し、本体と既存の公式プラグインを合わせる
- `owldex export` に `--target` を、MCP の `export` のツールに `target` を足す
- `host` から受け持つプラグインの `render` を呼び、呼ばれた側がさらに呼んだら誤りを返す仕組みを本体に作る
- `project/plugins/pdf/` に Rust で PDF のプラグインを作る。`manifest` と `exporter` を実装する
- 文書モデルを JSON にし、同梱の Typst のテンプレートで、表紙、目次、本文、要件、表、ソース、相互参照を組む
- 付随ファイルとブロックのマクロの位置に、受け持つプラグインの表示（図、表、注、誤りの説明）を入れる。図の SVG のフォントの名前を書き換える
- 書き出す対象（全体、ノード、文書）とファイルの名前を要件のとおりにする
- wasm の中で図を入れて組めることと、wasm の大きさと書き出しにかかる時間を確かめる
- 本体のテストと、本体から読み込んで書き出すテストを足す。テストから要件を `owldex-test:` で指す
- ビルドの手順をそろえ、`docs/owldex.toml` にパスで宣言する。Noto Sans JP と DejaVu Sans Mono のライセンスの文面をプラグインと一緒に置く
- owldex 自身の正本の全体と、ノードと文書を対象にした PDF を書き出し、ユーザーと一緒に見て、余白、文字の大きさ、色、表と図の収まりなどを整える
- 見つけた食い違いを、正本と実装で直す。方向の決まっていないものはユーザーと相談する

## 受け持つ置き場

- `project/plugins/pdf/` と、WIT を変えるときの `project/plugins/wit/` と既存の公式プラグイン
- 本体の口とテストの `project/core/`
- `docs/specs/plugins/pdf/`、`docs/specs/plugin-host/`、`docs/specs/claude-code/`
- `docs/owldex.toml`

## 完了条件

PDF のプラグインと本体の口が要件のとおりに動き、テストが通り、owldex 自身の正本を PDF に書き出せて、見た目がユーザーと整えたものになっている。
検査に誤りがない。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
