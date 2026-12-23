//! 文書モデルを作り、同梱のテンプレートとフォントで PDF に組む。

use owldex_plugin_pdf::model::{
    self, Block, Doc, Fragment, Kind, Link, Node, Run, Source, ViewCall, ViewColumn, ViewRow,
    ViewTable,
};
use owldex_plugin_pdf::typeset;
use std::collections::BTreeMap;

fn text(s: &str) -> Run {
    Run {
        text: s.to_string(),
        ..Run::default()
    }
}

fn para(runs: Vec<Run>) -> Block {
    Block {
        content: runs,
        ..Block::new(Kind::Paragraph)
    }
}

fn at(line: u32) -> (u32, u32) {
    (line, 1)
}

struct Fake {
    calls: Vec<ViewCall>,
}

impl Source for Fake {
    fn view(&mut self, call: ViewCall) -> Result<Option<Fragment>, String> {
        self.calls.push(call.clone());
        match call {
            ViewCall::Image { path, .. } if path.ends_with(".flow.d2") => Ok(Some(
                Fragment::Diagram(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"2000\" height=\"300\"><style>.d2-1 .text-bold{font-family:d2-1-font-bold}@font-face{font-family:d2-1-font-bold;src:url(data:font/woff2;base64,AAAA)}</style><rect width=\"2000\" height=\"300\" fill=\"#eef\"/><image href=\"https://example.com/owl.png\" x=\"1800\" y=\"20\" width=\"100\" height=\"100\"/><text x=\"20\" y=\"150\" class=\"text-bold\" style=\"font-size:60px\">注文 Order</text></svg>"
                        .to_string(),
                ),
            )),
            ViewCall::Image { path, .. } if path.ends_with(".bad.d2") => {
                Err("docs/specs/a/x.bad.d2:2:21: 描けない\n次の行".to_string())
            }
            ViewCall::Image { .. } => Ok(None),
            ViewCall::BlockMacro { name, .. } if name == "api-index" => {
                Ok(Some(Fragment::Table(ViewTable {
                    lead: vec!["前の文".to_string()],
                    columns: vec![
                        ViewColumn {
                            heading: "名前".to_string(),
                            numeric: false,
                        },
                        ViewColumn {
                            heading: "量".to_string(),
                            numeric: true,
                        },
                    ],
                    rows: vec![
                        ViewRow {
                            kind: "group",
                            cells: vec!["新規".to_string()],
                        },
                        ViewRow {
                            kind: "row",
                            cells: vec!["a".to_string(), "1.50".to_string()],
                        },
                        ViewRow {
                            kind: "subtotal",
                            cells: vec!["小計".to_string(), "1.50".to_string()],
                        },
                        ViewRow {
                            kind: "total",
                            cells: vec!["合計".to_string(), "1.50".to_string()],
                        },
                    ],
                })))
            }
            ViewCall::BlockMacro { .. } => Ok(Some(Fragment::Unsupported)),
        }
    }

    fn read(&mut self, _path: &str) -> Option<Vec<u8>> {
        None
    }
}

