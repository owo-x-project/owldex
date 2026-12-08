//! cron の検査と、起動時刻の表示に使う日本語の説明。
use crate::model::Job;
use std::collections::{BTreeMap, BTreeSet};

const MONTHS: &[&str] = &[
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const DAYS: &[&str] = &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const WEEKDAYS: &[&str] = &["日", "月", "火", "水", "木", "金", "土"];

struct Field {
    values: BTreeSet<u32>,
    starts_with_wildcard: bool,
    single_value_step: bool,
}

impl Field {
    fn parse(s: &str, min: u32, max: u32, names: &[&str]) -> Option<Self> {
        let number = |s: &str| {
            s.parse::<u32>()
                .ok()
                .or_else(|| {
                    names
                        .iter()
                        .position(|name| name.eq_ignore_ascii_case(s))
                        .map(|i| i as u32 + min)
                })
                .filter(|n| (min..=max).contains(n))
        };
        let mut values = BTreeSet::new();
        let mut single_value_step = false;
        for part in s.split(',') {
            let (base, step) = match part.split_once('/') {
                Some((base, step)) => (base, Some(step.parse::<u32>().ok()?)),
                None => (part, None),
            };
            let (first, last) = if base == "*" {
                (min, max)
            } else if let Some((a, b)) = base.split_once('-') {
                (number(a)?, number(b)?)
            } else {
                let value = number(base)?;
                single_value_step |= step.is_some();
                (value, value)
            };
            let step = step.unwrap_or(1);
            if first > last || !(1..=max - min + 1).contains(&step) {
                return None;
            }
            values.extend((first..=last).step_by(step as usize));
        }
        Some(Self {
            values,
            starts_with_wildcard: s.starts_with('*'),
            single_value_step,
        })
    }
}

pub(super) struct Cron {
    minute: Field,
    hour: Field,
    day: Field,
    month: Field,
    weekday: Field,
}

impl Cron {
    pub(super) fn parse(expression: &str) -> Option<Self> {
        let [minute, hour, day, month, weekday]: [&str; 5] = expression
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .ok()?;
        let mut weekday = Field::parse(weekday, 0, 7, DAYS)?;
        if weekday.values.remove(&7) {
            weekday.values.insert(0);
        }
        Some(Self {
            minute: Field::parse(minute, 0, 59, &[])?,
            hour: Field::parse(hour, 0, 23, &[])?,
            day: Field::parse(day, 1, 31, &[])?,
            month: Field::parse(month, 1, 12, MONTHS)?,
            weekday,
        })
    }

    fn description(&self, timezone: &str) -> String {
        let zone = match timezone {
            "UTC" | "Etc/UTC" => "協定世界時（UTC）".into(),
            "Asia/Tokyo" => "日本時間".into(),
            _ => format!("{timezone} の現地時刻"),
        };
        if [
            &self.minute,
            &self.hour,
            &self.day,
            &self.month,
            &self.weekday,
        ]
        .iter()
        .any(|field| field.single_value_step)
        {
            return format!("{zone}で定期実行（起動時刻は実行環境の設定を確認）");
        }

        let calendar = self.calendar();
        let utc = matches!(timezone, "UTC" | "Etc/UTC");
        let mut result = format!("{zone}で{}", self.times(&calendar, 0));
        if utc && calendar == "毎日" {
            result.push_str(&format!("\n日本時間では{}", self.times(&calendar, 9)));
        }
        result
    }

    fn calendar(&self) -> String {
        let days = &self.day.values;
        let weekdays = &self.weekday.values;
        let day_list = ranges(days, |n| format!("{n}日"));
        let weekday_list = ranges(weekdays, |n| format!("{}曜", WEEKDAYS[n as usize]));
        let either = !self.day.starts_with_wildcard && !self.weekday.starts_with_wildcard;
        // Vixie cron と同じく、両方の欄が * で始まらない場合はどちらかが一致すればよい。
        let dates = match (days.len() == 31, weekdays.len() == 7, either) {
            (true, true, _) | (true, _, true) | (_, true, true) => "毎日".into(),
            (_, true, false) => format!("毎月{day_list}"),
            (true, _, false) => format!("毎週{weekday_list}"),
            (false, false, true) => format!("毎月{day_list}または毎週{weekday_list}"),
            (false, false, false) => format!("毎月{day_list}のうち{weekday_list}"),
        };
        if self.month.values.len() == 12 {
            dates
        } else {
            let months = ranges(&self.month.values, |n| format!("{n}月"));
            format!("{months}の{dates}")
        }
    }

    fn times(&self, calendar: &str, offset: u32) -> String {
        let hours: BTreeSet<_> = self.hour.values.iter().map(|h| (h + offset) % 24).collect();
        let minutes = &self.minute.values;
        let times: Vec<_> = hours
            .iter()
            .flat_map(|h| minutes.iter().map(move |m| h * 60 + m))
            .collect();
        let clock = |n| format!("{:02}:{:02}", n / 60, n % 60);
        let separator = if calendar == "毎日" { "" } else { "、" };
        let description = match times.as_slice() {
            [time] => clock(*time),
            _ if times.len() == 1440 => "毎分".into(),
            _ if hours.len() == 24 => {
                format!("毎時{}", ranges(minutes, |m| format!("{m:02}分")))
            }
            [first, second, .., last]
                if times
                    .windows(2)
                    .all(|pair| pair[1] - pair[0] == second - first) =>
            {
                let step = second - first;
                let interval = if step % 60 == 0 {
                    format!("{}時間", step / 60)
                } else if step < 60 {
                    format!("{step}分")
                } else {
                    format!("{}時間{}分", step / 60, step % 60)
                };
                format!("{}から{}まで、{interval}ごと", clock(*first), clock(*last))
            }
            _ if times.len() <= 6 => times
                .iter()
                .map(|n| clock(*n))
                .collect::<Vec<_>>()
                .join("・"),
            _ => format!(
                "{}の{}",
                ranges(&hours, |h| format!("{h:02}時")),
                ranges(minutes, |m| format!("{m:02}分")),
            ),
        };
        format!("{calendar}{separator}{description}")
    }
}

fn ranges(values: &BTreeSet<u32>, label: impl Fn(u32) -> String) -> String {
    let mut parts = Vec::new();
    let mut values = values.iter().copied().peekable();
    while let Some(first) = values.next() {
        let mut last = first;
        while values.next_if_eq(&(last + 1)).is_some() {
            last += 1;
        }
        if first == last {
            parts.push(label(first));
        } else {
            parts.push(format!("{}〜{}", label(first), label(last)));
        }
    }
    parts.join("・")
}

pub(super) fn kind(job: &Job) -> &'static str {
    match job.data["trigger"]["type"].as_str() {
        Some("cron") => "定期実行",
        Some("manual") => "手動",
        Some("queue") => "キュー",
        Some("event") => "イベント",
        Some("after") => "先行ジョブ完了",
        _ => "未記載",
    }
}

