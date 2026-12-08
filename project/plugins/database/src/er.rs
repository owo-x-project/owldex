//! DBML のテーブルと参照を ER 図として描く。

use crate::Entry;
use crate::parser::{Endpoint, Reference};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

const PAD: usize = 24;
const HEADER: usize = 38;
const ROW: usize = 26;
const MAX_COLUMNS: usize = 3;

const STYLE: &str = r#"<style>
.database-er { --canvas: #f6f8fc; --panel: #eef2f8; --paper: #fff; --stripe: #f6f8fc;
  --border: #aebed0; --divider: #dbe4ef; --head: #e0e9f6; --ink: #18283e;
  --muted: #4b5f78; --key: #234f8c; --line: #576f8b; --active: #1756ae;
  font: 13px system-ui, sans-serif; fill: var(--ink); }
.database-er .er-canvas { fill: var(--canvas); }
.database-er .er-panel { fill: var(--panel); stroke: var(--divider); }
.database-er .er-heading { font-weight: 650; fill: var(--muted); }
.database-er .er-card { fill: var(--paper); }
.database-er .er-outline { fill: none; stroke: var(--border); }
.database-er .er-head { fill: var(--head); }
.database-er .er-stripe { fill: var(--stripe); }
.database-er .er-divider { stroke: var(--divider); }
.database-er .er-mono { font-family: ui-monospace, Menlo, Consolas, monospace; }
.database-er .er-name { font-size: 14px; font-weight: 700; }
.database-er .er-meta { fill: var(--muted); font-size: 12px; }
.database-er .er-key { fill: var(--key); font-size: 11px; font-weight: 700; }
.database-er .er-line, .database-er .er-end { fill: none; stroke: var(--line); stroke-width: 1.5;
  stroke-linecap: round; stroke-linejoin: round; }
.database-er .er-external { stroke-dasharray: 5 4; }
.database-er .er-halo { fill: none; stroke: var(--panel); stroke-width: 5; stroke-linejoin: round; }
.database-er .er-hit { fill: none; stroke: transparent; stroke-width: 14; }
.database-er .er-edge:hover .er-line, .database-er .er-edge:hover .er-end { stroke: var(--active); stroke-width: 2.5; }
@media screen and (prefers-color-scheme:dark){
.database-er { --canvas: #171e29; --panel: #1c2533; --paper: #242f3e; --stripe: #202a38;
  --border: #526780; --divider: #35455a; --head: #30435d; --ink: #eff5ff;
  --muted: #b4c3d7; --key: #a7cbff; --line: #a0b5d0; --active: #c3deff; }
}
</style>"#;

#[derive(Default)]
struct Field<'a> {
    name: &'a str,
    data_type: &'a str,
    primary: bool,
    foreign: bool,
}

struct Card<'a> {
    id: &'a str,
    name: &'a str,
    external: bool,
    fields: Vec<Field<'a>>,
}

impl Card<'_> {
    fn height(&self) -> usize {
        HEADER + ROW * self.fields.len()
    }

    fn metrics(&self) -> (usize, usize) {
        let names = self
            .fields
            .iter()
            .map(|f| text_width(f.name))
            .max()
            .unwrap_or(0);
        let types = self
            .fields
            .iter()
            .map(|f| text_width(f.data_type))
            .max()
            .unwrap_or(0);
        let type_x = 52 + names + 16;
        let title_width = 28 + text_width(self.name) + usize::from(self.external) * 72;
        (type_x, 220.max(title_width).max(type_x + types + 14))
    }

    fn port(&self, endpoint: &Endpoint) -> usize {
        endpoint
            .columns
            .first()
            .and_then(|name| self.fields.iter().position(|f| f.name == name))
            .map_or(HEADER / 2, |row| HEADER + ROW * row + ROW / 2)
    }
}

struct Edge<'a> {
    left: usize,
    right: usize,
    reference: &'a Reference,
}

