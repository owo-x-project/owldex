//! 公式プラグイン `pdf`。正本を Typst で組んで PDF に書き出す。

pub mod model;
pub mod svg;
pub mod typeset;

#[allow(unsafe_code)]
mod bindings {
    wit_bindgen::generate!({
        world: "owldex:pdf/pdf",
        path: ["../wit", "wit"],
        generate_all,
    });
}

use bindings::exports::owldex::plugin::{exporter, manifest};
use bindings::owldex::plugin::{host, types};
use model::{
    Block, Doc, Fragment, Kind, Link, Node, Run, ViewCall, ViewColumn, ViewRow, ViewTable,
};
use std::collections::BTreeMap;

struct Pdf;

impl manifest::Guest for Pdf {
    fn get() -> manifest::Info {
        manifest::Info {
            name: "pdf".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            directory: None,
            documents: false,
            attached_forms: vec![],
            attributes: vec![],
            check_scope: manifest::CheckScope::empty(),
            rules: vec![],
            block_macros: vec![],
            // tag::tools[]
            export_formats: vec![manifest::ExportFormat {
                name: "pdf".to_string(),
                label: "正本の PDF".to_string(),
                description: "正本の全体か、指定したディレクトリか文書を、1 つの PDF にする"
                    .to_string(),
                uses_target: true,
                uses_against: false,
            }],
            // end::tools[]
            commands: vec![],
            ui: manifest::Ui {
                beside_document: false,
                pages: vec![],
                attached_file_view: false,
                custom_elements: vec![],
            },
            instructions: None,
        }
    }

    fn assets() -> Vec<manifest::Asset> {
        vec![]
    }
}

