//! プラグインの要件の「置き方」の節を確かめる。

mod common;

use std::{path::Path, sync::Arc};

use common::server::{Reply, Server};
use owldex_model::Workspace;
use owldex_plugin_host::{PluginFinding, PluginHost};

/// `plugins/plan.wasm` に plan を置いた一式。`docs/owldex.toml` はそれをパスで宣言している。
fn plans_repo() -> std::path::PathBuf {
    let root = common::temp_repo("plans");
    std::fs::create_dir_all(root.join("plugins")).unwrap();
    std::fs::copy(common::plan_wasm(), root.join("plugins/plan.wasm")).unwrap();
    root
}

fn cache(root: &Path, suffix: &str) -> std::path::PathBuf {
    root.join(".owldex/plugins").join(format!("plan{suffix}"))
}

// owldex-test: plugin-host.declaration
// owldex-test: plugin-host.custom
#[test]
fn docs_owldex_toml_がパスで宣言したプラグインを読み込む() {
    let root = plans_repo();
    let host = PluginHost::load(&root).unwrap();
    let names: Vec<_> = host.manifests().map(|m| m.name.as_str()).collect();
    assert_eq!(names, vec!["plan"]);
    let plan = host.manifests().next().unwrap();
    assert_eq!(plan.directory.as_deref(), Some("plans"));
    assert!(plan.check_scope.own_directory);
    assert_eq!(plan.interfaces, ["check", "command", "render"]);
}

// owldex-test: plugin-host.declaration
#[test]
fn 宣言がなければプラグインを読み込まず置き場も作らない() {
    let root = common::temp_repo("probe");
    let host = PluginHost::load(&root).unwrap();
    assert_eq!(host.manifests().count(), 0);
    assert!(!root.join(".owldex").exists());
}

// owldex-test: plugin-host.storage
#[test]
fn wasm_とコンパイル済みのキャッシュと_manifest_の結果を_owldex_plugins_に置く() {
    let root = plans_repo();
    PluginHost::load(&root).unwrap();
    assert_eq!(
        std::fs::read(cache(&root, ".wasm")).unwrap(),
        std::fs::read(root.join("plugins/plan.wasm")).unwrap()
    );
    assert!(cache(&root, ".cwasm").is_file());
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(cache(&root, ".manifest.json")).unwrap()).unwrap();
    assert_eq!(saved["owldex"], env!("CARGO_PKG_VERSION"));
    assert_eq!(saved["manifest"]["name"], "plan");
}

// owldex-test: plugin-host.storage
#[test]
fn キャッシュが使えればコンパイルし直さず_owldex_の版が変わればコンパイルし直す() {
    let root = plans_repo();
    let modified = |root: &Path| {
        std::fs::metadata(cache(root, ".cwasm"))
            .unwrap()
            .modified()
            .unwrap()
    };
    PluginHost::load(&root).unwrap();
    let first = modified(&root);
    PluginHost::load(&root).unwrap();
    assert_eq!(modified(&root), first);

    let saved = std::fs::read_to_string(cache(&root, ".manifest.json")).unwrap();
    let old = saved.replace(
        &format!("\"owldex\": \"{}\"", env!("CARGO_PKG_VERSION")),
        "\"owldex\": \"0.0.0\"",
    );
    assert_ne!(saved, old);
    std::fs::write(cache(&root, ".manifest.json"), old).unwrap();
    PluginHost::load(&root).unwrap();
    assert_ne!(modified(&root), first);
    assert_eq!(
        std::fs::read_to_string(cache(&root, ".manifest.json")).unwrap(),
        saved
    );
}

// owldex-test: plugin-host.storage
#[test]
fn 宣言の先の_wasm_が変わればコンパイルし直す() {
    let root = plans_repo();
    PluginHost::load(&root).unwrap();
    // コンパイル済みのキャッシュを壊し、宣言の先の wasm を変える（末尾に独自のセクションを足す）。
    std::fs::write(cache(&root, ".cwasm"), b"broken").unwrap();
    let mut wasm = std::fs::read(root.join("plugins/plan.wasm")).unwrap();
    wasm.extend_from_slice(&[0x00, 0x04, 0x01, b'x', b'y', b'z']);
    std::fs::write(root.join("plugins/plan.wasm"), &wasm).unwrap();
    PluginHost::load(&root).unwrap();
    assert_eq!(std::fs::read(cache(&root, ".wasm")).unwrap(), wasm);
    assert_ne!(std::fs::read(cache(&root, ".cwasm")).unwrap(), b"broken");
}

