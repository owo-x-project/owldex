//! メインの worktree の `.owldex/plugins/` に置く、wasm、コンパイル済みのキャッシュ、`manifest` の結果。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wasmtime::component::Component;

use crate::{Declaration, Error, Manifest, PluginHost, Source};

const OWLDEX_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `<名前>.manifest.json` の中身。
#[derive(Serialize, Deserialize)]
struct Saved {
    /// コンパイルした owldex の版。変わったらコンパイルし直す
    owldex: String,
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
    pub fn prepare(
        &self,
        host: &PluginHost,
        decl: &Declaration,
    ) -> Result<(Manifest, Component), Error> {
        let name = decl.name.as_str();
        let bytes = match &decl.source {
            Source::Path(p) => {
                let path = self.main.join(p);
                std::fs::read(&path).map_err(|e| Error::io(&path, e))?
            }
            Source::Official(v) => {
                return Err(Error::plugin(
                    name,
                    format!(
                        "公式のプラグインの取得（版 `{v}`）はまだできない。`path` でビルドした wasm を指す"
                    ),
                ));
            }
            Source::Url(u) => {
                return Err(Error::plugin(
                    name,
                    format!(
                        "URL からの取得（`{u}`）はまだできない。`path` でリポジトリの中の wasm を指す"
                    ),
                ));
            }
        };
        if let Some(cached) = self.cached(host, name, &bytes) {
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
            manifest: manifest.clone(),
        })
        .map_err(|e| Error::plugin(name, e))?;
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::io(&self.dir, e))?;
        write(&self.file(name, ".wasm"), &bytes)?;
        write(&self.file(name, ".cwasm"), &compiled)?;
        write(&self.file(name, ".manifest.json"), &saved)?;
        Ok((manifest, component))
    }

    /// 置いてある wasm が宣言の先と同じで、同じ版の owldex がコンパイルしたものなら、それを読む。
    fn cached(&self, host: &PluginHost, name: &str, bytes: &[u8]) -> Option<(Manifest, Component)> {
        let saved: Saved =
            serde_json::from_slice(&std::fs::read(self.file(name, ".manifest.json")).ok()?).ok()?;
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
            let name = [".manifest.json", ".cwasm", ".wasm"]
                .iter()
                .find_map(|s| file.strip_suffix(s))
                .unwrap_or(&file);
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
