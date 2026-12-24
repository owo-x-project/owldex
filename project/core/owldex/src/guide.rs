//! AI への案内。フックで渡す要約とインデクスと、
//! 書き方の中身を出すリソース。

use owldex_plugin_host::{Manifest, guide_uri, index_line};
use serde_json::{Value, json};

// 本体の要約。owldex の概要と、どの作業でも守るルールだけを書く。インデクスは GUIDES から作る。
// tag::summary[]
const SUMMARY: &str = r#"owldex は、このリポジトリの `docs/` にある正本と、それにまつわる文書を管理する。
- `docs/` の配下は Edit と Write で書く。書いた直後に検査の結果が返るので、見つかった問題を直す
- `docs/` を探す・読むときは、owldex のツールを優先する
- ユーザーに伝えるときは、人向けでない識別子を使わない。必ず owldex://guide/conversation を読む"#;
// end::summary[]

/// 本体の書き方。
struct Guide {
    /// 何をするときに読むか
    when: &'static str,
    name: &'static str,
    content: &'static str,
    /// インデクスに載せるか。載せないものは、要約のルールから指す
    indexed: bool,
}

// tag::guides[]
const GUIDES: [Guide; 5] = [
    Guide {
        when: "正本を書く・直すとき",
        name: "conventions",
        content: CONVENTIONS,
        indexed: true,
    },
    Guide {
        when: "要件を実装する・テストを書くとき",
        name: "code",
        content: CODE,
        indexed: true,
    },
    Guide {
        when: "フェーズを閉じる前と、プルリクエストを出す前に、変更が正本と合っているかを照合するとき",
        name: "verify",
        content: VERIFY,
        indexed: true,
    },
    Guide {
        when: "ユーザーに伝えるとき",
        name: "conversation",
        content: CONVERSATION,
        indexed: false,
    },
    Guide {
        when: "根拠のリンクを添える・直すとき",
        name: "evidence",
        content: EVIDENCE,
        indexed: false,
    },
];
// end::guides[]

// tag::conventions[]
const CONVENTIONS: &str = r#"正本は `docs/specs/` に AsciiDoc で書く。合意したあるべき姿（仕様）だけを書く。コードがまだ追いついていなくても合意した仕様は書き、予定・状態・未決定の案・変更経緯は混ぜない。作業計画や不採用案は、それぞれの記録に分け、一時的な作業記録は残さない

読む人は、知りたいことを持って正本を開く。見出しをたどれば答えの場所に着き、そこを読めば答えが分かるように書く

文書ごとに答えること
- `index.adoc`: これは何か。何を含み、何を含まないか。ここだけの用語は何を指すか。知りたいことはどこに書いてあるか
- `requirements.adoc`: 外から見て何を満たすか（振る舞い、制約、品質）。どんな条件で、どうなるか。実現の方法は書かない
- `architecture.adoc`: 何に分かれ、それぞれが何を受け持ち、どうつながるか。横断する方針は何か
- `design.adoc`: 要件をどう満たすか（データ、処理、インターフェース）。どの順に動き、失敗したらどうなるか

残すこと
- 読む人の判断や行動が変わる事実を書く。条件、値、既定、上限、例外、失敗したときの動き、外から見える結果
- 一見おかしく見える決まりや、変えると困る決まりには、今も効いている理由を「〜ため」と添える。理由は経緯ではない
- 見出しの言い換え、どの製品にも言える心がけ（「使いやすくする」など）、コードを読めば分かる細部は書かない
- 決まっていない値や条件を推測で埋めない。ユーザーに確かめる
- 外部の製品・規格・サービスの事実に頼る記述には、公式の文書などへのリンクを根拠として積極的に添える。必須ではなく、裏付けを確かめたページがなければ添えない。添える・直すときは owldex://guide/evidence を読む
- コードの細部を見せたいときは、書き写さず、コードの中のタグで囲んだ範囲を `include::<相対パス>[tag=<名前>]` で示す。include の先は worktree の中のファイルにする

