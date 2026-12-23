//! `owldex mcp`。Claude Code と標準入出力の JSON-RPC で話す受付。
//!
//! Claude Code に見せる指示文、ツールの一覧、リソースの一覧は固定で、つなぐときに何も待たずに返す。
//! リソースの中身は、読まれたときに、起動時のフックと常駐プロセスが残したプラグインの記録から作る。
//! 常駐プロセスに頼むのはツールの呼び出しだけで、起動したらすぐに裏で常駐プロセスを起こしてつなぐ。
//!
//! 常駐プロセスには SSE を 1 本開いたままにし、それを接続とする。常駐プロセスはこの接続が続く間を
//! セッションとみなす。切れたらつなぎ直し、つなげなくても終わらずに試し続ける。
//! 標準入力が閉じたら（Claude Code が終わったら）、接続を切って終わる。

use std::{
    io::{BufRead, Write},
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use owldex_plugin_host::PluginHost;
use serde_json::{Value, json};

use crate::{http, instance, repo};

/// 受け付ける MCP の版。先頭を既定とする。
const PROTOCOL_VERSIONS: [&str; 4] = ["2025-06-18", "2025-11-25", "2025-03-26", "2024-11-05"];

/// 導入されていないプロジェクトでツールを呼ばれたときの説明。
const NOT_ATTACHED: &str = "このプロジェクトには owldex が導入されていない";

/// 接続がこれより短い間に切れたら、常駐プロセスが落ちたとみなし、つなぎ直すまでの間を延ばす。
const STABLE: Duration = Duration::from_secs(5 * 60);
/// つなぎ直すまでの間の上限。
const MAX_WAIT: Duration = Duration::from_secs(5 * 60);

/// つなぎ直すまでの間。1 秒から始め、うまくいかない間は倍に延ばす。
/// 起動するたびに落ちる常駐プロセスを、休まず起動し直して CPU を使い続けないため。
struct Backoff(Duration);

impl Backoff {
    fn new() -> Self {
        Self(Duration::from_secs(1))
    }

    /// `lived` の間つながってから切れたか、つなげなかった（0）ときに、次に試すまで待つ時間。
    fn next(&mut self, lived: Duration) -> Duration {
        if lived >= STABLE {
            *self = Self::new();
        }
        let wait = self.0;
        self.0 = (wait * 2).min(MAX_WAIT);
        wait
    }
}

struct Session {
    /// Claude Code のプロジェクトのディレクトリ。
    project: PathBuf,
    /// プロジェクトを含む worktree の直下と git の共通ディレクトリ。分かるまで取り直す。
    found: OnceLock<repo::Repo>,
    port: Mutex<u16>,
    out: Mutex<std::io::Stdout>,
}

impl Session {
    fn send(&self, message: &Value) {
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = serde_json::to_writer(&mut *out, message);
        let _ = out.write_all(b"\n");
        let _ = out.flush();
    }

    fn port(&self) -> u16 {
        *self.port.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_port(&self, port: u16) {
        *self.port.lock().unwrap_or_else(|e| e.into_inner()) = port;
    }

    /// プロジェクトを含む worktree。git のリポジトリの外なら `None`。
    fn found(&self) -> Option<&repo::Repo> {
        if let Some(found) = self.found.get() {
            return Some(found);
        }
        let found = repo::locate(&self.project).ok()?;
        Some(self.found.get_or_init(|| found))
    }

    /// owldex が導入されている worktree。導入されていなければ `None`。
    fn attached(&self) -> Option<&repo::Repo> {
        self.found()
            .filter(|f| crate::detach::attached(&f.toplevel))
    }

    /// 常駐プロセスが動いていなければ起動し、SSE を開く。
    fn connect(&self, found: &repo::Repo) -> Result<http::EventStream> {
        let mut last = None;
        let events = format!("{}/events", crate::worktree_prefix(&found.toplevel));
        for _ in 0..5 {
            let info = instance::ensure_running(&found.toplevel, &found.common)?;
            match http::EventStream::open(info.port, &events) {
                Ok(stream) => {
                    self.set_port(info.port);
                    return Ok(stream);
                }
                // 止まりかけの常駐プロセスに当たったら、止まるのを待って起動し直す。
                Err(e) => last = Some(e),
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        Err(last.unwrap_or_else(|| anyhow::anyhow!("常駐プロセスにつなげない")))
    }

    /// 常駐プロセスへの接続を保つ。切れるか、つなげなければ、間を空けて試し続ける。
    /// 導入されていない間は、導入されるのを待つ。
    // owldex-impl: workspace.restart-backoff
    fn keep_connected(&self) {
        let mut backoff = Backoff::new();
        loop {
            // git のリポジトリの外なら、git を何度も呼ばないよう間を空ける。導入されていなければ、導入設定の
            // ファイルがあるかだけを見て待つ。
            if self.found().is_none() {
                std::thread::sleep(Duration::from_secs(30));
                continue;
            }
            let Some(found) = self.attached() else {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            match self.connect(found) {
                Ok(mut stream) => {
                    let start = Instant::now();
                    while stream.next().is_some() {}
                    std::thread::sleep(backoff.next(start.elapsed()));
                }
                Err(e) => {
                    if self.attached().is_some() {
                        eprintln!("owldex: {e:#}");
                    }
                    std::thread::sleep(backoff.next(Duration::ZERO));
                }
            }
        }
    }

    /// ツールの呼び出しを常駐プロセスに頼む。常駐プロセスに届かなければ、起動してからもう一度だけ頼む。
    /// 届いたのに失敗した頼みは、二重に処理しないよう頼み直さない。
    fn call(&self, name: &str, arguments: Value) -> Result<Value> {
        let Some(found) = self.attached() else {
            bail!("{NOT_ATTACHED}");
        };
        let body = json!({
            "root": found.toplevel.to_string_lossy(),
            "name": name,
            "arguments": arguments,
        });
        let port = self.port();
        if port != 0 {
            match http::post_json(port, "/api/call", &body, None) {
                Err(e) if http::unreachable(&e) => {}
                reply => return reply,
            }
        }
        let info = instance::ensure_running(&found.toplevel, &found.common)
            .context("常駐プロセスを起動できない")?;
        self.set_port(info.port);
        http::post_json(info.port, "/api/call", &body, None)
    }

    /// リソースの一覧。求められたときに用意できているプラグインの書き方を含める。
    fn resource_list(&self) -> Vec<Value> {
        let (manifests, _) = self.cached_manifests();
        crate::guide::resource_list(&manifests)
    }

    /// 宣言と取得元とコンパイルの記録が合う manifest と、準備中のプラグインの名前。
    fn cached_manifests(&self) -> (Vec<owldex_plugin_host::Manifest>, Vec<String>) {
        self.attached()
            .and_then(|f| PluginHost::cached_manifests(&f.toplevel).ok())
            .unwrap_or_default()
    }

    /// リソースの中身。読んだときに用意できているプラグインから作る。
    fn read_resource(&self, uri: &str) -> Option<String> {
        let (manifests, pending) = self.cached_manifests();
        crate::guide::read_resource(uri, &manifests, &pending)
    }
}

// owldex-impl: claude-code.mcp-server
// owldex-impl: claude-code.mcp-always-connects
pub fn run() -> Result<()> {
    // 版のつかない置き場の実行ファイルが宣言の版と違えば、宣言の版を用意して起動し直す。
    if let Some(exe) = crate::place::current_for_mcp() {
        crate::place::run_instead(&exe);
    }
    let project = match std::env::var_os("CLAUDE_PROJECT_DIR").filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => std::env::current_dir().context("今のディレクトリが分からない")?,
    };
    let session = Arc::new(Session {
        project,
        found: OnceLock::new(),
        port: Mutex::new(0),
        out: Mutex::new(std::io::stdout()),
    });

    // つなぐのを待たずに、裏で常駐プロセスを起こしてつなぐ。
    let keeper = session.clone();
    std::thread::spawn(move || keeper.keep_connected());

    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            session.send(&json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": "JSON として読めない" },
            }));
            continue;
        };
        // ツールの呼び出しは時間がかかることがあるので、ほかの要求を待たせないよう並べて処理する。
        if message.get("method").and_then(Value::as_str) == Some("tools/call") {
            let session = session.clone();
            std::thread::spawn(move || {
                if let Some(reply) = handle(&session, &message) {
                    session.send(&reply);
                }
            });
            continue;
        }
        if let Some(reply) = handle(&session, &message) {
            session.send(&reply);
        }
    }
    // 標準入力が閉じた。プロセスが終わると、常駐プロセスへの接続も切れる。
    Ok(())
}

