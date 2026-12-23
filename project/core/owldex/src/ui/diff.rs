//! 差分。描画した文書の上の強調と、行ごとの比べ。
// owldex-impl: ui.diff

use std::collections::{BTreeMap, BTreeSet};

use similar::{Algorithm, ChangeTag, DiffTag, TextDiff, capture_diff_slices};

use super::html::{Element, Node, walk};

/// 行の比べの 1 行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub tag: Tag,
    /// 新しい版の行の番号（1 から）。消えた行は `None`。
    pub number: Option<usize>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Same,
    Added,
    Removed,
}

impl Tag {
    pub fn code(self) -> char {
        match self {
            Tag::Same => 'e',
            Tag::Added => 'i',
            Tag::Removed => 'd',
        }
    }
}

/// `old` と `new` を行ごとに比べ、消えた行を元の位置に挟んで並べる。
pub fn lines(old: &str, new: &str) -> Vec<Line> {
    let diff = TextDiff::from_lines(old, new);
    let mut out = vec![];
    for change in diff.iter_all_changes() {
        let text = change.value().trim_end_matches(['\n', '\r']).to_string();
        let tag = match change.tag() {
            ChangeTag::Equal => Tag::Same,
            ChangeTag::Insert => Tag::Added,
            ChangeTag::Delete => Tag::Removed,
        };
        out.push(Line {
            tag,
            number: change.new_index().map(|i| i + 1),
            text,
        });
    }
    out
}

/// `old` と `new` を行ごとに比べた、続いて変わった行のまとまりの数。
pub fn change_count(old: &str, new: &str) -> usize {
    TextDiff::from_lines(old, new)
        .ops()
        .iter()
        .filter(|op| op.tag() != DiffTag::Equal)
        .count()
}

