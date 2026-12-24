//! 要件を指すコードが、比べる相手の版から変わったかを調べる。UI の差分と MCP の `changes` が使う。

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
};

use owldex_model::code_refs::{CodeRefKind, CodeRefs, scan_text};
use serde::{Deserialize, Serialize};

use crate::repo;

/// 比べる相手の版。
pub enum Old<'a> {
    /// git のコミット。
    Commit(&'a str),
    /// ほかの worktree の直下と、そのコードからの参照。
    Worktree(&'a Path, &'a CodeRefs),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Same,
    Changed,
    /// 比べる相手の版にあった印が、今はない。行と桁は 0 とする。
    Gone,
    /// submodule の中なので比べない。
    Unknown,
}

/// 要件を指す印 1 つと、その範囲が変わったか。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub test: bool,
    pub state: State,
}

/// 要件の ID から、それを指す印の並び。
pub type Places = BTreeMap<String, Vec<Place>>;

/// 1 つの印。行、桁、テストか、ID。
type Mark = (usize, usize, bool, String);

/// 間に空行しかない印を 1 つにまとめ、その印の並びと、次の印の前までの中身を返す。印の行は中身に含めない。
fn spans(text: &str) -> Vec<(Vec<Mark>, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut groups: Vec<Vec<Mark>> = vec![];
    for (pos, kind, id) in scan_text(text) {
        let mark = (pos.line, pos.col, kind == CodeRefKind::Test, id);
        match groups.last_mut() {
            Some(g)
                if g.last().is_some_and(|m| {
                    let between = lines.get(m.0..pos.line - 1).unwrap_or_default();
                    between.iter().all(|l| l.trim().is_empty())
                }) =>
            {
                g.push(mark)
            }
            _ => groups.push(vec![mark]),
        }
    }
    let starts: Vec<usize> = groups.iter().map(|g| g[0].0).collect();
    groups
        .into_iter()
        .enumerate()
        .map(|(i, g)| {
            let from = g.last().map_or(0, |m| m.0);
            let to = starts.get(i + 1).map_or(lines.len(), |next| next - 1);
            let body = lines.get(from..to).unwrap_or_default().join("\n");
            (g, body.trim().to_string())
        })
        .collect()
}

