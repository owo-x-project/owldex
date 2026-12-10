//! git の共通ディレクトリの `owldex/plugins/` に置く、wasm、コンパイル済みのキャッシュ、`manifest` の結果。
//!
//! すべての worktree で 1 つの置き場を使う。ファイルはプラグインの名前と、そのプラグインを見分けるキー
//! （公式と URL は取得元、パスは worktree の直下と宣言のパスから作る）で名付けるので、宣言の違う worktree が
//! 並んでも互いに置き換えず、同じ取得元のプラグインは worktree をまたいで 1 組だけ置く。

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde::{Deserialize, Serialize};
use wasmtime::component::Component;

use crate::{Declaration, Error, Manifest, PluginHost, Source, fetch};

const OWLDEX_VERSION: &str = env!("CARGO_PKG_VERSION");

/// これより長く使われていないプラグインのファイルは片付ける。
const UNUSED: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// 書きかけの一時ファイルを、書いたプロセスが止まったものとみなすまでの時間。
const STALE_TMP: Duration = Duration::from_secs(24 * 60 * 60);

/// `<名前>.<キー>.manifest.json` の中身。
#[derive(Serialize, Deserialize)]
struct Saved {
    /// コンパイルした owldex の版。変わったらコンパイルし直す
    owldex: String,
    /// 取得元。宣言と違えば、取得し直してコンパイルし直す。記録のない古いものは違うものとして扱う
    #[serde(default)]
    source: Option<Source>,
    manifest: Manifest,
}

pub(crate) struct Store {
    /// 宣言を読んだ worktree の直下。パスの宣言はここから読む。
    root: PathBuf,
    dir: PathBuf,
}

