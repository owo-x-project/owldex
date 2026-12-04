# 図のプラグインの作り方を決める

## 開始時の指示

```text
docs/plans/main/phase-15f-review-diagram-plugin.md を読み、何を決めるかをユーザーと確かめてから、案を示して話し合う。
```

## 目的と前提

[図](../../specs/plugins/diagram/index.adoc)の要件と、[構成](../../specs/architecture.adoc)の技術の選定（本家の D2 を標準の Go でビルドし、componentize-go でコンポーネントにする）は決まっているが、作る細部と作業計画が決まっていない。
図は、標準の部品の図で描く。プラグインは SVG の文字列を返し、本体がそれを埋め込んで拡大と移動を足す（[UI の設計](../../specs/ui/design.adoc)）。

決めること:

- 本家の D2 を標準の Go と componentize-go でコンポーネントにできるかと、wasm の大きさと描く速さ
- 正本の `image::` で指した D2 のファイルを、どう SVG にするか
- [足りない図の提案](../../specs/plugins/diagram/index.adoc#plugins.diagram.suggest)をどの規則で出すか
- [書き出し](../../specs/plugins/diagram/index.adoc#plugins.diagram.export)の形式
- 作るフェーズと、owldex 自身の正本で確かめるフェーズをどう切るか

## 完了条件

決めたことにユーザーが合意し、その結論が図の正本に、採らなかった案が取捨選択の記録に書かれ、作るフェーズと確かめるフェーズが作業計画に足されている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
