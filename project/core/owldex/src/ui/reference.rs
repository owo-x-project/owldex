//! 専用ページのリファレンス。本文の図表、MCP、書き出しと同じ一覧データを使う。

mod api;

use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use maud::{Markup, PreEscaped, html};
use owldex_plugin_host::table::{Cell, Row, Table};
use serde_json::{Map, Value};

use super::icons;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Api,
    Batch,
    Database,
    Events,
}

impl Kind {
    pub(super) fn of(plugin: &str) -> Option<Self> {
        Some(match plugin {
            "api" => Self::Api,
            "batch" => Self::Batch,
            "database" => Self::Database,
            "events" => Self::Events,
            _ => return None,
        })
    }

    fn title_column(self) -> &'static str {
        match self {
            Self::Api => "パス",
            Self::Batch => "処理名",
            Self::Database => "テーブル",
            Self::Events => "イベント名",
        }
    }

    fn subtitle_column(self) -> &'static str {
        match self {
            Self::Api | Self::Events => "概要",
            Self::Batch => "目的",
            Self::Database => "用途",
        }
    }
}

struct Entry<'a> {
    kind: Kind,
    table: &'a Table,
    row: &'a Row,
}

impl<'a> Entry<'a> {
    fn cell(&self, heading: &str) -> Option<&'a Cell> {
        let index = self
            .table
            .columns
            .iter()
            .position(|c| c.heading == heading)?;
        self.row.cells.get(index)
    }

    fn text(&self, heading: &str) -> &str {
        self.cell(heading).map_or("", cell_text)
    }

    fn title(&self) -> &str {
        self.text(self.kind.title_column())
    }

    fn owner(&self, fallback: &'a str) -> (&'a str, Option<&'a str>) {
        match self.cell("所属ノード") {
            Some(Cell::Link { text, href }) => {
                let node = text.strip_prefix("docs/specs").unwrap_or(text);
                (
                    node.trim_start_matches('/'),
                    Some(href.trim_end_matches('/')),
                )
            }
            _ => (fallback, None),
        }
    }

    // 同じパスや名前を持つ別ファイル・別ノードの項目と区別する。
    fn anchor(&self) -> String {
        let mut hash = DefaultHasher::new();
        for key in ["所属ノード", "定義元", "メソッド", "識別子", "ID"] {
            self.text(key).hash(&mut hash);
        }
        let schema = self.text("スキーマ");
        let title = self.title();
        if matches!(self.kind, Kind::Batch) {
            let key = self.text("ID");
            key.rsplit_once('#')
                .map_or(key, |(_, id)| id)
                .hash(&mut hash);
        } else if matches!(self.kind, Kind::Database) && !schema.is_empty() {
            format!("{schema}.{title}").hash(&mut hash);
        } else {
            title.hash(&mut hash);
        }
        format!("reference-{:016x}", hash.finish())
    }

    fn fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.row
            .detail
            .iter()
            .flat_map(|detail| &detail.rows)
            .filter_map(|row| {
                let [key, value] = row.as_slice() else {
                    return None;
                };
                Some((cell_text(key), cell_text(value)))
            })
    }

    fn definition(&self) -> Value {
        Value::Object(
            self.fields()
                .filter_map(|(key, value)| {
                    serde_json::from_str(value)
                        .ok()
                        .map(|value| (key.into(), value))
                })
                .collect(),
        )
    }
}

fn cell_text(cell: &Cell) -> &str {
    match cell {
        Cell::Text(text) | Cell::Link { text, .. } => text,
        _ => "",
    }
}

fn node_label(node: &str) -> &str {
    if node.is_empty() { "正本" } else { node }
}

