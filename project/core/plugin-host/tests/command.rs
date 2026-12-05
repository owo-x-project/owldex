//! プラグインのコマンドと書き出しを、本体から呼べることを確かめる。

mod common;

use std::{path::Path, sync::Arc};

use owldex_model::{
    Workspace,
    code_refs::{CodeRefs, tracked_files},
};
use owldex_plugin_host::{Opened, Others, PluginHost};

fn args(
    root: &Path,
) -> (
    std::collections::BTreeSet<String>,
    Arc<Workspace>,
    Arc<CodeRefs>,
) {
    (
        tracked_files(root).unwrap(),
        Arc::new(Workspace::load(root).unwrap()),
        Arc::new(CodeRefs::scan(root).unwrap()),
    )
}

fn probe(root: &Path) -> PluginHost {
    common::load_with(root, &[("probe", &common::probe_wasm())]).unwrap()
}

// owldex-test: plugin-host.subcommands
#[test]
fn コマンドに引数の_json_を渡し_結果の文字列を受け取る() {
    let root = common::temp_repo("probe");
    let host = probe(&root);
    let (files, ws, code) = args(&root);
    let docs = ws.documents.len();
    let out = host
        .run_command(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            Others::none(),
            "probe",
            "echo",
            r#"{"say":"hi"}"#,
        )
        .unwrap();
    assert_eq!(out, Ok(format!(r#"echo {{"say":"hi"}} {docs}"#)));

    // プラグインが返した失敗は、そのまま結果として返す。
    let out = host
        .run_command(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            Others::none(),
            "probe",
            "echo",
            r#"{"say":"fail"}"#,
        )
        .unwrap();
    assert_eq!(out, Err("echo failed".to_string()));

    // 申告していないコマンドと、有効でないプラグインは呼べない。
    assert!(
        host.run_command(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            Others::none(),
            "probe",
            "nothing",
            "{}"
        )
        .is_err()
    );
    assert!(
        host.run_command(
            &root,
            files,
            ws,
            code,
            Others::none(),
            "other",
            "echo",
            "{}"
        )
        .is_err()
    );
}

// owldex-test: plugin-host.export-destination
#[test]
fn 書き出しは形式を省くと先頭の形式で呼び_中身を返すだけでファイルを書かない() {
    let root = common::temp_repo("probe");
    let host = probe(&root);
    let (files, ws, code) = args(&root);
    let before = tracked_files(&root).unwrap();

    let out = host
        .export(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            Others::none(),
            "probe",
            None,
            None,
        )
        .unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, "list.txt");
    let paths: Vec<String> = ws
        .documents
        .iter()
        .map(|d| format!("docs/specs/{}", d.path))
        .collect();
    assert_eq!(
        String::from_utf8(out[0].1.clone()).unwrap(),
        paths.join("\n")
    );

    let out = host
        .export(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            Others::none(),
            "probe",
            Some("count"),
            None,
        )
        .unwrap();
    assert_eq!(
        out[0],
        (
            "count.txt".to_string(),
            paths.len().to_string().into_bytes()
        )
    );

    let err = host
        .export(
            &root,
            files,
            ws,
            code,
            Others::none(),
            "probe",
            Some("pdf"),
            None,
        )
        .unwrap_err();
    assert!(err.to_string().contains("`list`、`count`"), "{err}");
    assert_eq!(tracked_files(&root).unwrap(), before);
}

#[test]
fn ほかの_worktree_を名前で開き_正本の要件と参照とファイルと実装のコメントを読める() {
    let root = common::temp_repo("probe");
    let other = common::temp_repo("plans");
    let host = probe(&root);
    let (files, ws, code) = args(&root);
    std::fs::create_dir_all(other.join("src")).unwrap();
    std::fs::write(other.join("src/lib.rs"), "// owldex-impl: plans.one\n").unwrap();
    let other_ws = Arc::new(Workspace::load(&other).unwrap());
    let other_code = Arc::new(CodeRefs::scan(&other).unwrap());
    let others = Others::new(move |name| {
        (name == "main").then(|| Opened {
            root: other.clone(),
            ws: other_ws.clone(),
            code: other_code.clone(),
        })
    });
    let open = |name: &str| {
        host.run_command(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            others.clone(),
            "probe",
            "open",
            &format!("\"{name}\""),
        )
        .unwrap()
        .unwrap()
    };
    let out = open("main");
    assert!(out.starts_with("ids="), "{out}");
    assert!(out.contains("files=1 title== 見本"), "{out}");
    // 開いた worktree のコードの owldex-impl: のコメントも読める。
    assert!(out.contains("impls=plans.one "), "{out}");
    // 開いた worktree でも、外を指すパスは読めない。
    assert!(out.contains("outside=Some(FileError"), "{out}");
    assert_eq!(open("nothing"), "nothing はない");

    // 書き出しには比べる相手の名前を渡す。
    let out = host
        .export(
            &root,
            files.clone(),
            ws.clone(),
            code.clone(),
            Others::none(),
            "probe",
            Some("count"),
            Some("main"),
        )
        .unwrap();
    assert!(
        String::from_utf8(out[0].1.clone())
            .unwrap()
            .ends_with(" against main")
    );
}
