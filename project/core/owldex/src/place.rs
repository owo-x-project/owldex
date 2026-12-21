//! MCP サーバー用の置き場。MCP サーバーの宣言は、版のつかない `${CLAUDE_PLUGIN_DATA}/owldex`
//! （Windows では `owldex.exe`）を指す。置いた実行ファイルの配布の版は、隣の `release` に記す。
//!
//! 起動時のフックは、自分の実行ファイルをそこに置く。MCP サーバーは起動したとき、宣言が渡す配布の版と
//! `release` を比べ、違えば宣言の版の実行ファイルを用意して置き直し、それを起動する。版が上がったあとの
//! 最初の起動や、セッションの途中のプラグインの更新でも、宣言の指す場所に実行ファイルがあるようにする。
//!
//! 版ごとの実行ファイルは `${CLAUDE_PLUGIN_DATA}/<版>/owldex` に置く。フックから起動された起動スクリプトの
//! 置き場と同じ場所で、版のディレクトリの `last-used` の更新時刻で使われているかを見て、ほかの版を片付ける。

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

/// 使われていない版を残しておく長さ。
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// 実行ファイルを取得する GitHub Releases の場所。起動スクリプトと同じ。
const BASE_URL: &str = "https://github.com/owo-x-project/owldex/releases/download";

fn exe_name() -> String {
    format!("owldex{}", std::env::consts::EXE_SUFFIX)
}

fn release_file(data: &Path) -> PathBuf {
    data.join("release")
}

fn placed_release(data: &Path) -> Option<String> {
    std::fs::read_to_string(release_file(data))
        .ok()
        .map(|v| v.trim().to_string())
}

/// 起動時のフックが、自分の実行ファイルを `data` の版のつかない場所に置く。新しく置いたら `true`。
// owldex-impl: distribution.mcp-always-current
pub fn for_mcp(data: &Path) -> Result<bool> {
    let version = owldex_plugin_host::release_version();
    // 起動スクリプトの置き場と同じ場所なら、使ったことを記す。記せなくても構わない。
    let dir = data.join(version);
    if dir.join(exe_name()).is_file() {
        let _ = touch(&dir.join("last-used"));
    }
    if data.join(exe_name()).is_file() && placed_release(data).as_deref() == Some(version) {
        return Ok(false);
    }
    let exe = std::env::current_exe().context("自分の実行ファイルの場所が分からない")?;
    place(data, &exe, version)?;
    clean(data, version);
    Ok(true)
}

/// MCP サーバーが起動したときに、宣言の配布の版の実行ファイルを用意する。
/// 自分が版のつかない置き場から起動され、置いた版が宣言の版と違うときだけ、起動し直す実行ファイルを返す。
/// 用意できなければ、その旨を標準エラー出力に示し、自分のまま動く。
// owldex-impl: distribution.mcp-always-current
pub fn current_for_mcp() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let data = exe.parent()?;
    if exe.file_name()? != std::ffi::OsStr::new(&exe_name()) {
        return None;
    }
    let placed = placed_release(data)?;
    let wanted = std::env::var("OWLDEX_RELEASE_VERSION").ok()?;
    if wanted == placed || !owldex_plugin_host::valid_release_version(&wanted) {
        return None;
    }
    match prepare_version(data, &wanted) {
        Ok(target) => Some(target),
        Err(e) => {
            eprintln!(
                "owldex: 版 {wanted} の実行ファイルを用意できない。版 {placed} のまま動く: {e:#}"
            );
            // 中身は置いてある版なので、常駐プロセスの世代と公式のプラグインの取得にも、その版を使う。
            owldex_plugin_host::use_release_version(&placed);
            None
        }
    }
}

/// `data/<版>/owldex` を用意し、版のつかない場所にも置いて、版の実行ファイルのパスを返す。
fn prepare_version(data: &Path, version: &str) -> Result<PathBuf> {
    let dir = data.join(version);
    let target = dir.join(exe_name());
    std::fs::create_dir_all(&dir).with_context(|| format!("{} を作れない", dir.display()))?;
    touch(&dir.join("last-used"))
        .with_context(|| format!("{} を作れない", dir.join("last-used").display()))?;
    if !target.is_file() {
        fetch_verified(&target, version)?;
    }
    // 置き直せなくても、版の実行ファイルは使える。次の起動でまた試す。
    if let Err(e) = place(data, &target, version) {
        eprintln!("owldex: {e:#}");
    }
    clean(data, version);
    Ok(target)
}

/// この実行ファイルが向けられたターゲット。起動スクリプトのものと同じ名前。
fn target_triple() -> Result<&'static str> {
    use std::env::consts::{ARCH, OS};
    Ok(match (OS, ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-musl",
        ("linux", "aarch64") => "aarch64-unknown-linux-musl",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        // Arm の Windows でも x64 のエミュレーションで動かす。
        ("windows", _) => "x86_64-pc-windows-msvc",
        _ => bail!("この OS と CPU（{OS} {ARCH}）には対応していない"),
    })
}

/// 起動スクリプト（sh）に書き込んだ、版の番号とターゲットのチェックサムを読む。
fn launcher_checksum(launcher: &str, target: &str) -> (Option<String>, Option<String>) {
    let value = |key: &str| {
        launcher.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?.strip_prefix("=\"")?;
            Some(rest.strip_suffix('"')?.to_string())
        })
    };
    let key = format!("sha256_{}", target.replace('-', "_"));
    (value("version"), value(&key))
}