pub(super) fn condition(job: &Job, names: &BTreeMap<String, String>) -> String {
    let trigger = &job.data["trigger"];
    let source = trigger["source"].as_str().unwrap_or_default();
    match trigger["type"].as_str() {
        Some("cron") => trigger["expression"]
            .as_str()
            .and_then(Cron::parse)
            .map(|cron| cron.description(trigger["timezone"].as_str().unwrap_or_default()))
            .unwrap_or_else(|| "起動時刻は定義を確認".into()),
        Some("manual") => "手動で起動".into(),
        Some("queue") => format!("キュー「{source}」にメッセージが届くと起動"),
        Some("event") => format!("イベント「{source}」が発生すると起動"),
        Some("after") => format!("「{}」の完了後に起動", job_name(job, names, source)),
        _ => "未記載".into(),
    }
}

pub(super) fn job_name<'a>(
    job: &Job,
    names: &'a BTreeMap<String, String>,
    reference: &str,
) -> &'a str {
    let key = if reference.contains('#') {
        reference.to_string()
    } else {
        format!("{}#{reference}", job.path)
    };
    names.get(&key).map_or("名称未記載のジョブ", String::as_str)
}

#[cfg(test)]
mod tests {
    use super::Cron;

    fn description(expression: &str, timezone: &str) -> String {
        Cron::parse(expression).unwrap().description(timezone)
    }

    #[test]
    fn shows_utc_and_japan_time() {
        assert_eq!(
            description("15 */2 * * *", "UTC"),
            "協定世界時（UTC）で毎日00:15から22:15まで、2時間ごと\n日本時間では毎日01:15から23:15まで、2時間ごと"
        );
        assert_eq!(
            description("30 16-18 * * *", "UTC"),
            "協定世界時（UTC）で毎日16:30から18:30まで、1時間ごと\n日本時間では毎日01:30から03:30まで、1時間ごと"
        );
    }

    #[test]
    fn describes_calendar_constraints() {
        assert_eq!(
            description("0 9 * JAN,JUL MON-FRI", "Asia/Tokyo"),
            "日本時間で1月・7月の毎週月曜〜金曜、09:00"
        );
        assert_eq!(
            description("0 9 1,15 * 7", "UTC"),
            "協定世界時（UTC）で毎月1日・15日または毎週日曜、09:00"
        );
        assert_eq!(
            description("0 9 */2 * MON", "Asia/Tokyo"),
            "日本時間で毎月1日・3日・5日・7日・9日・11日・13日・15日・17日・19日・21日・23日・25日・27日・29日・31日のうち月曜、09:00"
        );
    }

    #[test]
    fn preserves_validation_without_guessing_single_value_steps() {
        assert!(Cron::parse("0 */0 * * *").is_none());
        assert!(Cron::parse("0 0 * * FRI-MON").is_none());
        assert_eq!(
            description("5/15 * * * *", "UTC"),
            "協定世界時（UTC）で定期実行（起動時刻は実行環境の設定を確認）"
        );
    }
}
