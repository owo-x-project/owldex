//! 正本全体の地図。描画した文書を要件と節に分け、点と線にし、ノードの島の場所を決める。

use std::collections::{BTreeMap, BTreeSet, HashMap};

use maud::{Markup, PreEscaped, html};
use owldex_model::{parent, paths::normalize};
use serde::{Deserialize, Serialize};

use super::{
    diff,
    html::{self, Element, Node},
};

/// 文書を分けた 1 つ。要件か、節の直下の中身。
pub struct Unit<'a> {
    /// 要件の ID か、節の見出しの `id`。文書の頭は空。
    pub id: String,
    pub requirement: bool,
    pub title: Vec<&'a Node>,
    pub body: Vec<&'a Node>,
}

/// 文書の本文を、頭、節、要件の並びにする。
pub fn units(nodes: &[Node]) -> Vec<Unit<'_>> {
    let mut out = vec![];
    section(String::new(), vec![], nodes, &mut out);
    out
}

fn section<'a>(id: String, title: Vec<&'a Node>, nodes: &'a [Node], out: &mut Vec<Unit<'a>>) {
    let at = out.len();
    out.push(Unit {
        id,
        requirement: false,
        title,
        body: vec![],
    });
    let mut body = vec![];
    scan(nodes, &mut body, out);
    out[at].body = body;
}

fn scan<'a>(nodes: &'a [Node], body: &mut Vec<&'a Node>, out: &mut Vec<Unit<'a>>) {
    for n in nodes {
        let Node::Element(e) = n else {
            body.push(n);
            continue;
        };
        if diff::is_section(e) {
            let title = diff::heading(e).map_or(vec![], |h| h.children.iter().collect());
            section(diff::section_id(e).to_string(), title, &e.children, out);
        } else if e.has_class("sectionbody") || e.attr("id") == Some("preamble") {
            scan(&e.children, body, out);
        } else if diff::is_heading(e) && !e.has_class("discrete") {
            // 節の見出しは、節の題として別に持つ。
        } else {
            let before = out.len();
            requirements(e, out);
            if out.len() == before {
                body.push(n);
            }
        }
    }
}

/// ブロックの中の要件。
fn requirements<'a>(e: &'a Element, out: &mut Vec<Unit<'a>>) {
    if e.name == "dl" {
        for (key, dt, dd) in diff::items(e) {
            if let diff::Key::Req(id) = key {
                out.push(Unit {
                    id,
                    requirement: true,
                    title: dt
                        .children
                        .iter()
                        .filter(|n| !matches!(n, Node::Element(a) if a.name == "a" && a.children.is_empty()))
                        .collect(),
                    body: dd.map_or(vec![], |d| d.children.iter().collect()),
                });
            }
        }
    }
    for c in e.elements() {
        requirements(c, out);
    }
}

impl Unit<'_> {
    fn text(&self) -> String {
        text(&self.title)
    }

    /// 地図の点にするか。リンクを並べるだけの節と、中身のない節は点にしない。
    fn is_point(&self) -> bool {
        const LINKS: [&str; 4] = ["知りたいこと", "文書", "ノード", "要件のとおりに作るもの"];
        if self.requirement {
            return true;
        }
        let mut image = false;
        self.each_element(&mut |e| image |= e.name == "img");
        !LINKS.contains(&self.text().as_str()) && (image || !text(&self.body).is_empty())
    }

    fn each_element(&self, f: &mut dyn FnMut(&Element)) {
        for n in &self.body {
            html::walk(std::slice::from_ref(*n), f);
        }
    }
}

fn text(nodes: &[&Node]) -> String {
    let mut out = String::new();
    for n in nodes {
        html::collect_text(std::slice::from_ref(*n), &mut out);
    }
    out.trim().to_string()
}

/// 地図の点。要件か、中身のある節。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Point {
    /// 要件の ID か、`<文書のパス>#<節の id>`。文書の頭は文書のパス。
    pub key: String,
    pub requirement: bool,
    pub label: String,
    /// 文書の `docs/specs/` からのパスと、要件の ID か節の `id`。
    pub doc: String,
    pub id: String,
    /// 中身の xref が指す点。
    pub to: Vec<usize>,
    /// この点を指す点。
    pub from: Vec<usize>,
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

