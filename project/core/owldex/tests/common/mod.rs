//! CLI のテストで共有する道具。

#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

pub fn fixture(scene: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(scene)
}

pub fn owldex(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_owldex"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

pub fn xlsx_part(bytes: &[u8], part: &str) -> String {
    use std::io::{Cursor, Read};

    let mut book = zip::ZipArchive::new(Cursor::new(bytes)).expect("XLSX の ZIP");
    let mut text = String::new();
    book.by_name(part)
        .unwrap_or_else(|error| panic!("{part}: {error}"))
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// fixture を書き換えてよい場所に写す。
pub fn copy_fixture(scene: &str, name: &str) -> PathBuf {
    let dest = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{scene}-{name}"));
    let _ = std::fs::remove_dir_all(&dest);
    copy_dir(&fixture(scene), &dest);
    dest
}

/// fixture を git の管理の外の一時ディレクトリに写す。プラグインは git が無視するファイルを読めないので、
/// git が無視する `target/` の下では試せない。
pub fn copy_fixture_outside_git(scene: &str, name: &str) -> PathBuf {
    let dest =
        std::env::temp_dir().join(format!("owldex-cli-{}-{scene}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    copy_dir(&fixture(scene), &dest);
    dest
}

static BUILD: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Rust で作ったプラグインを wasm32-wasip2 でビルドし、wasm のパスを返す。
fn build_plugin(manifest_dir: &Path, target_dir: &Path, file: &str) -> PathBuf {
    let _guard = BUILD.lock().unwrap_or_else(|e| e.into_inner());
    let status = Command::new(env!("CARGO"))
        .args(["build", "--release", "--quiet", "--target", "wasm32-wasip2"])
        .arg("--manifest-path")
        .arg(manifest_dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target_dir)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .unwrap();
    assert!(
        status.success(),
        "{} をビルドできない",
        manifest_dir.display()
    );
    target_dir.join("wasm32-wasip2/release").join(file)
}

/// 公式プラグイン `plan` の wasm。
pub fn plan_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_PLAN_WASM") {
        return PathBuf::from(path);
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/plan");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_plan.wasm")
}

/// 公式プラグイン `decisions` の wasm。
pub fn decisions_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_DECISIONS_WASM") {
        return PathBuf::from(path);
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/decisions");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_decisions.wasm")
}

/// 公式プラグイン `estimate` の wasm。
pub fn estimate_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_ESTIMATE_WASM") {
        return PathBuf::from(path);
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/estimate");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_estimate.wasm")
}

/// 公式プラグイン `batch` の wasm。
pub fn batch_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_BATCH_WASM") {
        return PathBuf::from(path);
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/batch");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_batch.wasm")
}

pub fn api_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_API_WASM") {
        return path.into();
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/api");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_api.wasm")
}

pub fn database_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_DATABASE_WASM") {
        return path.into();
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/database");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_database.wasm")
}

/// 公式プラグイン `pdf` の wasm。
pub fn pdf_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_PDF_WASM") {
        return PathBuf::from(path);
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/pdf");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_pdf.wasm")
}

/// 公式プラグイン `diagram` の wasm。Go で作るので、componentize-go でバインディングを作ってからビルドする。
/// `OWLDEX_TEST_DIAGRAM_WASM` があれば、ビルドせずにそれを使う。componentize-go は Windows で
/// 自分の実行ファイルを取得できないので、CI は Linux でビルドしたものを渡す。
pub fn diagram_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_DIAGRAM_WASM") {
        return PathBuf::from(path);
    }
    let _guard = BUILD.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/diagram");
    for args in [
        &[
            "tool",
            "componentize-go",
            "-d",
            "wit",
            "-w",
            "diagram",
            "bindings",
        ][..],
        &[
            "tool",
            "componentize-go",
            "-d",
            "wit",
            "-w",
            "diagram",
            "build",
            "-o",
            "target/diagram.wasm",
        ][..],
    ] {
        let status = Command::new("go")
            .args(args)
            .current_dir(&dir)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "{} をビルドできない", dir.display());
    }
    dir.join("target/diagram.wasm")
}

