#!/bin/sh
# DBML の定義（*.schema.dbml）を確かめる。引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。
# 問題があれば標準出力に出し、終了コード 1 で終わる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
find . \( -name .git -o -name node_modules -o -name target -o -name vendor \) -prune -o \
  -type f -name '*.schema.dbml' -print |
  sed 's|^\./||' | LC_ALL=C sort | awk -f "$here/check.awk"
