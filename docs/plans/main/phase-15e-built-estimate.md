# owldex 自身の正本で見積もりを確かめる

## 開始時の指示

```text
docs/plans/main/phase-15e-built-estimate.md を読み、owldex 自身の正本で見積もりを出して確かめ、フェーズを閉じる。
```

## 目的と前提

前のフェーズで作った見積もりのプラグインを、owldex 自身の正本で実際に使い、数字、表、書き出しが要件のとおりかを確かめる。
owldex は道具なので、ファンクションポイントが合うかどうかも、ここで確かめる。

## 作業

- `docs/owldex.toml` で `estimate` を宣言する
- `docs/estimates/rates.toml` の作業の種類と工数を、ユーザーと相談して決めて書く
- AI の案内に沿って、すべての要件の内訳を書く
- 見積もり表を UI と `estimate_show` で出し、いくつかの要件の数字を手で計算して合っているかを確かめる
- 別の worktree で要件を足し、変え、消して、差分の見積もりの新規分と改修分を確かめる
- CSV と Markdown に書き出し、表計算ソフトで開けることを確かめる
- 見つけた食い違いを直し、正本に書く

## 受け持つ置き場

- `docs/owldex.toml`、`docs/estimates/`
- 食い違いを直すときは `project/plugins/estimate/` と `docs/specs/plugins/estimate/`

## 完了条件

owldex 自身の見積もり表が出て、数字、差分、書き出しが要件のとおりであることを確かめてある。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