// owldex-test: plugin-host.storage
#[test]
fn 宣言から外れたプラグインのファイルを消す() {
    let root = plans_repo();
    let dir = root.join(".owldex/plugins");
    std::fs::create_dir_all(&dir).unwrap();
    // 宣言されたプラグインの一時ファイルは、ほかのプロセスが書いている途中なので消さない。
    for f in [
        "old.wasm",
        "old.cwasm",
        "old.manifest.json",
        "old.tmp1",
        "plan.tmp1",
    ] {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    PluginHost::load(&root).unwrap();
    let mut left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        vec!["plan.cwasm", "plan.manifest.json", "plan.tmp1", "plan.wasm"]
    );
}

// owldex-test: plugin-host.declaration
#[test]
fn 宣言の名前と_manifest_の名前が違えば誤りにする() {
    let root = plans_repo();
    std::fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.other]\npath = \"plugins/plan.wasm\"\n",
    )
    .unwrap();
    let e = PluginHost::load(&root).err().unwrap().to_string();
    assert!(e.contains("宣言の名前と違う"), "{e}");
}

// owldex-test: plugin-host.custom
#[test]
fn リポジトリの外を指すパスを誤りにする() {
    let root = plans_repo();
    std::fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.plan]\npath = \"../plan.wasm\"\n",
    )
    .unwrap();
    let e = PluginHost::load(&root).err().unwrap().to_string();
    assert!(e.contains("リポジトリの中を指す"), "{e}");
}

#[test]
fn plan_の検査の結果に_plan_の規則の名前を付けて返す() {
    let root = plans_repo();
    let host = PluginHost::load(&root).unwrap();
    let ws = Arc::new(Workspace::load(&root).unwrap());
    assert_eq!(
        host.check(&root, ws, Arc::default()).unwrap(),
        vec![PluginFinding {
            path: "docs/plans/main/phase-02-discussion-b--after-side-01.md".to_string(),
            line: 1,
            column: 1,
            error: true,
            rule: "plan/after-target".to_string(),
            message: "`--after-side-01` の指すフェーズがない".to_string(),
        }]
    );
}

// owldex-test: plugin-host.storage
#[test]
fn worktree_ごとに自分の宣言と置き場を使う() {
    let main = plans_repo();
    let linked = main.with_file_name(format!(
        "{}-linked",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&linked);
    let git = |dir: &Path, args: &[&str]| {
        let out = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=owldex",
                "-c",
                "user.email=owldex@example.com",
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
    };
    git(&main, &["init", "-q"]);
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "x"]);
    git(&main, &["worktree", "add", "-q", linked.to_str().unwrap()]);
    // ほかの worktree の宣言は使わない。
    std::fs::write(linked.join("docs/owldex.toml"), "").unwrap();

    let host = PluginHost::load(&linked).unwrap();
    assert_eq!(host.manifests().count(), 0);
    assert!(!linked.join(".owldex").exists());
    assert_eq!(PluginHost::load(&main).unwrap().manifests().count(), 1);
    assert!(cache(&main, ".cwasm").is_file());

    // 検査は、ほかの worktree のファイルを見る。
    std::fs::remove_file(linked.join("docs/plans/main/phase-02-discussion-b--after-side-01.md"))
        .unwrap();
    let ws = Arc::new(Workspace::load(&linked).unwrap());
    assert!(
        host.check(&linked, ws.clone(), Arc::default())
            .unwrap()
            .is_empty()
    );
    std::fs::copy(
        main.join("docs/owldex.toml"),
        linked.join("docs/owldex.toml"),
    )
    .unwrap();
    let host = PluginHost::load(&linked).unwrap();
    assert_eq!(host.manifests().count(), 1);
    assert!(cache(&linked, ".cwasm").is_file());
    assert!(
        host.check(&linked, ws, Arc::default())
            .unwrap()
            .iter()
            .all(|f| f.rule != "plan/after-target")
    );
}

