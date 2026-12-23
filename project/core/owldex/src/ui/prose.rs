//! 本文の文を目で追いやすくする。用語に定義を添え、「」で囲んだ語、括弧の中、数値に印を付ける。
//! 文そのものは変えず、文字を `<span>` で包むだけにする。

use std::collections::BTreeSet;

use super::html::{Element, Node};

/// 印を付けない要素。コード、リンク、見出し、説明リストの見出しの中は触らない。
const SKIP: [&str; 12] = [
    "pre", "code", "kbd", "a", "script", "style", "h1", "h2", "h3", "h4", "dt", "button",
];

/// 数値の後ろに続けて 1 つにまとめる単位。長いものから並べる。
const UNITS: [&str; 22] = [
    "ミリ秒",
    "バイト",
    "人日",
    "時間",
    "種類",
    "段階",
    "文字",
    "通り",
    "KB",
    "MB",
    "GB",
    "px",
    "秒",
    "分",
    "日",
    "件",
    "個",
    "行",
    "桁",
    "回",
    "倍",
    "%",
];

/// `用語:: 定義` の説明リストから集めた用語と定義。
pub type Terms = [(String, String)];

/// 文書の `== 用語` の節の、`用語:: 定義` の項目。定義は続く行まで含め、AsciiDoc の \` を外す。
pub fn glossary(source: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut inside = false;
    let mut current: Option<usize> = None;
    for line in source.lines() {
        if let Some(title) = line.strip_prefix("== ") {
            inside = title.trim() == "用語";
            current = None;
            continue;
        }
        if !inside {
            continue;
        }
        if line.trim().is_empty() {
            current = None;
            continue;
        }
        if let Some((term, def)) = line.split_once("::")
            && !term.trim().is_empty()
            && !term.starts_with("[[")
        {
            out.push((term.trim().to_string(), plain(def)));
            current = Some(out.len() - 1);
        } else if let Some(i) = current {
            let def = &mut out[i].1;
            if !def.is_empty() {
                def.push(' ');
            }
            def.push_str(&plain(line));
        }
    }
    out
}

