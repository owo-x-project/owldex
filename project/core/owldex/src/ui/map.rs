//! 正本全体の地図。描画した文書を要件と節に分け、点と線にし、ノードの島の場所を決める。

use std::collections::{BTreeMap, BTreeSet, HashMap};

use maud::{Markup, PreEscaped, html};
use owldex_model::{parent, paths::normalize};
use serde::{Deserialize, Serialize};

use super::{
    diff::{self, Change},
    html::{self, Element, Node},
};

/// 文書を分けた 1 つ。要件か、節の直下の中身。
pub struct Unit<'a> {
    /// 要件の ID か、節の見出しの `id`。文書の頭は空。
    pub id: String,
    pub requirement: bool,
    pub title: Vec<&'a Node>,
    pub body: Vec<&'a Node>,
    /// 差分の印を付けた文書での、変わり方。
    pub change: Option<Change>,
}

/// 文書の本文を、頭、節、要件の並びにする。
pub fn units(nodes: &[Node]) -> Vec<Unit<'_>> {
    let mut out = vec![];
    section(String::new(), vec![], nodes, None, &mut out);
    out
}

/// `whole` は、含むブロック全体が足されたか消えたときの印。
fn section<'a>(
    id: String,
    title: Vec<&'a Node>,
    nodes: &'a [Node],
    whole: Option<Change>,
    out: &mut Vec<Unit<'a>>,
) {
    let at = out.len();
    out.push(Unit {
        id,
        requirement: false,
        title,
        body: vec![],
        change: None,
    });
    let mut body = vec![];
    scan(nodes, whole, &mut body, out);
    out[at].body = body;
    // 文書の頭には見出しがないので、すべてが足されたなら、頭そのものが足されたものとする。
    let head = out[at].id.is_empty() && out[at].is_all(Change::Added);
    out[at].change = whole
        .or(head.then_some(Change::Added))
        .or_else(|| out[at].modified());
}

/// 足されたか消えたブロックの印。変わっただけのブロックの印は、中の項目には及ばない。
fn whole_of(e: &Element) -> Option<Change> {
    diff::change_of(e).filter(|c| *c != Change::Modified)
}

fn scan<'a>(
    nodes: &'a [Node],
    whole: Option<Change>,
    body: &mut Vec<&'a Node>,
    out: &mut Vec<Unit<'a>>,
) {
    for n in nodes {
        let Node::Element(e) = n else {
            body.push(n);
            continue;
        };
        let inner = whole.or_else(|| whole_of(e));
        if diff::is_section(e) {
            let heading = diff::heading(e);
            let title = heading.map_or(vec![], |h| h.children.iter().collect());
            let own = inner.or_else(|| heading.and_then(whole_of));
            let at = out.len();
            section(
                diff::section_id(e).to_string(),
                title,
                &e.children,
                inner,
                out,
            );
            // 見出しだけが足された節の下の、移ってきた要件は、足されたものとしない。
            out[at].change = own.or(out[at].change);
        } else if e.has_class("sectionbody") || e.attr("id") == Some("preamble") {
            scan(&e.children, inner, body, out);
        } else if diff::is_heading(e) && !e.has_class("discrete") {
            // 節の見出しは、節の題として別に持つ。
        } else {
            let before = out.len();
            requirements(e, inner, out);
            if out.len() == before {
                body.push(n);
            }
        }
    }
}

/// ブロックの中の要件。
fn requirements<'a>(e: &'a Element, whole: Option<Change>, out: &mut Vec<Unit<'a>>) {
    if e.name == "dl" {
        for (key, dt, dd) in diff::items(e) {
            if let diff::Key::Req(id) = key {
                let mut unit = Unit {
                    id,
                    requirement: true,
                    title: dt
                        .children
                        .iter()
                        .filter(|n| {
                            !matches!(n, Node::Element(a) if a.name == "a" && a.children.is_empty())
                        })
                        .collect(),
                    body: dd.map_or(vec![], |d| d.children.iter().collect()),
                    change: whole.or_else(|| whole_of(dt)),
                };
                unit.change = unit.change.or_else(|| {
                    if dd.is_some_and(|d| diff::change_of(d).is_some()) {
                        Some(Change::Modified)
                    } else {
                        unit.modified()
                    }
                });
                out.push(unit);
            }
        }
    }
    for c in e.elements() {
        requirements(c, whole.or_else(|| whole_of(c)), out);
    }
}

