//! プラグインに渡す文書の木。asciidoc-parser の型に合わせず、決まった種類のブロックと、
//! 平らにした文の一続きで表す。

use std::{cell::RefCell, collections::BTreeMap};

use asciidoc_parser::{
    Document as AdocDocument, HasSpan, Span,
    blocks::{
        Block as AdocBlock, BreakType, CompoundDelimitedContext, FindBlocks, IsBlock,
        ListItemMarker, ListType, MediaType, SimpleBlockStyle, TableCellContent,
    },
    content::Content,
    inlines::{CharRef, InlineNode, RefVariant, StyleVariant},
};

use crate::{
    Document, Pos, Reference, ReferenceKind,
    paths::{Target, normalize, target_of},
};

/// ブロックの種類。列挙にないものは `Other`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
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

/// 文の書式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub strong: bool,
    pub emphasis: bool,
    pub code: bool,
    pub mark: bool,
    pub superscript: bool,
    pub subscript: bool,
}

/// リンクの先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Url(String),
    /// xref の対象を、worktree の直下からのパスとアンカーにしたもの
    Xref(String, Option<String>),
}

/// 同じ書式とリンクの先が続く文字列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineRun {
    pub text: String,
    pub style: InlineStyle,
    pub link: Option<Link>,
}

/// 文に付いた脚注。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footnote {
    /// `content` の先頭から何個目の一続きの後ろに付くか
    pub after: usize,
    pub body: Vec<InlineRun>,
}

/// 1 つのブロック。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub start: Pos,
    pub end: Pos,
    pub id: Option<String>,
    pub title: Vec<InlineRun>,
    pub term: Vec<InlineRun>,
    pub attributes: Vec<(String, String)>,
    pub content: Vec<InlineRun>,
    /// `content` に付いた脚注。付いた順に並べる
    pub footnotes: Vec<Footnote>,
    pub source: String,
    pub macro_name: Option<String>,
    pub target: Option<String>,
    pub children: Vec<Block>,
}

impl Block {
    fn new(kind: BlockKind, start: Pos, end: Pos) -> Self {
        Self {
            kind,
            start,
            end,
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
}

/// 要件（行頭が `[[<ID>]]` の説明リストの項目）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    pub heading: String,
    /// 本文の AsciiDoc のソース
    pub body: String,
    /// 要件を書いた文書の、worktree の直下からのパス
    pub path: String,
    pub start: Pos,
    pub end: Pos,
}

/// 文書を読み直して作った木と要件。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub blocks: Vec<Block>,
    pub requirements: Vec<Requirement>,
}

/// 文書の木を作る。`macros` はプラグインが登録したブロックのマクロの名前。
pub fn build(doc: &Document, macros: &[String]) -> Tree {
    let mut parser = crate::parse::parser(&doc.path, doc.include_root.as_deref());
    let adoc = parser.parse(&doc.source);
    let mut b = Builder {
        adoc: &adoc,
        doc,
        macros,
        requirements: vec![],
        footnotes: RefCell::default(),
    };
    let blocks = b.children(adoc.child_blocks());
    let requirements = b.requirements;
    Tree {
        blocks,
        requirements,
    }
}

/// `docs/specs/` からの相対パスを、worktree の直下からのパスにする。
fn worktree_path(spec_path: &str) -> String {
    if spec_path.is_empty() {
        "docs/specs".to_string()
    } else {
        format!("docs/specs/{spec_path}")
    }
}

/// 1 行の段落から読んだブロックのマクロ。
struct MacroCall {
    name: String,
    target: String,
    attributes: Vec<(String, String)>,
}

struct Builder<'a, 'src> {
    adoc: &'a AdocDocument<'src>,
    doc: &'a Document,
    macros: &'a [String],
    requirements: Vec<Requirement>,
    /// 名前の付いた脚注の中身。`footnote:<名前>[]` で同じ脚注を指せる
    footnotes: RefCell<BTreeMap<String, Vec<InlineRun>>>,
}

impl<'a, 'src> Builder<'a, 'src> {
    /// 元の文書での位置。include で取り込んだ所なら `None`。
    fn origin(&self, span: Span<'_>) -> Option<Pos> {
        let o = self.adoc.origin_of(span);
        if o.file.is_some() {
            return None;
        }
        Some(Pos::new(o.line, o.col.unwrap_or(1)))
    }

