//! 検査の結果の形をそろえる。CLI、フック、常駐プロセスが共有する。

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Result, bail};
use owldex_check::{AttachedForm, Finding, Registry, Severity};
use owldex_model::{Workspace, code_refs::CodeRefs};
use owldex_plugin_host::PluginHost;

/// プラグインの問題を、本体の問題と同じ形にする。
pub fn plugin_finding(f: owldex_plugin_host::PluginFinding) -> Finding {
    Finding {
        path: f.path,
        line: f.line,
        column: f.column,
        severity: if f.error {
            Severity::Error
        } else {
            Severity::Suggestion
        },
        rule: f.rule,
        message: f.message,
    }
}

/// 有効なプラグインの `manifest` から、本体の検査に渡す宣言を作る。
pub fn registry(host: &PluginHost) -> Registry {
    let mut registry = Registry::default();
    for m in host.manifests() {
        registry
            .attached_forms
            .extend(m.attached_forms.iter().map(|f| AttachedForm {
                kind: f.kind.clone(),
                extension: f.extension.clone(),
            }));
        registry.attributes.extend(m.attributes.iter().cloned());
    }
    registry.places = document_places(host);
    registry
}

/// 有効なプラグインが宣言した文書の置き場の名前。
pub fn document_places(host: &PluginHost) -> Vec<String> {
    let mut places: Vec<String> = host
        .manifests()
        .filter(|m| m.documents)
        .filter_map(|m| m.directory.clone())
        .collect();
    places.sort();
    places.dedup();
    places
}

/// `<パス>:<行>:<桁>: <重さ>[<規則>]: <説明>` の 1 行。
pub fn line(f: &Finding) -> String {
    format!(
        "{}:{}:{}: {}[{}]: {}",
        f.path,
        f.line,
        f.column,
        f.severity.as_str(),
        f.rule,
        f.message
    )
}

/// AI が書いたファイル `written` を `check` で検査した問題に、読んだファイル `read` を検査した問題のうち、
/// そのファイルそのものの問題を加える。読んだだけで、関係のないファイルの問題をくり返し返さないため。
pub fn hook_findings(
    written: &[String],
    read: &[String],
    mut check: impl FnMut(&[String]) -> Result<Vec<Finding>>,
) -> Result<Vec<Finding>> {
    let mut out = vec![];
    if !written.is_empty() {
        out.extend(check(written)?);
    }
    if !read.is_empty() {
        out.extend(check(read)?.into_iter().filter(|f| read.contains(&f.path)));
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// `changed`（リポジトリの直下からのパス）のファイルと、それを参照するファイルの本体の問題に、
/// 見る範囲に `changed` がかかるプラグインの問題を絞らずに加える。ファイルを読み直して検査する。
pub fn findings_for(root: &Path, host: &PluginHost, changed: &[String]) -> Result<Vec<Finding>> {
    let registry = registry(host);
    let code = Arc::new(CodeRefs::scan(root)?);
    let ws = Workspace::load_with_places(root, &registry.places)?;
    let all = owldex_check::check(&ws, &code, &registry);
    let mut findings = owldex_check::related(&ws, &code, &all, changed);
    findings.extend(
        host.check_changed(root, Arc::new(ws), code, Some(changed))?
            .into_iter()
            .map(plugin_finding),
    );
    findings.sort();
    findings.dedup();
    Ok(findings)
}

/// 書き出しの結果を `out` に書き、書いたファイルのパスを返す。
/// `out` を指定しなければ、`<root>/.owldex/out/<形式>/` に書く。
pub fn write_export(
    root: &Path,
    format: &str,
    out: Option<&Path>,
    files: Vec<(String, Vec<u8>)>,
) -> Result<Vec<PathBuf>> {
    let dir = match out {
        Some(o) => root.join(o),
        None => root.join(".owldex").join("out").join(format),
    };
    let mut written = vec![];
    for (rel, data) in files {
        check_inside(format, &rel)?;
        let path = dir.join(&rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, data)?;
        written.push(path);
    }
    Ok(written)
}

/// 書き出しの結果の相対パスが、書き出し先の中を指すかを確かめる。
fn check_inside(format: &str, rel: &str) -> Result<()> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        bail!("形式 `{format}` の書き出しが書き出し先の外を指した: {rel}");
    }
    Ok(())
}

/// 書き出しの結果を、書き出し先からの相対パスのまま 1 つの zip にまとめる。
pub fn zip_export(format: &str, files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (rel, data) in files {
        check_inside(format, &rel)?;
        zip.start_file(rel, options)?;
        zip.write_all(&data)?;
    }
    Ok(zip.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: ui.export
    #[test]
    fn zip_は相対パスのままにまとめ_書き出し先の外を指せば誤りにする() {
        let data = zip_export(
            "svg",
            vec![
                ("a/b.svg".to_string(), b"b".to_vec()),
                ("c.svg".to_string(), b"c".to_vec()),
            ],
        )
        .unwrap();
        let zip = zip::ZipArchive::new(std::io::Cursor::new(data)).unwrap();
        let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        assert_eq!(names, ["a/b.svg", "c.svg"]);
        let e = zip_export("svg", vec![("../x.svg".to_string(), vec![])]).unwrap_err();
        assert!(e.to_string().contains("書き出し先の外を指した"), "{e}");
    }
}
