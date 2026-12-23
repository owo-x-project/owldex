//! 公式プラグイン `wiki`。`docs/wiki/` を文書の置き場にし、繰り返し使う手順と、
//! あるべき姿に関わらない知識の文書の頭と置き方を検査し、一覧を作る。

pub mod rules;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:wiki/wiki",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, command, manifest, render};
use bindings::owldex::plugin::{host, types};

struct Wiki;

// tag::instructions[]
const SUMMARY: &str = "繰り返し使う手順と、プロジェクトのあるべき姿に関わらない知識を `docs/wiki/` に AsciiDoc で置く。手順を行う前や外の事柄を調べる前に wiki を探し、調べて分かったことは wiki に書き残す。";

fn instructions() -> manifest::Instructions {
    let guide = |when: &str, name: &str, content: &str, indexed: bool| manifest::Guide {
        when: when.to_string(),
        name: name.to_string(),
        content: content.to_string(),
        indexed,
    };
    manifest::Instructions {
        summary: SUMMARY.to_string(),
        guides: vec![
            guide(
                "繰り返し使う手順や、調べて分かった外の知識を書き残すとき",
                "writing",
                WRITING,
                true,
            ),
            guide(
                "手順を探すとき、外部のサービスや道具について調べる前",
                "reading",
                READING,
                true,
            ),
            guide(
                "wiki の文書の置き場所と名前を決めるとき",
                "layout",
                LAYOUT,
                false,
            ),
            guide("wiki の文書の頭を書くとき", "format", FORMAT, false),
        ],
        reads: vec![],
    }
}

const WRITING: &str = r#"wiki に置くもの
- 繰り返し使う手順。開発環境の作り方、リリースの手順、障害の切り分け方など
- あるべき姿を変えても書き換わらない知識。外部のサービスやライブラリの仕様と癖、調べて分かった事実、業務の知識など

wiki に置かないもの
- あるべき姿を変えたら書き換わるものと、守らなければならない決まり。正本に書く
- 採らなかった案に結び付いた理由。取捨選択の記録に書く
- 期限のある作業。作業計画に書く
- AI の振る舞いの指示。`CLAUDE.md` や Skill に書く
- 迷ったら「あるべき姿を変えたら書き換わるか」で分ける。書き換わるなら正本に書く

正本との分け方
- 手順そのものは wiki に置き、手順が満たすべき条件は正本に置いて、wiki の手順から正本を xref で指す
- 正本から wiki を指さない。正本は wiki がなくても読めるように書く

書き方
- 書く前に、`owldex://guide/wiki/reading` の探し方で既にある文書を探し、あれば書き足す
- 置き場所と名前は `owldex://guide/wiki/layout` を読んで決める
- 文書の頭と、種類ごとの見本は `owldex://guide/wiki/format` を読む
- 調べて書いた外の事実には、出典をリンクか脚注で添える。資料の選び方と脚注の書き方は `owldex://guide/evidence` を読む
- 中身を確かめたら `:wiki-verified:` に日付と、確かめたのが人なら `human`、AI なら `ai` を書く。AI が書いたものを人が確かめたら `human` に直す
- 外のサービスの仕様のように変わりやすい事実には、確かめ直す日を `:wiki-stale-after:` に書く
- 手順で使うコマンドや設定がリポジトリにあれば、写さずに `include::` でタグの範囲を取り込む
- 要件の形（行頭が `[[<ID>]]` の説明リストの項目）を書かない"#;

const READING: &str = r#"探し方
- MCP の `search` を `in: wiki` で呼び、語で探す。正本と合わせて探すなら `in` を省く
- 一覧は MCP の `plugin` のツールで `wiki` の `ls` を呼ぶ。`under` で主題を、`type` で種類を絞れる
- 正本の要件に関わる手順は、MCP の `search` の `refs` に要件の ID を渡すと見つかる
- owldex がないときは `rg '^:description:' docs/wiki` で一覧を作り、`rg` で本文を探す

