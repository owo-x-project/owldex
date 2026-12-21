//! 正本の文書を asciidoc-html5 で HTML にし、UI のために飾る。

use std::{collections::BTreeMap, path::Path};

use asciidoc_html5::{Options, SafeMode};
use owldex_model::{parent, paths::normalize};

use super::{
    html::{self, Element, Node},
    icons,
};

/// 文書の本文の HTML を作り、木にする。`spec_path` は `docs/specs/` からのパス、
/// `root` は include を読む worktree の直下。
pub fn render(source: &str, spec_path: &str, root: &Path) -> Vec<Node> {
    html::parse(&render_html(source, spec_path, root))
}

pub fn render_html(source: &str, spec_path: &str, root: &Path) -> String {
    let specs = root.join("docs").join("specs");
    let file = specs.join(spec_path);
    // include は文書のディレクトリから相対で読み、読める範囲は worktree の中に限る。
    let jail = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let file = file.canonicalize().unwrap_or(file);
    let options = Options::new()
        .safe_mode(SafeMode::Safe)
        .source_locations(true)
        .base_dir(jail)
        .input_file(file)
        .attribute("relfilesuffix", ".adoc")
        .unset("toc")
        .unset("sectanchors");
    asciidoc_html5::convert_with(source, &options)
}

/// 要件を参照しているものの数と、テストと実装のコードの場所。
#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub design: usize,
    pub test: usize,
    pub impl_: usize,
}

/// 飾るのに要るもの。
pub struct Decor<'a> {
    /// 文書の `docs/specs/` からのパス。
    pub spec_path: &'a str,
    /// URL の頭（メインの worktree は空、ほかは `/w/<名前>`）。
    pub prefix: &'a str,
    /// 正本へのリンクに付け続ける問い合わせ（差分の表示など）。空か `?` で始まる。
    pub keep_query: &'a str,
    /// 要件の ID ごとの数。
    pub counts: &'a BTreeMap<String, Counts>,
    /// 行ごとの、プラグインの表示に置き換える HTML。
    pub plugins: &'a BTreeMap<usize, String>,
    /// 右のパネルに開いている要件と種類（`test` か `impl`）。
    pub open_code: Option<(&'a str, &'a str)>,
    /// 文書で使える用語と定義（文書のノードと、その上のノードの `用語` の節から）。
    pub terms: &'a super::prose::Terms,
    /// 最上位のノードごとの、名前と色相。ルートは空の名前。
    pub nodes: &'a BTreeMap<String, (String, u16)>,
    /// 文書の置き場の名前。置き場の文書へのリンクだけを `…/places/` の URL にする。
    pub places: &'a [String],
}

/// 目次の 1 項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocEntry {
    pub level: usize,
    pub id: String,
    pub title: String,
    /// 差分を出しているときの、節の中の変更の数。
    pub changes: usize,
}

/// リンクを UI の URL にし、要件の見出しに数を添え、プラグインの表示を置き、用語、「」、数値に印を付ける。目次を返す。
pub fn decorate(nodes: &mut Vec<Node>, d: &Decor) -> Vec<TocEntry> {
    replace_plugins(nodes, d.plugins);
    wrap_tables(nodes);
    join_cjk_lines(nodes);
    super::prose::enrich(nodes, d.terms);
    let mut toc = vec![];
    html::walk_mut(nodes, &mut |e| match e.name.as_str() {
        "a" => rewrite_href(e, "href", d, false),
        "img" => rewrite_href(e, "src", d, true),
        "dt" => requirement_heading(e, d),
        "div" if e.has_class("listingblock") => code_head(e),
        "h2" | "h3" | "h4" => {
            if let Some(id) = e.attr("id") {
                toc.push(TocEntry {
                    level: e.name[1..].parse::<usize>().unwrap_or(2) - 1,
                    id: id.to_string(),
                    title: e.text(),
                    changes: 0,
                });
            }
        }
        _ => {}
    });
    toc
}

/// 日本語の文の途中の改行は、空白として組まれないよう取り除く。整形済みのブロックの中は触らない。
fn join_cjk_lines(nodes: &mut [Node]) {
    for n in nodes.iter_mut() {
        match n {
            Node::Text(t) if t.contains('\n') => {
                let chars: Vec<char> = t.chars().collect();
                let mut out = String::with_capacity(t.len());
                for (i, c) in chars.iter().enumerate() {
                    if *c == '\n' {
                        let prev = i.checked_sub(1).map(|j| chars[j]);
                        let next = chars.get(i + 1).copied();
                        // 和文どうしと、和文の約物の前後は詰める。英字と和文の間は空白にする。
                        let both = prev.is_some_and(is_cjk) && next.is_some_and(is_cjk);
                        if both || prev.is_some_and(is_cjk_punct) || next.is_some_and(is_cjk_punct)
                        {
                            continue;
                        }
                    }
                    out.push(*c);
                }
                *t = out;
            }
            Node::Element(e) if e.name != "pre" && e.name != "script" && e.name != "style" => {
                join_cjk_lines(&mut e.children);
            }
            _ => {}
        }
    }
}

