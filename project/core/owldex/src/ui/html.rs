//! asciidoc-html5 が出す HTML を後から加工するための、小さな木。
//! 相手は asciidoc-html5 の出力だけなので、閉じタグがそろった HTML を前提にし、
//! そろっていないところは開いている要素を閉じて読み進める。

/// 中身を持たない要素。
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Element(Element),
    /// 実体参照をほどいた文字。
    Text(String),
    /// そのまま書き出す HTML（コメントや、プラグインの断片）。
    Raw(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, Option<String>)>,
    pub children: Vec<Node>,
}

impl Element {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            attrs: vec![],
            children: vec![],
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_deref().unwrap_or(""))
    }

    pub fn set_attr(&mut self, name: &str, value: &str) {
        match self.attrs.iter_mut().find(|(k, _)| k == name) {
            Some((_, v)) => *v = Some(value.to_string()),
            None => self.attrs.push((name.to_string(), Some(value.to_string()))),
        }
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.attr("class")
            .is_some_and(|c| c.split_whitespace().any(|x| x == class))
    }

    pub fn add_class(&mut self, class: &str) {
        let next = match self.attr("class") {
            Some(c) if !c.is_empty() => format!("{c} {class}"),
            _ => class.to_string(),
        };
        self.set_attr("class", &next);
    }

    /// 最初の class。
    pub fn first_class(&self) -> &str {
        self.attr("class")
            .and_then(|c| c.split_whitespace().next())
            .unwrap_or("")
    }

    /// 中の文字を順につなげたもの。
    pub fn text(&self) -> String {
        let mut out = String::new();
        collect_text(&self.children, &mut out);
        out
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn to_html(&self) -> String {
        let mut out = String::new();
        write_element(self, &mut out);
        out
    }
}

pub fn collect_text(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Element(e) => collect_text(&e.children, out),
            Node::Raw(_) => {}
        }
    }
}

/// 木をたどり、すべての要素に `f` を施す（親が先）。
pub fn walk_mut(nodes: &mut [Node], f: &mut dyn FnMut(&mut Element)) {
    for n in nodes {
        if let Node::Element(e) = n {
            f(e);
            walk_mut(&mut e.children, f);
        }
    }
}

/// 木をたどり、すべての要素に `f` を施す（親が先）。
pub fn walk(nodes: &[Node], f: &mut dyn FnMut(&Element)) {
    for n in nodes {
        if let Node::Element(e) = n {
            f(e);
            walk(&e.children, f);
        }
    }
}

pub fn parse(html: &str) -> Vec<Node> {
    let mut stack: Vec<Element> = vec![Element::new("")];
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<!--") {
            let end = after.find("-->").map_or(after.len(), |i| i + 3);
            let len = 4 + end;
            push(&mut stack, Node::Raw(rest[..len].to_string()));
            rest = &rest[len..];
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after.find('>').unwrap_or(after.len());
            let name = after[..end].trim().to_ascii_lowercase();
            rest = after.get(end + 1..).unwrap_or("");
            if stack.iter().skip(1).any(|e| e.name == name) {
                while let Some(e) = stack.pop() {
                    let done = e.name == name;
                    push(&mut stack, Node::Element(e));
                    if done {
                        break;
                    }
                }
            }
        } else if rest.starts_with('<') && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic())
        {
            let (el, self_closing, len) = open_tag(rest);
            rest = &rest[len..];
            if el.name == "script" || el.name == "style" {
                let close = format!("</{}>", el.name);
                let end = rest.find(&close).unwrap_or(rest.len());
                let mut el = el;
                el.children.push(Node::Raw(rest[..end].to_string()));
                rest = rest.get(end + close.len()..).unwrap_or("");
                push(&mut stack, Node::Element(el));
            } else if self_closing || VOID.contains(&el.name.as_str()) {
                push(&mut stack, Node::Element(el));
            } else {
                stack.push(el);
            }
        } else {
            let first = rest.chars().next().map_or(1, char::len_utf8);
            let end = rest[first..].find('<').map_or(rest.len(), |i| i + first);
            push(&mut stack, Node::Text(unescape(&rest[..end])));
            rest = &rest[end..];
        }
    }
    while stack.len() > 1 {
        let e = stack.pop().expect("根より上がある");
        push(&mut stack, Node::Element(e));
    }
    stack.pop().map(|r| r.children).unwrap_or_default()
}

