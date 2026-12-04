//! AI への案内。MCP サーバーの指示文（本体と有効なプラグインの要約とインデクス）と、
//! 書き方の中身を出すリソース。

use owldex_plugin_host::{Manifest, guide_uri, index_line};
use serde_json::{Value, json};

/// 本体の要約。
const SUMMARY: &str = "\
owldex は、このリポジトリの `docs/` にある正本（`docs/specs/`）、取捨選択の記録、作業計画を管理する。
- 正本と `docs/` の配下のファイルは Edit と Write で書く。書いた直後に検査の結果が返るので、見つかった問題を直す
- 正本を探すときは `search`、要件や文書を参照している箇所を探すときは `refs`、全体を検査するときは `check` を使う
- ノードや文書を移すときは、要件の ID と参照をまとめて書き換える `mv` を使う
- プラグインの形式で書き出すときは `export` を使う
- ユーザーに伝えるときは、要件の ID、取捨選択の記録の ID、作業計画のフェーズの番号などの人向けでない識別子を使わない。要件はノードの名前と見出しで、フェーズは内容で伝え、根拠はファイルへのリンクで示す。ユーザーが自分から挙げたときと、道具の引数に渡すときは使ってよい";

/// 本体の書き方。何をするときに読むか、名前、中身。
const GUIDES: [(&str, &str, &str); 1] = [(
    "正本を書く・直すとき",
    "conventions",
    include_str!("../../../../docs/specs/conventions/index.adoc"),
)];

/// 本体のインデクスの行。
pub fn core_index() -> Vec<String> {
    GUIDES
        .iter()
        .map(|(when, name, _)| index_line(when, &guide_uri(None, name)))
        .collect()
}

/// 本体の要約とインデクス。
pub fn core_instructions() -> String {
    let mut lines = vec![SUMMARY.to_string()];
    lines.extend(core_index());
    lines.join("\n")
}

/// サーバーの指示文。本体と、有効なプラグインの要約とインデクス。
pub fn instructions<'a>(manifests: impl Iterator<Item = &'a Manifest>) -> String {
    let mut parts = vec![core_instructions()];
    parts.extend(manifests.filter_map(Manifest::instructions_text));
    parts.join("\n\n")
}

/// リソースの一覧と中身。MCP サーバーがつないだときに受け取り、つないでいる間はこれを返す。
pub fn resources<'a>(manifests: impl Iterator<Item = &'a Manifest>) -> Vec<Value> {
    let mut out: Vec<Value> = GUIDES
        .iter()
        .map(|(when, name, content)| resource(guide_uri(None, name), name, when, content))
        .collect();
    for m in manifests {
        for g in m.instructions.iter().flat_map(|i| &i.guides) {
            out.push(resource(
                guide_uri(Some(&m.name), &g.name),
                &format!("{}/{}", m.name, g.name),
                &g.when,
                &g.content,
            ));
        }
    }
    out
}

fn resource(uri: String, name: &str, when: &str, content: &str) -> Value {
    json!({
        "uri": uri,
        "name": name,
        "description": format!("{when}に読む"),
        "mimeType": "text/plain",
        "text": content,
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