見つけやすくすること
- `requirements.adoc` のほかの文書では、最初の節の前に、その文書の要点を 1〜3 文で書く。`design.adoc` では全体の流れを書く。`:description:` やタイトルの繰り返しにしない
- 見出しだけで決まりが分かるように書く。要件の見出しには、読む人が探す条件や値を入れる（「予約できる」ではなく「30 分単位で、最長 4 時間まで予約できる」）。設計の節の見出しには、題目ではなく、そこで決めたことを書く（「条件」ではなく「条件は AND と除外だけで組み合わせる」）。画面の部品のように名前で探すものは、名前を見出しにしてよい
- 節の中は結論から書き、細部と例外を後に置く
- 要件が多い文書は、読む人が探す単位の小見出しで分ける
- 設計などの文書を分けて置いたノードの `index.adoc` には、「== 知りたいこと」の節を置き、見出しからは場所が分かりにくい疑問を 7 つまで選んで、答えのある要件や節へ xref でつなぐ。答えの値は書き写さない。節を指すときは、見出しの前の行に `[#<名前>]` を書く
- 並べて比べることは表に、順に起きることは番号付きの箇条書きにする。1 文には 1 つのことを書く
- 英語の語順を写した文、意味の伝わらない名詞の連結、独自の略語を使わない
- 書くことのない節は置かない

置き方
- 責務と独自の要件を持つまとまりをノード（ディレクトリ）にする。製品として知るべき仕様と、開発・保守のためだけに必要な仕様（開発環境、CI、制作で満たす決まりなど）は必ず別のノードに分ける。長くなっただけでは切らない
- 繰り返し使う手順そのものは正本に書かず、正本には手順が満たす条件だけを書く。wiki のプラグインが有効なら、手順は wiki に置く
- 上位ノードには全体像と責務の境界を書き、詳細は責務を持つノードに委ねる。同じことを複数のノードの要件に書かず、ほかのノードの要件が決めることは xref で指す
- ノードには `index.adoc` を必ず置き、ほかの 3 つは必要なものだけを置く。`index.adoc` しかないノードでは、要件を `index.adoc` の「== 要件」の節に書く。ほかのファイルを置いたら、要件を `requirements.adoc` に移す
- `index.adoc` の末尾に「== 文書」の節を、子のノードがあれば「== ノード」の節を置き、同じノードの文書と子のノードの `index.adoc` を xref で並べる。並べる順は、文書は requirements、architecture、design の順、子のノードは名前の順
- ノードとファイルの名前は、内容が分かる短い英語を小文字で書き、単語はハイフンでつなぐ
- 図などの付随ファイルは、使う正本と同じノードに `<名前>.<種類>.<拡張子>` で置き、正本からは `image::` で指す
- ルートの `index.adoc` からリンクをたどって、すべての文書と付随ファイルに届くようにする

形
- 文書の頭には `= タイトル`、`:description:`（1 行の説明）、`:toc: left` だけを書く
- 要件は必要かつ検証可能な単位に分け、1 つを説明リストの 1 項目で書く。行頭の `[[<ID>]]` に続けて見出しを書き、`::` の後に本文を書く。細部は `+` でつないだ open block に書く。`requirements.adoc` の説明リストの項目には、すべて ID を付ける
- 要件の ID は、ノードのパスをドットでつなぎ、最後に要件の名前を付ける（例: `commerce.checkout.card-payment`）。ルートの要件は名前だけにする。小文字の英字、数字、ハイフン、ドットだけを使い、連番は使わない
- ほかの文書への参照は `xref:<相対パス>#<ID>[<見出し>]`、同じ文書の中の参照は `xref:#<ID>[<見出し>]` で書く
- そのノードの要件はすべて、`design.adoc` か `architecture.adoc` のどちらかから xref で示す。節が満たす要件は、節の末尾の「満たす要件:」の行にまとめる。設計で足すことがない要件は「要件のとおりに作るもの」の節に並べる

要件の例。悪い例は、本文が見出しの言い換えで、何を作れば満たすのかが分からない

```asciidoc
// 悪い例
[[commerce.checkout.card-payment]]カードで支払える::
利用者がカードで支払えるようにする。

// 良い例
[[commerce.checkout.card-payment]]カードで支払える::
利用者は、登録済みのカードか、その場で入力したカードで注文を支払える。
+
--
* 3D セキュア認証に失敗したら、注文は確定せず、カートの中身を残す
* 決済代行が 10 秒以内に応答しなければ、失敗として扱う
--
```

`index.adoc` の例

