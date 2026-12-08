use crate::{DETAILS, Selection, model, schedule, xlsx::*};
use rust_xlsxwriter::Workbook;

pub(super) fn build(
    selection: &Selection,
    against: Option<&str>,
) -> std::result::Result<Vec<u8>, String> {
    save(render(selection, against).map_err(error)?)
}

fn render(selection: &Selection, against: Option<&str>) -> Result<Workbook> {
    const OVERVIEW: &str = "バッチ概要";
    const LIST: &str = "ジョブ一覧";
    const SPEC: &str = "ジョブ仕様";
    let rows = &selection.entries;
    let theme = Theme(0x85502C);
    let mut book = Workbook::new();
    let mut overview = Overview::new(theme, OVERVIEW, against)?;
    let conditions: Vec<_> = rows
        .iter()
        .map(|entry| schedule::condition(&entry.job, selection.names_for(entry)))
        .collect();
    let schedules: Vec<_> = rows
        .iter()
        .zip(&conditions)
        .filter(|(entry, _)| entry.job.trigger() == "cron")
        .map(|(entry, condition)| (entry.job.field("name"), condition.as_str()))
        .collect();
    overview.card(0, "ジョブ", integer(rows.len()))?;
    overview.card(1, "定期実行", integer(schedules.len()))?;
    overview.nav(&[LIST, SPEC])?;
    overview.changes(against, rows.iter().map(|r| r.change))?;
    overview.counts(
        "起動方式別のジョブ",
        &tally(rows.iter().map(|r| schedule::kind(&r.job))),
    )?;
    overview.schedule(&schedules)?;
    overview.finish(&mut book);

    let columns = [
        ("処理名", 29),
        ("目的", 43),
        ("起動方式", 15),
        ("起動条件", 61),
        ("変更", 10),
        ("仕様", 13),
    ];
    let mut list = List::new(theme, LIST, OVERVIEW, &columns, 1)?;
    let mut details = Details::new(theme, SPEC, OVERVIEW)?;
    for (entry, condition) in rows.iter().zip(conditions) {
        let job = &entry.job;
        let names = selection.names_for(entry);
        let mut contract = vec![
            fact("目的", job.field("description")),
            fact("起動条件", condition.as_str()),
            fact("変更", entry.change),
        ];
        let mut operation = Vec::new();
        for (label, key) in DETAILS {
            if *key == "trigger" {
                continue;
            }
            let target = if matches!(
                *key,
                "inputs" | "outputs" | "targets" | "effects" | "completion"
            ) {
                &mut contract
            } else {
                &mut operation
            };
            let data = &job.data[key];
            let text = match *key {
                "dependsOn" => data
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str())
                    .map(|reference| schedule::job_name(job, names, reference))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => {
                    if data.is_null() {
                        model::display(data)
                    } else {
                        json_text(data)
                    }
                }
            };
            target.push(fact(*label, text));
        }
        let jump = details.block(&job.field("name"), &Jump::top(LIST), &contract, &operation)?;
        list.row(
            vec![
                job.field("name").into(),
                job.field("description").into(),
                schedule::kind(job).into(),
                condition.into(),
                entry.change.into(),
            ],
            Some(("仕様へ →", &jump)),
        )?;
    }
    list.finish(&mut book)?;
    details.finish(&mut book)?;
    Ok(book)
}