/// 印を付けた文書の、目次に載せる見出し（`id` のある `h2` から `h4`）ごとの変更の数。
/// 印の付いた要素を 1 つと数え、その中は数えない。印の付いた要素が見出しを含むときは、含む見出しごとに 1 つと数える。
pub fn section_changes(nodes: &[Node]) -> BTreeMap<String, usize> {
    fn heading_id(e: &Element) -> Option<&str> {
        matches!(e.name.as_str(), "h2" | "h3" | "h4")
            .then(|| e.attr("id"))
            .flatten()
    }
    fn marked(e: &Element) -> bool {
        e.has_class("diff-ins") || e.has_class("diff-del") || e.has_class("diff-mod")
    }
    fn go(nodes: &[Node], current: &mut Option<String>, out: &mut BTreeMap<String, usize>) {
        for n in nodes {
            let Node::Element(e) = n else { continue };
            if let Some(id) = heading_id(e) {
                *current = Some(id.to_string());
            }
            if marked(e) {
                let mut inner = vec![];
                walk(std::slice::from_ref(n), &mut |x| {
                    if let Some(id) = heading_id(x) {
                        inner.push(id.to_string());
                    }
                });
                if inner.is_empty() {
                    if let Some(c) = current {
                        *out.entry(c.clone()).or_default() += 1;
                    }
                } else {
                    for id in &inner {
                        *out.entry(id.clone()).or_default() += 1;
                    }
                    *current = inner.pop();
                }
            } else {
                go(&e.children, current, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    go(nodes, &mut None, &mut out);
    out
}

/// 比べずに、新しい版の行をそのまま並べる。
pub fn plain_lines(text: &str) -> Vec<Line> {
    text.lines()
        .enumerate()
        .map(|(i, l)| Line {
            tag: Tag::Same,
            number: Some(i + 1),
            text: l.to_string(),
        })
        .collect()
}

/// 描画した新しい版 `new` に、古い版 `old` との違いの印を付ける。
pub fn mark(old: &[Node], new: &mut Vec<Node>) {
    let old_reqs = requirements(old);
    let new_reqs = requirements(new).into_keys().collect();
    mark_among(old, new, &old_reqs, &new_reqs);
}

/// ほかの文書の要件も含めて対応付ける `mark`。`old_reqs` と `new_reqs` は、比べる範囲のすべての要件。
/// ほかの文書へ移った要件を、消えて足されたものとは扱わない。
pub fn mark_among(
    old: &[Node],
    new: &mut Vec<Node>,
    old_reqs: &BTreeMap<String, (Element, Option<Element>)>,
    new_reqs: &BTreeSet<String>,
) {
    let ctx = Ctx {
        old_reqs,
        new_reqs,
        sections: Sections::pair(old, new),
    };
    align(old, new, &ctx);
}

/// 要素に付いた印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Change {
    Added,
    Modified,
    Gone,
}

/// 要素そのものに付いた印。
pub fn change_of(e: &Element) -> Option<Change> {
    if e.has_class("diff-ins") || e.has_class("note-ins") || e.name == "ins" {
        Some(Change::Added)
    } else if e.has_class("diff-del") || e.has_class("note-del") || e.name == "del" {
        Some(Change::Gone)
    } else {
        e.has_class("diff-mod").then_some(Change::Modified)
    }
}

/// 要素か、その中に、印があるか。
pub fn is_marked(n: &Node) -> bool {
    matches!(n, Node::Element(e) if change_of(e).is_some() || e.children.iter().any(is_marked))
}

/// 節の本文や文書の頭を包む入れ物に付いた印を、中のブロックに移す。
/// 地図と一覧は入れ物を外して読むので、そのままでは印が見えなくなる。
pub fn unwrap_marks(nodes: &mut [Node]) {
    for n in nodes {
        let Node::Element(e) = n else { continue };
        let wrapper = e.has_class("sectionbody") || e.attr("id") == Some("preamble");
        if let (true, Some(change)) = (wrapper, change_of(e)) {
            let mark = match change {
                Change::Added => "diff-ins",
                Change::Gone => "diff-del",
                Change::Modified => "diff-mod",
            };
            let class: Vec<&str> = e.attr("class").unwrap_or("").split(' ').collect();
            let class: Vec<&str> = class.into_iter().filter(|c| *c != mark).collect();
            let class = class.join(" ");
            e.set_attr("class", &class);
            for c in e.elements_mut() {
                c.add_class(mark);
            }
        }
        unwrap_marks(&mut e.children);
    }
}

/// 箇条書きと囲みの中を、印のあるものだけにする。番号付きのリストは、番号がずれるので絞らない。
/// 注記のように文がそのまま入る囲みは、文が欠けるので絞らない。
fn keep_marked_items(e: &mut Element) {
    let only_blocks = |c: &Element| {
        c.children.iter().all(|n| match n {
            Node::Element(b) => matches!(
                b.name.as_str(),
                "p" | "div" | "ul" | "ol" | "dl" | "table" | "details"
            ),
            Node::Text(t) => t.trim().is_empty(),
            Node::Raw(_) => false,
        })
    };
    for c in e.elements_mut() {
        let narrow = c.name == "ul" || (c.has_class("content") && only_blocks(c));
        if narrow && c.children.iter().any(is_marked) {
            c.children.retain(is_marked);
        }
        keep_marked_items(c);
    }
}

/// 印の付いたブロックだけを、元の順に取り出す。項目と行は、それだけのリストと表に包む。
/// 変わった箇条書きは、変わった項目だけにする。
pub fn marked_blocks(nodes: &[Node]) -> Vec<Node> {
    let mut out = vec![];
    for n in nodes {
        let Node::Element(e) = n else { continue };
        if change_of(e).is_none() {
            out.extend(marked_blocks(&e.children));
            continue;
        }
        let mut e = e.clone();
        if change_of(&e) == Some(Change::Modified) {
            keep_marked_items(&mut e);
        }
        let around: &[&str] = match e.name.as_str() {
            "li" => &["ul"],
            "tr" => &["tbody", "table"],
            "dt" | "dd" => &["dl"],
            _ => &[],
        };
        let mut n = Node::Element(e);
        for name in around {
            let mut outer = Element::new(name);
            outer.children.push(n);
            n = Node::Element(outer);
        }
        out.push(n);
    }
    out
}

struct Ctx<'a> {
    /// 古い版の要件の ID ごとの、見出しと本文。
    old_reqs: &'a BTreeMap<String, (Element, Option<Element>)>,
    /// 新しい版の要件の ID。
    new_reqs: &'a BTreeSet<String>,
    sections: Sections,
}

/// 見出しを持つ節か。
pub(super) fn is_section(e: &Element) -> bool {
    e.first_class()
        .strip_prefix("sect")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn is_heading(e: &Element) -> bool {
    matches!(e.name.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

pub(super) fn heading(section: &Element) -> Option<&Element> {
    section.elements().find(|c| is_heading(c))
}

pub(super) fn section_id(section: &Element) -> &str {
    heading(section).and_then(|h| h.attr("id")).unwrap_or("")
}

/// 文書全体での、2 つの版の節の対応。節は見出しの `id` で指す。
#[derive(Default)]
struct Sections {
    /// 新しい版の節の `id` から、古い版の節。
    old_of: BTreeMap<String, Element>,
    /// 古い版の節の `id` から、新しい版の節の `id`。
    new_of: BTreeMap<String, String>,
}

/// 対応付ける前の節。
struct Section<'a> {
    element: &'a Element,
    id: &'a str,
    title: String,
    parent: Option<usize>,
    /// 見出しを除いた中身の、続く 2 文字の組の数。
    pairs: BTreeMap<(char, char), usize>,
}

impl Section<'_> {
    /// 中身の近さ（続く 2 文字の組が重なる割合）。どちらかの中身が空なら 0。
    fn closeness(&self, other: &Self) -> f64 {
        let total = self.pairs.values().sum::<usize>() + other.pairs.values().sum::<usize>();
        if total == 0 {
            return 0.0;
        }
        let common: usize = self
            .pairs
            .iter()
            .filter_map(|(k, n)| other.pairs.get(k).map(|m| n.min(m)))
            .sum();
        2.0 * common as f64 / total as f64
    }
}

fn collect_sections<'a>(nodes: &'a [Node], parent: Option<usize>, out: &mut Vec<Section<'a>>) {
    for n in nodes {
        let Node::Element(e) = n else { continue };
        if !is_section(e) || section_id(e).is_empty() {
            collect_sections(&e.children, parent, out);
            continue;
        }
        let mut pairs = BTreeMap::new();
        for body in e.elements().filter(|c| !is_heading(c)) {
            let chars: Vec<char> = body
                .text()
                .split_whitespace()
                .flat_map(str::chars)
                .collect();
            for w in chars.windows(2) {
                *pairs.entry((w[0], w[1])).or_default() += 1;
            }
        }
        out.push(Section {
            element: e,
            id: section_id(e),
            title: heading(e).map(Element::text).unwrap_or_default(),
            parent,
            pairs,
        });
        let at = out.len() - 1;
        collect_sections(&e.children, Some(at), out);
    }
}

impl Sections {
    /// 同じ親の下の同じ見出しどうしを先に、残りを中身の近さで対応付ける。
    fn pair(old: &[Node], new: &[Node]) -> Self {
        const SAME: f64 = 0.5;
        let (mut olds, mut news) = (vec![], vec![]);
        collect_sections(old, None, &mut olds);
        collect_sections(new, None, &mut news);
        let mut old_at: Vec<Option<usize>> = vec![None; news.len()];
        let mut used = vec![false; olds.len()];
        // 親は子より前に並ぶので、頭から順に見れば、親の対応が先に決まっている。
        let by_title = |old_at: &mut Vec<Option<usize>>, used: &mut Vec<bool>| {
            for (n, new) in news.iter().enumerate() {
                if old_at[n].is_some() {
                    continue;
                }
                let parent = match new.parent {
                    None => None,
                    Some(p) => match old_at[p] {
                        Some(o) => Some(o),
                        None => continue,
                    },
                };
                let hit = olds.iter().enumerate().position(|(o, old)| {
                    !used[o] && old.parent == parent && old.title == new.title
                });
                if let Some(o) = hit {
                    old_at[n] = Some(o);
                    used[o] = true;
                }
            }
        };
        by_title(&mut old_at, &mut used);
        let mut near = vec![];
        for (n, new) in news
            .iter()
            .enumerate()
            .filter(|(n, _)| old_at[*n].is_none())
        {
            for (o, old) in olds.iter().enumerate().filter(|(o, _)| !used[*o]) {
                let c = new.closeness(old);
                if c >= SAME {
                    near.push((new.title == old.title, c, n, o));
                }
            }
        }
        near.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.total_cmp(&a.1))
                .then((a.2, a.3).cmp(&(b.2, b.3)))
        });
        for (_, _, n, o) in near {
            if old_at[n].is_none() && !used[o] {
                old_at[n] = Some(o);
                used[o] = true;
            }
        }
        // 見出しが変わった節の下の、同じ見出しの節。
        by_title(&mut old_at, &mut used);
        let mut out = Self::default();
        for (n, o) in old_at.iter().enumerate() {
            if let Some(o) = o {
                let (new, old) = (&news[n], &olds[*o]);
                out.old_of.insert(new.id.to_string(), old.element.clone());
                out.new_of.insert(old.id.to_string(), new.id.to_string());
            }
        }
        out
    }

    fn old_of(&self, new: &Element) -> Option<&Element> {
        is_section(new).then(|| self.old_of.get(section_id(new)))?
    }

    fn remains(&self, old: &Element) -> bool {
        is_section(old) && self.new_of.contains_key(section_id(old))
    }
}

