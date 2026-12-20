//! 作業計画の早見表を、フェーズを箱、待つものを矢印にしたフローの図（SVG）にする。host に頼らない。

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::overview::Entry;
use crate::rules::MAIN;

/// 箱の幅。
const BOX_W: f64 = 248.0;
/// 箱の中の左右の余白。
const PAD_X: f64 = 12.0;
/// 担当の列の間。
const LANE_GAP: f64 = 56.0;
/// 箱の縦の間。
const ROW_GAP: f64 = 32.0;
/// 図の外の余白。
const MARGIN: f64 = 8.0;
/// 担当の名前の行の高さ。
const HEAD_H: f64 = 32.0;
/// 内容の文字の大きさと行の高さ。
const FONT: f64 = 13.0;
const LINE_H: f64 = 19.0;
/// 番号と種類の行の高さ。
const META_H: f64 = 26.0;

/// 種類の示し方。
fn kind_label(kind: &str) -> &str {
    match kind {
        "auto" => "進める",
        "discussion" => "相談",
        "review" => "確かめる",
        k => k,
    }
}

/// 文字の幅を、和文の 1 文字を 1 として見積もる。
fn width(c: char) -> f64 {
    if c.is_ascii() { 0.56 } else { 1.0 }
}

/// 内容を、箱の幅に収まる行に分ける。
fn wrap(text: &str) -> Vec<String> {
    let max = (BOX_W - PAD_X * 2.0) / FONT;
    let mut lines = vec![];
    let mut line = String::new();
    let mut w = 0.0;
    for c in text.chars() {
        let cw = width(c);
        if w + cw > max && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            w = 0.0;
        }
        line.push(c);
        w += cw;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

struct Placed<'a> {
    entry: &'a Entry,
    lines: Vec<String>,
    x: f64,
    y: f64,
    h: f64,
}

