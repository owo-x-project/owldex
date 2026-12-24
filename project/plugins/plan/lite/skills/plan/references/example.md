# フェーズのファイルの例

`docs/plans/main/phase-03-auto-card-payment.md`

~~~markdown
# カードでの支払いを作る

## 開始時の指示

```text
docs/plans/main/phase-03-auto-card-payment.md を読み、作業を進めて、フェーズを閉じる。
```

## 目的と前提

決済の要件の[カードで支払える](../../specs/commerce/checkout/requirements.adoc#commerce.checkout.card-payment)を作る。

## 作業

- カードの入力画面と確認画面を作る
- 決済代行の API を呼ぶ

## 受け持つ置き場

- `src/checkout/` と、その正本の `docs/specs/commerce/checkout/`
- 返金を作るフェーズと、`src/checkout/payment.rs` がぶつかる

## 完了条件

カードで注文を支払え、3D セキュアに失敗したら注文が確定しない。
~~~

まだ話し合っていない `discussion` の例。`docs/plans/main/phase-03a-discussion-refund-policy.md`

~~~markdown
# 返金の扱いを決める

## 開始時の指示

```text
docs/plans/main/phase-03a-discussion-refund-policy.md を読み、ユーザーと方向を決めて、フェーズを閉じる。
```

## 目的と前提

一部の返金を受け付けるか、返金の期限をどうするかを決める。

## 完了条件

決まった返金の扱いが正本にあり、作るフェーズが置かれている。
~~~