```asciidoc
= 決済
:description: カートの中身を注文として確定し、支払いを受ける
:toc: left

カートの中身を注文として確定し、カードでの支払いを受ける。
返金と請求書は含まない（xref:../billing/index.adoc[請求] にある）。

== 用語

仮確保:: 支払いが済むまで、注文の品を在庫から取り置くこと。

== 知りたいこと

* 支払いに失敗したら注文はどうなるか: xref:requirements.adoc#commerce.checkout.card-payment[カードで支払える]
* 二重に請求しない仕組み: xref:design.adoc#idempotency[同じ注文の支払いは 1 回だけ通す]

== 文書

* xref:requirements.adoc[要件]
* xref:design.adoc[設計]
```

`design.adoc` の例

```asciidoc
= 決済の設計
:description: 注文の確定と支払いの順序、失敗したときの戻し方
:toc: left

在庫を仮確保してから決済代行に支払いを頼み、成功したときだけ注文を確定する。
どこで失敗しても、仮確保を解いてカートに戻す。

[#idempotency]
== 同じ注文の支払いは 1 回だけ通す

注文の ID を冪等キーとして決済代行に渡す。
応答を受け取れずに頼み直しても、決済代行は最初の結果を返す。

満たす要件: xref:requirements.adoc#commerce.checkout.card-payment[カードで支払える]
```"#;
// end::conventions[]

// tag::conversation[]
const CONVERSATION: &str = r#"ユーザーに伝えるときは、人が読んでも中身の分からない識別子を使わない
- 要件は ID ではなく、置かれている文書の題と要件の見出しで伝える（例: 決済の「カードで支払える」要件）
- ほかの識別子も、名前や中身で言い換える
- 根拠は、識別子の代わりにファイルへのリンクで示す
- ユーザーが自分から識別子を挙げたときと、ツールの引数に渡すときは使ってよい
- 日本語で伝えるときは、英語を安直に直訳した言い回しを使わない"#;
// end::conversation[]

// tag::evidence[]
const EVIDENCE: &str = r#"根拠は、外部の製品・規格・サービスの事実に頼る記述に添える、公式の文書などへのリンク。必須ではない。当てはまる記述を書く・直すときは、資料を探し、裏付けが取れたら積極的に添える

添える記述
- 外部の製品やサービスの仕様、制限、既定の値（API の回数の上限、待ち時間、対応する版など）
- 規格や法令の決まり
- OS やライブラリの性質のために選んだ作り方と、採らなかった案の理由

添えない記述
- 自分たちで合意した決まり。根拠は合意そのもので、外部のページは裏付けにならない
- 測った結果とユーザーの決定。外部の資料がないので、理由を文章で書く
- ソースコードで分かること。コードと要件は `owldex-impl:` と `owldex-test:` のコメントで結び付いている
- 一般に知られた考え方。リンクが飾りになり、確かめるべき根拠が埋もれる

資料の選び方
- 実際に開いて読み、その記述を裏付けていると確かめたページだけを添える。記憶や検索結果の要約から URL を書かない
- 公式の文書、規格の本文、公式のリリースノートや issue などの一次情報を選ぶ。個人の記事、質問サイト、まとめ、AI の回答は使わない
- 記述に当たる節を、アンカーの付いた URL で指す。トップページや目次を指さない
- 版ごとに中身が変わる文書は、使っている版に固定した URL があればそれを選ぶ
- 1 つの記述に 1 つを基本とし、裏付ける事実が分かれるときだけ増やす
- 裏付ける資料が見つからなければ添えない。似た話題のページで代えない。資料と記述が食い違ったら、どちらかに黙って合わせず、ユーザーに伝える

書き方
- 事実、値、理由は本文に書き、リンクで代えない。リンクが切れても本文だけで分かるようにする
- リンクの文字は資料の題にする。「こちら」や URL にしない。題の `[` と `]` は省く
- AsciiDoc の文書では、裏付ける文の末尾の句点の前に、脚注で添える。見出しと用語の名前には付けない
- 1 か所に複数の資料を添えるときは、1 つの脚注の中に `, `（半角のコンマと空白）で並べる。「、」でつなぐと、後ろのリンクがリンクにならない
- 取捨選択の記録では、脚注ではなく `sources` に書く
- 資料を確かめた日は正本に書かない

```asciidoc
// 1 つ
認証した呼び出しは 1 時間に 5,000 回までとするfootnote:[https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api[Rate limits for the REST API]]。

// 複数
……とするfootnote:[https://example.com/a#limits[資料 A], https://example.com/b#errors[資料 B]]。
```

根拠のある記述を直すときは、リンク先を開き直し、直した後の記述も裏付けているかを確かめる。裏付けなくなったリンクは、差し替えるか消す"#;
// end::evidence[]

