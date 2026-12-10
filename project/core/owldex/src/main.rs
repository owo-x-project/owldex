//! owldex の実行ファイル。

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use owldex_check::{Finding, Severity};
use owldex_model::{Workspace, code_refs::CodeRefs};
use owldex_plugin_host::PluginHost;
use serde::Serialize;

mod daemon;
mod detach;
mod guide;
mod http;
mod instance;
mod mcp;
mod place;
mod repo;
mod report;
mod ui;

use report::{findings_for, line, plugin_finding, registry};

#[derive(Parser)]
#[command(name = "owldex", version, about = "正本を管理する")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 図表と作業手順を残し、対象のプロジェクトから owldex の導入物を外す
    Detach {
        /// 変更するファイルと対象外の機能を表示する
        #[arg(long)]
        dry_run: bool,
    },
    /// 既存の正本と管理データに owldex を導入する
    Attach {
        /// プラグインの宣言を渡す TOML
        #[arg(long)]
        config: Option<PathBuf>,
        /// 追加する公式プラグイン。複数回指定できる
        #[arg(long = "plugin")]
        plugins: Vec<String>,
        /// 導入する内容を表示する
        #[arg(long)]
        dry_run: bool,
    },
    /// 正本の形式と参照を検査する
    Check {
        /// 結果を JSON で出す
        #[arg(long)]
        json: bool,
        /// 判断のいらない問題を直す
        #[arg(long)]
        fix: bool,
    },
    /// ノードや文書を参照ごと移す
    Mv {
        /// 移す元のノードか文書
        from: PathBuf,
        /// 移す先
        to: PathBuf,
    },
    /// 正本を指定した形式で書き出し先に書く
    Export {
        /// 書き出しの形式
        format: String,
        /// 書き出し先のディレクトリ。省略すると `.owldex/out/<形式>/`
        #[arg(long)]
        out: Option<PathBuf>,
        /// 書き出す対象の、worktree の直下からのパス。使わない形式では無視する
        #[arg(long)]
        target: Option<String>,
        /// 比べる相手の worktree の名前。メインの worktree は `main`。差分を書き出す形式だけが使う
        #[arg(long)]
        against: Option<String>,
    },
    /// 常駐プロセスが動いていなければ起動し、UI を既定のブラウザで開く
    Webui,
    /// Claude Code から MCP サーバーとして起動する
    #[command(hide = true)]
    Mcp,
    /// 常駐プロセス。`owldex mcp` と `owldex webui` が起動する
    #[command(hide = true)]
    Daemon {
        /// 受け持つリポジトリの worktree の直下
        root: PathBuf,
    },
    /// Claude Code のフックから呼ぶ
    #[command(hide = true)]
    Hook {
        #[command(subcommand)]
        hook: Hook,
    },
}

#[derive(Subcommand)]
enum Hook {
    /// 起動時に、実行ファイルを MCP サーバー用の置き場に置き、宣言されたプラグインの取得とコンパイルを済ませる
    SessionStart,
    /// サブエージェントに AI 向けの案内を渡す
    SubagentStart,
    /// AI がツールで `docs/` の配下を書いたか読んだ直後に、そのファイルにかかる問題を返す
    PostTool,
}

