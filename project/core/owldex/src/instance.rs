//! 常駐プロセスを 1 つだけ動かすための、錠と状態のファイル。
//!
//! 置き場は `<git の共通ディレクトリ>/owldex/`。錠（`daemon.lock`）は常駐プロセスが持ち続け、
//! 持てるのは 1 プロセスだけとする。錠が持たれていれば常駐プロセスが動いている。
//! `daemon.json` には待ち受けのポートとプロセス ID を書く。

use std::{
    fs::{File, OpenOptions},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// `daemon.json` の中身。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DaemonInfo {
    pub port: u16,
    pub pid: u32,
}

/// `<git の共通ディレクトリ>/owldex/`。
pub fn state_dir(common: &Path) -> PathBuf {
    common.join("owldex")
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
/// `root` は常駐プロセスに渡す worktree の直下。
pub fn ensure_running(root: &Path, common: &Path) -> Result<DaemonInfo> {
    let dir = state_dir(common);
    let deadline = Instant::now() + Duration::from_secs(20);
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
                return Ok(info);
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
