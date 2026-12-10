//! `owldex mcp`。Claude Code と標準入出力の JSON-RPC で話し、ツールの呼び出しを常駐プロセスに取り次ぐ。
//!
//! 常駐プロセスには SSE を 1 本開いたままにし、それを接続とする。常駐プロセスはこの接続が続く間を
//! セッションとみなす。標準入力が閉じたら（Claude Code が終わったら）、接続を切って終わる。
//!
//! ツールの一覧、指示文、リソースの一覧と中身は、つないだときに常駐プロセスから受け取り、
//! つないでいる間はそれを返す。途中で変えないので、一覧が変わったことは知らせない。

use std::{
    io::{BufRead, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::{http, instance, repo};

/// 受け付ける MCP の版。先頭を既定とする。
const PROTOCOL_VERSIONS: [&str; 4] = ["2025-06-18", "2025-11-25", "2025-03-26", "2024-11-05"];

struct Session {
    root: PathBuf,
    common: PathBuf,
    port: Mutex<u16>,
    out: Mutex<std::io::Stdout>,
    /// つないだときに受け取った、ツールの一覧、指示文、リソース
    offered: Mutex<Option<Value>>,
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

    /// 常駐プロセスが動いていなければ起動し、SSE を開く。
    fn connect(&self) -> Result<http::EventStream> {
        let mut last = None;
        let events = format!("{}/events", crate::worktree_prefix(&self.root));
        for _ in 0..5 {
            let info = instance::ensure_running(&self.root, &self.common)?;
            match http::EventStream::open(info.port, &events) {
                Ok(stream) => {
                    *self.port.lock().unwrap_or_else(|e| e.into_inner()) = info.port;
                    return Ok(stream);
                }
                // 止まりかけの常駐プロセスに当たったら、止まるのを待って起動し直す。
                Err(e) => last = Some(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        Err(last.unwrap_or_else(|| anyhow::anyhow!("常駐プロセスにつなげない")))
    }

    fn post(&self, path: &str, body: Value) -> Result<Value> {
        http::post_json(self.port(), path, &body, None)
    }

    /// つないだときに受け取ったツールの一覧、指示文、リソース。まだ受け取っていなければ受け取る。
    fn offered(&self) -> Result<Value> {
        let mut offered = self.offered.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = &*offered {
            return Ok(v.clone());
        }
        let root = self.root.to_string_lossy().into_owned();
        let v = self.post("/api/tools", json!({ "root": root }))?;
        *offered = Some(v.clone());
        Ok(v)
    }
}

pub fn run() -> Result<()> {
    let dir = match std::env::var_os("CLAUDE_PROJECT_DIR") {
        Some(d) => PathBuf::from(d),
        None => std::env::current_dir().context("今のディレクトリが分からない")?,
    };
    let found = repo::locate(&dir)?;
    if !crate::detach::attached(&found.toplevel) {
        return Ok(());
    }
    let session = Arc::new(Session {
        root: found.toplevel,
        common: found.common,
        port: Mutex::new(0),
        out: Mutex::new(std::io::stdout()),
        offered: Mutex::new(None),
    });
    let mut stream = session.connect()?;

    // 常駐プロセスへの接続を見張る。切れたら（常駐プロセスが異常終了したら）つなぎ直す。
    let listener = session.clone();
    std::thread::spawn(move || {
        loop {
            while stream.next().is_some() {}
            match listener.connect() {
                Ok(s) => stream = s,
                Err(e) => {
                    if !crate::detach::attached(&listener.root) {
                        std::process::exit(0);
                    }
                    eprintln!("owldex: {e:#}");
                    std::process::exit(1);
                }
            }
        }
    });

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
        if let Some(reply) = handle(&session, &message) {
            session.send(&reply);
        }
    }
    // 標準入力が閉じた。プロセスが終わると、常駐プロセスへの接続も切れる。
    Ok(())
}

/// `initialize` の結果。
fn initialize(version: &str, offered: &Value) -> Value {
    let mut result = json!({
        "protocolVersion": version,
        "capabilities": { "tools": {}, "resources": {} },
        "serverInfo": { "name": "owldex", "version": env!("CARGO_PKG_VERSION") },
    });
    if let Some(instructions) = offered.get("instructions").and_then(Value::as_str)
        && !instructions.is_empty()
    {
        result["instructions"] = json!(instructions);
    }
    result
}

/// 受け取ったリソースの並び。
fn resources(offered: &Value) -> Vec<Value> {
    offered
        .get("resources")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// 1 つの要求に答える。知らせ（`id` のないもの）には答えない。
fn handle(session: &Session, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let root = session.root.to_string_lossy().into_owned();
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
            match session.offered() {
                Ok(offered) => Ok(initialize(version, &offered)),
                Err(e) => Err((-32603, format!("{e:#}"))),
            }
        }
        "ping" => Ok(json!({})),
        "tools/list" => session
            .offered()
            .map(|v| json!({ "tools": v.get("tools").cloned().unwrap_or(json!([])) }))
            .map_err(|e| (-32603, format!("{e:#}"))),
        "resources/list" => session
            .offered()
            .map(|v| {
                let list: Vec<Value> = resources(&v)
                    .iter()
                    .map(|r| {
                        let mut r = r.clone();
                        if let Some(o) = r.as_object_mut() {
                            o.remove("text");
                        }
                        r
                    })
                    .collect();
                json!({ "resources": list })
            })
            .map_err(|e| (-32603, format!("{e:#}"))),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            session
                .offered()
                .map_err(|e| (-32603, format!("{e:#}")))
                .and_then(|v| {
                    resources(&v)
                        .into_iter()
                        .find(|r| r["uri"] == uri)
                        .map(|r| {
                            json!({ "contents": [{
                                "uri": uri,
                                "mimeType": r["mimeType"],
                                "text": r["text"],
                            }] })
                        })
                        .ok_or((-32002, format!("リソース `{uri}` はない")))
                })
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
            let reply = session.post(
                "/api/call",
                json!({ "root": root, "name": name, "arguments": arguments }),
            );
            Ok(match reply {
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