/// かな、漢字、全角の約物など、前後に空白を置かずに組む文字。
fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 和文の約物（句読点、括弧など）。
fn is_cjk_punct(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x303F | 0x30FB | 0xFF01..=0xFF0F | 0xFF1A..=0xFF20 | 0xFF3B..=0xFF40 | 0xFF5B..=0xFF65)
}

/// 文書の中の相対リンクを、UI の絶対の URL にする。
fn rewrite_href(e: &mut Element, attr: &str, d: &Decor, raw: bool) {
    let Some(href) = e.attr(attr).map(str::to_string) else {
        return;
    };
    if href.is_empty() || href.starts_with('#') || href.starts_with('/') || href.contains(':') {
        return;
    }
    let (path, anchor) = match href.split_once('#') {
        Some((p, a)) => (p, Some(a)),
        None => (href.as_str(), None),
    };
    let resolved = match normalize(parent(d.spec_path), path) {
        Ok(resolved) => resolved,
        Err(outside) => {
            if let Some((place, rel)) = owldex_model::split_place(&outside)
                && d.places.iter().any(|p| p == place)
            {
                let query = if raw {
                    "?raw=1"
                } else if rel.ends_with(".adoc") {
                    d.keep_query
                } else {
                    ""
                };
                e.set_attr(
                    attr,
                    &format!(
                        "{}/places/{place}/{rel}{query}{}",
                        d.prefix,
                        anchor.map_or_else(String::new, |a| format!("#{a}"))
                    ),
                );
                return;
            }
            if let Some(shared) = outside.strip_prefix("../shared/") {
                e.set_attr(
                    attr,
                    &format!(
                        "{}/shared/{shared}{}",
                        d.prefix,
                        anchor.map_or_else(String::new, |a| format!("#{a}"))
                    ),
                );
            }
            return;
        }
    };
    let mut url = if raw {
        format!("{}/files/{resolved}?raw=1", d.prefix)
    } else if resolved.ends_with(".adoc") {
        format!("{}/specs/{resolved}{}", d.prefix, d.keep_query)
    } else {
        format!("{}/files/{resolved}", d.prefix)
    };
    if let Some(a) = anchor {
        url.push('#');
        url.push_str(a);
    }
    e.set_attr(attr, &url);
    // ほかの文書への参照には、行き先の最上位のノードの色の印を付ける。
    if !raw && resolved.ends_with(".adoc") && resolved != d.spec_path {
        let top = resolved.split_once('/').map_or("", |(t, _)| t);
        if let Some((title, hue)) = d.nodes.get(top) {
            e.add_class("xref");
            e.set_attr("style", &format!("--node-hue: {hue}"));
            if e.attr("title").is_none() {
                e.set_attr("title", title);
            }
        }
    }
}

/// ソースのブロックの頭に、言語の名前とコピーのボタンの帯を置く。帯は中身（`.content`）の前に置く。
fn code_head(e: &mut Element) {
    if e.elements().any(|c| c.has_class("code-head")) {
        return;
    }
    let mut lang = None;
    html::walk(&e.children, &mut |x| {
        if lang.is_none() && x.name == "code" {
            lang = x.attr("data-lang").map(str::to_string);
        }
    });
    let mut head = Element::new("div");
    head.set_attr("class", "code-head");
    let mut label = Element::new("span");
    label.set_attr("class", "code-lang");
    label.children.push(Node::Text(lang.unwrap_or_default()));
    let mut copy = Element::new("button");
    copy.set_attr("type", "button");
    copy.set_attr("class", "code-copy");
    copy.set_attr("title", "コピーする");
    copy.set_attr("aria-label", "コピーする");
    copy.children.push(Node::Raw(icons::COPY.to_string()));
    head.children = vec![Node::Element(label), Node::Element(copy)];
    let at = e
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(c) if c.has_class("content")))
        .unwrap_or(0);
    e.children.insert(at, Node::Element(head));
}