/// 地図の島。1 つのノード。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Isle {
    /// ノードの `docs/specs/` からのパス。
    pub path: String,
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Map {
    /// ノードのパスの順。
    pub isles: Vec<Isle>,
    pub points: Vec<Point>,
    /// 島どうしの線。両端の島と、まとめた線の数。
    pub trunks: Vec<(usize, usize, usize)>,
    /// 点の中の、点でない `id`（表など）から点。
    inner: BTreeMap<String, usize>,
}

/// 文書のパスと `id` をつないだ、地図の中での名前。
fn place_key(doc: &str, id: &str) -> String {
    if id.is_empty() {
        doc.to_string()
    } else {
        format!("{doc}#{id}")
    }
}

impl Map {
    /// `docs` は、文書のパスと、描画した本文。
    pub fn build(docs: &[(&str, Vec<Node>)]) -> Self {
        let mut map = Self::default();
        let mut links = vec![];
        for (doc, nodes) in docs {
            for u in units(nodes).iter().filter(|u| u.is_point()) {
                let at = map.points.len();
                u.each_element(&mut |e| {
                    if let Some(id) = e.attr("id") {
                        map.inner.entry(place_key(doc, id)).or_insert(at);
                    }
                    if e.name == "a"
                        && let Some((path, id)) = e.attr("href").and_then(|h| target(doc, h))
                    {
                        links.push((at, place_key(&path, &id)));
                    }
                });
                map.points.push(Point {
                    key: if u.requirement {
                        u.id.clone()
                    } else {
                        place_key(doc, &u.id)
                    },
                    requirement: u.requirement,
                    label: match u.text() {
                        t if !t.is_empty() => t,
                        _ if doc.rsplit('/').next() == Some("index.adoc") => {
                            "このノードについて".to_string()
                        }
                        _ => "全体の流れ".to_string(),
                    },
                    doc: doc.to_string(),
                    id: u.id.clone(),
                    to: vec![],
                    from: vec![],
                    x: 0.0,
                    y: 0.0,
                    r: 0.0,
                });
            }
        }
        let places: HashMap<String, usize> = map
            .points
            .iter()
            .enumerate()
            .map(|(i, p)| (place_key(&p.doc, &p.id), i))
            .collect();
        for (at, to) in links {
            let Some(to) = places.get(&to).or(map.inner.get(&to)).copied() else {
                continue;
            };
            if to != at && !map.points[at].to.contains(&to) {
                map.points[at].to.push(to);
                map.points[to].from.push(at);
            }
        }
        map.place(docs.iter().map(|(d, _)| parent(d)));
        map
    }

    /// 文書のパスと `id` が指す点。
    pub fn at_place(&self, doc: &str, id: &str) -> Option<usize> {
        self.points
            .iter()
            .position(|p| p.doc == doc && p.id == id)
            .or_else(|| self.inner.get(&place_key(doc, id)).copied())
    }

    // owldex-impl: ui.map-stable
    /// 島と点の場所を決める。`nodes` は島にするノード。
    fn place<'a>(&mut self, nodes: impl Iterator<Item = &'a str>) {
        const GAP: f64 = 9.6;
        let mut inside: BTreeMap<String, Vec<usize>> =
            nodes.map(|n| (n.to_string(), vec![])).collect();
        // 島の中では、要件を内側に、節を外側に並べる。
        for wanted in [true, false] {
            for (i, p) in self.points.iter().enumerate() {
                if p.requirement == wanted {
                    inside
                        .entry(parent(&p.doc).to_string())
                        .or_default()
                        .push(i);
                }
            }
        }
        let at: BTreeMap<&str, usize> = inside
            .keys()
            .enumerate()
            .map(|(i, p)| (p.as_str(), i))
            .collect();
        // 互いに参照する 2 点の間も 1 本とする。
        let lines: BTreeSet<(usize, usize)> = self
            .points
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.to.iter().map(move |t| (i.min(*t), i.max(*t))))
            .collect();
        let mut trunks: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for (p, q) in lines {
            let isle = |i: usize| at[parent(&self.points[i].doc)];
            let (a, b) = (isle(p), isle(q));
            if a != b {
                *trunks.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut isles: Vec<Isle> = inside
            .iter()
            .map(|(path, points)| {
                let (x, y) = home(path);
                Isle {
                    path: path.to_string(),
                    x,
                    y,
                    r: GAP * ((points.len() + 1) as f64).sqrt() + 12.0,
                }
            })
            .collect();
        let trunks: Vec<(usize, usize, usize)> =
            trunks.into_iter().map(|((a, b), n)| (a, b, n)).collect();
        settle(&mut isles, &trunks);
        for (isle, points) in isles.iter().zip(inside.values()) {
            for (n, i) in points.iter().enumerate() {
                // ひまわりの種の並び。隣と黄金角ずつずらすと、どこも同じ混み具合になる。
                let (turn, far) = (n as f64 * 2.399963, GAP * (n as f64 + 0.4).sqrt());
                let p = &mut self.points[*i];
                let mut near: Vec<usize> = p.to.iter().chain(&p.from).copied().collect();
                near.sort_unstable();
                near.dedup();
                let base = if p.requirement { 4.2 } else { 3.0 };
                p.r = base + ((near.len() as f64).sqrt() * 1.1).min(5.0);
                p.x = isle.x + turn.cos() * far;
                p.y = isle.y + turn.sin() * far;
            }
        }
        self.isles = isles;
        self.trunks = trunks;
    }
}

