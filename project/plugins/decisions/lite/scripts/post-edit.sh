#!/bin/sh
# Edit と Write の直後に、編集した先が docs/decisions/ なら検査し、問題を AI に返す。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 0
root=${CLAUDE_PROJECT_DIR:-$PWD}
cd "$root" || exit 0
# 入力の JSON から file_path を抜き出し、Windows の区切りの \（JSON では \\）を / にそろえる。
# プロジェクトの直下とは文字列で比べない。Windows では C:\ と C:/ と /c/ の形が混ざるため。
path=$(sed -n 's/.*"file_path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed 's/\\\\/\//g')
case "$path" in
  */docs/decisions/* | docs/decisions/*) ;;
  *) exit 0 ;;
esac
out=$(sh "$here/check.sh" "$root")
[ -z "$out" ] && exit 0
printf '%s\n%s\n' "取捨選択の記録の検査で問題が見つかった。直す:" "$out" >&2
exit 2
