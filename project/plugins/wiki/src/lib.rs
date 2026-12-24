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
            guide(
                "wiki の文書に書くことと、文書の頭を決めるとき",
                "format",
                FORMAT,
                false,
            ),
            guide(
                "手順書、環境構築、リリースの手順を書くとき",
                "example-task",
                EXAMPLE_TASK,
                false,
            ),
            guide(
                "障害の切り分けや、つまずきの対処を書くとき",
                "example-troubleshooting",
                EXAMPLE_TROUBLESHOOTING,
                false,
            ),
            guide(
                "リサーチや計測の結果を書き残すとき",
                "example-research",
                EXAMPLE_RESEARCH,
                false,
            ),
            guide(
                "外部のサービスの癖や上限を書き残すとき",
                "example-limits",
                EXAMPLE_LIMITS,
                false,
            ),
            guide(
                "業務の知識や用語を書き残すとき",
                "example-concept",
                EXAMPLE_CONCEPT,
                false,
            ),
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
- 障害の事後検証と議事録は、専用の置き場を作らず中身で分ける。対処は wiki、再発防止は作業計画、決まりは正本に書く
- 迷ったら「あるべき姿を変えたら書き換わるか」で分ける。書き換わるなら正本に書く

正本との分け方
- 手順そのものは wiki に置き、手順が満たすべき条件は正本に置いて、wiki の手順から正本を xref で指す
- 正本から wiki を指さない。正本は wiki がなくても読めるように書く

書き方
- 書く前に、`owldex://guide/wiki/reading` の探し方で既にある文書を探し、あれば書き足す
- 置き場所と名前は `owldex://guide/wiki/layout` を読んで決める
- 内容ごとに書くこと、文書の頭、見本の選び方は `owldex://guide/wiki/format` を読む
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
  - `troubleshooting`: 症状と対処
  - `reference`: 調べて分かった外の事実
  - `concept`: 背景や業務の知識
- `:wiki-verified:` は任意。確かめた日と確かめた者を `2026-12-21 human` か `2026-12-21 ai` と書く
- `:wiki-stale-after:` は任意。確かめ直す日を `2027-06-30` と書く。この日を過ぎた文書は一覧で「古い」と示す
- `:wiki-superseded-by:` は任意。置き換えた先の wiki の文書を、この文書からの相対パスで書く
- 出典は属性にせず、本文の中にリンクか脚注で書く

よくある内容と、書くこと

| 内容 | 種類 | 書くこと | 書かないこと |
|---|---|---|---|
| 手順書、環境構築、リリース | 手順（`task`） | 前提、手順、結果の確かめ方、戻し方 | 背景の説明 |
| 障害対応 | 症状と対処（`troubleshooting`） | 症状（エラー文はそのまま）、影響、切り分け、応急処置、恒久対処 | 起きた日ごとの記録 |
| リサーチ、計測 | 外の事実（`reference`） | 問い、分かったこと、調べた条件、分からなかったこと | 採否の決定 |
| 外部サービスの癖、上限 | 外の事実（`reference`） | 値、条件、出典、確かめ直す日 | 使い方の手順 |
| 業務知識、用語 | 背景（`concept`） | 何か、なぜ要るか、範囲、例 | システムが満たす決まり |

内容に合う 1 つを読んでから書く
- 手順書、環境構築、リリース: `owldex://guide/wiki/example-task`
- 障害対応: `owldex://guide/wiki/example-troubleshooting`
- リサーチ、計測: `owldex://guide/wiki/example-research`
- 外部サービスの癖、上限: `owldex://guide/wiki/example-limits`
- 業務知識、用語: `owldex://guide/wiki/example-concept`"#;

const EXAMPLE_TASK: &str = r#"書き方
- 題は動作で書き、1 つの手順に 1 つの動作を書く
- 目的と場所を動作より先に書く（「本番の管理画面で、対象の版を選ぶ」）
- 方法は最も良い 1 つに絞る
- 取り消せない操作の前に、確かめることを置く
- コマンドは、そのまま動く形で書き、読む人が置き換える所を `<名前>` で示す
- 使って違いに気づいたら、その場で直す
- 節は「前提」「手順」「結果の確かめ方」「元に戻す」の順に置く。戻せない手順なら、「元に戻す」にそのことを書く
- 背景の説明は書かない

見本

```asciidoc
= 本番を前の版に戻す
:description: 出した版に問題があったときに、本番を 1 つ前の版に戻す手順
:toc: left
:wiki-type: task
:wiki-verified: 2026-12-21 human

== 前提

* 本番の管理画面に入る権限がある
* 戻す先の版の番号が分かっている

== 手順

. 今の版で、データベースの列を消したか変えたかを変更履歴で確かめる。消したか変えたなら、戻すと動かないので、ここで止めて担当の人に知らせる
. 本番の管理画面で、対象の版を選ぶ
. 「戻す」を押す

== 結果の確かめ方

画面の下の版の番号が、選んだ版になっている。

== 元に戻す

同じ手順で、戻す前の版を選ぶ。
```"#;

const EXAMPLE_TROUBLESHOOTING: &str = r#"書き方
- 症状から探せるように、エラーの文は言い換えず、そのまま写す
- 節は「症状」「影響」「切り分け」「応急処置」「恒久対処」の順に置く
- 切り分けは、確かめることと、その結果でどれに進むかを組で書く
- 応急処置（まず動くようにすること）と、恒久対処（もう起きないようにすること）を分ける
- 起きた日ごとの記録は書かない。同じ症状がまた起きたら、この文書を直す

