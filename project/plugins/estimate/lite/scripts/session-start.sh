#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite-estimate: \`docs/estimates/\` に、要件ごとの見積もりの内訳と工数の表を置く。工数の計算はしない。
- 見積もりの内訳を書く・直すとき、工数の表を作る・直すときは、Skill \`owldex-lite-estimate:estimate\` を読んでから進める
- 正本や \`docs/estimates/\` を Edit と Write で書いた直後に検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` をリポジトリの直下で動かして確かめる
TEXT
