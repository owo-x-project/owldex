//! メモリの上の索引。要件の表、逆引きの表、コードからの参照の一覧を持ち、ファイルごとに作り直す。

use std::collections::{BTreeMap, BTreeSet};

use owldex_model::{
    Document, Pos, Workspace,
    code_refs::{CodeRef, CodeRefs},
    paths::{Target, target_of},
    split_place, tree,
};

use crate::{
    normalize::{Normalized, fold, normalize},
    query::{Query, Term, UnitKind, strip_specs},
};

/// 結果の単位（文書、節、要件）の 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub kind: UnitKind,
    /// 文書の `docs/specs/` からのパス。
    pub path: String,
    /// 要件の ID。要件のときだけある。
    pub id: Option<String>,
    /// 文書のタイトル、節の見出し、要件の見出し。
    pub title: String,
    /// 文書の頭、節の見出しの行、要件の項目の行。
    pub start: Pos,
    /// 単位の最後の文字。
    pub end: Pos,
    /// 文書の中身の中のバイトの範囲。節は見出しの前の `[#id]` などの行を含む。
    range: (usize, usize),
}

/// 要件の表の 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequirementEntry {
    pub id: String,
    pub heading: String,
    /// 本文の AsciiDoc のソース。
    pub body: String,
    /// 要件を書いた文書の `docs/specs/` からのパス。
    pub path: String,
    pub start: Pos,
    pub end: Pos,
}

/// 正本の中で、ほかの要件や文書を参照している箇所。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpecLocation {
    /// 参照を書いた文書の `docs/specs/` からのパス。
    pub path: String,
    pub pos: Pos,
}

/// 指定した要件や文書を参照している箇所。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct References {
    /// 正本の箇所。パスと位置の順。
    pub specs: Vec<SpecLocation>,
    /// コードからの参照。パスと位置の順。
    pub code: Vec<CodeRef>,
}

/// 本文の語が見つかった所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// 正規化する前の元の文書での、最初の文字。
    pub start: Pos,
    /// 正規化する前の元の文書での、最後の文字。
    pub end: Pos,
    /// 語の全体と一致したか。
    pub whole_word: bool,
}

/// 検索の結果の 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub unit: Unit,
    /// 本文の語が見つかった所。位置の順。
    pub matches: Vec<Match>,
}

/// 参照の先。`docs/specs/` からのパスとアンカー。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Key {
    path: String,
    anchor: Option<String>,
}

/// 1 つの文書から作ったもの。
#[derive(Clone, Debug, PartialEq, Eq)]
struct DocEntry {
    source: String,
    /// 各行の先頭のバイトの位置。
    line_starts: Vec<usize>,
    norm: Normalized,
    units: Vec<Unit>,
    /// 文書の中の参照。バイトの位置、位置、先。
    refs: Vec<(usize, Pos, Key)>,
    /// 文書に書かれた要件の ID。
    requirements: Vec<String>,
}

/// 索引。正本とコードからの参照からいつでも作り直せるキャッシュで、ディスクに書かない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    docs: BTreeMap<String, DocEntry>,
    /// 要件の表。同じ ID が複数の文書にあれば、パスの順に並べる。
    requirements: BTreeMap<String, Vec<RequirementEntry>>,
    /// 逆引きの表の、正本の箇所の分。
    reverse: BTreeMap<Key, BTreeSet<SpecLocation>>,
    /// コードからの参照の一覧。ファイルごと。
    code_files: BTreeMap<String, Vec<CodeRef>>,
    /// 逆引きの表の、コードからの参照の分。要件の ID ごと。
    code_by_id: BTreeMap<String, BTreeSet<CodeRef>>,
    /// 文書の置き場の名前。置き場の文書への参照だけを逆引きの表に入れる。
    places: BTreeSet<String>,
}

impl Index {
    /// 文書モデルから作る。コードからの参照は `set_code_refs` で後から渡す。
    pub fn build(ws: &Workspace) -> Self {
        let mut index = Self {
            places: ws.places.iter().map(|p| p.name.clone()).collect(),
            ..Self::default()
        };
        for doc in ws.documents.iter().chain(ws.place_documents()) {
            index.update_document(doc);
        }
        index
    }

