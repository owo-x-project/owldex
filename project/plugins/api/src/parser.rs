//! OpenAPI 定義の解析と操作の識別

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const METHODS: &[&str] = &[
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Operation {
    pub method: String,
    pub path: String,
    pub id: String,
    pub summary: String,
    pub tags: String,
    pub detail: Value,
}

#[derive(Clone, Debug)]
pub struct Definition {
    pub title: String,
    pub operations: Vec<Operation>,
}

pub fn parse_value(source: &str) -> Result<Value, String> {
    // YAML パーサーを JSON にも使い、重複したキーを黙って上書きしない
    let value: serde_yaml::Value = serde_yaml::from_str(source).map_err(|e| e.to_string())?;
    serde_json::to_value(value).map_err(|e| e.to_string())
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// 同一文書内の参照を展開する。再帰スキーマは参照のまま残す
fn expand(
    value: &Value,
    root: &Value,
    stack: &mut BTreeSet<String>,
    depth: usize,
) -> Result<Value, String> {
    if depth > 64 {
        return Err("参照またはスキーマの入れ子が深すぎる".into());
    }
    if let Some(reference) = value.get("$ref").and_then(Value::as_str) {
        if let Some(pointer) = reference.strip_prefix('#') {
            let target = root
                .pointer(pointer)
                .ok_or_else(|| format!("参照先がない: {reference}"))?;
            if !stack.insert(reference.into()) {
                return Ok(value.clone());
            }
            let expanded = expand(target, root, stack, depth + 1)?;
            stack.remove(reference);
            // 3.1 のスキーマには $ref と並ぶキーワードもあるため、上書きしない
            if value.as_object().is_some_and(|v| v.len() > 1) {
                let mut result = value.clone();
                result["$ref"] = Value::String(reference.into());
                return Ok(result);
            }
            return Ok(expanded);
        }
        return Err(format!("文書外の $ref は未対応: {reference}"));
    }
    match value {
        Value::Array(values) => values
            .iter()
            .map(|v| expand(v, root, stack, depth + 1))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(values) => values
            .iter()
            .map(|(k, v)| Ok((k.clone(), expand(v, root, stack, depth + 1)?)))
            .collect::<Result<serde_json::Map<_, _>, String>>()
            .map(Value::Object),
        _ => Ok(value.clone()),
    }
}

// owldex-impl: plugins.api.contract
pub fn parse(root: &Value) -> Result<Definition, String> {
    let version = string(root, "openapi");
    let parts: Vec<_> = version.split('.').collect();
    if parts.len() != 3
        || parts[0] != "3"
        || !matches!(parts[1], "0" | "1")
        || parts[2].parse::<u32>().is_err()
    {
        return Err(format!("対応していない OpenAPI の版: {version}"));
    }
    let info = root.get("info").ok_or("info がない")?;
    let title = string(info, "title");
    if title.is_empty() || string(info, "version").is_empty() {
        return Err("info.title と info.version が必要".into());
    }
    if root.get("webhooks").is_some() {
        return Err("webhooks は未対応".into());
    }
    // 未使用の components も参照先を検査する
    if let Some(components) = root.get("components") {
        expand(components, root, &mut BTreeSet::new(), 0)?;
    }
    let mut operations = Vec::new();
    let mut ids = BTreeSet::new();
    let empty = serde_json::Map::new();
    let paths = match root.get("paths") {
        Some(paths) => paths.as_object().ok_or("paths はオブジェクトで書く")?,
        None if parts[1] == "1" && root.get("components").is_some() => &empty,
        None => return Err("paths がない".into()),
    };
    for (path, item) in paths {
        if path.starts_with("x-") {
            continue;
        }
        if !path.starts_with('/') {
            return Err(format!("API パスが / で始まっていない: {path}"));
        }
        let item = expand(item, root, &mut BTreeSet::new(), 0)?;
        let fields = item.as_object().ok_or("Path Item はオブジェクトで書く")?;
        for (method, operation) in fields {
            if !METHODS.contains(&method.as_str()) {
                if matches!(
                    method.as_str(),
                    "summary" | "description" | "servers" | "parameters"
                ) || method.starts_with("x-")
                {
                    continue;
                }
                return Err(format!("未対応の Path Item の項目: {method}"));
            }
            if !operation.is_object() {
                return Err(format!("{method} {path}: 操作はオブジェクトで書く"));
            }
            if operation.get("callbacks").is_some() {
                return Err(format!("{method} {path}: callbacks は未対応"));
            }
            let id = string(operation, "operationId");
            if !id.is_empty() && !ids.insert(id.to_string()) {
                return Err(format!("operationId が重複している: {id}"));
            }
            let responses = operation
                .get("responses")
                .and_then(Value::as_object)
                .filter(|r| !r.is_empty())
                .ok_or_else(|| format!("{method} {path}: responses がない"))?;
            for (status, response) in responses {
                if !status.starts_with("x-") && string(response, "description").is_empty() {
                    return Err(format!("{method} {path}: {status} の description がない"));
                }
            }
            let mut detail = operation.clone();
            let mut parameters = BTreeMap::new();
            for list in [item.get("parameters"), operation.get("parameters")]
                .into_iter()
                .flatten()
            {
                let list = list.as_array().ok_or("parameters は配列で書く")?;
                let mut seen = BTreeSet::new();
                for p in list {
                    let key = (string(p, "in"), string(p, "name"));
                    if key.0.is_empty() || key.1.is_empty() || !seen.insert(key) {
                        return Err(format!("{method} {path}: パラメータが不正または重複"));
                    }
                    if key.0 == "path" && p.get("required") != Some(&Value::Bool(true)) {
                        return Err(format!("{method} {path}: path パラメータは必須"));
                    }
                    parameters.insert(key, p.clone());
                }
            }
            for (name, _) in path.split('{').skip(1).filter_map(|s| s.split_once('}')) {
                if !parameters.contains_key(&("path", name)) {
                    return Err(format!("{method} {path}: path パラメータ {name} がない"));
                }
            }
            if !parameters.is_empty() {
                detail["parameters"] = Value::Array(parameters.into_values().collect());
            }
            if detail.get("security").is_none()
                && let Some(security) = root.get("security")
            {
                detail["security"] = security.clone();
            }
            if let Some(schemes) = root.pointer("/components/securitySchemes") {
                detail["securitySchemes"] = schemes.clone();
            }
            operations.push(Operation {
                method: method.to_uppercase(),
                path: path.clone(),
                id: id.to_string(),
                summary: string(operation, "summary").into(),
                tags: operation
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|tags| {
                        tags.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default(),
                detail,
            });
        }
    }
    Ok(Definition {
        title: title.into(),
        operations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: plugins.api.contract
    #[test]
    fn guide_example_and_validation() {
        let guide = include_str!("writing.txt");
        let yaml = guide
            .split("~~~yaml")
            .nth(1)
            .or_else(|| guide.split(concat!("\x60\x60\x60", "yaml")).nth(1))
            .unwrap();
        let source = yaml.split("\x60\x60\x60").next().unwrap().trim();
        let definition = parse(&parse_value(source).unwrap()).unwrap();
        assert_eq!(definition.operations[0].id, "getPayment");
        assert!(parse(&serde_json::json!({"openapi":"2.0"})).is_err());
        assert!(parse_value("a: 1\na: 2").is_err());
    }

    #[test]
    fn recursive_schema_is_finite() {
        let root = serde_json::json!({
            "openapi":"3.1.0","info":{"title":"Tree","version":"1"},
            "paths":{"/tree":{"get":{"responses":{"200":{"description":"ok",
                "content":{"application/json":{"schema":{"$ref":"#/components/schemas/Tree"}}}}}}}},
            "components":{"schemas":{"Tree":{"type":"object","properties":{"next":{"$ref":"#/components/schemas/Tree"}}}}}
        });
        assert_eq!(parse(&root).unwrap().operations.len(), 1);
    }
}
