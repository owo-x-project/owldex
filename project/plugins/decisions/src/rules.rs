//! 取捨選択の記録の `about` と `id` の検査。wasm の外でも確かめられるよう、host に頼らない。

use std::collections::BTreeMap;

/// 取捨選択の記録を置くディレクトリ。worktree の直下からのパス。
pub const DECISIONS_DIR: &str = "docs/decisions";

/// 正本の文書のディレクトリ。worktree の直下からのパス。
pub const SPECS_DIR: &str = "docs/specs";

/// 検査の規則の名前と説明。manifest でもこの一覧を申告する。
pub const RULES: [(&str, &str); 2] = [
    (
        "about-target",
        "about の指す文書が docs/specs/ にあり、# の後ろの ID がその文書にある",
    ),
    (
        "duplicate-id",
        "id が docs/decisions/ のすべての記録の中で一意である",
    ),
];

/// 正本の文書と ID を引く口。wasm では host に問い合わせ、テストでは手で作る。
pub trait Specs {
    /// worktree の直下からのパスの文書があるか。
    fn has_document(&self, path: &str) -> bool;
    /// その文書に ID があるか。
    fn has_id(&self, path: &str, id: &str) -> bool;
}

/// 見つけた問題。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub rule: &'static str,
    pub message: String,
}

/// 行の中で項目 `key` の値が始まる桁（文字の数で 1 から）。見つからなければ 1。
fn value_column(line: &str, key: &str) -> u32 {
    let key = format!("\"{key}\"");
    let Some(at) = line.find(&key) else {
        return 1;
    };
    let after = at + key.len();
    let Some(colon) = line[after..].find(':') else {
        return 1;
    };
    let rest = &line[after + colon + 1..];
    let value = after + colon + 1 + (rest.len() - rest.trim_start().len());
    line[..value].chars().count() as u32 + 1
}

/// `about` のパスを、worktree の直下からのパスにする。`docs/specs/` の外に出るものは `None`。
pub fn resolve(about_path: &str) -> Option<String> {
    if about_path.is_empty() || about_path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = vec![];
    for seg in about_path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            seg => parts.push(seg),
        }
    }
    (!parts.is_empty()).then(|| format!("{SPECS_DIR}/{}", parts.join("/")))
}

/// 1 行の記録の `about` を確かめ、問題があれば中身を返す。
fn check_line(line: &str, specs: &dyn Specs) -> Option<String> {
    let value: serde_json::Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(_) => return Some("行を JSON として読めず、`about` を確かめられない".to_string()),
    };
    let Some(about) = value.get("about").and_then(|a| a.as_str()) else {
        return Some("`about` を文字列で書いていない".to_string());
    };
    let (file, anchor) = match about.split_once('#') {
        Some((file, anchor)) => (file, Some(anchor)),
        None => (about, None),
    };
    let Some(resolved) = resolve(file) else {
        return Some(format!(
            "`about` の `{about}` は、`docs/specs/` からの相対パスで文書を指す"
        ));
    };
    if !specs.has_document(&resolved) {
        return Some(format!("`about` の指す文書 `{resolved}` がない"));
    }
    match anchor {
        Some("") => Some(format!("`about` の `{about}` の `#` の後ろに ID がない")),
        Some(anchor) if !specs.has_id(&resolved, anchor) => {
            Some(format!("ID `{anchor}` が `{resolved}` にない"))
        }
        _ => None,
    }
}

/// `docs/decisions/` の下の `.jsonl` を検査する。`files` は worktree の直下からのパスと中身の組。
pub fn check(files: &[(String, String)], specs: &dyn Specs) -> Vec<Finding> {
    let mut out = vec![];
    // id ごとに、最初に書かれた場所。ファイルの名前の順に読み、後から出たものを示す。
    let mut first: BTreeMap<String, (String, u32)> = BTreeMap::new();
    let mut files: Vec<&(String, String)> = files.iter().collect();
    files.sort();
    for (path, text) in files {
        if !path.ends_with(".jsonl") {
            continue;
        }
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            if let Some(message) = check_line(line, specs) {
                out.push(Finding {
                    path: path.clone(),
                    line: i as u32 + 1,
                    column: value_column(line, "about"),
                    rule: "about-target",
                    message,
                });
            }
            let id = serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(str::to_string));
            if let Some(id) = id {
                match first.get(&id) {
                    Some((at, at_line)) => out.push(Finding {
                        path: path.clone(),
                        line: i as u32 + 1,
                        column: value_column(line, "id"),
                        rule: "duplicate-id",
                        message: format!("id `{id}` は `{at}` の {at_line} 行目にもある"),
                    }),
                    None => {
                        first.insert(id, (path.clone(), i as u32 + 1));
                    }
                }
            }
        }
    }
    out.sort();
    out
}