/// plan の wasm を `server` の `/plan.wasm` で配り、`docs/owldex.toml` で `url` に宣言した一式。
fn url_repo(server: &Server, path: &str) -> std::path::PathBuf {
    server.route(
        "/plan.wasm",
        Reply::Body(std::fs::read(common::plan_wasm()).unwrap()),
    );
    let root = common::temp_repo("plans");
    declare_url(&root, &server.url(path));
    root
}

fn declare_url(root: &Path, url: &str) {
    std::fs::write(
        root.join("docs/owldex.toml"),
        format!("[plugins.plan]\nurl = \"{url}\"\n"),
    )
    .unwrap();
}

fn store_files(root: &Path) -> Vec<String> {
    let mut files: Vec<_> = std::fs::read_dir(root.join(".owldex/plugins"))
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

// owldex-test: plugin-host.custom
// owldex-test: plugin-host.storage
#[test]
fn url_で宣言したプラグインを取得して読み込み_取得元を記録する() {
    let server = Server::start();
    let root = url_repo(&server, "/plan.wasm");
    let host = PluginHost::load(&root).unwrap();
    assert_eq!(host.manifests().next().unwrap().name, "plan");
    assert_eq!(server.hits("/plan.wasm"), 1);
    assert_eq!(
        std::fs::read(cache(&root, ".wasm")).unwrap(),
        std::fs::read(common::plan_wasm()).unwrap()
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(cache(&root, ".manifest.json")).unwrap()).unwrap();
    assert_eq!(
        saved["source"],
        serde_json::json!({ "url": server.url("/plan.wasm") })
    );
}

// owldex-test: plugin-host.custom
#[test]
fn 取得済みなら通信せず_キャッシュが読めなくても置いた_wasm_からコンパイルし直す() {
    let server = Server::start();
    let root = url_repo(&server, "/plan.wasm");
    PluginHost::load(&root).unwrap();
    PluginHost::load(&root).unwrap();
    assert_eq!(server.hits("/plan.wasm"), 1);

    std::fs::write(cache(&root, ".cwasm"), b"broken").unwrap();
    PluginHost::load(&root).unwrap();
    assert_eq!(server.hits("/plan.wasm"), 1);
    assert_ne!(std::fs::read(cache(&root, ".cwasm")).unwrap(), b"broken");
}

// owldex-test: plugin-host.custom
#[test]
fn 宣言の_url_が変わるか置いた_wasm_がなければ取得し直す() {
    let server = Server::start();
    let root = url_repo(&server, "/plan.wasm");
    PluginHost::load(&root).unwrap();

    server.route(
        "/v2/plan.wasm",
        Reply::Body(std::fs::read(common::plan_wasm()).unwrap()),
    );
    declare_url(&root, &server.url("/v2/plan.wasm"));
    std::fs::write(cache(&root, ".cwasm"), b"stale").unwrap();
    PluginHost::load(&root).unwrap();
    assert_eq!(server.hits("/v2/plan.wasm"), 1);
    assert_ne!(std::fs::read(cache(&root, ".cwasm")).unwrap(), b"stale");
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(cache(&root, ".manifest.json")).unwrap()).unwrap();
    assert_eq!(saved["source"]["url"], server.url("/v2/plan.wasm"));

    std::fs::remove_file(cache(&root, ".wasm")).unwrap();
    PluginHost::load(&root).unwrap();
    assert_eq!(server.hits("/v2/plan.wasm"), 2);
    assert!(cache(&root, ".wasm").is_file());
}

// owldex-test: plugin-host.custom
#[test]
fn リダイレクトをたどって取得する() {
    let server = Server::start();
    server.route("/latest", Reply::Redirect("/plan.wasm".to_string()));
    let root = url_repo(&server, "/latest");
    let host = PluginHost::load(&root).unwrap();
    assert_eq!(host.manifests().count(), 1);
    assert_eq!(server.hits("/latest"), 1);
    assert_eq!(server.hits("/plan.wasm"), 1);
}

