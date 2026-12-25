#!/bin/sh
# cargo が実行ファイルを動かすときに通すスクリプト。
# テストには専用の一時ディレクトリを渡し、終わったら中身ごと消す。テストが起動した owldex も、
# 錠と状態をその中に置くので、一緒に消える。
case "$1" in
*/deps/*) ;;
# `cargo run` の owldex は、動いている常駐プロセスと同じ場所を見るよう、そのまま動かす。
*) exec "$@" ;;
esac

dir=$(mktemp -d "${TMPDIR:-/tmp}/owldex-test.XXXXXX") || exit 1
trap 'rm -rf "$dir"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
TMPDIR=$dir "$@"
