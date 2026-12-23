//! 正本の文書を、Typst のテンプレートに渡す文書モデルの JSON にする。host には触れない。

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

// ---- 受け取るもの（host の文書の木を写したもの） ----

/// 文の一続き。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub strong: bool,
    pub emphasis: bool,
    pub code: bool,
    pub mark: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub link: Option<Link>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Url(String),
    /// 解決した先のパス（worktree の直下から）とアンカー
    Xref(String, Option<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Section,
    Paragraph,
    UnorderedList,
    OrderedList,
    DescriptionList,
    ListItem,
    DescriptionItem,
    Listing,
    Literal,
    Table,
    TableRow,
    TableCell,
    Image,
    Admonition,
    Quote,
    Example,
    Sidebar,
    Open,
    ThematicBreak,
    PageBreak,
    BlockMacro,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    /// 始まりと終わりの位置（行、桁）
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub id: Option<String>,
    pub title: Vec<Run>,
    pub term: Vec<Run>,
    pub attributes: Vec<(String, String)>,
    pub content: Vec<Run>,
    /// `content` に付いた脚注。何個目の一続きの後ろに付くかと、中身
    pub footnotes: Vec<(usize, Vec<Run>)>,
    pub source: String,
    pub macro_name: Option<String>,
    pub target: Option<String>,
    pub children: Vec<Block>,
}

impl Block {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            start: (1, 1),
            end: (1, 1),
            id: None,
            title: vec![],
            term: vec![],
            attributes: vec![],
            content: vec![],
            footnotes: vec![],
            source: String::new(),
            macro_name: None,
            target: None,
            children: vec![],
        }
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// 正本の文書。
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// worktree の直下からのパス
    pub path: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub source: String,
    pub blocks: Vec<Block>,
}

/// ノード。パスは worktree の直下から。
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub path: String,
    pub files: Vec<String>,
    pub children: Vec<String>,
}

/// ほかのプラグインに表示させる位置。
#[derive(Clone, Debug, PartialEq)]
pub enum ViewCall {
    /// 付随ファイルを指す `image::`。パスは worktree の直下から
    Image {
        document: String,
        start: (u32, u32),
        end: (u32, u32),
        path: String,
        attributes: Vec<(String, String)>,
    },
    BlockMacro {
        document: String,
        start: (u32, u32),
        end: (u32, u32),
        name: String,
        target: String,
        attributes: Vec<(String, String)>,
    },
}

/// ほかのプラグインが返した表示。
#[derive(Clone, Debug, PartialEq)]
pub enum Fragment {
    /// HTML の断片と独自の部品。PDF には入れられない
    Unsupported,
    Diagram(String),
    Table(ViewTable),
}

