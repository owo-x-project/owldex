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
        (
            "under",
            "正本は docs/specs/ から、文書の置き場は置き場から数えたパスの前方一致（例: ui/）。docs/wiki/aws/ のように書けばその置き場の中だけ",
        ),
        ("refs", "この要件の ID か文書のパスを参照している"),
        (
            "in",
            "specs（正本）か、文書の置き場の名前（例: wiki）。省略すると正本とすべての置き場",
        ),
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

/// ツールの一覧。有効なプラグインによらず変わらない。プラグインのコマンドは `plugin` から呼ぶ。
pub fn list() -> Vec<Value> {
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
    // tag::tools[]
    vec![
        json!({
            "name": "check",
            "description": "今の worktree の docs/ を検査し、見つけた問題を 1 行 1 件で直さず返す",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        }),
        json!({
            "name": "search",
            "description": "語、場所、参照、テストや実装からの参照の条件すべてに合う、正本と文書の置き場（wiki など）の要件、節、文書を探し、除く条件は not に書く",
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
                    "format": { "type": "string", "description": "書き出しの形式。使える形式は owldex://guide/index に載る" },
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
        json!({
            "name": "plugin",
            "description": "有効なプラグインのコマンドを呼び、結果を返す。プラグインとコマンドは owldex://guide/index に載る",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plugin": { "type": "string", "description": "プラグインの名前（例: plan）" },
                    "command": { "type": "string", "description": "コマンドの名前（例: ls）" },
                    "arguments": { "type": "object", "description": "コマンドの引数。形はプラグインの書き方か、誤りの応答に載る" },
                },
                "required": ["plugin", "command"],
                "additionalProperties": false,
            },
        }),
    ]
    // end::tools[]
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
        "plugin" => command(state, worktree, &args).map(|t| (t, None)),
        _ => Err(format!("ツール `{name}` はない")),
    };
    match result {
        Ok((text, changed)) => (text, false, changed),
        Err(text) => (text, true, None),
    }
}