/// `<dt><a id="ID"></a>見出し</dt>` の要件の見出しに、ID と数を添える。
fn requirement_heading(e: &mut Element, d: &Decor) {
    let id = match e.elements().next() {
        Some(a) if a.name == "a" && a.children.is_empty() => match a.attr("id") {
            Some(id) if owldex_model::is_id(id) => id.to_string(),
            _ => return,
        },
        _ => return,
    };
    if e.has_class("req") {
        return;
    }
    e.add_class("req");
    e.set_attr("id", &id);
    let mut children = std::mem::take(&mut e.children);
    // 頭の `<a id>` は dt の id に移したので除く。
    if let Some(i) = children
        .iter()
        .position(|n| matches!(n, Node::Element(a) if a.name == "a"))
    {
        children.remove(i);
    }
    let mut title = Element::new("span");
    title.set_attr("class", "req-title");
    title.set_attr("title", "本文を折りたたむ");
    title.children = children;

    // owldex-impl: ui.no-requirement-ids
    let mut copy = Element::new("button");
    copy.set_attr("type", "button");
    copy.set_attr("class", "req-id");
    copy.set_attr("data-copy", &id);
    copy.set_attr("title", "ID をコピーする");
    copy.set_attr("aria-label", "ID をコピーする");
    copy.children.push(Node::Raw(icons::COPY.to_string()));

    let counts = d.counts.get(&id).cloned().unwrap_or_default();
    let mut box_ = Element::new("span");
    box_.set_attr("class", "req-counts");
    let refs_url = format!(
        "{}/search?q={}",
        d.prefix,
        super::url_encode(&format!("refs:{id}"))
    );
    box_.children.push(count(
        icons::DOCUMENT,
        counts.design,
        "設計からの参照",
        Some(refs_url),
        false,
    ));
    for (kind, n, tip) in [
        ("test", counts.test, "テスト"),
        ("impl", counts.impl_, "実装"),
    ] {
        let url = format!(
            "?{}code={kind}:{id}",
            d.keep_query
                .strip_prefix('?')
                .map(|q| format!("{q}&"))
                .unwrap_or_default()
        );
        let icon = if kind == "test" {
            icons::FLASK
        } else {
            icons::CODE
        };
        let on = d.open_code == Some((kind, id.as_str()));
        box_.children.push(count(icon, n, tip, Some(url), on));
    }
    e.children = vec![
        Node::Element(title),
        Node::Element(copy),
        Node::Element(box_),
    ];
}

fn count(icon: &str, n: usize, tip: &str, url: Option<String>, on: bool) -> Node {
    let mut el = match url.filter(|_| n > 0) {
        Some(u) => {
            let mut a = Element::new("a");
            a.set_attr("href", &u);
            a
        }
        None => Element::new("span"),
    };
    el.set_attr("class", if on { "cnt on" } else { "cnt" });
    el.set_attr("title", tip);
    el.children.push(Node::Raw(icon.to_string()));
    el.children.push(Node::Text(n.to_string()));
    Node::Element(el)
}

/// 表を、横にスクロールできる枠で包む。差分の印は、枠に切り取られないよう枠に移す。
fn wrap_tables(nodes: &mut [Node]) {
    const MARKS: [&str; 3] = ["diff-ins", "diff-del", "diff-mod"];
    for n in nodes.iter_mut() {
        let Node::Element(e) = n else { continue };
        wrap_tables(&mut e.children);
        if e.name == "table" && e.has_class("tableblock") {
            let mut div = Element::new("div");
            div.set_attr("class", "table-wrap");
            let classes = e.attr("class").unwrap_or_default().to_string();
            let (marks, rest): (Vec<&str>, Vec<&str>) =
                classes.split_whitespace().partition(|c| MARKS.contains(c));
            for mark in marks {
                div.add_class(mark);
            }
            e.set_attr("class", &rest.join(" "));
            div.children
                .push(Node::Element(std::mem::replace(e, Element::new("table"))));
            *e = div;
        }
    }
}