impl Unit<'_> {
    fn modified(&self) -> Option<Change> {
        let marked = self
            .title
            .iter()
            .chain(&self.body)
            .any(|n| diff::is_marked(n));
        marked.then_some(Change::Modified)
    }

    /// 本文の要素のすべてに、同じ印が付いているか。
    fn is_all(&self, change: Change) -> bool {
        let mut elements = self.body.iter().filter_map(|n| match n {
            Node::Element(e) => Some(diff::change_of(e)),
            _ => None,
        });
        elements.next() == Some(Some(change)) && elements.all(|c| c == Some(change))
    }

    /// 地図の点にするか。リンクを並べるだけの節と、中身のない節は点にしない。
    /// `gone` なら、消えた印の付いた中身も数える。
    fn is_point(&self, gone: bool) -> bool {
        if self.requirement {
            return true;
        }
        let mut image = false;
        self.each_element(gone, &mut |e| image |= e.name == "img");
        !self.is_links() && (image || !text(&self.body, gone).is_empty())
    }

    /// リンクを並べるだけの節か。
    pub fn is_links(&self) -> bool {
        const LINKS: [&str; 4] = ["知りたいこと", "文書", "ノード", "要件のとおりに作るもの"];
        let gone = self.change == Some(Change::Gone);
        !self.requirement && LINKS.contains(&text(&self.title, gone).as_str())
    }

    /// 点の名前。要件の ID か、`<文書のパス>#<節の id>`。消えたものは頭に `-` を付ける。
    pub fn key(&self, doc: &str, gone: bool) -> String {
        let key = if self.requirement {
            self.id.clone()
        } else {
            place_key(doc, &self.id)
        };
        if gone { format!("-{key}") } else { key }
    }

    /// 見出しの文字。文書の頭は、文書に合わせた名前にする。
    pub fn label(&self, doc: &str, gone: bool) -> String {
        match text(&self.title, gone) {
            t if !t.is_empty() => t,
            _ if doc.rsplit('/').next() == Some("index.adoc") => "このノードについて".to_string(),
            _ => "全体の流れ".to_string(),
        }
    }

    /// 点としての残り方。今の版にない点は `Some(true)`、点にしないものは `None`。
    pub fn point(&self) -> Option<bool> {
        if self.change != Some(Change::Gone) && self.is_point(false) {
            Some(false)
        } else {
            (self.change.is_some() && self.is_point(true)).then_some(true)
        }
    }

    /// 本文の要素。`gone` でなければ、消えた印の付いたものを除く。
    fn each_element(&self, gone: bool, f: &mut dyn FnMut(&Element)) {
        for n in &self.body {
            each_element(n, gone, f);
        }
    }
}

fn each_element(n: &Node, gone: bool, f: &mut dyn FnMut(&Element)) {
    let Node::Element(e) = n else { return };
    if gone || diff::change_of(e) != Some(Change::Gone) {
        f(e);
        for c in &e.children {
            each_element(c, gone, f);
        }
    }
}

pub fn to_html(nodes: &[&Node]) -> String {
    nodes
        .iter()
        .map(|n| html::to_html(std::slice::from_ref(*n)))
        .collect()
}

/// 文字。`gone` でなければ、消えた印の付いたものを除く。
fn text(nodes: &[&Node], gone: bool) -> String {
    fn go(n: &Node, gone: bool, out: &mut String) {
        match n {
            Node::Element(e) if gone || diff::change_of(e) != Some(Change::Gone) => {
                for c in &e.children {
                    go(c, gone, out);
                }
            }
            Node::Element(_) => {}
            n => html::collect_text(std::slice::from_ref(n), out),
        }
    }
    let mut out = String::new();
    for n in nodes {
        go(n, gone, &mut out);
    }
    out.trim().to_string()
}

