#!/bin/sh
# AsyncAPI の定義（*.asyncapi.yaml、*.asyncapi.json）と内部イベントの定義（*.events.yaml）を確かめる。
# 引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。問題があれば標準出力に出し、終了コード 1 で終わる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
find . \( -name .git -o -name node_modules -o -name target -o -name vendor \) -prune -o \
  -type f \( -name '*.asyncapi.yaml' -o -name '*.asyncapi.yml' -o -name '*.asyncapi.json' -o -name '*.events.yaml' -o -name '*.events.yml' \) -print |
  sed 's|^\./||' | LC_ALL=C sort | awk -f "$here/tree.awk" -f "$here/check.awk"