/// 図の fixture を git のリポジトリにし、`diagram` の wasm を宣言のとおりに置く。
/// wasm は大きくコンパイルに時間がかかるので、最初の 1 つでコンパイルしたキャッシュを写して使う。
/// CI では同じランナーの他のテスト実行ファイルでも、専用の一時ディレクトリを通して再利用する。
pub fn diagram_repo(name: &str) -> PathBuf {
    static CACHE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let main = git_repo("diagram", name);
    std::fs::copy(diagram_wasm(), main.join("diagram.wasm")).unwrap();
    std::fs::write(main.join(".gitignore"), "/diagram.wasm\n/.owldex/\n").unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "wasm を無視する"]);
    let cache = CACHE.get_or_init(|| {
        let shared = std::env::var_os("OWLDEX_TEST_DIAGRAM_CACHE")
            .map(PathBuf::from)
            .map(|p| p.join("compiled"));
        if let Some(path) = &shared
            && has_manifest(path, "diagram")
        {
            return path.clone();
        }
        let template = git_repo("diagram", &format!("{name}-cache"));
        std::fs::copy(main.join("diagram.wasm"), template.join("diagram.wasm")).unwrap();
        // キャッシュを作るだけなので、D2 の検査を余分に実行しない。
        let errors = owldex_plugin_host::PluginHost::prepare(&template);
        assert!(errors.is_empty(), "{errors:?}");
        let compiled = owldex_plugin_host::plugin_dir(&template);
        if let Some(path) = shared {
            // 完成したディレクトリだけを公開する。
            let staging = path.with_extension(format!("tmp-{}", std::process::id()));
            copy_dir(&compiled, &staging);
            if let Err(error) = std::fs::rename(&staging, &path) {
                assert!(has_manifest(&path, "diagram"), "{error}");
                let _ = std::fs::remove_dir_all(staging);
            }
            path
        } else {
            compiled
        }
    });
    // パスのプラグインのファイルは worktree ごとのキーで名付けるので、写す先のキーに付け替える。
    let decl = owldex_plugin_host::read_declarations(&main)
        .unwrap()
        .into_iter()
        .find(|d| d.name == "diagram")
        .unwrap();
    for suffix in [".wasm", ".cwasm", ".manifest.json"] {
        let to = owldex_plugin_host::cache_file(&main, &decl, suffix).unwrap();
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(cached(cache, "diagram", suffix).unwrap(), to).unwrap();
    }
    main
}

/// 置き場 `dir` に、プラグイン `name` の `manifest` の記録があるか。
pub fn has_manifest(dir: &Path, name: &str) -> bool {
    cached(dir, name, ".manifest.json").is_some()
}

/// 置き場 `dir` にある、プラグイン `name` の `suffix` で終わるファイル（`<名前>.<キー><suffix>`）。
pub fn cached(dir: &Path, name: &str, suffix: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_prefix(&format!("{name}.")))
                .and_then(|rest| rest.split_once('.'))
                .is_some_and(|(_, s)| format!(".{s}") == suffix)
        })
}

/// 見積もりの工数の表。
pub const ESTIMATE_RATES: &str = r#"unit = "人日"

[factors]
requirement-only = 1.5
designed = 1.2
implemented = 1.0

[kinds.screen]
label = "画面"
design = 0.5
impl = 2.0
unit-test = 1.0
modify = 0.5
ai-hours = 0.5
ai-tokens = 400000
"#;

