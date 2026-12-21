# owldex

Claude Code のプラグインとして動く、専用 UI 付きの正本管理ツール。owldex 自身の正本、取捨選択の記録、作業計画は、owldex の規約に従って `docs/` に置く（dogfood）。

- 返答と文書は日本語で書く。識別子、コマンド、製品名は原文のまま扱う
- 正本は `docs/specs/`。書く前に [正本の規約](docs/specs/conventions/index.adoc) を読む。合意したあるべき姿を書き、経緯や予定は書かない
- 採らなかった案のうち、後から自然にまた出されそうで、理由が正本とコードを読んでも分からないものだけを `docs/decisions/*.jsonl` に 1 行 1 件で書く（[取捨選択の記録の要件](docs/specs/plugins/decisions/index.adoc)）
- 作業計画は `docs/plans/`（[作業計画の要件](docs/specs/plugins/plan/index.adoc)）。着手できるのは、担当ごとにファイル名の順が最も早いフェーズ
- 本体と公式プラグインの AI 向けの書き方を直したら、[軽い版](docs/specs/lite/index.adoc) の Skill（`project/claude-code-lite/skills/` と `project/plugins/<名前>/lite/skills/`）と、その `references/` と `assets/` も必ず同じ内容に直す。検査を直したら、軽い版の `scripts/` の検査も合わせる。逆も同じ
- フェーズの完了条件の最後には「最後に AskUserQuestion でユーザーに問題がないかを確かめ、合意を得ている。」を書く。フェーズを閉じる前に、AskUserQuestion で確かめて合意を得る
- 方針や規約、技術の選定はユーザーと相談して決める。合意していない案を正本に書かない
- ユーザーに聞くときは AskUserQuestion を使わず、返事の文章で案を示して聞き、答えを待つ
- リポジトリは完成するまで非公開のままにする。完成したら公開し、その GitHub Releases で実行ファイルを配る。公開するまで GitHub Actions も git のフックも使わない
- Windows と macOS は実機で検証しない。理論上動く形で正本に書き、公開してから最初のリリースの前に CI で確かめる
- ユーザーへの会話では、要件の ID、記録の ID、フェーズの番号などの人向けでない識別子を使わず、名前や見出しで伝える。根拠はファイルへのリンクで示す