/// `initialize` の結果。指示文も一覧も固定なので、何も待たずに返す。
fn initialize(version: &str) -> Value {
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {}, "resources": {} },
        "serverInfo": { "name": "owldex", "version": env!("CARGO_PKG_VERSION") },
        "instructions": crate::guide::MCP_INSTRUCTIONS,
    })
}

/// 1 つの要求に答える。知らせ（`id` のないもの）には答えない。
fn handle(session: &Session, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = if PROTOCOL_VERSIONS.contains(&asked) {
                asked
            } else {
                PROTOCOL_VERSIONS[0]
            };
            Ok(initialize(version))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": crate::daemon::tools::list() })),
        "resources/list" => Ok(json!({ "resources": session.resource_list() })),
        "resources/templates/list" => {
            Ok(json!({ "resourceTemplates": crate::guide::resource_templates() }))
        }
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            session
                .read_resource(uri)
                .map(|text| {
                    json!({ "contents": [{
                        "uri": uri,
                        "mimeType": "text/plain",
                        "text": text,
                    }] })
                })
                .ok_or((-32002, format!("リソース `{uri}` はない")))
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
            Ok(match session.call(name, arguments) {
                Ok(v) => json!({
                    "content": [{ "type": "text", "text": v.get("text").and_then(Value::as_str).unwrap_or("") }],
                    "isError": v.get("isError").and_then(Value::as_bool).unwrap_or(false),
                }),
                Err(e) => json!({
                    "content": [{ "type": "text", "text": format!("owldex: {e:#}") }],
                    "isError": true,
                }),
            })
        }
        _ => Err((-32601, format!("知らないメソッド: {method}"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message },
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // owldex-test: workspace.restart-backoff
    #[test]
    fn すぐ切れる間はつなぎ直すまでの間を延ばし_安定してつながったら戻す() {
        let mut b = Backoff::new();
        let secs: Vec<u64> = (0..11)
            .map(|_| b.next(Duration::from_secs(40)).as_secs())
            .collect();
        assert_eq!(secs, [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
        assert_eq!(b.next(STABLE).as_secs(), 1);
        assert_eq!(b.next(Duration::ZERO).as_secs(), 2);
    }
}