/// 文書 `doc` の中のリンクが指す、正本の文書のパスと `id`。
fn target(doc: &str, href: &str) -> Option<(String, String)> {
    if href.contains("://") || href.starts_with("mailto:") {
        return None;
    }
    let (path, id) = href.split_once('#').unwrap_or((href, ""));
    let path = if path.is_empty() {
        doc.to_string()
    } else {
        normalize(parent(doc), path)
            .ok()
            .filter(|p| p.ends_with(".adoc"))?
    };
    Some((path, id.to_string()))
}

/// 名前から決まる 0 以上 1 未満の数（FNV-1a に仕上げの混ぜを足したもの）。
fn hash(name: &str, salt: u32) -> f64 {
    let mut x = 2166136261 ^ salt;
    for c in name.chars() {
        x = (x ^ c as u32).wrapping_mul(16777619);
    }
    x ^= x >> 15;
    x = x.wrapping_mul(2246822507);
    x ^= x >> 13;
    f64::from(x) / 4294967296.0
}

/// ノードの名前だけから決まる、島の元の場所。子のノードは、最上位のノードの周りに置く。
/// ハッシュに混ぜる数は、owldex の正本で島の重なりが少なく、動きも小さくなるものを選んだ。
fn home(path: &str) -> (f64, f64) {
    use std::f64::consts::TAU;
    if path.is_empty() {
        return (0.0, 0.0);
    }
    let top = path.split('/').next().unwrap_or(path);
    let (turn, far) = (
        hash(top, 3) * TAU,
        (0.12 + 0.88 * hash(top, 12)).sqrt() * 430.0,
    );
    let (mut x, mut y) = (turn.cos() * far * 1.35, turn.sin() * far);
    if path != top {
        let (turn, far) = (hash(path, 8) * TAU, 90.0 + 130.0 * hash(path, 10));
        x += turn.cos() * far;
        y += turn.sin() * far;
    }
    (x, y)
}

/// つながる島を弱く引き寄せ、元の場所へ引き戻しながら、重なりを押し広げる。
fn settle(isles: &mut [Isle], trunks: &[(usize, usize, usize)]) {
    const ROUNDS: usize = 400;
    let homes: Vec<(f64, f64)> = isles.iter().map(|s| (s.x, s.y)).collect();
    let up: Vec<Option<usize>> = isles
        .iter()
        .map(|s| {
            let (dir, _) = s.path.rsplit_once('/')?;
            isles.iter().position(|p| p.path == dir)
        })
        .collect();
    // 参照で引く力を強くすると、要件が 1 つ増えただけで島の並びが入れ替わることがある。
    for round in 0..ROUNDS {
        let strength = 1.0 - round as f64 / ROUNDS as f64;
        for (a, b, n) in trunks {
            pull(isles, *a, *b, 50.0, 0.001 * (*n).min(4) as f64 * strength);
        }
        for i in 0..isles.len() {
            if let Some(p) = up[i] {
                pull(isles, i, p, 34.0, 0.22 * strength);
            }
            isles[i].x += (homes[i].0 - isles[i].x) * 0.05;
            isles[i].y += (homes[i].1 - isles[i].y) * 0.05;
        }
        spread(isles, 30.0);
        spread(isles, 30.0);
    }
    // 島が多いと、引き戻す力で重なりが残る。最後は重なりだけをほどく。
    for _ in 0..ROUNDS {
        if !spread(isles, 12.0) {
            break;
        }
    }
}

