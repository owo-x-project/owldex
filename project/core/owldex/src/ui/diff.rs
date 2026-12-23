//! 差分。描画した文書の上の強調と、行ごとの比べ。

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
    let new_reqs: BTreeSet<String> = requirements(new).into_keys().collect();
    let ctx = Ctx { old_reqs, new_reqs };
    align(old, new, &ctx);
}

struct Ctx {
    /// 古い版の要件の ID ごとの、見出しと本文。
    old_reqs: BTreeMap<String, (Element, Option<Element>)>,
    /// 新しい版の要件の ID。
    new_reqs: BTreeSet<String>,
}

/// 木の中の要件（`<dt><a id="ID">` とそれに続く `<dd>`）。
fn requirements(nodes: &[Node]) -> BTreeMap<String, (Element, Option<Element>)> {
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
enum Key {
    Req(String),
    Other(String),
}

/// 説明リストの項目を、見出しと本文の組にする。
fn items(dl: &Element) -> Vec<(Key, &Element, Option<&Element>)> {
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

/// ブロックを対応付ける鍵。節は見出し、ほかは種類。
fn block_key(e: &Element) -> String {
    let class = e.first_class();
    if class.starts_with("sect") {
        let title = e
            .elements()
            .find(|c| c.name.starts_with('h'))
            .map(|h| h.text())
            .unwrap_or_default();
        return format!("{class}:{title}");
    }
    format!("{}.{class}", e.name)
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
    let old_keys: Vec<String> = old_els.iter().map(|e| block_key(e)).collect();
    let new_keys: Vec<String> = new_idx
        .iter()
        .map(|&i| match &new[i] {
            Node::Element(e) => block_key(e),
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
                        removed.push((sn.start, removed_copy(old_els[oi])));
                    }
                    for ni in sn {
                        if let Node::Element(e) = &mut new[new_idx[ni]] {
                            e.add_class("diff-ins");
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

/// 対応付けた 2 つのブロックを比べる。
fn compare(old: &Element, new: &mut Element, ctx: &Ctx) {
    if same(old, new) {
        return;
    }
    let class = new.first_class().to_string();
    if class.starts_with("sect") || class == "sectionbody" {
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