/// `data-source-line` がプラグインの表示の行に当たるブロックを、その表示に置き換える。
fn replace_plugins(nodes: &mut [Node], plugins: &BTreeMap<usize, String>) {
    if plugins.is_empty() {
        return;
    }
    for n in nodes.iter_mut() {
        let Node::Element(e) = n else { continue };
        let line = e
            .attr("data-source-line")
            .and_then(|l| l.parse::<usize>().ok());
        if let Some(fragment) = line.and_then(|l| plugins.get(&l))
            && (e.has_class("imageblock") || e.has_class("paragraph"))
            && !e.has_class("diff-del")
        {
            let mut div = Element::new("div");
            div.set_attr("class", "plugin-view");
            if let Some(l) = e.attr("data-source-line") {
                div.set_attr("data-source-line", l);
            }
            div.children.push(Node::Raw(fragment.clone()));
            *e = div;
            continue;
        }
        replace_plugins(&mut e.children, plugins);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decor<'a>(
        counts: &'a BTreeMap<String, Counts>,
        plugins: &'a BTreeMap<usize, String>,
    ) -> Decor<'a> {
        Decor {
            spec_path: "ui/requirements.adoc",
            prefix: "/w/x",
            keep_query: "",
            counts,
            plugins,
            open_code: None,
            terms: &[],
            nodes: Box::leak(Box::new(BTreeMap::new())),
            places: &[],
        }
    }

    #[test]
    fn ソースのブロックの頭に言語の名前とコピーのボタンを置く() {
        let counts = BTreeMap::new();
        let plugins = BTreeMap::new();
        let mut nodes = html::parse(
            "<div class=\"listingblock\"><div class=\"content\"><pre class=\"highlight\"><code class=\"language-json\" data-lang=\"json\">{}</code></pre></div></div>",
        );
        decorate(&mut nodes, &decor(&counts, &plugins));
        let out = html::to_html(&nodes);
        assert!(
            out.starts_with("<div class=\"listingblock\"><div class=\"code-head\"><span class=\"code-lang\">json</span><button type=\"button\" class=\"code-copy\""),
            "{out}"
        );
    }

    // owldex-test: conventions.code-text
    #[test]
    fn include_は_worktree_の中のコードのタグの範囲を取り込み_外は読まない() {
        let root = std::env::temp_dir().join(format!("owldex-ui-include-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("docs/specs/a")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/text.rs"),
            "fn x() {}\n// tag::words[]\nconst WORDS: &str = \"合意した文面\";\n// end::words[]\n",
        )
        .unwrap();
        let source = "= A\n\n----\ninclude::../../../src/text.rs[tag=words]\n----\n";
        let out = html::to_html(&render(source, "a/index.adoc", &root));
        assert!(out.contains("合意した文面"), "{out}");
        assert!(!out.contains("fn x()"), "{out}");

        let outside = root.with_extension("secret");
        std::fs::write(&outside, "秘密\n").unwrap();
        let name = outside.file_name().unwrap().to_string_lossy().into_owned();
        let source = format!("= A\n\n----\ninclude::../../../../{name}[]\n----\n");
        let out = html::to_html(&render(&source, "a/index.adoc", &root));
        assert!(!out.contains("秘密"), "{out}");
    }

    #[test]
    fn 相対リンクを_ui_の_url_にする() {
        let mut nodes = html::parse(
            "<a href=\"../check/index.adoc#check.x\">a</a><a href=\"https://e.com\">b</a><a href=\"#y\">c</a>",
        );
        let (c, p) = (BTreeMap::new(), BTreeMap::new());
        decorate(&mut nodes, &decor(&c, &p));
        assert_eq!(
            html::to_html(&nodes),
            "<a href=\"/w/x/specs/check/index.adoc#check.x\">a</a><a href=\"https://e.com\">b</a><a href=\"#y\">c</a>"
        );
    }

    #[test]
    fn 要件の見出しに数を添える() {
        let mut nodes =
            html::parse("<dl><dt class=\"hdlist1\"><a id=\"ui.diff\"></a>差分</dt></dl>");
        let mut c = BTreeMap::new();
        c.insert(
            "ui.diff".to_string(),
            Counts {
                design: 2,
                test: 0,
                impl_: 1,
            },
        );
        let p = BTreeMap::new();
        decorate(&mut nodes, &decor(&c, &p));
        let out = html::to_html(&nodes);
        assert!(
            out.contains("<dt class=\"hdlist1 req\" id=\"ui.diff\">"),
            "{out}"
        );
        assert!(
            out.contains("<span class=\"req-title\" title=\"本文を折りたたむ\">差分</span>"),
            "{out}"
        );
        assert!(out.contains("href=\"?code=impl:ui.diff\""), "{out}");
        assert!(!out.contains("code=test:ui.diff"), "{out}");
    }

    #[test]
    fn 表を枠で包み_差分の印を枠に移す() {
        let mut nodes = html::parse(
            "<table class=\"tableblock frame-all diff-mod\"><tr><td>a</td></tr></table>",
        );
        let c = BTreeMap::new();
        let p = BTreeMap::new();
        decorate(&mut nodes, &decor(&c, &p));
        let out = html::to_html(&nodes);
        assert!(
            out.starts_with(
                "<div class=\"table-wrap diff-mod\"><table class=\"tableblock frame-all\">"
            ),
            "{out}"
        );
    }
}