fn sample() -> Vec<Doc> {
    let mut req = Block::new(Kind::DescriptionItem);
    req.start = at(10);
    req.term = vec![text("Typst で組む")];
    req.children = vec![para(vec![
        text("PDF は "),
        Run {
            text: "Typst".to_string(),
            code: true,
            ..Run::default()
        },
        text(" で組み、\n本体には組み込まない。詳しくは"),
        Run {
            text: "設計".to_string(),
            link: Some(Link::Xref("docs/specs/a/design.adoc".to_string(), None)),
            ..Run::default()
        },
        text("と"),
        Run {
            text: "外の文書".to_string(),
            link: Some(Link::Xref("docs/specs/b/index.adoc".to_string(), None)),
            ..Run::default()
        },
        text("と"),
        Run {
            text: "Typst のサイト".to_string(),
            link: Some(Link::Url("https://typst.app/".to_string())),
            ..Run::default()
        },
        text("。"),
    ])];
    // 「Typst」の後ろと、文の終わりの前に脚注を付ける。
    let source = |s: &str| {
        vec![Run {
            text: s.to_string(),
            link: Some(Link::Url(format!("https://example.com/{s}"))),
            ..Run::default()
        }]
    };
    req.children[0].footnotes = vec![(2, source("a")), (8, source("b"))];
    let mut dlist = Block::new(Kind::DescriptionList);
    dlist.children = vec![req];

    let mut section = Block::new(Kind::Section);
    section.title = vec![text("要件")];
    section.children = vec![dlist];

    let mut code = Block::new(Kind::Listing);
    code.attributes = vec![
        ("1".to_string(), "source".to_string()),
        ("2".to_string(), "rust".to_string()),
    ];
    code.source = "fn main() {\n    println!(\"こんにちは\");\n}".to_string();
    code.title = vec![text("例")];

    let cell = |s: &str| Block {
        content: vec![text(s)],
        ..Block::new(Kind::TableCell)
    };
    let row = |line: u32, a: &str, b: &str| Block {
        start: at(line),
        end: at(line),
        children: vec![cell(a), cell(b)],
        ..Block::new(Kind::TableRow)
    };
    let mut table = Block::new(Kind::Table);
    table.attributes = vec![("cols".to_string(), "1,3".to_string())];
    table.children = vec![
        row(2, "見出し", "中身"),
        row(4, "a", "とても長い文章が入るセル"),
    ];

    let mut list = Block::new(Kind::UnorderedList);
    list.children = vec![
        Block {
            content: vec![text("一つ目")],
            ..Block::new(Kind::ListItem)
        },
        Block {
            content: vec![text("二つ目")],
            ..Block::new(Kind::ListItem)
        },
    ];

    let image = |line: u32, target: &str| Block {
        start: at(line),
        target: Some(target.to_string()),
        attributes: vec![("1".to_string(), "注文の流れ".to_string())],
        ..Block::new(Kind::Image)
    };
    let mac = |name: &str| Block {
        macro_name: Some(name.to_string()),
        target: Some("orders".to_string()),
        ..Block::new(Kind::BlockMacro)
    };
    let mut design = Block::new(Kind::Section);
    design.title = vec![text("`host` の口")];
    design.children = vec![
        para(vec![text("設計の本文。")]),
        code,
        table,
        list,
        image(20, "order.flow.d2"),
        image(21, "x.bad.d2"),
        image(22, "photo.png"),
        mac("api-index"),
        mac("custom-view"),
    ];

    vec![
        Doc {
            path: "docs/specs/a/index.adoc".to_string(),
            title: Some("A のノード".to_string()),
            description: Some("説明".to_string()),
            source: String::new(),
            blocks: vec![section],
        },
        Doc {
            path: "docs/specs/a/design.adoc".to_string(),
            title: Some("A の設計".to_string()),
            description: None,
            source: "|===\n|見出し |中身\n\n|a |とても長い文章が入るセル\n|===\n".to_string(),
            blocks: vec![design],
        },
    ]
}

// owldex-test: plugins.pdf.typst
// owldex-test: plugins.pdf.blocks
// owldex-test: plugins.pdf.footnotes
// owldex-test: plugins.pdf.plugin-views
// owldex-test: plugins.pdf.same-output
#[test]
fn 文書モデルを作って_同梱のテンプレートで_pdf_に組む() {
    let docs = sample();
    let mut requirements = BTreeMap::new();
    requirements.insert(
        ("docs/specs/a/index.adoc".to_string(), at(10)),
        "a.typst".to_string(),
    );
    let mut fake = Fake { calls: vec![] };
    let built = model::build(
        ("A".to_string(), "説明".to_string()),
        &docs,
        &requirements,
        &mut fake,
    );
    let json = serde_json::to_value(&built.model).unwrap();
    let blocks = &json["docs"][0]["blocks"][0]["blocks"][0]["items"][0];
    // 要件の ID は載せず、PDF の中のリンクの先にだけ使う。
    assert!(blocks.get("req").is_none());
    assert!(
        !serde_json::to_string(&blocks["term"])
            .unwrap()
            .contains("a.typst")
    );
    assert_eq!(blocks["label"], "docs/specs/a/index.adoc#a.typst");
    let runs = &blocks["blocks"][0]["runs"];
    // 同じ PDF の中の文書はリンクにし、外のものは文字のまま残す。
    assert_eq!(runs[3]["s"], " で組み、本体には組み込まない。詳しくは");
    assert_eq!(runs[4]["label"], "docs/specs/a/design.adoc");
    assert!(runs[6].get("label").is_none());
    assert_eq!(runs[8]["url"], "https://typst.app/");
    // 脚注は、付いた位置に挟む。
    assert_eq!(runs[2]["note"][0]["url"], "https://example.com/a");
    assert_eq!(runs[9]["note"][0]["s"], "b");
    assert_eq!(runs[10]["s"], "。");

    let design = &json["docs"][1]["blocks"][0];
    assert_eq!(design["label"], "docs/specs/a/design.adoc#_host_の口");
    let kinds: Vec<&str> = design["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["t"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "para", "code", "table", "ulist", "diagram", "error", "note", "vtable", "note"
        ]
    );
    assert_eq!(design["blocks"][1]["lang"], "rust");
    assert_eq!(design["blocks"][2]["cols"], serde_json::json!([1, 3]));
    assert_eq!(design["blocks"][2]["header"], true);
    assert_eq!(design["blocks"][8]["place"], "custom-view::orders");
    // 付随ファイルは、文書のディレクトリから解決したパスで受け持つプラグインに渡す。
    assert!(matches!(
        &fake.calls[0],
        ViewCall::Image { path, document, .. }
            if path == "docs/specs/a/order.flow.d2" && document == "docs/specs/a/design.adoc"
    ));
    // 図の SVG のフォントは同梱のものに置き換える。
    let svg = String::from_utf8(built.files[0].1.clone()).unwrap();
    assert!(
        svg.contains("font-family:'Noto Sans JP';font-weight:700"),
        "{svg}"
    );
    assert!(!svg.contains("@font-face"));

    let text = serde_json::to_string(&built.model).unwrap();
    let pdf = typeset::pdf(&text, built.files.clone()).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    // 同じ入力からは同じ PDF になる。
    assert_eq!(pdf, typeset::pdf(&text, built.files).unwrap());
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/sample.pdf");
    std::fs::write(out, pdf).unwrap();
}