/// 地図の点。要件か、中身のある節。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Point {
    /// 要件の ID か、`<文書のパス>#<節の id>`。文書の頭は文書のパス。
    /// 差分で消えた点は、頭に `-` を付ける。
    pub key: String,
    pub requirement: bool,
    pub label: String,
    /// 差分での変わり方と、印を付けた見出しと本文の HTML。
    pub change: Option<Change>,
    pub marked: Option<(String, String)>,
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
    /// `docs` は、文書のパスと、描画した本文。差分では印を付けた本文とし、`gone` に今の版にない文書を渡す。
    pub fn build(docs: &[(String, Vec<Node>)], gone: &[(String, Vec<Node>)]) -> Self {
        let mut map = Self::default();
        let mut links = vec![];
        let units: Vec<(&str, Unit)> = docs
            .iter()
            .chain(gone)
            .flat_map(|(doc, nodes)| units(nodes).into_iter().map(move |u| (doc.as_str(), u)))
            .collect();
        // 消えた点は後ろに並べ、残っている点の場所をずらさない。
        for wanted in [false, true] {
            for (doc, u) in units.iter().filter(|(_, u)| u.point() == Some(wanted)) {
                map.add(doc, u, wanted, &mut links);
            }
        }
        let mut places: HashMap<String, usize> = HashMap::new();
        for (i, p) in map.points.iter().enumerate() {
            places.entry(place_key(&p.doc, &p.id)).or_insert(i);
        }
        for (at, to) in links {
            let Some(to) = places.get(&to).or(map.inner.get(&to)).copied() else {
                continue;
            };
            if to != at && !map.points[at].to.contains(&to) {
                map.points[at].to.push(to);
                map.points[to].from.push(at);
            }
        }
        let nodes: Vec<&str> = docs.iter().map(|(d, _)| parent(d)).collect();
        map.place(&nodes);
        map
    }

    fn add(&mut self, doc: &str, u: &Unit, gone: bool, links: &mut Vec<(usize, String)>) {
        let at = self.points.len();
        u.each_element(gone, &mut |e| {
            if let Some(id) = e.attr("id") {
                self.inner.entry(place_key(doc, id)).or_insert(at);
            }
            if e.name == "a"
                && let Some((path, id)) = e.attr("href").and_then(|h| target(doc, h))
            {
                links.push((at, place_key(&path, &id)));
            }
        });
        self.points.push(Point {
            key: u.key(doc, gone),
            requirement: u.requirement,
            label: u.label(doc, gone),
            change: if gone { Some(Change::Gone) } else { u.change },
            marked: u.change.map(|_| (to_html(&u.title), to_html(&u.body))),
            doc: doc.to_string(),
            id: u.id.clone(),
            to: vec![],
            from: vec![],
            x: 0.0,
            y: 0.0,
            r: 0.0,
        });
    }

    fn is_gone(&self, point: usize) -> bool {
        self.points[point].change == Some(Change::Gone)
    }

    // owldex-impl: ui.map-diff
    /// 見直しの候補と、その参照先の変わったか消えた要件。
    pub fn candidates(&self) -> BTreeMap<usize, Vec<usize>> {
        self.points
            .iter()
            .enumerate()
            .filter(|(_, p)| p.change.is_none())
            .filter_map(|(i, p)| {
                let changed = |t: &usize| {
                    let t = &self.points[*t];
                    t.requirement && matches!(t.change, Some(Change::Modified | Change::Gone))
                };
                let to: Vec<usize> = p.to.iter().copied().filter(changed).collect();
                (!to.is_empty()).then_some((i, to))
            })
            .collect()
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
    /// 差分で消えた点は、残っている点だけで決めた島の中に足すので、差分を出しても島は動かない。
    fn place(&mut self, nodes: &[&str]) {
        const GAP: f64 = 9.6;
        const EDGE: f64 = 12.0;
        let radius = |n: usize| GAP * ((n + 1) as f64).sqrt() + EDGE;
        let mut inside: BTreeMap<String, Vec<usize>> =
            nodes.iter().map(|n| (n.to_string(), vec![])).collect();
        // 島の中では、要件を内側に、節を外側に並べる。
        for wanted in [true, false] {
            for (i, p) in self.points.iter().enumerate() {
                if p.requirement == wanted && !self.is_gone(i) {
                    inside
                        .entry(parent(&p.doc).to_string())
                        .or_default()
                        .push(i);
                }
            }
        }
        let mut isles: Vec<Isle> = inside
            .iter()
            .map(|(path, points)| {
                let (x, y) = home(path);
                Isle {
                    path: path.clone(),
                    x,
                    y,
                    r: radius(points.len()),
                }
            })
            .collect();
        let trunks = self.trunks_between(&isles, |i| !self.is_gone(i));
        settle(&mut isles, &trunks);
        for i in (0..self.points.len()).filter(|i| self.is_gone(*i)) {
            inside
                .entry(parent(&self.points[i].doc).to_string())
                .or_default()
                .push(i);
        }
        for (path, points) in &inside {
            if isles.iter().all(|s| s.path != *path) {
                let isle = free_spot(&isles, path, radius(points.len()));
                isles.push(isle);
            }
        }
        for isle in &isles {
            let points = &inside[&isle.path];
            // 消えた点の分だけ、間を詰めて島に収める。
            let gap = GAP.min((isle.r - EDGE) / ((points.len() + 1) as f64).sqrt());
            for (n, i) in points.iter().enumerate() {
                // ひまわりの種の並び。隣と黄金角ずつずらすと、どこも同じ混み具合になる。
                let (turn, far) = (n as f64 * 2.399963, gap * (n as f64 + 0.4).sqrt());
                let gone = self.is_gone(*i);
                let p = &self.points[*i];
                let near: BTreeSet<usize> =
                    p.to.iter()
                        .chain(&p.from)
                        .copied()
                        .filter(|t| gone || !self.is_gone(*t))
                        .collect();
                let base = if p.requirement { 4.2 } else { 3.0 };
                let p = &mut self.points[*i];
                p.r = base + ((near.len() as f64).sqrt() * 1.1).min(5.0);
                p.x = isle.x + turn.cos() * far;
                p.y = isle.y + turn.sin() * far;
            }
        }
        self.trunks = self.trunks_between(&isles, |_| true);
        self.isles = isles;
    }

    /// `wanted` の点の間の線を、島どうしの線にまとめる。
    fn trunks_between(
        &self,
        isles: &[Isle],
        wanted: impl Fn(usize) -> bool,
    ) -> Vec<(usize, usize, usize)> {
        let at: BTreeMap<&str, usize> = isles
            .iter()
            .enumerate()
            .map(|(i, s)| (s.path.as_str(), i))
            .collect();
        // 互いに参照する 2 点の間も 1 本とする。
        let lines: BTreeSet<(usize, usize)> = self
            .points
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.to.iter().map(move |t| (i.min(*t), i.max(*t))))
            .filter(|(a, b)| wanted(*a) && wanted(*b))
            .collect();
        let mut trunks: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for (p, q) in lines {
            let isle = |i: usize| at[parent(&self.points[i].doc)];
            let (a, b) = (isle(p), isle(q));
            if a != b {
                *trunks.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        trunks.into_iter().map(|((a, b), n)| (a, b, n)).collect()
    }
}

/// 今の版にないノードの島を、ほかの島を動かさずに置ける、元の場所に最も近い所。
fn free_spot(isles: &[Isle], path: &str, r: f64) -> Isle {
    let (hx, hy) = home(path);
    let spot = |n: usize| {
        let (turn, far) = (n as f64 * 2.399963, 8.0 * (n as f64).sqrt());
        (hx + turn.cos() * far, hy + turn.sin() * far)
    };
    let (x, y) = (0..)
        .map(spot)
        .find(|(x, y)| {
            isles
                .iter()
                .all(|s| (s.x - x).hypot(s.y - y) >= s.r + r + 12.0)
        })
        .expect("外へ広げれば、いつか空いた所に着く");
    Isle {
        path: path.to_string(),
        x,
        y,
        r,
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

/// 地図に重ねるもの。
pub enum Overlay {
    None,
    /// 差分。比べる相手の名前。
    Diff(String),
    /// コードからの印。点の順の、要件を指すテストと実装の数。
    Code(Vec<Marks>),
}

/// 要件を指す、テストと実装の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub test: usize,
    pub impl_: usize,
}

impl Marks {
    /// 色分けの種類。凡例もこの順に並べる。
    const KINDS: [(&'static str, &'static str); 4] = [
        ("both", "テストと実装"),
        ("test", "テストだけ"),
        ("impl", "実装だけ"),
        ("none", "どちらもない"),
    ];

    fn code_class(self) -> &'static str {
        match self.kind() {
            "both" => "code-both",
            "test" => "code-test",
            "impl" => "code-impl",
            _ => "code-none",
        }
    }

    pub fn kind(self) -> &'static str {
        match (self.test > 0, self.impl_ > 0) {
            (true, true) => "both",
            (true, false) => "test",
            (false, true) => "impl",
            (false, false) => "none",
        }
    }
}