/// 木の中の要件（`<dt><a id="ID">` とそれに続く `<dd>`）。
pub fn requirements(nodes: &[Node]) -> BTreeMap<String, (Element, Option<Element>)> {
    let mut out = BTreeMap::new();
    walk(nodes, &mut |e| {
        if e.name != "dl" {
            return;
        }
        for (key, dt, dd) in items(e) {
            if let Key::Req(id) = key {
                out.entry(id).or_insert((dt.clone(), dd.cloned()));
            }
        }
    });
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Key {
    Req(String),
    Other(String),
}

/// 説明リストの項目を、見出しと本文の組にする。
pub(super) fn items(dl: &Element) -> Vec<(Key, &Element, Option<&Element>)> {
    let els: Vec<&Element> = dl.elements().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < els.len() {
        if els[i].name != "dt" {
            i += 1;
            continue;
        }
        let dt = els[i];
        let dd = els.get(i + 1).copied().filter(|e| e.name == "dd");
        out.push((req_key(dt), dt, dd));
        i += if dd.is_some() { 2 } else { 1 };
    }
    out
}

fn req_key(dt: &Element) -> Key {
    let id = dt
        .elements()
        .next()
        .filter(|a| a.name == "a" && a.children.is_empty())
        .and_then(|a| a.attr("id"))
        .filter(|id| owldex_model::is_id(id));
    match id {
        Some(id) => Key::Req(id.to_string()),
        None => Key::Other(dt.text()),
    }
}

/// `id` のない節（`:!sectids:` の文書など）を対応付ける鍵。同じ並びの中の、見出しの文字で対応付ける。
fn titled_key(section: &Element) -> String {
    let title = heading(section).map(Element::text).unwrap_or_default();
    format!("titled:{title}")
}

/// 古い版のブロックを対応付ける鍵。節は対応する新しい版の節、ほかは種類。
fn old_key(e: &Element, ctx: &Ctx) -> String {
    if is_section(e) {
        let id = section_id(e);
        if id.is_empty() {
            return titled_key(e);
        }
        return match ctx.sections.new_of.get(id) {
            Some(new) => format!("section:{new}"),
            None => format!("gone:{id}"),
        };
    }
    kind_key(e)
}

/// 新しい版のブロックを対応付ける鍵。
fn new_key(e: &Element) -> String {
    if is_section(e) {
        let id = section_id(e);
        return if id.is_empty() {
            titled_key(e)
        } else {
            format!("section:{id}")
        };
    }
    kind_key(e)
}

fn kind_key(e: &Element) -> String {
    // 節の深さが変わっても、見出しどうしを比べる。
    if is_heading(e) {
        return "heading".to_string();
    }
    format!("{}.{}", e.name, e.first_class())
}

/// 兄弟の並び `old` と `new` を対応付け、`new` に印を付ける。
fn align(old: &[Node], new: &mut Vec<Node>, ctx: &Ctx) {
    let old_els: Vec<&Element> = old
        .iter()
        .filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
        .collect();
    let new_idx: Vec<usize> = new
        .iter()
        .enumerate()
        .filter_map(|(i, n)| matches!(n, Node::Element(_)).then_some(i))
        .collect();
    let old_keys: Vec<String> = old_els.iter().map(|e| old_key(e, ctx)).collect();
    let new_keys: Vec<String> = new_idx
        .iter()
        .map(|&i| match &new[i] {
            Node::Element(e) => new_key(e),
            _ => String::new(),
        })
        .collect();
    // 中身（行の番号を除く）まで同じブロックを先に対応付け、残りを種類と見出しで対応付けて比べる。
    let old_full: Vec<String> = old_els.iter().map(|e| bare(e)).collect();
    let new_full: Vec<String> = new_idx
        .iter()
        .map(|&i| match &new[i] {
            Node::Element(e) => bare(e),
            _ => String::new(),
        })
        .collect();
    let old_full: Vec<String> = old_keys
        .iter()
        .zip(old_full)
        .map(|(k, f)| format!("{k}\0{f}"))
        .collect();
    let new_full: Vec<String> = new_keys
        .iter()
        .zip(new_full)
        .map(|(k, f)| format!("{k}\0{f}"))
        .collect();
    // 新しい版の何番目の要素の前に、どの古い要素を挟むか。
    let mut removed: Vec<(usize, Element)> = vec![];
    for op in capture_diff_slices(Algorithm::Myers, &old_full, &new_full) {
        let (tag, o, n) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            continue;
        }
        for sub in capture_diff_slices(Algorithm::Myers, &old_keys[o.clone()], &new_keys[n.clone()])
        {
            let (tag, so, sn) = sub.as_tag_tuple();
            let (so, sn) = (
                so.start + o.start..so.end + o.start,
                sn.start + n.start..sn.end + n.start,
            );
            match tag {
                DiffTag::Equal => {
                    for (oi, ni) in so.zip(sn) {
                        if let Node::Element(e) = &mut new[new_idx[ni]] {
                            compare(old_els[oi], e, ctx);
                        }
                    }
                }
                DiffTag::Delete | DiffTag::Insert | DiffTag::Replace => {
                    for oi in so {
                        if let Some(e) = removed_rest(old_els[oi], ctx) {
                            removed.push((sn.start, e));
                        }
                    }
                    for ni in sn {
                        if let Node::Element(e) = &mut new[new_idx[ni]] {
                            mark_added(e, ctx);
                        }
                    }
                }
            }
        }
    }
    for (at, el) in removed.into_iter().rev() {
        let pos = new_idx.get(at).copied().unwrap_or(new.len());
        new.insert(pos, Node::Element(el));
    }
}

