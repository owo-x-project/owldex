//! owldex の実行ファイル。

use std::{
    io::Write,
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
                    .map(|f| Finding {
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
                    }),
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
        Command::Hook {
            hook: Hook::SessionStart,
        } => {
            // フックはセッションを止めない。
            if let Err(e) = session_start() {
                eprintln!("owldex: {e:#}");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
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
