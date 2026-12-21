#!/bin/sh
# バッチと非同期ジョブの定義（*.batch.yaml）を確かめる。引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。
# 問題があれば標準出力に出し、終了コード 1 で終わる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
zones="$here/../skills/batch/references/timezones.txt"
cd "${1:-.}" || exit 2
find . \( -name .git -o -name node_modules -o -name target \) -prune -o -name '*.batch.yaml' -type f -print \
  | sed 's|^\./||' | LC_ALL=C sort | awk -v zones="$zones" -f "$here/check.awk"
