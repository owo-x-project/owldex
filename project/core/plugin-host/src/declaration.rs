//! `docs/owldex.toml` のプラグインの宣言。

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Error;

/// 公式のプラグインの名前と、この本体と組になる版。リリースのときに更新する。
pub const OFFICIAL_PLUGINS: [(&str, &str); 5] = [
    ("decisions", "0.1.0"),
    ("diagram", "0.1.0"),
    ("estimate", "0.1.0"),
    ("pdf", "0.1.0"),
    ("plan", "0.1.0"),
];

/// プラグインの取得元。置き場の記録には `{"url": ...}` のように宣言と同じ欄の名前で書き、
/// 公式のプラグインは組になる版を `{"version": ...}` で書く。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// 公式のプラグインの、本体と組になる版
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
                    "url" => Source::Url(value),
                    "path" => Source::Path(value),
                    _ => {
                        return Err(format!(
                            "`plugins.{name}.{field}` は知らない欄。書けるのは `url` か `path` のどちらか 1 つ。公式のプラグインには何も書かない"
                        ));
                    }
                });
            }
            let source = match <[Source; 1]>::try_from(sources) {
                Ok([source]) => source,
                Err(sources) if sources.is_empty() => {
                    let (_, version) = OFFICIAL_PLUGINS
                        .iter()
                        .find(|(official, _)| official == name)
                        .ok_or_else(|| {
                            format!(
                                "`plugins.{name}` は公式のプラグインではない。自作のプラグインには `url` か `path` を書く"
                            )
                        })?;
                    Source::Official((*version).to_string())
                }
                Err(_) => {
                    return Err(format!(
                        "`plugins.{name}` には `url` と `path` を両方は書けない"
                    ));
                }
            };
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

    fn official_version(name: &str) -> String {
        OFFICIAL_PLUGINS
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap()
            .1
            .to_string()
    }

    #[test]
    fn 三つの取得元を読む() {
        let decls = parse(
            "[plugins.plan]\n[plugins.my-check]\nurl = \"https://example.com/a.wasm\"\n[plugins.local-lint]\npath = \"tools/local-lint.wasm\"\n",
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
                    source: Source::Official(official_version("plan"))
                },
            ]
        );
    }

    #[test]
    fn 誤った宣言を拒む() {
        assert!(parse("[plugins.a]\npath = \"../x.wasm\"\n").is_err());
        assert!(parse("[plugins.a]\npath = \"/x.wasm\"\n").is_err());
        assert!(
            parse("[plugins.a]\npath = \"x.wasm\"\nurl = \"https://example.com/a.wasm\"\n")
                .is_err()
        );
        assert!(parse("[plugins.plan]\nversion = \"0.1.0\"\n").is_err());
        assert!(parse("[plugins.a]\n").is_err());
        assert!(parse("[plugins.A]\npath = \"x.wasm\"\n").is_err());
        assert!(parse("[other]\n").is_err());
        assert!(parse("").unwrap().is_empty());
    }
}
