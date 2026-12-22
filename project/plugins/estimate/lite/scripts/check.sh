#!/bin/sh
# docs/estimates/ の工数の表と内訳を、正本の要件と比べて確かめる。引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。
# 問題があれば標準出力に出す。誤りがあれば終了コード 1、内訳のない要件だけなら 0 で終わる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
[ -d docs/estimates ] || exit 0
{
  [ -d docs/specs ] && find docs/specs -name '*.adoc' -type f
  find docs/estimates -type f
} | LC_ALL=C sort | awk -f "$here/check.awk"
