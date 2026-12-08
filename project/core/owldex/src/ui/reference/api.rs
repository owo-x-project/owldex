//! OpenAPI の操作からリクエストとレスポンスを並べる。

use maud::{Markup, html};
use serde_json::Value;

use super::{badge, code, display, object, pretty, text};

const LOCATIONS: [(&str, &str); 4] = [
    ("path", "パスパラメータ"),
    ("query", "クエリパラメータ"),
    ("header", "リクエストヘッダー"),
    ("cookie", "Cookie の読み取り"),
];

pub(super) fn contract(method: &str, path: &str, definition: &Value) -> Markup {
    let parameters = definition["parameters"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let body = &definition["requestBody"];
    let responses =
        || object(&definition["responses"]).filter(|(status, _)| !status.starts_with("x-"));
    let success_first = responses()
        .find(|(status, _)| status.starts_with('2'))
        .or_else(|| responses().next())
        .map(|(status, _)| status);
    html! {
        div .reference-columns {
            div .reference-description {
                @if let Some(description) = definition["description"].as_str() {
                    p .reference-description-text { (description) }
                }
                @if let Some(id) = definition["operationId"].as_str() {
                    p .reference-operation-id { "操作 ID " code { (id) } }
                }
                @for (place, title) in LOCATIONS {
                    @let fields = || parameters.iter().filter(|field| field["in"] == place);
                    @if fields().next().is_some() {
                        section .reference-section {
                            h4 { (title) }
                            dl .reference-fields {
                                @for field in fields() {
                                    (parameter(text(&field["name"]), field))
                                }
                            }
                        }
                    }
                }
                (security(&definition["security"], &definition["securitySchemes"]))
                @if body.is_object() {
                    section .reference-section {
                        h4 { "リクエストボディ" @if body["required"] == true { (badge("必須", "flag")) } }
                        @if let Some(description) = body["description"].as_str() {
                            p .reference-description-text { (description) }
                        }
                        (content_fields(&body["content"]))
                    }
                }
                @if responses().next().is_some() {
                    section .reference-section {
                        h4 { "レスポンス" }
                        @for (status, response) in responses() {
                            (response_fields(status, response))
                        }
                    }
                }
                details .reference-more {
                    summary { "操作定義の詳細" }
                    (code("OpenAPI · JSON", "json", &pretty(definition)))
                }
            }
            aside .reference-examples aria-label="リクエストとレスポンスのコード" {
                (code("リクエスト形式 · HTTP", "http", &request(method, path, parameters, &body["content"])))
                @for (media, value) in object(&body["content"]) {
                    @for (name, value) in examples(value) {
                        (code(&example_label("リクエストボディ例", media, name), language(media), &example_text(media, value)))
                    }
                    @if examples(value).is_empty() && let Some(schema) = value.get("schema") {
                        details .reference-more {
                            summary { "リクエストのスキーマ · " (media) }
                            (code("JSON Schema", "json", &pretty(schema)))
                        }
                    }
                }
                @for (status, response) in responses() {
                    details .reference-response-code open[Some(status) == success_first] {
                        summary { (status_badge(status)) " レスポンス" }
                        (response_code(status, response))
                    }
                }
            }
        }
    }
}

fn parameter(name: &str, field: &Value) -> Markup {
    let schema = &field["schema"];
    html! {
        div {
            dt {
                code { (name) }
                (type_label(schema))
                (badge(if field["required"] == true { "必須" } else { "任意" }, "flag"))
                @if field["deprecated"] == true { (badge("非推奨", "flag")) }
            }
            @if let Some(description) = field["description"].as_str().or_else(|| schema["description"].as_str()) {
                dd .reference-description-text { (description) }
            }
            @if let Some(example) = field.get("example").or_else(|| schema.get("example")) {
                dd { "例 " code { (display(example)) } }
            }
            @if let Some(default) = schema.get("default") {
                dd { "既定値 " code { (display(default)) } }
            }
            @for (name, example) in object(&field["examples"]) {
                @if let Some(value) = example.get("value") {
                    dd { "例 " (name) " " code { (display(value)) } }
                }
            }
            @for (key, label) in [("style", "形式"), ("explode", "展開")] {
                @if let Some(value) = field.get(key) {
                    dd { (label) " " code { (display(value)) } }
                }
            }
            @if let Some(values) = schema["enum"].as_array() {
                dd .reference-enum { "選択肢 " @for value in values { code { (display(value)) } " " } }
            }
            @if field["content"].is_object() {
                dd { (content_fields(&field["content"])) }
            }
        }
    }
}

fn schema_type(schema: &Value) -> String {
    if let Some(kind) = schema.get("type") {
        if let Some(types) = kind.as_array() {
            return types
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" | ");
        }
        if kind == "array"
            && let Some(items) = schema.get("items")
        {
            let item_type = text(&items["type"]);
            if !item_type.is_empty() {
                return format!("{item_type}[]");
            }
        }
        return display(kind);
    }
    if let Some(reference) = schema["$ref"].as_str() {
        return reference.rsplit('/').next().unwrap_or(reference).into();
    }
    if schema["properties"].is_object() {
        return "object".into();
    }
    ["oneOf", "anyOf", "allOf"]
        .into_iter()
        .find(|key| schema.get(key).is_some())
        .unwrap_or_default()
        .into()
}

