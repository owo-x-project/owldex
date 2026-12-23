//! 記録を `about` の指す正本の横に示す表示。wasm の外でも確かめられるよう、host に頼らない。

use crate::rules::{Source, resolve, sources};

/// 正本の横に示す 1 件の記録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// `about` の `#` の後ろの ID。文書全体についての記録なら `None`。
    pub anchor: Option<String>,
    pub rejected: String,
    pub reason: String,
    /// 理由の裏付けになる外の資料
    pub sources: Vec<Source>,
}

/// `files`（worktree の直下からのパスと中身の組）の記録のうち、`about` が `document`
/// （worktree の直下からのパス）を指すもの。ファイルと行の順に並べる。
pub fn entries(files: &[(String, String)], document: &str) -> Vec<Entry> {
    let mut out = vec![];
    for (path, text) in files {
        if !path.ends_with(".jsonl") {
            continue;
        }
        for line in text.lines() {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let field = |k: &str| value.get(k).and_then(|v| v.as_str()).map(str::to_string);
            let Some(about) = field("about") else {
                continue;
            };
            let (file, anchor) = match about.split_once('#') {
                Some((file, anchor)) => (file, Some(anchor.to_string())),
                None => (about.as_str(), None),
            };
            if resolve(file).as_deref() != Some(document) {
                continue;
            }
            out.push(Entry {
                id: field("id").unwrap_or_default(),
                anchor: anchor.filter(|a| !a.is_empty()),
                rejected: field("rejected").unwrap_or_default(),
                reason: field("reason").unwrap_or_default(),
                sources: sources(&value).unwrap_or_default(),
            });
        }
    }
    out
}

/// 記録を HTML の断片にする。記録がなければ `None`。
pub fn markup(entries: &[Entry]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut html = String::from("<section class=\"decisions\"><h2>採らなかった案</h2>");
    for e in entries {
        html.push_str(&format!(
            "<article id=\"decision-{}\"><h3>{}</h3><p>{}{}</p>",
            escape(&e.id),
            escape(&e.rejected),
            escape(&e.reason),
            mark(&e.sources)
        ));
        if let Some(anchor) = &e.anchor {
            html.push_str(&format!(
                "<p><a href=\"#{0}\"><code>{0}</code></a></p>",
                escape(anchor)
            ));
        }
        html.push_str("</article>");
    }
    html.push_str("</section>");
    Some(html)
}

/// 理由の末尾に置く印。本体が正本の脚注に付ける印と同じ形にし、同じ見た目と動きにする。
fn mark(sources: &[Source]) -> String {
    let link = |s: &Source, class: &str, text: &str| {
        format!(
            "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\"{class}>{text}</a>",
            escape(&s.url)
        )
    };
    let titles: Vec<String> = sources.iter().map(|s| escape(&s.title)).collect();
    let label = format!(" class=\"note-mark\" aria-label=\"{}\"", titles.join("、"));
    let mark = match sources {
        [] => return String::new(),
        [one] => link(one, &label, ""),
        _ => format!("<button type=\"button\"{label}></button>"),
    };
    let body: Vec<String> = sources
        .iter()
        .zip(&titles)
        .map(|(s, title)| link(s, "", title))
        .collect();
    format!(
        "<span class=\"fnote\">{mark}<span class=\"note-body\" hidden>{}</span></span>",
        body.join("、")
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
