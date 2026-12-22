#!/bin/sh
# docs/ の AsciiDoc の文書と、コードからの指し方を確かめる。引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。
# 問題があれば標準出力に出し、終了コード 1 で終わる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
[ -d docs ] || exit 0
# 要件を指すコメントのありそうなファイル。git があれば git が追うファイルだけを、なければ作業ツリーから探す。
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  code_cmd="git grep -l -I -e owldex-impl: -e owldex-test: -- . ':(exclude)docs' 2>/dev/null"
else
  code_cmd="find . -type d \\( -name .git -o -name node_modules -o -name target -o -name vendor -o -path ./docs \\) -prune -o -type f -exec grep -l -e owldex-impl: -e owldex-test: {} + 2>/dev/null"
fi
{
  find docs -name '*.adoc' -type f
  [ -d docs/specs ] && find docs/specs -type d ! -path docs/specs | sed 's|$|/|'
  [ -d docs/specs ] && find docs/specs -type f ! -name '*.adoc'
} | LC_ALL=C sort | OWLDEX_LITE_CODE_CMD=$code_cmd awk -f "$here/check.awk"
