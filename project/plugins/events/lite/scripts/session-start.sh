#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite-events: メッセージ通信を AsyncAPI の定義（\`<名前>.asyncapi.yaml\`）で、アプリケーション内部のイベントを内部イベントの定義（\`<名前>.events.yaml\`）で管理し、正本から指す。
- メッセージ通信や内部イベントを設計・実装・変更するときは、Skill \`owldex-lite-events:events\` を読んでから進める
- 定義を Edit と Write で書いた直後に検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` をリポジトリの直下で動かして確かめる
TEXT
