# 編集の直後の検査と owldex mv の作り方を決める

## 開始時の指示

```text
docs/plans/main/phase-09-review-check-integration.md を読み、何を決めるかをユーザーと確かめてから、案を示して話し合う。
```

## 目的と前提

[検査](../../specs/check/index.adoc)の要件のうち、`owldex check` の外で動くものの作り方を決める。

決めること:

- AI が編集した直後の検査（[AI が編集した直後に検査する](../../specs/check/index.adoc)）を、フックと MCP サーバーのどちらからどう呼び、何を AI に返すか
- `owldex mv` と MCP の `mv` のツール（[ノードと文書を参照ごと移せる](../../specs/check/index.adoc)）の作り方と、移したあとの検査との関係
- 常駐プロセスが、メモリ上の文書モデルで変わった所だけを検査する方法（[すぐに結果を返す](../../specs/check/index.adoc)）
- 常駐プロセスがファイルの変更を見張る仕組み。正本だけでなく、コードからの参照を拾うために `docs/` の外も見張る（[検索の設計](../../specs/search/design.adoc)の「コードからの参照」）

## 完了条件

3 つの作り方にユーザーが合意し、その結論が正本に書かれている。
