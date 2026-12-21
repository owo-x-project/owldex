#!/bin/sh
# 正本の図を確かめる。引数にリポジトリの直下を受け取る（既定は今のディレクトリ）。
# 問題があれば `<パス>:<行>: error[<規則>]: <説明>` の形で標準出力に出し、終了コード 1 で終わる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
[ -d docs/specs ] || exit 0
problems=0
report() {
  printf '%s\n' "$1"
  problems=1
}
# 構成の文書に要る図。
out=$(find docs/specs -name architecture.adoc -type f | LC_ALL=C sort | awk -f "$here/check.awk")
[ -n "$out" ] && report "$out"
# D2 ごとの SVG と構文。
kinds='context component deployment sequence flow state'
# 入っていても動かない d2（版の決まっていない shim など）は、ないものとして扱う。
has_d2=0
d2 --version >/dev/null 2>&1 && has_d2=1
for d2 in $(find docs/specs -name '*.d2' -type f | LC_ALL=C sort); do
  name=${d2##*/}
  diagram=0
  for k in $kinds; do
    case "$name" in
      ?*."$k".d2) diagram=1 ;;
    esac
  done
  [ "$diagram" = 1 ] || continue
  rel=${d2#docs/specs/}
  svg="docs/shared/${rel%.d2}.svg"
  if [ ! -f "$svg" ]; then
    report "$d2:1: error[missing-svg]: SVG の \`$svg\` がない。\`d2\` で作る"
  elif [ -n "$(find "$d2" -newer "$svg")" ]; then
    report "$d2:1: error[stale-svg]: D2 が SVG の \`$svg\` より新しい。\`d2\` で作り直す"
  fi
  if [ "$has_d2" = 1 ]; then
    if ! msg=$(d2 validate "$d2" 2>&1); then
      report "$d2:1: error[invalid-diagram]: $(printf '%s' "$msg" | tr '\n' ' ')"
    fi
  fi
done
exit $problems
