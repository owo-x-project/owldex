//! asciidoc-parser で 1 つの文書を読み、文書モデルの形にする。

use std::path::{Path, PathBuf};

use asciidoc_parser::{
    Document as AdocDocument, HasSpan, Parser, SafeMode, Span,
    attributes::Attrlist,
    blocks::{Block, FindBlocks, IsBlock, ListItemMarker, TableCellContent},
    content::Content,
    inlines::{InlineNode, RefVariant},
    parser::{IncludeContent, IncludeFileHandler, IncludeResolution},
    warnings::{WarningSeverity, WarningType},
};

use crate::{
    Attribute, Document, ListEntry, ParseWarning, Pos, Reference, ReferenceKind, Section,
    WarningKind,
};

/// 1 つの文書を読む。`path` は `docs/specs/` からの相対パス。include は展開しない。
pub fn parse_document(path: &str, source: String) -> Document {
    parse(path, source, None)
}

/// 1 つの文書を、`root`（worktree の直下）の中のファイルの include を展開して読む。
pub fn parse_document_in(root: &Path, path: &str, source: String) -> Document {
    parse(path, source, Some(root))
}

/// include を、文書のディレクトリからの相対で読む。読める範囲は worktree の中に限る。
#[derive(Debug)]
struct Includes {
    root: PathBuf,
    /// 文書のディレクトリ
    dir: PathBuf,
}

impl IncludeFileHandler for Includes {
    fn resolve_target<'src>(
        &self,
        source: Option<&str>,
        target: &str,
        _attrlist: &Attrlist<'src>,
        _parser: &Parser,
    ) -> IncludeResolution {
        // 入れ子の include は、取り込んだファイルのディレクトリからの相対で読む。
        let base = match source.map(Path::new) {
            Some(s) if s.is_absolute() => s.parent().map_or(self.dir.clone(), Path::to_path_buf),
            Some(s) => self.dir.join(s.parent().unwrap_or(Path::new(""))),
            None => self.dir.clone(),
        };
        let Ok(path) = base.join(target).canonicalize() else {
            return IncludeResolution::NotFound;
        };
        if !path.starts_with(&self.root) {
            return IncludeResolution::NotFound;
        }
        match std::fs::read(&path) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => {
                    IncludeResolution::Found(IncludeContent::new(text.replace("\r\n", "\n")))
                }
                Err(_) => IncludeResolution::NotDecodable,
            },
            Err(_) => IncludeResolution::NotReadable,
        }
    }
}

/// 文書 `path` を読むパーサー。`root` を渡せば、その worktree の中のファイルの include を展開する。
pub(crate) fn parser(path: &str, root: Option<&Path>) -> Parser {
    let parser = Parser::default();
    let Some(root) = root.and_then(|r| r.canonicalize().ok()) else {
        return parser;
    };
    let dir = root
        .join("docs/specs")
        .join(path)
        .parent()
        .map_or(root.clone(), Path::to_path_buf);
    parser
        .with_safe_mode(SafeMode::Safe)
        .with_include_file_handler(Includes { root, dir })
}