    /// 元の文書での範囲。include で取り込んだ所なら `None`。
    fn range(&self, span: Span<'_>) -> Option<(Pos, Pos)> {
        let o = self.adoc.origin_of(span);
        if o.file.is_some() {
            return None;
        }
        let start = Pos::new(o.line, o.col.unwrap_or(1));
        let data = span.data().trim_end_matches(['\n', '\r']);
        let mut lines = data.split('\n');
        let first = lines.next().unwrap_or("");
        let end = match lines.next_back() {
            Some(last) => Pos::new(
                start.line + data.matches('\n').count(),
                last.chars().count().max(1),
            ),
            None => Pos::new(start.line, start.col + first.chars().count().max(1) - 1),
        };
        Some((start, end))
    }

    fn children<'b>(&mut self, blocks: impl Iterator<Item = &'b AdocBlock<'b>>) -> Vec<Block>
    where
        'src: 'b,
    {
        let mut out = vec![];
        for block in blocks {
            // 前書きは列挙にないので、中のブロックを親に並べる。
            if let AdocBlock::Preamble(p) = block {
                out.extend(self.children(p.child_blocks()));
                continue;
            }
            if let Some(b) = self.block(block) {
                out.push(b);
            }
        }
        out
    }

    fn block<'b>(&mut self, block: &'b AdocBlock<'b>) -> Option<Block>
    where
        'src: 'b,
    {
        let (start, end) = self.range(block.span())?;
        let kind = match block {
            AdocBlock::Section(_) => BlockKind::Section,
            AdocBlock::Simple(s) => match s.style() {
                SimpleBlockStyle::Paragraph => BlockKind::Paragraph,
                SimpleBlockStyle::Literal => BlockKind::Literal,
                SimpleBlockStyle::Listing | SimpleBlockStyle::Source => BlockKind::Listing,
            },
            AdocBlock::Media(m) => match m.type_() {
                MediaType::Image => BlockKind::Image,
                _ => BlockKind::Other,
            },
            AdocBlock::List(l) => match l.type_() {
                ListType::Unordered => BlockKind::UnorderedList,
                ListType::Ordered => BlockKind::OrderedList,
                ListType::Description => BlockKind::DescriptionList,
                ListType::Callout => BlockKind::Other,
            },
            AdocBlock::ListItem(item) => match item.list_item_marker() {
                ListItemMarker::DefinedTerm { .. } => BlockKind::DescriptionItem,
                _ => BlockKind::ListItem,
            },
            AdocBlock::RawDelimited(_) => match block.resolved_context().as_ref() {
                "listing" => BlockKind::Listing,
                "literal" => BlockKind::Literal,
                _ => BlockKind::Other,
            },
            AdocBlock::CompoundDelimited(c) => match c.context_kind() {
                CompoundDelimitedContext::Example => BlockKind::Example,
                CompoundDelimitedContext::Open => BlockKind::Open,
                CompoundDelimitedContext::Sidebar => BlockKind::Sidebar,
            },
            AdocBlock::Admonition(_) => BlockKind::Admonition,
            AdocBlock::Quote(_) => BlockKind::Quote,
            AdocBlock::Table(_) => BlockKind::Table,
            AdocBlock::Break(b) => match b.type_() {
                BreakType::Thematic => BlockKind::ThematicBreak,
                BreakType::Page => BlockKind::PageBreak,
            },
            _ => BlockKind::Other,
        };
        let mut out = Block::new(kind, start, end);
        // 自動で付いたセクションの ID は渡さず、`[[id]]` や `[#id]` で明示したものだけを渡す。
        let explicit =
            block.anchor().is_some() || block.attrlist().is_some_and(|a| a.id().is_some());
        if explicit {
            out.id = block.id().map(str::to_string);
        }
        if let Some(attrlist) = block.attrlist() {
            for (i, attr) in attrlist.attributes().enumerate() {
                let name = attr
                    .name()
                    .map_or_else(|| (i + 1).to_string(), str::to_string);
                out.attributes.push((name, attr.value().to_string()));
            }
        }
        if let AdocBlock::Section(s) = block {
            // 見出しの文の構造はパーサーが出さないので、書かれたままを 1 つの一続きにする。
            out.title = vec![InlineRun {
                text: s.section_title_source().data().trim().to_string(),
                style: InlineStyle::default(),
                link: None,
            }];
        } else if let Some(title) = block.title_content() {
            out.title = self.runs_of(title);
        }

        match block {
            AdocBlock::Simple(s) => match kind {
                BlockKind::Paragraph => {
                    self.fill(&mut out, s.content().inlines());
                    let raw = s.content().original().data();
                    if let Some(call) = self.block_macro(raw) {
                        out.kind = BlockKind::BlockMacro;
                        out.content.clear();
                        out.footnotes.clear();
                        out.macro_name = Some(call.name);
                        out.target = Some(call.target);
                        out.attributes = call.attributes;
                    }
                }
                _ => out.source = s.content().original().data().to_string(),
            },
            AdocBlock::RawDelimited(r) => out.source = r.content().original().data().to_string(),
            AdocBlock::Media(m) => {
                out.target = m.target().map(|t| t.data().to_string());
            }
            AdocBlock::ListItem(item) => {
                if let ListItemMarker::DefinedTerm { term, source, .. } = item.list_item_marker() {
                    out.term = self.runs_of(&term);
                    self.requirement(item.span(), source, &out);
                }
                if let Some(inlines) = block.inlines() {
                    self.fill(&mut out, inlines);
                }
                out.children = self.children(item.child_blocks());
            }
            AdocBlock::Admonition(a) => {
                if let Some(content) = a.content() {
                    self.fill(&mut out, content.inlines());
                }
                out.children = self.children(block.child_blocks());
            }
            AdocBlock::Table(t) => {
                let rows = t
                    .header_row()
                    .into_iter()
                    .chain(t.body_rows())
                    .chain(t.footer_row());
                for row in rows {
                    let cells: Vec<Block> = row
                        .cells()
                        .iter()
                        .filter_map(|cell| {
                            let (s, e) = self.range(cell.span())?;
                            let mut c = Block::new(BlockKind::TableCell, s, e);
                            match cell.content() {
                                TableCellContent::Simple(content) => {
                                    self.fill(&mut c, content.inlines());
                                }
                                TableCellContent::AsciiDoc(doc) => {
                                    c.children = self.children(doc.blocks().iter());
                                }
                            }
                            Some(c)
                        })
                        .collect();
                    let (Some(first), Some(last)) = (cells.first(), cells.last()) else {
                        continue;
                    };
                    let mut r = Block::new(BlockKind::TableRow, first.start, last.end);
                    r.children = cells;
                    out.children.push(r);
                }
            }
            _ => {
                if let Some(inlines) = block.inlines() {
                    self.fill(&mut out, inlines);
                }
                out.children = self.children(block.child_blocks());
            }
        }
        Some(out)
    }

