//! MCP のツール。MCP サーバーから取り次がれた呼び出しを、常駐プロセスのメモリの上の状態で処理する。

use std::{collections::BTreeMap, path::PathBuf};

use owldex_search::{Index, Query, search_worktrees};
use serde_json::{Value, json};

use super::State;
use crate::report;

/// 検索の `worktree:` で、メインの worktree を指す名前。
pub const MAIN_NAME: &str = "main";

fn many() -> Value {
    json!({
        "anyOf": [
            { "type": "string" },
            { "type": "array", "items": { "type": "string" } }
        ]
    })
}

fn search_properties() -> serde_json::Map<String, Value> {
    let mut p = serde_json::Map::new();
    let fields = [
        (
            "text",
            "本文に部分一致で含む語。NFKC で正規化し、大文字と小文字を区別しない",
        ),
        (
            "kind",
            "結果の単位。requirement、section、document のどれか。省略するとすべて",
        ),
        ("under", "docs/specs/ からのパスの前方一致（例: ui/）"),
        ("refs", "この要件の ID か文書のパスを参照している"),
        (
            "has",
            "test か impl。テストか実装のコードから参照されている要件",
        ),
        (
            "worktree",
            "探す worktree の名前。メインの worktree は main。省略すると今の worktree",
        ),
    ];
    for (name, description) in fields {
        let mut schema = many();
        schema["description"] = json!(description);
        p.insert(name.to_string(), schema);
    }
    p
}

/// ツールの一覧。本体のツールと、有効なプラグインのコマンド。
pub fn list(state: &State) -> Vec<Value> {
    let mut not = search_properties();
    not.remove("worktree");
    let mut search = search_properties();
    search.insert(
        "not".to_string(),
        json!({
            "type": "object",
            "description": "合うものを除く条件。同じ形で書き、中に not は書けない",
            "properties": not,
            "additionalProperties": false,
        }),
    );
    let formats: Vec<_> = state.host.iter().flat_map(|h| h.export_formats()).collect();
    let mut format = json!({ "type": "string" });
    if formats.is_empty() {
        format["description"] = json!("書き出しの形式。書き出せる形式はない");
    } else {
        format["enum"] = json!(formats.iter().map(|f| &f.name).collect::<Vec<_>>());
        let lines: Vec<String> = formats
            .iter()
            .map(|f| format!("- {}: {}", f.name, f.description))
            .collect();
        format["description"] = json!(format!("書き出しの形式\n{}", lines.join("\n")));
    }
    // tag::tools[]
    let mut tools = vec![
        json!({
            "name": "check",
            "description": "今の worktree の docs/ を検査し、見つけた問題を 1 行 1 件で直さず返す",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        }),
        json!({
            "name": "search",
            "description": "語、場所、参照、テストや実装からの参照の条件すべてに合う正本の要件、節、文書を探し、除く条件は not に書く",
            "inputSchema": { "type": "object", "properties": search, "additionalProperties": false },
        }),
        json!({
            "name": "refs",
            "description": "指定した要件や文書を参照している、正本の箇所とコードからの参照を返す",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "description": "要件の ID か、docs/specs/ からの文書のパス",
                    },
                },
                "required": ["target"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "export",
            "description": "正本を指定した形式で書き出し、書き出し先を指定しなければ .owldex/out/<形式>/ に書く",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "format": format,
                    "out": { "type": "string", "description": "書き出し先のディレクトリ。worktree の直下からのパス" },
                    "target": { "type": "string", "description": "書き出す対象。worktree の直下からのパス。使わない形式では無視する" },
                    "against": { "type": "string", "description": "比べる相手の worktree の名前。メインの worktree は main。差分を書き出す形式だけが使う" },
                },
                "required": ["format"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "mv",
            "description": "docs/specs/ の中のディレクトリや文書を移し、要件の ID と参照をまとめて書き換え、書き換えたファイルと検査の結果を返す",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": { "type": "string", "description": "移す元。worktree の直下からのパス（例: docs/specs/a）" },
                    "to": { "type": "string", "description": "移す先。worktree の直下からのパス" },
                },
                "required": ["from", "to"],
                "additionalProperties": false,
            },
        }),
    ];
    // end::tools[]
    if let Some(host) = &state.host {
        for m in host.manifests() {
            for c in &m.commands {
                let schema: Value = serde_json::from_str(&c.input_schema)
                    .unwrap_or_else(|_| json!({ "type": "object" }));
                tools.push(json!({
                    "name": format!("{}_{}", m.name, c.name),
                    "description": c.description,
                    "inputSchema": schema,
                }));
            }
        }
    }
    tools
}

