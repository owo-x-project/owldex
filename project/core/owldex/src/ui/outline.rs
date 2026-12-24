//! 正本全体の見出しの一覧。ノード、見出し、本文の順に、折りたたみを開いて読む。
//! 本文は開いたときに取るので、ここでは見出しと、差分で変わった段落だけを置く。

use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use maud::{Markup, html};

use super::{
    diff::Change,
    html::Node,
    map::{self, Unit},
    page::Item,
    parent,
};

/// 一覧の 1 項目。要件か節。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// 地図の点と同じ形の名前。
    pub key: String,
    pub doc: String,
    pub id: String,
    pub requirement: bool,
    pub label: String,
    /// 要件を囲む小見出し。
    pub section: String,
    pub change: Option<Change>,
    /// 差分の印を付けた見出しと本文の HTML。
    pub marked: Option<(String, String)>,
    /// 本文が変わったかを見分ける値。
    pub version: String,
    /// 本文のブロックのソースの行。
    pub lines: Vec<usize>,
}

/// 文書の頭で変わった題や属性。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Head {
    pub doc: String,
    /// 名前、古い値、新しい値。
    pub rows: Vec<(String, Option<String>, Option<String>)>,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Outline {
    /// 文書の題。
    pub titles: BTreeMap<String, String>,
    pub entries: Vec<Entry>,
    pub heads: Vec<Head>,
    /// 変わったのに、見出しにも本文にも変わった所が出ない文書。
    pub silent: Vec<String>,
}

impl Outline {
    /// 引数は `Map::build` と同じ。`heads`、`titles`、`silent` は空のまま返す。
    pub fn build(docs: &[(String, Vec<Node>)], gone: &[(String, Vec<Node>)]) -> Self {
        let mut entries = vec![];
        for (doc, nodes) in docs.iter().chain(gone) {
            let mut section = String::new();
            for u in map::units(nodes) {
                if !u.requirement {
                    section = u.label(doc, u.change == Some(Change::Gone));
                    if u.id.is_empty() || section == "要件" || u.is_links() {
                        section.clear();
                    }
                }
                // 差分では、地図の点にしない見出しだけの節やリンクの節も、変わっていれば出す。
                if u.point().is_some() || u.change.is_some() {
                    entries.push(entry(doc, &u, &section));
                }
            }
        }
        Self {
            entries,
            ..Self::default()
        }
    }

    /// 文書 `doc` の `lines` の行にあるブロックを含む項目を、`generation` が変わるたびに取り直させる。
    pub fn refresh_at(&mut self, doc: &str, lines: &[usize], generation: u64) {
        for e in self.entries.iter_mut().filter(|e| e.doc == doc) {
            if e.lines.iter().any(|l| lines.contains(l)) {
                e.version = format!("{}-{generation}", e.version);
            }
        }
    }

    pub fn changed(&self, requirement: bool, change: Change) -> usize {
        self.entries
            .iter()
            .filter(|e| e.requirement == requirement && e.change == Some(change))
            .count()
    }
}

fn entry(doc: &str, u: &Unit, section: &str) -> Entry {
    let gone = u.change == Some(Change::Gone) || u.point() == Some(true);
    let body = map::to_html(&u.body);
    let mut lines = vec![];
    for n in &u.body {
        super::html::walk(std::slice::from_ref(*n), &mut |e| {
            lines.extend(
                e.attr("data-source-line")
                    .and_then(|l| l.parse::<usize>().ok()),
            );
        });
    }
    let mut hash = DefaultHasher::new();
    body.hash(&mut hash);
    Entry {
        key: u.key(doc, gone),
        doc: doc.to_string(),
        id: u.id.clone(),
        requirement: u.requirement,
        label: u.label(doc, gone),
        section: if u.requirement {
            section.to_string()
        } else {
            String::new()
        },
        change: if gone { Some(Change::Gone) } else { u.change },
        marked: u.change.map(|_| (map::to_html(&u.title), body)),
        version: format!("{:016x}", hash.finish()),
        lines: if gone { vec![] } else { lines },
    }
}