/// UI の fixture に `estimate` を宣言し、`a.one`（設計あり、画面 2）と `a.two`（実装あり、画面 1）の内訳を書いてコミットする。
/// さらに worktree を作り、`a.one` の本文を変えて画面を 3 にし、`a.two` とその実装を消し、`a.three`（実装あり、画面 1）を足す。
/// メインの worktree と、worktree の直下と名前を返す。
pub fn estimate_repo(name: &str) -> (PathBuf, PathBuf, String) {
    let main = git_repo("ui", name);
    std::fs::copy(probe_wasm(), main.join("probe.wasm")).unwrap();
    std::fs::copy(decisions_wasm(), main.join("decisions.wasm")).unwrap();
    std::fs::copy(estimate_wasm(), main.join("estimate.wasm")).unwrap();
    let toml = main.join("docs/owldex.toml");
    let mut decl = std::fs::read_to_string(&toml).unwrap();
    decl.push_str("\n[plugins.estimate]\npath = \"estimate.wasm\"\n");
    std::fs::write(&toml, decl).unwrap();
    std::fs::create_dir_all(main.join("docs/estimates/breakdowns")).unwrap();
    std::fs::write(main.join("docs/estimates/rates.toml"), ESTIMATE_RATES).unwrap();
    std::fs::write(
        main.join("docs/estimates/breakdowns/a.toml"),
        "[\"a.one\"]\nnote = \"画面 2 つ\"\nscreen = 2\n\n[\"a.two\"]\nnote = \"画面 1 つ\"\nscreen = 1\n",
    )
    .unwrap();
    std::fs::create_dir_all(main.join("src")).unwrap();
    std::fs::write(main.join("src/two.rs"), "// owldex-impl: a.two\n").unwrap();
    git(&main, &["add", "-A"]);
    git(
        &main,
        &["add", "-f", "probe.wasm", "decisions.wasm", "estimate.wasm"],
    );
    git(&main, &["commit", "-q", "-m", "estimate"]);

    let wt = main.with_file_name(format!(
        "{}-wt",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&wt);
    git(
        &main,
        &["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()],
    );
    // パスの宣言は worktree ごとに自分の直下から読むので、git が無視する wasm を worktree にも置く。
    for wasm in ["probe.wasm", "decisions.wasm", "estimate.wasm"] {
        std::fs::copy(main.join(wasm), wt.join(wasm)).unwrap();
    }
    let doc = wt.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(
        &doc,
        text.replace("最初の文。", "最初の新しい文。")
            .replace("[[a.two]]二つめ::\n二つめの文。\n", "")
            .replace("== 表示", "[[a.three]]三つめ::\n足した文。\n\n== 表示"),
    )
    .unwrap();
    std::fs::write(
        wt.join("docs/estimates/breakdowns/a.toml"),
        "[\"a.one\"]\nnote = \"画面 3 つ\"\nscreen = 3\n\n[\"a.three\"]\nnote = \"画面 1 つ\"\nscreen = 1\n",
    )
    .unwrap();
    std::fs::remove_file(wt.join("src/two.rs")).unwrap();
    std::fs::write(wt.join("src/three.rs"), "// owldex-impl: a.three\n").unwrap();
    let wt_name = wt.file_name().unwrap().to_string_lossy().into_owned();
    (main, wt, wt_name)
}

/// 公式プラグイン `wiki` の wasm。
pub fn wiki_wasm() -> PathBuf {
    if let Some(path) = std::env::var_os("OWLDEX_TEST_WIKI_WASM") {
        return PathBuf::from(path);
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/wiki");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_wiki.wasm")
}

/// `daemon` の fixture に `wiki` を宣言し、wiki の文書を置いてコミットする。
/// `docs/wiki/aws/rotate-key.adoc` は正本の要件 `a.one` と、同じ置き場の文書のアンカーを指す。
pub fn wiki_repo(name: &str) -> PathBuf {
    let root = git_repo("daemon", name);
    std::fs::copy(wiki_wasm(), root.join("wiki.wasm")).unwrap();
    std::fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.wiki]\npath = \"wiki.wasm\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("docs/wiki/aws")).unwrap();
    std::fs::write(
        root.join("docs/wiki/aws/rotate-key.adoc"),
        "= キーを入れ替える\n:description: アクセスキーを止めずに入れ替える\n:toc: left\n:wiki-type: task\n:wiki-verified: 2026-12-21 human\n\n== 手順\n\n. 新しいキーを作る\n. xref:../../specs/a/index.adoc#a.one[一つめ] を満たすことを確かめる\n. xref:limits.adoc#quota[上限] を見る\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/wiki/aws/limits.adoc"),
        "= 呼び出しの上限\n:description: API の呼び出しの上限\n:toc: left\n:wiki-type: reference\n:wiki-stale-after: 2000-01-01\n\n[#quota]\n== 上限\n\n1 時間に 5,000 回まで。\n",
    )
    .unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["add", "-f", "wiki.wasm"]);
    git(&root, &["commit", "-q", "-m", "wiki"]);
    root
}