使い方
- `:wiki-stale-after:` の日付を過ぎた文書と、`:wiki-verified:` が `ai` の文書は、書いてある事実を確かめ直してから使う
- 確かめ直したら `:wiki-verified:` の日付を直し、変わりやすい事実なら `:wiki-stale-after:` も先に延ばす
- 違っていたら直し、出典を添える
- `:wiki-superseded-by:` のある文書は使わず、その先を読む
- 手順を行ったときに足りない点や違う点に気づいたら、その場で wiki を直す"#;

const LAYOUT: &str = r#"階層の分け方
- 最上位のディレクトリは主題で切る。外部のサービスや道具（`github/`、`aws/`）、作業の場面（`release/`、`dev-env/`）、業務の領域などで分ける
- 種類でディレクトリを切らない。種類は `:wiki-type:` で持ち、一覧で絞る
- 正本のノード構成をなぞらない。正本の要件に結び付く手順でも、作業の場面の側に置き、正本を xref で指す
- 深さは 2 段までにする。文書が 1 つしか入らないディレクトリは作らず、同じ主題の文書が増えてまとまりが見えたら切る
- 長くなっただけでは分けない。1 つの文書には 1 つの主題を書く。task は 1 つの目的、troubleshooting は 1 つの症状、reference は 1 つの対象、concept は 1 つの考えとし、別の目的が混ざったら分ける
- 名前は主題を表す短い英語を、小文字の英字、数字、ハイフンで書く。task は動作から（`rotate-access-key`）、troubleshooting は症状から（`build-fails-on-windows`）付ける
- ディレクトリごとの入口の文書（`index.adoc` など）は置かない。一覧は UI の目次と `ls` が作る
- 書く前に検索で既にある文書を探し、あれば書き足す。同じ事実を 2 か所に書かず、xref で指す
- 置き換えたら、古い文書に `:wiki-superseded-by:` を付ける。消すときは、その文書を指しているリンクを直す"#;

const FORMAT: &str = r#"文書の頭
- `= 題`、`:description:`（一覧に出す 1 文）、`:toc: left` を書く
- `:wiki-type:` は必須で、次のどれか
  - `task`: 手順
  - `troubleshooting`: 症状、原因、対処
  - `reference`: 調べて分かった外の事実
  - `concept`: 背景や業務の知識
- `:wiki-verified:` は任意。確かめた日と確かめた者を `2026-12-21 human` か `2026-12-21 ai` と書く
- `:wiki-stale-after:` は任意。確かめ直す日を `2027-06-30` と書く。この日を過ぎた文書は一覧で「古い」と示す
- `:wiki-superseded-by:` は任意。置き換えた先の wiki の文書を、この文書からの相対パスで書く
- 出典は属性にせず、本文の中にリンクか脚注で書く

task の見本

```asciidoc
= アクセスキーを入れ替える
:description: AWS の IAM ユーザーのアクセスキーを止めずに入れ替える手順
:toc: left
:wiki-type: task
:wiki-verified: 2026-12-21 human

== 前提

* 入れ替えるユーザーの `iam:*AccessKey*` の権限がある

== 手順

. 新しいキーを作る
+
[source,sh]
----
aws iam create-access-key --user-name deploy
----
. 使う側の設定を新しいキーに替え、動くことを確かめる
. 古いキーを止め、1 日おいてから消す

== 結果

古いキーで失敗する呼び出しが記録にない。
```

troubleshooting の見本

```asciidoc
= Windows でビルドが止まる
:description: Windows で wasm のビルドが途中で止まるときの原因と対処
:toc: left
:wiki-type: troubleshooting

== 症状

== 原因

== 対処
```

reference の見本

```asciidoc
= GitHub の API の呼び出しの上限
:description: GitHub の REST API の呼び出しの上限と、上限に達したときの返り方
:toc: left
:wiki-type: reference
:wiki-verified: 2026-12-21 ai
:wiki-stale-after: 2027-06-30

認証した呼び出しは 1 時間に 5,000 回まで{empty}footnote:[https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api[Rate limits for the REST API]]。
```

concept の見本

```asciidoc
= 締め日と請求の流れ
:description: 取引先ごとの締め日と、請求書を出すまでの業務の流れ
:toc: left
:wiki-type: concept
```"#;
// end::instructions[]