fn check(state: &State, worktree: &str) -> String {
    let wt = &state.worktrees[worktree];
    let mut lines: Vec<String> = vec![];
    if let Some(e) = state.unwatched(worktree) {
        lines.push(format!(
            "owldex: ファイルの変更を見張れていない。編集の直後のフックが知らせたファイルのほかは、変更が結果に反映されない: {e}"
        ));
    }
    if let Some(e) = &wt.host_error {
        lines.push(format!("owldex: プラグインを読み込めない: {e}"));
    }
    if !wt.pending.is_empty() {
        lines.push(format!(
            "owldex: 準備中のプラグイン（用意できるまで検査しない）: {}",
            wt.pending.join(", ")
        ));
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
            "{}:{}:{}: {}",
            owldex_model::worktree_path(&u.path),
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
        .map(|l| {
            format!(
                "{}:{}:{}: spec",
                owldex_model::worktree_path(&l.path),
                l.pos.line,
                l.pos.col
            )
        })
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
    let wt = &state.worktrees[worktree];
    let host = wt
        .host
        .as_ref()
        .ok_or_else(|| "プラグインを読み込めていない".to_string())?;
    if !host.export_formats().any(|f| f.name == format) {
        let formats: Vec<String> = host
            .export_formats()
            .map(|f| format!("- {}: {}", f.name, f.description))
            .collect();
        let mut text = format!("書き出しの形式 `{format}` はない");
        if wt
            .pending
            .iter()
            .any(|p| host.manifests().all(|m| &m.name != p))
        {
            text.push_str(&format!("。準備中のプラグイン: {}", wt.pending.join(", ")));
        }
        if formats.is_empty() {
            text.push_str("。書き出せる形式はない");
        } else {
            text.push_str(&format!("。使える形式:\n{}", formats.join("\n")));
        }
        return Err(text);
    }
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
    let wt = state
        .worktrees
        .get_mut(worktree)
        .expect("呼ぶ前に確かめた worktree");
    let outcome = owldex_check::move_path(&wt.root, &wt.code, &from, &to, &wt.registry.places)
        .map_err(|e| e.to_string())?;
    let changed = outcome.changed();
    // 見張りを待たずに、移した元と、移した先と、書き換えたファイルを読み直す。
    let mut reread = changed.clone();
    reread.push(outcome.from.clone());
    reread.sort();
    reread.dedup();
    let ran = wt.apply(&reread);
    let mut findings = owldex_check::related(&wt.ws, &wt.code, wt.core_findings(), &changed);
    findings.extend(ran.into_iter().flat_map(|(_, f)| f));
    findings.sort();
    findings.dedup();
    let mut lines = vec![format!("moved: {} -> {}", outcome.from, outcome.to)];
    lines.extend(outcome.rewritten.iter().map(|p| format!("rewritten: {p}")));
    lines.extend(findings.iter().map(report::line));
    Ok((lines.join("\n"), Some((wt.name.clone(), reread))))
}

fn command(state: &State, worktree: &str, args: &Value) -> Result<String, String> {
    let plugin = string_arg(args, "plugin")?;
    let command = string_arg(args, "command")?;
    let arguments = match args.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(v) => v.clone(),
    };
    let wt = &state.worktrees[worktree];
    if wt.pending.iter().any(|p| p == plugin) {
        return Err(format!(
            "プラグイン `{plugin}` は準備中。用意できたら、そのまま呼べる"
        ));
    }
    let manifest = wt
        .host
        .iter()
        .flat_map(|h| h.manifests())
        .find(|m| m.name == plugin)
        .ok_or_else(|| {
            let names: Vec<String> = wt
                .host
                .iter()
                .flat_map(|h| h.manifests())
                .filter(|m| !m.commands.is_empty())
                .map(|m| m.name.clone())
                .collect();
            if names.is_empty() {
                format!("プラグイン `{plugin}` はない。コマンドを持つプラグインはない")
            } else {
                format!(
                    "プラグイン `{plugin}` はない。コマンドを持つプラグイン: {}",
                    names.join(", ")
                )
            }
        })?;
    if !manifest.commands.iter().any(|c| c.name == command) {
        let lines: Vec<String> = manifest
            .commands
            .iter()
            .map(|c| {
                format!(
                    "- {}: {}\n  引数: {}",
                    c.name, c.description, c.input_schema
                )
            })
            .collect();
        return Err(format!(
            "プラグイン `{plugin}` にコマンド `{command}` はない。使えるコマンド:\n{}",
            lines.join("\n")
        ));
    }
    let host = wt.host.as_ref().expect("manifest を見つけた host");
    match host.run_command(
        &wt.root,
        wt.files.as_ref().clone(),
        wt.ws.clone(),
        wt.code.clone(),
        state.others(),
        plugin,
        command,
        &arguments.to_string(),
    ) {
        Ok(result) => result,
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod watch_failure_tests {
    use super::*;

    // owldex-test: workspace.watch-failure
    #[test]
    fn 見張れなかった_worktree_の検査の結果にだけ理由を出す() {
        let root = std::env::temp_dir().join(format!("owldex-unwatched-{}", std::process::id()));
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        let mut state = State {
            worktrees: Default::default(),
            unwatched: Default::default(),
        };
        for name in ["", "other"] {
            let wt = super::super::Worktree::load(name.to_string(), root.clone());
            state.worktrees.insert(name.to_string(), wt);
        }
        let set = |key: Option<&str>| {
            let mut map = state.unwatched.lock().unwrap();
            map.clear();
            map.insert(key.map(str::to_string), "上限に届いた".to_string());
        };
        set(Some("other"));
        assert!(check(&state, "other").contains("見張れていない"));
        assert!(check(&state, "other").contains("上限に届いた"));
        assert!(!check(&state, "").contains("見張れていない"));
        // 見張りの全体が動かなければ、どの worktree にも出す。
        set(None);
        assert!(check(&state, "").contains("上限に届いた"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