/// host が渡すものを書き出す、テスト用のプラグインの wasm。
pub fn probe_wasm() -> PathBuf {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    build_plugin(
        &core.join("plugin-host/tests/probe"),
        &core.join("target/probe"),
        "owldex_plugin_probe.wasm",
    )
}

/// git を、名前とメールを渡して動かす。
pub fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=owldex",
            "-c",
            "user.email=owldex@example.com",
            // Windows の git の既定で、取り出したファイルの改行が CRLF にならないようにする。
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// fixture を git の管理の外の一時ディレクトリに写し、git のリポジトリにしてコミットする。
pub fn git_repo(scene: &str, name: &str) -> PathBuf {
    let root = copy_fixture_outside_git(scene, name);
    if scene == "daemon" {
        // 要件を指すコードのコメントは、このリポジトリの検査が拾わないよう、ここで書く。
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            "// owldex-impl: a.one\nfn main() {}\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(
            root.join("tests/main.rs"),
            "// owldex-test: a.one\n#[test]\nfn one() {}\n",
        )
        .unwrap();
    }
    if !root.join("docs/owldex.toml").is_file() {
        std::fs::write(root.join("docs/owldex.toml"), "").unwrap();
    }
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    // macOS の一時ディレクトリはシンボリックリンクの先にあるので、たどった場所にする。
    // Windows の `canonicalize` が付ける `\\?\` は、git が読めないので外す。
    let canonical = root.canonicalize().unwrap();
    match canonical.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(stripped) => PathBuf::from(stripped),
        None => canonical,
    }
}

/// Git の共通ディレクトリに対応する、OS の一時ディレクトリ内の実行時ファイルの場所。
pub fn state_dir(main: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let common = main.join(".git");
    let common = common.to_string_lossy();
    #[cfg(windows)]
    let common = common.replace('\\', "/");
    let hash = Sha256::digest(common.as_bytes());
    std::env::temp_dir().join(format!("owldex-{hash:x}"))
}

/// `daemon.json` のプロセス ID。
pub fn daemon_pid(main: &Path) -> Option<u64> {
    let text = std::fs::read(state_dir(main).join("daemon.json")).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&text).ok()?;
    json["pid"].as_u64()
}