/// 描くのに要る、一覧の外のもの。
pub struct Look<'a> {
    /// ノードの名前と説明。
    pub node: &'a dyn Fn(&str) -> (String, String),
    /// 飾った HTML。変わった段落だけか（`false` なら本文のすべて）と一緒に返す。
    pub changed: &'a dyn Fn(&Entry) -> (Markup, bool),
    /// 本文を取る URL、文書で開く URL、一覧の中の項目への URL、ソースの差分の URL。
    pub body_url: &'a dyn Fn(&str) -> String,
    pub doc_url: &'a dyn Fn(&Entry) -> Option<String>,
    pub item_url: &'a dyn Fn(&str) -> String,
    pub source_url: &'a dyn Fn(&str) -> String,
    /// 差分の相手の名前。
    pub against: Option<&'a str>,
    /// 見直しの候補の項目と、その参照先の名前と見出し。
    pub review: Vec<(&'a Entry, Vec<(String, String)>)>,
    /// 変わったのに、指しているコードに変更のない要件と、そのコード。
    pub stale: Vec<(&'a Entry, Vec<Item>)>,
    /// 増えたか変わったのに、コードからの印のない要件。
    pub unmarked: Vec<&'a Entry>,
}

/// 開く深さ。
const DEPTHS: [(&str, &str); 3] = [
    ("node", "ノード"),
    ("head", "見出し"),
    ("text", "変わった文"),
];

/// 差分の最初の深さを「見出し」にする、変わった所の数。
const MANY: usize = 60;

// owldex-impl: ui.outline
pub fn draw(o: &Outline, look: &Look) -> Markup {
    let changes = o.entries.iter().filter(|e| e.change.is_some()).count();
    let depth = match look.against {
        None => "node",
        Some(_) if changes > MANY => "head",
        Some(_) => "text",
    };
    let mut nodes: BTreeMap<&str, Vec<&Entry>> =
        o.titles.keys().map(|d| (parent(d), vec![])).collect();
    for e in &o.entries {
        nodes.entry(parent(&e.doc)).or_default().push(e);
    }
    for h in &o.heads {
        nodes.entry(parent(&h.doc)).or_default();
    }
    let touched = |path: &str| {
        nodes[path].iter().any(|e| e.change.is_some())
            || o.heads.iter().any(|h| parent(&h.doc) == path)
            || o.silent.iter().any(|d| parent(d) == path)
    };
    // 文字列のまま並べると `ui-kit` が `ui` と `ui/forms` の間に入るので、区切りごとに比べる。
    let mut order: Vec<&str> = nodes.keys().copied().collect();
    order.sort_by(|a, b| a.split('/').cmp(b.split('/')));
    let (first, rest): (Vec<&str>, Vec<&str>) = order
        .into_iter()
        .partition(|p| look.against.is_none() || touched(p));
    html! {
        div .outline .comparing[look.against.is_some()] data-depth=(depth) {
            div .outline-head {
                @if let Some(against) = look.against { (summary(o, against, look.review.len() + look.stale.len())) }
                div .seg .depths role="group" aria-label="開く深さ" {
                    @for (key, label) in DEPTHS.iter().take(if look.against.is_some() { 3 } else { 2 }) {
                        button type="button" .on[*key == depth] aria-pressed=(if *key == depth { "true" } else { "false" }) data-depth=(key) { (label) }
                    }
                }
            }
            @if nodes.is_empty() { p .outline-note { "まだ要件も節もない" } }
            @if look.against.is_some() && first.is_empty() { p .outline-note { "変わった所はない" } }
            @for path in &first { (node(o, look, path, &nodes[path], depth)) }
            @if !rest.is_empty() {
                details .rest #rest {
                    summary { "ほか " (rest.len()) " ノードは変わっていない" }
                    @for path in &rest { (node(o, look, path, &nodes[path], "node")) }
                }
            }
            @if look.against.is_some() { (review(look)) }
        }
    }
}