pub(super) fn catalog(kind: Kind, table: &Table) -> Markup {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for group in &table.groups {
        for row in &group.rows {
            let entry = Entry { kind, table, row };
            groups
                .entry(entry.owner(&group.name))
                .or_default()
                .push(entry);
        }
    }
    let count: usize = groups.values().map(Vec::len).sum();
    html! {
        @if count == 0 {
            p .reference-empty { "0 件の定義" }
        } @else {
            div .reference-catalog {
                nav .reference-outline aria-label="このページの項目" {
                    p { (count) " 件" }
                    @for ((node, _), entries) in &groups {
                        div .reference-outline-group { (node_label(node)) }
                        ul {
                            @for entry in entries {
                                li {
                                    a href={ "#" (entry.anchor()) } {
                                        @if matches!(kind, Kind::Api) {
                                            (badge(entry.text("メソッド"), "method"))
                                        }
                                        @if matches!(kind, Kind::Batch) {
                                            span { (entry.title()) }
                                        } @else {
                                            code { (entry.title()) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                div .reference-groups {
                    @for ((node, href), entries) in &groups {
                        section .reference-group {
                            h2 {
                                @if let Some(href) = href {
                                    a href={ (href) "/" } {
                                        (node_label(node))
                                        (PreEscaped(icons::ARROW))
                                    }
                                } @else {
                                    span { (node_label(node)) }
                                }
                            }
                            @for entry in entries {
                                (article(entry))
                            }
                        }
                    }
                }
            }
        }
    }
}

fn badge(label: &str, style: &str) -> Markup {
    html! { span .reference-badge data-kind=(style) data-label=(label) { (label) } }
}

fn article(entry: &Entry) -> Markup {
    let title = entry.title();
    let subtitle = entry.text(entry.kind.subtitle_column());
    let change = entry.text("差分");
    let change = if change.is_empty() {
        entry.text("変更")
    } else {
        change
    };
    html! {
        article .reference-entry id=(entry.anchor()) {
            header .reference-entry-head {
                h3 {
                    @if matches!(entry.kind, Kind::Api) { (badge(entry.text("メソッド"), "method")) }
                    @if matches!(entry.kind, Kind::Batch) {
                        span { (title) }
                    } @else {
                        code { (title) }
                    }
                }
                @if !change.is_empty() { (badge(change, "change")) }
                a .reference-anchor href={ "#" (entry.anchor()) } aria-label={ (title) " へのリンク" } { "#" }
            }
            @if !subtitle.is_empty() { p .reference-summary { (subtitle) } }
            @match entry.kind {
                Kind::Api => (api::contract(entry.text("メソッド"), entry.text("パス"), &entry.definition())),
                Kind::Batch => (batch(entry)),
                Kind::Database => (database(&entry.definition())),
                Kind::Events => (event(entry, &entry.definition())),
            }
        }
    }
}

fn batch(entry: &Entry) -> Markup {
    let populated = || {
        entry
            .fields()
            .filter(|(_, value)| !value.is_empty() && *value != "未記載")
    };
    let policy = ["タイムアウト", "排他", "冪等性", "再試行", "異常時処理"];
    let flow = ["副作用", "完了条件"];
    let fields = |labels: &[&str]| {
        pairs(
            populated()
                .filter(|(label, _)| labels.contains(label))
                .collect(),
        )
    };
    html! {
        @if !entry.text("起動方式").is_empty() {
            dl .reference-pairs {
                div {
                    dt { "起動条件" }
                    dd { (entry.text("起動条件")) }
                }
            }
        }
        div .reference-columns {
            div {
                (fields(&flow))
                (pairs(populated().filter(|(label, _)| !flow.contains(label) && !policy.contains(label) && *label != "起動契約").collect()))
            }
            div {
                @if populated().any(|(label, _)| policy.contains(&label)) {
                    section .reference-section {
                        h4 { "実行ポリシー" }
                        (fields(&policy))
                    }
                }
                @if let Some((_, trigger)) = populated().find(|(label, _)| *label == "起動契約") {
                    @if let Ok(value) = serde_json::from_str(trigger) {
                        (code("起動契約", "json", &pretty(&value)))
                    } @else {
                        (code("起動契約", "plaintext", trigger))
                    }
                }
            }
        }
    }
}

fn pairs(fields: Vec<(&str, &str)>) -> Markup {
    html! {
        @if !fields.is_empty() {
            dl .reference-pairs {
                @for (label, value) in fields {
                    div { dt { (label) } dd { (value) } }
                }
            }
        }
    }
}

fn database(definition: &Value) -> Markup {
    html! {
        div .reference-columns {
            div {
                @if let Some(columns) = definition["カラム"].as_array() {
                    section .reference-section {
                        h4 { "カラム" }
                        dl .reference-fields {
                            @for column in columns {
                                div {
                                    dt {
                                        code { (text(&column["物理名"])) }
                                        span .reference-type { (text(&column["型"])) }
                                        @if column["PK"] == true { (badge("PK", "flag")) }
                                        @if column["一意"] == true { (badge("UNIQUE", "flag")) }
                                        @match text(&column["NULL"]) {
                                            "Some(NotNull)" => (badge("NOT NULL", "flag")),
                                            "Some(Null)" => (badge("NULL", "flag")),
                                            _ => {},
                                        }
                                    }
                                    @if let Some(note) = column["説明"].as_str().filter(|note| !note.is_empty()) {
                                        dd { (note) }
                                    }
                                    @if let Some(settings) = column["設定"].as_str() {
                                        dd { code { (settings) } }
                                    }
                                }
                            }
                        }
                    }
                }
                @if let Some(relations) = definition["参照"].as_array().filter(|items| !items.is_empty()) {
                    section .reference-section {
                        h4 { "参照関係" }
                        ul { @for relation in relations { li { code { (text(relation)) } } } }
                    }
                }
                @if let Some(indexes) = definition["インデックス"].as_str() {
                    section .reference-section {
                        h4 { "インデックス" }
                        (code("DBML", "plaintext", indexes))
                    }
                }
            }
            @if let Some(source) = definition["定義"].as_str() {
                aside .reference-examples aria-label="テーブルの定義" {
                    (code("DBML", "plaintext", source))
                }
            }
        }
    }
}

fn event(entry: &Entry, definition: &Value) -> Markup {
    let payload = definition
        .get("payload")
        .or_else(|| definition.pointer("/message/payload"));
    let channel = text(&definition["channel"]["address"]);
    let delivery = definition.get("delivery").map(display).unwrap_or_default();
    let properties = [
        ("発火元", entry.text("発火元")),
        ("受信先", entry.text("受信先")),
        ("発火条件", entry.text("発火条件")),
        ("分類", entry.text("分類")),
        ("チャネル", channel),
        ("配信", &delivery),
        ("説明", text(&definition["description"])),
    ];
    html! {
        div .reference-columns {
            div {
                (pairs(properties.into_iter().filter(|(_, value)| !value.is_empty()).collect()))
                @if let Some(schema) = payload {
                    section .reference-section {
                        h4 { "ペイロード" }
                        (api::schema_fields(schema))
                    }
                }
            }
            aside .reference-examples aria-label="イベントの定義" {
                @if let Some(payload) = payload {
                    (code("ペイロードのスキーマ", "json", &pretty(payload)))
                }
                details .reference-more {
                    summary { "イベント定義の詳細" }
                    (code("JSON", "json", &pretty(definition)))
                }
            }
        }
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn display(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn object(value: &Value) -> impl Iterator<Item = (&str, &Value)> {
    value
        .as_object()
        .into_iter()
        .flat_map(Map::iter)
        .map(|(key, value)| (key.as_str(), value))
}

fn code(label: &str, language: &str, source: &str) -> Markup {
    html! {
        div .listingblock .reference-code {
            div .code-head {
                span { (label) }
                button .code-copy type="button" aria-label={ (label) " をコピーする" } title="コピーする" {
                    (PreEscaped(icons::COPY))
                }
            }
            div .content {
                pre tabindex="0" aria-label=(label) { code class={ "language-" (language) } { (source) } }
            }
        }
    }
}
