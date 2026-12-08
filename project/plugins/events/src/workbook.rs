use crate::{Entry, xlsx::*};
use rust_xlsxwriter::Workbook;

pub(super) fn build(rows: &[Entry], against: Option<&str>) -> std::result::Result<Vec<u8>, String> {
    save(render(rows, against).map_err(error)?)
}

fn render(rows: &[Entry], against: Option<&str>) -> Result<Workbook> {
    const OVERVIEW: &str = "イベント概要";
    const LIST: &str = "イベント一覧";
    const DETAILS: &str = "イベント契約";
    let theme = Theme(0x5D477F);
    let mut book = Workbook::new();
    let mut overview = Overview::new(theme, OVERVIEW, against)?;
    let categories = tally(rows.iter().map(|r| r.event.category.as_str()));
    let senders = tally(
        rows.iter()
            .map(|r| r.event.emitter.as_str())
            .filter(|s| !s.is_empty()),
    );
    let flows: Vec<_> = rows
        .iter()
        .map(|r| {
            format!(
                "{} → {}",
                if r.event.emitter.is_empty() {
                    "発火元未記載"
                } else {
                    &r.event.emitter
                },
                if r.event.listeners.is_empty() {
                    "受信先未記載"
                } else {
                    &r.event.listeners
                },
            )
        })
        .collect();
    overview.card(0, "イベント", integer(rows.len()))?;
    overview.card(1, "分類", integer(categories.len()))?;
    overview.card(2, "発火元", integer(senders.len()))?;
    overview.nav(&[LIST, DETAILS])?;
    overview.changes(against, rows.iter().map(|r| r.change.as_str()))?;
    overview.counts("分類別のイベント", &categories)?;
    overview.counts("発火元 → 受信先", &tally(flows.iter().map(String::as_str)))?;
    overview.finish(&mut book);

    let columns = [
        ("イベント名", 25),
        ("発火条件", 34),
        ("発火元", 21),
        ("受信先", 26),
        ("概要", 35),
        ("分類", 19),
        ("差分", 10),
        ("契約", 14),
    ];
    let mut list = List::new(theme, LIST, OVERVIEW, &columns, 1)?;
    let mut details = Details::new(theme, DETAILS, OVERVIEW)?;
    for (entry, flow) in rows.iter().zip(flows) {
        let event = &entry.event;
        let data = &event.detail;
        let mut left = vec![
            fact("概要", &event.summary),
            fact("発火条件", &event.trigger),
            fact("発火元 → 受信先", flow),
            fact("分類", &event.category),
            fact("差分", &entry.change),
        ];
        let mut right = Vec::new();
        if let Some(message) = data.get("message") {
            left.extend([
                fact("チャネル", json_text(&data["channel"]["address"])),
                fact("操作の概要", json_text(&data["operation"]["summary"])),
            ]);
            right.extend([
                fact(
                    "ヘッダー",
                    contract_text(&message["headers"], &data["references"]),
                ),
                fact(
                    "ペイロード",
                    contract_text(&message["payload"], &data["references"]),
                ),
            ]);
        } else {
            for (label, key) in [
                ("説明", "description"),
                ("配送方式", "delivery"),
                ("順序", "ordering"),
                ("キャンセル可否", "cancelable"),
                ("バブリング", "bubbles"),
            ] {
                left.push(fact(label, json_text(&data[key])));
            }
            right.push(fact(
                "ペイロード",
                contract_text(&data["payload"], &serde_json::Value::Null),
            ));
        }
        let name = if let Some(message) = data.get("message") {
            message["title"]
                .as_str()
                .or_else(|| message["name"].as_str())
                .or_else(|| message["summary"].as_str())
                .or_else(|| data["operation"]["summary"].as_str())
                .unwrap_or("名称未記載のイベント")
        } else {
            &event.name
        };
        let jump = details.block(name, &Jump::top(LIST), &left, &right)?;
        list.row(
            vec![
                name.into(),
                event.trigger.as_str().into(),
                event.emitter.as_str().into(),
                event.listeners.as_str().into(),
                event.summary.as_str().into(),
                event.category.as_str().into(),
                entry.change.as_str().into(),
            ],
            Some(("契約へ →", &jump)),
        )?;
    }
    list.finish(&mut book)?;
    details.finish(&mut book)?;
    Ok(book)
}
