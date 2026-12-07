//! MCP サーバー用の置き場。起動時のフックが、自分の実行ファイルを
//! `${CLAUDE_PLUGIN_DATA}/<版>/owldex`（Windows では `owldex.exe`）に置く。
//!
//! 版のディレクトリの `last-used` の更新時刻で使われているかを見て、起動スクリプトの置き場と
//! 同じ決まりでほかの版を片付ける。

use std::{
    path::Path,
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result};

/// 使われていない版を残しておく長さ。
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// `data` の下の自分の版のディレクトリに実行ファイルを置く。新しく置いたら `true`。
pub fn for_mcp(data: &Path) -> Result<bool> {
    let version = owldex_plugin_host::release_version();
    let dir = data.join(version);
    let name = format!("owldex{}", std::env::consts::EXE_SUFFIX);
    let target = dir.join(&name);
    let last_used = dir.join("last-used");
    if target.is_file() {
        // 更新時刻を新しくできなくても、置いてあるものは使える。
        let _ = touch(&last_used);
        return Ok(false);
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("{} を作れない", dir.display()))?;
    touch(&last_used).with_context(|| format!("{} を作れない", last_used.display()))?;
    let exe = std::env::current_exe().context("自分の実行ファイルの場所が分からない")?;
    // 同時に動いた別のフックとぶつからないよう、プロセスごとの一時ファイルに置いてから名前を変える。
    let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&temp);
    if std::fs::hard_link(&exe, &temp).is_err() {
        std::fs::copy(&exe, &temp)
            .with_context(|| format!("{} を {} に写せない", exe.display(), temp.display()))?;
    }
    if let Err(e) = std::fs::rename(&temp, &target) {
        let _ = std::fs::remove_file(&temp);
        return Err(e).with_context(|| format!("{} を置けない", target.display()));
    }
    clean(data, version);
    Ok(true)
}

/// `last-used` を作るか、更新時刻を今にする。
fn touch(path: &Path) -> std::io::Result<()> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.set_modified(SystemTime::now())
}

/// `last-used` の更新時刻が古いか、`last-used` のないほかの版のディレクトリを消す。
/// 消せないもの（Windows で動いている実行ファイルなど）は残す。
fn clean(data: &Path, version: &str) {
    let Ok(entries) = std::fs::read_dir(data) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        if entry.file_name() == version || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        let stale = match std::fs::metadata(path.join("last-used")).and_then(|m| m.modified()) {
            Ok(modified) => now.duration_since(modified).is_ok_and(|age| age > KEEP),
            Err(_) => true,
        };
        if stale {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}
