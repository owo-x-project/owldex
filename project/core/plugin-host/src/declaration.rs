//! `docs/owldex.toml` のプラグインの宣言。

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Error;

/// プラグインの取得元。置き場の記録には `{"version": ...}` のように宣言と同じ欄の名前で書く。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// 公式のプラグインの版
    #[serde(rename = "version")]
    Official(String),
    Url(String),
    /// リポジトリの直下からの相対パス
    Path(String),
}

/// 1 つのプラグインの宣言。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub name: String,
    pub source: Source,
}

/// `main`（メインの worktree の直下）の `docs/owldex.toml` から宣言を読む。ファイルがなければ空。
pub fn read_declarations(main: &Path) -> Result<Vec<Declaration>, Error> {
    let path = main.join("docs").join("owldex.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(Error::io(&path, e)),
    };
    parse(&text).map_err(|message| Error::Declaration { path, message })
}

fn parse(text: &str) -> Result<Vec<Declaration>, String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let mut out = vec![];
    for (key, value) in &table {
        if key != "plugins" {
            return Err(format!(
                "`{key}` は知らない欄。書けるのは `[plugins.<名前>]` だけ"
            ));
        }
        let plugins = value
            .as_table()
            .ok_or("`plugins` は表にする（`[plugins.<名前>]`）")?;
        for (name, decl) in plugins {
            if !is_name(name) {
                return Err(format!(
                    "プラグインの名前 `{name}` は、小文字の英字と数字をハイフンでつないだ形にする"
                ));
            }
            let decl = decl
                .as_table()
                .ok_or_else(|| format!("`plugins.{name}` は表にする"))?;
            let mut sources = vec![];
            for (field, value) in decl {
                let value = value
                    .as_str()
                    .ok_or_else(|| format!("`plugins.{name}.{field}` は文字列にする"))?
                    .to_string();
                sources.push(match field.as_str() {
                    "version" => Source::Official(value),
                    "url" => Source::Url(value),
                    "path" => Source::Path(value),
                    _ => {
                        return Err(format!(
                            "`plugins.{name}.{field}` は知らない欄。書けるのは `version`、`url`、`path` のどれか 1 つ"
                        ));
                    }
                });
            }
            let [source] = <[Source; 1]>::try_from(sources).map_err(|_| {
                format!("`plugins.{name}` には `version`、`url`、`path` のどれか 1 つを書く")
            })?;
            if let Source::Path(p) = &source
                && !is_inside(p)
            {
                return Err(format!(
                    "`plugins.{name}.path` の `{p}` は、リポジトリの直下からの相対パスで、リポジトリの中を指す"
                ));
            }
            out.push(Declaration {
                name: name.clone(),
                source,
            });
        }
    }
    if out.len() > PLUGIN_LIMIT {
        return Err(format!(
            "プラグインが {} 個宣言されている。有効にできるのは {PLUGIN_LIMIT} 個まで",
            out.len()
        ));
    }
    Ok(out)
}

/// 有効にできるプラグインの数の上限。MCP サーバーの指示文の長さに収めるため。
pub const PLUGIN_LIMIT: usize = 10;

/// 小文字の英字と数字を、ハイフンでつないだ名前か。
pub(crate) fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// 相対パスで、`..` で外に出ないか。
fn is_inside(p: &str) -> bool {
    let path = Path::new(p);
    !p.is_empty()
        && path.is_relative()
        && !p.starts_with('/')
        && !p.starts_with('\\')
        && path.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 三つの取得元を読む() {
        let decls = parse(
            "[plugins.plan]\nversion = \"0.3.0\"\n[plugins.my-check]\nurl = \"https://example.com/a.wasm\"\n[plugins.local-lint]\npath = \"tools/local-lint.wasm\"\n",
        )
        .unwrap();
        assert_eq!(
            decls,
            vec![
                Declaration {
                    name: "local-lint".into(),
                    source: Source::Path("tools/local-lint.wasm".into())
                },
                Declaration {
                    name: "my-check".into(),
                    source: Source::Url("https://example.com/a.wasm".into())
                },
                Declaration {
                    name: "plan".into(),
                    source: Source::Official("0.3.0".into())
                },
            ]
        );
    }

    #[test]
    fn 誤った宣言を拒む() {
        assert!(parse("[plugins.a]\npath = \"../x.wasm\"\n").is_err());
        assert!(parse("[plugins.a]\npath = \"/x.wasm\"\n").is_err());
        assert!(parse("[plugins.a]\npath = \"x.wasm\"\nversion = \"1\"\n").is_err());
        assert!(parse("[plugins.a]\n").is_err());
        assert!(parse("[plugins.A]\npath = \"x.wasm\"\n").is_err());
        assert!(parse("[other]\n").is_err());
        assert!(parse("").unwrap().is_empty());
    }
}