/// 宣言の版の実行ファイルを取得し、プラグインの起動スクリプトに入れたチェックサムで確かめてから置く。
/// チェックサムは取得元から取らない。
// owldex-impl: distribution.verify
fn fetch_verified(target: &Path, version: &str) -> Result<()> {
    let triple = target_triple()?;
    let root = std::env::var_os("OWLDEX_PLUGIN_ROOT")
        .filter(|r| !r.is_empty())
        .context("プラグインの場所（OWLDEX_PLUGIN_ROOT）が分からない")?;
    let launcher_path = Path::new(&root).join("bin").join("owldex");
    let launcher = std::fs::read_to_string(&launcher_path)
        .with_context(|| format!("{} を読めない", launcher_path.display()))?;
    let (launcher_version, sha256) = launcher_checksum(&launcher, triple);
    if launcher_version.as_deref() != Some(version) {
        bail!(
            "起動スクリプトの版（{}）が宣言の版と違う",
            launcher_version.unwrap_or_default()
        );
    }
    let sha256 = sha256
        .filter(|s| !s.is_empty())
        .context("起動スクリプトにチェックサムがない")?;
    let url = format!(
        "{BASE_URL}/v{version}/owldex-{triple}{}",
        std::env::consts::EXE_SUFFIX
    );
    // Claude Code は MCP サーバーとの接続を 30 秒ほどで打ち切るので、それより短く待つ。
    let bytes = owldex_plugin_host::download(&url, Duration::from_secs(20))
        .map_err(|e| anyhow::anyhow!("{url} を取得できない: {e}"))?;
    if format!("{:x}", Sha256::digest(&bytes)) != sha256 {
        bail!("{url} のチェックサムが合わない。取得したものは使わない");
    }
    let dir = target.parent().context("置き場が分からない")?;
    let temp = dir.join(format!(".{}.{}.tmp", exe_name(), std::process::id()));
    std::fs::write(&temp, &bytes).with_context(|| format!("{} を書けない", temp.display()))?;
    set_executable(&temp)?;
    // 同時に動いた別のプロセスが先に置いていれば、それを使う。
    if let Err(e) = std::fs::rename(&temp, target) {
        let _ = std::fs::remove_file(&temp);
        if !target.is_file() {
            return Err(e).with_context(|| format!("{} を置けない", target.display()));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("{} を実行できるようにできない", path.display()))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<()> {
    Ok(())
}

/// `from` を `data` の版のつかない場所に置き、`release` に版を記す。
/// 同時に動いたほかのプロセスとぶつからないよう、プロセスごとの一時ファイルに置いてから名前を変える。
fn place(data: &Path, from: &Path, version: &str) -> Result<()> {
    std::fs::create_dir_all(data).with_context(|| format!("{} を作れない", data.display()))?;
    let name = exe_name();
    let target = data.join(&name);
    let pid = std::process::id();
    remove_old(data);
    let temp = data.join(format!(".{name}.{pid}.tmp"));
    let _ = std::fs::remove_file(&temp);
    if std::fs::hard_link(from, &temp).is_err() {
        std::fs::copy(from, &temp)
            .with_context(|| format!("{} を {} に写せない", from.display(), temp.display()))?;
    }
    if std::fs::rename(&temp, &target).is_err() {
        // Windows では動いている実行ファイルを置き換えられないが、名前は変えられる。
        let old = data.join(format!(".{name}.{pid}.old"));
        let moved = std::fs::rename(&target, &old).is_ok();
        if let Err(e) = std::fs::rename(&temp, &target) {
            if moved {
                let _ = std::fs::rename(&old, &target);
            }
            let _ = std::fs::remove_file(&temp);
            return Err(e).with_context(|| format!("{} を置けない", target.display()));
        }
    }
    let stamp = data.join(format!(".release.{pid}.tmp"));
    std::fs::write(&stamp, version).with_context(|| format!("{} を書けない", stamp.display()))?;
    std::fs::rename(&stamp, release_file(data))
        .with_context(|| format!("{} を置けない", release_file(data).display()))
}

/// 置き換えたときに名前を変えて残した古い実行ファイルを消す。動いているものは消せないので残す。
fn remove_old(data: &Path) {
    let Ok(entries) = std::fs::read_dir(data) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(".owldex") && name.ends_with(".old") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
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

/// `exe` を同じ引数で起動し直す。Unix では今のプロセスを置き換え、Windows では子として起動して
/// 標準入出力を引き継ぎ、終わるのを待ってその終了コードで終わる。
pub fn run_instead(exe: &Path) -> ! {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(std::env::args_os().skip(1));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = cmd.exec();
        eprintln!("owldex: {} を起動できない: {e}", exe.display());
        std::process::exit(1);
    }
    #[cfg(not(unix))]
    {
        match cmd.status() {
            Ok(status) => std::process::exit(status.code().unwrap_or(1)),
            Err(e) => {
                eprintln!("owldex: {} を起動できない: {e}", exe.display());
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 起動スクリプトから版とターゲットのチェックサムを読む() {
        let launcher = "#!/bin/sh\nversion=\"0.5.0\"\nsha256_x86_64_apple_darwin=\"abc\"\nsha256_aarch64_apple_darwin=\"def\"\n";
        assert_eq!(
            launcher_checksum(launcher, "aarch64-apple-darwin"),
            (Some("0.5.0".to_string()), Some("def".to_string()))
        );
        assert_eq!(
            launcher_checksum(launcher, "x86_64-pc-windows-msvc"),
            (Some("0.5.0".to_string()), None)
        );
    }
}
