#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite-decisions: 検討して採らなかった案を \`docs/decisions/\` に記録する。記録は、前に採らなかった理由が今回にも当てはまるかを確かめる手がかりにする。
- 案を比べる・選ぶとき、案を採らないと決めたときは、Skill \`owldex-lite-decisions:decisions\` を読んでから進める。\`docs/decisions/\` がまだなければ、その Skill の始め方に従って作る
- \`docs/decisions/\` の配下は Edit と Write で書く。書いた直後に検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` をリポジトリの直下で動かして確かめる
TEXT
