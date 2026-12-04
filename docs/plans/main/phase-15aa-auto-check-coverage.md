# 次の段階に反映されていない要件を検査する

## 開始時の指示

```text
docs/plans/main/phase-15aa-auto-check-coverage.md を読み、本体の検査に、次の段階に反映されていない要件を示す規則を足す。
```

## 目的と前提

本体の検査に「反映」の区分を足し、設計や実装の段階に入った要件が、その段階に反映されていなければ `suggestion` で示す（[検査](../../specs/check/index.adoc#check.coverage)）。
規則は `undesigned-requirement` と `untested-requirement` の 2 つとする。
設計で何も足すことがない要件は、設計の文書の「要件のとおりに作るもの」の節にまとめて並べる（[正本の規約](../../specs/conventions/index.adoc#conventions.design-form)）。
このリポジトリには、設計の文書から参照されていない要件が 21 件（プラグインホスト 12、Claude Code 3、配布 2、UI 2、常駐プロセス 2）、実装はあるのにテストのない要件が 8 件ある。

## 作業

- `project/core/check/` に 2 つの規則を作る。`design.adoc` のないノードの要件と、実装のない要件には何も言わない
- 規則ごとに、要件を指すテストで確かめる
- このリポジトリで出た問題を 1 件ずつ見分けて直す。設計で扱い忘れた要件は設計に書き、設計で足すことがない要件は「要件のとおりに作るもの」の節に並べ、テストのない要件にはテストを足す
- 本体の検査の書き方を AI に渡す案内に、2 つの規則と「要件のとおりに作るもの」の節の書き方が入っているかを確かめ、なければ足す

## 受け持つ置き場

- `project/core/check/` と、本体の案内を作るコード
- `docs/specs/` の各ノードの `design.adoc` と `architecture.adoc`
- 実装のない要件を足すテストのコード

## 完了条件

このリポジトリで `owldex check` が 2 つの規則を走らせて問題を出さず、規則ごとの振る舞いをテストで確かめ、`mise run check`、`mise run test`、`mise run lint` が通っている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
