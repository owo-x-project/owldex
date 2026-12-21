#!/bin/sh
# docs/decisions/ の記録を確かめる。引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。
# 問題があれば標準出力に出し、終了コード 1 で終わる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
[ -d docs/decisions ] || exit 0
find docs/decisions -type f -name '*.jsonl' | LC_ALL=C sort | awk -f "$here/check.awk"