// tag::code[]
const CODE: &str = r#"要件を実装するコードとテストのコードから、その要件をコメントで指す
- 実装のコードには `owldex-impl: <要件の ID>`、テストのコードには `owldex-test: <要件の ID>` と書く
- そのコードの言語のコメントで、1 行に 1 件だけを、単独の行で書く。ファイルの頭か、要件を実装する・確かめる関数やテストの直前に置く。shebang のような先頭に置くことが決まっている行の後ろに置き、ドキュメントのコメント（Go の package の説明など）に混ぜない
- テストは、ほかのノードの要件や、要件の一部だけを確かめるものでも、確かめている要件を指す
- 実装から指した要件をテストから指していなければ検査が示すので、テストを書いて指す
- 要件の ID が分からなければ `search` で探す

コードと正本に書くことを分ける
- 正本には、コードを読まなくても知りたいことを書く。満たすべきこと、構成と境界、データや処理やインターフェースの形
- コードには、その実現と、コードを読めば分かる細部を書き、細部を正本に書き写さない。正本で細部を見せたいときは、コードの範囲をタグで囲み、正本から include で示す

コメントは、読んで勘違いしそうなことと、後から「なぜこうしたのか」と疑問になりそうなことだけを書く。コードで表せることは書かない

`tag::<名前>[]` と `end::<名前>[]` のコメントで囲んだ範囲は、正本が include で表示している
- タグは消さない
- 中身を変えたら、`docs/specs/` を `tag=<名前>` で探し、include している文書の前後の記述が今の中身と合っているかを読んで確かめ、合わなければ正本を直す"#;
// end::code[]

// owldex-impl: claude-code.verify
// tag::verify[]
const VERIFY: &str = r#"変更をまとめて仕上げる前に、要件、テスト、実装を読み比べて、食い違いを見つける。フェーズを閉じる前と、プルリクエストを出す前に行う。既定のブランチで直接作業しているときは、push の前に行う

読み比べる要件を集める。次の 3 つを合わせたものとする
- MCP の `changes` が「変わった要件」に並べるもの。比べる相手を省くと、既定のブランチから分かれた所と比べる
- 同じ `changes` が「コードだけが変わった要件」に並べるもの
- 作業計画のフェーズが名指しした要件。正本を前のフェーズで直していると、差分には出ない。指しているコードは、MCP の `refs` で探す

要件ごとに、本文、それを指すテスト、それを指す実装を読む
- 印は、コードから要件を指す `owldex-impl:` と `owldex-test:` のコメント。コードの範囲は印から次の印の前までとするので、関係のない変更も混じる。「コードだけが変わった要件」は、先に差分を見て、その要件に関わらなければ飛ばす
- 「印が消えた」コードは、要件を満たす実装やテストがほかにあるかを確かめる
- 印やテストの名前だけで判断しない。テストが、要件に書いた条件、値、例外を確かめているかを読む
- 「指しているコードに変更なし」の要件は、文面を補っただけか、コードの直し忘れかを確かめる
- 「コードからの印なし」の要件は、方針や書き方の決まりなら印がなくてよい。実装したのに印がなければ付ける
- 消えた要件は、その振る舞いがコードに残っていないかを確かめる

結果を次の 3 つに分け、根拠の場所（ファイルと行）を添えてユーザーに伝える
- 合っている
- 食い違う
- 確かめられない。動かさないと分からないもの、submodule の中など

食い違ったとき
- コードを直すのを基本とする
- 正本を直す方がよければ、ユーザーに確かめてから直す。コードに合わせて黙って正本を書き換えない
- 直したら、その要件をもう一度読み比べる

結果を残すファイルは作らない"#;
// end::verify[]

/// 本体のインデクスの行。
pub fn core_index() -> Vec<String> {
    GUIDES
        .iter()
        .filter(|g| g.indexed)
        .map(|g| index_line(g.when, &guide_uri(None, g.name)))
        .collect()
}

/// 本体の要約とインデクス。
pub fn core_instructions() -> String {
    let mut lines = vec![SUMMARY.to_string()];
    lines.extend(core_index());
    lines.join("\n")
}

/// 本体と、用意できたプラグインの要約とインデクス。`pending` は、宣言されていて、まだ用意できていないプラグイン。
pub fn instructions<'a>(
    manifests: impl Iterator<Item = &'a Manifest>,
    pending: &[String],
) -> String {
    let mut parts = vec![core_instructions()];
    parts.extend(manifests.filter_map(plugin_text));
    parts.extend(pending.iter().map(|name| pending_text(name)));
    parts.join("\n\n")
}

