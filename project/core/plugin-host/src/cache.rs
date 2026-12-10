//! 対象の worktree の `.owldex/plugins/` に置く、wasm、コンパイル済みのキャッシュ、`manifest` の結果。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wasmtime::component::Component;

use crate::{Declaration, Error, Manifest, PluginHost, Source, fetch};

const OWLDEX_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `<名前>.manifest.json` の中身。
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
    main: PathBuf,
    dir: PathBuf,
}

impl Store {
    pub fn new(main: &Path) -> Self {
        Self {
            main: main.to_path_buf(),
            dir: main.join(".owldex").join("plugins"),
        }
    }

    fn file(&self, name: &str, suffix: &str) -> PathBuf {
        self.dir.join(format!("{name}{suffix}"))
    }

    /// 宣言されたプラグインを、キャッシュが使えればそこから、使えなければコンパイルして読み込む。
    /// 公式と URL のプラグインは、記録した取得元が宣言と合い、置いた wasm があれば通信しない。
    pub fn prepare(
        &self,
        host: &PluginHost,
        decl: &Declaration,
    ) -> Result<(Manifest, Component), Error> {
        let name = decl.name.as_str();
        let saved = self.saved(name);
        let recorded = saved
            .as_ref()
            .is_some_and(|s| s.source.as_ref() == Some(&decl.source));
        let stored = || std::fs::read(self.file(name, ".wasm")).ok();
        let bytes = match &decl.source {
            Source::Path(p) => {
                let path = self.main.join(p);
                std::fs::read(&path).map_err(|e| Error::io(&path, e))?
            }
            Source::Official(v) => match stored().filter(|_| recorded) {
                Some(bytes) => bytes,
                None => download(name, &fetch::official_url(name, v))?,
            },
            Source::Url(u) => match stored().filter(|_| recorded) {
                Some(bytes) => bytes,
                None => download(name, u)?,
            },
        };
        if recorded
            && let Some(saved) = saved
            && let Some(cached) = self.cached(host, name, saved, &bytes)
        {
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
        remove(&self.file(name, ".manifest.json"))?;
        write(&self.file(name, ".wasm"), &bytes)?;
        write(&self.file(name, ".cwasm"), &compiled)?;
        write(&self.file(name, ".manifest.json"), &saved)?;
        Ok((manifest, component))
    }

    /// 引き継ぎの計画では、ファイルの取得とキャッシュの更新を行わない。
    pub fn load_existing(
        &self,
        host: &PluginHost,
        decl: &Declaration,
    ) -> Result<(Manifest, Component), Error> {
        let name = &decl.name;
        let cached = self
            .saved(name)
            .filter(|s| s.source.as_ref() == Some(&decl.source));
        let stored = || {
            cached
                .as_ref()
                .and_then(|_| std::fs::read(self.file(name, ".wasm")).ok())
        };
        let bytes = match &decl.source {
            Source::Path(path) => {
                let path = self.main.join(path);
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
            && let Some(component) = self.cached(host, name, saved, &bytes)
        {
            return Ok(component);
        }
        let component = Component::new(&host.engine, &bytes).map_err(|e| Error::plugin(name, e))?;
        let manifest = host.inspect(name, &component)?;
        if manifest.name != *name {
            return Err(Error::plugin(name, "manifest の名前が宣言と違う"));
        }
        Ok((manifest, component))
    }

    /// 案内を返すフック用。wasm を読み込まず、取得元と本体の版を確認する。
    pub fn cached_manifest(&self, decl: &Declaration) -> Option<Manifest> {
        let saved = self.saved(&decl.name)?;
        (saved.owldex == OWLDEX_VERSION
            && saved.source.as_ref() == Some(&decl.source)
            && saved.manifest.name == decl.name
            && self.file(&decl.name, ".wasm").is_file()
            && self.file(&decl.name, ".cwasm").is_file())
        .then_some(saved.manifest)
    }

    fn saved(&self, name: &str) -> Option<Saved> {
        serde_json::from_slice(&std::fs::read(self.file(name, ".manifest.json")).ok()?).ok()
    }

    /// 置いてある wasm が `bytes` と同じで、同じ版の owldex がコンパイルしたものなら、それを読む。
    fn cached(
        &self,
        host: &PluginHost,
        name: &str,
        saved: Saved,
        bytes: &[u8],
    ) -> Option<(Manifest, Component)> {
        if saved.owldex != OWLDEX_VERSION || saved.manifest.name != name {
            return None;
        }
        if std::fs::read(self.file(name, ".wasm")).ok()? != bytes {
            return None;
        }
        let component = deserialize(host, &self.file(name, ".cwasm"))?;
        Some((saved.manifest, component))
    }

    /// 宣言から外れたプラグインのファイルを消す。
    pub fn remove_undeclared(&self, declarations: &[Declaration]) -> Result<(), Error> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(Error::io(&self.dir, e)),
        };
        for entry in entries {
            let entry = entry.map_err(|e| Error::io(&self.dir, e))?;
            let file = entry.file_name().to_string_lossy().into_owned();
            // 名前は最初の `.` の前まで。ほかのプロセスが書いている途中の一時ファイル
            // （`<名前>.tmp<プロセスの ID>`）も、宣言されたプラグインのものなら消さない。
            let name = file.split('.').next().unwrap_or(&file);
            if !declarations.iter().any(|d| d.name == name) {
                let path = entry.path();
                std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
            }
        }
        Ok(())
    }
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
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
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