/// 2 つのブロックが、ソースの行の番号（`data-source-line`）のほかは同じか。
/// 前に足したり消したりして行がずれただけのブロックを、変わったものとしない。
fn same(a: &Element, b: &Element) -> bool {
    bare(a) == bare(b)
}

/// ソースの行の番号（`data-source-line`）を除いた HTML。
fn bare(e: &Element) -> String {
    let mut e = e.clone();
    let mut strip = |x: &mut Element| x.attrs.retain(|(k, _)| k != "data-source-line");
    strip(&mut e);
    super::html::walk_mut(&mut e.children, &mut strip);
    e.to_html()
}

fn removed_copy(e: &Element) -> Element {
    let mut e = e.clone();
    e.add_class("diff-del");
    e
}

/// 消えたブロックのうち、新しい版のほかの場所にもない部分。すべて残っていれば `None`。
fn removed_rest(e: &Element, ctx: &Ctx) -> Option<Element> {
    if ctx.sections.remains(e) {
        return None;
    }
    if !survives(e, ctx) {
        return Some(removed_copy(e));
    }
    let mut out = e.clone();
    if e.first_class() == "dlist" {
        let dl = find_dl_mut(&mut out)?;
        let rest: Vec<Node> = items(dl)
            .into_iter()
            .filter(|(key, _, _)| !matches!(key, Key::Req(id) if ctx.new_reqs.contains(id)))
            .flat_map(|(_, dt, dd)| std::iter::once(dt).chain(dd))
            .map(|x| Node::Element(x.clone()))
            .collect();
        if rest.is_empty() {
            return None;
        }
        dl.children = rest;
    } else {
        out.children = e
            .elements()
            .filter_map(|c| removed_rest(c, ctx))
            .map(Node::Element)
            .collect();
        if out.children.is_empty() {
            return None;
        }
    }
    Some(removed_copy(&out))
}

/// 消えたブロックの中に、新しい版に残っている節か要件があるか。
fn survives(e: &Element, ctx: &Ctx) -> bool {
    match e.first_class() {
        "dlist" => find_dl(e).is_some_and(|dl| {
            items(dl)
                .iter()
                .any(|(key, _, _)| matches!(key, Key::Req(id) if ctx.new_reqs.contains(id)))
        }),
        "sectionbody" => e.elements().any(|c| survives(c, ctx)),
        _ => is_section(e) && (ctx.sections.remains(e) || e.elements().any(|c| survives(c, ctx))),
    }
}

/// 足されたブロックに印を付ける。中に古い版の節か要件があれば、それは移る前のものと比べ、残りだけに印を付ける。
fn mark_added(e: &mut Element, ctx: &Ctx) {
    if let Some(old) = ctx.sections.old_of(e) {
        compare(old, e, ctx);
    } else if !existed(e, ctx) {
        e.add_class("diff-ins");
    } else if e.first_class() == "dlist" {
        if let Some(dl) = find_dl_mut(e) {
            align_items(&Element::new("dl"), dl, ctx);
        }
    } else {
        for c in e.elements_mut() {
            mark_added(c, ctx);
        }
    }
}

/// 足されたブロックの中に、古い版にもあった節か要件があるか。
fn existed(e: &Element, ctx: &Ctx) -> bool {
    match e.first_class() {
        "dlist" => find_dl(e).is_some_and(|dl| {
            items(dl)
                .iter()
                .any(|(key, _, _)| matches!(key, Key::Req(id) if ctx.old_reqs.contains_key(id)))
        }),
        "sectionbody" => e.elements().any(|c| existed(c, ctx)),
        _ => {
            is_section(e)
                && (ctx.sections.old_of(e).is_some() || e.elements().any(|c| existed(c, ctx)))
        }
    }
}

