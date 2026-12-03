# プラグインの WIT を決める

## 開始時の指示

```text
docs/plans/main/phase-06-review-plugin-wit.md を読み、何を決めるかをユーザーと確かめてから、WIT の案を示して話し合う。
```

## 目的と前提

[プラグインホストの設計](../../specs/plugin-host/design.adoc)の形を、実際の WIT のパッケージ `owldex:plugin` に落とす。

決めること:

- `manifest`、`check`、`export`、`command`、`render`、`host` の各インターフェースの型と関数
- 文書モデルの resource（`document`、`block` など）の形
- 最初の版の番号

## 完了条件

WIT の案にユーザーが合意し、その結論が正本に書かれている。