    /// 文書モデルが要件とした説明リストの項目なら、見出しと本文を添えて記録する。
    /// どの項目を要件とするかは、本体の検査と同じく文書モデルの判断に従う。
    fn requirement(&mut self, item: Span<'_>, source: Span<'_>, block: &Block) {
        let Some(pos) = self.origin(source) else {
            return;
        };
        let Some((id, _)) = self.doc.requirements().find(|(_, e)| e.pos == pos) else {
            return;
        };
        let heading: String = block.term.iter().map(|r| r.text.as_str()).collect();
        let data = item.data();
        let skip = (source.byte_offset() + source.data().len()).saturating_sub(item.byte_offset());
        let body = data.get(skip..).unwrap_or("").trim().to_string();
        self.requirements.push(Requirement {
            id: id.to_string(),
            heading: heading.trim().to_string(),
            body,
            path: worktree_path(&self.doc.path),
            start: block.start,
            end: block.end,
        });
    }

    /// 1 行だけの段落が、登録されたブロックのマクロ `<名前>::<対象>[<属性>]` か。
    fn block_macro(&self, raw: &str) -> Option<MacroCall> {
        let line = raw.trim();
        if line.contains('\n') {
            return None;
        }
        let (name, rest) = line.split_once("::")?;
        if !self.macros.iter().any(|m| m == name) {
            return None;
        }
        let (target, attrs) = rest.split_once('[')?;
        let attrs = attrs.strip_suffix(']')?;
        if target.contains(char::is_whitespace) {
            return None;
        }
        Some(MacroCall {
            name: name.to_string(),
            target: target.to_string(),
            attributes: parse_attrlist(attrs),
        })
    }