/// 標準の部品の表を、PDF に組む形にしたもの。数値は文字にしてある。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewTable {
    pub lead: Vec<String>,
    pub columns: Vec<ViewColumn>,
    pub rows: Vec<ViewRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewColumn {
    pub heading: String,
    pub numeric: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewRow {
    /// group（まとまりの名前）、row、subtotal、total のどれか
    pub kind: &'static str,
    pub cells: Vec<String>,
}

// ---- 書き出す対象 ----

/// 書き出す対象を確かめ、書き出す文書のパス（並べる順）と、表紙に使う文書のパスと、ファイルの名前を返す。
// owldex-impl: plugins.pdf.target
pub fn select(
    nodes: &[Node],
    has_document: impl Fn(&str) -> bool,
    target: Option<&str>,
) -> Result<Selection, String> {
    let root = "docs/specs";
    let Some(raw) = target else {
        return Ok(Selection {
            documents: in_order(nodes, root),
            cover: format!("{root}/index.adoc"),
            file: "specs.pdf".to_string(),
        });
    };
    let path = normalize(raw).ok_or_else(|| format!("`{raw}` は docs/specs/ の外を指している"))?;
    let rel = if path == root {
        ""
    } else if let Some(rel) = path.strip_prefix("docs/specs/") {
        rel
    } else {
        return Err(format!("`{raw}` は docs/specs/ の外を指している"));
    };
    let file = if rel.is_empty() {
        "specs.pdf".to_string()
    } else {
        let stem = rel.strip_suffix(".adoc").unwrap_or(rel);
        format!("{}.pdf", stem.replace('/', "-"))
    };
    if nodes.iter().any(|n| n.path == path) {
        return Ok(Selection {
            documents: in_order(nodes, &path),
            cover: format!("{path}/index.adoc"),
            file,
        });
    }
    if path.ends_with(".adoc") && has_document(&path) {
        return Ok(Selection {
            documents: vec![path.clone()],
            cover: path,
            file,
        });
    }
    Err(format!("`{raw}` はノードでも文書でもない"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub documents: Vec<String>,
    pub cover: String,
    pub file: String,
}

/// パスの `.` と `..` と末尾の `/` を除く。worktree の外に出るか、絶対パスなら `None`。
fn normalize(path: &str) -> Option<String> {
    if path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = vec![];
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// ノード `start` と子孫の文書を、親から子へ深さ優先でたどった順に並べる。
// owldex-impl: plugins.pdf.layout
fn in_order(nodes: &[Node], start: &str) -> Vec<String> {
    let by_path: BTreeMap<&str, &Node> = nodes.iter().map(|n| (n.path.as_str(), n)).collect();
    let mut out = vec![];
    let mut stack = vec![start.to_string()];
    while let Some(path) = stack.pop() {
        let Some(node) = by_path.get(path.as_str()) else {
            continue;
        };
        let mut files: Vec<&String> = node.files.iter().filter(|f| f.ends_with(".adoc")).collect();
        files.sort_by_key(|f| {
            let name = f.rsplit('/').next().unwrap_or(f);
            let rank = [
                "index.adoc",
                "requirements.adoc",
                "architecture.adoc",
                "design.adoc",
            ]
            .iter()
            .position(|n| *n == name)
            .unwrap_or(4);
            (rank, name.to_string())
        });
        out.extend(files.into_iter().cloned());
        let mut children = node.children.clone();
        children.sort();
        stack.extend(children.into_iter().rev());
    }
    out
}

// ---- 渡すもの（テンプレートが読む JSON） ----

#[derive(Debug, Serialize)]
pub struct Model {
    pub cover: Cover,
    pub docs: Vec<OutDoc>,
}

#[derive(Debug, Serialize)]
pub struct Cover {
    pub title: String,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct OutDoc {
    pub label: String,
    pub title: String,
    pub blocks: Vec<Out>,
}

#[derive(Debug, Default, Serialize)]
pub struct OutRun {
    pub s: String,
    #[serde(skip_serializing_if = "is_false")]
    pub b: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub i: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub c: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub m: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub sup: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub sub: bool,
    /// 表のセルの中のコード。狭い列からはみ出さないよう、区切りの字の後ろで折り返してよい
    #[serde(skip_serializing_if = "is_false")]
    pub brk: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// 脚注の中身。あれば `s` は空で、その位置に番号を置き、中身をページの下に組む
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<Vec<OutRun>>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Serialize)]
pub struct OutItem {
    pub term: Vec<OutRun>,
    /// PDF の中のリンクの先。要件なら、その ID から作る（ID そのものは載せない）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub blocks: Vec<Out>,
}

/// テンプレートが組むブロック。`t` で種類を示す。
#[derive(Debug, Serialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Out {
    Section {
        level: usize,
        title: Vec<OutRun>,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        blocks: Vec<Out>,
    },
    Para {
        runs: Vec<OutRun>,
    },
    Ulist {
        items: Vec<Vec<Out>>,
    },
    Olist {
        items: Vec<Vec<Out>>,
    },
    Dlist {
        items: Vec<OutItem>,
    },
    Code {
        #[serde(skip_serializing_if = "Option::is_none")]
        lang: Option<String>,
        text: String,
        title: Vec<OutRun>,
    },
    Table {
        cols: Vec<u32>,
        header: bool,
        rows: Vec<Vec<Vec<Out>>>,
        title: Vec<OutRun>,
    },
    Image {
        src: String,
        title: Vec<OutRun>,
    },
    Diagram {
        src: String,
        title: Vec<OutRun>,
    },
    Vtable {
        table: ViewTable,
        title: Vec<OutRun>,
    },
    /// PDF に入れられない表示の代わりに置く注
    Note {
        text: String,
        place: String,
    },
    /// 受け持つプラグインが表示できなかったときの説明
    Error {
        text: String,
        place: String,
    },
    Admonition {
        label: String,
        blocks: Vec<Out>,
    },
    Box {
        style: String,
        title: Vec<OutRun>,
        blocks: Vec<Out>,
    },
    Hr,
    Pagebreak,
}

/// 文書モデルと、テンプレートが読むほかのファイル（図や画像）。
pub struct Built {
    pub model: Model,
    /// テンプレートから読むパスと中身
    pub files: Vec<(String, Vec<u8>)>,
}

/// 文書モデルを作るときに host に問い合わせる口。
pub trait Source {
    /// 付随ファイルとブロックのマクロの位置を、受け持つプラグインに表示させる。
    fn view(&mut self, call: ViewCall) -> Result<Option<Fragment>, String>;
    /// 画像のファイルを読む。読めなければ `None`
    fn read(&mut self, path: &str) -> Option<Vec<u8>>;
}

/// 文書を並べた順に文書モデルにする。`requirements` は、要件の文書のパスと項目の始まりの位置から ID への対応。
pub fn build(
    cover: (String, String),
    docs: &[Doc],
    requirements: &BTreeMap<(String, (u32, u32)), String>,
    source: &mut dyn Source,
) -> Built {
    let labels = labels(docs, requirements);
    let mut b = Builder {
        labels,
        requirements,
        source,
        files: vec![],
        doc: String::new(),
        doc_source: String::new(),
    };
    let out_docs = docs
        .iter()
        .map(|d| {
            b.doc = d.path.clone();
            b.doc_source = d.source.clone();
            OutDoc {
                label: d.path.clone(),
                title: d.title.clone().unwrap_or_else(|| d.path.clone()),
                blocks: b.blocks(&d.blocks, 1),
            }
        })
        .collect();
    Built {
        model: Model {
            cover: Cover {
                title: cover.0,
                description: cover.1,
            },
            docs: out_docs,
        },
        files: b.files,
    }
}

/// PDF の中にあるリンクの先（文書、節、要件）。
fn labels(docs: &[Doc], requirements: &BTreeMap<(String, (u32, u32)), String>) -> BTreeSet<String> {
    fn walk(path: &str, blocks: &[Block], out: &mut BTreeSet<String>) {
        for b in blocks {
            if b.kind == Kind::Section {
                out.insert(format!("{path}#{}", section_id(b)));
            } else if let Some(id) = &b.id {
                out.insert(format!("{path}#{id}"));
            }
            walk(path, &b.children, out);
        }
    }
    let mut out = BTreeSet::new();
    for d in docs {
        out.insert(d.path.clone());
        walk(&d.path, &d.blocks, &mut out);
    }
    for ((path, _), id) in requirements {
        if out.contains(path) {
            out.insert(format!("{path}#{id}"));
        }
    }
    out
}

/// 節の ID。明示したものがなければ、Asciidoctor が見出しから作るものと同じにする。
fn section_id(b: &Block) -> String {
    if let Some(id) = &b.id {
        return id.clone();
    }
    let title: String = b.title.iter().map(|r| r.text.as_str()).collect();
    auto_id(&title)
}

/// Asciidoctor の既定（前に `_`、区切りに `_`）で、見出しから ID を作る。
pub fn auto_id(title: &str) -> String {
    let mut out = String::from("_");
    let mut sep = false;
    for c in title.trim().to_lowercase().chars() {
        if c == ' ' || c == '.' || c == '-' {
            sep = true;
        } else if c.is_alphanumeric() || c == '_' {
            if sep && !out.ends_with('_') {
                out.push('_');
            }
            sep = false;
            out.push(c);
        }
    }
    out
}

struct Builder<'a> {
    labels: BTreeSet<String>,
    requirements: &'a BTreeMap<(String, (u32, u32)), String>,
    source: &'a mut dyn Source,
    files: Vec<(String, Vec<u8>)>,
    /// 組んでいる文書のパス
    doc: String,
    doc_source: String,
}

impl Builder<'_> {
    fn blocks(&mut self, blocks: &[Block], level: usize) -> Vec<Out> {
        blocks.iter().filter_map(|b| self.block(b, level)).collect()
    }

    fn block(&mut self, b: &Block, level: usize) -> Option<Out> {
        Some(match b.kind {
            Kind::Section => Out::Section {
                level,
                title: heading_runs(&b.title),
                label: Some(format!("{}#{}", self.doc, section_id(b))),
                blocks: self.blocks(&b.children, level + 1),
            },
            Kind::Paragraph => Out::Para { runs: self.text(b) },
            Kind::UnorderedList | Kind::OrderedList => {
                let items = b.children.iter().map(|i| self.item(i, level)).collect();
                if b.kind == Kind::UnorderedList {
                    Out::Ulist { items }
                } else {
                    Out::Olist { items }
                }
            }
            Kind::DescriptionList => Out::Dlist {
                items: b
                    .children
                    .iter()
                    .map(|i| {
                        let req = self.requirements.get(&(self.doc.clone(), i.start)).cloned();
                        let id = req.or_else(|| i.id.clone());
                        OutItem {
                            term: self.runs(&i.term),
                            label: id.map(|id| format!("{}#{id}", self.doc)),
                            blocks: self.item(i, level),
                        }
                    })
                    .collect(),
            },
            Kind::ListItem | Kind::DescriptionItem => Out::Box {
                style: "open".to_string(),
                title: vec![],
                blocks: self.item(b, level),
            },
            Kind::Listing | Kind::Literal => Out::Code {
                lang: (b.attr("1") == Some("source"))
                    .then(|| b.attr("2").map(str::to_string))
                    .flatten()
                    .or_else(|| b.attr("language").map(str::to_string)),
                text: b.source.clone(),
                title: self.runs(&b.title),
            },
            Kind::Table => self.table(b),
            Kind::TableRow | Kind::TableCell => return None,
            Kind::Image => self.image(b),
            Kind::BlockMacro => self.block_macro(b)?,
            Kind::Admonition => {
                let mut blocks = vec![];
                if !b.content.is_empty() {
                    blocks.push(Out::Para { runs: self.text(b) });
                }
                blocks.extend(self.blocks(&b.children, level));
                Out::Admonition {
                    label: admonition_label(b.attr("1").or(b.attr("style")).unwrap_or("NOTE")),
                    blocks,
                }
            }
            Kind::Quote | Kind::Example | Kind::Sidebar | Kind::Open | Kind::Other => {
                let mut blocks = vec![];
                if !b.content.is_empty() {
                    blocks.push(Out::Para { runs: self.text(b) });
                }
                blocks.extend(self.blocks(&b.children, level));
                if blocks.is_empty() && b.source.is_empty() {
                    return None;
                }
                if blocks.is_empty() {
                    return Some(Out::Code {
                        lang: None,
                        text: b.source.clone(),
                        title: vec![],
                    });
                }
                let style = match b.kind {
                    Kind::Quote => "quote",
                    Kind::Example => "example",
                    Kind::Sidebar => "sidebar",
                    _ => "open",
                };
                Out::Box {
                    style: style.to_string(),
                    title: self.runs(&b.title),
                    blocks,
                }
            }
            Kind::ThematicBreak => Out::Hr,
            Kind::PageBreak => Out::Pagebreak,
        })
    }

    /// リストの項目の文と子のブロック。
    fn item(&mut self, item: &Block, level: usize) -> Vec<Out> {
        let mut out = vec![];
        if !item.content.is_empty() {
            out.push(Out::Para {
                runs: self.text(item),
            });
        }
        out.extend(self.blocks(&item.children, level));
        out
    }

    fn table(&mut self, b: &Block) -> Out {
        let rows: Vec<Vec<Vec<Out>>> = b
            .children
            .iter()
            .filter(|r| r.kind == Kind::TableRow)
            .map(|r| {
                r.children
                    .iter()
                    .map(|c| {
                        let mut blocks = if c.children.is_empty() {
                            vec![Out::Para { runs: self.text(c) }]
                        } else {
                            self.blocks(&c.children, 1)
                        };
                        breakable(&mut blocks);
                        blocks
                    })
                    .collect()
            })
            .collect();
        let count = rows.iter().map(Vec::len).max().unwrap_or(1);
        Out::Table {
            cols: columns(b.attr("cols"), count),
            header: self.has_header(b),
            rows,
            title: self.runs(&b.title),
        }
    }

    /// 表に見出しの行があるか。`options` に `header` があるか、最初の行が 1 行に書かれ、次の行が空のとき。
    fn has_header(&self, b: &Block) -> bool {
        let options = b
            .attributes
            .iter()
            .filter(|(n, _)| n == "options" || n == "opts")
            .map(|(_, v)| v.as_str())
            .chain(b.attributes.iter().filter_map(|(_, v)| v.strip_prefix('%')))
            .collect::<Vec<_>>()
            .join(",");
        if options.contains("noheader") {
            return false;
        }
        if options.contains("header") {
            return true;
        }
        let Some(first) = b.children.first() else {
            return false;
        };
        if first.start.0 != first.end.0 {
            return false;
        }
        self.doc_source
            .lines()
            .nth(first.end.0 as usize)
            .is_some_and(|l| l.trim().is_empty())
    }

    fn image(&mut self, b: &Block) -> Out {
        let target = b.target.clone().unwrap_or_default();
        let title = self.runs(&b.title);
        let alt = b.attr("1").unwrap_or(&target).to_string();
        if target.contains("://") {
            return Out::Note {
                text: alt,
                place: target,
            };
        }
        let path = resolve(&self.doc, &target);
        let call = ViewCall::Image {
            document: self.doc.clone(),
            start: b.start,
            end: b.end,
            path: path.clone(),
            attributes: b.attributes.clone(),
        };
        match self.source.view(call) {
            Ok(Some(f)) => self.fragment(f, path, title),
            Err(e) => Out::Error {
                text: e,
                place: path,
            },
            Ok(None) => match self.source.read(&path) {
                Some(data) if is_image(&path) => {
                    let ext = path.rsplit('.').next().unwrap_or("png").to_lowercase();
                    let src = self.add_file(&ext, data);
                    Out::Image { src, title }
                }
                _ => Out::Note {
                    text: alt,
                    place: path,
                },
            },
        }
    }

    fn block_macro(&mut self, b: &Block) -> Option<Out> {
        let name = b.macro_name.clone().unwrap_or_default();
        let target = b.target.clone().unwrap_or_default();
        let place = format!("{name}::{target}");
        let call = ViewCall::BlockMacro {
            document: self.doc.clone(),
            start: b.start,
            end: b.end,
            name,
            target,
            attributes: b.attributes.clone(),
        };
        match self.source.view(call) {
            Ok(Some(f)) => Some(self.fragment(f, place, self.runs(&b.title))),
            Ok(None) => None,
            Err(e) => Some(Out::Error { text: e, place }),
        }
    }

    // owldex-impl: plugins.pdf.plugin-views
    fn fragment(&mut self, f: Fragment, place: String, title: Vec<OutRun>) -> Out {
        match f {
            Fragment::Diagram(svg) => {
                let svg = crate::svg::for_pdf(&svg);
                let src = self.add_file("svg", svg.into_bytes());
                Out::Diagram { src, title }
            }
            Fragment::Table(table) => Out::Vtable { table, title },
            Fragment::Unsupported => Out::Note {
                text: "この表示は UI で見る".to_string(),
                place,
            },
        }
    }

    fn add_file(&mut self, ext: &str, data: Vec<u8>) -> String {
        let path = format!("/files/{}.{ext}", self.files.len());
        self.files.push((path.clone(), data));
        path
    }

    // owldex-impl: plugins.pdf.footnotes
    /// ブロックの文に、脚注を付いた位置で挟んだもの。
    fn text(&self, b: &Block) -> Vec<OutRun> {
        let mut out = self.raw_runs(&b.content);
        for (after, body) in b.footnotes.iter().rev() {
            let note = OutRun {
                note: Some(self.runs(body)),
                ..OutRun::default()
            };
            out.insert((*after).min(out.len()), note);
        }
        join_lines(&mut out);
        out
    }

    fn runs(&self, runs: &[Run]) -> Vec<OutRun> {
        let mut out = self.raw_runs(runs);
        join_lines(&mut out);
        out
    }

    fn raw_runs(&self, runs: &[Run]) -> Vec<OutRun> {
        runs.iter()
            .map(|r| {
                let (url, label) = match &r.link {
                    Some(Link::Url(u)) => (Some(u.clone()), None),
                    Some(Link::Xref(path, anchor)) => {
                        let target = match anchor {
                            Some(a) => format!("{path}#{a}"),
                            None => path.clone(),
                        };
                        (None, self.labels.contains(&target).then_some(target))
                    }
                    None => (None, None),
                };
                OutRun {
                    s: r.text.clone(),
                    b: r.strong,
                    i: r.emphasis,
                    c: r.code,
                    m: r.mark,
                    sup: r.superscript,
                    sub: r.subscript,
                    brk: false,
                    url,
                    label,
                    note: None,
                }
            })
            .collect()
    }
}

/// 表のセルの段落の中のコードを、区切りの字の後ろで折り返してよいものにする。
fn breakable(blocks: &mut [Out]) {
    for b in blocks {
        if let Out::Para { runs } = b {
            for r in runs.iter_mut().filter(|r| r.c) {
                r.brk = true;
            }
        }
    }
}

/// 段落の中の改行を、前後が日本語の字なら詰め、そうでなければ空白にする。
fn join_lines(runs: &mut [OutRun]) {
    let mut prev: Option<char> = None;
    for i in 0..runs.len() {
        if runs[i].c {
            prev = runs[i].s.chars().last().or(prev);
            continue;
        }
        let chars: Vec<char> = runs[i].s.chars().collect();
        let mut out = String::new();
        for (j, &c) in chars.iter().enumerate() {
            if c == '\n' {
                let before = if j == 0 { prev } else { Some(chars[j - 1]) };
                let after = chars.get(j + 1).copied().or_else(|| {
                    runs.get(i + 1..)
                        .and_then(|rest| rest.iter().find_map(|r| r.s.chars().next()))
                });
                if !(before.is_some_and(wide) || after.is_some_and(wide)) {
                    out.push(' ');
                }
            } else {
                out.push(c);
            }
        }
        prev = chars.last().copied().or(prev);
        runs[i].s = out;
    }
}

/// 日本語の字か、全角の記号か。
fn wide(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 節の見出しは書かれたままの文字列なので、`` ` `` で囲んだところをコードにする。
fn heading_runs(title: &[Run]) -> Vec<OutRun> {
    let text: String = title.iter().map(|r| r.text.as_str()).collect();
    text.split('`')
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| OutRun {
            s: s.to_string(),
            c: i % 2 == 1,
            ..OutRun::default()
        })
        .collect()
}