fn parse(path: &str, source: String, root: Option<&Path>) -> Document {
    // パーサーは CRLF の説明リストを読めないので、LF にそろえてから読む。
    let crlf = source.contains("\r\n");
    let source = if crlf {
        source.replace("\r\n", "\n")
    } else {
        source
    };
    let mut parser = parser(path, root);
    let adoc = parser.parse(&source);
    let mut doc = Document {
        path: path.to_string(),
        source,
        crlf,
        include_root: root.map(Path::to_path_buf),
        ..Default::default()
    };

    let header = adoc.header();
    if let (Some(title), Some(span)) = (header.title(), header.title_source()) {
        let pos = origin(&adoc, span).unwrap_or(Pos::new(span.line(), 1));
        doc.title = Some((title.to_string(), pos));
        doc.header_end_line = pos.line;
    }
    for attr in header.attributes() {
        let name = attr.name();
        let pos = origin(&adoc, *name).unwrap_or(Pos::new(name.line(), 1));
        doc.header_end_line = doc.header_end_line.max(pos.line);
        doc.attributes.push(Attribute {
            name: name.data().to_string(),
            value: attr
                .raw_value()
                .map(|v| v.data().to_string())
                .unwrap_or_default(),
            pos: Pos::new(pos.line, 1),
            in_body: false,
        });
    }

    for (span, what) in [
        (header.author_line().map(|a| a.span()), "作成者の行"),
        (header.revision_line().map(|r| r.span()), "版の行"),
    ] {
        if let Some(span) = span
            && let Some(pos) = origin(&adoc, span)
        {
            doc.header_lines
                .push((what.to_string(), Pos::new(pos.line, 1)));
        }
    }
    // 作成者の行と版の行は、頭が空行で終わっていないときに本文を読み違えたものもあるので、
    // 頭の終わりはタイトルと属性の行から決める。
    // 値を `\` で次の行に続けた属性は、続きの行までを文書の頭に含める。
    if doc.header_end_line > 0 {
        let lines: Vec<&str> = doc.source.lines().collect();
        while lines
            .get(doc.header_end_line - 1)
            .is_some_and(|l| l.ends_with(" \\"))
            && lines
                .get(doc.header_end_line)
                .is_some_and(|l| !l.trim().is_empty())
        {
            doc.header_end_line += 1;
        }
    }

    for w in adoc.warnings() {
        if w.severity != WarningSeverity::Warning {
            continue;
        }
        let pos = match &w.origin {
            Some(_) => continue,
            None => match origin(&adoc, w.source) {
                Some(pos) => pos,
                None => continue,
            },
        };
        let kind = match &w.warning {
            WarningType::DuplicateId(id) => WarningKind::DuplicateId(id.clone()),
            WarningType::PossibleInvalidReference(_) => WarningKind::UnresolvedReference,
            _ => WarningKind::Other,
        };
        doc.warnings.push(ParseWarning {
            message: w.warning.to_string(),
            pos,
            kind,
        });
    }

    let mut walker = Walker {
        adoc: &adoc,
        doc: &mut doc,
    };
    for block in adoc.descendant_blocks() {
        walker.block(block);
    }

    scan_includes(&mut doc);
    doc.anchors = adoc.catalog().ids().map(str::to_string).collect();
    doc.references.sort_by_key(|r| r.pos);
    doc.list_entries.sort_by_key(|e| e.pos);
    doc.sections.sort_by_key(|s| s.pos);
    let tops: Vec<(usize, String)> = doc
        .sections
        .iter()
        .filter(|s| s.level == 1)
        .map(|s| (s.pos.line, s.title.clone()))
        .collect();
    for entry in &mut doc.list_entries {
        entry.top_section = tops
            .iter()
            .rev()
            .find(|(line, _)| *line < entry.pos.line)
            .map(|(_, t)| t.clone());
    }
    doc
}

/// 元の文書での位置。include で取り込んだ所なら `None`。
fn origin(adoc: &AdocDocument<'_>, span: Span<'_>) -> Option<Pos> {
    let o = adoc.origin_of(span);
    if o.file.is_some() {
        return None;
    }
    Some(Pos::new(o.line, o.col.unwrap_or(1)))
}

struct Walker<'a, 'src> {
    adoc: &'a AdocDocument<'src>,
    doc: &'a mut Document,
}

