#!/bin/sh
# owldex-impl: lite.session
# セッションの始めに、受け持ちの要約と、どの作業でどの Skill を使うかを AI に渡す。
here=$(cd "$(dirname "$0")" && pwd)
cat <<TEXT
owldex-lite: このリポジトリは、合意したあるべき姿（正本）を \`docs/specs/\` に AsciiDoc で置き、関わる文書を \`docs/\` の下に置く。
- 正本を探す・読む・書く・直すときは、Skill \`owldex-lite:specs\` を読んでから進める。\`docs/\` がまだなければ、その Skill の始め方に従って作る
- 要件を実装する・テストを書く・正本が include で示すコードを直すときは、Skill \`owldex-lite:code\` を読む
- フェーズを閉じる前と、プルリクエストを出す前に、変更が正本と合っているかを照合するときは、Skill \`owldex-lite:verify\` を読んでから進める。変わった要件と、それを指すコードが変わったかの一覧は \`sh "$here/changes.sh"\` をリポジトリの直下で動かして作る
- ユーザーに伝えるときは、要件の ID などの人向けでない識別子を使わず、文書の題と見出しで伝え、根拠はファイルへのリンクで示す
- \`docs/\` の配下は Edit と Write で書く。書いた直後に検査の結果が返るので、見つかった問題を直す。全体は \`sh "$here/check.sh"\` をリポジトリの直下で動かして確かめる
TEXT
