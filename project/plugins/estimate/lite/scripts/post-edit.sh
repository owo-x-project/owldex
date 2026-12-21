#!/bin/sh
# Edit と Write の直後に、編集した先が見積もりか正本なら検査し、問題を AI に返す。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 0
root=${CLAUDE_PROJECT_DIR:-$PWD}
cd "$root" || exit 0
# 入力の JSON から file_path を抜き出し、Windows の区切りの \（JSON では \\）を / にそろえる。
# プロジェクトの直下とは文字列で比べない。Windows では C:\ と C:/ と /c/ の形が混ざるため。
path=$(sed -n 's/.*"file_path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed 's/\\\\/\//g')
case "$path" in
  */docs/estimates/* | docs/estimates/* | */docs/specs/*.adoc | docs/specs/*.adoc) ;;
  *) exit 0 ;;
esac
# 内訳の下書きを促す warning は、直したファイルの分だけを返す。毎回リポジトリ全体の分を返すと、ほかの問題が埋もれる。
rel=$(printf '%s' "$path" | sed 's|.*/docs/|docs/|')
out=$(sh "$here/check.sh" "$root" | awk -v rel="$rel" 'index($0, ": warning[") == 0 || index($0, rel ":") == 1')
[ -z "$out" ] && exit 0
printf '%s\n%s\n' "見積もりの検査で問題が見つかった。直す（warning は内訳の下書きを促すもの）:" "$out" >&2
exit 2