/// 地図の SVG と凡例。`url` は点を選んだ地図の URL、`selected` は選んでいる点。
///
/// 場所と見出しの大きさはブラウザの JS が倍率に合わせて決めるので、ここでは点と線の元だけを置く。
// owldex-impl: ui.map
pub fn draw(
    map: &Map,
    looks: &[Look],
    overlay: &Overlay,
    url: &dyn Fn(&str) -> String,
    selected: Option<&str>,
) -> Markup {
    let isle_of = |doc: &str| map.isles.iter().position(|s| s.path == parent(doc));
    let hue = |doc: &str| isle_of(doc).map_or(220, |i| looks[i].hue);
    let diff = matches!(overlay, Overlay::Diff(_));
    let candidates = if diff {
        map.candidates()
    } else {
        BTreeMap::new()
    };
    // 差分では、変わった所か見直しの候補のある島だけを目立たせる。
    let quiet = |isle: &Isle| {
        diff && !map.points.iter().enumerate().any(|(i, p)| {
            parent(&p.doc) == isle.path && (p.change.is_some() || candidates.contains_key(&i))
        })
    };
    let class = |i: usize| -> String {
        let p = &map.points[i];
        let mut class = "dot".to_string();
        if p.requirement {
            class += " requirement";
        }
        match overlay {
            Overlay::None => {}
            Overlay::Diff(_) => match p.change {
                Some(Change::Added) => class += " changed added",
                Some(Change::Modified) => class += " changed modified",
                Some(Change::Gone) => class += " changed gone",
                None if candidates.contains_key(&i) => class += " candidate",
                None => {}
            },
            Overlay::Code(marks) if p.requirement => {
                class += " code-";
                class += marks[i].kind();
            }
            Overlay::Code(_) => {}
        }
        class
    };
    let picture = html! {
        g .map-camera {
            g {
                @for (a, b, n) in &map.trunks {
                    @let (a, b) = (&map.isles[*a], &map.isles[*b]);
                    path .trunk d=(curve((a.x, a.y), (b.x, b.y), 0.1)) stroke-width=(1.0 + (*n as f64 * 1.1).min(7.0)) {}
                }
            }
            g {
                @for (s, look) in map.isles.iter().zip(looks) {
                    g .isle .quiet[quiet(s)] id={ "isle:" (s.path) } tabindex="0" role="button" aria-label={ (look.name) " を拡大する" } style={ "--node-hue: " (look.hue) } {
                        title { (look.name) @if !look.description.is_empty() { " — " (look.description) } }
                        circle .under cx=(round(s.x)) cy=(round(s.y)) r=(round(s.r)) {}
                        circle .ground cx=(round(s.x)) cy=(round(s.y)) r=(round(s.r)) {}
                        @if let Overlay::Code(marks) = overlay { (ring(map, s, marks)) }
                    }
                }
            }
            g .map-relations {
                @for (from, to) in &candidates {
                    @for to in to {
                        @let (a, b) = (&map.points[*from], &map.points[*to]);
                        path d=(curve((a.x, a.y), (b.x, b.y), 0.14)) {}
                    }
                }
            }
            g .map-lines {}
            g {
                @for (i, p) in map.points.iter().enumerate() {
                    // 小さい点でも色が見えるよう、変わった所と見直しの候補は大きめにする。
                    @let r = if diff && (p.change.is_some() || candidates.contains_key(&i)) { p.r.max(5.5) } else { p.r };
                    a class=(class(i)) id={ "point:" (p.key) } href=(url(&p.key)) tabindex="-1"
                        aria-label=(p.label) data-to=(p.to.iter().map(usize::to_string).collect::<Vec<_>>().join(" "))
                        transform={ "translate(" (round(p.x)) " " (round(p.y)) ")" } style={ "--node-hue: " (hue(&p.doc)) } {
                        @if candidates.contains_key(&i) { circle .halo r=(round(r + 5.0)) {} }
                        circle .hit r=(round(r.max(7.0))) {}
                        circle .mark r=(round(r)) {}
                    }
                }
            }
            g .map-names aria-hidden="true" {
                @for (s, look) in map.isles.iter().zip(looks) {
                    text .name .sub[s.path.contains('/')] .quiet[quiet(s)] { (look.name) }
                }
            }
            g .map-labels aria-hidden="true" {}
        }
    }
    .into_string();
    html! {
        div .map data-selected=[selected] {
            svg .map-view .comparing[diff] .progress[matches!(overlay, Overlay::Code(_))] data-version=(version(&picture)) role="group"
                aria-label="正本全体の地図。島は Enter で拡大し、点は矢印キーで移って Enter で開く" {
                (PreEscaped(picture))
            }
            @if map.points.is_empty() {
                p .map-empty { "まだ要件も節もない" }
            } @else {
                div .map-legend { (legend(map, overlay, candidates.len())) }
            }
        }
    }
}