/// プラグインの要約とインデクスに、`plugin` のツールで呼ぶコマンドと、書き出しの形式を添える。
fn plugin_text(m: &Manifest) -> Option<String> {
    let mut lines = vec![];
    match m.instructions_text() {
        Some(text) => lines.push(text),
        None if m.commands.is_empty() && m.export_formats.is_empty() => return None,
        None => lines.push(format!("[{}]", m.name)),
    }
    for c in &m.commands {
        lines.push(format!(
            "- コマンド `{}`（plugin のツールで呼ぶ）: {}",
            c.name, c.description
        ));
    }
    for f in &m.export_formats {
        lines.push(format!("- 書き出しの形式 `{}`: {}", f.name, f.description));
    }
    Some(lines.join("\n"))
}

/// 宣言されていて、取得かコンパイルの途中のプラグイン。
// tag::pending[]
fn pending_text(name: &str) -> String {
    format!("[{name}] 準備中。用意できると {INDEX_URI} に案内が載り、そのまま使えるようになる")
}
// end::pending[]

/// MCP の指示文は有効なプラグインの数に依存させない。
pub const MCP_INSTRUCTIONS: &str = "owldex はリポジトリの正本を管理する。フックで案内を受け取っていないときは owldex://guide/index を読んでから進める";
const INDEX_URI: &str = "owldex://guide/index";

/// フックの案内が長い場合もプラグインを無効にせず、全体のリソースへ誘導する。
pub fn hook_instructions(manifests: &[Manifest], pending: &[String]) -> String {
    let full = instructions(manifests.iter(), pending);
    if full.encode_utf16().count() <= 9000 {
        return full;
    }
    let fallback = format!(
        "{}\n\n有効なプラグインの要約とインデクスは {INDEX_URI} を読んでから進める",
        core_instructions()
    );
    if fallback.encode_utf16().count() <= 9000 {
        fallback
    } else {
        MCP_INSTRUCTIONS.to_string()
    }
}

/// プラグインの書き方のリソースの URI の形。
const PLUGIN_GUIDE_TEMPLATE: &str = "owldex://guide/{plugin}/{name}";

/// リソースの一覧。本体の書き方と案内の全体に、そのとき用意できているプラグインの書き方を足す。
/// プラグインの書き方はテンプレートでも示すが、テンプレートから URI を作って読むかはクライアントによるので、一覧にも載せる。
pub fn resource_list(manifests: &[Manifest]) -> Vec<Value> {
    let mut out: Vec<Value> = GUIDES
        .iter()
        .map(|g| resource(guide_uri(None, g.name), g.name, g.when))
        .collect();
    out.push(resource(
        INDEX_URI.to_string(),
        "index",
        "owldex の案内を確認するとき",
    ));
    for m in manifests {
        for g in m.instructions.iter().flat_map(|i| &i.guides) {
            out.push(resource(
                guide_uri(Some(&m.name), &g.name),
                &format!("{}/{}", m.name, g.name),
                &g.when,
            ));
        }
    }
    out
}

/// リソースのテンプレート。プラグインの書き方は、この形の URI で読む。
pub fn resource_templates() -> Vec<Value> {
    vec![json!({
        "uriTemplate": PLUGIN_GUIDE_TEMPLATE,
        "name": "plugin-guide",
        "description": "有効なプラグインの書き方。プラグインの名前と書き方の名前は owldex://guide/index に載る",
        "mimeType": "text/plain",
    })]
}

/// リソースの中身。読んだときに用意できているプラグインから作る。ないリソースは `None`。
pub fn read_resource(uri: &str, manifests: &[Manifest], pending: &[String]) -> Option<String> {
    if uri == INDEX_URI {
        return Some(instructions(manifests.iter(), pending));
    }
    if let Some(g) = GUIDES.iter().find(|g| guide_uri(None, g.name) == uri) {
        return Some(g.content.to_string());
    }
    manifests.iter().find_map(|m| {
        m.instructions
            .iter()
            .flat_map(|i| &i.guides)
            .find(|g| guide_uri(Some(&m.name), &g.name) == uri)
            .map(|g| g.content.clone())
    })
}

