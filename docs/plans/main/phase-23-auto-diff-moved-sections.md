# 移した要件が、差分で消えて増えたと出る誤りを直す

## 開始時の指示

```text
docs/plans/main/phase-23-auto-diff-moved-sections.md を読み、作業を進めて、フェーズを閉じる。
```

## 目的と前提

[描画した文書の差分](../../specs/ui/design.adoc#diff-align) では、要件がほかの節や新しい小見出しの下に移っても、消えて足されたものとは扱わないと決めている。
今の本体では、要件を新しい小見出しの下へ移すと、消えたものと増えたものの両方に出る。見出しが変わった節も、丸ごと消えて増えたと出る。
地図と一覧の差分も同じ対応付けを使うので、先に直す。

## 作業

- `project/core/owldex/src/ui/diff.rs` の `align` と `align_items` を直す。`block_key` が節を見出しの文字列だけで対応付けていて、新しい節には `diff-ins` を丸ごと付け、消えた節は `removed_copy` で丸ごと挟むため、中の要件が比べられていない
- 要件は文書全体で ID で対応付け、移っただけなら印を付けず、本文が変わっていれば変わった所だけに印を付ける
- 見出しで対応付かなかった節を、中身の近さで対応付ける
- サイドバーの変更の数も合わせる
- 誤りが出る元のデータで確かめる。v0.7.0 と今の `docs/specs/plugins/decisions/index.adoc` を比べると、6 つの要件が両方に出る
- テストに `owldex-test: ui.diff` を付ける

## 受け持つ置き場

- `project/core/owldex/src/ui/diff.rs` と `project/core/owldex/tests/ui.rs`

## 完了条件

要件を新しい小見出しの下へ移した文書と、節の見出しだけを変えた文書の差分で、変わっていない要件に印が付かない。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