見本

```asciidoc
= 注文の画面に 503 が出る
:description: 注文の画面に 503 が出て支払えないときの切り分けと対処
:toc: left
:wiki-type: troubleshooting
:wiki-verified: 2026-12-21 human

== 症状

注文の画面に次の文が出る。

----
503 Service Unavailable: no healthy upstream
----

== 影響

すべての利用者が注文を確定できない。商品の閲覧はできる。

== 切り分け

. 管理画面で、注文のサーバーの台数を見る。0 台なら「応急処置」に進む
. 1 台以上あるなら、サーバーの記録を `connection refused` で探す。あれば、データベースにつながっていないので、データベースの状態を確かめる

== 応急処置

管理画面で、注文のサーバーを起動し直す。

== 恒久対処

サーバーが止まった原因を記録から調べて直す。メモリの不足なら、割り当てを増やす。
```"#;

const EXAMPLE_RESEARCH: &str = r#"書き方
- 事実を集めるもので、決めるものではない。採った結論は正本に、採らなかった理由は取捨選択の記録に書く
- 節は「問い」「分かったこと」「調べた条件」「比較」「分からなかったこと」の順に置く。比べるものがなければ「比較」は置かない
- 「分かったこと」は、問いへの答えから書く
- 事実と推測を分け、推測には推測と書く
- 版、日付、測った条件を書く
- 比較は、先に基準を決めて表にする
- 調べて分かった外の事実には、出典を脚注で添える

見本

```asciidoc
= 一覧の画面を速くする方法の計測
:description: 1 万件の注文の一覧を返す時間を、索引とキャッシュで比べた結果
:toc: left
:wiki-type: reference
:wiki-verified: 2026-12-21 ai
:wiki-stale-after: 2027-06-30

== 問い

1 万件の注文の一覧を、1 秒以内に返せるか。

== 分かったこと

* 索引を足すだけで 0.4 秒になり、1 秒に収まる
* キャッシュも足すと 0.1 秒になるが、注文の直後は古い一覧が出る
* 件数が増えると索引だけでは足りなくなると推測する。10 万件では測っていない

== 調べた条件

* 2026-12-21 に、検証の環境（2 CPU、メモリ 4 GB）で測った
* PostgreSQL 17、注文 1 万件。10 回測った中央値

== 比較

[cols="1,1,2"]
|===
|方法 |返す時間 |注文の直後の一覧

|今のまま
|3.2 秒
|新しい

|索引
|0.4 秒
|新しい

|索引とキャッシュ
|0.1 秒
|最大 60 秒古い
|===

== 分からなかったこと

* 同時に使う人が多いときの時間
```"#;

const EXAMPLE_LIMITS: &str = r#"書き方
- 値、値が当てはまる条件、出典、確かめ直す日を書く
- 値は変わるので、`:wiki-stale-after:` を必ず書く
- 上限に達したときや、条件を外れたときに何が起きるかも書く
- 書いてあることと実際の動きが違ったら、試した日と条件を添えて、実際の動きを書く
- 使い方の手順は書かない

見本

```asciidoc
= GitHub の API の呼び出しの上限
:description: GitHub の REST API の呼び出しの上限と、上限に達したときの返り方
:toc: left
:wiki-type: reference
:wiki-verified: 2026-12-21 ai
:wiki-stale-after: 2027-06-30

上限は、認証の仕方で決まる{empty}footnote:[https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api[Rate limits for the REST API]]。

[cols="1,1"]
|===
|呼び出し方 |1 時間の上限

|認証なし
|60 回

|個人のトークンで認証
|5,000 回
|===

上限を超えると、`403` か `429` が返り、`x-ratelimit-remaining` が `0` になる。
`x-ratelimit-reset` の時刻まで待ってから呼び直す。
```"#;

const EXAMPLE_CONCEPT: &str = r#"書き方
- 何か、なぜ要るか、当てはまる範囲、例を書く
- 最初の段落だけで、何のことかが分かるように書く
- 例は、実際の値を入れて書く
- システムが満たす決まりは書かない。正本に書く

見本

```asciidoc
= 締め日と請求の流れ
:description: 取引先ごとの締め日と、請求書を出すまでの業務の流れ
:toc: left
:wiki-type: concept
:wiki-verified: 2026-12-21 human

締め日は、その日までの取引を 1 枚の請求書にまとめる区切りの日。
取引先ごとに契約で決まる。

== なぜ要るか

取引のたびに請求すると、取引先の支払いの手続きが増えるため、月に 1 回にまとめる。

== 範囲

法人の取引先だけにある。個人の利用者は注文のたびに支払うので、締め日はない。

== 例

締め日が 20 日の取引先が 12 月 21 日に注文すると、1 月 20 日締めの請求書に載る。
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
        let of = |name: &str| i.guides.iter().find(|g| g.name == name).unwrap();
        for g in i.guides.iter().filter(|g| !g.indexed) {
            // 見本は「形式」から、ほかは「書くとき」から指す。
            let from = if g.name.starts_with("example-") {
                "format"
            } else {
                "writing"
            };
            assert!(
                of(from)
                    .content
                    .contains(&format!("owldex://guide/wiki/{}", g.name)),
                "{}",
                g.name
            );
        }
    }
}