fn push(stack: &mut [Element], node: Node) {
    let top = stack.last_mut().expect("根がある");
    if let (Node::Text(t), Some(Node::Text(prev))) = (&node, top.children.last_mut()) {
        prev.push_str(t);
        return;
    }
    top.children.push(node);
}

/// `<name attr="v" ...>` を読み、要素、`/>` で閉じたか、読んだ長さを返す。
fn open_tag(s: &str) -> (Element, bool, usize) {
    let bytes = s.as_bytes();
    let mut i = 1;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/'
    {
        i += 1;
    }
    let mut el = Element::new(&s[1..i].to_ascii_lowercase());
    let mut self_closing = false;
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            return (el, self_closing, i);
        }
        match bytes[i] {
            b'>' => return (el, self_closing, i + 1),
            b'/' => {
                self_closing = true;
                i += 1;
                continue;
            }
            _ => {}
        }
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = s[start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let value = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                let vs = i + 1;
                let ve = s[vs..].find(q as char).map_or(s.len(), |e| vs + e);
                i = (ve + 1).min(s.len());
                &s[vs..ve]
            } else {
                let vs = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                &s[vs..i]
            };
            el.attrs.push((name, Some(unescape(value))));
        } else if !name.is_empty() {
            el.attrs.push((name, None));
        } else {
            i += 1;
        }
    }
}

/// 実体参照をほどく。
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..]
            .find(|c: char| c == ';' || c == '&' || c.is_whitespace())
            .map(|e| e + 1);
        let decoded = end.filter(|e| rest.as_bytes()[*e] == b';').and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, e + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn escape_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

fn escape_attr(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            c => out.push(c),
        }
    }
}

pub fn to_html(nodes: &[Node]) -> String {
    let mut out = String::new();
    write_nodes(nodes, &mut out);
    out
}

fn write_nodes(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Element(e) => write_element(e, out),
            Node::Text(t) => escape_text(t, out),
            Node::Raw(r) => out.push_str(r),
        }
    }
}

fn write_element(e: &Element, out: &mut String) {
    out.push('<');
    out.push_str(&e.name);
    for (k, v) in &e.attrs {
        out.push(' ');
        out.push_str(k);
        if let Some(v) = v {
            out.push_str("=\"");
            escape_attr(v, out);
            out.push('"');
        }
    }
    out.push('>');
    if VOID.contains(&e.name.as_str()) {
        return;
    }
    write_nodes(&e.children, out);
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

/// 文字も画像もないか。
pub fn is_blank(nodes: &[Node]) -> bool {
    nodes.iter().all(|n| match n {
        Node::Text(t) => t.trim().is_empty(),
        Node::Element(e) => e.name != "img" && is_blank(&e.children),
        Node::Raw(r) => r.trim().is_empty(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 読んで書き戻すと同じになる() {
        let src = "<div class=\"a\" data-source-line=\"3\"><p>x &amp; y<br>z</p><img src=\"a.png\" alt=\"\"></div>";
        assert_eq!(to_html(&parse(src)), src);
    }

    #[test]
    fn 閉じ忘れを閉じる() {
        let nodes = parse("<div><p>a</div>b");
        assert_eq!(to_html(&nodes), "<div><p>a</p></div>b");
    }

    #[test]
    fn 実体参照をほどく() {
        assert_eq!(
            unescape("a&#8217;b&#x41;&lt;&bogus;"),
            "a\u{2019}bA<&bogus;"
        );
    }
}
