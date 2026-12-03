//! owldex の実行ファイル。

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use owldex_check::{Finding, Registry, Severity};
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
            // プラグインホストができるまでは、有効なプラグインの宣言はない。
            let registry = Registry::default();
            let (findings, fixed) = if fix {
                let outcome = owldex_check::fix(&root, &registry)?;
                (outcome.remaining, outcome.fixed)
            } else {
                (owldex_check::check_dir(&root, &registry)?, vec![])
            };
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
                for f in &fixed {
                    writeln!(out, "{}", line(f, "fixed"))?;
                }
                for f in &findings {
                    writeln!(out, "{}", line(f, f.severity.as_str()))?;
                }
            }
            let failed = findings.iter().any(|f| f.severity == Severity::Error);
            Ok(if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
    }
}

/// `<パス>:<行>:<桁>: <重さ>[<規則>]: <説明>` の 1 行。
fn line(f: &Finding, label: &str) -> String {
    format!(
        "{}:{}:{}: {label}[{}]: {}",
        f.path, f.line, f.column, f.rule, f.message
    )
}

/// `docs/` を持つディレクトリを、今のディレクトリから上にたどって探す。
fn find_root(start: &Path) -> Result<PathBuf> {
    for dir in start.ancestors() {
        if dir.join("docs").is_dir() {
            return Ok(dir.to_path_buf());
        }
    }
    bail!("`docs/` が見つからない: {}", start.display())
}