/// 定義の 1 行から \` と脚注を除く。定義はツールチップに文字だけで出すので、脚注は示せない。
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line.trim();
    while let Some(at) = rest.find("footnote:") {
        let Some(open) = rest[at..].find('[') else {
            break;
        };
        // 中のリンクの `[…]` を数え、対になる `]` までを除く。
        let mut depth = 0;
        let close = rest[at + open..].char_indices().find(|(_, c)| {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        let Some((close, _)) = close else { break };
        out.push_str(&rest[..at]);
        rest = &rest[at + open + close + 1..];
    }
    out.push_str(rest);
    out.replace('`', "")
}

// owldex-impl: ui.prose-marks
/// 用語の、節（`h2`）ごとに最初に出たところに定義を添え、「」で囲んだ語、括弧の中、数値（続く単位を含む）に印を付ける。
pub fn enrich(nodes: &mut Vec<Node>, terms: &Terms) {
    // 長い用語を先に当てる。
    let mut sorted: Vec<&(String, String)> = terms.iter().filter(|(t, _)| !t.is_empty()).collect();
    sorted.sort_by_key(|(t, _)| std::cmp::Reverse(t.chars().count()));
    let mut seen = BTreeSet::new();
    walk(nodes, &sorted, &mut seen);
}

fn walk(nodes: &mut Vec<Node>, terms: &[&(String, String)], seen: &mut BTreeSet<String>) {
    let mut i = 0;
    while i < nodes.len() {
        match &mut nodes[i] {
            Node::Element(e) => {
                if e.name == "h2" {
                    seen.clear();
                }
                if !SKIP.contains(&e.name.as_str())
                    && !e.has_class("plugin-view")
                    && !e.has_class("fnote")
                {
                    walk(&mut e.children, terms, seen);
                }
                i += 1;
            }
            Node::Text(t) => {
                let parts = split(t, terms, seen);
                let n = parts.len();
                nodes.splice(i..=i, parts);
                i += n;
            }
            Node::Raw(_) => i += 1,
        }
    }
}

fn span(class: &str, text: String) -> Node {
    let mut e = Element::new("span");
    e.set_attr("class", class);
    e.children.push(Node::Text(text));
    Node::Element(e)
}

/// 1 つの文字の並びを、印を付けた `<span>` と残りの文字に分ける。
fn split(text: &str, terms: &[&(String, String)], seen: &mut BTreeSet<String>) -> Vec<Node> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut Vec<Node>| {
        if !plain.is_empty() {
            out.push(Node::Text(std::mem::take(plain)));
        }
    };
    let starts = |at: usize, s: &str| -> bool {
        (at..).zip(s.chars()).all(|(k, c)| chars.get(k) == Some(&c))
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // 括弧の中。閉じがなければ印を付けない。中の用語や数値には、それぞれの印も付ける。
        if let Some(close) = match c {
            '（' => Some('）'),
            '(' => Some(')'),
            _ => None,
        } && let Some(len) = chars[i + 1..].iter().take(120).position(|&x| x == close)
        {
            flush(&mut plain, &mut out);
            let inner: String = chars[i + 1..i + 1 + len].iter().collect();
            let mut e = Element::new("span");
            e.set_attr("class", "p");
            e.children.push(Node::Text(c.to_string()));
            e.children.extend(split(&inner, terms, seen));
            e.children.push(Node::Text(close.to_string()));
            out.push(Node::Element(e));
            i += len + 2;
            continue;
        }
        // 「」で囲んだ語。閉じがなければ印を付けない。
        if c == '「'
            && let Some(len) = chars[i + 1..].iter().take(60).position(|&x| x == '」')
        {
            flush(&mut plain, &mut out);
            out.push(span("q", chars[i..i + len + 2].iter().collect()));
            i += len + 2;
            continue;
        }
        // 用語。節の中で最初のものにだけ定義を添え、あとはそのまま読み進める。
        if let Some((term, def)) = terms
            .iter()
            .map(|t| (&t.0, &t.1))
            .find(|(t, _)| starts(i, t))
        {
            let len = term.chars().count();
            if seen.insert(term.clone()) {
                flush(&mut plain, &mut out);
                let mut e = Element::new("span");
                e.set_attr("class", "term");
                e.set_attr("tabindex", "0");
                e.set_attr("data-def", def);
                e.children.push(Node::Text(term.clone()));
                out.push(Node::Element(e));
            } else {
                plain.push_str(term);
            }
            i += len;
            continue;
        }
        // 数値。英字や記号に続く数字（UTF-8、wasm32 など）は数値としない。
        let prev = i.checked_sub(1).map(|j| chars[j]);
        if c.is_ascii_digit()
            && !prev.is_some_and(|p| p.is_ascii_alphanumeric() || "-_./:#".contains(p))
        {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j + 1 < chars.len() && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
                j += 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
            }
            if let Some(u) = UNITS.iter().find(|u| starts(j, u)) {
                j += u.chars().count();
            }
            if !chars
                .get(j)
                .is_some_and(|n| n.is_ascii_alphabetic() || "-_./:".contains(*n))
            {
                flush(&mut plain, &mut out);
                out.push(span("n", chars[i..j].iter().collect()));
                i = j;
                continue;
            }
            plain.extend(&chars[i..j]);
            i = j;
            continue;
        }
        plain.push(c);
        i += 1;
    }
    flush(&mut plain, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::html::{parse, to_html};

    fn run(html: &str, terms: &[(&str, &str)]) -> String {
        let terms: Vec<(String, String)> = terms
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let mut nodes = parse(html);
        enrich(&mut nodes, &terms);
        to_html(&nodes)
    }

    #[test]
    fn 用語の一覧を_用語の節の説明リストから集める() {
        let src = "= 例\n\n== 用語\n\n正本:: `docs/specs/` の文書。\n続く行。\nノード:: まとまりfootnote:[https://e.com[題]]。\n\n== ほか\n\n外:: 拾わない。\n";
        assert_eq!(
            glossary(src),
            [
                (
                    "正本".to_string(),
                    "docs/specs/ の文書。 続く行。".to_string()
                ),
                ("ノード".to_string(), "まとまり。".to_string()),
            ]
        );
    }

    // owldex-test: ui.prose-marks
    #[test]
    fn 用語は節ごとに最初のものにだけ定義を添える() {
        let out = run(
            "<p>正本と正本ノード</p><h2 id=\"x\">正本</h2><p>正本</p>",
            &[("正本", "定義"), ("正本ノード", "長い方")],
        );
        assert_eq!(
            out,
            "<p><span class=\"term\" tabindex=\"0\" data-def=\"定義\">正本</span>と<span class=\"term\" tabindex=\"0\" data-def=\"長い方\">正本ノード</span></p><h2 id=\"x\">正本</h2><p><span class=\"term\" tabindex=\"0\" data-def=\"定義\">正本</span></p>"
        );
    }

    // owldex-test: ui.prose-marks
    #[test]
    fn かぎ括弧の語と数値に印を付け_コードとリンクと識別子の中は触らない() {
        let out = run(
            "<p>「保存」を押すと 3 件、1.5 人日、UTF-8 と v2</p><p><code>「x」 5</code><a href=\"#\">「y」</a></p>",
            &[],
        );
        assert_eq!(
            out,
            "<p><span class=\"q\">「保存」</span>を押すと <span class=\"n\">3</span> 件、<span class=\"n\">1.5</span> 人日、UTF-8 と v2</p><p><code>「x」 5</code><a href=\"#\">「y」</a></p>"
        );
    }

    // owldex-test: ui.prose-marks
    #[test]
    fn 括弧の中に印を付け_中の数値にも印を付ける() {
        let out = run("<p>検査（3 つ）と CLI (Claude Code)</p>", &[]);
        assert_eq!(
            out,
            "<p>検査<span class=\"p\">（<span class=\"n\">3</span> つ）</span>と CLI <span class=\"p\">(Claude Code)</span></p>"
        );
    }

    #[test]
    fn 単位が続く数値は単位までまとめる() {
        let out = run("<p>10秒と20%</p>", &[]);
        assert_eq!(
            out,
            "<p><span class=\"n\">10秒</span>と<span class=\"n\">20%</span></p>"
        );
    }
}
