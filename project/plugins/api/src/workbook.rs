use crate::{Entry, xlsx::*};
use rust_xlsxwriter::Workbook;

pub(super) fn build(rows: &[Entry], against: Option<&str>) -> std::result::Result<Vec<u8>, String> {
    save(render(rows, against).map_err(error)?)
}

fn render(rows: &[Entry], against: Option<&str>) -> Result<Workbook> {
    const OVERVIEW: &str = "API概要";
    const LIST: &str = "操作一覧";
    const DETAILS: &str = "操作仕様";
    let theme = Theme(0x164F76);
    let mut book = Workbook::new();
    let mut overview = Overview::new(theme, OVERVIEW, against)?;
    let services = tally(rows.iter().map(|r| r.service.as_str()));
    let methods = tally(rows.iter().map(|r| r.operation.method.as_str()));
    let tags = tally(
        rows.iter()
            .flat_map(|r| r.operation.tags.split(", "))
            .filter(|s| !s.is_empty()),
    );
    overview.card(0, "操作", integer(rows.len()))?;
    overview.card(1, "サービス", integer(services.len()))?;
    overview.card(2, "タグ", integer(tags.len()))?;
    overview.nav(&[LIST, DETAILS])?;
    overview.changes(against, rows.iter().map(|r| r.change))?;
    overview.counts("サービス別の操作", &services)?;
    overview.counts("メソッド別の操作", &methods)?;
    overview.finish(&mut book);

    let columns = [
        ("サービス", 21),
        ("タグ", 19),
        ("メソッド", 12),
        ("パス", 33),
        ("概要", 38),
        ("差分", 10),
        ("仕様", 13),
    ];
    let mut list = List::new(theme, LIST, OVERVIEW, &columns, 4)?;
    let mut details = Details::new(theme, DETAILS, OVERVIEW)?;
    let contract = |value| contract_text(value, &serde_json::Value::Null);
    for entry in rows {
        let op = &entry.operation;
        let data = &op.detail;
        let mut request = vec![
            fact("サービス", &entry.service),
            fact("概要", &op.summary),
            fact("説明", json_text(&data["description"])),
            fact("差分", entry.change),
        ];
        if let Some(parameters) = data["parameters"].as_array() {
            for param in parameters {
                let name = param["name"].as_str().unwrap_or("");
                let place = param["in"].as_str().unwrap_or("");
                let required = if param["required"].as_bool() == Some(true) {
                    "・必須"
                } else {
                    ""
                };
                request.push(fact(
                    format!("パラメータ  {name}（{place}{required}）"),
                    contract(param),
                ));
            }
        }
        request.push(fact("リクエスト本文", contract(&data["requestBody"])));
        let mut response = vec![
            fact("認証要件", json_text(&data["security"])),
            fact("認証方式", json_text(&data["securitySchemes"])),
        ];
        if let Some(responses) = data["responses"].as_object() {
            for (status, value) in responses {
                response.push(fact(format!("レスポンス  {status}"), contract(value)));
            }
        }
        let jump = details.block(
            &format!("{}  {}", op.method, op.path),
            &Jump::top(LIST),
            &request,
            &response,
        )?;
        list.row(
            vec![
                entry.service.as_str().into(),
                op.tags.as_str().into(),
                op.method.as_str().into(),
                op.path.as_str().into(),
                op.summary.as_str().into(),
                entry.change.into(),
            ],
            Some(("仕様へ →", &jump)),
        )?;
    }
    list.finish(&mut book)?;
    details.finish(&mut book)?;
    Ok(book)
}