fn type_label(schema: &Value) -> Markup {
    let kind = schema_type(schema);
    html! {
        @if !kind.is_empty() {
            span .reference-type {
                (kind)
                @if let Some(format) = schema["format"].as_str() { " · " (format) }
                @if schema["nullable"] == true { " | null" }
            }
        }
    }
}

pub(super) fn schema_fields(schema: &Value) -> Markup {
    let properties = &schema["properties"];
    let required = schema["required"].as_array();
    let kind = schema_type(schema);
    html! {
        @if properties.as_object().is_some_and(|fields| !fields.is_empty()) {
            dl .reference-fields {
                @for (name, property) in object(properties) {
                    div {
                        dt {
                            code { (name) }
                            (type_label(property))
                            @if required.is_some_and(|items| items.iter().any(|item| item == name)) {
                                (badge("必須", "flag"))
                            }
                        }
                        @if let Some(description) = property["description"].as_str() {
                            dd .reference-description-text { (description) }
                        }
                    }
                }
            }
        } @else if !kind.is_empty() {
            p { (type_label(schema)) }
        }
    }
}

fn content_fields(content: &Value) -> Markup {
    html! {
        @for (media, value) in object(content) {
            div .reference-media {
                p { code { (media) } }
                @if let Some(schema) = value.get("schema") { (schema_fields(schema)) }
            }
        }
    }
}