    fn runs_of(&self, content: &Content<'_>) -> Vec<InlineRun> {
        self.runs(content.inlines())
    }

    /// 見出しなどの、脚注を持たない文。脚注は除く。
    fn runs(&self, nodes: &[InlineNode<'_>]) -> Vec<InlineRun> {
        let mut out = Runs::default();
        self.flatten(nodes, InlineStyle::default(), None, &mut out);
        out.finish().0
    }

    /// ブロックの文と、その脚注を入れる。
    fn fill(&self, block: &mut Block, nodes: &[InlineNode<'_>]) {
        let mut out = Runs::default();
        self.flatten(nodes, InlineStyle::default(), None, &mut out);
        (block.content, block.footnotes) = out.finish();
    }

    fn flatten(
        &self,
        nodes: &[InlineNode<'_>],
        style: InlineStyle,
        link: Option<&Link>,
        out: &mut Runs,
    ) {
        for node in nodes {
            match node {
                InlineNode::Text { value, .. } => push(out, value, style, link),
                InlineNode::Raw { value, .. } => push(out, value, style, link),
                InlineNode::CharRef { value, .. } => match value {
                    CharRef::Special(c) => push(out, &c.to_string(), style, link),
                    CharRef::Replacement(s) => push(out, s, style, link),
                    CharRef::Entity(e) => push(out, e, style, link),
                },
                InlineNode::LineBreak { .. } => push(out, "\n", style, link),
                InlineNode::Styled(s) => {
                    let mut st = style;
                    let (open, close) = match s.variant {
                        StyleVariant::Strong => {
                            st.strong = true;
                            ("", "")
                        }
                        StyleVariant::Emphasis => {
                            st.emphasis = true;
                            ("", "")
                        }
                        StyleVariant::Code => {
                            st.code = true;
                            ("", "")
                        }
                        StyleVariant::Mark => {
                            st.mark = true;
                            ("", "")
                        }
                        StyleVariant::Superscript => {
                            st.superscript = true;
                            ("", "")
                        }
                        StyleVariant::Subscript => {
                            st.subscript = true;
                            ("", "")
                        }
                        StyleVariant::DoubleQuote => ("\u{201c}", "\u{201d}"),
                        StyleVariant::SingleQuote => ("\u{2018}", "\u{2019}"),
                        StyleVariant::Unquoted => ("", ""),
                    };
                    push(out, open, style, link);
                    self.flatten(&s.children, st, link, out);
                    push(out, close, style, link);
                }
                InlineNode::Ref(r) => {
                    let target = unescape(&r.target);
                    let to = match r.variant {
                        RefVariant::Link => Link::Url(target.clone()),
                        RefVariant::Xref => self.xref(&target),
                    };
                    if r.children.is_empty() {
                        push(out, &target, style, Some(&to));
                    } else {
                        self.flatten(&r.children, style, Some(&to), out);
                    }
                }
                InlineNode::Footnote(f) => {
                    let id = f.id.as_ref().map(ToString::to_string);
                    let body = if f.is_reference {
                        id.and_then(|id| self.footnotes.borrow().get(&id).cloned())
                            .unwrap_or_default()
                    } else {
                        let body = self.runs(&f.children);
                        if let Some(id) = id {
                            self.footnotes.borrow_mut().insert(id, body.clone());
                        }
                        body
                    };
                    if !body.is_empty() {
                        out.footnote(body);
                    }
                }
                _ => {}
            }
        }
    }

    /// xref の対象を、本体の検査と同じ解釈で、worktree の直下からのパスとアンカーにする。
    fn xref(&self, target: &str) -> Link {
        let r = Reference {
            kind: ReferenceKind::Xref,
            target: target.to_string(),
            pos: Pos::default(),
        };
        match target_of(self.doc, &r) {
            Target::SameDocument(anchor) => Link::Xref(worktree_path(&self.doc.path), Some(anchor)),
            Target::Spec { path, anchor } => Link::Xref(worktree_path(&path), anchor),
            Target::Outside(p) => Link::Xref(normalize("docs/specs", &p).unwrap_or(p), None),
            Target::External => Link::Url(target.to_string()),
        }
    }
}

/// 集めている途中の、文の一続きと脚注。
#[derive(Default)]
struct Runs {
    runs: Vec<InlineRun>,
    footnotes: Vec<Footnote>,
}

impl Runs {
    /// 脚注を、今の文の終わりに付ける。
    fn footnote(&mut self, body: Vec<InlineRun>) {
        self.footnotes.push(Footnote {
            after: self.runs.len(),
            body,
        });
    }

    fn finish(self) -> (Vec<InlineRun>, Vec<Footnote>) {
        (self.runs, self.footnotes)
    }
}

/// 前と同じ書式とリンクなら、前の一続きにつなぐ。脚注の前後はつながない。
fn push(out: &mut Runs, text: &str, style: InlineStyle, link: Option<&Link>) {
    if text.is_empty() {
        return;
    }
    let noted = out
        .footnotes
        .last()
        .is_some_and(|f| f.after == out.runs.len());
    if !noted
        && let Some(last) = out.runs.last_mut()
        && last.style == style
        && last.link.as_ref() == link
    {
        last.text.push_str(text);
        return;
    }
    out.runs.push(InlineRun {
        text: text.to_string(),
        style,
        link: link.cloned(),
    });
}

/// パーサーが HTML の文字参照にした対象を元に戻す。
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// 属性リストを読む。名前のない属性は、位置の番号（1 から）を名前にする。
pub fn parse_attrlist(s: &str) -> Vec<(String, String)> {
    let mut items = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => {
                quote = None;
                cur.push(c);
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                cur.push(c);
            }
            (None, ',') => items.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() || !items.is_empty() {
        items.push(cur);
    }
    let unquote = |v: &str| {
        let v = v.trim();
        for q in ['"', '\''] {
            if let Some(inner) = v.strip_prefix(q).and_then(|x| x.strip_suffix(q)) {
                return inner.to_string();
            }
        }
        v.to_string()
    };
    items
        .iter()
        .enumerate()
        .map(|(i, item)| match item.split_once('=') {
            Some((k, v))
                if !k.trim().is_empty()
                    && k.trim()
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '-' || c == '_') =>
            {
                (k.trim().to_string(), unquote(v))
            }
            _ => ((i + 1).to_string(), unquote(item)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 脚注は付いた位置と中身を添えて_文の一続きから分ける() {
        let source = "= A\n\n上限は 30 秒footnote:a[https://e.com/x_y#z[題], https://e.com/b[B]]とする。次もfootnote:a[]。\n\n|===\n|中footnote:[注]\n|===\n";
        let doc = crate::parse::parse_document("index.adoc", source.to_string());
        let tree = build(&doc, &[]);
        let p = &tree.blocks[0];
        let texts: Vec<&str> = p.content.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["上限は 30 秒", "とする。次も", "。"]);
        assert_eq!(
            p.footnotes.iter().map(|f| f.after).collect::<Vec<_>>(),
            [1, 2]
        );
        let body: Vec<(&str, Option<Link>)> = p.footnotes[0]
            .body
            .iter()
            .map(|r| (r.text.as_str(), r.link.clone()))
            .collect();
        assert_eq!(
            body,
            [
                ("題", Some(Link::Url("https://e.com/x_y#z".to_string()))),
                (", ", None),
                ("B", Some(Link::Url("https://e.com/b".to_string()))),
            ]
        );
        assert_eq!(p.footnotes[0].body, p.footnotes[1].body);
        let cell = &tree.blocks[1].children[0].children[0];
        assert_eq!(cell.footnotes[0].body[0].text, "注");
    }

    #[test]
    fn 属性リストを名前と位置で読む() {
        assert_eq!(
            parse_attrlist(r#"api, width=100, title="a, b""#),
            vec![
                ("1".to_string(), "api".to_string()),
                ("width".to_string(), "100".to_string()),
                ("title".to_string(), "a, b".to_string()),
            ]
        );
        assert_eq!(parse_attrlist(""), vec![]);
    }
}
