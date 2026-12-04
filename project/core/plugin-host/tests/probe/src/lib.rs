//! host が渡すものを、1 行ずつ検査の結果の説明に書いて返す。

mod bindings {
    wit_bindgen::generate!({
        world: "owldex:probe/probe",
        path: ["../../../../plugins/wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{check, command, exporter, manifest, render};
use bindings::owldex::plugin::{host, types};

struct Probe;

impl manifest::Guest for Probe {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "probe".to_string(),
            version: "0.0.1".to_string(),
            directory: Some("probe".to_string()),
            attached_forms: vec![manifest::AttachedForm {
                kind: "flow".to_string(),
                extension: "d2".to_string(),
            }],
            attributes: vec!["probe-attr".to_string()],
            check_scope: manifest::CheckScope::SPEC_DOCUMENTS
                | manifest::CheckScope::ATTACHED_FILES
                | manifest::CheckScope::OWN_DIRECTORY
                | manifest::CheckScope::TEST_CODE,
            rules: vec![],
            block_macros: vec!["api-index".to_string()],
            export_formats: vec![
                manifest::ExportFormat {
                    name: "list".to_string(),
                    description: "文書のパスの一覧".to_string(),
                },
                manifest::ExportFormat {
                    name: "count".to_string(),
                    description: "文書の数".to_string(),
                },
            ],
            commands: vec![manifest::Command {
                name: "echo".to_string(),
                description: "引数の JSON と文書の数を返す".to_string(),
                input_schema: r#"{"type":"object","properties":{"say":{"type":"string"}}}"#
                    .to_string(),
            }],
            ui: manifest::Ui {
                beside_document: true,
                pages: vec![manifest::Page {
                    name: "overview".to_string(),
                    title: "概要".to_string(),
                }],
                attached_file_view: true,
                custom_elements: vec!["probe-view".to_string()],
            },
            instructions: Some(manifest::Instructions {
                summary: "probe の要約".to_string(),
                guides: vec![manifest::Guide {
                    when: "probe を試すとき".to_string(),
                    name: "usage".to_string(),
                    content: "probe の書き方".to_string(),
                }],
            }),
        }
    }

    fn assets() -> Vec<manifest::Asset> {
        vec![manifest::Asset {
            path: "view.js".to_string(),
            data: b"customElements.define('probe-view', class extends HTMLElement {});".to_vec(),
        }]
    }
}

fn span(s: types::Span) -> String {
    format!(
        "{}:{}-{}:{}",
        s.start.line, s.start.column, s.end.line, s.end.column
    )
}

fn runs(runs: &[host::InlineRun]) -> String {
    let mut out = String::new();
    for r in runs {
        let mut text = r.text.clone();
        let s = r.style;
        if s.contains(host::InlineStyle::STRONG) {
            text = format!("*{text}*");
        }
        if s.contains(host::InlineStyle::EMPHASIS) {
            text = format!("_{text}_");
        }
        if s.contains(host::InlineStyle::CODE) {
            text = format!("`{text}`");
        }
        match &r.link {
            Some(host::Link::Url(u)) => text = format!("[{text}]({u})"),
            Some(host::Link::Xref((p, a))) => {
                text = format!("[{text}](xref:{p}#{})", a.clone().unwrap_or_default())
            }
            None => {}
        }
        out.push_str(&text);
    }
    out
}

fn walk(block: &host::Block, depth: usize, out: &mut Vec<String>) {
    let mut line = format!(
        "{}{:?} {}",
        "  ".repeat(depth),
        block.kind(),
        span(block.span())
    );
    if let Some(id) = block.id() {
        line.push_str(&format!(" id={id}"));
    }
    let title = runs(&block.title());
    if !title.is_empty() {
        line.push_str(&format!(" title={title}"));
    }
    let term = runs(&block.term());
    if !term.is_empty() {
        line.push_str(&format!(" term={term}"));
    }
    let content = runs(&block.content());
    if !content.is_empty() {
        line.push_str(&format!(" content={content}"));
    }
    let source = block.source();
    if !source.is_empty() {
        line.push_str(&format!(" source={source:?}"));
    }
    if let Some(name) = block.macro_name() {
        line.push_str(&format!(" macro={name}"));
    }
    if let Some(target) = block.target() {
        line.push_str(&format!(" target={target}"));
    }
    for a in block.attributes() {
        line.push_str(&format!(" @{}={}", a.name, a.value));
    }
    out.push(line);
    for child in block.children() {
        walk(&child, depth + 1, out);
    }
}

impl check::Guest for Probe {
    fn check(changed: Vec<String>) -> Result<Vec<check::Finding>, String> {
        let mut out = vec![format!("changed {}", changed.join(" "))];
        out.push(format!("list docs {:?}", host::list_files("docs")));
        out.push(format!("list none {:?}", host::list_files("nothing")));
        out.push(format!("list up {:?}", host::list_files("..")));
        out.push(format!(
            "read text {:?}",
            host::read_text("docs/probe/note.txt")
        ));
        out.push(format!(
            "read bytes {:?}",
            host::read_file("docs/probe/note.txt").map(|b| b.len())
        ));
        out.push(format!(
            "read binary {:?}",
            host::read_text("docs/probe/bin.dat")
        ));
        out.push(format!("read missing {:?}", host::read_text("docs/x.txt")));
        out.push(format!(
            "read outside {:?}",
            host::read_text("../secret.txt")
        ));
        out.push(format!(
            "read absolute {:?}",
            host::read_text("/etc/hostname")
        ));
        out.push(format!(
            "fs {:?}",
            std::fs::read_to_string("docs/specs/index.adoc").map_err(|e| e.kind())
        ));
        for n in host::nodes() {
            out.push(format!(
                "node {} files={} children={}",
                n.path,
                n.files.join(","),
                n.children.join(",")
            ));
        }
        for r in host::requirements() {
            out.push(format!(
                "req {} {} heading={} body={:?}",
                r.id,
                span(r.span),
                r.heading,
                r.body
            ));
        }
        for r in host::references() {
            out.push(format!(
                "ref {:?} {} {} {} -> {:?} #{:?}",
                r.kind,
                r.path,
                span(r.span),
                r.target,
                r.resolved_path,
                r.anchor
            ));
        }
        let tests = host::test_references();
        out.push(format!("tests {}", tests.len()));
        for t in tests {
            out.push(format!(
                "test {}:{}:{} {}",
                t.path, t.position.line, t.position.column, t.id
            ));
        }
        for doc in host::documents() {
            let attrs: Vec<String> = doc
                .attributes()
                .into_iter()
                .map(|a| format!("{}={}", a.name, a.value))
                .collect();
            out.push(format!(
                "doc {} title={:?} attrs={} source_lines={}",
                doc.path(),
                doc.title(),
                attrs.join(","),
                doc.source().lines().count()
            ));
            for block in doc.blocks() {
                walk(&block, 1, &mut out);
            }
        }
        out.push(format!(
            "find {:?}",
            host::find_document("docs/specs/design.adoc").map(|d| d.path())
        ));
        out.push(format!(
            "find missing {}",
            host::find_document("docs/specs/none.adoc").is_none()
        ));
        let zero = types::Position { line: 1, column: 1 };
        Ok(out
            .into_iter()
            .map(|message| check::Finding {
                path: "probe".to_string(),
                span: types::Span {
                    start: zero,
                    end: zero,
                },
                severity: check::Severity::Suggestion,
                rule: "dump".to_string(),
                message,
            })
            .collect())
    }
}

mod export {
    use super::Probe;
    crate::bindings::export!(Probe with_types_in crate::bindings);
}

impl exporter::Guest for Probe {
    fn build(format: String) -> Result<Vec<exporter::OutputFile>, String> {
        let paths: Vec<String> = host::documents().iter().map(|d| d.path()).collect();
        let data = match format.as_str() {
            "list" => paths.join("\n"),
            _ => paths.len().to_string(),
        };
        Ok(vec![exporter::OutputFile {
            path: format!("{format}.txt"),
            data: data.into_bytes(),
        }])
    }
}

impl command::Guest for Probe {
    fn run(name: String, input: String) -> Result<String, String> {
        if input.contains("fail") {
            return Err(format!("{name} failed"));
        }
        Ok(format!("{name} {input} {}", host::documents().len()))
    }
}

/// 置く位置ごとに、段階の違う表示を返す。
impl render::Guest for Probe {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        let attrs = |a: &[host::Attribute]| -> String {
            a.iter()
                .map(|a| format!("{}={}", a.name, a.value))
                .collect::<Vec<_>>()
                .join(",")
        };
        Ok(Some(match target {
            render::Target::AttachedImage(c) => render::Fragment::Markup(format!(
                "<svg data-probe=\"image {} {} {}\"></svg>",
                c.path,
                span(c.span),
                attrs(&c.attributes)
            )),
            render::Target::BlockMacro(c) => render::Fragment::Standard(render::Part {
                name: "table".to_string(),
                data: format!(
                    "{{\"macro\":\"{}\",\"target\":\"{}\",\"at\":\"{}\"}}",
                    c.name,
                    c.target,
                    span(c.span)
                ),
            }),
            render::Target::BesideDocument(path) => {
                if path.ends_with("index.adoc") {
                    return Ok(None);
                }
                render::Fragment::Custom(render::Part {
                    name: "probe-view".to_string(),
                    data: format!("{{\"beside\":\"{path}\"}}"),
                })
            }
            render::Target::Page(name) => render::Fragment::Markup(format!("<p>page {name}</p>")),
            render::Target::AttachedFileView(path) => {
                render::Fragment::Markup(format!("<p>file {path}</p>"))
            }
        }))
    }
}
