---
name: wiki
description: 繰り返し使う手順や外の知識を docs/wiki/ で探す・書き残すとき、手順を行う前や外部のサービスや道具について調べる前に使う
---

繰り返し使う手順と、プロジェクトのあるべき姿に関わらない知識を `docs/wiki/` に AsciiDoc で置く。手順を行う前や外の事柄を調べる前に wiki を探し、調べて分かったことは wiki に書き残す。

## 書き残すとき

wiki に置くもの
- 繰り返し使う手順。開発環境の作り方、リリースの手順、障害の切り分け方など
- あるべき姿を変えても書き換わらない知識。外部のサービスやライブラリの仕様と癖、調べて分かった事実、業務の知識など

wiki に置かないもの
- あるべき姿を変えたら書き換わるものと、守らなければならない決まり。正本に書く
- 採らなかった案に結び付いた理由。取捨選択の記録に書く
- 期限のある作業。作業計画に書く
- AI の振る舞いの指示。`CLAUDE.md` や Skill に書く
- 迷ったら「あるべき姿を変えたら書き換わるか」で分ける。書き換わるなら正本に書く

正本との分け方
- 手順そのものは wiki に置き、手順が満たすべき条件は正本に置いて、wiki の手順から正本を xref で指す
- 正本から wiki を指さない。正本は wiki がなくても読めるように書く

書き方
- 書く前に、下の「手順を探すとき」の探し方で既にある文書を探し、あれば書き足す
- 置き場所と名前は 下の「置き場所と名前を決めるとき」に従って決める
- 文書の頭と、種類ごとの見本は 下の「文書の頭を書くとき」に従う
- 調べて書いた外の事実には、出典をリンクか脚注で添える
- 中身を確かめたら `:wiki-verified:` に日付と、確かめたのが人なら `human`、AI なら `ai` を書く。AI が書いたものを人が確かめたら `human` に直す
- 外のサービスの仕様のように変わりやすい事実には、確かめ直す日を `:wiki-stale-after:` に書く
- 手順で使うコマンドや設定がリポジトリにあれば、写さずに `include::` でタグの範囲を取り込む
- 要件の形（行頭が `[[<ID>]]` の説明リストの項目）を書かない

## 手順を探すとき

探し方
- `rg '^:description:' docs/wiki` で一覧を作り、`rg` で本文を探す。種類は `rg '^:wiki-type: task' docs/wiki` のように絞る
- 正本の要件に関わる手順は、要件の ID を `rg` で `docs/wiki` から探す

使い方
- `:wiki-stale-after:` の日付を過ぎた文書と、`:wiki-verified:` が `ai` の文書は、書いてある事実を確かめ直してから使う
- 確かめ直したら `:wiki-verified:` の日付を直し、変わりやすい事実なら `:wiki-stale-after:` も先に延ばす
- 違っていたら直し、出典を添える
- `:wiki-superseded-by:` のある文書は使わず、その先を読む
- 手順を行ったときに足りない点や違う点に気づいたら、その場で wiki を直す

## 置き場所と名前を決めるとき

階層の分け方
- 最上位のディレクトリは主題で切る。外部のサービスや道具（`github/`、`aws/`）、作業の場面（`release/`、`dev-env/`）、業務の領域などで分ける
- 種類でディレクトリを切らない。種類は `:wiki-type:` で持ち、一覧で絞る
- 正本のノード構成をなぞらない。正本の要件に結び付く手順でも、作業の場面の側に置き、正本を xref で指す
- 深さは 2 段までにする。文書が 1 つしか入らないディレクトリは作らず、同じ主題の文書が増えてまとまりが見えたら切る
- 長くなっただけでは分けない。1 つの文書には 1 つの主題を書く。task は 1 つの目的、troubleshooting は 1 つの症状、reference は 1 つの対象、concept は 1 つの考えとし、別の目的が混ざったら分ける
- 名前は主題を表す短い英語を、小文字の英字、数字、ハイフンで書く。task は動作から（`rotate-access-key`）、troubleshooting は症状から（`build-fails-on-windows`）付ける
- ディレクトリごとの入口の文書（`index.adoc` など）は置かない。一覧は `rg '^:description:' docs/wiki` で作る
- 書く前に検索で既にある文書を探し、あれば書き足す。同じ事実を 2 か所に書かず、xref で指す
- 置き換えたら、古い文書に `:wiki-superseded-by:` を付ける。消すときは、その文書を指しているリンクを直す

## 文書の頭を書くとき

文書の頭
- `= 題`、`:description:`（一覧に出す 1 文）、`:toc: left` を書く
- `:wiki-type:` は必須で、次のどれか
  - `task`: 手順
  - `troubleshooting`: 症状、原因、対処
  - `reference`: 調べて分かった外の事実
  - `concept`: 背景や業務の知識
- `:wiki-verified:` は任意。確かめた日と確かめた者を `2026-12-21 human` か `2026-12-21 ai` と書く
- `:wiki-stale-after:` は任意。確かめ直す日を `2027-06-30` と書く。この日を過ぎた文書は一覧で「古い」と示す
- `:wiki-superseded-by:` は任意。置き換えた先の wiki の文書を、この文書からの相対パスで書く
- 出典は属性にせず、本文の中にリンクか脚注で書く

task の見本

```asciidoc
= アクセスキーを入れ替える
:description: AWS の IAM ユーザーのアクセスキーを止めずに入れ替える手順
:toc: left
:wiki-type: task
:wiki-verified: 2026-12-21 human

== 前提

* 入れ替えるユーザーの `iam:*AccessKey*` の権限がある

== 手順

. 新しいキーを作る
+
[source,sh]
----
aws iam create-access-key --user-name deploy
----
. 使う側の設定を新しいキーに替え、動くことを確かめる
. 古いキーを止め、1 日おいてから消す

== 結果

古いキーで失敗する呼び出しが記録にない。
```

troubleshooting の見本

```asciidoc
= Windows でビルドが止まる
:description: Windows で wasm のビルドが途中で止まるときの原因と対処
:toc: left
:wiki-type: troubleshooting

== 症状

== 原因

== 対処
```

reference の見本

```asciidoc
= GitHub の API の呼び出しの上限
:description: GitHub の REST API の呼び出しの上限と、上限に達したときの返り方
:toc: left
:wiki-type: reference
:wiki-verified: 2026-12-21 ai
:wiki-stale-after: 2027-06-30

認証した呼び出しは 1 時間に 5,000 回まで{empty}footnote:[https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api[Rate limits for the REST API]]。
```

concept の見本

```asciidoc
= 締め日と請求の流れ
:description: 取引先ごとの締め日と、請求書を出すまでの業務の流れ
:toc: left
:wiki-type: concept
```