// owldex-impl: plugins.pdf.typst
impl exporter::Guest for Pdf {
    fn build(
        _format: String,
        target: Option<String>,
        _against: Option<String>,
    ) -> Result<Vec<exporter::OutputFile>, String> {
        let nodes: Vec<Node> = host::nodes()
            .into_iter()
            .map(|n| Node {
                path: n.path,
                files: n.files,
                children: n.children,
            })
            .collect();
        let selection = model::select(
            &nodes,
            |p| host::find_document(p).is_some(),
            target.as_deref(),
        )?;
        let docs: Vec<Doc> = selection
            .documents
            .iter()
            .filter_map(|p| host::find_document(p).map(|d| doc(&d)))
            .collect();
        let cover = host::find_document(&selection.cover)
            .map(|d| {
                let d = doc(&d);
                (
                    d.title.unwrap_or_default(),
                    d.description.unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        let requirements: BTreeMap<(String, (u32, u32)), String> = host::requirements()
            .into_iter()
            .map(|r| ((r.path, (r.span.start.line, r.span.start.column)), r.id))
            .collect();
        let built = model::build(cover, &docs, &requirements, &mut Host);
        let json = serde_json::to_string(&built.model).map_err(|e| e.to_string())?;
        let data = typeset::pdf(&json, built.files)?;
        Ok(vec![exporter::OutputFile {
            path: selection.file,
            data,
        }])
    }
}

/// host に問い合わせる口。
struct Host;

impl model::Source for Host {
    fn view(&mut self, call: ViewCall) -> Result<Option<Fragment>, String> {
        let span = |s: (u32, u32), e: (u32, u32)| types::Span {
            start: types::Position {
                line: s.0,
                column: s.1,
            },
            end: types::Position {
                line: e.0,
                column: e.1,
            },
        };
        let attrs = |a: Vec<(String, String)>| {
            a.into_iter()
                .map(|(name, value)| types::Attribute { name, value })
                .collect()
        };
        let target = match call {
            ViewCall::Image {
                document,
                start,
                end,
                path,
                attributes,
            } => host::ViewTarget::AttachedImage(types::ImageCall {
                document,
                span: span(start, end),
                path,
                attributes: attrs(attributes),
            }),
            ViewCall::BlockMacro {
                document,
                start,
                end,
                name,
                target,
                attributes,
            } => host::ViewTarget::BlockMacro(types::MacroCall {
                document,
                span: span(start, end),
                name,
                target,
                attributes: attrs(attributes),
            }),
        };
        Ok(host::render_view(&target)?.map(|f| match f {
            types::Fragment::Diagram(svg) => Fragment::Diagram(svg),
            types::Fragment::Table(t) => Fragment::Table(view_table(t)),
            types::Fragment::Markup(_) | types::Fragment::Custom(_) => Fragment::Unsupported,
        }))
    }

    fn read(&mut self, path: &str) -> Option<Vec<u8>> {
        host::read_file(path).ok()
    }
}

/// 標準の部品の表を、まとまりの名前、行、小計、合計の行に並べる。内訳は入れない。
fn view_table(t: types::Table) -> ViewTable {
    let formats: Vec<(u8, bool)> = t.columns.iter().map(|c| (c.decimals, c.compact)).collect();
    let cells = |cells: Vec<types::Cell>| -> Vec<String> {
        cells
            .into_iter()
            .enumerate()
            .map(|(i, c)| match c {
                types::Cell::Text(s) => s,
                types::Cell::Number(n) => match formats.get(i).copied().unwrap_or((0, false)) {
                    (d, true) => model::compact_number(n, d),
                    (d, false) => model::number(n, d),
                },
                types::Cell::Link(l) => l.text,
                types::Cell::Requirement(r) => r.heading,
            })
            .collect()
    };
    let mut rows = vec![];
    for total in t.totals {
        rows.push(ViewRow {
            kind: "total",
            cells: cells(total),
        });
    }
    for g in t.groups {
        if !g.name.is_empty() {
            rows.push(ViewRow {
                kind: "group",
                cells: vec![g.name],
            });
        }
        for r in g.rows {
            rows.push(ViewRow {
                kind: "row",
                cells: cells(r.cells),
            });
        }
        if let Some(s) = g.subtotal {
            rows.push(ViewRow {
                kind: "subtotal",
                cells: cells(s),
            });
        }
    }
    ViewTable {
        lead: t.lead,
        columns: t
            .columns
            .into_iter()
            .map(|c| ViewColumn {
                heading: c.heading,
                numeric: c.numeric,
            })
            .collect(),
        rows,
    }
}

fn doc(d: &host::Document) -> Doc {
    let attributes = d.attributes();
    Doc {
        path: d.path(),
        title: d.title(),
        description: attributes
            .into_iter()
            .find(|a| a.name == "description")
            .map(|a| a.value),
        source: d.source(),
        blocks: d.blocks().iter().map(block).collect(),
    }
}

fn block(b: &host::Block) -> Block {
    let span = b.span();
    Block {
        kind: kind(b.kind()),
        start: (span.start.line, span.start.column),
        end: (span.end.line, span.end.column),
        id: b.id(),
        title: runs(b.title()),
        term: runs(b.term()),
        attributes: b
            .attributes()
            .into_iter()
            .map(|a| (a.name, a.value))
            .collect(),
        content: runs(b.content()),
        footnotes: b
            .footnotes()
            .into_iter()
            .map(|f| (f.after as usize, runs(f.body)))
            .collect(),
        source: b.source(),
        macro_name: b.macro_name(),
        target: b.target(),
        children: b.children().iter().map(block).collect(),
    }
}

fn kind(k: host::BlockKind) -> Kind {
    use host::BlockKind as H;
    match k {
        H::Section => Kind::Section,
        H::Paragraph => Kind::Paragraph,
        H::UnorderedList => Kind::UnorderedList,
        H::OrderedList => Kind::OrderedList,
        H::DescriptionList => Kind::DescriptionList,
        H::ListItem => Kind::ListItem,
        H::DescriptionItem => Kind::DescriptionItem,
        H::Listing => Kind::Listing,
        H::Literal => Kind::Literal,
        H::Table => Kind::Table,
        H::TableRow => Kind::TableRow,
        H::TableCell => Kind::TableCell,
        H::Image => Kind::Image,
        H::Admonition => Kind::Admonition,
        H::Quote => Kind::Quote,
        H::Example => Kind::Example,
        H::Sidebar => Kind::Sidebar,
        H::Open => Kind::Open,
        H::ThematicBreak => Kind::ThematicBreak,
        H::PageBreak => Kind::PageBreak,
        H::BlockMacro => Kind::BlockMacro,
        H::Other => Kind::Other,
    }
}

fn runs(runs: Vec<host::InlineRun>) -> Vec<Run> {
    use host::InlineStyle as S;
    runs.into_iter()
        .map(|r| Run {
            text: r.text,
            strong: r.style.contains(S::STRONG),
            emphasis: r.style.contains(S::EMPHASIS),
            code: r.style.contains(S::CODE),
            mark: r.style.contains(S::MARK),
            superscript: r.style.contains(S::SUPERSCRIPT),
            subscript: r.style.contains(S::SUBSCRIPT),
            link: r.link.map(|l| match l {
                host::Link::Url(u) => Link::Url(u),
                host::Link::Xref((p, a)) => Link::Xref(p, a),
            }),
        })
        .collect()
}

#[allow(unsafe_code)]
mod export {
    use super::Pdf;
    crate::bindings::export!(Pdf with_types_in crate::bindings);
}
