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
    /// プラグインの書き出しを書き出し先に書く
    Export {
        /// プラグインの名前
        plugin: String,
        /// 書き出しの形式。省略するとプラグインの既定の形式
        format: Option<String>,
        /// 書き出し先のディレクトリ。省略すると `.owldex/out/<プラグインの名前>/`
        #[arg(long)]
        out: Option<PathBuf>,
        /// 書き出す対象の、worktree の直下からのパス。対象を使わないプラグインは無視する
        #[arg(long)]
        target: Option<String>,
        /// 比べる相手の worktree の名前。メインの worktree は `main`。差分を書き出すプラグインだけが使う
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
    /// AI が編集した直後に、編集されたファイルにかかる問題を返す
    PostEdit,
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
            plugin,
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
                &plugin,
                format.as_deref(),
                target.as_deref(),
                against.as_deref(),
            )?;
            let out = out.map(|o| lexical(&cwd.join(o)));
            let written = report::write_export(&root, &plugin, out.as_deref(), produced)?;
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
            let url = format!("http://127.0.0.1:{}/", info.port);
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
                Hook::PostEdit => post_edit(),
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
fn post_edit() -> Result<()> {
    let Some(json) = hook_input() else {
        return Ok(());
    };
    let Some(file) = json["tool_input"]["file_path"].as_str() else {
        return Ok(());
    };
    let cwd = hook_dir(&json)?;
    let file = lexical(&cwd.join(file));
    // シンボリックリンクをたどった形にそろえる。編集されたファイルの親はある。
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return Ok(());
    };
    let (Ok(dir), Ok(cwd)) = (dir.canonicalize(), cwd.canonicalize()) else {
        return Ok(());
    };
    let file = dir.join(name);
    // worktree は今のディレクトリから探す。編集されたファイルがその `docs/` の配下になければ何もしない。
    let Ok(root) = find_root(&cwd) else {
        return Ok(());
    };
    let Ok(rel) = file.strip_prefix(root.join("docs")) else {
        return Ok(());
    };
    let rel = format!("docs/{}", slash(rel));
    let (lines, index) = match from_daemon(&root, &rel) {
        Some(found) => found,
        None => {
            let host = PluginHost::load(&root)?;
            let findings = findings_for(&root, &host, &[rel])?;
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

/// 常駐プロセスが動いていれば、編集されたファイル `rel` の検査を頼み、問題の行を返す。
/// 問題の行と、問題を出した本体かプラグインのインデクスを返す。
/// 動いていないか、頼めなければ `None`。常駐プロセスを起動はしない。
fn from_daemon(root: &Path, rel: &str) -> Option<(Vec<String>, String)> {
    let found = repo::locate(root).ok()?;
    let info = instance::running(&found.common)?;
    let reply = http::post_json(
        info.port,
        "/api/check",
        &serde_json::json!({ "root": root, "path": rel }),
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

/// 実行ファイルを MCP サーバー用の置き場に置き、宣言されたプラグインの取得とコンパイルを済ませる。
/// 新しく置いたときは、ユーザーと AI に、MCP サーバーにつなぎ直すよう示す。
/// 失敗してもセッションは止めず、`systemMessage` でユーザーに示す。
fn session_start() -> Result<()> {
    let input = hook_input().unwrap_or_default();
    let mut messages = vec![];
    let mut context = None;
    if let Some(data) = std::env::var_os("CLAUDE_PLUGIN_DATA").filter(|d| !d.is_empty()) {
        match place::for_mcp(Path::new(&data)) {
            Ok(true) => {
                messages.push(
                    "owldex: MCP サーバーの実行ファイルを用意した。owldex の MCP サーバーにつながっていなければ、/mcp で owldex を選んで Reconnect する。Claude Code は失敗した MCP サーバーに 15 分は接続し直さないので、起動し直すだけではつながらない。"
                        .to_string(),
                );
                context = Some(
                    "owldex の MCP サーバーの実行ファイルを、このセッションの起動と同時に用意した。owldex のツールが使えなければ、/mcp で owldex を選んで Reconnect するよう、ユーザーに伝える。起動し直すだけでは 15 分はつながらない。",
                );
            }
            Ok(false) => {}
            Err(e) => messages.push(format!(
                "owldex: MCP サーバーの実行ファイルを用意できない: {e:#}"
            )),
        }
    }
    let dir = hook_dir(&input)?;
    let root = find_root(&dir).unwrap_or(dir);
    let errors = PluginHost::prepare(&root);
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
