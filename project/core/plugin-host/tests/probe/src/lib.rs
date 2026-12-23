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
            documents: false,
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
                    label: "文書の一覧".to_string(),
                    description: "文書のパスの一覧".to_string(),
                    uses_target: true,
                    uses_against: true,
                },
                manifest::ExportFormat {
                    name: "count".to_string(),
                    label: "文書の数".to_string(),
                    description: "文書の数".to_string(),
                    uses_target: true,
                    uses_against: true,
                },
                manifest::ExportFormat {
                    name: "views".to_string(),
                    label: "ほかのプラグインの表示".to_string(),
                    description: "ほかのプラグインの表示".to_string(),
                    uses_target: true,
                    uses_against: true,
                },
            ],
            commands: vec![
                manifest::Command {
                    name: "echo".to_string(),
                    description: "引数の JSON と文書の数を返す".to_string(),
                    input_schema: r#"{"type":"object","properties":{"say":{"type":"string"}}}"#
                        .to_string(),
                },
                manifest::Command {
                    name: "open".to_string(),
                    description:
                        "名前で開いた worktree の要件の ID、正本のファイルの数、題、参照の数を返す"
                            .to_string(),
                    input_schema: r#"{"type":"string"}"#.to_string(),
                },
            ],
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
                    indexed: true,
                }],
                reads: vec![manifest::Read {
                    when: "probe の記録を見るとき".to_string(),
                    target: "docs/probe/ の記録".to_string(),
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
    for f in block.footnotes() {
        line.push_str(&format!(" footnote@{}={}", f.after, runs(&f.body)));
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
        for t in host::impl_references() {
            out.push(format!(
                "impl {}:{}:{} {}",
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
    fn build(
        format: String,
        target: Option<String>,
        against: Option<String>,
    ) -> Result<Vec<exporter::OutputFile>, String> {
        let paths: Vec<String> = host::documents().iter().map(|d| d.path()).collect();
        let mut data = match format.as_str() {
            "list" => paths.join("\n"),
            "views" => views(),
            _ => paths.len().to_string(),
        };
        if let Some(target) = target {
            data.push_str(&format!(" target {target}"));
        }
        if let Some(name) = against {
            data.push_str(&format!(" against {name}"));
        }
        Ok(vec![exporter::OutputFile {
            path: format!("{format}.txt"),
            data: data.into_bytes(),
        }])
    }
}

/// 付随ファイルとブロックのマクロの位置を、受け持つプラグインに表示させた結果を 1 行ずつ並べる。
fn views() -> String {
    let at = |line| types::Span {
        start: types::Position { line, column: 1 },
        end: types::Position { line, column: 10 },
    };
    let image = |path: &str, attrs: &[(&str, &str)]| {
        host::ViewTarget::AttachedImage(types::ImageCall {
            document: "docs/specs/index.adoc".to_string(),
            span: at(3),
            path: path.to_string(),
            attributes: attrs
                .iter()
                .map(|(n, v)| types::Attribute {
                    name: n.to_string(),
                    value: v.to_string(),
                })
                .collect(),
        })
    };
    let block = |name: &str, target: &str| {
        host::ViewTarget::BlockMacro(types::MacroCall {
            document: "docs/specs/index.adoc".to_string(),
            span: at(5),
            name: name.to_string(),
            target: target.to_string(),
            attributes: vec![],
        })
    };
    [
        image("docs/specs/a/order.flow.d2", &[("1", "注文")]),
        block("api-index", "orders"),
        block("unknown", "x"),
        image("docs/specs/a/photo.png", &[]),
        image("docs/specs/a/fail.flow.d2", &[]),
        image("docs/specs/a/nest.flow.d2", &[]),
    ]
    .into_iter()
    .map(|t| match host::render_view(&t) {
        Ok(Some(types::Fragment::Markup(m))) => format!("markup {m}"),
        Ok(Some(types::Fragment::Table(t))) => format!("table {}", t.columns.len()),
        Ok(Some(f)) => format!("other {}", matches!(f, types::Fragment::Diagram(_))),
        Ok(None) => "none".to_string(),
        Err(e) => format!("error {e}"),
    })
    .collect::<Vec<_>>()
    .join("\n")
}

impl command::Guest for Probe {
    fn run(name: String, input: String) -> Result<String, String> {
        if input.contains("fail") {
            return Err(format!("{name} failed"));
        }
        if name == "open" {
            // input は worktree の名前の JSON の文字列。
            let wt_name = input.trim_matches('"');
            let Some(wt) = host::open_worktree(wt_name) else {
                return Ok(format!("{wt_name} はない"));
            };
            let ids: Vec<String> = wt.requirements().into_iter().map(|r| r.id).collect();
            let files = wt.list_files("docs/specs").unwrap_or_default();
            let index = wt.read_text("docs/specs/index.adoc").unwrap_or_default();
            let xrefs = wt.references().len();
            let impls: Vec<String> = wt.impl_references().into_iter().map(|r| r.id).collect();
            return Ok(format!(
                "ids={} files={} title={} refs={xrefs} impls={} outside={:?}",
                ids.join(","),
                files.len(),
                index.lines().next().unwrap_or(""),
                impls.join(","),
                wt.read_text("../x").err()
            ));
        }
        if input.contains("table") {
            return Ok(host::table_markdown(&sample_table()));
        }
        Ok(format!("{name} {input} {}", host::documents().len()))
    }
}

/// 置く位置ごとに、段階の違う表示を返す。
impl render::Guest for Probe {
    fn render(target: render::Target) -> Result<Option<render::Fragment>, String> {
        if let render::Target::AttachedImage(c) = &target {
            if c.path.ends_with("fail.flow.d2") {
                return Err("描けない".to_string());
            }
            if c.path.ends_with("nest.flow.d2") {
                // 呼ばれた render の中から、さらにほかのプラグインの表示を呼ぶ。
                let inner = host::render_view(&host::ViewTarget::AttachedImage(c.clone()));
                return Ok(Some(render::Fragment::Markup(format!("nested {inner:?}"))));
            }
        }
        let attrs = |a: &[types::Attribute]| -> String {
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
            render::Target::BlockMacro(c) => {
                let mut t = sample_table();
                t.groups[0].rows[0].cells[0] =
                    types::Cell::Text(format!("{} {} {}", c.name, c.target, span(c.span)));
                render::Fragment::Table(t)
            }
            render::Target::BesideDocument(path) => {
                if path.ends_with("index.adoc") {
                    return Ok(None);
                }
                render::Fragment::Custom(types::CustomPart {
                    name: "probe-view".to_string(),
                    data: format!("{{\"beside\":\"{path}\"}}"),
                })
            }
            render::Target::Page(call) => render::Fragment::Markup(match call.against {
                Some(a) => format!("<p>page {} against {a}</p>", call.name),
                None => format!("<p>page {}</p>", call.name),
            }),
            render::Target::AttachedFileView(path) => render::Fragment::Diagram(format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400\" height=\"200\" data-probe=\"file {path}\"><rect width=\"400\" height=\"200\" fill=\"none\" stroke=\"currentColor\"/></svg>"
            )),
        }))
    }
}

/// 標準の部品の表で使えるものを一通り含む表。2 つのまとまり、小計、2 つの合計の行、
/// 内訳のある行、リンクのセル、小数の桁数を決めた数値の列を持ち、行は 10 を超える。
fn sample_table() -> types::Table {
    use types::{Cell, Column, Detail, Group, LinkCell, Row, Table};
    let col = |h: &str, numeric: bool, decimals: u8| Column {
        heading: h.to_string(),
        numeric,
        decimals,
        compact: false,
    };
    let text = |s: &str| Cell::Text(s.to_string());
    let row = |name: &str, n: f64| Row {
        cells: vec![text(name), Cell::Number(n), text("")],
        detail: None,
    };
    let mut first: Vec<Row> = (1..=6).map(|i| row(&format!("a{i}"), i as f64)).collect();
    first[1].detail = Some(Detail {
        columns: vec![col("内訳", false, 0), col("量", true, 1)],
        rows: vec![
            vec![text("a2-x"), Cell::Number(0.5)],
            vec![text("a2-y"), Cell::Number(1.5)],
        ],
    });
    first[2].cells[2] = Cell::Link(LinkCell {
        text: "設計 | 本".to_string(),
        href: "/specs/a/design.adoc".to_string(),
    });
    let second: Vec<Row> = (1..=6)
        .map(|i| row(&format!("b{i}"), 10.0 * i as f64))
        .collect();
    Table {
        lead: vec!["前の文 1".to_string(), "前の文 2".to_string()],
        columns: vec![
            col("名前", false, 0),
            col("量", true, 2),
            col("先", false, 0),
        ],
        groups: vec![
            Group {
                name: "新規".to_string(),
                rows: first,
                subtotal: Some(vec![text("小計"), Cell::Number(21.0)]),
            },
            Group {
                name: "改修".to_string(),
                rows: second,
                subtotal: Some(vec![text("小計"), Cell::Number(210.0)]),
            },
        ],
        totals: vec![
            vec![text("新規の合計"), Cell::Number(21.0)],
            vec![text("合計"), Cell::Number(231.0)],
        ],
    }
}