fn graph<'a>(rows: &[&'a Entry]) -> (Vec<Card<'a>>, Vec<Edge<'a>>) {
    let references: BTreeSet<_> = rows.iter().flat_map(|r| &r.table_def.relations).collect();
    let mut ids = BTreeMap::new();
    let mut cards = Vec::new();
    for row in rows {
        let table = &row.table_def;
        ids.insert(table.id.as_str(), cards.len());
        cards.push(Card {
            id: &table.id,
            name: &table.name,
            external: false,
            fields: table
                .columns
                .iter()
                .map(|column| Field {
                    name: &column.name,
                    data_type: &column.data_type,
                    primary: column.primary,
                    foreign: false,
                })
                .collect(),
        });
    }
    let mut edges = Vec::new();
    for reference in references {
        let mut add_endpoint = |end: &'a Endpoint, foreign| {
            let index = *ids.entry(end.table.as_str()).or_insert_with(|| {
                let index = cards.len();
                cards.push(Card {
                    id: &end.table,
                    name: &end.name,
                    external: true,
                    fields: Vec::new(),
                });
                index
            });
            let card = &mut cards[index];
            for name in &end.columns {
                if let Some(field) = card.fields.iter_mut().find(|f| f.name == name) {
                    field.foreign |= foreign;
                } else if card.external {
                    card.fields.push(Field {
                        name,
                        foreign,
                        ..Field::default()
                    });
                }
            }
            index
        };
        edges.push(Edge {
            left: add_endpoint(&reference.left, reference.foreign_on_left == Some(true)),
            right: add_endpoint(&reference.right, reference.foreign_on_left == Some(false)),
            reference,
        });
    }
    (cards, edges)
}

#[derive(Clone, Copy, Default)]
struct Position {
    column: usize,
    y: usize,
}

fn place(cards: &[Card<'_>], edges: &[Edge<'_>]) -> (Vec<Position>, usize) {
    let mut neighbors = vec![Vec::new(); cards.len()];
    let mut parents = vec![0; cards.len()];
    let mut children = vec![Vec::new(); cards.len()];
    for edge in edges.iter().filter(|e| e.left != e.right) {
        neighbors[edge.left].push(edge.right);
        neighbors[edge.right].push(edge.left);
        if let Some(left_is_foreign) = edge.reference.foreign_on_left {
            let (parent, child) = if left_is_foreign {
                (edge.right, edge.left)
            } else {
                (edge.left, edge.right)
            };
            parents[child] += 1;
            children[parent].push(child);
        }
    }
    let mut roots: Vec<_> = (0..cards.len()).collect();
    roots.sort_by_key(|&i| {
        (
            neighbors[i].is_empty(),
            parents[i] != 0,
            std::cmp::Reverse(children[i].len()),
            std::cmp::Reverse(neighbors[i].len()),
        )
    });
    // Keep each foreign-key table to the right of its parents where the
    // column limit allows. Cycles fall back to walking the undirected graph.
    let mut pending = parents.clone();
    let mut ranks = vec![0; cards.len()];
    let mut ready: VecDeque<_> = roots.iter().copied().filter(|&i| pending[i] == 0).collect();
    while let Some(parent) = ready.pop_front() {
        for &child in &children[parent] {
            ranks[child] = ranks[child].max(ranks[parent] + 1);
            pending[child] -= 1;
            if pending[child] == 0 {
                ready.push_back(child);
            }
        }
    }
    let mut positions = vec![Position::default(); cards.len()];
    let mut placed = vec![false; cards.len()];
    let mut bottoms = [0; MAX_COLUMNS];
    let mut columns = 1;
    for root in roots {
        if placed[root] {
            continue;
        }
        let start = if neighbors[root].is_empty() {
            let limit = cards.len().min(MAX_COLUMNS);
            (0..limit).min_by_key(|&i| bottoms[i]).unwrap_or(0)
        } else {
            // Give each connected component its own vertical band.
            let bottom = bottoms.into_iter().max().unwrap_or(0);
            bottoms.fill(bottom);
            0
        };
        let mut queue = VecDeque::from([(root, start)]);
        placed[root] = true;
        while let Some((i, fallback)) = queue.pop_front() {
            let column = if pending[i] == 0 && (parents[i] != 0 || !children[i].is_empty()) {
                ranks[i].min(MAX_COLUMNS - 1)
            } else {
                fallback
            };
            positions[i] = Position {
                column,
                y: bottoms[column],
            };
            bottoms[column] += cards[i].height() + 30;
            columns = columns.max(column + 1);
            for &next in &neighbors[i] {
                if !placed[next] {
                    placed[next] = true;
                    queue.push_back((next, (column + 1) % MAX_COLUMNS));
                }
            }
        }
    }
    (positions, columns)
}

