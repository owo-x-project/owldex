//! イベント契約を同じデータ型に読み込む

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub emitter: String,
    pub listeners: String,
    pub trigger: String,
    pub category: String,
    pub detail: Value,
}

fn string(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn required(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{key} は空でない文字列にする"))
}

fn resolve<'a>(root: &'a Value, mut v: &'a Value) -> Result<&'a Value, String> {
    let mut seen = BTreeSet::new();
    while let Some(reference) = v.get("$ref") {
        let path = reference
            .as_str()
            .and_then(|s| s.strip_prefix('#'))
            .ok_or("外部参照には対応していない")?;
        if !seen.insert(path) {
            return Err(format!("参照が循環している: {path}"));
        }
        v = root
            .pointer(path)
            .ok_or_else(|| format!("参照先がない: {path}"))?;
    }
    Ok(v)
}

fn check_refs(root: &Value, v: &Value) -> Result<(), String> {
    if let Some(reference) = v.get("$ref") {
        let path = reference
            .as_str()
            .and_then(|s| s.strip_prefix('#'))
            .ok_or("外部参照には対応していない")?;
        if root.pointer(path).is_none() {
            return Err(format!("参照先がない: {path}"));
        }
    }
    match v {
        Value::Object(map) => {
            for child in map.values() {
                check_refs(root, child)?;
            }
        }
        Value::Array(list) => {
            for child in list {
                check_refs(root, child)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn parse(text: &str) -> Result<Vec<Event>, String> {
    parse_as(text, None)
}

pub fn parse_as(text: &str, expected_asyncapi: Option<bool>) -> Result<Vec<Event>, String> {
    let yaml: serde_yaml::Value = serde_yaml::from_str(text).map_err(|e| e.to_string())?;
    let root = serde_json::to_value(yaml).map_err(|e| e.to_string())?;
    let is_asyncapi = root.get("asyncapi").is_some();
    if expected_asyncapi.is_some_and(|expected| expected != is_asyncapi) {
        return Err("ファイルの種類と定義が一致しない".into());
    }
    check_refs(&root, &root)?;
    if is_asyncapi {
        messaging(&root)
    } else {
        internal(&root)
    }
}

// owldex-impl: plugins.events.internal
fn internal(root: &Value) -> Result<Vec<Event>, String> {
    if root.as_object().is_none_or(|m| {
        m.keys()
            .any(|k| !matches!(k.as_str(), "version" | "events"))
    }) {
        return Err("内部イベントのルートには version と events を書く".into());
    }
    if root["version"].as_u64() != Some(1) {
        return Err("内部イベントの version は 1 にする".into());
    }
    let events = root["events"].as_array().ok_or("events は配列にする")?;
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for v in events {
        let name = required(v, "name")?;
        let emitter = required(v, "emitter")?;
        if !seen.insert((emitter.clone(), name.clone())) {
            return Err(format!("イベントが重複している: {emitter}/{name}"));
        }
        let summary = required(v, "summary")?;
        let trigger = required(v, "trigger")?;
        let delivery = required(v, "delivery")?;
        if !matches!(
            delivery.as_str(),
            "synchronous" | "asynchronous" | "unknown"
        ) {
            return Err(format!("不明な delivery: {delivery}"));
        }
        let listeners = v["listeners"]
            .as_array()
            .ok_or("listeners は配列にする")?
            .iter()
            .map(|s| {
                s.as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("listeners の要素は文字列にする")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if listeners.iter().collect::<BTreeSet<_>>().len() != listeners.len() {
            return Err("listeners の受信先が重複している".into());
        }
        if listeners.is_empty() && string(v, "description").trim().is_empty() {
            return Err("受信者が不特定の場合は description に契約を書く".into());
        }
        if !v["payload"].is_object() && !v["payload"].is_boolean() {
            return Err("payload は JSON Schema にする".into());
        }
        for key in ["cancelable", "bubbles"] {
            if v.get(key).is_some_and(|x| !x.is_boolean()) {
                return Err(format!("{key} は真偽値にする"));
            }
        }
        for key in ["ordering", "description"] {
            if v.get(key).is_some_and(|x| !x.is_string()) {
                return Err(format!("{key} は文字列にする"));
            }
        }
        if v.as_object().is_some_and(|m| {
            m.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "name"
                        | "summary"
                        | "emitter"
                        | "listeners"
                        | "trigger"
                        | "payload"
                        | "delivery"
                        | "cancelable"
                        | "bubbles"
                        | "ordering"
                        | "description"
                )
            })
        }) {
            return Err(format!("未対応のイベント項目: {name}"));
        }
        out.push(Event {
            id: serde_json::json!([emitter, name]).to_string(),
            name,
            summary,
            emitter,
            listeners: listeners.join(", "),
            trigger,
            category: "internal".into(),
            detail: v.clone(),
        });
    }
    Ok(out)
}

/// 表示するイベントに関係する参照だけを集める。
fn dependencies(root: &Value, v: &Value, out: &mut BTreeMap<String, Value>) {
    if let Some(reference) = v["$ref"].as_str()
        && let Some(path) = reference.strip_prefix('#')
        && let Some(target) = root.pointer(path)
        && !out.contains_key(reference)
    {
        out.insert(reference.to_string(), target.clone());
        dependencies(root, target, out);
    }
    match v {
        Value::Object(map) => {
            for child in map.values() {
                dependencies(root, child, out);
            }
        }
        Value::Array(list) => {
            for child in list {
                dependencies(root, child, out);
            }
        }
        _ => {}
    }
}

fn pointer_token(s: &str) -> String {
    s.replace('~', "~0").replace('/', "~1")
}

fn without(value: &Value, keys: &[&str]) -> Value {
    let mut copy = value.clone();
    if let Some(map) = copy.as_object_mut() {
        for key in keys {
            map.remove(*key);
        }
    }
    copy
}

// owldex-impl: plugins.events.messaging
fn messaging(root: &Value) -> Result<Vec<Event>, String> {
    if !matches!(root["asyncapi"].as_str(), Some("3.0.0" | "3.1.0")) {
        return Err("対応する AsyncAPI は 3.0.0 と 3.1.0".into());
    }
    let application = required(&root["info"], "title")?;
    required(&root["info"], "version")?;
    let mut out = Vec::new();
    let Some(operations) = root.get("operations") else {
        if root["channels"].as_object().is_some_and(|c| !c.is_empty()) {
            return Err("チャネルだけの定義は未対応。送受信操作を確認する".into());
        }
        return Ok(out);
    };
    let operations = operations
        .as_object()
        .ok_or("operations はオブジェクトにする")?;
    let channels = root["channels"]
        .as_object()
        .ok_or("channels はオブジェクトにする")?;
    for (op_id, value) in operations {
        let op = resolve(root, value)?;
        if op.get("traits").is_some() || op.get("reply").is_some() {
            return Err(format!("{op_id}: 操作の traits と reply は未対応"));
        }
        let action = required(op, "action")?;
        if !matches!(action.as_str(), "send" | "receive") {
            return Err(format!("{op_id}: action は send または receive にする"));
        }
        let channel_ref = required(&op["channel"], "$ref")?;
        let (_, channel_value) = channels
            .iter()
            .find(|(id, _)| channel_ref == format!("#/channels/{}", pointer_token(id)))
            .ok_or_else(|| format!("{op_id}: channel はルートの channels を参照する"))?;
        let channel = resolve(root, channel_value)?;
        let channel_messages = channel["messages"]
            .as_object()
            .ok_or("channel.messages がない")?;
        let mut messages = BTreeMap::new();
        if let Some(selected) = op.get("messages") {
            for reference in selected.as_array().ok_or("messages は配列にする")? {
                let reference = required(reference, "$ref")?;
                let (key, msg) = channel_messages
                    .iter()
                    .find(|(key, _)| {
                        reference == format!("{channel_ref}/messages/{}", pointer_token(key))
                    })
                    .ok_or_else(|| format!("{op_id}: チャネルのメッセージを参照する"))?;
                if messages.insert(key, msg).is_some() {
                    return Err(format!("{op_id}: メッセージが重複している"));
                }
            }
        } else {
            messages.extend(channel_messages.iter());
        }
        for (key, msg) in messages {
            let message = resolve(root, msg)?;
            if !message.is_object() {
                return Err(format!("{op_id}: メッセージがオブジェクトでない"));
            }
            if message.get("traits").is_some() {
                return Err(format!("{op_id}/{key}: メッセージの traits は未対応"));
            }
            let name = message["name"]
                .as_str()
                .or_else(|| message["title"].as_str())
                .unwrap_or(key)
                .to_string();
            let (emitter, listeners) = if action == "send" {
                (application.clone(), String::new())
            } else {
                (String::new(), application.clone())
            };
            let summary = message["summary"]
                .as_str()
                .or_else(|| op["summary"].as_str())
                .unwrap_or_default()
                .to_string();
            let operation = without(op, &["messages", "channel"]);
            let channel = without(channel, &["messages"]);
            let mut refs = BTreeMap::new();
            for v in [&operation, &channel, message] {
                dependencies(root, v, &mut refs);
            }
            out.push(Event {
                id: serde_json::json!([op_id, key]).to_string(),
                name,
                summary,
                emitter,
                listeners,
                trigger: string(op, "description"),
                category: format!("AsyncAPI {action}"),
                detail: serde_json::json!({
                    "operation": operation,
                    "channel": channel,
                    "message": message,
                    "references": refs,
                }),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: plugins.events.messaging
    // owldex-test: plugins.events.internal
    // owldex-test: plugins.events.guide
    #[test]
    fn guide_examples_parse() {
        for guide in [crate::guide::MESSAGING, crate::guide::INTERNAL] {
            let example = guide.split("\x60\x60\x60yaml\n").nth(1).unwrap();
            let text = example.split("\x60\x60\x60").next().unwrap();
            assert_eq!(parse(text).unwrap().len(), 1);
        }
    }

    #[test]
    fn rejects_invalid_contracts() {
        assert!(parse("asyncapi: 2.6.0").is_err());
        assert!(parse_as("version: 1\nevents: []", Some(true)).is_err());
        assert!(parse("version: 1\nevents: [{}]").is_err());
        assert!(parse("version: 1\nversion: 1\nevents: []").is_err());
        assert!(parse("version: 1\nevents: []\nref: {$ref: '#/missing'}").is_err());
    }
}
