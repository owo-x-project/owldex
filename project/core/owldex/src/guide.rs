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
const GUIDES: [Guide; 3] = [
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
        when: "ユーザーに伝えるとき",
        name: "conversation",
        content: CONVERSATION,
        indexed: false,
    },
];
// end::guides[]

// tag::conventions[]
const CONVENTIONS: &str = r#"正本は `docs/specs/` に AsciiDoc で書く。合意したあるべき姿（仕様）だけを書く。コードがまだ追いついていなくても合意した仕様は書き、予定・状態・未決定の案・変更経緯は混ぜない。作業計画や不採用案は、それぞれの記録に分け、一時的な作業記録は残さない

置き方
- 責務と独自の要件を持つまとまりをノードにする。製品として知るべき仕様と、開発・保守のためだけに必要な仕様（開発環境、CI、制作で満たす決まりなど）は必ず別のノードに分ける。長くなっただけでは切らない
- 繰り返し使う手順そのものは正本に書かず、正本には手順が満たす条件だけを書く。wiki のプラグインが有効なら、手順は wiki に置く
- 上位ノードには全体像と責務の境界を書き、詳細は責務を持つノードに委ねる
- ノードには `index.adoc` を必ず置き、必要なものだけ `requirements.adoc`、`architecture.adoc`、`design.adoc` を置く
  - `index.adoc`: そのノードが何か、範囲、用語、同じノードの文書と子のノードへのリンク
  - `requirements.adoc`: 外から見て満たすべきこと（振る舞い、制約、品質）。実現の方法は書かない
  - `architecture.adoc`: 構成要素の分け方、境界、要素どうしの関係、横断する方針
  - `design.adoc`: そのノードが要件をどう満たすか（データ、処理、インターフェース）
- `index.adoc` しかないノードでは、要件を `index.adoc` の「== 要件」の節に書く。ほかのファイルを置いたら、要件を `requirements.adoc` に移す
- `index.adoc` の末尾に「== 文書」の節を、子のノードがあれば「== ノード」の節を置き、同じノードの文書と子のノードの `index.adoc` を xref で並べる。並べる順は、文書は requirements、architecture、design の順、子のノードは名前の順
- ノードとファイルの名前は、内容が分かる短い英語を小文字で書き、単語はハイフンでつなぐ
- 図などの付随ファイルは、使う正本と同じノードに `<名前>.<種類>.<拡張子>` で置き、正本からは `image::` で指す
- ルートの `index.adoc` からリンクをたどって、すべての文書と付随ファイルに届くようにする
- 同じことを複数のノードの要件に書かない。ほかのノードの要件が決めることは、そのノードの要件を xref で指す

書き方
- 文書の頭には `= タイトル`、`:description:`（1 行の説明）、`:toc: left` だけを書く
- 要件は必要かつ検証可能な単位に分け、条件・振る舞い・制約を明確にする。1 つを説明リストの 1 項目で書く。行頭の `[[<ID>]]` に続けて見出しを書き、`::` の後に本文を書く。細部は `+` でつないだ open block に書く。`requirements.adoc` の説明リストの項目には、すべて ID を付ける
- 要件の ID は、ノードのパスをドットでつなぎ、最後に要件の名前を付ける（例: `commerce.checkout.card-payment`）。ルートの要件は名前だけにする。小文字の英字、数字、ハイフン、ドットだけを使い、連番は使わない
- ほかの文書への参照は `xref:<相対パス>#<ID>[<見出し>]`、同じ文書の中の参照は `xref:#<ID>[<見出し>]` で書く
- `design.adoc` と `architecture.adoc` はセクションで自由に構成する。そのノードの要件はすべて、`design.adoc` か `architecture.adoc` のどちらかから xref で示す。設計で足すことがない要件は「要件のとおりに作るもの」の節に並べる
- 正本には、コードを読まなくても知りたいことを書き、コードを読めば分かる細部は書かない。コードの細部を見せたいときは、書き写さず、コードの中のタグで囲んだ範囲を `include::<相対パス>[tag=<名前>]` で示す。include の先は worktree の中のファイルにする
- 目的・範囲から全体像、責務、振る舞い、制約へと、読者が自然に理解できる順序で書く。英語の語順を写した文、意味の伝わらない名詞の連結、独自の略語を使わない

要件の例

```asciidoc
== 支払い

[[commerce.checkout.card-payment]]カードで支払える::
利用者は登録済みのカードで注文を支払える。
+
--
* 3D セキュア認証に失敗したら、注文は確定しない
--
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