fn security(requirements: &Value, schemes: &Value) -> Markup {
    let Some(alternatives) = requirements.as_array() else {
        return html! {};
    };
    html! {
        section .reference-section {
            h4 { "認証" }
            @if alternatives.is_empty() {
                p { "認証不要" }
            } @else if alternatives.len() > 1 {
                p { "以下のいずれかの方法で認証する。" }
            }
            @for (i, alternative) in alternatives.iter().enumerate() {
                @if alternatives.len() > 1 { p .reference-subheading { "認証方法 " (i + 1) } }
                @if alternative.as_object().is_some_and(|object| object.is_empty()) {
                    p { "認証なしで利用可" }
                } @else {
                    @if object(alternative).count() > 1 {
                        p { "この方法では次の認証をすべて使う。" }
                    }
                    dl .reference-fields {
                        @for (name, scopes) in object(alternative) {
                            @let scheme = &schemes[name];
                            div {
                                dt { code { (name) } span .reference-type { (text(&scheme["type"])) } }
                                @if scheme["type"] == "apiKey" {
                                    dd {
                                        @match text(&scheme["in"]) {
                                            "cookie" => "Cookie の読み取り",
                                            "header" => "リクエストヘッダー",
                                            "query" => "クエリパラメータ",
                                            place => (place),
                                        }
                                        " " code { (text(&scheme["name"])) }
                                    }
                                } @else if scheme["type"] == "http" {
                                    dd { code { "Authorization" } " · " (text(&scheme["scheme"])) }
                                }
                                @if let Some(scopes) = scopes.as_array().filter(|values| !values.is_empty()) {
                                    dd { "スコープ " @for scope in scopes { code { (text(scope)) } " " } }
                                }
                                @if let Some(description) = scheme["description"].as_str() {
                                    dd .reference-description-text { (description) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn status_badge(status: &str) -> Markup {
    badge(status, "status")
}

fn response_fields(status: &str, response: &Value) -> Markup {
    let headers = &response["headers"];
    let cookie = |name: &str| name.eq_ignore_ascii_case("set-cookie");
    html! {
        section .reference-status {
            h5 { (status_badge(status)) " " (text(&response["description"])) }
            @if object(headers).any(|(name, _)| !cookie(name)) {
                p .reference-subheading { "レスポンスヘッダー" }
                dl .reference-fields {
                    @for (name, header) in object(headers).filter(|(name, _)| !cookie(name)) {
                        (parameter(name, header))
                    }
                }
            }
            @if object(headers).any(|(name, _)| cookie(name)) {
                p .reference-subheading { "Cookie の設定" }
                dl .reference-fields {
                    @for (name, header) in object(headers).filter(|(name, _)| cookie(name)) {
                        (parameter(name, header))
                    }
                }
            }
            (content_fields(&response["content"]))
        }
    }
}

fn request(method: &str, path: &str, parameters: &[Value], content: &Value) -> String {
    let pairs = |place| {
        parameters
            .iter()
            .filter(move |field| field["in"] == place)
            .map(|field| {
                let name = text(&field["name"]);
                format!("{name}={{{name}}}")
            })
            .collect::<Vec<_>>()
    };
    let query = pairs("query");
    let path = if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", query.join("&"))
    };
    let mut lines = vec![format!("{method} {path} HTTP/1.1")];
    for header in parameters.iter().filter(|field| field["in"] == "header") {
        let name = text(&header["name"]);
        lines.push(format!("{name}: {{{name}}}"));
    }
    let cookies = pairs("cookie");
    if !cookies.is_empty() {
        lines.push(format!("Cookie: {}", cookies.join("; ")));
    }
    let mut media = object(content);
    if let Some((first, _)) = media.next() {
        let content_type = if media.next().is_some() {
            "{media-type}"
        } else {
            first
        };
        lines.push(format!("Content-Type: {content_type}"));
    }
    lines.join("\n")
}

fn response_head(status: &str, response: &Value, media: Option<&str>) -> String {
    let first_line = status
        .parse::<u16>()
        .ok()
        .and_then(|code| axum::http::StatusCode::from_u16(code).ok())
        .and_then(|code| {
            code.canonical_reason()
                .map(|reason| format!("HTTP/1.1 {status} {reason}"))
        })
        .unwrap_or_else(|| format!("HTTP/1.1 {status}"));
    let mut lines = vec![first_line];
    for (header, value) in object(&response["headers"]) {
        if header.eq_ignore_ascii_case("content-type") && media.is_some() {
            continue;
        }
        let example = value
            .get("example")
            .or_else(|| value.pointer("/schema/example"))
            .or_else(|| object(&value["examples"]).find_map(|(_, example)| example.get("value")));
        let shown = example
            .map(display)
            .unwrap_or_else(|| format!("{{{header}}}"));
        lines.push(format!("{header}: {shown}"));
    }
    if let Some(media) = media {
        lines.push(format!("Content-Type: {media}"));
    }
    lines.join("\n")
}

fn response_code(status: &str, response: &Value) -> Markup {
    let content = &response["content"];
    html! {
        @if object(content).next().is_none() {
            (code("レスポンス形式 · HTTP", "http", &response_head(status, response, None)))
        }
        @for (media, value) in object(content) {
            @let head = response_head(status, response, Some(media));
            @let samples = examples(value);
            @let has_examples = !samples.is_empty();
            @if !has_examples {
                (code(&format!("レスポンス形式 · {media}"), "http", &head))
            }
            @for (name, value) in samples {
                (code(&example_label("レスポンス例", media, name), "http", &format!("{head}\n\n{}", example_text(media, value))))
            }
            @if let Some(schema) = value.get("schema") {
                details .reference-more open[!has_examples] {
                    summary { "レスポンスのスキーマ · " (media) }
                    (code("JSON Schema", "json", &pretty(schema)))
                }
            }
        }
    }
}

fn example_label(label: &str, media: &str, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{label} · {media} · {name}"),
        None => format!("{label} · {media}"),
    }
}

fn examples(media: &Value) -> Vec<(Option<&str>, &Value)> {
    if let Some(value) = media.get("example") {
        return vec![(None, value)];
    }
    if media["examples"].is_object() {
        return object(&media["examples"])
            .filter_map(|(name, example)| example.get("value").map(|value| (Some(name), value)))
            .collect();
    }
    let schema = &media["schema"];
    if let Some(value) = schema.get("example") {
        return vec![(None, value)];
    }
    schema["examples"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|value| (None, value))
        .collect()
}

fn language(media: &str) -> &'static str {
    let mime = media.split(';').next().unwrap_or(media).trim();
    if mime.ends_with("/json") || mime.ends_with("+json") {
        "json"
    } else {
        "plaintext"
    }
}

fn example_text(media: &str, value: &Value) -> String {
    if language(media) == "json" || !value.is_string() {
        pretty(value)
    } else {
        display(value)
    }
}
