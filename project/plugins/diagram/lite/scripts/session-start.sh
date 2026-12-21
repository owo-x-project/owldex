#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite-diagram: 正本の図は D2 で書き、D2 から作った SVG を \`docs/shared/\` に置いて正本から \`image::\` で指す。
- 図を描く・直すときは、Skill \`owldex-lite-diagram:diagram\` を読んでから進める。AWS・GCP・Azure の構成図とシステムの境界の図は、その Skill のサンプルに合わせる
- D2 を直したら、同じ変更で \`d2\` を使って SVG を作り直す
- 書いた直後に図の検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` をリポジトリの直下で動かして確かめる
TEXT
