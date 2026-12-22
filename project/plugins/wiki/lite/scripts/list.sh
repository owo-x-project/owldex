#!/bin/sh
# docs/wiki/ の文書の一覧を、パス、種類、確かめた日と者、状態、題、説明の順にタブ区切りで出す。
# 引数: [リポジトリの直下] [主題のディレクトリ（docs/wiki/ からのパス）] [種類]
# 状態は、置き換えた先があれば「置き換え済み」、確かめ直す日を過ぎていれば「古い」。
set -u
cd "${1:-.}" || exit 2
under=${2:-}
type=${3:-}
[ -d docs/wiki ] || exit 0
today=$(date +%Y-%m-%d)
find "docs/wiki${under:+/$under}" -name '*.adoc' -type f 2>/dev/null | LC_ALL=C sort | while IFS= read -r f; do
  awk -v file="$f" -v today="$today" -v want="$type" '
    { sub(/\r$/, "") }
    /^[ \t]*$/ { if (started) exit; next }
    { started = 1 }
    /^\/\// { next }
    /^= / && title == "" { title = substr($0, 3); next }
    match($0, /^:[^: ]+:/) {
      name = substr($0, 2, RLENGTH - 2); value = substr($0, RLENGTH + 1); sub(/^[ \t]+/, "", value)
      if (!(name in a)) a[name] = value
    }
    END {
      if (want != "" && a["wiki-type"] != want) exit
      status = ""
      if ("wiki-superseded-by" in a) status = "置き換え済み"
      else if (a["wiki-stale-after"] ~ /^[0-9-]+$/ && a["wiki-stale-after"] < today) status = "古い"
      printf "%s\t%s\t%s\t%s\t%s\t%s\n", file, a["wiki-type"], a["wiki-verified"], status, title, a["description"]
    }' "$f"
done