fn read(root: &Path, path: &str) -> Option<String> {
    let bytes = std::fs::read(root.join(path)).ok()?;
    Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// 要件を指すすべての印について、その範囲が `old` の版から変わったかを調べる。
///
/// 範囲の中身が比べる相手の版のどこかの範囲と同じなら、変わっていないとする。
/// 印の ID を書き換えただけのときと、ファイルを移しただけのときを、変更に数えないためである。
// owldex-impl: search.changes
pub fn places(root: &Path, code: &CodeRefs, old: &Old) -> Places {
    let now: BTreeSet<String> = code.iter().map(|r| r.path.clone()).collect();
    let (changed, old_texts): (BTreeSet<String>, Vec<(String, String)>) = match old {
        Old::Commit(rev) => {
            let changed = repo::changed_files(root, rev);
            let texts = repo::files_with(root, rev, &["owldex-test:", "owldex-impl:"])
                .iter()
                // コードからの参照は `docs/` の外だけで拾う。
                .filter(|p| changed.contains(*p) && !p.starts_with("docs/"))
                .filter_map(|p| Some((p.clone(), repo::show(root, rev, p)?)))
                .collect();
            (changed, texts)
        }
        Old::Worktree(other, refs) => {
            let paths: BTreeSet<String> = refs
                .iter()
                .map(|r| r.path.clone())
                .chain(now.iter().cloned())
                .collect();
            let mut changed = BTreeSet::new();
            let mut texts = vec![];
            for p in paths {
                if repo::in_submodule(root, &p) || repo::in_submodule(other, &p) {
                    continue;
                }
                let was = read(other, &p);
                if was != read(root, &p) {
                    texts.extend(was.map(|t| (p.clone(), t)));
                    changed.insert(p);
                }
            }
            (changed, texts)
        }
    };
    let old_spans: Vec<(String, Vec<Mark>, String)> = old_texts
        .iter()
        .flat_map(|(p, t)| spans(t).into_iter().map(|(m, body)| (p.clone(), m, body)))
        .collect();
    let known: HashSet<&str> = old_spans.iter().map(|(_, _, b)| b.as_str()).collect();
    let mut out = Places::new();
    // 今ある印の、ファイルごとの数と、範囲の中身。
    let mut count: BTreeMap<(String, String, bool), usize> = BTreeMap::new();
    let mut bodies: HashSet<(String, bool, String)> = HashSet::new();
    for path in now {
        let submodule = repo::in_submodule(root, &path);
        let Some(text) = read(root, &path) else {
            continue;
        };
        for (marks, body) in spans(&text) {
            let state = if submodule {
                State::Unknown
            } else if !changed.contains(&path) || known.contains(body.as_str()) {
                State::Same
            } else {
                State::Changed
            };
            for (line, col, test, id) in marks {
                *count.entry((path.clone(), id.clone(), test)).or_default() += 1;
                bodies.insert((id.clone(), test, body.clone()));
                out.entry(id).or_default().push(Place {
                    path: path.clone(),
                    line,
                    col,
                    test,
                    state,
                });
            }
        }
    }
    // ファイルの中で減った印のうち、中身ごとほかのファイルに移ったものでなければ、消えたとする。
    let mut before: BTreeMap<(String, String, bool), usize> = BTreeMap::new();
    for (path, marks, _) in &old_spans {
        for (_, _, test, id) in marks {
            *before.entry((path.clone(), id.clone(), *test)).or_default() += 1;
        }
    }
    for (path, marks, body) in old_spans {
        for (_, _, test, id) in marks {
            let key = (path.clone(), id.clone(), test);
            let fewer = before.get(&key) > count.get(&key).or(Some(&0));
            if fewer && !bodies.contains(&(id.clone(), test, body.clone())) {
                // 同じファイルの同じ印は、1 回だけ示す。
                before.remove(&key);
                out.entry(id).or_default().push(Place {
                    path: path.clone(),
                    line: 0,
                    col: 0,
                    test,
                    state: State::Gone,
                });
            }
        }
    }
    out
}

/// 要件を指す印が、今はないか。
pub fn unmarked(places: &[Place]) -> bool {
    places.iter().all(|p| p.state == State::Gone)
}

/// 変わった要件を指すコードが、比べられた範囲ではどれも変わっていないか。
pub fn all_same(places: &[Place]) -> bool {
    places.iter().any(|p| p.state == State::Same)
        && places
            .iter()
            .all(|p| matches!(p.state, State::Same | State::Unknown))
}

/// 比べる相手を決めないときの、既定のブランチから分かれたコミットと、そのブランチの名前。
pub fn fork_point(root: &Path) -> Option<(String, String)> {
    [
        "origin/HEAD",
        "origin/main",
        "origin/master",
        "main",
        "master",
    ]
    .iter()
    .find_map(|b| Some((repo::merge_base(root, b)?, b.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 印を書いた行。この文字列がこのリポジトリの検査に拾われないよう、組み立てる。
    fn mark(kind: &str, id: &str) -> String {
        format!("// owldex-{kind}: {id}")
    }

    #[test]
    fn 範囲は次の印の前までとし_続けて並んだ印は同じ範囲を持つ() {
        let text = format!(
            "use x;\n{}\n\n{}\nfn a() {{}}\n\n{}\nfn b() {{}}\n",
            mark("impl", "a.one"),
            mark("test", "a.two"),
            mark("impl", "a.three")
        );
        let found = spans(&text);
        assert_eq!(found.len(), 2);
        let ids: Vec<&str> = found[0].0.iter().map(|m| m.3.as_str()).collect();
        assert_eq!(ids, ["a.one", "a.two"]);
        assert_eq!(found[0].1, "fn a() {}");
        assert_eq!(found[1].1, "fn b() {}");
        // 最後の行の印には、中身がない。
        assert_eq!(spans(&mark("impl", "a.one"))[0].1, "");
    }

    #[test]
    fn 比べられない所しかなければ_変わっていないとは言わない() {
        let place = |state| Place {
            path: "a".into(),
            line: 1,
            col: 1,
            test: true,
            state,
        };
        assert!(all_same(&[place(State::Same), place(State::Unknown)]));
        assert!(!all_same(&[place(State::Same), place(State::Changed)]));
        assert!(!all_same(&[place(State::Same), place(State::Gone)]));
        assert!(!all_same(&[place(State::Unknown)]));
        assert!(!all_same(&[]));
    }
}