/// 節の中身を、`like` と同じ包み方にして返す。
/// 最も浅い節だけが中身を `sectionbody` に包むので、深さが変わった節はそのままでは対応付かない。
fn section_children(e: &Element, like: &Element) -> Vec<Node> {
    let body = |e: &Element| e.elements().any(|c| c.first_class() == "sectionbody");
    let mut out = vec![];
    match (body(e), body(like)) {
        (true, false) => {
            for n in &e.children {
                match n {
                    Node::Element(c) if c.first_class() == "sectionbody" => {
                        out.extend(c.children.iter().cloned());
                    }
                    n => out.push(n.clone()),
                }
            }
        }
        (false, true) => {
            let mut wrap = Element::new("div");
            wrap.add_class("sectionbody");
            for n in &e.children {
                match n {
                    Node::Element(c) if is_heading(c) => out.push(n.clone()),
                    n => wrap.children.push(n.clone()),
                }
            }
            out.push(Node::Element(wrap));
        }
        _ => out.extend(e.children.iter().cloned()),
    }
    out
}

/// 対応付けた 2 つのブロックを比べる。
fn compare(old: &Element, new: &mut Element, ctx: &Ctx) {
    if same(old, new) {
        return;
    }
    let class = new.first_class().to_string();
    if is_section(new) {
        align(&section_children(old, new), &mut new.children, ctx);
    } else if class == "sectionbody" || new.attr("id") == Some("preamble") {
        align(&old.children, &mut new.children, ctx);
    } else if class == "dlist"
        && let (Some(od), Some(nd)) = (find_dl(old), find_dl_mut(new))
    {
        align_items(od, nd, ctx);
    } else if class == "tableblock" || new.name == "table" {
        new.add_class("diff-mod");
    } else if class == "listingblock" || class == "literalblock" {
        mark_lines(old, new);
    } else {
        mark_text(old, new);
    }
}

fn find_dl(e: &Element) -> Option<&Element> {
    e.elements().find(|c| c.name == "dl")
}

fn find_dl_mut(e: &mut Element) -> Option<&mut Element> {
    e.elements_mut().find(|c| c.name == "dl")
}

/// 説明リストの項目を、要件は ID で、ほかは見出しで対応付ける。
/// 要件がほかの場所へ移ったものは、消えて足されたものとは扱わず、移る前のものと比べる。
fn align_items(old: &Element, new: &mut Element, ctx: &Ctx) {
    let old_items = items(old);
    let old_keys: Vec<Key> = old_items.iter().map(|(k, _, _)| k.clone()).collect();
    // 新しい版の項目の、子の中の位置（dt と dd）。
    let mut new_items: Vec<(Key, usize, Option<usize>)> = vec![];
    {
        let els: Vec<(usize, &Element)> = new
            .children
            .iter()
            .enumerate()
            .filter_map(|(i, n)| match n {
                Node::Element(e) => Some((i, e)),
                _ => None,
            })
            .collect();
        let mut j = 0;
        while j < els.len() {
            let (i, e) = els[j];
            if e.name != "dt" {
                j += 1;
                continue;
            }
            let dd = els
                .get(j + 1)
                .filter(|(_, d)| d.name == "dd")
                .map(|(k, _)| *k);
            new_items.push((req_key(e), i, dd));
            j += if dd.is_some() { 2 } else { 1 };
        }
    }
    let new_keys: Vec<Key> = new_items.iter().map(|(k, _, _)| k.clone()).collect();
    let mut removed: Vec<(usize, Element, Option<Element>)> = vec![];
    let pair = |new: &mut Element, at: usize, old_dt: &Element, old_dd: Option<&Element>| {
        let (_, dt_i, dd_i) = &new_items[at];
        if let Node::Element(dt) = &mut new.children[*dt_i]
            && old_dt.text() != dt.text()
        {
            mark_text(old_dt, dt);
        }
        if let Some(dd_i) = dd_i
            && let Node::Element(dd) = &mut new.children[*dd_i]
        {
            match old_dd {
                Some(od) if !same(od, dd) => {
                    align(&od.children, &mut dd.children, ctx);
                }
                Some(_) => {}
                None => dd.add_class("diff-ins"),
            }
        }
    };
    for op in capture_diff_slices(Algorithm::Myers, &old_keys, &new_keys) {
        let (tag, o, n) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            for (oi, ni) in o.zip(n) {
                let (_, odt, odd) = &old_items[oi];
                pair(new, ni, odt, *odd);
            }
            continue;
        }
        for oi in o {
            let (key, odt, odd) = &old_items[oi];
            if matches!(key, Key::Req(id) if ctx.new_reqs.contains(id)) {
                continue;
            }
            removed.push((n.start, removed_copy(odt), odd.map(removed_copy)));
        }
        for ni in n {
            let moved = match &new_items[ni].0 {
                Key::Req(id) => ctx.old_reqs.get(id),
                Key::Other(_) => None,
            };
            match moved {
                Some((odt, odd)) => pair(new, ni, odt, odd.as_ref()),
                None => {
                    let (_, dt_i, dd_i) = new_items[ni];
                    for i in std::iter::once(dt_i).chain(dd_i) {
                        if let Node::Element(e) = &mut new.children[i] {
                            e.add_class("diff-ins");
                        }
                    }
                }
            }
        }
    }
    for (at, dt, dd) in removed.into_iter().rev() {
        let pos = new_items
            .get(at)
            .map(|(_, i, _)| *i)
            .unwrap_or(new.children.len());
        if let Some(dd) = dd {
            new.children.insert(pos, Node::Element(dd));
        }
        new.children.insert(pos, Node::Element(dt));
    }
}

