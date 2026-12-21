//! 常駐プロセスを 1 つだけ動かすための、錠と状態のファイル。
//!
//! 置き場は OS の一時ディレクトリに置くリポジトリごとの場所。錠（`daemon.lock`）は常駐プロセスが持ち続け、
//! 持てるのは 1 プロセスだけとする。錠が持たれていれば常駐プロセスが動いている。
//! `daemon.json` には待ち受けのポート、プロセス ID、owldex の版を書く。
//! `next-version` は、入れ替わる先の版。入れ替わりの間だけ置く。

use std::{
    fs::{File, OpenOptions},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// `daemon.json` の中身。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DaemonInfo {
    pub port: u16,
    pub pid: u32,
    /// 版を書かない古い常駐プロセスは、どの版よりも古いものとして扱う
    #[serde(default)]
    pub version: String,
}

/// この owldex が属する配布の版。
pub fn version() -> &'static str {
    owldex_plugin_host::release_version()
}

/// 版 `a` が `b` より古いか。番号の大小だけで比べる。
pub fn older(a: &str, b: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> { v.split('.').map(|n| n.parse().unwrap_or(0)).collect() };
    parse(a) < parse(b)
}

/// OS の一時ディレクトリに置くリポジトリごとの場所。
pub fn state_dir(common: &Path) -> PathBuf {
    let common = common.to_string_lossy();
    #[cfg(windows)]
    let common = common.replace('\\', "/");
    let hash = Sha256::digest(common.as_bytes());
    std::env::temp_dir().join(format!("owldex-{hash:x}"))
}

fn lock_path(dir: &Path) -> PathBuf {
    dir.join("daemon.lock")
}

fn info_path(dir: &Path) -> PathBuf {
    dir.join("daemon.json")
}

fn open_lock(dir: &Path) -> Result<File> {
    std::fs::create_dir_all(dir).with_context(|| format!("{} を作れない", dir.display()))?;
    let path = lock_path(dir);
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("{} を開けない", path.display()))
}

/// 錠を取る。取れたら、プロセスが終わるまで持ち続けるファイルを返す。ほかのプロセスが持っていれば `None`。
pub fn take_lock(dir: &Path) -> Result<Option<File>> {
    let file = open_lock(dir)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => {
            Err(e).with_context(|| format!("{} の錠を取れない", lock_path(dir).display()))
        }
    }
}

/// 常駐プロセスが錠を持っているか。
fn locked(dir: &Path) -> Result<bool> {
    // 取れたら、すぐに放す（ファイルを閉じると放される）。
    Ok(take_lock(dir)?.is_none())
}

/// `daemon.json` を、一時ファイルから置き換えて書く。
pub fn write_info(dir: &Path, info: &DaemonInfo) -> Result<()> {
    let tmp = dir.join(format!("daemon.json.{}", info.pid));
    std::fs::write(&tmp, serde_json::to_vec(info)?)
        .with_context(|| format!("{} を書けない", tmp.display()))?;
    std::fs::rename(&tmp, info_path(dir))
        .with_context(|| format!("{} を置けない", info_path(dir).display()))
}

/// 自分の書いた `daemon.json` を消す。
pub fn remove_info(dir: &Path, pid: u32) {
    if read_info(dir).is_some_and(|i| i.pid == pid) {
        let _ = std::fs::remove_file(info_path(dir));
    }
}

/// 錠を取った常駐プロセスが、前に残った `daemon.json` を消す。
pub fn remove_stale_info(dir: &Path) {
    let _ = std::fs::remove_file(info_path(dir));
}

fn next_version_path(dir: &Path) -> PathBuf {
    dir.join("next-version")
}

/// 止めるよう頼まれた常駐プロセスが、入れ替わる先の版を残す。
pub fn write_next_version(dir: &Path, version: &str) -> Result<()> {
    let path = next_version_path(dir);
    std::fs::write(&path, version).with_context(|| format!("{} を書けない", path.display()))
}

/// 錠を取った常駐プロセスが、動き始めてよいかを決める。`next-version` より古ければ `false`。
/// 動き始めるなら `next-version` を消す。
pub fn may_start(dir: &Path) -> bool {
    let path = next_version_path(dir);
    if let Ok(next) = std::fs::read_to_string(&path)
        && older(version(), next.trim())
    {
        return false;
    }
    let _ = std::fs::remove_file(&path);
    true
}

fn read_info(dir: &Path) -> Option<DaemonInfo> {
    let text = std::fs::read(info_path(dir)).ok()?;
    serde_json::from_slice(&text).ok()
}

/// 動いている常駐プロセス。動いていなければ `None`。起動はしない。
pub fn running(common: &Path) -> Option<DaemonInfo> {
    let dir = state_dir(common);
    if !dir.is_dir() || !locked(&dir).unwrap_or(false) {
        return None;
    }
    read_info(&dir)
}

/// 常駐プロセスが動いていなければ起動し、つなげるようになるまで待つ。
/// 動いている常駐プロセスがこの owldex より古い版なら、止めるよう頼み、止まってから起動し直す。
/// `root` は常駐プロセスに渡す worktree の直下。
// owldex-impl: workspace.newest-version
pub fn ensure_running(root: &Path, common: &Path) -> Result<DaemonInfo> {
    crate::detach::require_attached(root)?;
    let dir = state_dir(common);
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut last_spawn: Option<Instant> = None;
    loop {
        if locked(&dir)? {
            if let Some(info) = read_info(&dir)
                && TcpStream::connect_timeout(
                    &([127, 0, 0, 1], info.port).into(),
                    Duration::from_millis(500),
                )
                .is_ok()
            {
                if !older(&info.version, version()) {
                    return Ok(info);
                }
                // 頼まれた常駐プロセスは `daemon.json` を消してから止まるので、頼むのは一度で済む。
                // 頼めなければ、次の回でまた頼む。
                let _ = crate::http::post_json(
                    info.port,
                    "/api/shutdown",
                    &serde_json::json!({ "version": version() }),
                    Some(Duration::from_secs(5)),
                );
            }
        } else if last_spawn.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            // 錠が取れる、つまり動いていない。起動した常駐プロセスが錠を取る。
            // 並んで起動したものは、錠を取れずに終わる。
            spawn(root, common)?;
            last_spawn = Some(Instant::now());
        }
        if Instant::now() > deadline {
            bail!("常駐プロセスを起動できない");
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// 常駐プロセスを、呼んだプロセスから切り離して起動する。
fn spawn(root: &Path, common: &Path) -> Result<()> {
    let exe = std::env::current_exe().context("実行ファイルの場所が分からない")?;
    let mut cmd = Command::new(exe);
    cmd.arg("daemon")
        .arg(root)
        // 自分と同じ配布の版で動かす。置いてある版のまま動くときも、環境変数の版を引き継がない。
        .env("OWLDEX_RELEASE_VERSION", version())
        // worktree を消すときの邪魔にならないよう、共通ディレクトリで動かす。
        .current_dir(common)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut cmd);
    cmd.spawn().context("常駐プロセスを起動できない")?;
    Ok(())
}

#[cfg(unix)]
fn detach(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // 呼んだプロセスのグループに届くシグナルを受けないよう、別のグループにする。
    cmd.process_group(0);
}

#[cfg(windows)]
fn detach(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn detach(_cmd: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 版は番号の大小で比べる() {
        assert!(older("0.9.0", "0.10.0"));
        assert!(older("0.1.0", "0.1.1"));
        assert!(older("", "0.1.0"));
        assert!(!older("0.1.0", "0.1.0"));
        assert!(!older("1.0.0", "0.99.99"));
    }
}