/// 2 つの島を、間が `gap` になる所へ `k` の割合だけ近づける。
fn pull(isles: &mut [Isle], a: usize, b: usize, gap: f64, k: f64) {
    let (dx, dy) = (isles[b].x - isles[a].x, isles[b].y - isles[a].y);
    let far = dx.hypot(dy).max(1.0);
    let f = (far - isles[a].r - isles[b].r - gap) / far * k;
    isles[a].x += dx * f;
    isles[a].y += dy * f;
    isles[b].x -= dx * f;
    isles[b].y -= dy * f;
}

/// 間が `gap` より狭い島どうしを押し広げる。動かした島があれば `true`。
fn spread(isles: &mut [Isle], gap: f64) -> bool {
    let mut moved = false;
    for a in 0..isles.len() {
        for b in a + 1..isles.len() {
            let (mut dx, dy) = (isles[b].x - isles[a].x, isles[b].y - isles[a].y);
            let need = isles[a].r + isles[b].r + gap;
            let mut far = dx.hypot(dy);
            if far + 1e-6 >= need {
                continue;
            }
            if far < 1e-6 {
                (dx, far) = (1.0, 1.0);
            }
            let f = (need - far) / far / 2.0;
            isles[a].x -= dx * f;
            isles[a].y -= dy * f;
            isles[b].x += dx * f;
            isles[b].y += dy * f;
            moved = true;
        }
    }
    moved
}

/// 島の名前、説明、色相。
pub struct Look {
    pub name: String,
    pub description: String,
    pub hue: u16,
}

/// 地図の SVG と凡例。`url` は点を選んだ地図の URL、`selected` は選んでいる点。
///
/// 場所と見出しの大きさはブラウザの JS が倍率に合わせて決めるので、ここでは点と線の元だけを置く。
// owldex-impl: ui.map
pub fn draw(
    map: &Map,
    looks: &[Look],
    url: &dyn Fn(&str) -> String,
    selected: Option<&str>,
) -> Markup {
    let hue = |doc: &str| {
        let path = parent(doc);
        map.isles
            .iter()
            .position(|s| s.path == path)
            .map_or(220, |i| looks[i].hue)
    };
    let picture = html! {
        g .map-camera {
            g {
                @for (a, b, n) in &map.trunks {
                    @let (a, b) = (&map.isles[*a], &map.isles[*b]);
                    path .trunk d=(curve(a.x, a.y, b.x, b.y)) stroke-width=(1.0 + (*n as f64 * 1.1).min(7.0)) {}
                }
            }
            g {
                @for (s, look) in map.isles.iter().zip(looks) {
                    g .isle id={ "isle:" (s.path) } tabindex="0" role="button" aria-label={ (look.name) " を拡大する" } style={ "--node-hue: " (look.hue) } {
                        title { (look.name) @if !look.description.is_empty() { " — " (look.description) } }
                        circle .under cx=(round(s.x)) cy=(round(s.y)) r=(round(s.r)) {}
                        circle .ground cx=(round(s.x)) cy=(round(s.y)) r=(round(s.r)) {}
                    }
                }
            }
            g .map-lines {}
            g {
                @for p in &map.points {
                    a .dot .requirement[p.requirement] id={ "point:" (p.key) } href=(url(&p.key)) tabindex="-1"
                        aria-label=(p.label) data-to=(p.to.iter().map(usize::to_string).collect::<Vec<_>>().join(" "))
                        transform={ "translate(" (round(p.x)) " " (round(p.y)) ")" } style={ "--node-hue: " (hue(&p.doc)) } {
                        circle .hit r=(round(p.r.max(7.0))) {}
                        circle .mark r=(round(p.r)) {}
                    }
                }
            }
            g .map-names aria-hidden="true" {
                @for (s, look) in map.isles.iter().zip(looks) {
                    text .name .sub[s.path.contains('/')] { (look.name) }
                }
            }
            g .map-labels aria-hidden="true" {}
        }
    }
    .into_string();
    html! {
        div .map data-selected=[selected] {
            svg .map-view data-version=(version(&picture)) role="group"
                aria-label="正本全体の地図。島は Enter で拡大し、点は矢印キーで移って Enter で開く" {
                (PreEscaped(picture))
            }
            @if map.points.is_empty() {
                p .map-empty { "まだ要件も節もない" }
            } @else {
                div .map-legend {
                    div { i {} "要件" }
                    div { i .open {} "設計などの節" }
                }
            }
        }
    }
}