/// ソースのブロックを行ごとに比べ、消えた行を挟んだ中身と、行ごとの印（`data-lines`）にする。
fn mark_lines(old: &Element, new: &mut Element) {
    let old_text = pre(old).map(Element::text).unwrap_or_default();
    let Some(pre) = pre_mut(new) else {
        new.add_class("diff-mod");
        return;
    };
    let new_text = pre.text();
    let lines = lines(&old_text, &new_text);
    let marks: String = lines.iter().map(|l| l.tag.code()).collect();
    let merged = lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    pre.set_attr("data-lines", &marks);
    match pre
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(c) if c.name == "code"))
    {
        Some(i) => {
            if let Node::Element(code) = &mut pre.children[i] {
                code.children = vec![Node::Text(merged)];
            }
        }
        // 行の層より前に文字を出すため、`code` に包む。
        None => {
            let mut code = Element::new("code");
            code.children.push(Node::Text(merged));
            pre.children = vec![Node::Element(code)];
        }
    }
    new.add_class("diff-mod");
}

fn pre(e: &Element) -> Option<&Element> {
    if e.name == "pre" {
        return Some(e);
    }
    e.elements().find_map(pre)
}

fn pre_mut(e: &mut Element) -> Option<&mut Element> {
    if e.name == "pre" {
        return Some(e);
    }
    e.elements_mut().find_map(pre_mut)
}

/// 中の文字を 1 文字ずつ比べ、足された文字を `<ins>` で、消えた文字を `<del>` で示す。
/// 印は文字の部分にだけ付け、タグをまたがない。
pub fn mark_text(old: &Element, new: &mut Element) {
    let old_chars: Vec<char> = visible_text(old).chars().collect();
    let new_chars: Vec<char> = visible_text(new).chars().collect();
    new.add_class("diff-mod");
    mark_notes(old, new);
    if old_chars == new_chars {
        return;
    }
    let mut inserted = vec![false; new_chars.len()];
    let mut deleted: BTreeMap<usize, String> = BTreeMap::new();
    for op in capture_diff_slices(Algorithm::Myers, &old_chars, &new_chars) {
        let (tag, o, n) = op.as_tag_tuple();
        if matches!(tag, DiffTag::Delete | DiffTag::Replace) {
            deleted
                .entry(n.start)
                .or_default()
                .extend(old_chars[o].iter());
        }
        if matches!(tag, DiffTag::Insert | DiffTag::Replace) {
            for i in n {
                inserted[i] = true;
            }
        }
    }
    let mut pos = 0;
    apply(&mut new.children, &mut pos, &inserted, &mut deleted);
    for (_, rest) in deleted {
        new.children.push(del(rest));
    }
}

/// 脚注の印が隠し持つ中身を除いた文字。
fn visible_text(e: &Element) -> String {
    let mut out = String::new();
    for n in &e.children {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Element(c) if !c.has_class("fnote") => out.push_str(&visible_text(c)),
            _ => {}
        }
    }
    out
}

/// 足された脚注の印に印を付け、消えた脚注の印を段落の末尾に示す。
fn mark_notes(old: &Element, new: &mut Element) {
    let notes = |e: &Element| {
        let mut out = vec![];
        walk(std::slice::from_ref(&Node::Element(e.clone())), &mut |x| {
            if x.has_class("fnote") {
                out.push(x.clone());
            }
        });
        out
    };
    let (old_notes, new_notes) = (notes(old), notes(new));
    super::html::walk_mut(&mut new.children, &mut |x| {
        if x.has_class("fnote") && !old_notes.contains(x) {
            x.add_class("note-ins");
        }
    });
    let end = match new
        .children
        .iter()
        .rposition(|n| matches!(n, Node::Element(p) if p.name == "p"))
    {
        Some(i) => match &mut new.children[i] {
            Node::Element(p) => &mut p.children,
            _ => unreachable!("段落と確かめた"),
        },
        None => &mut new.children,
    };
    for mut note in old_notes {
        if !new_notes.contains(&note) {
            note.add_class("note-del");
            end.push(Node::Element(note));
        }
    }
}

fn del(text: String) -> Node {
    let mut d = Element::new("del");
    d.children.push(Node::Text(text));
    Node::Element(d)
}

