//! git の読み取りのコマンドで、リポジトリと worktree の場所を知る。

use std::{
    collections::BTreeSet,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail};

/// worktree の直下と、git の共通ディレクトリ。
pub struct Repo {
    pub toplevel: PathBuf,
    pub common: PathBuf,
}

/// `dir` を含む worktree の直下と、git の共通ディレクトリ。
pub fn locate(dir: &Path) -> Result<Repo> {
    let out = Command::new("git")
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-common-dir",
        ])
        .current_dir(dir)
        .stderr(Stdio::null())
        .output()
        .context("git を起動できない")?;
    if !out.status.success() {
        bail!("git のリポジトリの中ではない: {}", dir.display());
    }
    let text = String::from_utf8(out.stdout).context("git の出力が UTF-8 ではない")?;
    let [top, common] = text.lines().collect::<Vec<_>>()[..] else {
        bail!("git の出力を読めない: {text}");
    };
    Ok(Repo {
        toplevel: canonical(Path::new(top)),
        common: canonical(Path::new(common)),
    })
}

/// 1 つの worktree。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeInfo {
    /// git が `<共通ディレクトリ>/worktrees/<名前>` に付けた名前。メインの worktree は空。
    pub name: String,
    pub root: PathBuf,
    /// 切り出しているブランチの名前。HEAD がブランチを指していなければ `None`。
    pub branch: Option<String>,
}

/// リポジトリの worktree の一覧。ディレクトリのない worktree と bare のものは除く。
pub fn worktrees(any_root: &Path) -> Result<Vec<WorktreeInfo>> {
    let out = Command::new("git")
        .args(["worktree", "list", "--porcelain", "-z"])
        .current_dir(any_root)
        .stderr(Stdio::null())
        .output()
        .context("git を起動できない")?;
    if !out.status.success() {
        bail!("worktree の一覧を取れない: {}", any_root.display());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut list = vec![];
    let mut first = true;
    // 1 件ごとに、属性が NUL で区切られ、件の終わりに NUL が重なる。
    for record in text.split("\0\0") {
        let mut path = None;
        let mut bare = false;
        let mut branch = None;
        for field in record.split('\0') {
            if let Some(p) = field.strip_prefix("worktree ") {
                path = Some(PathBuf::from(p));
            } else if let Some(b) = field.strip_prefix("branch ") {
                branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_string());
            } else if field == "bare" {
                bare = true;
            }
        }
        let Some(path) = path else { continue };
        let is_main = std::mem::replace(&mut first, false);
        if bare || !path.is_dir() {
            continue;
        }
        let name = if is_main {
            String::new()
        } else {
            match worktree_name(&path) {
                Some(n) => n,
                None => continue,
            }
        };
        list.push(WorktreeInfo {
            name,
            root: canonical(&path),
            branch,
        });
    }
    Ok(list)
}

/// worktree の `.git` のファイルが指す `<共通ディレクトリ>/worktrees/<名前>` の名前。
pub fn worktree_name(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join(".git")).ok()?;
    let gitdir = text.lines().find_map(|l| l.strip_prefix("gitdir: "))?;
    Path::new(gitdir.trim())
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
}

/// `paths`（`root` の直下からのパス）のうち、git が無視するもの。
pub fn ignored(root: &Path, paths: &[String]) -> BTreeSet<String> {
    if paths.is_empty() {
        return BTreeSet::new();
    }
    let child = Command::new("git")
        .args(["check-ignore", "--stdin", "-z"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return BTreeSet::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        let mut input = Vec::new();
        for p in paths {
            input.extend_from_slice(p.as_bytes());
            input.push(0);
        }
        let _ = stdin.write_all(&input);
    }
    let Ok(out) = child.wait_with_output() else {
        return BTreeSet::new();
    };
    out.stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect()
}

/// シンボリックリンクをたどった形。たどれなければそのまま。
pub fn canonical(path: &Path) -> PathBuf {
    let p = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    strip_verbatim(p)
}

/// Windows の `canonicalize` が付ける `\\?\` を外す。
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest.to_string()),
        _ => p,
    }
}

/// `git show <rev>:<path>` で読んだ、`rev` の版の `path`（worktree の直下から）の中身。
/// `rev` にそのファイルがない、または `rev` がなければ `None`。改行は LF にそろえる。
pub fn show(root: &Path, rev: &str, path: &str) -> Option<String> {
    let out = Command::new("git")
        .arg("show")
        .arg(format!("{rev}:{path}"))
        .current_dir(root)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"))
}

/// `rev` が指すものがあるか（`git show <rev>:` で木を読めるか）。
pub fn has_rev(root: &Path, rev: &str) -> bool {
    Command::new("git")
        .arg("show")
        .arg(format!("{rev}:"))
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Git の ref を固定したコミット ID にする。差分集計のキャッシュのキーにも使う。
pub fn resolve_rev(root: &Path, rev: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["rev-parse", "--verify", &format!("{rev}^{{commit}}")])
        .current_dir(root)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