/// サーバーの指示文。本体と、有効なプラグインの要約とインデクス。
pub fn instructions(state: &State) -> String {
    crate::guide::instructions(state.host.iter().flat_map(|h| h.manifests()))
}

/// リソースの一覧と中身。
pub fn resources(state: &State) -> Vec<Value> {
    crate::guide::resources(state.host.iter().flat_map(|h| h.manifests()))
}

/// 変わったファイル（worktree の名前と、直下からのパス）。
type Changed = Option<(String, Vec<String>)>;

/// ツールを呼び、結果の文字列、誤りか、変えたファイルを返す。
pub fn call(state: &mut State, worktree: &str, name: &str, args: Value) -> (String, bool, Changed) {
    let args = if args.is_null() { json!({}) } else { args };
    let result = match name {
        "check" => Ok((check(state, worktree), None)),
        "search" => search(state, worktree, args).map(|t| (t, None)),
        "refs" => refs(state, worktree, &args).map(|t| (t, None)),
        "export" => export(state, worktree, &args).map(|t| (t, None)),
        "mv" => mv(state, worktree, &args),
        _ => command(state, worktree, name, &args).map(|t| (t, None)),
    };
    match result {
        Ok((text, changed)) => (text, false, changed),
        Err(text) => (text, true, None),
    }
}

fn check(state: &State, worktree: &str) -> String {
    let wt = &state.worktrees[worktree];
    let mut lines: Vec<String> = vec![];
    if let Some(e) = &state.host_error {
        lines.push(format!("owldex: プラグインを読み込めない: {e}"));
    }
    if let Some(e) = wt.plugin_error() {
        lines.push(format!("owldex: {e}"));
    }
    lines.extend(wt.findings().iter().map(report::line));
    if lines.is_empty() {
        "問題はない".to_string()
    } else {
        lines.join("\n")
    }
}

/// 検索で使う worktree の名前。
fn search_name(name: &str) -> &str {
    if name.is_empty() { MAIN_NAME } else { name }
}

fn search(state: &State, worktree: &str, args: Value) -> Result<String, String> {
    let query: Query = serde_json::from_value(args).map_err(|e| format!("条件を読めない: {e}"))?;
    // `main` という名前の worktree があっても、メインの worktree を優先する。
    let mut indexes: BTreeMap<String, &Index> = state
        .worktrees
        .values()
        .filter(|w| !w.name.is_empty())
        .map(|w| (w.name.clone(), w.index.as_ref()))
        .collect();
    if let Some(main) = state.worktrees.get("") {
        indexes.insert(MAIN_NAME.to_string(), main.index.as_ref());
    }
    let current = search_name(worktree);
    let hits = search_worktrees(&indexes, current, &query);
    if hits.is_empty() {
        return Ok("見つからない".to_string());
    }
    let mut lines = vec![];
    for (wt, hit) in hits {
        let u = &hit.unit;
        let mut line = String::new();
        if wt != current {
            line.push_str(&format!("[{wt}] "));
        }
        line.push_str(&format!(
            "docs/specs/{}:{}:{}: {}",
            u.path,
            u.start.line,
            u.start.col,
            u.kind.name()
        ));
        if let Some(id) = &u.id {
            line.push_str(&format!(" {id}"));
        }
        line.push_str(&format!(" {}", u.title));
        if !hit.matches.is_empty() {
            let at: Vec<String> = hit
                .matches
                .iter()
                .map(|m| format!("{}:{}", m.start.line, m.start.col))
                .collect();
            line.push_str(&format!("（一致: {}）", at.join(", ")));
        }
        lines.push(line);
    }
    Ok(lines.join("\n"))
}

fn string_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("引数 `{key}` に文字列を指定する"))
}

