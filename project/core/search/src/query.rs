//! 検索の条件。UI の検索欄の 1 行の文字列と、MCP の `search` の引数の両方から作る。

use std::str::FromStr;

use owldex_model::code_refs::CodeRefKind;
use serde::Deserialize;

/// 結果の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitKind {
    Document,
    Section,
    Requirement,
}

impl UnitKind {
    pub fn name(self) -> &'static str {
        match self {
            UnitKind::Document => "document",
            UnitKind::Section => "section",
            UnitKind::Requirement => "requirement",
        }
    }
}

impl FromStr for UnitKind {
    type Err = QueryError;
    fn from_str(s: &str) -> Result<Self, QueryError> {
        match s {
            "requirement" => Ok(UnitKind::Requirement),
            "section" => Ok(UnitKind::Section),
            "document" => Ok(UnitKind::Document),
            _ => Err(QueryError::UnknownValue {
                key: "kind",
                value: s.to_string(),
            }),
        }
    }
}

/// 1 つの条件の中身。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Term {
    /// 本文に部分一致で含む語。
    Text(String),
    /// 結果の単位。
    Kind(UnitKind),
    /// ノードのパス（`docs/specs/` から）の前方一致。
    Under(String),
    /// 指定した要件の ID か文書のパスを参照している。
    Refs(String),
    /// テストか実装のコードから参照されている要件。
    Has(CodeRefKind),
    /// 正本（`specs`）か、文書の置き場の名前。
    In(String),
    /// 探す worktree の名前。
    Worktree(String),
}

/// 否定できる 1 つの条件。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Condition {
    /// 合うものを除く条件か。
    pub negated: bool,
    pub term: Term,
}

/// すべてを AND で組み合わせた条件。
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Args")]
pub struct Query {
    /// 条件。並びは意味を持たないので、決まった順にそろえてある。
    pub conditions: Vec<Condition>,
}

/// 条件を読めないときの誤り。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QueryError {
    #[error("{key}: に {value} は指定できない")]
    UnknownValue { key: &'static str, value: String },
    #[error("{key}: の値がない")]
    EmptyValue { key: &'static str },
    #[error("not の中に not は書けない")]
    NestedNot,
}

impl Query {
    pub fn new(mut conditions: Vec<Condition>) -> Self {
        conditions.sort();
        conditions.dedup();
        Self { conditions }
    }

    /// UI の検索欄の 1 行を読む。条件は空白で区切り、`-` を付けたものは除き、
    /// `"…"` は空白を含む語句とする。条件の名前のない語は本文の語とする。
    pub fn parse(line: &str) -> Result<Self, QueryError> {
        let mut conditions = vec![];
        for (negated, token) in tokens(line) {
            let term = match token {
                Token::Phrase(p) => Term::Text(p),
                Token::Word(w) => match w.split_once(':') {
                    Some((key, value)) => match term(key, value)? {
                        Some(t) => t,
                        None => Term::Text(w),
                    },
                    None => Term::Text(w),
                },
                Token::Keyed(key, value) => match term(&key, &value)? {
                    Some(t) => t,
                    None => Term::Text(format!("{key}:{value}")),
                },
            };
            if matches!(&term, Term::Text(t) if t.is_empty()) {
                continue;
            }
            conditions.push(Condition { negated, term });
        }
        Ok(Self::new(conditions))
    }

    /// 本文の語。`negated` で除く語か含む語かを選ぶ。
    pub fn texts(&self, negated: bool) -> impl Iterator<Item = &str> {
        self.conditions.iter().filter_map(move |c| match &c.term {
            Term::Text(t) if c.negated == negated => Some(t.as_str()),
            _ => None,
        })
    }

    /// 探す worktree を選ぶ。`worktree:` がなければ今の worktree とし、
    /// 除く `worktree:` に合うものを除く。
    pub fn worktrees<'a>(
        &self,
        current: &'a str,
        available: impl IntoIterator<Item = &'a str>,
    ) -> Vec<&'a str> {
        let named: Vec<(bool, &str)> = self
            .conditions
            .iter()
            .filter_map(|c| match &c.term {
                Term::Worktree(w) => Some((c.negated, w.as_str())),
                _ => None,
            })
            .collect();
        let candidates: Vec<&str> = if named.iter().any(|(neg, _)| !neg) {
            available.into_iter().collect()
        } else {
            vec![current]
        };
        candidates
            .into_iter()
            .filter(|w| named.iter().all(|(neg, name)| (name == w) != *neg))
            .collect()
    }
}

impl FromStr for Query {
    type Err = QueryError;
    fn from_str(s: &str) -> Result<Self, QueryError> {
        Query::parse(s)
    }
}