/// 差分の件数。要件と、設計などの節を分けて示す。
fn summary(o: &Outline, against: &str, review: usize) -> Markup {
    const KINDS: [(Change, &str, &str, &str); 3] = [
        (Change::Added, "added", "増えた要件", "+"),
        (Change::Modified, "modified", "変わった要件", "~"),
        (Change::Gone, "gone", "消えた要件", "−"),
    ];
    html! {
        h1 { (against) " との差分" }
        div .outline-sum {
            @for (change, class, label, _) in KINDS {
                @let n = o.changed(true, change);
                span .(class) .zero[n == 0] { (label) b { (n) } }
            }
            span .sections {
                "設計などの節"
                @for (change, class, _, sign) in KINDS {
                    @let n = o.changed(false, change);
                    b .(class) .zero[n == 0] { (sign) (n) }
                }
            }
            // xref と印のない所は見つけられないので、0 件とは示さない。
            a .candidate href="#review" { "見直しの候補" @if review > 0 { b { (review) } } @else { small { "xref と印からは見つからない" } } }
        }
    }
}

fn node(o: &Outline, look: &Look, path: &str, entries: &[&Entry], depth: &str) -> Markup {
    let (name, about) = (look.node)(path);
    let comparing = look.against.is_some();
    let count = |c: Change| entries.iter().filter(|e| e.change == Some(c)).count();
    let requirements = entries.iter().filter(|e| e.requirement).count();
    let (shown, same): (Vec<&Entry>, Vec<&Entry>) = entries
        .iter()
        .copied()
        .partition(|e| !comparing || e.change.is_some());
    let level = if path.is_empty() {
        0
    } else {
        path.split('/').count() - 1
    };
    let title = |doc: &str| o.titles.get(doc).map_or(doc, String::as_str).to_string();
    html! {
        details .node .deep[level > 0] id={ "node:" (path) } open[depth != "node"] {
            summary {
                span .name style=[(level > 1).then(|| format!("padding-left: {}px", level * 20))] { (name) }
                span .about { (about) }
                span .count {
                    @if comparing {
                        @for (change, class, sign) in [(Change::Added, "added", "+"), (Change::Modified, "modified", "~"), (Change::Gone, "gone", "−")] {
                            @if count(change) > 0 { span class=(class) { (sign) (count(change)) } }
                        }
                    } @else if requirements > 0 { span title="要件の数" { (requirements) } }
                }
            }
            div .in {
                @for h in o.heads.iter().filter(|h| parent(&h.doc) == path) {
                    div .group {
                        div .group-name { (title(&h.doc)) }
                        div .doc .head-changes {
                            @for (name, old, new) in &h.rows {
                                p { (name) ": " @if let Some(t) = old { del { (t) } " " } @if let Some(t) = new { ins { (t) } } }
                            }
                        }
                    }
                }
                (groups(o, look, &shown, depth))
                @for d in o.silent.iter().filter(|d| parent(d) == path) {
                    p .outline-note { (title(d)) ": 見た目に出ない変更がある。" a href=((look.source_url)(d)) { "ソースの差分" } }
                }
                @if comparing && !same.is_empty() {
                    details .rest id={ "rest:" (path) } {
                        summary { "ほか " (same.len()) " 件は変わっていない" }
                        (groups(o, look, &same, "node"))
                    }
                }
            }
        }
    }
}

