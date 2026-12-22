#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite-batch: 定期実行や非同期ジョブの起動条件、処理仕様、運用上の制約を、正本のノードに置く \`<名前>.batch.yaml\` で管理する。
- バッチや非同期ジョブを設計・実装・変更するときは、Skill \`owldex-lite-batch:batch\` を読んでから進める
- \`*.batch.yaml\` を Edit と Write で書いた直後に検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` をリポジトリの直下で動かして確かめる
TEXT