#[derive(Serialize)]
struct JsonReport<'a> {
    findings: &'a [Finding],
    fixed: &'a [Finding],
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("owldex: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Command::Detach { dry_run } => {
            detach::detach(&find_root(&std::env::current_dir()?)?, dry_run)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Attach {
            config,
            plugins,
            dry_run,
        } => {
            detach::attach(
                &find_root(&std::env::current_dir()?)?,
                config.as_deref(),
                &plugins,
                dry_run,
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Check { json, fix } => {
            let cwd = std::env::current_dir().context("今のディレクトリが分からない")?;
            let root = find_root(&cwd)?;
            let host = PluginHost::load(&root)?;
            let registry = registry(&host);
            let code = Arc::new(CodeRefs::scan(&root)?);
            let (mut findings, fixed, ws) = if fix {
                let outcome = owldex_check::fix(&root, &code, &registry)?;
                (outcome.remaining, outcome.fixed, Workspace::load(&root)?)
            } else {
                let ws = Workspace::load(&root)?;
                (owldex_check::check(&ws, &code, &registry), vec![], ws)
            };
            findings.extend(
                host.check(&root, Arc::new(ws), code)?
                    .into_iter()
                    .map(plugin_finding),
            );
            findings.sort();
            findings.dedup();
            let mut out = std::io::stdout().lock();
            if json {
                serde_json::to_writer_pretty(
                    &mut out,
                    &JsonReport {
                        findings: &findings,
                        fixed: &fixed,
                    },
                )?;
                writeln!(out)?;
            } else {
                for f in fixed.iter().chain(&findings) {
                    writeln!(out, "{}", line(f))?;
                }
            }
            let failed = findings.iter().any(|f| f.severity == Severity::Error);
            Ok(if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Mv { from, to } => {
            let cwd = std::env::current_dir().context("今のディレクトリが分からない")?;
            let root = find_root(&cwd)?;
            let from = from_root(&root, &cwd, &from)?;
            let to = from_root(&root, &cwd, &to)?;
            // プラグインを読めないときに移したあとで止まらないよう、移す前に読む。
            let host = PluginHost::load(&root)?;
            let code = CodeRefs::scan(&root)?;
            let outcome = owldex_check::move_path(&root, &code, &from, &to)?;
            let findings = findings_for(&root, &host, &outcome.changed())?;
            let mut out = std::io::stdout().lock();
            writeln!(out, "moved: {} -> {}", outcome.from, outcome.to)?;
            for path in &outcome.rewritten {
                writeln!(out, "rewritten: {path}")?;
            }
            for f in &findings {
                writeln!(out, "{}", line(f))?;
            }
            let failed = findings.iter().any(|f| f.severity == Severity::Error);
            Ok(if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Export {
            format,
            out,
            target,
            against,
        } => {
            let cwd = std::env::current_dir().context("今のディレクトリが分からない")?;
            let root = find_root(&cwd)?;
            let host = PluginHost::load(&root)?;
            let files = owldex_model::code_refs::tracked_files(&root)?;
            let code = Arc::new(CodeRefs::scan(&root)?);
            let ws = Arc::new(Workspace::load(&root)?);
            let produced = host.export(
                &root,
                files,
                ws,
                code,
                others(&root),
                &format,
                target.as_deref(),
                against.as_deref(),
            )?;
            let out = out.map(|o| lexical(&cwd.join(o)));
            let written = report::write_export(&root, &format, out.as_deref(), produced)?;
            let mut stdout = std::io::stdout().lock();
            for path in written {
                let shown = path.strip_prefix(&root).unwrap_or(&path);
                writeln!(stdout, "wrote: {}", slash(shown))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Webui => {
            let cwd = std::env::current_dir().context("今のディレクトリが分からない")?;
            let found = repo::locate(&cwd)?;
            let info = instance::ensure_running(&found.toplevel, &found.common)?;
            let url = format!(
                "http://127.0.0.1:{}{}/",
                info.port,
                worktree_prefix(&found.toplevel)
            );
            open_browser(&url)?;
            println!("{url}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Mcp => {
            mcp::run()?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Daemon { root } => {
            daemon::run(&root)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Hook { hook } => {
            // フックはセッションを止めない。
            let result = match hook {
                Hook::SessionStart => session_start(),
                Hook::SubagentStart => guidance_hook("SubagentStart"),
                Hook::PostTool => post_tool(),
            };
            if let Err(e) = result {
                eprintln!("owldex: {e:#}");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// プラグインがほかの worktree を名前で開く口。開くときに、その worktree の正本とコードからの参照を読む。
fn others(root: &Path) -> owldex_plugin_host::Others {
    let root = root.to_path_buf();
    owldex_plugin_host::Others::new(move |name| {
        let wt = repo::worktrees(&root).ok()?.into_iter().find(|w| {
            if name == daemon::tools::MAIN_NAME {
                w.name.is_empty()
            } else {
                w.name == name
            }
        })?;
        let ws = Workspace::load(&wt.root).ok()?;
        let code = CodeRefs::scan(&wt.root).ok()?;
        Some(owldex_plugin_host::Opened {
            root: wt.root,
            ws: Arc::new(ws),
            code: Arc::new(code),
        })
    })
}

/// 編集されたファイルが worktree の `docs/` の配下なら検査し、問題を `additionalContext` で返す。
/// 問題がなければ何も出さない。直さない。
fn post_tool() -> Result<()> {
    let Some(json) = hook_input() else {
        return Ok(());
    };
    let Ok(cwd) = hook_dir(&json)?.canonicalize() else {
        return Ok(());
    };
    // worktree は今のディレクトリから探す。対象のファイルがその `docs/` の配下になければ何もしない。
    let Ok(root) = find_root(&cwd) else {
        return Ok(());
    };
    let Some(_lock) = detach::installed_lock(&root)? else {
        return Ok(());
    };
    let (written, read) = touched(&json, &cwd, &root);
    if written.is_empty() && read.is_empty() {
        return Ok(());
    }
    let (lines, index) = match from_daemon(&root, &written, &read) {
        Some(found) => found,
        None => {
            let host = PluginHost::load(&root)?;
            let findings = report::hook_findings(&written, &read, |changed| {
                findings_for(&root, &host, changed)
            })?;
            let index =
                guide::index_for(findings.iter().map(|f| f.rule.as_str()), host.manifests());
            (findings.iter().map(line).collect(), index)
        }
    };
    if lines.is_empty() {
        return Ok(());
    }
    // 問題の後ろに、問題を出した本体かプラグインのどこで書き方を読めるかを添える。
    let mut context = lines.join("\n");
    if !index.is_empty() {
        context.push_str("\n\n");
        context.push_str(&index);
    }
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(
        &mut out,
        &serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "PostToolUse",
                "additionalContext": context,
            }
        }),
    )?;
    writeln!(out)?;
    Ok(())
}

/// ツールが書いた `docs/` の配下のファイルと、読んだファイル（`docs/` から始まるパス）。
/// Edit と Write は `file_path` のファイルを書き、Read は読む。Bash は、動いていた間に更新されたファイルと
/// 消されたファイルを書き、コマンドに書かれたパスのうち残りのファイルを読んだとみなす。
fn touched(json: &serde_json::Value, cwd: &Path, root: &Path) -> (Vec<String>, Vec<String>) {
    let mut written = std::collections::BTreeSet::new();
    let mut read = std::collections::BTreeSet::new();
    if let Some(file) = json["tool_input"]["file_path"].as_str() {
        let target = if json["tool_name"] == "Read" {
            &mut read
        } else {
            &mut written
        };
        target.extend(docs_rel(root, &cwd.join(file)));
    }
    if let Some(command) = json["tool_input"]["command"].as_str() {
        // 時計の粗さと、フックが動くまでの間の分だけ、少し前から数える。
        let ms = json["duration_ms"].as_u64().unwrap_or(0) + 2000;
        if let Some(since) =
            std::time::SystemTime::now().checked_sub(std::time::Duration::from_millis(ms))
        {
            modified_since(&root.join("docs"), since, &mut |p| {
                written.extend(docs_rel(root, p));
            });
        }
        for word in command.split(|c: char| !is_path_char(c)) {
            if !word.contains("docs") {
                continue;
            }
            for path in expand(&cwd.join(word)) {
                let Some(rel) = docs_rel(root, &path) else {
                    continue;
                };
                if !path.exists() {
                    written.insert(rel);
                } else if !written.contains(&rel) {
                    read.insert(rel);
                }
            }
        }
    }
    (written.into_iter().collect(), read.into_iter().collect())
}

fn is_path_char(c: char) -> bool {
    !c.is_ascii() || c.is_ascii_alphanumeric() || "/._-*~+@,".contains(c)
}

/// 最後の要素の `*` だけを展開する。`*` がなければそのまま返す。
fn expand(path: &Path) -> Vec<PathBuf> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return vec![path.to_path_buf()];
    };
    if !name.contains('*') {
        return vec![path.to_path_buf()];
    }
    let parts: Vec<&str> = name.split('*').collect();
    let Some(dir) = path.parent() else {
        return vec![];
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| wildcard(&parts, n)))
        .map(|e| e.path())
        .collect()
}

fn wildcard(parts: &[&str], name: &str) -> bool {
    let (first, rest) = (parts[0], &parts[1..]);
    let Some(mut tail) = name.strip_prefix(first) else {
        return false;
    };
    for (i, part) in rest.iter().enumerate() {
        if i == rest.len() - 1 {
            return tail.ends_with(part);
        }
        match tail.find(part) {
            Some(at) => tail = &tail[at + part.len()..],
            None => return false,
        }
    }
    true
}

fn modified_since(dir: &Path, since: std::time::SystemTime, f: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            modified_since(&path, since, f);
        } else if meta.modified().is_ok_and(|m| m >= since) {
            f(&path);
        }
    }
}

/// `path` が worktree の `docs/` の配下のファイルなら、`docs/` から始まるパス。
/// 消されたファイルも、親のディレクトリがあれば返す。
fn docs_rel(root: &Path, path: &Path) -> Option<String> {
    let path = lexical(path);
    if path.is_dir() {
        return None;
    }
    // シンボリックリンクをたどった形にそろえる。消されたファイルは、空になった親も消えていることがあるので、
    // あるところまで上ってそろえる。
    let base = path.ancestors().skip(1).find(|a| a.exists())?;
    let file = base
        .canonicalize()
        .ok()?
        .join(path.strip_prefix(base).ok()?);
    let rel = file.strip_prefix(root.join("docs")).ok()?;
    Some(format!("docs/{}", slash(rel)))
}

/// 常駐プロセスが動いていれば、書いたファイル `written` と読んだファイル `read` の検査を頼む。
/// 問題の行と、問題を出した本体かプラグインのインデクスを返す。
/// 動いていないか、頼めなければ `None`。常駐プロセスを起動はしない。
fn from_daemon(root: &Path, written: &[String], read: &[String]) -> Option<(Vec<String>, String)> {
    let found = repo::locate(root).ok()?;
    let info = instance::running(&found.common)?;
    let reply = http::post_json(
        info.port,
        "/api/check",
        &serde_json::json!({ "root": root, "paths": written, "read": read }),
        Some(std::time::Duration::from_secs(30)),
    )
    .ok()?;
    let lines = reply.get("findings")?.as_array()?;
    let index = reply.get("index")?.as_str()?.to_string();
    Some((
        lines
            .iter()
            .filter_map(|l| l.as_str().map(str::to_string))
            .collect(),
        index,
    ))
}

/// 既定のブラウザで `url` を開く。
fn open_browser(url: &str) -> Result<()> {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn()
        .with_context(|| format!("ブラウザを開けない。{url} を開く"))?;
    Ok(())
}

/// 人が打ったパスを、リポジトリの直下からのパスにする。
fn from_root(root: &Path, cwd: &Path, path: &Path) -> Result<String> {
    let full = lexical(&cwd.join(path));
    let root = lexical(root);
    match full.strip_prefix(&root) {
        Ok(rel) => Ok(slash(rel)),
        Err(_) => bail!(
            "`docs/specs/` の中のノードか文書しか移せない: {}",
            path.display()
        ),
    }
}

/// `.` と `..` を、ファイルを見ずに取り除く。
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// 区切りを `/` にしたパス。
pub fn slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// フックの標準入力の JSON。読めなければ `None`。
fn hook_input() -> Option<serde_json::Value> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).ok()?;
    serde_json::from_str(&input).ok()
}

/// フックの対象のディレクトリ。フックのコマンドは起動スクリプトのディレクトリで動くので、
/// 入力の `cwd`、`CLAUDE_PROJECT_DIR`、今のディレクトリの順に使う。
fn hook_dir(input: &serde_json::Value) -> Result<PathBuf> {
    if let Some(cwd) = input["cwd"].as_str().filter(|c| !c.is_empty()) {
        return Ok(PathBuf::from(cwd));
    }
    if let Some(dir) = std::env::var_os("CLAUDE_PROJECT_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    std::env::current_dir().context("今のディレクトリが分からない")
}

/// MCP サーバーの実行ファイルを新しく置いたときに、AI に返す文面。
// tag::session-start[]
const SESSION_START_CONTEXT: &str = "owldex の MCP サーバーを今用意した。owldex のツールが使えなければ、/mcp で owldex を選んで Reconnect するようユーザーに伝える。起動し直すだけでは 15 分はつながらない";
// end::session-start[]

/// 実行ファイルを MCP サーバー用の置き場に置き、宣言されたプラグインの取得とコンパイルを済ませる。
/// 新しく置いたときは、ユーザーと AI に、MCP サーバーにつなぎ直すよう示す。
/// 失敗してもセッションは止めず、`systemMessage` でユーザーに示す。
fn session_start() -> Result<()> {
    let input = hook_input().unwrap_or_default();
    let dir = hook_dir(&input)?;
    let Some(root) = find_root(&dir).ok().filter(|root| detach::attached(root)) else {
        return Ok(());
    };
    let Some(_lock) = detach::installed_lock(&root)? else {
        return Ok(());
    };
    let mut messages = vec![];
    if matches!(input["source"].as_str(), Some("compact" | "clear")) {
        return cached_guidance(&input, "SessionStart");
    }
    let mut context = None;
    if let Some(data) = std::env::var_os("CLAUDE_PLUGIN_DATA").filter(|d| !d.is_empty()) {
        match place::for_mcp(Path::new(&data)) {
            Ok(true) => {
                messages.push(
                    "owldex: MCP サーバーの実行ファイルを用意した。owldex の MCP サーバーにつながっていなければ、/mcp で owldex を選んで Reconnect する。Claude Code は失敗した MCP サーバーに 15 分は接続し直さないので、起動し直すだけではつながらない。"
                        .to_string(),
                );
                context = Some(SESSION_START_CONTEXT.to_string());
            }
            Ok(false) => {}
            Err(e) => messages.push(format!(
                "owldex: MCP サーバーの実行ファイルを用意できない: {e:#}"
            )),
        }
    }
    let (manifests, errors) = PluginHost::prepare_with_manifests(&root);
    let guidance = guide::hook_instructions(&manifests);
    context = Some(match context {
        Some(reconnect) => format!("{reconnect}\n\n{guidance}"),
        None => guidance,
    });
    if !errors.is_empty() {
        let mut message = "owldex: プラグインを用意できない。".to_string();
        for e in &errors {
            message.push_str(&format!("\n- {e}"));
        }
        messages.push(message);
    }
    if messages.is_empty() && context.is_none() {
        return Ok(());
    }
    let mut output = serde_json::json!({});
    if !messages.is_empty() {
        output["systemMessage"] = serde_json::json!(messages.join("\n"));
    }
    if let Some(context) = context {
        output["hookSpecificOutput"] = serde_json::json!({
            "hookEventName": "SessionStart",
            "additionalContext": context,
        });
    }
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &output)?;
    writeln!(out)?;
    Ok(())
}

/// 圧縮後やサブエージェント起動時は取得やコンパイルをせずに案内を渡す。
fn guidance_hook(event: &str) -> Result<()> {
    let input = hook_input().unwrap_or_default();
    cached_guidance(&input, event)
}

fn cached_guidance(input: &serde_json::Value, event: &str) -> Result<()> {
    let dir = hook_dir(input)?;
    let Ok(root) = find_root(&dir) else {
        return Ok(());
    };
    if !detach::attached(&root) {
        return Ok(());
    }
    let (manifests, warning) = match PluginHost::cached_manifests(&root) {
        Ok((manifests, missing)) if missing.is_empty() => (manifests, None),
        Ok((manifests, missing)) => (manifests, Some(missing.join(", "))),
        Err(e) => (vec![], Some(e.to_string())),
    };
    let mut context = guide::hook_instructions(&manifests);
    let mut output = serde_json::json!({});
    if let Some(warning) = warning {
        let message = format!(
            "owldex: プラグインの案内を取得できない: {warning}。プラグインの設定を確認し、セッションを開始し直す。"
        );
        context = format!("{message}\n\n{context}");
        output["systemMessage"] = serde_json::json!(message);
    }
    output["hookSpecificOutput"] = serde_json::json!({
        "hookEventName": event,
        "additionalContext": context,
    });
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &output)?;
    writeln!(out)?;
    Ok(())
}

fn worktree_prefix(root: &Path) -> String {
    let Some(name) = repo::worktree_name(root) else {
        return String::new();
    };
    let mut prefix = String::from("/w/");
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            prefix.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(prefix, "%{byte:02X}");
        }
    }
    prefix
}

/// `docs/specs/` を持つディレクトリを、今のディレクトリから上にたどって探す。
/// 見つからなければ、`docs/` を持つ最も近いディレクトリにする。
fn find_root(start: &Path) -> Result<PathBuf> {
    if let Some(dir) = start
        .ancestors()
        .find(|d| d.join("docs").join("specs").is_dir())
    {
        return Ok(dir.to_path_buf());
    }
    if let Some(dir) = start.ancestors().find(|d| d.join("docs").is_dir()) {
        return Ok(dir.to_path_buf());
    }
    bail!("`docs/` が見つからない: {}", start.display())
}
