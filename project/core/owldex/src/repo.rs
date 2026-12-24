//! git の読み取りのコマンドで、リポジトリと worktree の場所を知る。

use std::{
    collections::{BTreeMap, BTreeSet},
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
/// submodule の中のパスは、上のリポジトリでは確かめられないので、その submodule の中で確かめる。
pub fn ignored(root: &Path, paths: &[String]) -> BTreeSet<String> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in paths {
        let repo = submodule_of(root, p).unwrap_or_default();
        let inner = match repo.as_str() {
            "" => p.clone(),
            r => p[r.len() + 1..].to_string(),
        };
        groups.entry(repo).or_default().push(inner);
    }
    let mut found = BTreeSet::new();
    for (repo, inner) in groups {
        let dir = if repo.is_empty() {
            root.to_path_buf()
        } else {
            root.join(&repo)
        };
        found.extend(check_ignore(&dir, &inner).into_iter().map(|p| {
            if repo.is_empty() {
                p
            } else {
                format!("{repo}/{p}")
            }
        }));
    }
    found
}

/// `path`（`root` の直下から）が submodule の中にあるか。
pub fn in_submodule(root: &Path, path: &str) -> bool {
    submodule_of(root, path).is_some()
}

/// `path`（`root` の直下から）を含む、いちばん内側の submodule の場所。`.git` を持つ上のディレクトリで知る。
fn submodule_of(root: &Path, path: &str) -> Option<String> {
    let mut end = path.len();
    while let Some(i) = path[..end].rfind('/') {
        let dir = &path[..i];
        if root.join(dir).join(".git").exists() {
            return Some(dir.to_string());
        }
        end = i;
    }
    None
}

/// `path`（`root` の直下から）のディレクトリが、それを含むリポジトリの索引にある submodule か。
/// 入れ子の worktree や、管理されていない入れ子のリポジトリなら `false`。
pub fn is_submodule(root: &Path, path: &str) -> bool {
    let (dir, inner) = match submodule_of(root, path) {
        Some(repo) => (root.join(&repo), path[repo.len() + 1..].to_string()),
        None => (root.to_path_buf(), path.to_string()),
    };
    let Ok(out) = Command::new("git")
        .args(["ls-files", "--stage", "-z", "--"])
        .arg(&inner)
        .current_dir(dir)
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    // 1 件は `<モード> <オブジェクト> <段>\t<パス>`。submodule のモードは 160000。
    out.stdout.split(|b| *b == 0).any(|entry| {
        let entry = String::from_utf8_lossy(entry);
        entry
            .split_once('\t')
            .is_some_and(|(head, p)| p == inner && head.starts_with("160000 "))
    })
}

/// `paths`（`dir` の直下からのパス）のうち、`dir` のリポジトリで git が無視するもの。
fn check_ignore(dir: &Path, paths: &[String]) -> BTreeSet<String> {
    if paths.is_empty() {
        return BTreeSet::new();
    }
    let child = Command::new("git")
        .args(["check-ignore", "--stdin", "-z"])
        .current_dir(dir)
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

/// `rev` の版で、`dir` の下にあるファイル。worktree の直下からのパス。
pub fn files_at(root: &Path, rev: &str, dir: &str) -> Vec<String> {
    let out = Command::new("git")
        .args([
            "ls-tree",
            "-r",
            "-z",
            "--name-only",
            "--full-tree",
            rev,
            "--",
        ])
        .arg(format!("{dir}/"))
        .current_dir(root)
        .stderr(Stdio::null())
        .output();
    out.ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split('\0')
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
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

/// `args` の git を動かし、NUL で区切ったパスの並びを読む。索引の更新を書き込ませない。
fn paths(root: &Path, args: &[&str]) -> Vec<String> {
    let out = Command::new("git")
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .current_dir(root)
        .stderr(Stdio::null())
        .output();
    out.map(|o| {
        String::from_utf8_lossy(&o.stdout)
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

/// `rev` の版と作業ツリーで中身の違うファイル。git に足していないファイルも含む。worktree の直下からのパス。
pub fn changed_files(root: &Path, rev: &str) -> BTreeSet<String> {
    let mut found = paths(
        root,
        &["diff", "--name-only", "--no-renames", "-z", rev, "--"],
    );
    found.extend(paths(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    ));
    found.into_iter().collect()
}

/// `rev` の版で、`words` のどれかを含むテキストのファイル。worktree の直下からのパス。
pub fn files_with(root: &Path, rev: &str, words: &[&str]) -> Vec<String> {
    let mut args = vec!["grep", "--no-color", "-l", "-z", "-I", "-F", "--full-name"];
    for w in words {
        args.extend(["-e", w]);
    }
    args.extend([rev, "--"]);
    let head = format!("{rev}:");
    paths(root, &args)
        .iter()
        .filter_map(|p| p.strip_prefix(&head))
        .map(str::to_string)
        .collect()
}

/// `HEAD` と `rev` が分かれたコミット。
pub fn merge_base(root: &Path, rev: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["merge-base", "HEAD", rev])
        .current_dir(root)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args([
                "-c",
                "user.name=owldex",
                "-c",
                "user.email=owldex@example.com",
            ])
            .args([
                "-c",
                "protocol.file.allow=always",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // owldex-test: workspace.submodules
    #[test]
    fn submodule_の中は_submodule_の無視の設定で確かめる() {
        let base =
            std::env::temp_dir().join(format!("owldex-repo-{}-submodule", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sub = base.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        git(&sub, &["init", "-q"]);
        std::fs::write(sub.join(".gitignore"), "target/\n").unwrap();
        git(&sub, &["add", "-A"]);
        git(&sub, &["commit", "-qm", "sub"]);
        let root = base.join("root");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q"]);
        std::fs::write(root.join(".gitignore"), "out/\n").unwrap();
        git(
            &root,
            &[
                "submodule",
                "add",
                "-q",
                sub.to_str().unwrap(),
                "vendor/sub",
            ],
        );
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-qm", "root"]);
        std::fs::create_dir_all(root.join("nested")).unwrap();
        git(&root.join("nested"), &["init", "-q"]);

        let paths: Vec<String> = ["out/a", "src/a", "vendor/sub/target/a", "vendor/sub/src/a"]
            .map(String::from)
            .to_vec();
        let found = ignored(&root, &paths);
        assert_eq!(
            found,
            BTreeSet::from(["out/a".to_string(), "vendor/sub/target/a".to_string()])
        );
        assert!(is_submodule(&root, "vendor/sub"));
        assert!(!is_submodule(&root, "nested"));
        assert!(!is_submodule(&root, "vendor"));
        assert!(in_submodule(&root, "vendor/sub/src/a"));
        assert!(!in_submodule(&root, "vendor/sub"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