// owldex-test: plugins.pdf.target
// owldex-test: plugins.pdf.layout
#[test]
fn 書き出す対象から文書の並びとファイルの名前を決める() {
    let node = |path: &str, files: &[&str], children: &[&str]| Node {
        path: path.to_string(),
        files: files.iter().map(|f| format!("{path}/{f}")).collect(),
        children: children.iter().map(|c| format!("{path}/{c}")).collect(),
    };
    let nodes = vec![
        node(
            "docs/specs",
            &["requirements.adoc", "index.adoc", "architecture.adoc"],
            &["z", "plugins"],
        ),
        node("docs/specs/plugins", &["index.adoc"], &["pdf"]),
        node(
            "docs/specs/plugins/pdf",
            &["design.adoc", "index.adoc", "flow.flow.d2"],
            &[],
        ),
        node("docs/specs/z", &["index.adoc"], &[]),
    ];
    let has = |p: &str| p == "docs/specs/plugins/pdf/index.adoc";

    let all = model::select(&nodes, has, None).unwrap();
    assert_eq!(all.file, "specs.pdf");
    assert_eq!(all.cover, "docs/specs/index.adoc");
    assert_eq!(
        all.documents,
        [
            "docs/specs/index.adoc",
            "docs/specs/requirements.adoc",
            "docs/specs/architecture.adoc",
            "docs/specs/plugins/index.adoc",
            "docs/specs/plugins/pdf/index.adoc",
            "docs/specs/plugins/pdf/design.adoc",
            "docs/specs/z/index.adoc",
        ]
    );

    let node = model::select(&nodes, has, Some("docs/specs/plugins/pdf/")).unwrap();
    assert_eq!(node.file, "plugins-pdf.pdf");
    assert_eq!(node.cover, "docs/specs/plugins/pdf/index.adoc");
    assert_eq!(node.documents.len(), 2);

    let doc = model::select(&nodes, has, Some("docs/specs/plugins/pdf/index.adoc")).unwrap();
    assert_eq!(doc.file, "plugins-pdf-index.pdf");
    assert_eq!(doc.documents, ["docs/specs/plugins/pdf/index.adoc"]);

    assert_eq!(
        model::select(&nodes, has, Some("docs/specs")).unwrap().file,
        "specs.pdf"
    );
    let e = model::select(&nodes, has, Some("docs/plans")).unwrap_err();
    assert!(e.contains("docs/specs/ の外"), "{e}");
    let e = model::select(&nodes, has, Some("docs/specs/../../x")).unwrap_err();
    assert!(e.contains("docs/specs/ の外"), "{e}");
    let e = model::select(&nodes, has, Some("docs/specs/plugins/pdf/flow.flow.d2")).unwrap_err();
    assert!(e.contains("ノードでも文書でもない"), "{e}");
}