fn apply(
    nodes: &mut Vec<Node>,
    pos: &mut usize,
    inserted: &[bool],
    deleted: &mut BTreeMap<usize, String>,
) {
    let mut i = 0;
    while i < nodes.len() {
        match &mut nodes[i] {
            Node::Element(e) => {
                if !e.has_class("fnote") {
                    apply(&mut e.children, pos, inserted, deleted);
                }
                i += 1;
            }
            Node::Raw(_) => i += 1,
            Node::Text(t) => {
                let chars: Vec<char> = t.chars().collect();
                let mut out: Vec<Node> = vec![];
                let mut buf = String::new();
                let mut buf_ins = false;
                let flush = |out: &mut Vec<Node>, buf: &mut String, ins: bool| {
                    if buf.is_empty() {
                        return;
                    }
                    let text = std::mem::take(buf);
                    if ins {
                        let mut e = Element::new("ins");
                        e.children.push(Node::Text(text));
                        out.push(Node::Element(e));
                    } else {
                        out.push(Node::Text(text));
                    }
                };
                for (k, c) in chars.iter().enumerate() {
                    let at = *pos + k;
                    if let Some(d) = deleted.remove(&at) {
                        flush(&mut out, &mut buf, buf_ins);
                        out.push(del(d));
                    }
                    let ins = inserted.get(at).copied().unwrap_or(false);
                    if ins != buf_ins {
                        flush(&mut out, &mut buf, buf_ins);
                        buf_ins = ins;
                    }
                    buf.push(*c);
                }
                flush(&mut out, &mut buf, buf_ins);
                *pos += chars.len();
                let n = out.len();
                nodes.splice(i..=i, out);
                i += n.max(1);
                if n == 0 {
                    i -= 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::html::{parse, to_html};

    fn run(old: &str, new: &str) -> String {
        let old = parse(old);
        let mut new = parse(new);
        mark(&old, &mut new);
        to_html(&new)
    }

    // owldex-test: ui.outline
    // owldex-test: ui.map-diff
    #[test]
    fn 変わったブロックだけを取り出し_箇条書きは変わった項目だけにする() {
        let old = parse(
            "<p>前。</p><div class=\"ulist\"><ul><li><p>一。</p></li><li><p>二。</p></li></ul></div><p>後。</p>",
        );
        let mut new = parse(
            "<p>前。</p><div class=\"ulist\"><ul><li><p>一。</p></li><li><p>二つ。</p></li></ul></div><p>後。</p>",
        );
        mark(&old, &mut new);
        assert_eq!(
            to_html(&marked_blocks(&new)),
            "<div class=\"ulist diff-mod\"><ul><li><p>二<ins>つ</ins>。</p></li></ul></div>"
        );
    }

    // owldex-test: ui.outline
    #[test]
    fn 囲みの中の箇条書きも_変わった項目だけにする() {
        let block = |two: &str| {
            parse(&format!(
                "<div class=\"openblock\"><div class=\"content\"><p>前。</p><div class=\"ulist\"><ul><li><p>一。</p></li><li><p>{two}</p></li></ul></div></div></div>"
            ))
        };
        let mut new = block("二つ。");
        mark(&block("二。"), &mut new);
        assert_eq!(
            to_html(&marked_blocks(&new)),
            "<div class=\"openblock diff-mod\"><div class=\"content\"><div class=\"ulist\"><ul><li><p>二<ins>つ</ins>。</p></li></ul></div></div></div>"
        );
    }

    // owldex-test: ui.outline
    #[test]
    fn 注記や詩や引用の文は_変わった所だけに欠けさせない() {
        for (open, close) in [
            ("NOTE: ", ""),
            ("[verse]\n____\n", "\n____"),
            ("[quote]\n____\n", "\n____"),
            ("====\n", "\n===="),
        ] {
            let doc = |word: &str| {
                format!("== 節\n\n前。\n\n{open}初めの文と `code` と{word}文と終わり。{close}\n")
            };
            let out = to_html(&marked_blocks(&parse(&diff(&doc("古い"), &doc("新しい")))));
            for want in ["初めの文と", "code", "文と終わり。", "<ins>"] {
                assert!(out.contains(want), "{open}: {want} がない: {out}");
            }
            assert!(!out.contains("前。"), "{out}");
        }
    }

    // owldex-test: ui.diff
    // owldex-test: ui.outline
    #[test]
    fn 文書の頭の段落は_変わったものだけに印を付ける() {
        let doc = |two: &str| format!("一つめ。\n\n{two}\n\n三つめ。\n\n== 節\n\n文。");
        let out = diff(&doc("二つめ。"), &doc("二つめの文。"));
        assert_eq!(out.matches("diff-").count(), 1, "{out}");
        assert!(out.contains("二つめ<ins>の文</ins>。"), "{out}");
    }

    // owldex-test: ui.diff
    #[test]
    fn 見出しに_id_のない文書でも_同じ節を対応付ける() {
        let doc = |word: &str| format!(":!sectids:\n\n== 節\n\n{word}。\n\n== 次\n\n同じ。");
        let same = diff(&doc("文"), &doc("文"));
        assert!(!same.contains("diff-"), "{same}");
        let out = diff(&doc("文"), &doc("新しい文"));
        assert_eq!(out.matches("diff-").count(), 1, "{out}");
        assert!(out.contains("<ins>新しい</ins>文。"), "{out}");
    }

    #[test]
    fn 行がずれただけのブロックには印を付けない() {
        let out = run(
            "<div class=\"paragraph\" data-source-line=\"1\"><p>あ</p></div><div class=\"paragraph\" data-source-line=\"3\"><p>い</p></div>",
            "<div class=\"paragraph\" data-source-line=\"1\"><p>新</p></div><div class=\"paragraph\" data-source-line=\"3\"><p>あ</p></div><div class=\"paragraph\" data-source-line=\"5\"><p>い</p></div>",
        );
        assert_eq!(out.matches("diff-").count(), 1, "{out}");
        assert!(
            out.contains("paragraph diff-ins\" data-source-line=\"1\""),
            "{out}"
        );
    }

    #[test]
    fn 見出しごとに変更の数を数える() {
        let nodes = parse(
            "<p class=\"diff-mod\">頭</p><h2 id=\"a\">A</h2><div class=\"diff-ins\"><p class=\"diff-mod\">x</p></div><p class=\"diff-del\">y</p>\
             <div class=\"sect2\"><h3 id=\"b\">B</h3><p>z</p></div><div class=\"sect2 diff-ins\"><h3 id=\"c\">C</h3><p>w</p></div>",
        );
        let c = section_changes(&nodes);
        assert_eq!(c.get("a"), Some(&2));
        assert_eq!(c.get("b"), None);
        assert_eq!(c.get("c"), Some(&1));
    }

    #[test]
    fn 変わった行のまとまりを数える() {
        assert_eq!(change_count("a\nb\nc\n", "a\nB\nc\nd\n"), 2);
        assert_eq!(change_count("a\n", "a\n"), 0);
    }

    #[test]
    fn 段落の中の文字の違いに印を付ける() {
        let out = run(
            "<div class=\"paragraph\"><p>あいう<b>えお</b></p></div>",
            "<div class=\"paragraph\"><p>あXう<b>えお</b>か</p></div>",
        );
        assert_eq!(
            out,
            "<div class=\"paragraph diff-mod\"><p>あ<del>い</del><ins>X</ins>う<b>えお</b><ins>か</ins></p></div>"
        );
    }

    #[test]
    fn 足されたブロックと消えたブロックに印を付ける() {
        let out = run(
            "<div class=\"paragraph\"><p>a</p></div><div class=\"ulist\"><ul><li>x</li></ul></div>",
            "<div class=\"paragraph\"><p>a</p></div><div class=\"tableblock\"></div>",
        );
        assert_eq!(
            out,
            "<div class=\"paragraph\"><p>a</p></div><div class=\"ulist diff-del\"><ul><li>x</li></ul></div><div class=\"tableblock diff-ins\"></div>"
        );
    }

    #[test]
    fn 移った要件は消えて足されたものと扱わない() {
        let out = run(
            "<div class=\"dlist\"><dl><dt><a id=\"a.x\"></a>X</dt><dd><p>1</p></dd><dt><a id=\"a.y\"></a>Y</dt><dd><p>2</p></dd></dl></div>",
            "<div class=\"dlist\"><dl><dt><a id=\"a.y\"></a>Y</dt><dd><p>2</p></dd><dt><a id=\"a.x\"></a>X</dt><dd><p>1</p></dd></dl></div>",
        );
        assert!(!out.contains("diff-"), "{out}");
    }

    /// 本文だけを書いた正本を描画して比べる。
    fn diff(old: &str, new: &str) -> String {
        let nodes = |body: &str| {
            crate::ui::doc::render(&format!("= A\n\n{body}\n"), "a.adoc", &std::env::temp_dir())
        };
        let mut out = nodes(new);
        mark(&nodes(old), &mut out);
        to_html(&out)
    }

    const X: &str = "[[a.x]]要件 X::\n部屋は 30 分単位で予約できる。\n\n";
    const Y: &str = "[[a.y]]要件 Y::\n前の日までなら取り消せる。\n\n";

    // owldex-test: ui.diff
    #[test]
    fn 要件を新しい小見出しの下へ移しても_見出しだけを足されたものとする() {
        let out = diff(
            &format!("== 要件\n\n{X}{Y}"),
            &format!("== 要件\n\n=== 予約\n\n{X}=== 取り消し\n\n{Y}"),
        );
        assert_eq!(out.matches("diff-").count(), 2, "{out}");
        assert_eq!(out.matches(" class=\"diff-ins\">").count(), 2, "{out}");
        assert_eq!(out.matches("要件 X").count(), 1, "{out}");
        // 小見出しをなくしたときは、見出しだけが消える。
        let out = diff(
            &format!("== 要件\n\n=== 予約\n\n{X}=== 取り消し\n\n{Y}"),
            &format!("== 要件\n\n{X}{Y}"),
        );
        assert_eq!(out.matches("要件 X").count(), 1, "{out}");
        assert!(!out.contains("diff-ins"), "{out}");
        assert!(out.contains("予約</h3>"), "{out}");
    }

    // owldex-test: ui.diff
    #[test]
    fn 移した要件は_変わった文字と_足した要件と_消した要件だけに印を付ける() {
        let out = diff(
            &format!("== 要件\n\n{X}{Y}[[a.z]]要件 Z::\n消える文。\n"),
            &format!(
                "== 要件\n\n=== 予約\n\n{}[[a.w]]要件 W::\n足した文。\n\n=== 取り消し\n\n{Y}",
                X.replace("30", "15")
            ),
        );
        assert!(out.contains("<del>30</del><ins>15</ins>"), "{out}");
        assert_eq!(out.matches("<dt").count(), 4, "{out}");
        assert_eq!(out.matches("dlist diff-del").count(), 1, "{out}");
        assert_eq!(out.matches("hdlist1 diff-ins").count(), 1, "{out}");
        assert_eq!(out.matches("取り消せる").count(), 1, "{out}");
    }

    // owldex-test: ui.diff
    #[test]
    fn 見出しが変わった節は_見出しの文字だけに印を付ける() {
        let body = "予約は 30 分単位で、最長 4 時間までとする。\n\n=== 例\n\n短い。\n";
        let out = diff(
            &format!("== 予約の長さ\n\n{body}\n== 残り\n\n別の話を書く。"),
            &format!("== 予約の単位\n\n{body}\n== 残り\n\n別の話を書く。"),
        );
        assert_eq!(out.matches("diff-").count(), 1, "{out}");
        assert!(
            out.contains("予約の<del>長さ</del><ins>単位</ins>"),
            "{out}"
        );
        // 深さが変わっても、中身は変わったものとしない。
        let out = diff(
            "== 親\n\n親の文。\n\n== 子\n\n予約は 30 分単位とする。",
            "== 親\n\n親の文。\n\n=== 子\n\n予約は 30 分単位とする。",
        );
        assert_eq!(out.matches("予約は").count(), 1, "{out}");
        assert!(
            !out.contains("diff-ins") && !out.contains("diff-del"),
            "{out}"
        );
    }

    // owldex-test: ui.diff
    #[test]
    fn 中身の違う節は_消えて足されたものとする() {
        let out = diff(
            "== 予約\n\n部屋は 30 分単位で予約できる。",
            "== 請求\n\n月末に合計を締めて送る。",
        );
        assert_eq!(out.matches("sect1 diff-del").count(), 1, "{out}");
        assert_eq!(out.matches("sect1 diff-ins").count(), 1, "{out}");
    }

    #[test]
    fn ソースのブロックは行ごとに比べる() {
        let out = run(
            "<div class=\"listingblock\"><pre><code>a\nb</code></pre></div>",
            "<div class=\"listingblock\"><pre><code>a\nc</code></pre></div>",
        );
        assert_eq!(
            out,
            "<div class=\"listingblock diff-mod\"><pre data-lines=\"edi\"><code>a\nb\nc</code></pre></div>"
        );
    }
}