/// 要件は小見出しごとに、ほかの節は文書ごとにまとめて並べる。
fn groups(o: &Outline, look: &Look, entries: &[&Entry], depth: &str) -> Markup {
    let mut entries = entries.to_vec();
    entries.sort_by_key(|e| {
        let file = e.doc.rsplit('/').next().unwrap_or("");
        let order = [
            "index.adoc",
            "requirements.adoc",
            "architecture.adoc",
            "design.adoc",
        ];
        let at = order.iter().position(|f| *f == file).unwrap_or(order.len());
        (!e.requirement, at)
    });
    let mut out: Vec<(String, bool, Vec<&Entry>)> = vec![];
    for e in entries {
        let name = if e.requirement {
            e.section.clone()
        } else {
            match e.doc.rsplit('/').next() {
                Some("index.adoc") => "概要".to_string(),
                Some("design.adoc") => "設計".to_string(),
                _ => o.titles.get(&e.doc).unwrap_or(&e.doc).clone(),
            }
        };
        match out
            .iter_mut()
            .find(|(n, r, _)| *n == name && *r == e.requirement)
        {
            Some((_, _, list)) => list.push(e),
            None => out.push((name, e.requirement, vec![e])),
        }
    }
    html! {
        @for (name, requirement, list) in &out {
            div .group .sections[!requirement] {
                div .group-name { (name) }
                div .items { @for e in list { (item(look, e, depth)) } }
            }
        }
    }
}

fn sign(change: Option<Change>) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match change? {
        Change::Added => ("added", "+", "増えた"),
        Change::Modified => ("modified", "~", "変わった"),
        Change::Gone => ("gone", "−", "消えた"),
    })
}

fn item(look: &Look, e: &Entry, depth: &str) -> Markup {
    let sign = sign(e.change);
    let open = depth == "text" && matches!(e.change, Some(Change::Added | Change::Modified));
    html! {
        details class={ "item " (sign.map_or("", |s| s.0)) } id={ "item:" (e.key) } open[open] {
            summary {
                @if let Some((_, sign, name)) = sign { span .sign role="img" aria-label=(name) title=(name) { (sign) } }
                span .title {
                    @match &e.marked {
                        Some((title, _)) if e.change == Some(Change::Modified) && !title.is_empty() => (maud::PreEscaped(title)),
                        _ => (e.label),
                    }
                }
            }
            @if e.marked.is_some() {
                @let (blocks, partly) = (look.changed)(e);
                (blocks)
                @if partly {
                    details .whole id={ "whole:" (e.key) } { summary { "全文" } (body(look, e)) }
                }
            } @else { (body(look, e)) }
            (open_in_doc(look, e))
        }
    }
}

fn open_in_doc(look: &Look, e: &Entry) -> Markup {
    html! {
        @if let Some(url) = (look.doc_url)(e) { a .item-doc href=(url) { "文書で開く" } }
    }
}

/// 開いたときに取る本文。比べる相手が変わると本文のリンクも変わるので、取り直す印に取得先も含める。
fn body(look: &Look, e: &Entry) -> Markup {
    let url = (look.body_url)(&e.key);
    html! {
        div .item-body data-version={ (e.version) " " (url) } {
            p .item-pending role="status" data-part-url=(url) { "読み込み中…" }
        }
    }
}

/// 見直しの候補の 1 件。`why` は、候補とした理由。
fn candidate(look: &Look, key: &str, e: &Entry, why: Markup) -> Markup {
    html! {
        details .item .candidate id={ (key) ":" (e.key) } {
            summary { span .title { span .where { ((look.node)(parent(&e.doc)).0) } (e.label) } }
            (body(look, e))
            (open_in_doc(look, e))
        }
        p .why { (why) }
    }
}

/// リンクを「、」で区切って並べる。
fn links<'a>(items: impl Iterator<Item = (String, &'a str)>) -> Markup {
    html! {
        @for (i, (url, label)) in items.enumerate() {
            @if i > 0 { "、" }
            a href=(url) { (label) }
        }
    }
}

