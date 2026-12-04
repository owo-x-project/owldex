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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/plan");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_plan.wasm")
}

/// 公式プラグイン `decisions` の wasm。
pub fn decisions_wasm() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/decisions");
    build_plugin(&dir, &dir.join("target"), "owldex_plugin_decisions.wasm")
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
    }
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "init"]);
    root.canonicalize().unwrap()
}

/// `<git の共通ディレクトリ>/owldex/`。
pub fn state_dir(main: &Path) -> PathBuf {
    main.join(".git/owldex")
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
        use std::io::BufRead;
        let mut child = Command::new(env!("CARGO_BIN_EXE_owldex"))
            .arg("mcp")
            .env("CLAUDE_PROJECT_DIR", project)
            .current_dir(project)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .unwrap();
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
                assert!(message.get("error").is_none(), "{message}");
                return message["result"].clone();
            }
            if let Some(m) = message["method"].as_str() {
                self.notifications.push(m.to_string());
            }
        }
    }

    /// 知らせを `secs` 秒まで待つ。
    pub fn wait_notification(&mut self, method: &str, secs: u64) -> bool {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        loop {
            if self.notifications.iter().any(|m| m == method) {
                return true;
            }
            let left = end.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return false;
            }
            if let Ok(message) = self.lines.recv_timeout(left)
                && let Some(m) = message["method"].as_str()
            {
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
