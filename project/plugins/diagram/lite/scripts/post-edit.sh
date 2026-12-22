#!/bin/sh
# Edit と Write の直後に、編集した先が docs/ の文書か図なら検査し、問題を AI に返す。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 0
root=${CLAUDE_PROJECT_DIR:-$PWD}
cd "$root" || exit 0
input=$(cat)
path=$(printf '%s' "$input" | sed -n 's/.*"file_path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed 's/\\\\/\//g')
case "$path" in
  */docs/*.adoc | docs/*.adoc | */docs/*.d2 | docs/*.d2 | */docs/*.svg | docs/*.svg) ;;
  *) exit 0 ;;
esac
out=$(sh "$here/check.sh" "$root")
[ -z "$out" ] && exit 0
printf '%s\n%s\n' "図の検査で問題が見つかった。直す:" "$out" >&2
exit 2
