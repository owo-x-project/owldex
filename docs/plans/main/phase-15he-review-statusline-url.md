# Claude Code のステータスラインに UI の URL を出す形を決める

## 開始時の指示

```text
docs/plans/main/phase-15he-review-statusline-url.md を読み、Claude Code のステータスラインに owldex の UI の URL を常に出す形をユーザーと決め、作業を書き足して、フェーズを閉じる。
```

## 目的と前提

ユーザーから、owldex のプラグインを入れている Claude Code で、ステータスラインに UI の URL を常に出したいという要望が出た。
公式の文書（https://code.claude.com/docs/en/statusline.md 、https://code.claude.com/docs/en/plugins/components.md ）を調べた範囲では、次のとおり。

- プラグインの構成要素に `statusLine` はなく、プラグインからステータスラインを設定する方法は書かれていない
- ステータスラインは、ユーザーかプロジェクトの `settings.json` の `statusLine` に、コマンドを 1 つだけ書く。ほかの設定と合わせる仕組みはなく、既存のステータスラインがあれば置き換わる。複数の行は出せる
- コマンドは標準入力に、`cwd` や `workspace.git_worktree` を含む JSON を受け取る。遅いコマンドは表示を止めるので、速く終わらせる
- URL は OSC 8 のエスケープで、対応した端末ではクリックできるリンクにできる

常駐プロセスの待ち受けるポートは `<git の共通ディレクトリ>/owldex/daemon.json` にある（[常駐と worktree の設計](../../specs/workspace/design.adoc)）。
誰が設定を書くか（ユーザーに案内するか、owldex のコマンドが書くか）、既存のステータスラインとどう並べるか、常駐プロセスが動いていないときに何を出すかを、ユーザーと決める。

## 作業

- 上のことをユーザーと話して決め、作業、受け持つ置き場、完了条件をこのファイルに書き足す

## 受け持つ置き場

- このファイル

## 完了条件

ステータスラインに URL を出す形がユーザーと決まり、このファイルに作業、受け持つ置き場、完了条件が書き足されている。
最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。
