#!/bin/sh
# owldex-impl: lite.skills
# 比べる相手から変わった要件と、それを指すコードが変わったか、コードだけが変わった要件を出す。
# 1 つめの引数にリポジトリの直下（既定は今のディレクトリ）、2 つめに比べる git の ref を受け取る。
# ref を省くと、既定のブランチから分かれた所と比べる。
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
cd "${1:-.}" || exit 2
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || {
  echo "git のリポジトリではないので、比べる相手がない" >&2
  exit 2
}
# リポジトリを書き換えず、日本語のパスをそのまま受け取る。
GIT_OPTIONAL_LOCKS=0
export GIT_OPTIONAL_LOCKS
g() { git -c core.quotePath=false "$@" 2>/dev/null; }

base= label=
if [ -n "${2:-}" ]; then
  base=$(g rev-parse --verify --quiet "$2^{commit}") || {
    echo "\`$2\` という git の ref はない" >&2
    exit 2
  }
  label=$2
else
  for b in origin/HEAD origin/main origin/master main master; do
    base=$(g merge-base HEAD "$b") && {
      label="$b から分かれた所（$(printf '%.7s' "$base")）"
      break
    }
  done
  [ -n "$base" ] || {
    echo "既定のブランチが分からない。2 つめの引数に、比べる git の ref を渡す" >&2
    exit 2
  }
fi

tag() { awk -v t="$1" '{ print t "\t" $0 }'; }
{
  { g diff --name-only --no-renames --relative "$base" -- .; g ls-files --others --exclude-standard; } | tag changed
  g ls-tree -r --name-only "$base" -- docs/specs/ | grep '\.adoc$' | tag oldspec
  find docs/specs -name '*.adoc' -type f 2>/dev/null | LC_ALL=C sort | tag spec
  g grep -l -I -e owldex-impl: -e owldex-test: "$base" -- . ':(exclude)docs' | sed "s/^$base://" | tag oldcode
  g grep --untracked -l -I -e owldex-impl: -e owldex-test: -- . ':(exclude)docs' | tag code
  g grep --recurse-submodules -l -I -e owldex-impl: -e owldex-test: -- . ':(exclude)docs' | tag maybesub
} | OWLDEX_LITE_BASE=$base OWLDEX_LITE_LABEL=$label awk -f "$here/changes.awk"
