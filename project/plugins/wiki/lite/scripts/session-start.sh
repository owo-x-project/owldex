#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite-wiki: 繰り返し使う手順と、プロジェクトのあるべき姿に関わらない知識を \`docs/wiki/\` に AsciiDoc で置く。手順を行う前や外の事柄を調べる前に wiki を探し、調べて分かったことは wiki に書き残す。
- 手順を探すとき、外部のサービスや道具について調べる前、繰り返し使う手順や調べて分かった外の知識を書き残すときは、Skill \`owldex-lite-wiki:wiki\` を読んでから進める
- 一覧は \`sh "$here/list.sh"\` をリポジトリの直下で動かして作る
- \`docs/wiki/\` を Edit と Write で書いた直後に検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` で確かめる
TEXT
