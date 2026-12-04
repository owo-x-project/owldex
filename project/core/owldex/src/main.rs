//! owldex の実行ファイル。

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use owldex_check::{AttachedForm, Finding, Registry, Severity};
use owldex_model::{Workspace, code_refs::CodeRefs};
use owldex_plugin_host::PluginHost;
use serde::Serialize;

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
    /// Claude Code のフックから呼ぶ
    #[command(hide = true)]
    Hook {
        #[command(subcommand)]
        hook: Hook,
    },
}

#[derive(Subcommand)]
enum Hook {
    /// 起動時に、宣言されたプラグインの取得とコンパイルを済ませる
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

/// `changed`（リポジトリの直下からのパス）のファイルと、それを参照するファイルの本体の問題に、
/// 見る範囲に `changed` がかかるプラグインの問題を絞らずに加える。
fn findings_for(root: &Path, host: &PluginHost, changed: &[String]) -> Result<Vec<Finding>> {
    let registry = registry(host);
    let code = Arc::new(CodeRefs::scan(root)?);
    let ws = Workspace::load(root)?;
    let all = owldex_check::check(&ws, &code, &registry);
    let mut findings = owldex_check::related(&ws, &code, &all, changed);
    findings.extend(
        host.check_changed(root, Arc::new(ws), code, Some(changed))?
            .into_iter()
            .map(plugin_finding),
    );
    findings.sort();
    findings.dedup();
    Ok(findings)
}

fn plugin_finding(f: owldex_plugin_host::PluginFinding) -> Finding {
    Finding {
        path: f.path,
        line: f.line,
        column: f.column,
        severity: if f.error {
            Severity::Error
        } else {
            Severity::Suggestion
        },
        rule: f.rule,
        message: f.message,
    }
}

/// 編集されたファイルが worktree の `docs/` の配下なら検査し、問題を `additionalContext` で返す。
/// 問題がなければ何も出さない。直さない。
fn post_edit() -> Result<()> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&input) else {
        return Ok(());
    };
    let Some(file) = json["tool_input"]["file_path"].as_str() else {
        return Ok(());
    };
    let cwd = std::env::current_dir().context("今のディレクトリが分からない")?;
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
    let host = PluginHost::load(&root)?;
    let findings = findings_for(&root, &host, &[rel])?;
    if findings.is_empty() {
        return Ok(());
    }
    let context: Vec<String> = findings.iter().map(line).collect();
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(
        &mut out,
        &serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "PostToolUse",
                "additionalContext": context.join("\n"),
            }
        }),
    )?;
    writeln!(out)?;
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
fn slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// 宣言されたプラグインの取得とコンパイルを済ませる。失敗してもセッションは止めず、
/// `systemMessage` でユーザーに示す。
fn session_start() -> Result<()> {
    let cwd = std::env::current_dir().context("今のディレクトリが分からない")?;
    let root = find_root(&cwd).unwrap_or(cwd);
    let errors = PluginHost::prepare(&root);
    if errors.is_empty() {
        return Ok(());
    }
    let mut message = "owldex: プラグインを用意できない。".to_string();
    for e in &errors {
        message.push_str(&format!("\n- {e}"));
    }
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &serde_json::json!({ "systemMessage": message }))?;
    writeln!(out)?;
    Ok(())
}

/// 有効なプラグインの `manifest` から、本体の検査に渡す宣言を作る。
fn registry(host: &PluginHost) -> Registry {
    let mut registry = Registry::default();
    for m in host.manifests() {
        registry
            .attached_forms
            .extend(m.attached_forms.iter().map(|f| AttachedForm {
                kind: f.kind.clone(),
                extension: f.extension.clone(),
            }));
        registry.attributes.extend(m.attributes.iter().cloned());
    }
    registry
}

/// `<パス>:<行>:<桁>: <重さ>[<規則>]: <説明>` の 1 行。
fn line(f: &Finding) -> String {
    format!(
        "{}:{}:{}: {}[{}]: {}",
        f.path,
        f.line,
        f.column,
        f.severity.as_str(),
        f.rule,
        f.message
    )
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