fn admonition_label(style: &str) -> String {
    match style.to_uppercase().as_str() {
        "TIP" => "ヒント",
        "IMPORTANT" => "重要",
        "WARNING" => "警告",
        "CAUTION" => "注意",
        _ => "注",
    }
    .to_string()
}

/// `cols` の比。指定がないか読めなければ、どの列も同じ幅にする。
fn columns(cols: Option<&str>, count: usize) -> Vec<u32> {
    let mut out = vec![];
    if let Some(spec) = cols {
        let spec = spec.trim_matches('"');
        if let Ok(n) = spec.trim().parse::<usize>() {
            return vec![1; n.max(1)];
        }
        for part in spec.split([',', ';']) {
            let (repeat, rest) = match part.split_once('*') {
                Some((n, rest)) => (n.trim().parse::<usize>().unwrap_or(1), rest),
                None => (1, part),
            };
            let digits: String = rest
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(char::is_ascii_digit)
                .collect();
            let w = digits.parse::<u32>().unwrap_or(1).max(1);
            out.extend(std::iter::repeat_n(w, repeat));
        }
    }
    if out.is_empty() {
        out = vec![1; count.max(1)];
    }
    out
}

fn is_image(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp"
    )
}

/// 文書 `doc` から書かれた対象を、worktree の直下からのパスにする。
fn resolve(doc: &str, target: &str) -> String {
    let dir = doc.rsplit_once('/').map_or("", |(d, _)| d);
    normalize(&format!("{dir}/{target}")).unwrap_or_else(|| target.to_string())
}