impl Store {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            dir: plugin_dir(root),
        }
    }

    fn file(&self, name: &str, key: &str, suffix: &str) -> PathBuf {
        self.dir.join(format!("{name}.{key}{suffix}"))
    }

    /// パスの宣言の wasm を読む。公式と URL のものは `None`。
    fn path_bytes(&self, decl: &Declaration) -> Result<Option<Vec<u8>>, Error> {
        match &decl.source {
            Source::Path(p) => {
                let path = self.root.join(p);
                std::fs::read(&path)
                    .map(Some)
                    .map_err(|e| Error::io(&path, e))
            }
            _ => Ok(None),
        }
    }

    /// 宣言されたプラグインを、キャッシュが使えればそこから、使えなければコンパイルして読み込む。
    /// 公式と URL のプラグインは、記録した取得元が宣言と合い、置いた wasm があれば通信しない。
    pub fn prepare(
        &self,
        host: &PluginHost,
        decl: &Declaration,
    ) -> Result<(Manifest, Component), Error> {
        let name = decl.name.as_str();
        let local = self.path_bytes(decl)?;
        let key = self.key(&decl.source);
        let saved = self.saved(name, &key);
        let recorded = saved
            .as_ref()
            .is_some_and(|s| s.source.as_ref() == Some(&decl.source));
        let stored = || std::fs::read(self.file(name, &key, ".wasm")).ok();
        let bytes = match (&decl.source, local) {
            (_, Some(bytes)) => bytes,
            (Source::Official(v), None) => match stored().filter(|_| recorded) {
                Some(bytes) => bytes,
                None => download(name, &fetch::official_url(name, v))?,
            },
            (Source::Url(u), None) => match stored().filter(|_| recorded) {
                Some(bytes) => bytes,
                None => download(name, u)?,
            },
            (Source::Path(_), None) => unreachable!("パスの宣言は先に読んだ"),
        };
        if recorded
            && let Some(saved) = saved
            && let Some(cached) = self.cached(host, name, &key, saved, &bytes)
        {
            self.touch(name, &key);
            return Ok(cached);
        }

        let component = Component::new(&host.engine, &bytes)
            .map_err(|e| Error::plugin(name, format!("コンポーネントとして読めない: {e}")))?;
        let manifest = host.inspect(name, &component)?;
        if manifest.name != name {
            return Err(Error::plugin(
                name,
                format!("`manifest` の名前 `{}` が宣言の名前と違う", manifest.name),
            ));
        }
        let compiled = component
            .serialize()
            .map_err(|e| Error::plugin(name, format!("コンパイル済みの形にできない: {e}")))?;
        let saved = serde_json::to_vec_pretty(&Saved {
            owldex: OWLDEX_VERSION.to_string(),
            source: Some(decl.source.clone()),
            manifest: manifest.clone(),
        })
        .map_err(|e| Error::plugin(name, e))?;
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::io(&self.dir, e))?;
        // 記録を先に消し、最後に書く。途中で止まっても、古い記録が新しい wasm と組にならない。
        remove(&self.file(name, &key, ".manifest.json"))?;
        write(&self.file(name, &key, ".wasm"), &bytes)?;
        write(&self.file(name, &key, ".cwasm"), &compiled)?;
        write(&self.file(name, &key, ".manifest.json"), &saved)?;
        Ok((manifest, component))
    }

    /// 引き継ぎの計画では、ファイルの取得とキャッシュの更新を行わない。
    pub fn load_existing(
        &self,
        host: &PluginHost,
        decl: &Declaration,
    ) -> Result<(Manifest, Component), Error> {
        let name = decl.name.as_str();
        let key = self.key(&decl.source);
        let cached = self
            .saved(name, &key)
            .filter(|s| s.source.as_ref() == Some(&decl.source));
        let stored = || {
            cached
                .as_ref()
                .and_then(|_| std::fs::read(self.file(name, &key, ".wasm")).ok())
        };
        let bytes = match &decl.source {
            Source::Path(path) => {
                let path = self.root.join(path);
                match std::fs::read(&path) {
                    Ok(bytes) => bytes,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        stored().ok_or_else(|| Error::io(&path, error))?
                    }
                    Err(error) => return Err(Error::io(&path, error)),
                }
            }
            _ => stored().ok_or_else(|| {
                Error::plugin(name, "準備済みの wasm がない。owldex attach で用意する")
            })?,
        };
        if let Some(saved) = cached
            && let Some(component) = self.cached(host, name, &key, saved, &bytes)
        {
            return Ok(component);
        }
        let component = Component::new(&host.engine, &bytes).map_err(|e| Error::plugin(name, e))?;
        let manifest = host.inspect(name, &component)?;
        if manifest.name != name {
            return Err(Error::plugin(name, "manifest の名前が宣言と違う"));
        }
        Ok((manifest, component))
    }

    /// 案内を返すフック用。wasm を読み込まず、取得元と本体の版を確認する。
    pub fn cached_manifest(&self, decl: &Declaration) -> Option<Manifest> {
        let key = self.key(&decl.source);
        let saved = self.saved(&decl.name, &key)?;
        (saved.owldex == OWLDEX_VERSION
            && saved.source.as_ref() == Some(&decl.source)
            && saved.manifest.name == decl.name
            && self.file(&decl.name, &key, ".wasm").is_file()
            && self.file(&decl.name, &key, ".cwasm").is_file())
        .then_some(saved.manifest)
    }

    /// プラグインを見分けるキー。公式と URL は取得元から、パスは worktree の直下と宣言のパスから作る。
    /// パスのプラグインはビルドし直すと同じファイルを置き換えるので、古い組が溜まらない。
    /// 同じキーでも、置いた wasm と中身を比べてから使うので、たまたま重なっても取り違えない。
    fn key(&self, source: &Source) -> String {
        let text = match source {
            Source::Official(v) => format!("version:{v}"),
            Source::Url(u) => format!("url:{u}"),
            Source::Path(p) => {
                let root = self
                    .root
                    .canonicalize()
                    .unwrap_or_else(|_| self.root.clone());
                format!("path:{}:{p}", root.display())
            }
        };
        format!("{:016x}", fnv1a(text.as_bytes()))
    }

    fn saved(&self, name: &str, key: &str) -> Option<Saved> {
        serde_json::from_slice(&std::fs::read(self.file(name, key, ".manifest.json")).ok()?).ok()
    }

    /// 置いてある wasm が `bytes` と同じで、同じ版の owldex がコンパイルしたものなら、それを読む。
    fn cached(
        &self,
        host: &PluginHost,
        name: &str,
        key: &str,
        saved: Saved,
        bytes: &[u8],
    ) -> Option<(Manifest, Component)> {
        if saved.owldex != OWLDEX_VERSION || saved.manifest.name != name {
            return None;
        }
        if std::fs::read(self.file(name, key, ".wasm")).ok()? != bytes {
            return None;
        }
        let component = deserialize(host, &self.file(name, key, ".cwasm"))?;
        Some((saved.manifest, component))
    }

    /// 使ったことを `<名前>.<キー>.manifest.json` の更新時刻に記す。記せなくても構わない。
    fn touch(&self, name: &str, key: &str) {
        if let Ok(file) =
            std::fs::File::options()
                .append(true)
                .open(self.file(name, key, ".manifest.json"))
        {
            let _ = file.set_modified(SystemTime::now());
        }
    }

    /// 30 日より長く使われていないプラグインのファイルと、止まったプロセスの書きかけを消す。
    /// ほかの worktree が使うプラグインもあるので、宣言から外れただけでは消さない。消せないものは残す。
    pub fn remove_unused(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let now = SystemTime::now();
        let age = |path: &Path| {
            std::fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
        };
        let files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        // `<名前>.<キー>` ごとに、記録が古いか、記録のないものを消す。
        let stems: std::collections::BTreeSet<String> = files
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_string))
            .filter(|f| !f.contains(".tmp"))
            .filter_map(|f| {
                let mut parts = f.splitn(3, '.');
                Some(format!("{}.{}", parts.next()?, parts.next()?))
            })
            .collect();
        for stem in stems {
            let record = self.dir.join(format!("{stem}.manifest.json"));
            let unused = match age(&record) {
                Some(a) => a > UNUSED,
                // 記録がないのは、書いている途中か、途中で止まったもの。wasm が古ければ消す。
                None => age(&self.dir.join(format!("{stem}.wasm"))).is_some_and(|a| a > STALE_TMP),
            };
            if unused {
                for suffix in [".manifest.json", ".wasm", ".cwasm"] {
                    let _ = std::fs::remove_file(self.dir.join(format!("{stem}{suffix}")));
                }
            }
        }
        for path in files {
            let is_tmp = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains(".tmp"));
            if is_tmp && age(&path).is_some_and(|a| a > STALE_TMP) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

