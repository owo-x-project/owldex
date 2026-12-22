#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite-plan: 作業計画を \`docs/plans/\` に、フェーズごとに 1 つの Markdown のファイルで置く。
- 作業計画を書く・直すとき、フェーズに着手する・閉じるときは、Skill \`owldex-lite-plan:plan\` を読んでから進める。\`docs/plans/\` がまだなければ、その Skill の始め方に従って作る
- 着手できるフェーズは \`sh "$here/ls.sh"\` をリポジトリの直下で動かして確かめる
- \`docs/plans/\` の配下は Edit と Write で書く。書いた直後に検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` をリポジトリの直下で動かして確かめる
TEXT