/// 同じ絵なら差し替えなくて済むよう、絵ごとに決まる名前。
fn version(picture: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    picture.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn round(x: f64) -> f64 {
    let r = (x * 10.0).round() / 10.0;
    // `-0` と書かないようにする。
    if r == 0.0 { 0.0 } else { r }
}

/// 少しふくらませた線。
fn curve(x1: f64, y1: f64, x2: f64, y2: f64) -> String {
    let (cx, cy) = (
        (x1 + x2) / 2.0 - (y2 - y1) * 0.1,
        (y1 + y2) / 2.0 + (x2 - x1) * 0.1,
    );
    format!(
        "M{} {}Q{} {} {} {}",
        round(x1),
        round(y1),
        round(cx),
        round(cy),
        round(x2),
        round(y2)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(docs: &[(&str, &str)]) -> Map {
        let docs: Vec<(&str, Vec<Node>)> = docs
            .iter()
            .map(|(p, src)| {
                (
                    *p,
                    super::super::doc::render(src, p, std::path::Path::new(".")),
                )
            })
            .collect();
        Map::build(&docs)
    }

    fn keys<'a>(map: &'a Map, at: &[usize]) -> Vec<&'a str> {
        at.iter().map(|i| map.points[*i].key.as_str()).collect()
    }

    // owldex-test: ui.map
    #[test]
    fn 要件と中身のある節を点にし_点の中の_xref_を線にする() {
        let map = build(&[
            (
                "a/index.adoc",
                "= A\n:description: A\n\nA のこと。\n\n== 知りたいこと\n\n* xref:design.adoc#flow[流れ]\n\n== 要件\n\n[[a.one]]一つめ::\n一つめの文。\n関連: xref:../b/index.adoc#b.two[二つめ]。\n\n[[a.empty]]本文のない要件::\n",
            ),
            (
                "a/design.adoc",
                "= A の設計\n:description: A\n\n[#flow]\n== 流れ\n\n流れの文。xref:index.adoc#a.one[一つめ]、xref:index.adoc#a.one[もう一度]、https://example.com/#a.one[外]。\n\n=== 細部\n\n表は xref:#flow[上]。\n\n== まとめるだけ\n\n=== 図\n\nimage::x.png[]\n",
            ),
            (
                "b/index.adoc",
                "= B\n:description: B\n\n== 要件\n\n[[b.two]]二つめ::\nxref:../a/design.adoc[A の設計] と xref:../a/index.adoc#a.one[一つめ]。\n",
            ),
        ]);
        let all: Vec<(&str, &str)> = map
            .points
            .iter()
            .map(|p| (p.key.as_str(), p.label.as_str()))
            .collect();
        assert_eq!(
            all,
            [
                ("a/index.adoc", "このノードについて"),
                ("a.one", "一つめ"),
                ("a.empty", "本文のない要件"),
                ("a/design.adoc#flow", "流れ"),
                ("a/design.adoc#_細部", "細部"),
                ("a/design.adoc#_図", "図"),
                ("b.two", "二つめ"),
            ]
        );
        let one = &map.points[1];
        assert_eq!(keys(&map, &one.to), ["b.two"]);
        assert_eq!(keys(&map, &one.from), ["a/design.adoc#flow", "b.two"]);
        assert_eq!(keys(&map, &map.points[4].to), ["a/design.adoc#flow"]);
        // 互いに参照する 2 点は 1 本に数える。
        assert_eq!(map.trunks, [(0, 1, 1)]);
        // 参照の多い点ほど大きく、同じ数なら要件を大きくする。
        assert!(one.r > map.points[2].r);
        assert!(map.points[2].r > map.points[5].r);
    }

    /// owldex の正本に近い数の島。ノードごとの要件の数と、次のノードへの参照を持つ。
    fn sample(extra: &[(&str, usize)]) -> Map {
        let mut nodes: Vec<(String, usize)> = [
            ("", 14),
            ("check", 9),
            ("code", 20),
            ("conventions", 28),
            ("daemon", 16),
            ("distribution", 17),
            ("install", 6),
            ("lite", 7),
            ("plugin-host", 45),
            ("plugins", 1),
            ("plugins/api", 4),
            ("plugins/batch", 6),
            ("plugins/database", 4),
            ("plugins/decisions", 9),
            ("plugins/diagram", 12),
            ("plugins/estimate", 18),
            ("plugins/events", 5),
            ("plugins/pdf", 9),
            ("plugins/plan", 9),
            ("plugins/wiki", 11),
            ("search", 14),
            ("ui", 40),
        ]
        .map(|(p, n)| (p.to_string(), n))
        .to_vec();
        for (p, n) in extra {
            match nodes.iter_mut().find(|(q, _)| q == p) {
                Some(x) => x.1 += n,
                None => nodes.push((p.to_string(), *n)),
            }
        }
        nodes.sort();
        let docs: Vec<(String, String)> = nodes
            .iter()
            .map(|(p, n)| {
                let mut src = "= N\n:description: N\n\n== 要件\n\n".to_string();
                for i in 0..*n {
                    let up = "../".repeat(if p.is_empty() { 0 } else { p.split('/').count() });
                    src += &format!(
                        "[[{}.r{i}]]要件 {i}::\nxref:{up}conventions/index.adoc#conventions.r{i}[規約]\n\n",
                        if p.is_empty() { "top".to_string() } else { p.replace('/', ".") }
                    );
                }
                (owldex_model::join(p, "index.adoc"), src)
            })
            .collect();
        let docs: Vec<(&str, &str)> = docs.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
        build(&docs)
    }

    /// 地図の幅に対する、同じ島の動きの割合。小さい順。
    fn moves(a: &Map, b: &Map) -> Vec<f64> {
        let width = a.isles.iter().map(|s| s.x + s.r).fold(f64::MIN, f64::max)
            - a.isles.iter().map(|s| s.x - s.r).fold(f64::MAX, f64::min);
        let mut out: Vec<f64> = a
            .isles
            .iter()
            .filter_map(|s| b.isles.iter().find(|t| t.path == s.path).map(|t| (s, t)))
            .map(|(s, t)| (s.x - t.x).hypot(s.y - t.y) / width)
            .collect();
        out.sort_by(f64::total_cmp);
        out
    }

    // owldex-test: ui.map-stable
    #[test]
    fn 同じ正本からは同じ地図を作り_要件やノードが増えても島はほとんど動かない() {
        let base = sample(&[]);
        assert!(moves(&base, &sample(&[])).iter().all(|m| *m == 0.0));
        for node in ["ui", "plugins/api", "conventions", "search"] {
            let m = moves(&base, &sample(&[(node, 1)]));
            assert!(m[m.len() - 1] < 0.01, "{node} に 1 つ足すと {m:?} 動いた");
        }
        // 足した島の近くは押されて動くが、半分より多くの島は同じ場所に見える。
        for node in ["billing", "plugins/slides"] {
            let m = moves(&base, &sample(&[(node, 8)]));
            assert!(m[m.len() / 2] < 0.02, "{node} を足すと {m:?} 動いた");
        }
    }

    // owldex-test: ui.map-stable
    #[test]
    fn 島は重ならない() {
        let many: Vec<(String, usize)> = (0..60).map(|i| (format!("n{i}"), i % 17)).collect();
        let many: Vec<(&str, usize)> = many.iter().map(|(p, n)| (p.as_str(), *n)).collect();
        for map in [sample(&[]), sample(&many)] {
            for (i, a) in map.isles.iter().enumerate() {
                for b in &map.isles[i + 1..] {
                    let gap = (a.x - b.x).hypot(a.y - b.y) - a.r - b.r;
                    assert!(gap > 0.0, "{} と {} が {gap}", a.path, b.path);
                }
            }
        }
    }

    // 名前から決める場所が変わると、利用者が覚えた場所が変わる。
    // owldex-test: ui.map-stable
    #[test]
    fn 島の元の場所は名前だけで決まる() {
        for (path, x, y) in [
            ("", 0.0, 0.0),
            ("ui", -462.1503, -147.7969),
            ("plugins/plan", -159.5892, -211.7296),
            ("決済", -343.4955, 290.7599),
        ] {
            let (hx, hy) = home(path);
            assert!(
                (hx - x).abs() < 0.01 && (hy - y).abs() < 0.01,
                "{path}: {hx} {hy}"
            );
        }
    }

    // owldex-test: ui.map
    #[test]
    fn 正本が空でも_ノードが_1_つでも描ける() {
        assert!(build(&[]).isles.is_empty());
        let map = build(&[("index.adoc", "= 空\n:description: 空\n")]);
        assert_eq!((map.isles.len(), map.points.len()), (1, 0));
        assert!(map.isles[0].x.is_finite() && map.isles[0].r > 0.0);
        let look = [Look {
            name: "空".into(),
            description: String::new(),
            hue: 1,
        }];
        let drawn = draw(&map, &look, &|k| k.to_string(), None).into_string();
        assert!(drawn.contains("まだ要件も節もない"), "{drawn}");
    }
}
