# 図のプラグインを作り、owldex 自身の正本に図を足して確かめる

## 開始時の指示

```text
docs/plans/main/phase-15fa-auto-diagram-plugin.md を読み、図のプラグインを作って owldex 自身の正本に図を足し、UI と書き出しで確かめてから、フェーズを閉じる。
```

## 目的と前提

[図](../../specs/plugins/diagram/index.adoc)の要件と、[構成](../../specs/architecture.adoc)の技術の選定（本家の D2 を標準の Go でビルドし、componentize-go でコンポーネントにする）に従って、図の公式プラグインを作る。
UI での描き方は [UI の設計](../../specs/ui/design.adoc)の「標準の部品」の「図」、プラグインとのやり取りは [プラグインホストの設計](../../specs/plugin-host/design.adoc)のとおりとする。

作り方を決めたときの試作で、次のことを確かめた。

- 試作は D2 の main の `cc402ad`（v0.10.1 の後の未リリースの版）で計った。リリース済みの v0.10.1 にも TALA の配置は Go のパッケージとして入っている
- Go 1.27.4 と componentize-go v0.5.4（go.mod の `tool` に足し、`go tool componentize-go` で呼ぶ）で、本家の D2 を手を入れずにコンポーネントにでき、本体のプラグインホストにそのまま読み込めた。owldex の WIT は async を使わないので、パッチを当てた Go は要らない
- wasm は 51 MB、コンパイル済みのキャッシュは 104 MB で、初回のコンパイルは約 2 秒、2 回目からの読み込みは約 0.04 秒だった
- 本体は表示のたびにプラグインを起動し直し、小さい図でも 1 枚約 50 ms かかる。大きい図（箱 50、矢印 75）は dagre と ELK で約 70 ms、TALA で約 6 秒だった
- dagre、ELK、TALA、日本語、シーケンス図のどれも、本家の CLI と同じ SVG になった（違いは版の属性と末尾の改行だけ）
- D2 の図は、中身から作った名前を SVG の ID と CSS のクラスに付けるので、違う図を同じページに並べても名前はぶつからない
- worktree の直下を根にした `fs.FS` を host の関数で作り、`InputPath` を worktree の直下からのパスにすると、`docs/specs/` の外のファイルを `@import` で取り込めた
- `d2svg` は手元の画像を相対パスのまま `<image href>` に残す。本家の CLI が埋め込みに使う処理は D2 の `internal/imgbundler` にあり外から呼べないので、埋め込みはプラグインで書く
- D2 の配置の処理と描く処理は、`d2js/internal/d2wasm/functions.go` の組み立て方（配置の処理を名前で選ぶ関数、TALA の続きの処理）がそのまま使える

## 作業

- `project/plugins/diagram/` に Go で図のプラグインを作る。`manifest`、`render`、`check`、`exporter` を実装する
- 使う D2 の版を決め（リリース済みの版を優先する）、その版で本家の CLI と同じ図になることを確かめ直す
- 6 種類の図の付随ファイルの形を登録し、`image::` の位置で SVG を標準の部品の図として返す
- `@import` と手元の画像は host の関数で worktree の中から読み、画像は SVG に埋め込む。URL の画像はそのまま残す
- D2 の誤りは、検査で D2 のファイルの行と桁を添えて誤りにし、`render` は図の位置に同じ説明を出す
- `render` が図の位置に出した説明が UI でどう見えるかと、日本語を含む行で D2 の誤りの桁が文字の数で数えられているかを確かめる
- `docs/specs/` の外の取り込んだファイルと画像を書き換えたときに、図の描き直しと検査が走るかを確かめ、走らなければユーザーと相談する
- `dark-theme-id` のない図に Dark Mauve（`200`）を足す
- 構成の文書に足りない図を、検査の提案として示す
- 書き出しで、D2 のファイルごとに SVG を書く
- Go のテストと、本体から読み込んで表示、検査、書き出しを呼ぶテストを足す。テストから要件を `owldex-test:` で指す
- ビルドの手順をそろえ、`docs/owldex.toml` にパスで宣言する
- owldex 自身の正本に、提案どおり context と component の図を足し、UI の表示（拡大、移動、暗い表示、書き換えたときの描き直し）と書き出しを人が見て確かめる
- 見つけた食い違いを、正本と実装で直す。方向の決まっていないものはユーザーと相談する

## 受け持つ置き場

- `project/plugins/diagram/`
- 本体のテストと、食い違いを直すときの `project/core/`
- `docs/specs/plugins/diagram/` と、図を足す `docs/specs/` のノード
- `docs/owldex.toml`

## 完了条件

図のプラグインが要件のとおりに動き、テストが通り、owldex 自身の正本の図が UI に描かれ、SVG に書き出せる。
検査に誤りがない。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