/// `root` の worktree で宣言 `decl` のプラグインを置くファイル。`suffix` は `.wasm`、`.cwasm`、`.manifest.json` のどれか。
#[doc(hidden)]
pub fn cache_file(root: &Path, decl: &Declaration, suffix: &str) -> Result<PathBuf, Error> {
    let store = Store::new(root);
    Ok(store.file(&decl.name, &store.key(&decl.source), suffix))
}

/// プラグインの置き場。git の共通ディレクトリの `owldex/plugins/`。
/// `root` が worktree の直下でなければ（git の管理の外か、worktree の中の入れ子のディレクトリなら）、
/// `root` の `.owldex/plugins/`。
pub fn plugin_dir(root: &Path) -> PathBuf {
    let output = std::process::Command::new("git")
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-common-dir",
        ])
        .current_dir(root)
        .stderr(std::process::Stdio::null())
        .output();
    if let Ok(out) = output
        && out.status.success()
        && let Ok(text) = String::from_utf8(out.stdout)
        && let [top, common] = text.lines().collect::<Vec<_>>()[..]
        && same_dir(root, Path::new(top))
    {
        return Path::new(common).join("owldex").join("plugins");
    }
    root.join(".owldex").join("plugins")
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// FNV-1a（64 ビット）。Rust の版が変わっても同じ値になる。
fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// コンパイル済みのコンポーネントを読む。この owldex の wasmtime と合わなければ `None`。
#[allow(unsafe_code)]
fn deserialize(host: &PluginHost, path: &Path) -> Option<Component> {
    // SAFETY: `.cwasm` は、この owldex が `Component::serialize` で書いたものだけを読む。
    // 合わない版の wasmtime が書いたものは wasmtime が確かめて誤りにし、その場合はコンパイルし直す。
    unsafe { Component::deserialize_file(&host.engine, path) }.ok()
}

/// 途中で止まっても壊れたファイルが残らないよう、別の名前に書いてから置き換える。
fn write(path: &Path, data: &[u8]) -> Result<(), Error> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp{}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, data).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

fn remove(path: &Path) -> Result<(), Error> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(path, e)),
        _ => Ok(()),
    }
}

/// 取得し、誤りにプラグインの名前、URL、原因を入れる。取得はメモリに読み切るので、途中のファイルを残さない。
fn download(name: &str, url: &str) -> Result<Vec<u8>, Error> {
    fetch::fetch(url, fetch::TIMEOUT)
        .map_err(|cause| Error::plugin(name, format!("`{url}` から取得できない: {cause}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn キーは取得元か_worktree_とパスで決まる() {
        let a = Store::new(Path::new("/a"));
        let b = Store::new(Path::new("/b"));
        let official = Source::Official("0.3.0".into());
        assert_eq!(a.key(&official), b.key(&official));
        assert_ne!(a.key(&official), a.key(&Source::Official("0.3.1".into())));
        let path = Source::Path("p.wasm".into());
        assert_ne!(a.key(&path), b.key(&path));
        assert_ne!(a.key(&path), a.key(&Source::Path("q.wasm".into())));
        assert_eq!(a.key(&official).len(), 16);
    }
}