    /// 1 つの文書の分だけ作り直す。
    pub fn update_document(&mut self, doc: &Document) {
        self.remove_document(&doc.path);
        // 置き場の文書は正本ではないので、要件を持たない。
        let requirements = if split_place(&doc.path).is_some() {
            vec![]
        } else {
            tree::build(doc, &[]).requirements
        };
        let entry = doc_entry(doc, &requirements, &self.places);
        for r in &requirements {
            let list = self.requirements.entry(r.id.clone()).or_default();
            list.push(RequirementEntry {
                id: r.id.clone(),
                heading: r.heading.clone(),
                body: r.body.clone(),
                path: doc.path.clone(),
                start: r.start,
                end: r.end,
            });
            list.sort_by(|a, b| (&a.path, a.start).cmp(&(&b.path, b.start)));
        }
        for (_, pos, key) in &entry.refs {
            self.reverse
                .entry(key.clone())
                .or_default()
                .insert(SpecLocation {
                    path: doc.path.clone(),
                    pos: *pos,
                });
        }
        self.docs.insert(doc.path.clone(), entry);
    }

    /// 消えた文書の分を除く。
    pub fn remove_document(&mut self, path: &str) {
        let Some(old) = self.docs.remove(path) else {
            return;
        };
        for id in &old.requirements {
            if let Some(list) = self.requirements.get_mut(id) {
                list.retain(|r| r.path != path);
                if list.is_empty() {
                    self.requirements.remove(id);
                }
            }
        }
        for (_, _, key) in &old.refs {
            if let Some(set) = self.reverse.get_mut(key) {
                set.retain(|l| l.path != path);
                if set.is_empty() {
                    self.reverse.remove(key);
                }
            }
        }
    }

    /// コードからの参照の一覧をすべて入れ替える。
    pub fn set_code_refs(&mut self, refs: &CodeRefs) {
        self.code_files.clear();
        self.code_by_id.clear();
        for r in refs.iter() {
            self.code_files
                .entry(r.path.clone())
                .or_default()
                .push(r.clone());
            self.code_by_id
                .entry(r.id.clone())
                .or_default()
                .insert(r.clone());
        }
    }

    /// 1 つのファイルのコードからの参照を入れ替える。空ならそのファイルを一覧から除く。
    pub fn update_code_file(&mut self, path: &str, refs: &[CodeRef]) {
        for old in self.code_files.remove(path).unwrap_or_default() {
            if let Some(set) = self.code_by_id.get_mut(&old.id) {
                set.remove(&old);
                if set.is_empty() {
                    self.code_by_id.remove(&old.id);
                }
            }
        }
        if refs.is_empty() {
            return;
        }
        for r in refs {
            self.code_by_id
                .entry(r.id.clone())
                .or_default()
                .insert(r.clone());
        }
        self.code_files.insert(path.to_string(), refs.to_vec());
    }

    /// 要件の表を ID で引く。
    pub fn requirement(&self, id: &str) -> &[RequirementEntry] {
        self.requirements.get(id).map_or(&[], Vec::as_slice)
    }

    /// 1 つのファイルのコードからの参照。
    pub fn code_refs(&self, path: &str) -> &[CodeRef] {
        self.code_files.get(path).map_or(&[], Vec::as_slice)
    }

    /// 要件の ID か文書のパスを参照している箇所を、正本とコードの両方から返す。
    pub fn references(&self, target: &str) -> References {
        let target = RefTarget::new(self, target);
        let mut locations = BTreeSet::new();
        if let Some(doc) = &target.doc {
            let first = Key {
                path: doc.clone(),
                anchor: None,
            };
            for (_, set) in self
                .reverse
                .range(first..)
                .take_while(|(k, _)| &k.path == doc)
            {
                locations.extend(set.iter().cloned());
            }
        } else if let Some(anchor) = &target.anchor {
            // 未定義の ID は、従来どおりどの文書のアンカーにも一致させる。
            for (key, set) in &self.reverse {
                if key.anchor.as_ref() == Some(anchor) {
                    locations.extend(set.iter().cloned());
                }
            }
        } else {
            for key in &target.keys {
                if let Some(set) = self.reverse.get(key) {
                    locations.extend(set.iter().cloned());
                }
            }
        }
        let specs = locations.into_iter().collect();
        let code = target
            .ids
            .iter()
            .filter_map(|id| self.code_by_id.get(id))
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        References { specs, code }
    }

