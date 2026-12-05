//! TOML を読み、問題を示す行を探す。読んだ値は位置を持たないので、行は元の文字列から探す。

/// ファイルの中の問題。行と桁は 1 から数える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

/// TOML の表として読む。読めなければ、その位置と説明。
pub fn parse_table(text: &str) -> Result<toml::Table, Problem> {
    text.parse::<toml::Table>().map_err(|e| {
        let (line, column) = match e.span() {
            Some(span) => position(text, span.start),
            None => (1, 1),
        };
        Problem {
            line,
            column,
            message: format!("TOML として読めない: {}", e.message()),
        }
    })
}

/// バイトの位置を、行と桁（文字の数）にする。
fn position(text: &str, offset: usize) -> (u32, u32) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() as u32 + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() as u32 + 1;
    (line, column)
}

/// `a."b.c"` のような、点でつないだキーを分ける。
fn split_keys(s: &str) -> Vec<String> {
    let mut keys = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '.' => keys.push(std::mem::take(&mut cur).trim().to_string()),
            None => cur.push(c),
        }
    }
    keys.push(cur.trim().to_string());
    keys
}

/// `[a.b]` の見出しの行なら、そのキー。`[[a]]` は含めない。
fn table_header(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if t.starts_with("[[") {
        return None;
    }
    let inner = t.strip_prefix('[')?;
    let end = inner.rfind(']')?;
    Some(split_keys(&inner[..end]))
}

fn is_header(line: &str) -> bool {
    line.trim_start().starts_with('[')
}

/// 見出しが `path` の表の行。見つからなければ 1。
pub fn line_of_table(text: &str, path: &[&str]) -> u32 {
    text.lines()
        .position(|l| table_header(l).is_some_and(|k| k == path))
        .map(|n| n as u32 + 1)
        .unwrap_or(1)
}

/// 表 `table`（空ならいちばん上）の中で、キー `key` を書いた行。見つからなければ表の行か 1。
pub fn line_of_key(text: &str, table: &[&str], key: &str) -> u32 {
    let lines: Vec<&str> = text.lines().collect();
    let start = if table.is_empty() {
        0
    } else {
        match lines
            .iter()
            .position(|l| table_header(l).is_some_and(|k| k == table))
        {
            Some(n) => n + 1,
            None => return 1,
        }
    };
    for (n, line) in lines.iter().enumerate().skip(start) {
        if is_header(line) {
            break;
        }
        if let Some((k, _)) = line.split_once('=')
            && split_keys(k) == [key]
        {
            return n as u32 + 1;
        }
    }
    if table.is_empty() { 1 } else { start as u32 }
}
