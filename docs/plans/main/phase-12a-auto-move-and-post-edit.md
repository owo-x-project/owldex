# owldex mv と編集の直後の検査を作る

## 開始時の指示

```text
docs/plans/main/phase-12a-auto-move-and-post-edit.md を読み、検査の正本に沿って owldex mv と owldex hook post-edit を作る。
```

## 目的と前提

[検査](../../specs/check/index.adoc)の「ノードと文書を参照ごと移せる」と「AI が編集した直後に検査する」を、常駐プロセスがなくても動く形で作る。
常駐プロセスから使う形（MCP の `mv`、`post-edit` から常駐プロセスに頼む形）は、常駐プロセスのフェーズでつなぐ。
コードのコメントの行の位置は、コードからの参照を拾うフェーズで作ったものを使う。

## 作業

- 本体の検査の結果から、指定したファイルとそれを参照するファイルの問題を取り出し、見る範囲にかかるプラグインの検査の問題を絞らずに加える処理を作る。`post-edit` と `mv` が同じものを使う
- ノードや文書を移し、要件の ID、正本の中の xref・include・画像のパスとアンカー、元の親と新しい親の `index.adoc` のリンク、コードのコメントの ID を書き換える処理を、`owldex-check` に置く
- 移す先が既にあるとき、移す先の親のノードがないとき、`docs/specs/` の外を指すときは、何も変えずに断る
- `owldex mv <元> <先>` を作り、書き換えたファイルの一覧と検査の結果を出す
- `owldex hook post-edit` を作る。標準入力の JSON の `tool_input.file_path` が `docs/` の配下なら自分で検査し、問題を `owldex check` と同じ形で `additionalContext` に入れて返す。問題がなければ何も出さない。直さない
- ノードの移動、文書だけの移動、断る場合、コードのコメントの書き換え、フックの出力を、要件を指すテストで確かめる

## 受け持つ置き場

- `project/core/check/` の移す処理と、結果の取り出し
- `project/core/owldex/` の `mv` と `hook` のサブコマンド（常駐プロセスのフェーズも同じ crate を触るので、この前に終える）

## 完了条件

`owldex mv` で、このリポジトリの写しのノードを移しても本体の規則の誤りが増えないことと、`owldex hook post-edit` が問題のあるファイルの編集で問題を返し、ないときは何も返さないことをテストで確かめ、`mise run check`、`mise run test`、`mise run lint` が通っている。