// owldex-test: plugin-host.custom
#[test]
fn 取得できなければ名前と_url_と原因を入れた読み込みの誤りにし_ファイルを残さない() {
    let server = Server::start();
    server.route("/empty.wasm", Reply::Status(204));
    let cases = [
        (server.url("/missing.wasm"), "状態 404 が返った"),
        (server.url("/empty.wasm"), "状態 204 が返った"),
        (common::server::closed_url("/plan.wasm"), "接続できない"),
    ];
    for (url, cause) in cases {
        let root = common::temp_repo("plans");
        declare_url(&root, &url);
        let e = PluginHost::load(&root).err().unwrap().to_string();
        assert!(e.contains("プラグイン `plan`"), "{e}");
        assert!(e.contains(&format!("`{url}` から取得できない")), "{e}");
        assert!(e.contains(cause), "{e}");
        assert_eq!(store_files(&root), Vec::<String>::new());
    }
    // やり直さない。
    assert_eq!(server.hits("/missing.wasm"), 1);
}

// owldex-test: plugin-host.custom
#[test]
fn 先に用意するときは失敗したプラグインのほかも取得して誤りを集める() {
    let server = Server::start();
    let root = url_repo(&server, "/plan.wasm");
    std::fs::write(
        root.join("docs/owldex.toml"),
        format!(
            "[plugins.broken]\nurl = \"{}\"\n[plugins.plan]\nurl = \"{}\"\n",
            server.url("/broken.wasm"),
            server.url("/plan.wasm")
        ),
    )
    .unwrap();
    let errors: Vec<String> = PluginHost::prepare(&root)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("プラグイン `broken`"), "{}", errors[0]);
    assert_eq!(
        store_files(&root),
        vec!["plan.cwasm", "plan.manifest.json", "plan.wasm"]
    );

    // 用意したあとの読み込みは通信しない。
    std::fs::write(
        root.join("docs/owldex.toml"),
        format!("[plugins.plan]\nurl = \"{}\"\n", server.url("/plan.wasm")),
    )
    .unwrap();
    PluginHost::load(&root).unwrap();
    assert_eq!(server.hits("/plan.wasm"), 1);
}

// owldex-test: plugin-host.plugin-limit
#[test]
fn 十一個以上のプラグインを宣言できる() {
    let root = common::temp_repo("probe");
    let toml: String = (0..32)
        .map(|i| format!("[plugins.p{i}]\npath = \"p{i}.wasm\"\n"))
        .collect();
    std::fs::write(root.join("docs/owldex.toml"), toml).unwrap();
    assert_eq!(
        owldex_plugin_host::read_declarations(&root).unwrap().len(),
        32
    );
}

// owldex-test: plugin-host.ai-instructions
#[test]
fn ai_向けの案内の要約と書き方を読み_指示文の見出しとインデクスにする() {
    let root = common::temp_repo("probe");
    std::fs::copy(common::probe_wasm(), root.join("probe.wasm")).unwrap();
    std::fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.probe]\npath = \"probe.wasm\"\n",
    )
    .unwrap();
    let host = PluginHost::load(&root).unwrap();
    let probe = host.manifests().next().unwrap();
    let guides = &probe.instructions.as_ref().unwrap().guides;
    assert_eq!(guides[0].content, "probe の書き方");
    assert_eq!(
        probe.instructions_text().unwrap(),
        "[probe] probe の要約\n- probe を試すときは、owldex://guide/probe/usage を読んでから進める\n- probe の記録を見るときは、docs/probe/ の記録を読んでから進める"
    );
}

// owldex-test: plugin-host.official-paired
// owldex-test: plugin-host.official-fetch
#[test]
fn 公式のプラグインは版を書かずに宣言し_記録が本体の版と合えば通信しない() {
    let root = plans_repo();
    PluginHost::load(&root).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let path = cache(&root, ".manifest.json");
    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    saved["source"] = serde_json::json!({ "version": version });
    std::fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    std::fs::write(root.join("docs/owldex.toml"), "[plugins.plan]\n").unwrap();

    // 取得していれば、置いた wasm がリリースのものに置き換わる。
    let host = PluginHost::load(&root).unwrap();
    assert_eq!(host.manifests().next().unwrap().name, "plan");
    assert_eq!(
        std::fs::read(cache(&root, ".wasm")).unwrap(),
        std::fs::read(common::plan_wasm()).unwrap()
    );
}