#[derive(Default)]
struct Gap {
    lanes: Vec<Vec<(isize, isize)>>,
}

impl Gap {
    fn reserve(&mut self, a: isize, b: isize) -> usize {
        let (start, end) = (a.min(b), a.max(b));
        let lane = self
            .lanes
            .iter()
            .position(|lane| lane.iter().all(|&(s, e)| e + 10 < start || end + 10 < s))
            .unwrap_or(self.lanes.len());
        if lane == self.lanes.len() {
            self.lanes.push(Vec::new());
        }
        self.lanes[lane].push((start, end));
        lane
    }

    fn width(&self) -> usize {
        60.max(45 + self.lanes.len() * 11)
    }
}

struct Route {
    y1: isize,
    y2: isize,
    lane1: usize,
    lane2: usize,
    over: Option<isize>,
}

fn routes(
    cards: &[Card<'_>],
    edges: &[Edge<'_>],
    positions: &[Position],
    gaps: &mut [Gap],
) -> (Vec<Route>, usize) {
    let mut top = 0;
    let routes = edges
        .iter()
        .map(|edge| {
            let a = positions[edge.left];
            let b = positions[edge.right];
            let mut y1 = (a.y + cards[edge.left].port(&edge.reference.left)) as isize;
            let mut y2 = (b.y + cards[edge.right].port(&edge.reference.right)) as isize;
            if edge.left == edge.right && y1 == y2 {
                y1 -= 6;
                y2 += 6;
            }
            let gap = a.column.min(b.column);
            if a.column.abs_diff(b.column) <= 1 {
                let lane = gaps[gap].reserve(y1, y2);
                Route {
                    y1,
                    y2,
                    lane1: lane,
                    lane2: lane,
                    over: None,
                }
            } else {
                // Reserve a track above the cards so the line clears the middle column.
                top += 14;
                let over = -(top as isize);
                let lane1 = gaps[gap + usize::from(a.column > b.column)].reserve(y1, over);
                let lane2 = gaps[gap + usize::from(b.column > a.column)].reserve(y2, over);
                Route {
                    y1,
                    y2,
                    lane1,
                    lane2,
                    over: Some(over),
                }
            }
        })
        .collect();
    (routes, top)
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn text_width(text: &str) -> usize {
    text.chars()
        .map(|c| if c.is_ascii() { 9 } else { 15 })
        .sum()
}

fn symbol(x: usize, y: isize, direction: isize, many: bool) -> String {
    let x = x as isize;
    let tip = x + direction * 12;
    if many {
        format!("M{x} {} L{tip} {y} L{x} {}", y - 5, y + 5)
    } else {
        let bar = x + direction * 8;
        format!("M{bar} {} V{}", y - 5, y + 5)
    }
}

fn draw_card(out: &mut String, card: &Card<'_>, x: usize, y: usize, width: usize) {
    let height = card.height();
    let right = x + width;
    let body = y + HEADER;
    let (type_x, _) = card.metrics();
    let _ = write!(
        out,
        r#"<g><title>{}</title><rect class="er-card" x="{x}" y="{y}" width="{width}" height="{height}" rx="7"/><path class="er-head" d="M{x} {body}V{}q0 -7 7 -7H{}q7 0 7 7V{body}Z"/><text class="er-mono er-name" x="{}" y="{}">{}</text>"#,
        xml(card.id),
        y + 7,
        right - 7,
        x + 14,
        y + 24,
        xml(card.name)
    );
    if card.external {
        let _ = write!(
            out,
            r#"<text class="er-meta" text-anchor="end" x="{}" y="{}">外部参照</text>"#,
            right - 12,
            y + 24
        );
    }
    for (i, field) in card.fields.iter().enumerate() {
        let row = body + ROW * i;
        if i % 2 == 0 && i + 1 < card.fields.len() {
            let _ = write!(
                out,
                r#"<rect class="er-stripe" x="{x}" y="{row}" width="{width}" height="{ROW}"/>"#
            );
        }
        let _ = write!(out, r#"<path class="er-divider" d="M{x} {row}H{right}"/>"#);
        let keys = match (field.primary, field.foreign) {
            (true, true) => "PK FK",
            (true, false) => "PK",
            (false, true) => "FK",
            (false, false) => "",
        };
        let baseline = row + 17;
        let _ = write!(
            out,
            r#"<text class="er-key" x="{}" y="{baseline}">{keys}</text><text class="er-mono" x="{}" y="{baseline}">{}</text><text class="er-mono er-meta" x="{}" y="{baseline}">{}</text>"#,
            x + 12,
            x + 52,
            xml(field.name),
            x + type_x,
            xml(field.data_type)
        );
    }
    let dash = if card.external { " er-external" } else { "" };
    let _ = write!(
        out,
        r#"<rect class="er-outline{dash}" x="{x}" y="{y}" width="{width}" height="{height}" rx="7"/></g>"#
    );
}

fn describe(end: &Endpoint) -> String {
    match end.columns.as_slice() {
        [column] => format!("{}.{column}", end.table),
        columns => format!("{}.({})", end.table, columns.join(", ")),
    }
}

fn draw_panel(out: &mut String, rows: &[&Entry], y: usize) -> (usize, usize) {
    let (cards, edges) = graph(rows);
    let (positions, columns) = place(&cards, &edges);
    let mut gaps: Vec<_> = (0..columns).map(|_| Gap::default()).collect();
    let (routes, top) = routes(&cards, &edges, &positions, &mut gaps);
    let card_top = y + 48 + top;
    let mut widths = vec![0; columns];
    let mut bottom = 0;
    for (card, p) in cards.iter().zip(&positions) {
        widths[p.column] = widths[p.column].max(card.metrics().1);
        bottom = bottom.max(p.y + card.height());
    }
    let mut width = 2 * PAD;
    let mut xs = Vec::new();
    for (column, (&card_width, gap)) in widths.iter().zip(&gaps).enumerate() {
        xs.push(width);
        width += card_width;
        if column + 1 < columns || !gap.lanes.is_empty() {
            width += gap.width();
        }
    }
    let first = rows[0];
    let service = if first.service == first.source {
        first.source.rsplit('/').next().unwrap_or(&first.source)
    } else {
        &first.service
    };
    let width = (width + 2 * PAD).max(4 * PAD + text_width(service));
    let height = card_top + bottom + PAD - y;
    let _ = write!(
        out,
        r#"<g><title>{}</title><rect class="er-panel" x="{PAD}" y="{y}" width="{}" height="{height}" rx="10"/><text class="er-heading" x="{}" y="{}">{}</text>"#,
        xml(&first.source),
        width - 2 * PAD,
        2 * PAD,
        y + 26,
        xml(service)
    );
    for (edge, route) in edges.iter().zip(routes) {
        let a = positions[edge.left].column;
        let b = positions[edge.right].column;
        let gap = a.min(b);
        let (x1, dir1) = if a <= b {
            (xs[a] + widths[a], 1)
        } else {
            (xs[a], -1)
        };
        let (x2, dir2) = if a >= b {
            (xs[b] + widths[b], 1)
        } else {
            (xs[b], -1)
        };
        let y1 = card_top as isize + route.y1;
        let y2 = card_top as isize + route.y2;
        let track_x = |gap: usize, lane| xs[gap] + widths[gap] + 23 + lane * 11;
        let d = if let Some(over) = route.over {
            let lane1 = track_x(gap + usize::from(a > b), route.lane1);
            let lane2 = track_x(gap + usize::from(b > a), route.lane2);
            let over = card_top as isize + over;
            format!("M{x1} {y1}H{lane1}V{over}H{lane2}V{y2}H{x2}")
        } else {
            let lane = track_x(gap, route.lane1);
            format!("M{x1} {y1}H{lane}V{y2}H{x2}")
        };
        let left = symbol(x1, y1, dir1, edge.reference.left_many);
        let right = symbol(x2, y2, dir2, edge.reference.right_many);
        let dash = if cards[edge.left].external || cards[edge.right].external {
            " er-external"
        } else {
            ""
        };
        let _ = write!(
            out,
            r#"<g class="er-edge"><title>{} ↔ {}</title><path class="er-halo" d="{d}"/><path class="er-line{dash}" d="{d}"/><path class="er-end" d="{left}{right}"/><path class="er-hit" d="{d}"/></g>"#,
            xml(&describe(&edge.reference.left)),
            xml(&describe(&edge.reference.right))
        );
    }
    for (card, p) in cards.iter().zip(positions) {
        draw_card(out, card, xs[p.column], card_top + p.y, widths[p.column]);
    }
    out.push_str("</g>");
    (width, height)
}

pub fn diagram(rows: &[Entry]) -> String {
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for row in rows {
        groups
            .entry((&row.owner, &row.source))
            .or_default()
            .push(row);
    }
    let mut out = String::new();
    let mut width = 392;
    let mut y = 44;
    for group in groups.values() {
        let (w, h) = draw_panel(&mut out, group, y);
        width = width.max(w);
        y += h + 16;
    }
    if groups.is_empty() {
        let _ = write!(
            out,
            r#"<text class="er-meta" x="{PAD}" y="{y}">表示するテーブルがありません</text>"#
        );
    } else {
        let one = symbol(216, y as isize - 4, 1, false);
        let many = symbol(291, y as isize - 4, 1, true);
        let _ = write!(
            out,
            r#"<g class="er-meta"><text x="{PAD}" y="{y}">PK 主キー</text><text x="112" y="{y}">FK 外部キー</text><path class="er-line" d="M210 {}h24 M291 {}h24"/><path class="er-end" d="{one}{many}"/><text x="241" y="{y}">1</text><text x="322" y="{y}">多</text></g>"#,
            y - 4,
            y - 4
        );
    }
    let height = y + PAD;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="database-er" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-label="ER 図"><title>ER 図</title>{STYLE}<rect class="er-canvas" width="{width}" height="{height}" rx="12"/>{out}</svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Contract, entries, parser};

    #[test]
    fn lays_out_composite_and_self_references_after_filtering() {
        let source = r#"
            Table tenants {
                id int
                region int
                indexes { (id, region) [pk] }
            }
            Table users {
                id int [pk]
                manager_id int [ref: > users.id]
                tenant_id int
                tenant_region int
            }
            Ref: tenants.(id, region) < users.(tenant_id, tenant_region)
        "#;
        let contract = Contract {
            owner: "docs/specs".into(),
            path: "docs/specs/app.dbml".into(),
            source: source.into(),
            definition: parser::parse(source).unwrap(),
        };
        let rows = entries(std::iter::once(&contract));
        let (cards, edges) = graph(&rows.iter().collect::<Vec<_>>());
        let (positions, columns) = place(&cards, &edges);
        assert_eq!(columns, 2);
        assert_eq!(positions[0].column, 0);
        assert_eq!(positions[1].column, 1);
        assert!(cards[0].fields.iter().all(|field| field.primary));
        assert!(cards[1].fields[1..].iter().all(|field| field.foreign));
        assert_eq!(
            cards[1].port(&edges[0].reference.right),
            HEADER + 2 * ROW + ROW / 2
        );
        let full_svg = diagram(&rows);
        assert!(full_svg.contains(">tenants</text>") && full_svg.contains(">users</text>"));
        assert!(!full_svg.contains(">public.users</text>"));
        assert!(full_svg.contains("public.users.manager_id ↔ public.users.id"));
        assert!(full_svg.contains(">PK</text>") && full_svg.contains(">FK</text>"));
        let svg = diagram(&rows[..1]);
        assert!(
            svg.contains("public.tenants.(id, region) ↔ public.users.(tenant_id, tenant_region)")
        );
        assert!(svg.contains("er-line er-external"));
    }
}