/// 名前と値から条件を作る。知らない名前なら `None`。
fn term(key: &str, value: &str) -> Result<Option<Term>, QueryError> {
    let key: &'static str = match key {
        "kind" => "kind",
        "under" => "under",
        "refs" => "refs",
        "has" => "has",
        "in" => "in",
        "worktree" => "worktree",
        _ => return Ok(None),
    };
    if value.is_empty() {
        return Err(QueryError::EmptyValue { key });
    }
    Ok(Some(match key {
        "kind" => Term::Kind(value.parse()?),
        "under" => Term::Under(strip_specs(value).to_string()),
        "refs" => Term::Refs(strip_specs(value).to_string()),
        "in" => Term::In(value.trim_matches('/').to_string()),
        "has" => Term::Has(match value {
            "test" => CodeRefKind::Test,
            "impl" => CodeRefKind::Impl,
            _ => {
                return Err(QueryError::UnknownValue {
                    key,
                    value: value.to_string(),
                });
            }
        }),
        _ => Term::Worktree(value.to_string()),
    }))
}

/// worktree の直下からのパスで書かれていれば、`docs/specs/` からのパスにする。
/// 置き場のパス（`docs/<置き場>/…`）は `../<置き場>/…` にする。
pub(crate) fn strip_specs(path: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = path.strip_prefix("docs/specs/") {
        return rest.into();
    }
    match path.strip_prefix("docs/") {
        Some(rest) if !rest.is_empty() && rest != "specs" => format!("../{rest}").into(),
        _ => path.into(),
    }
}

enum Token {
    Word(String),
    Phrase(String),
    /// `名前:"値"`
    Keyed(String, String),
}

fn tokens(line: &str) -> Vec<(bool, Token)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let negated = chars[i] == '-' && chars.get(i + 1).is_some_and(|c| !c.is_whitespace());
        if negated {
            i += 1;
        }
        if chars[i] == '"' {
            let (phrase, next) = quoted(&chars, i + 1);
            out.push((negated, Token::Phrase(phrase)));
            i = next;
            continue;
        }
        let start = i;
        let mut keyed = None;
        while i < chars.len() && !chars[i].is_whitespace() {
            if chars[i] == ':' && chars.get(i + 1) == Some(&'"') {
                let key: String = chars[start..i].iter().collect();
                let (value, next) = quoted(&chars, i + 2);
                keyed = Some(Token::Keyed(key, value));
                i = next;
                break;
            }
            i += 1;
        }
        let token = keyed.unwrap_or_else(|| Token::Word(chars[start..i].iter().collect()));
        out.push((negated, token));
    }
    out
}

/// `"` の次から閉じの `"` までを読む。閉じがなければ行の終わりまで。
fn quoted(chars: &[char], from: usize) -> (String, usize) {
    let end = chars[from.min(chars.len())..]
        .iter()
        .position(|c| *c == '"')
        .map_or(chars.len(), |p| from + p);
    let text = chars[from.min(end)..end].iter().collect();
    (text, end + 1)
}

/// MCP の `search` の引数。条件ごとの引数に、1 つの値か値の並びを書く。
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default)]
    text: Option<Many>,
    #[serde(default)]
    kind: Option<Many>,
    #[serde(default)]
    under: Option<Many>,
    #[serde(default)]
    refs: Option<Many>,
    #[serde(default)]
    has: Option<Many>,
    #[serde(default)]
    r#in: Option<Many>,
    #[serde(default)]
    worktree: Option<Many>,
    #[serde(default)]
    not: Option<Box<Args>>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Many {
    One(String),
    Many(Vec<String>),
}

impl Many {
    fn values(self) -> Vec<String> {
        match self {
            Many::One(v) => vec![v],
            Many::Many(v) => v,
        }
    }
}

impl Args {
    fn push(self, negated: bool, out: &mut Vec<Condition>) -> Result<(), QueryError> {
        let fields = [
            ("text", self.text),
            ("kind", self.kind),
            ("under", self.under),
            ("refs", self.refs),
            ("has", self.has),
            ("in", self.r#in),
            ("worktree", self.worktree),
        ];
        for (key, values) in fields {
            for value in values.map(Many::values).unwrap_or_default() {
                let term = if key == "text" {
                    if value.is_empty() {
                        continue;
                    }
                    Term::Text(value)
                } else {
                    term(key, &value)?.expect("引数の名前は知っている名前だけ")
                };
                out.push(Condition { negated, term });
            }
        }
        if let Some(not) = self.not {
            if negated {
                return Err(QueryError::NestedNot);
            }
            not.push(true, out)?;
        }
        Ok(())
    }
}

impl TryFrom<Args> for Query {
    type Error = QueryError;
    fn try_from(args: Args) -> Result<Self, QueryError> {
        let mut conditions = vec![];
        args.push(false, &mut conditions)?;
        Ok(Query::new(conditions))
    }
}