fn refs(state: &State, worktree: &str, args: &Value) -> Result<String, String> {
    let target = string_arg(args, "target")?;
    let found = state.worktrees[worktree].index.references(target);
    let mut lines: Vec<String> = found
        .specs
        .iter()
        .map(|l| format!("docs/specs/{}:{}:{}: spec", l.path, l.pos.line, l.pos.col))
        .collect();
    lines.extend(found.code.iter().map(|r| {
        format!(
            "{}:{}:{}: {} {}",
            r.path,
            r.pos.line,
            r.pos.col,
            match r.kind {
                owldex_model::code_refs::CodeRefKind::Test => "test",
                owldex_model::code_refs::CodeRefKind::Impl => "impl",
            },
            r.id
        )
    }));
    if lines.is_empty() {
        Ok("参照している箇所はない".to_string())
    } else {
        Ok(lines.join("\n"))
    }
}

fn export(state: &State, worktree: &str, args: &Value) -> Result<String, String> {
    let format = string_arg(args, "format")?;
    let out = args.get("out").and_then(Value::as_str).map(PathBuf::from);
    let target = args.get("target").and_then(Value::as_str);
    let against = args.get("against").and_then(Value::as_str);
    let host = state
        .host
        .as_ref()
        .ok_or_else(|| "プラグインを読み込めていない".to_string())?;
    let wt = &state.worktrees[worktree];
    let files = host
        .export(
            &wt.root,
            wt.files.as_ref().clone(),
            wt.ws.clone(),
            wt.code.clone(),
            state.others(),
            format,
            target,
            against,
        )
        .map_err(|e| e.to_string())?;
    let written = report::write_export(&wt.root, format, out.as_deref(), files)
        .map_err(|e| format!("{e:#}"))?;
    let lines: Vec<String> = written
        .iter()
        .map(|p| {
            let shown = p.strip_prefix(&wt.root).unwrap_or(p);
            format!("wrote: {}", crate::slash(shown))
        })
        .collect();
    Ok(if lines.is_empty() {
        "書き出すものはなかった".to_string()
    } else {
        lines.join("\n")
    })
}

fn mv(state: &mut State, worktree: &str, args: &Value) -> Result<(String, Changed), String> {
    let from = string_arg(args, "from")?.to_string();
    let to = string_arg(args, "to")?.to_string();
    let State {
        host,
        registry,
        worktrees,
        ..
    } = state;
    let wt = worktrees
        .get_mut(worktree)
        .expect("呼ぶ前に確かめた worktree");
    let outcome =
        owldex_check::move_path(&wt.root, &wt.code, &from, &to).map_err(|e| e.to_string())?;
    let changed = outcome.changed();
    // 見張りを待たずに、移した元と、移した先と、書き換えたファイルを読み直す。
    let mut reread = changed.clone();
    reread.push(outcome.from.clone());
    reread.sort();
    reread.dedup();
    let ran = wt.apply(&reread, host.as_deref(), registry);
    let mut findings = owldex_check::related(&wt.ws, &wt.code, wt.core_findings(), &changed);
    findings.extend(ran.into_iter().flat_map(|(_, f)| f));
    findings.sort();
    findings.dedup();
    let mut lines = vec![format!("moved: {} -> {}", outcome.from, outcome.to)];
    lines.extend(outcome.rewritten.iter().map(|p| format!("rewritten: {p}")));
    lines.extend(findings.iter().map(report::line));
    Ok((lines.join("\n"), Some((wt.name.clone(), reread))))
}

fn command(state: &State, worktree: &str, name: &str, args: &Value) -> Result<String, String> {
    let host = state
        .host
        .as_ref()
        .ok_or_else(|| format!("ツール `{name}` はない"))?;
    let (plugin, command) = host
        .manifests()
        .find_map(|m| {
            let rest = name.strip_prefix(&m.name)?.strip_prefix('_')?;
            m.commands
                .iter()
                .any(|c| c.name == rest)
                .then(|| (m.name.clone(), rest.to_string()))
        })
        .ok_or_else(|| format!("ツール `{name}` はない"))?;
    let wt = &state.worktrees[worktree];
    match host.run_command(
        &wt.root,
        wt.files.as_ref().clone(),
        wt.ws.clone(),
        wt.code.clone(),
        state.others(),
        &plugin,
        &command,
        &args.to_string(),
    ) {
        Ok(result) => result,
        Err(e) => Err(e.to_string()),
    }
}
