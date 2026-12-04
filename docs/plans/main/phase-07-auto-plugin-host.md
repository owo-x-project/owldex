# プラグインホストと plan プラグインを作る

## 開始時の指示

```text
docs/plans/main/phase-07-auto-plugin-host.md を読み、プラグインホストの設計と WIT に沿って、プラグインホストと plan プラグインを作る。
```

## 目的と前提

[プラグインホストの設計](../../specs/plugin-host/design.adoc)と`project/plugins/wit/plugin.wit` の WIT に沿って、wasmtime の上でプラグインを読み込み、検査を呼べるようにする。
最初のプラグインとして [作業計画](../../specs/plugins/plan/index.adoc)の `plan` を作り、このリポジトリの作業計画を検査する。

## 作業

- プラグインの Rust のバインディングは、`base` を `include` した world から wit-bindgen で作る。依存する `owldex:plugin` の分も作るよう `generate_all` を指定する（wasm-tools でコンポーネントの形を、wit-bindgen でバインディングを作れることを確かめ済み）
- componentize-go で、`base` を `include` した world と resource のバインディングが作れることを確かめる。作れなければ、WIT の形を決め直す `review` のフェーズを挟む
- `docs/owldex.toml` の宣言を読み、パスで指したプラグインを読み込む
- コンパイル済みのキャッシュと `manifest` の結果を `.owldex/plugins/` に置く
- `host` のインターフェースを実装し、文書モデルとファイルをプラグインに渡す
- `owldex check` からプラグインの `check` を呼び、結果を本体の検査と同じ形で出す
- 有効なプラグインの `manifest` から、本体の検査に渡す宣言（付随ファイルの形、文書の属性）を作る。`owldex` の実行ファイルは今、空の宣言を渡している
- `plan` プラグインを Rust で作り、作業計画のファイル名と見出しを検査する
- このリポジトリの `docs/owldex.toml` で `plan` を宣言し、`owldex check` を通す

## 受け持つ置き場

- 本体のプラグインホストのコード
- `plan` プラグインのコード
- `docs/owldex.toml`
- 公式プラグインの GitHub Releases からの取得は作らない（公開するまで Releases がないため）

## 完了条件

`owldex check` が `plan` プラグインの検査を含めてこのリポジトリで問題なしを返し、テストが通っている。