    /// 条件に合う単位を返す。`worktree:` の条件はここでは見ない（`search_worktrees` が見る）。
    /// 本文の語を含む条件では、すべての語が語の全体と一致したものを先に並べ、
    /// ほかは文書のパス、位置の順に並べる。
    pub fn search(&self, query: &Query) -> Vec<Hit> {
        let mut hits = self.ranked(query);
        hits.sort_by_key(|(partial, _)| *partial);
        hits.into_iter().map(|(_, h)| h).collect()
    }

    /// 条件に合う単位を、文書のパスと位置の順に、語の全体と一致しなかった語の数と組にして返す。
    fn ranked(&self, query: &Query) -> Vec<(usize, Hit)> {
        let positive: Vec<String> = query.texts(false).map(fold).collect();
        let negative: Vec<String> = query.texts(true).map(fold).collect();
        let positive: Vec<&str> = positive
            .iter()
            .map(String::as_str)
            .filter(|t| !t.is_empty())
            .collect();
        let negative: Vec<&str> = negative
            .iter()
            .map(String::as_str)
            .filter(|t| !t.is_empty())
            .collect();
        let targets: BTreeMap<&str, RefTarget> = query
            .conditions
            .iter()
            .filter_map(|c| match &c.term {
                Term::Refs(t) => Some((t.as_str(), RefTarget::new(self, t))),
                _ => None,
            })
            .collect();

        let mut hits: Vec<(usize, Hit)> = vec![];
        // owldex-impl: search.places
        for (path, entry) in &self.docs {
            let (place, within) = match split_place(path) {
                Some((place, rel)) => (place, rel),
                None => ("specs", path.as_str()),
            };
            let path_ok = query.conditions.iter().all(|c| match &c.term {
                Term::Under(p) => under(path, within, p) != c.negated,
                Term::In(name) => (place == name) != c.negated,
                _ => true,
            });
            if !path_ok {
                continue;
            }
            let found: Vec<Vec<Occurrence>> =
                positive.iter().map(|t| entry.occurrences(t)).collect();
            let excluded: Vec<Vec<Occurrence>> =
                negative.iter().map(|t| entry.occurrences(t)).collect();
            for unit in &entry.units {
                let inside = |o: &Occurrence| o.start >= unit.range.0 && o.end <= unit.range.1;
                if !found.iter().all(|occ| occ.iter().any(inside))
                    || excluded.iter().any(|occ| occ.iter().any(inside))
                {
                    continue;
                }
                let ok = query.conditions.iter().all(|c| {
                    let holds = match &c.term {
                        Term::Kind(k) => unit.kind == *k,
                        Term::Refs(t) => entry.refs.iter().any(|(b, _, key)| {
                            *b >= unit.range.0
                                && *b < unit.range.1
                                && targets[t.as_str()].matches(key)
                        }),
                        Term::Has(kind) => unit.id.as_ref().is_some_and(|id| {
                            self.code_by_id
                                .get(id)
                                .is_some_and(|s| s.iter().any(|r| r.kind == *kind))
                        }),
                        Term::Text(_) | Term::Under(_) | Term::In(_) | Term::Worktree(_) => {
                            return true;
                        }
                    };
                    holds != c.negated
                });
                if !ok {
                    continue;
                }
                let mut matches: Vec<&Occurrence> =
                    found.iter().flatten().filter(|o| inside(o)).collect();
                matches.sort_by_key(|o| (o.start, o.end));
                matches.dedup_by_key(|o| (o.start, o.end));
                let partial = found
                    .iter()
                    .filter(|occ| !occ.iter().any(|o| inside(o) && o.whole_word))
                    .count();
                hits.push((
                    partial,
                    Hit {
                        unit: unit.clone(),
                        matches: matches
                            .into_iter()
                            .map(|o| Match {
                                start: entry.pos(o.start),
                                end: entry.pos(entry.last_char(o.end)),
                                whole_word: o.whole_word,
                            })
                            .collect(),
                    },
                ));
            }
        }
        hits
    }
}