impl manifest::Guest for Wiki {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "wiki".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            directory: Some("wiki".to_string()),
            documents: true,
            attached_forms: vec![],
            attributes: vec![],
            check_scope: manifest::CheckScope::OWN_DIRECTORY,
            rules: rules::RULES
                .iter()
                .map(|(name, description)| manifest::Rule {
                    name: name.to_string(),
                    description: description.to_string(),
                })
                .collect(),
            block_macros: vec![],
            export_formats: vec![],
            commands: vec![manifest::Command {
                name: "ls".to_string(),
                description: "wiki の文書の一覧を、パス、種類、題、説明、確かめた日、状態（置き換え済みか古いか）の表で返す".to_string(),
                input_schema: r#"{"type":"object","properties":{"under":{"type":"string","description":"docs/wiki/ からのディレクトリのパスで絞る（例: aws）"},"type":{"type":"string","enum":["task","troubleshooting","reference","concept"],"description":"種類で絞る"}},"additionalProperties":false}"#
                    .to_string(),
            }],
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![manifest::Page {
                    name: "list".to_string(),
                    title: "wiki".to_string(),
                }],
                attached_file_view: false,
                custom_elements: vec![],
            },
            instructions: Some(instructions()),
        }
    }

    fn assets() -> Vec<manifest::Asset> {
        vec![]
    }
}

/// `docs/wiki/` の下のファイルを、パスと中身（`.adoc` だけ。ほかは空）の組で読む。
fn wiki_files() -> Result<Vec<(String, String)>, String> {
    let paths = match host::list_files(rules::WIKI_DIR) {
        Ok(paths) => paths,
        Err(host::FileError::NotFound) => return Ok(vec![]),
        Err(e) => return Err(format!("{} を読めない: {e:?}", rules::WIKI_DIR)),
    };
    let mut files = vec![];
    for path in paths {
        let text = if path.ends_with(".adoc") {
            match host::read_text(&path) {
                Ok(text) => text,
                Err(host::FileError::NotText) => String::new(),
                Err(e) => return Err(format!("{path} を読めない: {e:?}")),
            }
        } else {
            String::new()
        };
        files.push((path, text));
    }
    Ok(files)
}

fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    rules::date_of(secs)
}

fn kind_label(kind: &str) -> String {
    rules::TYPES
        .iter()
        .find(|(t, _)| *t == kind)
        .map_or_else(|| kind.to_string(), |(t, label)| format!("{t}（{label}）"))
}

fn column(heading: &str) -> types::Column {
    types::Column {
        heading: heading.to_string(),
        numeric: false,
        decimals: 0,
        compact: false,
    }
}

fn text(s: &str) -> types::Cell {
    types::Cell::Text(s.to_string())
}

/// `ls` の表。絞った一覧を 1 つのまとまりで返す。
fn list_table(under: Option<&str>, kind: Option<&str>) -> Result<types::Table, String> {
    let today = today();
    let under = under.map(|u| u.trim_matches('/'));
    let rows = rules::entries(&wiki_files()?)
        .into_iter()
        .filter(|e| {
            under.is_none_or(|u| u.is_empty() || e.rel.starts_with(&format!("{u}/")))
                && kind.is_none_or(|k| e.kind == k)
        })
        .map(|e| types::Row {
            cells: vec![
                text(&e.path),
                text(&e.kind),
                text(&e.title),
                text(&e.description),
                text(&verified(&e)),
                text(e.status(&today)),
            ],
            detail: None,
        })
        .collect();
    Ok(types::Table {
        lead: vec![],
        columns: ["パス", "種類", "題", "説明", "確かめた日", "状態"]
            .iter()
            .map(|h| column(h))
            .collect(),
        groups: vec![types::Group {
            name: String::new(),
            rows,
            subtotal: None,
        }],
        totals: vec![],
    })
}

fn verified(e: &rules::Entry) -> String {
    if e.verified.is_empty() {
        String::new()
    } else {
        format!("{} {}", e.verified, e.verified_by)
    }
}

