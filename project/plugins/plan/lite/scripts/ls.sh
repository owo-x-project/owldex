#!/bin/sh
# owldex-impl: lite.skills
# docs/plans/ の作業計画の早見表を、担当ごとに、番号、種類、内容、状態、待つものの表で出す。
# 引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
[ -d docs/plans ] || { echo "作業計画はまだない（docs/plans/ がない）"; exit 0; }
find docs/plans -mindepth 2 -maxdepth 2 -type f -name 'phase-*.md' | LC_ALL=C sort | awk -f "$here/ls.awk"