// owldex-impl: ui.map-coverage
/// 島の要件のうち、テストか実装から指されている割合の輪。
fn ring(map: &Map, isle: &Isle, marks: &[Marks]) -> Markup {
    let all: Vec<Marks> = map
        .points
        .iter()
        .zip(marks)
        .filter(|(p, _)| p.requirement && parent(&p.doc) == isle.path)
        .map(|(_, m)| *m)
        .collect();
    let marked = all.iter().filter(|m| **m != Marks::default()).count();
    let r = isle.r + 3.0;
    let length = std::f64::consts::TAU * r;
    let share = length * marked as f64 / all.len().max(1) as f64;
    html! {
        @if !all.is_empty() {
            circle .ring cx=(round(isle.x)) cy=(round(isle.y)) r=(round(r)) {}
            @if marked > 0 {
                circle .ring .share cx=(round(isle.x)) cy=(round(isle.y)) r=(round(r))
                    stroke-dasharray={ (round(share)) " " (round(length)) }
                    transform={ "rotate(-90 " (round(isle.x)) " " (round(isle.y)) ")" } {}
            }
        }
    }
}

/// 重ねたものを示す印の種類。右のパネルで使う。重ねていないときは `None`、印のない点は `plain`。
pub fn mark_class(
    point: &Point,
    at: usize,
    overlay: &Overlay,
    candidate: bool,
) -> Option<&'static str> {
    Some(match overlay {
        Overlay::None => return None,
        Overlay::Diff(_) => match point.change {
            Some(Change::Added) => "added",
            Some(Change::Modified) => "modified",
            Some(Change::Gone) => "gone",
            None if candidate => "candidate",
            None => "plain",
        },
        Overlay::Code(marks) if point.requirement => marks[at].code_class(),
        Overlay::Code(_) => "plain",
    })
}