/// 常駐プロセスが錠を持っているか。
pub fn daemon_locked(main: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new()
        .write(true)
        .open(state_dir(main).join("daemon.lock"))
    else {
        return false;
    };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

/// `f` が真になるまで、`secs` 秒まで待つ。
pub fn wait_until(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while std::time::Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    f()
}

/// Claude Code の代わりに `owldex mcp` を起動し、標準入出力の JSON-RPC で話す。
pub struct Mcp {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<serde_json::Value>,
    next: u64,
    /// 受けた知らせのメソッドの名前。
    pub notifications: Vec<String>,
}

impl Mcp {
    /// `project` を `CLAUDE_PROJECT_DIR` として起動し、`initialize` を済ませる。その応答も返す。
    pub fn start(project: &Path) -> (Self, serde_json::Value) {
        Self::start_with_release(project, env!("CARGO_PKG_VERSION"))
    }

    pub fn start_with_release(project: &Path, release: &str) -> (Self, serde_json::Value) {
        let (mut mcp, init) = Self::start_cold_with_release(project, release);
        // つなぐときは常駐プロセスを待たないので、一度ツールを呼んで、常駐プロセスが動くのを待つ。
        let _ = mcp.call("check", serde_json::json!({}));
        (mcp, init)
    }

    /// `initialize` だけを済ませ、常駐プロセスが動くのを待たない。
    pub fn start_cold(project: &Path) -> (Self, serde_json::Value) {
        Self::start_cold_with_release(project, env!("CARGO_PKG_VERSION"))
    }

    fn start_cold_with_release(project: &Path, release: &str) -> (Self, serde_json::Value) {
        use std::io::BufRead;
        // macOS では、並んで起動した MCP サーバーがほかの MCP サーバーの標準入力の口を引き継ぐことがある。
        // すると、テストが標準入力を閉じても終わらないので、1 つずつ起動する。
        static SPAWN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let spawning = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
        let mut child = Command::new(env!("CARGO_BIN_EXE_owldex"))
            .arg("mcp")
            .env("OWLDEX_RELEASE_VERSION", release)
            .env("CLAUDE_PROJECT_DIR", project)
            .current_dir(project)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .unwrap();
        drop(spawning);
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let value: serde_json::Value = serde_json::from_str(&line)
                    .unwrap_or_else(|_| panic!("標準出力が JSON ではない: {line}"));
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        let mut mcp = Self {
            child,
            stdin,
            lines: rx,
            next: 0,
            notifications: vec![],
        };
        let init = mcp.request(
            "initialize",
            serde_json::json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "0" },
            }),
        );
        mcp.notify("notifications/initialized");
        (mcp, init)
    }

    fn write(&mut self, message: &serde_json::Value) {
        use std::io::Write;
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    pub fn notify(&mut self, method: &str) {
        self.write(&serde_json::json!({ "jsonrpc": "2.0", "method": method }));
    }

    /// 要求を送り、応答の `result` を返す。
    pub fn request(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        let message = self.request_raw(method, params);
        assert!(message.get("error").is_none(), "{message}");
        message["result"].clone()
    }

    /// 要求を送り、応答をそのまま返す。
    pub fn request_raw(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        self.next += 1;
        let id = self.next;
        self.write(&serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params,
        }));
        loop {
            let message = self
                .lines
                .recv_timeout(std::time::Duration::from_secs(60))
                .expect("応答がない");
            if message["id"] == id {
                return message;
            }
            if let Some(m) = message["method"].as_str() {
                self.notifications.push(m.to_string());
            }
        }
    }

    /// ツールを呼び、結果の文字列と、誤りかを返す。
    pub fn call(&mut self, tool: &str, args: serde_json::Value) -> (String, bool) {
        let result = self.request(
            "tools/call",
            serde_json::json!({ "name": tool, "arguments": args }),
        );
        (
            result["content"][0]["text"].as_str().unwrap().to_string(),
            result["isError"].as_bool().unwrap(),
        )
    }

    /// ツールを呼び、誤りでない結果の文字列を返す。
    pub fn text(&mut self, tool: &str, args: serde_json::Value) -> String {
        let (text, is_error) = self.call(tool, args);
        assert!(!is_error, "{tool}: {text}");
        text
    }

    /// プラグインのコマンドを `plugin` のツールで呼び、結果の文字列と、誤りかを返す。
    pub fn plugin(
        &mut self,
        plugin: &str,
        command: &str,
        args: serde_json::Value,
    ) -> (String, bool) {
        self.call(
            "plugin",
            serde_json::json!({ "plugin": plugin, "command": command, "arguments": args }),
        )
    }

    /// プラグインのコマンドを呼び、誤りでない結果の文字列を返す。
    pub fn plugin_text(&mut self, plugin: &str, command: &str, args: serde_json::Value) -> String {
        let (text, is_error) = self.plugin(plugin, command, args);
        assert!(!is_error, "{plugin} {command}: {text}");
        text
    }

    /// 標準入力を閉じ（Claude Code が終わったときと同じ）、終わるのを待つ。
    pub fn close(mut self) -> std::process::ExitStatus {
        self.stdin.take();
        self.child.wait().unwrap()
    }

    /// 異常終了させる。
    pub fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
