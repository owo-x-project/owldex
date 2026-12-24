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
# Git Bash に、`<ref>:<パス>` の引数を Windows のパスへ書き換えさせない。
MSYS_NO_PATHCONV=1
export MSYS_NO_PATHCONV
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

# 利用者の git の設定（submodule をたどる、色を付ける）に左右されずに、印のあるファイルを探す。
marks() { g grep --no-color --no-recurse-submodules -I -e owldex-impl: -e owldex-test: "$@"; }
tag() { awk -v t="$1" '{ print t "\t" $0 }'; }
{
  { g diff --name-only --no-renames --relative "$base" -- .; g ls-files --others --exclude-standard; } | tag changed
  g ls-tree -r --name-only "$base" -- docs/specs/ | grep '\.adoc$' | tag oldspec
  find docs/specs -name '*.adoc' -type f 2>/dev/null | LC_ALL=C sort | tag spec
  marks -l "$base" -- . ':(exclude)docs' | sed "s/^$base://" | tag oldcode
  # --untracked は、git が追っていても無視の設定に当たるファイルを拾わないので、両方を合わせる。
  { marks -l --untracked -- . ':(exclude)docs'; marks -l -- . ':(exclude)docs'; } | LC_ALL=C sort -u | tag code
  g grep --no-color --recurse-submodules -l -I -e owldex-impl: -e owldex-test: -- . ':(exclude)docs' | tag maybesub
} | OWLDEX_LITE_BASE=$base:$(g rev-parse --show-prefix) OWLDEX_LITE_LABEL=$label awk -f "$here/changes.awk"