/// 右のパネルに出す、選んだ点の状態。
pub fn state(point: &Point, at: usize, overlay: &Overlay, candidate: bool) -> Markup {
    let Some(class) = mark_class(point, at, overlay, candidate) else {
        return html! {};
    };
    let label = match (class, overlay) {
        ("added", _) => "増えた".to_string(),
        ("modified", _) => "変わった".to_string(),
        ("gone", _) => "消えた".to_string(),
        ("candidate", _) => "見直しの候補".to_string(),
        ("code-none", _) => "コードからの印なし".to_string(),
        (_, Overlay::Code(marks)) if point.requirement => {
            format!("テスト {}、実装 {}", marks[at].test, marks[at].impl_)
        }
        _ => return html! {},
    };
    html! { p .point-state { i class=(class) {} (label) } }
}

fn legend(map: &Map, overlay: &Overlay, candidates: usize) -> Markup {
    let changed = |c: Change| map.points.iter().filter(|p| p.change == Some(c)).count();
    match overlay {
        Overlay::None => html! {
            div { i {} "要件" }
            div { i .open {} "設計などの節" }
        },
        Overlay::Diff(against) => html! {
            p { (against) " との差分" }
            @for (class, label, n) in [
                ("added", "増えた", changed(Change::Added)),
                ("modified", "変わった", changed(Change::Modified)),
                ("gone", "消えた", changed(Change::Gone)),
            ] {
                div { i class=(class) {} (label) b { (n) } }
            }
            div {
                i .candidate {}
                "見直しの候補"
                // xref のない所は見つけられないので、0 件とは示さない。
                @if candidates > 0 { b { (candidates) } } @else { small { "xref からは見つからない" } }
            }
        },
        Overlay::Code(marks) => html! {
            p { "コードからの印" }
            @for (class, label) in Marks::KINDS {
                @let n = map.points.iter().zip(marks).filter(|(p, m)| p.requirement && m.kind() == class).count();
                div { i class={ "code-" (class) } {} (label) b { (n) } }
            }
        },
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

/// 2 点を結ぶ、`bend` だけふくらませた線。
fn curve((x1, y1): (f64, f64), (x2, y2): (f64, f64), bend: f64) -> String {
    let (cx, cy) = (
        (x1 + x2) / 2.0 - (y2 - y1) * bend,
        (y1 + y2) / 2.0 + (x2 - x1) * bend,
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
        let docs: Vec<(String, Vec<Node>)> = docs
            .iter()
            .map(|(p, src)| {
                (
                    p.to_string(),
                    super::super::doc::render(src, p, std::path::Path::new(".")),
                )
            })
            .collect();
        Map::build(&docs, &[])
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

    /// `old` から `new` への差分の印を付けた地図。
    fn compare(old: &str, new: &str) -> Map {
        let path = "a/index.adoc";
        let render = |src: &str| super::super::doc::render(src, path, std::path::Path::new("."));
        let mut nodes = render(new);
        diff::mark(&render(old), &mut nodes);
        diff::unwrap_marks(&mut nodes);
        Map::build(&[(path.to_string(), nodes)], &[])
    }

    // owldex-test: ui.map-diff
    #[test]
    fn 文書の頭や節の本文だけが足されたり消えたりしても分かる() {
        let body = "== 節\n\n";
        let old = format!("= A\n\n{body}=== 中\n\n文。\n");
        let new = format!("= A\n\n頭の文。\n\n{body}節の文。\n\n=== 中\n\n文。\n");
        let changes = |m: &Map| -> Vec<(String, Option<Change>)> {
            m.points.iter().map(|p| (p.key.clone(), p.change)).collect()
        };
        assert_eq!(
            changes(&compare(&old, &new)),
            [
                ("a/index.adoc".into(), Some(Change::Added)),
                ("a/index.adoc#_節".into(), Some(Change::Modified)),
                ("a/index.adoc#_中".into(), None),
            ]
        );
        assert_eq!(
            changes(&compare(&new, &old)),
            [
                ("a/index.adoc#_中".into(), None),
                ("-a/index.adoc".into(), Some(Change::Gone)),
                ("-a/index.adoc#_節".into(), Some(Change::Gone)),
            ]
        );
    }

    // owldex-test: ui.map-diff
    #[test]
    fn 差分で_変わった点と消えた点と見直しの候補が分かる() {
        let head = "= A\n:description: A\n\n== 要件\n\n";
        let old = format!(
            "{head}[[a.one]]一つめ::\n一つめの文。\n\n[[a.two]]二つめ::\n参照は xref:#a.one[一つめ]。\n\n[[a.lost]]消える::\n消える文。\n\n[[a.uses]]使う::\n参照は xref:#a.lost[消える]。\n\n[[a.far]]関わらない::\n参照は xref:#a.uses[使う]。\n\n== 古い節\n\n古い節の、よそと似ていない文。\n"
        );
        let new = format!(
            "{head}[[a.one]]一つめ::\n一つめの直した文。\n\n[[a.two]]二つめ::\n参照は xref:#a.one[一つめ]。\n\n[[a.uses]]使う::\n参照は xref:#a.lost[消える]。\n\n[[a.far]]関わらない::\n参照は xref:#a.uses[使う]。\n\n[[a.new]]増えた::\n増えた文。参照は xref:#a.one[一つめ]。\n"
        );
        let map = compare(&old, &new);
        let changes: Vec<(&str, Option<Change>)> = map
            .points
            .iter()
            .map(|p| (p.key.as_str(), p.change))
            .collect();
        assert_eq!(
            changes,
            [
                ("a.one", Some(Change::Modified)),
                ("a.two", None),
                ("a.uses", None),
                ("a.far", None),
                ("a.new", Some(Change::Added)),
                ("-a.lost", Some(Change::Gone)),
                ("-a/index.adoc#_古い節", Some(Change::Gone)),
            ]
        );
        // 自分が変わったものと、変わっていない点だけを参照するものは、候補にしない。
        let candidates: Vec<(&str, Vec<&str>)> = map
            .candidates()
            .iter()
            .map(|(i, to)| (map.points[*i].key.as_str(), keys(&map, to)))
            .collect();
        assert_eq!(
            candidates,
            [("a.two", vec!["a.one"]), ("a.uses", vec!["-a.lost"])]
        );
        // 島の場所と大きさは、今の版だけの地図と同じ。
        let now = build(&[("a/index.adoc", &new)]);
        let isle = |m: &Map| (m.isles.len(), m.isles[0].x, m.isles[0].y, m.isles[0].r);
        assert_eq!(isle(&map), isle(&now));
        let s = &map.isles[0];
        for p in &map.points {
            assert!((p.x - s.x).hypot(p.y - s.y) < s.r, "{} が島の外", p.key);
        }
        // 同じ版なら、印も候補もない。
        let same = compare(&new, &new);
        assert!(same.points.iter().all(|p| p.change.is_none()));
        assert!(same.candidates().is_empty());
    }

    // owldex-test: ui.map-diff
    #[test]
    fn ノードごと消えた島は_ほかの島を動かさずに空いた所へ置く() {
        let mut docs: Vec<(String, Vec<Node>)> = (0..12)
            .map(|i| {
                let src = format!("= N\n:description: N\n\n== 要件\n\n[[n{i}.r]]要件::\n文。\n");
                let path = format!("n{i}/index.adoc");
                let nodes = super::super::doc::render(&src, &path, std::path::Path::new("."));
                (path, nodes)
            })
            .collect();
        let (path, old) = docs.pop().unwrap();
        let mut nodes = vec![];
        diff::mark(&old, &mut nodes);
        let (now, map) = (Map::build(&docs, &[]), Map::build(&docs, &[(path, nodes)]));
        assert_eq!((now.isles.len(), map.isles.len()), (11, 12));
        assert!(moves(&now, &map).iter().all(|m| *m == 0.0));
        let gone = &map.isles[11];
        assert_eq!(gone.path, "n11");
        for s in &map.isles[..11] {
            assert!((s.x - gone.x).hypot(s.y - gone.y) > s.r + gone.r);
        }
    }

    // owldex-test: ui.map-coverage
    #[test]
    fn 印の色と島の輪は_要件だけを数える() {
        let map = build(&[(
            "a/index.adoc",
            "= A\n:description: A\n\n頭の文。\n\n== 要件\n\n[[a.both]]両方::\n文。\n\n[[a.test]]テスト::\n文。\n\n[[a.impl]]実装::\n文。\n\n[[a.none]]なし::\n文。\n",
        )]);
        let marks = [(0, 0), (2, 1), (1, 0), (0, 3), (0, 0)]
            .map(|(test, impl_)| Marks { test, impl_ })
            .to_vec();
        let look = [Look {
            name: "A".into(),
            description: String::new(),
            hue: 1,
        }];
        let overlay = Overlay::Code(marks);
        let drawn = draw(&map, &look, &overlay, &|k| k.to_string(), None).into_string();
        for (key, class) in [
            ("a/index.adoc", "dot"),
            ("a.both", "dot requirement code-both"),
            ("a.test", "dot requirement code-test"),
            ("a.impl", "dot requirement code-impl"),
            ("a.none", "dot requirement code-none"),
        ] {
            let want = format!("class=\"{class}\" id=\"point:{key}\"");
            assert!(drawn.contains(&want), "{want}: {drawn}");
        }
        for class in ["both", "test", "impl", "none"] {
            let row = drawn
                .split(&format!("<i class=\"code-{class}\">"))
                .nth(1)
                .unwrap();
            assert!(
                row.split("</div>").next().unwrap().ends_with("<b>1</b>"),
                "{row}"
            );
        }
        // 4 件のうち 3 件が指されている。
        let ring = drawn.split("stroke-dasharray=\"").nth(1).unwrap();
        let ring: Vec<f64> = ring
            .split('"')
            .next()
            .unwrap()
            .split(' ')
            .map(|n| n.parse().unwrap())
            .collect();
        assert!((ring[0] / ring[1] - 0.75).abs() < 0.01, "{ring:?}");
        assert!(!drawn.contains("未実装"));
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
        let drawn = draw(&map, &look, &Overlay::None, &|k| k.to_string(), None).into_string();
        assert!(drawn.contains("まだ要件も節もない"), "{drawn}");
    }
}