/// `under:` の値 `p` に合うか。`p` が `../<置き場>/…`（worktree の直下から `docs/<置き場>/…` と書いたもの）なら
/// その置き場の中だけを見る。ほかは、正本なら `docs/specs/` から、置き場の文書なら置き場から数えたパスで見る。
fn under(path: &str, within: &str, p: &str) -> bool {
    if p.starts_with("../") {
        return path.starts_with(p);
    }
    within.starts_with(p)
}

/// 複数の worktree の索引から、`worktree:` の条件で選んだものを探す。
/// `current` は今の worktree の名前。結果は worktree の名前と組にする。
pub fn search_worktrees<'a, I: std::borrow::Borrow<Index>>(
    indexes: &'a BTreeMap<String, I>,
    current: &'a str,
    query: &Query,
) -> Vec<(&'a str, Hit)> {
    let names = query.worktrees(current, indexes.keys().map(String::as_str));
    let mut hits: Vec<(usize, &str, Hit)> = vec![];
    for name in names {
        let Some(index) = indexes.get(name) else {
            continue;
        };
        hits.extend(
            index
                .borrow()
                .ranked(query)
                .into_iter()
                .map(|(partial, hit)| (partial, name, hit)),
        );
    }
    hits.sort_by_key(|(p, _, _)| *p);
    hits.into_iter().map(|(_, n, h)| (n, h)).collect()
}

/// `refs:` の先。
struct RefTarget {
    /// 文書のパス。指定したものが文書なら。
    doc: Option<String>,
    /// 要件の ID の参照の先。
    keys: BTreeSet<Key>,
    /// アンカーだけで合わせる ID。要件の表にない ID なら。
    anchor: Option<String>,
    /// コードからの参照で見る要件の ID。
    ids: BTreeSet<String>,
}

impl RefTarget {
    fn new(index: &Index, target: &str) -> Self {
        let target = strip_specs(target);
        let target: &str = &target;
        if target.contains('/') || target.ends_with(".adoc") {
            let ids = index
                .docs
                .get(target)
                .map(|d| d.requirements.iter().cloned().collect())
                .unwrap_or_default();
            return Self {
                doc: Some(target.to_string()),
                keys: BTreeSet::new(),
                anchor: None,
                ids,
            };
        }
        let keys: BTreeSet<Key> = index
            .requirement(target)
            .iter()
            .map(|r| Key {
                path: r.path.clone(),
                anchor: Some(target.to_string()),
            })
            .collect();
        Self {
            doc: None,
            anchor: keys.is_empty().then(|| target.to_string()),
            keys,
            ids: BTreeSet::from([target.to_string()]),
        }
    }

    fn matches(&self, key: &Key) -> bool {
        if let Some(doc) = &self.doc {
            return &key.path == doc;
        }
        self.keys.contains(key) || self.anchor.is_some() && key.anchor == self.anchor
    }
}

/// 語が見つかった所。元の文書の中のバイトの範囲。
#[derive(Clone, Copy, Debug)]
struct Occurrence {
    start: usize,
    end: usize,
    whole_word: bool,
}

impl DocEntry {
    fn occurrences(&self, term: &str) -> Vec<Occurrence> {
        self.norm
            .text
            .match_indices(term)
            .map(|(i, m)| {
                let (start, end) = self.norm.original(i, i + m.len());
                let before = self.source[..start].chars().next_back();
                let after = self.source[end..].chars().next();
                Occurrence {
                    start,
                    end,
                    whole_word: !before.is_some_and(is_word_char)
                        && !after.is_some_and(is_word_char),
                }
            })
            .collect()
    }

    /// バイトの位置を行と桁にする。
    fn pos(&self, byte: usize) -> Pos {
        let line = self.line_starts.partition_point(|s| *s <= byte);
        let start = self.line_starts[line - 1];
        Pos::new(line, self.source[start..byte].chars().count() + 1)
    }