// owldex-impl: plugins.plan.derived-status
/// 早見表をフローの図にする。担当ごとに縦の列を作り、フェーズをファイル名の順に上から並べる。
/// 箱は、待つフェーズの箱より下に置く。待つものごとに、待つフェーズの箱の下から矢印を引く。
/// 着手できるフェーズの箱は目立たせる。色は UI の色の変数に従う。
pub fn svg(groups: &BTreeMap<String, Vec<Entry>>) -> String {
    let lanes: Vec<(&String, &Vec<Entry>)> = groups.iter().filter(|(_, e)| !e.is_empty()).collect();
    // 担当と番号から、置いた箱の位置。
    let mut placed: Vec<Vec<Placed>> = lanes
        .iter()
        .enumerate()
        .map(|(i, (_, entries))| {
            let x = MARGIN + i as f64 * (BOX_W + LANE_GAP);
            entries
                .iter()
                .map(|e| {
                    let lines = wrap(&e.title);
                    let h = META_H + lines.len() as f64 * LINE_H + 10.0;
                    Placed {
                        entry: e,
                        lines,
                        x,
                        y: 0.0,
                        h,
                    }
                })
                .collect()
        })
        .collect();
    let find = |who: &str, num: &str| -> Option<(usize, usize)> {
        let lane = lanes.iter().position(|(n, _)| n.as_str() == who)?;
        let row = lanes[lane].1.iter().position(|e| e.number == num)?;
        Some((lane, row))
    };
    // 待つフェーズの位置。同じ担当の前のフェーズは番号だけ、ほかの担当は `<担当>-<番号>`。
    let waits: Vec<Vec<Vec<(usize, usize)>>> = lanes
        .iter()
        .map(|(who, entries)| {
            entries
                .iter()
                .map(|e| {
                    e.waits
                        .iter()
                        .filter_map(|w| match w.rsplit_once('-') {
                            Some((other, num)) if find(other, num).is_some() => find(other, num),
                            _ => find(who, w),
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    // 待つものが決まるまで、上から順に置き直す。待つものは前にしか向かないので、列の数だけ回せば決まる。
    let top = MARGIN + HEAD_H;
    for _ in 0..=lanes.len() {
        for lane in 0..placed.len() {
            for row in 0..placed[lane].len() {
                let mut y = top;
                for &(l, r) in &waits[lane][row] {
                    if (l, r) != (lane, row) {
                        y = y.max(placed[l][r].y + placed[l][r].h + ROW_GAP);
                    }
                }
                placed[lane][row].y = y;
            }
        }
    }
    // 担当の列を描き始める高さ。`main` 以外の担当の最初のフェーズがほかの担当を待つなら、その分かれ目の箱の
    // 高さから描く。分かれ目が複数あれば、最も下のものにする。分かれ目がないか、もう閉じていれば一番上から描く。
    let starts: Vec<f64> = (0..lanes.len())
        .map(|lane| {
            if lanes[lane].0 == MAIN {
                return MARGIN;
            }
            waits[lane]
                .first()
                .into_iter()
                .flatten()
                .filter(|&&(l, _)| l != lane)
                .map(|&(l, r)| &placed[l][r])
                .max_by(|a, b| (a.y + a.h).total_cmp(&(b.y + b.h)))
                .map_or(MARGIN, |p| p.y)
        })
        .collect();
    let w =
        MARGIN * 2.0 + lanes.len() as f64 * BOX_W + lanes.len().saturating_sub(1) as f64 * LANE_GAP;
    let h = placed
        .iter()
        .flatten()
        .map(|p| p.y + p.h)
        .fold(top, f64::max)
        + MARGIN;

    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="plan-flow" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-size="{FONT}">"#
    );
    out.push_str(
        r#"<defs><marker id="plan-flow-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="var(--muted, #888)"/></marker></defs>"#,
    );
    // 担当の名前と縦の線。線は列の中ほどに、名前の下から最後の箱の下まで引く。
    for (i, (who, _)) in lanes.iter().enumerate() {
        let x = MARGIN + i as f64 * (BOX_W + LANE_GAP);
        let start = starts[i];
        let end = placed[i].last().map_or(start + HEAD_H, |p| p.y + p.h);
        let _ = write!(
            out,
            r#"<text class="plan-flow-lane" x="{x}" y="{}" font-weight="600" fill="var(--fg, #222)">{}</text>"#,
            start + 16.0,
            escape(who)
        );
        let cx = x + BOX_W / 2.0;
        let _ = write!(
            out,
            r#"<line x1="{cx}" y1="{}" x2="{cx}" y2="{end}" stroke="var(--faint, #ccc)" stroke-width="1" stroke-dasharray="4 4"/>"#,
            start + HEAD_H - 6.0
        );
    }
    // 矢印を先に描き、箱で端を隠さない。
    for (lane, rows) in waits.iter().enumerate() {
        for (row, ws) in rows.iter().enumerate() {
            let to = &placed[lane][row];
            for &(l, r) in ws {
                let from = &placed[l][r];
                let (x1, y1) = (from.x + BOX_W / 2.0, from.y + from.h);
                let (x2, y2) = (to.x + BOX_W / 2.0, to.y - 2.0);
                let mid = (y1 + y2) / 2.0;
                let _ = write!(
                    out,
                    r#"<path d="M{x1} {y1}C{x1} {mid} {x2} {mid} {x2} {y2}" fill="none" stroke="var(--muted, #888)" stroke-width="1.2" marker-end="url(#plan-flow-arrow)"/>"#
                );
            }
        }
    }
    for p in placed.iter().flatten() {
        let ready = p.entry.ready();
        let (stroke, sw) = if ready {
            ("var(--accent, #2563eb)", 2.0)
        } else {
            ("var(--faint, #bbb)", 1.0)
        };
        let _ = write!(out, "<g><title>{}</title>", escape(&p.entry.title));
        let _ = write!(
            out,
            r#"<rect x="{}" y="{}" width="{BOX_W}" height="{}" rx="8" fill="var(--bg, #fff)" stroke="{stroke}" stroke-width="{sw}"/>"#,
            p.x, p.y, p.h
        );
        let state = if ready { "着手できる" } else { "待ち" };
        let state_fill = if ready {
            "var(--accent, #2563eb)"
        } else {
            "var(--faint, #999)"
        };
        let _ = write!(
            out,
            r#"<text x="{}" y="{}" font-size="12" fill="var(--muted, #666)">{} · {}</text>"#,
            p.x + PAD_X,
            p.y + 18.0,
            escape(&p.entry.number),
            escape(kind_label(&p.entry.kind)),
        );
        let _ = write!(
            out,
            r#"<text x="{}" y="{}" font-size="12" text-anchor="end" fill="{state_fill}">{state}</text>"#,
            p.x + BOX_W - PAD_X,
            p.y + 18.0,
        );
        for (i, l) in p.lines.iter().enumerate() {
            let _ = write!(
                out,
                r#"<text x="{}" y="{}" fill="var(--fg, #222)">{}</text>"#,
                p.x + PAD_X,
                p.y + META_H + 14.0 + i as f64 * LINE_H,
                escape(l)
            );
        }
        out.push_str("</g>");
    }
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(assignee: &str, number: &str, waits: &[&str]) -> Entry {
        Entry {
            assignee: assignee.to_string(),
            number: number.to_string(),
            kind: "auto".to_string(),
            title: format!("{assignee} の {number}"),
            waits: waits.iter().map(|w| w.to_string()).collect(),
        }
    }

    #[test]
    fn 待つフェーズより下に置き_待つものごとに矢印を引く() {
        let mut groups = BTreeMap::new();
        groups.insert(
            "main".to_string(),
            vec![entry("main", "01", &[]), entry("main", "02", &["01"])],
        );
        groups.insert("sub".to_string(), vec![entry("sub", "01", &["main-02"])]);
        let svg = svg(&groups);
        assert_eq!(svg.matches("marker-end=").count(), 2, "{svg}");
        assert_eq!(svg.matches("着手できる").count(), 1, "{svg}");
        assert!(svg.contains("main の 01"), "{svg}");
        // sub の 01 は main の 02 より下に置く。
        assert!(box_y(&svg, "sub の 01") > box_y(&svg, "main の 02"));
    }

    /// 置いた箱の上端の高さ。
    fn box_y(svg: &str, title: &str) -> f64 {
        let at = svg.find(&format!("<title>{title}</title>")).unwrap();
        attr(&svg[at..], "y")
    }

    /// 担当の名前を描き始める高さ（文字の基線から行の上まで戻したもの）。
    fn lane_y(svg: &str, who: &str) -> f64 {
        let end = svg.find(&format!(">{who}</text>")).unwrap();
        let start = svg[..end].rfind("<text").unwrap();
        attr(&svg[start..], "y") - 16.0
    }

    fn attr(s: &str, name: &str) -> f64 {
        let key = format!(" {name}=\"");
        let v = &s[s.find(&key).unwrap() + key.len()..];
        v[..v.find('"').unwrap()].parse().unwrap()
    }

    #[test]
    fn 担当の列を分かれ目の箱の高さから描き_分かれ目がなければ上から描く() {
        let mut groups = BTreeMap::new();
        groups.insert(
            "main".to_string(),
            vec![
                entry("main", "01", &[]),
                entry("main", "02", &["01"]),
                entry("main", "03", &["02", "web-01"]),
            ],
        );
        // web は main-02 から分かれ、main-03 で合流する。
        groups.insert("web".to_string(), vec![entry("web", "01", &["main-02"])]);
        // 分かれ目のない担当と、分かれ目がもう閉じた担当は上から描く。
        groups.insert("docs".to_string(), vec![entry("docs", "01", &[])]);
        groups.insert("api".to_string(), vec![entry("api", "01", &["main-00"])]);
        let svg = svg(&groups);
        assert_eq!(lane_y(&svg, "web"), box_y(&svg, "main の 02"));
        assert!(lane_y(&svg, "web") > lane_y(&svg, "main"));
        assert_eq!(lane_y(&svg, "main"), MARGIN);
        assert_eq!(lane_y(&svg, "docs"), MARGIN);
        assert_eq!(lane_y(&svg, "api"), MARGIN);
        // 名前は、列の最初の箱より上に収まる。
        assert!(lane_y(&svg, "web") + HEAD_H <= box_y(&svg, "web の 01"));
        assert_eq!(svg.matches("<line ").count(), 4, "{svg}");

        // main は、最初のフェーズがほかの担当を待っても上から描く。
        let mut groups = BTreeMap::new();
        groups.insert("main".to_string(), vec![entry("main", "05", &["web-02"])]);
        groups.insert("web".to_string(), vec![entry("web", "02", &[])]);
        let merged = super::svg(&groups);
        assert_eq!(lane_y(&merged, "main"), MARGIN);
        assert_eq!(lane_y(&merged, "web"), MARGIN);
    }

    #[test]
    fn 長い内容は箱の幅で折り返す() {
        let lines = wrap(&"あ".repeat(40));
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| l.chars().count() <= 18));
    }
}
