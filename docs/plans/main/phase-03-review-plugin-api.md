# プラグインの API を決める

## 開始時の指示

```text
docs/plans/main/phase-03-review-plugin-api.md を読み、何を決めるかをユーザーと確かめてから、プラグインの API の案を示して話し合う。
```

## 目的と前提

[プラグインホストの要件](../../specs/plugin-host/requirements.adoc)と [UI の要件](../../specs/ui/requirements.adoc)のプラグインによる拡張を満たす API を決める。

決めること:

- プラグインが本体に渡すもの（付随ファイルの形、ブロックのマクロ、検査、UI の断片、書き出し、CLI のサブコマンド）と、本体から受け取るもの（文書モデル、ファイル）
- WIT での定義の形と、版の上げ方
- `docs/owldex.toml` での宣言の書き方
- 公式プラグインの `requirement-check` と `test-check` が、どちらも `docs/rules/` を使う案になっている点の扱い

## 完了条件

API の案にユーザーが合意し、その結論が正本に書かれている。