    /// 範囲の終わりのバイトの位置から、最後の文字の先頭の位置。
    fn last_char(&self, end: usize) -> usize {
        self.source[..end]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    /// 行の先頭のバイトの位置。行は 1 から数える。
    fn line_start(&self, line: usize) -> usize {
        self.line_starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(self.source.len())
    }

    /// 行と桁をバイトの位置にする。
    fn byte(&self, pos: Pos) -> usize {
        let start = self.line_start(pos.line);
        self.source[start..]
            .char_indices()
            .nth(pos.col.saturating_sub(1))
            .map_or(self.source.len(), |(i, _)| start + i)
    }

    /// 範囲の終わりの空白と空行を除いた、終わりのバイトの位置。
    fn content_end(&self, range: (usize, usize)) -> usize {
        range.0 + self.source[range.0..range.1].trim_end().len()
    }

    /// 行の終わり（改行を含む）のバイトの位置。
    fn line_end(&self, line: usize) -> usize {
        self.line_start(line + 1)
    }
}

/// 空白で語を区切る言語の、語をなす文字か。日本語、中国語、韓国語の文字は、
/// 語の区切りがないので、語をなす文字に数えない。
fn is_word_char(c: char) -> bool {
    (c.is_alphanumeric() || c == '_') && !is_cjk(c)
}

fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{1100}'..='\u{11ff}'
        | '\u{2e80}'..='\u{2fdf}'
        | '\u{3000}'..='\u{30ff}'
        | '\u{3130}'..='\u{318f}'
        | '\u{31f0}'..='\u{31ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{a960}'..='\u{a97f}'
        | '\u{ac00}'..='\u{d7ff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff66}'..='\u{ffdc}'
        | '\u{20000}'..='\u{3134f}')
}

fn doc_entry(
    doc: &Document,
    requirements: &[tree::Requirement],
    places: &BTreeSet<String>,
) -> DocEntry {
    let source = doc.source.clone();
    let mut line_starts = vec![0];
    line_starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
    if line_starts.last() == Some(&source.len()) && !source.is_empty() {
        line_starts.pop();
    }
    let mut entry = DocEntry {
        norm: normalize(&source),
        source,
        line_starts,
        units: vec![],
        refs: vec![],
        requirements: vec![],
    };
    let last_line = entry.line_starts.len();
    let whole = (0, entry.source.len());
    entry.units.push(Unit {
        kind: UnitKind::Document,
        path: doc.path.clone(),
        id: None,
        title: doc
            .title
            .as_ref()
            .map(|(t, _)| t.clone())
            .unwrap_or_default(),
        start: Pos::new(1, 1),
        end: entry.pos(entry.last_char(entry.content_end(whole))),
        range: whole,
    });

    let mut parts: Vec<Unit> = vec![];
    for (i, s) in doc.sections.iter().enumerate() {
        let end_line = doc.sections[i + 1..]
            .iter()
            .find(|n| n.level <= s.level)
            .map_or(last_line, |n| n.start_line - 1);
        let range = (
            entry.line_start(s.start_line),
            entry.line_end(end_line).max(entry.line_start(s.start_line)),
        );
        parts.push(Unit {
            kind: UnitKind::Section,
            path: doc.path.clone(),
            id: None,
            title: s.title.clone(),
            start: s.pos,
            end: entry.pos(entry.last_char(entry.content_end(range))),
            range,
        });
    }
    for r in requirements {
        let start = entry.byte(r.start);
        let end = entry.byte(r.end)
            + entry.source[entry.byte(r.end)..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        entry.requirements.push(r.id.clone());
        parts.push(Unit {
            kind: UnitKind::Requirement,
            path: doc.path.clone(),
            id: Some(r.id.clone()),
            title: r.heading.clone(),
            start: r.start,
            end: r.end,
            range: (start, end.max(start)),
        });
    }
    parts.sort_by_key(|u| (u.start, u.kind));
    entry.units.extend(parts);

    for r in &doc.references {
        let key = match target_of(doc, r) {
            Target::Spec { path, anchor } => Key { path, anchor },
            Target::SameDocument(anchor) => Key {
                path: doc.path.clone(),
                anchor: Some(anchor),
            },
            // 置き場の文書への参照も逆引きできるようにする。
            Target::Outside(path)
                if split_place(&path).is_some_and(|(place, _)| places.contains(place)) =>
            {
                Key {
                    path,
                    anchor: r.split_target().1.map(str::to_string),
                }
            }
            Target::Outside(_) | Target::External => continue,
        };
        entry.refs.push((entry.byte(r.pos), r.pos, key));
    }
    entry
}