/// 標準の部品の数値を、列に決めた小数の桁数で示す。
pub fn number(n: f64, decimals: u8) -> String {
    format!("{n:.*}", decimals as usize)
}

/// 千以上の数値を、K（千）、M（百万）、G（十億）を付けて縮める。UI の標準の部品の表と同じ示し方にする。
/// 縮めたときは 10 未満を小数 1 桁、それ以上を整数に丸めて示し、丸めて 1000 に届くときは 1 つ上の単位にする。
pub fn compact_number(n: f64, decimals: u8) -> String {
    let sign = if n < 0.0 { "-" } else { "" };
    let a = n.abs();
    if a < 1000.0 {
        return number(n, decimals);
    }
    let units = [(1e9, "G"), (1e6, "M"), (1e3, "K")];
    let mut i = units.iter().position(|(u, _)| a >= *u).unwrap_or(2);
    loop {
        let (u, s) = units[i];
        let v = a / u;
        let text = if v < 10.0 {
            format!("{v:.1}")
        } else {
            format!("{v:.0}")
        };
        if text == "1000" && i > 0 {
            i -= 1;
            continue;
        }
        let text = text.strip_suffix(".0").unwrap_or(&text).to_string();
        return format!("{sign}{text}{s}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 見出しから_asciidoctor_と同じ_id_を作る() {
        assert_eq!(auto_id("ほかのプラグインの表示"), "_ほかのプラグインの表示");
        assert_eq!(auto_id("Claude Code との統合"), "_claude_code_との統合");
        assert_eq!(auto_id("`host` の口"), "_host_の口");
    }

    #[test]
    fn cols_の比を読む() {
        assert_eq!(columns(Some("1,3"), 2), vec![1, 3]);
        assert_eq!(columns(Some("1,1,3"), 3), vec![1, 1, 3]);
        assert_eq!(columns(Some("3*"), 3), vec![1, 1, 1]);
        assert_eq!(columns(Some("<1,2a"), 2), vec![1, 2]);
        assert_eq!(columns(Some("3"), 1), vec![1, 1, 1]);
        assert_eq!(columns(None, 2), vec![1, 1]);
    }

    #[test]
    fn 改行は前後が日本語なら詰める() {
        let mut runs = vec![
            OutRun {
                s: "日本語\nの文\nEnglish\nwords".to_string(),
                ..OutRun::default()
            },
            OutRun {
                s: "\n".to_string(),
                ..OutRun::default()
            },
            OutRun {
                s: "次".to_string(),
                ..OutRun::default()
            },
        ];
        join_lines(&mut runs);
        assert_eq!(runs[0].s, "日本語の文English words");
        assert_eq!(runs[1].s, "");
    }
}
