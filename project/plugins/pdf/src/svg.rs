//! 図の SVG を、同梱したフォントと明るい色で組めるように書き換える。

/// D2 の SVG が使うフォントの名前を同梱したフォントに置き換え、埋め込みのフォントと、
/// OS が暗い設定のときに切り替わる色を除く。URL で指した画像は、通信できないので除いて場所を空ける。
// owldex-impl: plugins.pdf.diagram-svg
pub fn for_pdf(svg: &str) -> String {
    let svg = remove_at_rules(svg, "@font-face");
    let svg = remove_at_rules(&svg, "@media screen and (prefers-color-scheme:dark)");
    let svg = remove_url_images(&svg);
    replace_fonts(&svg)
}

/// `href` が URL の `<image>` を除く。
fn remove_url_images(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find("<image") {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(close) = tail.find('>') else {
            out.push_str(tail);
            return out;
        };
        let tag = &tail[..=close];
        let end = if tag.ends_with("/>") {
            close + 1
        } else {
            tail.find("</image>")
                .map_or(close + 1, |e| e + "</image>".len())
        };
        let url = [
            "href=\"http://",
            "href=\"https://",
            "href='http://",
            "href='https://",
        ]
        .iter()
        .any(|p| tag.contains(p));
        if !url {
            out.push_str(&tail[..end]);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `d2-<数字>-font-<種類>` のフォントの名前を、同梱したフォントの指定にする。
fn replace_fonts(svg: &str) -> String {
    const KEY: &str = "font-family:";
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find(KEY) {
        let (head, tail) = rest.split_at(i + KEY.len());
        out.push_str(head);
        let end = tail.find([';', '}', '"', '\'']).unwrap_or(tail.len());
        let name = tail[..end].trim();
        match d2_font(name) {
            Some(kind) => out.push_str(font_for(kind)),
            None => out.push_str(&tail[..end]),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `d2-123-font-bold` の `bold`。
fn d2_font(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("d2-")?;
    let (digits, kind) = rest.split_once("-font-")?;
    digits.chars().all(|c| c.is_ascii_digit()).then_some(kind)
}

/// 標準と斜体は Noto Sans JP の Regular（日本語のフォントに斜体はない）、太字は Bold、等幅は DejaVu Sans Mono。
fn font_for(kind: &str) -> &'static str {
    match kind {
        "bold" | "semibold" => "'Noto Sans JP';font-weight:700",
        "mono" | "mono-italic" => "'DejaVu Sans Mono'",
        "mono-bold" | "mono-semibold" => "'DejaVu Sans Mono';font-weight:700",
        "italic" => "'Noto Sans JP';font-style:normal",
        _ => "'Noto Sans JP'",
    }
}

/// `prefix` で始まる規則を、中の `{}` の入れ子ごと除く。
fn remove_at_rules(svg: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find(prefix) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(open) = tail.find('{') else {
            out.push_str(tail);
            return out;
        };
        let mut depth = 0usize;
        let mut end = tail.len();
        for (j, c) in tail[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + j + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: plugins.pdf.diagram-svg
    #[test]
    fn d2_のフォントを同梱のフォントにし_埋め込みのフォントと暗い色を除く() {
        let svg = "<style>.d2-1 .text{font-family:d2-1-font-regular}@font-face{font-family:d2-1-font-regular;src:url(data:font/woff2;base64,AAA)}\
.d2-1 .text-bold{font-family:d2-1-font-bold}.d2-1 .text-italic{font-family:d2-1-font-italic}\
.d2-1 .text-mono{font-family:d2-1-font-mono}.fill-N1{fill:#0A0F25}\
@media screen and (prefers-color-scheme:dark){.d2-1 .fill-N1{fill:#CDD6F4}.x{a:b}}</style>";
        assert_eq!(
            for_pdf(svg),
            "<style>.d2-1 .text{font-family:'Noto Sans JP'}\
.d2-1 .text-bold{font-family:'Noto Sans JP';font-weight:700}.d2-1 .text-italic{font-family:'Noto Sans JP';font-style:normal}\
.d2-1 .text-mono{font-family:'DejaVu Sans Mono'}.fill-N1{fill:#0A0F25}\
</style>"
        );
    }

    // owldex-test: plugins.pdf.diagram-svg
    #[test]
    fn url_で指した画像は除き_埋め込んだ画像は残す() {
        let svg = "<g><image href=\"https://example.com/a.png\" width=\"1\"/><image xlink:href=\"http://x/b.png\"></image><image href=\"data:image/png;base64,AA\"/></g>";
        assert_eq!(
            for_pdf(svg),
            "<g><image href=\"data:image/png;base64,AA\"/></g>"
        );
    }

    #[test]
    fn d2_でないフォントの名前は残す() {
        let svg = "<text style=\"font-family:serif\">a</text>";
        assert_eq!(for_pdf(svg), svg);
    }
}