/// ページの表。最上位の主題ごとにまとめ、題から文書を開ける。
fn page_table() -> Result<types::Table, String> {
    let today = today();
    // 直下の文書（主題の名前が空）を先に、ほかは主題の名前の順に並べる。
    let mut topics: std::collections::BTreeMap<String, Vec<types::Row>> = Default::default();
    for e in rules::entries(&wiki_files()?) {
        topics
            .entry(e.topic().to_string())
            .or_default()
            .push(types::Row {
                cells: vec![
                    types::Cell::Link(types::LinkCell {
                        text: e.title.clone(),
                        // ページは `…/pages/wiki/list` にあるので、置き場の文書へは 2 段上がる。
                        href: format!("../../places/wiki/{}", e.rel),
                    }),
                    text(&kind_label(&e.kind)),
                    text(&e.description),
                    text(&verified(&e)),
                    text(e.status(&today)),
                ],
                detail: None,
            });
    }
    let groups: Vec<types::Group> = topics
        .into_iter()
        .map(|(name, rows)| types::Group {
            name,
            rows,
            subtotal: None,
        })
        .collect();
    Ok(types::Table {
        lead: if groups.is_empty() {
            vec!["`docs/wiki/` に文書がない".to_string()]
        } else {
            vec![]
        },
        columns: ["題", "種類", "説明", "確かめた日", "状態"]
            .iter()
            .map(|h| column(h))
            .collect(),
        groups,
        totals: vec![],
    })
}

impl check::Guest for Wiki {
    fn check(_changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        // 状態を持たず、毎回 docs/wiki/ の全体を見る。
        Ok(rules::check(&wiki_files()?)
            .into_iter()
            .map(|f| {
                let pos = types::Position {
                    line: f.line,
                    column: f.column,
                };
                check::Finding {
                    path: f.path,
                    span: types::Span {
                        start: pos,
                        end: pos,
                    },
                    severity: check::Severity::Error,
                    rule: f.rule.to_string(),
                    message: f.message,
                }
            })
            .collect())
    }
}

impl command::Guest for Wiki {
    fn run(name: String, input: String) -> Result<String, String> {
        match name.as_str() {
            "ls" => {
                let args: serde_json::Value = if input.trim().is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::from_str(&input).map_err(|e| format!("引数を読めない: {e}"))?
                };
                let under = args.get("under").and_then(|v| v.as_str());
                let kind = args.get("type").and_then(|v| v.as_str());
                Ok(host::table_markdown(&list_table(under, kind)?))
            }
            _ => Err(format!("コマンド `{name}` はない")),
        }
    }
}

impl render::Guest for Wiki {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        match target {
            render::Target::Page(call) if call.name == "list" => {
                Ok(Some(render::Fragment::Table(page_table()?)))
            }
            _ => Ok(None),
        }
    }
}

/// 生成された書き出しの口は unsafe を使うので、ここでだけ許す。
#[allow(unsafe_code)]
mod export {
    use super::Wiki;
    crate::bindings::export!(Wiki with_types_in crate::bindings);
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: plugins.wiki.ai-guide
    #[test]
    fn guides_have_no_final_punctuation() {
        let i = instructions();
        assert!(!i.summary.trim().is_empty());
        let mut in_code = false;
        for g in &i.guides {
            assert!(!g.when.ends_with(['。', '、']));
            for line in g.content.lines() {
                if line.starts_with("```") {
                    in_code = !in_code;
                    continue;
                }
                if in_code {
                    continue;
                }
                assert!(!line.ends_with(['。', '、']), "{}: {line}", g.name);
            }
        }
    }

    // owldex-test: plugins.wiki.ai-guide
    #[test]
    fn writing_points_to_unindexed_guides() {
        let i = instructions();
        let writing = i.guides.iter().find(|g| g.name == "writing").unwrap();
        for g in i.guides.iter().filter(|g| !g.indexed) {
            assert!(
                writing
                    .content
                    .contains(&format!("owldex://guide/wiki/{}", g.name)),
                "{}",
                g.name
            );
        }
    }
}