// owldex-impl: ui.review-code
fn review(look: &Look) -> Markup {
    html! {
        section .outline-review #review {
            h2 { "見直しの候補" }
            @if look.review.is_empty() && look.stale.is_empty() {
                p .outline-note { "変わったか消えた要件を参照している所も、変わった要件を指していて変更のないコードも、xref と印からは見つからない。" }
            }
            @if !look.stale.is_empty() {
                h3 { "指しているコードに変更なし" }
                p .outline-note { "要件は変わったのに、それを指しているコードに変更のない所。文面を補っただけなら、直さなくてよい。" }
                @for (e, code) in &look.stale {
                    (candidate(look, "stale", e, html! { "コード: " (links(code.iter().map(|c| (c.url.clone(), c.label.as_str())))) }))
                }
            }
            @if !look.review.is_empty() {
                h3 { "参照先が変わった所" }
                p .outline-note { "変わったか消えた要件を参照していて、自分は変わっていない所。" }
                @for (e, to) in &look.review {
                    (candidate(look, "review", e, html! { "参照先: " (links(to.iter().map(|(key, label)| ((look.item_url)(key), label.as_str())))) }))
                }
            }
            @if !look.unmarked.is_empty() {
                h3 { "コードからの印なし" }
                p .outline-note { "増えたか変わった要件のうち、テストからも実装からも指されていないもの。方針や書き方の決まりなら、印がなくてよい。" }
                ul .unmarked {
                    @for e in &look.unmarked {
                        li { span .where { ((look.node)(parent(&e.doc)).0) } a href=((look.item_url)(&e.key)) { (e.label) } }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{diff, doc};

    fn outline(old: Option<&str>, new: &str) -> Outline {
        let path = "a/requirements.adoc";
        let render = |src: &str| doc::render(src, path, std::path::Path::new("."));
        let mut nodes = render(new);
        if let Some(old) = old {
            diff::mark(&render(old), &mut nodes);
        }
        Outline::build(&[(path.to_string(), nodes)], &[])
    }

    // owldex-test: ui.outline
    #[test]
    fn 要件に小見出しを添え_リンクだけの節は出さない() {
        let o = outline(
            None,
            "= A\n\n== 知りたいこと\n\n* xref:b.adoc[B]\n\n== 要件\n\n[[a.one]]一つめ::\n文。\n\n=== 支払い\n\n[[a.two]]二つめ::\n文。\n\n== 流れ\n\n文。\n",
        );
        let all: Vec<(&str, &str)> = o
            .entries
            .iter()
            .map(|e| (e.key.as_str(), e.section.as_str()))
            .collect();
        assert_eq!(
            all,
            [
                ("a.one", ""),
                ("a.two", "支払い"),
                ("a/requirements.adoc#_流れ", "")
            ]
        );
    }

    // owldex-test: ui.outline
    #[test]
    fn 差分では_見出しだけの節やリンクの節の変更も漏らさない() {
        let o = outline(
            Some("= A\n\n== 知りたいこと\n\n* xref:b.adoc[B]\n\n== まとめ\n\n=== 中\n\n文。\n"),
            "= A\n\n== 知りたいこと\n\n* xref:b.adoc[B]\n* xref:c.adoc[C]\n\n== まとめ\n\n=== 中\n\n文。\n\n== 足した見出し\n\n=== 下\n\n足した文。\n",
        );
        let changed: Vec<(&str, Change)> = o
            .entries
            .iter()
            .filter_map(|e| Some((e.label.as_str(), e.change?)))
            .collect();
        assert_eq!(
            changed,
            [
                ("知りたいこと", Change::Modified),
                ("足した見出し", Change::Added),
                ("下", Change::Added)
            ]
        );
    }

    // owldex-test: ui.outline
    // owldex-test: ui.live-update
    #[test]
    fn 図のある本文は_正本が変わるたびに取り直す() {
        let mut o = outline(
            None,
            "= A\n\n== 図\n\nimage::x.flow.d2[流れ]\n\n== 文\n\n文。\n",
        );
        let before: Vec<String> = o.entries.iter().map(|e| e.version.clone()).collect();
        o.refresh_at("a/requirements.adoc", &[5], 3);
        let now: Vec<&str> = o.entries.iter().map(|e| e.version.as_str()).collect();
        assert_eq!(now, [&format!("{}-3", before[0]), before[1].as_str()]);
    }
}