fn resource(uri: String, name: &str, when: &str) -> Value {
    json!({
        "uri": uri,
        "name": name,
        "description": format!("{when}に読む"),
        "mimeType": "text/plain",
    })
}

/// 編集の直後の検査で、問題を出した本体かプラグインのインデクスを、指示文と同じ形で返す。
/// `rules` は問題の規則の名前。プラグインの規則は `<プラグインの名前>/` で始まる。
pub fn index_for<'a>(
    rules: impl Iterator<Item = &'a str>,
    manifests: impl Iterator<Item = &'a Manifest>,
) -> String {
    let rules: Vec<&str> = rules.collect();
    let mut parts = vec![];
    if rules.iter().any(|r| !r.contains('/')) {
        parts.push(core_index().join("\n"));
    }
    for m in manifests {
        let index = m.index();
        if index.is_empty() || !rules.iter().any(|r| r.split('/').next() == Some(&m.name)) {
            continue;
        }
        parts.push(format!("[{}]\n{}", m.name, index.join("\n")));
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod hook_tests {
    use super::*;

    // owldex-test: lite.skills
    // owldex-test: conventions.evidence
    #[test]
    fn 根拠の書き方は_軽い版の_references_と同じ中身にする() {
        let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for skill in [
            "claude-code-lite/skills/specs",
            "plugins/decisions/lite/skills/decisions",
            "plugins/wiki/lite/skills/wiki",
        ] {
            let path = project.join(skill).join("references/evidence.md");
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("{EVIDENCE}\n"),
                "{skill}"
            );
        }
        assert!(CONVENTIONS.contains("owldex://guide/evidence"));
    }

    // owldex-test: lite.skills
    // owldex-test: claude-code.verify
    #[test]
    fn 照合の手順は_要件の集め方のほかを_軽い版と同じ中身にする() {
        let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let skill =
            std::fs::read_to_string(project.join("claude-code-lite/skills/verify/SKILL.md"))
                .unwrap();
        for line in VERIFY
            .lines()
            .filter(|l| !l.contains("`changes`") && !l.contains("`refs`"))
        {
            assert!(skill.contains(line), "{line}");
        }
        assert!(skill.contains("scripts/changes.sh"));
        assert!(
            core_index()
                .iter()
                .any(|l| l.contains("owldex://guide/verify"))
        );
    }

    #[test]
    fn 長い案内は全体のリソースを案内する() {
        let manifest = Manifest {
            name: "long".into(),
            version: "0.1.0".into(),
            directory: None,
            documents: false,
            attached_forms: vec![],
            attributes: vec![],
            check_scope: Default::default(),
            rules: vec![],
            block_macros: vec![],
            export_formats: vec![],
            commands: vec![],
            ui: Default::default(),
            instructions: Some(owldex_plugin_host::Instructions {
                summary: "あ".repeat(11000),
                guides: vec![],
                reads: vec![],
            }),
            interfaces: vec![],
        };
        let context = hook_instructions(std::slice::from_ref(&manifest), &[]);
        assert!(context.contains(INDEX_URI));
        assert!(context.encode_utf16().count() <= 9000);
        assert!(instructions([&manifest].into_iter(), &[]).contains("あ".repeat(11000).as_str()));
    }

    // owldex-test: plugin-host.ai-instructions
    #[test]
    fn インデクスに載せない書き方もリソースに出す() {
        let guide = |name: &str, indexed| owldex_plugin_host::Guide {
            when: format!("{name}を読むとき"),
            name: name.into(),
            content: format!("{name}の中身"),
            indexed,
        };
        let manifest = Manifest {
            name: "p".into(),
            version: "0.1.0".into(),
            directory: None,
            documents: false,
            attached_forms: vec![],
            attributes: vec![],
            check_scope: Default::default(),
            rules: vec![],
            block_macros: vec![],
            export_formats: vec![],
            commands: vec![],
            ui: Default::default(),
            instructions: Some(owldex_plugin_host::Instructions {
                summary: "要約".into(),
                guides: vec![guide("writing", true), guide("sample", false)],
                reads: vec![],
            }),
            interfaces: vec![],
        };
        let text = instructions([&manifest].into_iter(), &[]);
        assert!(text.contains("owldex://guide/p/writing"));
        assert!(!text.contains("owldex://guide/p/sample"));
        let manifests = std::slice::from_ref(&manifest);
        assert_eq!(
            read_resource("owldex://guide/p/sample", manifests, &[]).as_deref(),
            Some("sampleの中身")
        );
    }
}