impl Walker<'_, '_> {
    fn block(&mut self, block: &Block<'_>) {
        match block {
            Block::Section(s) => {
                // 見出しの前の `[#id]` などの行を含めず、見出しの行の位置を取る。
                if let Some(pos) = origin(self.adoc, s.section_title_source()) {
                    let pos = Pos::new(pos.line, 1);
                    let start_line = origin(self.adoc, block.span()).map_or(pos.line, |p| p.line);
                    self.doc.sections.push(Section {
                        level: s.level(),
                        title: s.section_title().to_string(),
                        pos,
                        start_line,
                    });
                }
            }
            Block::ListItem(item) => {
                if let ListItemMarker::DefinedTerm { term, source, .. } = item.list_item_marker()
                    && let Some(pos) = origin(self.adoc, source)
                {
                    let id = term
                        .inlines()
                        .iter()
                        .find(|n| !matches!(n, InlineNode::Text { value, .. } if value.trim().is_empty()))
                        .and_then(|n| match n {
                            InlineNode::Anchor(a) if a.location.line() == source.line() && a.location.col() == source.col() => {
                                Some(a.id.to_string())
                            }
                            _ => None,
                        });
                    self.doc.list_entries.push(ListEntry {
                        id,
                        pos,
                        top_section: None,
                    });
                    self.content(&term);
                }
            }
            Block::Media(m) => {
                if let Some(target) = m.target()
                    && let Some(pos) = origin(self.adoc, block.span())
                {
                    self.doc.references.push(Reference {
                        kind: ReferenceKind::Image,
                        target: target.data().to_string(),
                        pos,
                    });
                }
            }
            Block::DocumentAttribute(attr) => {
                let name = attr.name();
                if let Some(pos) = origin(self.adoc, *name) {
                    self.doc.attributes.push(Attribute {
                        name: name.data().to_string(),
                        value: attr
                            .raw_value()
                            .map(|v| v.data().to_string())
                            .unwrap_or_default(),
                        pos: Pos::new(pos.line, 1),
                        in_body: true,
                    });
                }
            }
            _ => {}
        }
        if let Some(title) = block.title_content() {
            self.content(title);
        }
        if let Some(inlines) = block.inlines() {
            self.inlines(inlines);
        }
        if let Block::Table(table) = block {
            let rows = table
                .header_row()
                .into_iter()
                .chain(table.body_rows())
                .chain(table.footer_row());
            for row in rows {
                for cell in row.cells() {
                    match cell.content() {
                        TableCellContent::Simple(content) => self.content(content),
                        TableCellContent::AsciiDoc(cell) => {
                            for b in cell.blocks() {
                                self.block(b);
                                for d in b.descendant_blocks() {
                                    self.block(d);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn content(&mut self, content: &Content<'_>) {
        self.inlines(content.inlines());
    }

    fn inlines(&mut self, nodes: &[InlineNode<'_>]) {
        for node in nodes {
            match node {
                InlineNode::Ref(r) => {
                    let target = unescape(&r.target);
                    let kind = match r.variant {
                        RefVariant::Xref => Some(ReferenceKind::Xref),
                        RefVariant::Link
                            if crate::paths::normalize(
                                &format!("docs/specs/{}", crate::parent(&self.doc.path)),
                                &target,
                            )
                            .is_ok_and(|p| {
                                p.starts_with("docs/shared/") || p.starts_with("docs/specs/")
                            }) && !target.starts_with('/')
                                && !target.starts_with('#')
                                && !target.contains(':') =>
                        {
                            Some(ReferenceKind::Link)
                        }
                        _ => None,
                    };
                    if let Some(kind) = kind
                        && let Some(pos) = origin(self.adoc, r.location)
                    {
                        self.doc.references.push(Reference { kind, target, pos });
                    }
                    self.inlines(&r.children);
                }
                InlineNode::Image(i) => {
                    if let Some(pos) = origin(self.adoc, i.location) {
                        self.doc.references.push(Reference {
                            kind: ReferenceKind::Image,
                            target: unescape(&i.target),
                            pos,
                        });
                    }
                }
                InlineNode::Styled(s) => self.inlines(&s.children),
                _ => {}
            }
        }
    }
}

/// パーサーが HTML の文字参照にした対象を元に戻す。
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// include の指定は前処理で行の単位に扱われるので、行を見て拾う。
fn scan_includes(doc: &mut Document) {
    let mut found = vec![];
    let mut comment: Option<&str> = None;
    let mut verbatim: Option<&str> = None;
    for (i, line) in doc.source.lines().enumerate() {
        let trimmed = line.trim_end();
        // リテラルやソースのブロックの中の `////` はコメントを開かない。include はそこでも処理される。
        if comment.is_none()
            && trimmed.len() >= 4
            && ['-', '.', '+']
                .iter()
                .any(|c| trimmed.chars().all(|x| x == *c))
        {
            match verbatim {
                Some(open) if open == trimmed => verbatim = None,
                None => verbatim = Some(trimmed),
                _ => {}
            }
        }
        // コメントのブロックの中の include は処理されない。
        if verbatim.is_none() && trimmed.len() >= 4 && trimmed.chars().all(|c| c == '/') {
            match comment {
                Some(open) if open == trimmed => comment = None,
                None => comment = Some(trimmed),
                _ => {}
            }
            continue;
        }
        if comment.is_some() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("include::")
            && let Some((target, _)) = rest.split_once('[')
        {
            found.push(Reference {
                kind: ReferenceKind::Include,
                target: target.to_string(),
                pos: Pos::new(i + 1, 1),
            });
        }
    }
    doc.references.extend(found);
}
