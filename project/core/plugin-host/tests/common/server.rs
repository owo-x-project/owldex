//! テストの中で立てる、ローカルの HTTP サーバー。`owldex` の CLI のテストも `#[path]` で使う。

#![allow(dead_code)]

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

/// パスに返すもの。
#[derive(Clone)]
pub enum Reply {
    /// 200 と本文
    Body(Vec<u8>),
    /// 302 で、同じサーバーのパスに送る
    Redirect(String),
    /// 本文のない状態
    Status(u16),
}

#[derive(Default)]
struct State {
    routes: HashMap<String, Reply>,
    hits: Vec<String>,
}

pub struct Server {
    base: String,
    state: Arc<Mutex<State>>,
}

impl Server {
    /// 空いたポートで待ち受けを始める。登録のないパスには 404 を返す。
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                if reader.read_line(&mut request).is_err() {
                    continue;
                }
                // 要求の頭を読み切る。
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line != "\r\n" {
                    line.clear();
                }
                let path = request.split(' ').nth(1).unwrap_or("").to_string();
                let reply = {
                    let mut state = shared.lock().unwrap();
                    state.hits.push(path.clone());
                    state.routes.get(&path).cloned()
                };
                let (status, extra, body) = match reply {
                    Some(Reply::Body(body)) => (200, String::new(), body),
                    Some(Reply::Redirect(to)) => (302, format!("Location: {to}\r\n"), vec![]),
                    Some(Reply::Status(code)) => (code, String::new(), vec![]),
                    None => (404, String::new(), vec![]),
                };
                let head = format!(
                    "HTTP/1.1 {status} X\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        Self { base, state }
    }

    pub fn route(&self, path: &str, reply: Reply) {
        self.state
            .lock()
            .unwrap()
            .routes
            .insert(path.to_string(), reply);
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// `path` が要求された回数。
    pub fn hits(&self, path: &str) -> usize {
        self.state
            .lock()
            .unwrap()
            .hits
            .iter()
            .filter(|p| *p == path)
            .count()
    }
}

/// 待ち受けていないポートの URL。
pub fn closed_url(path: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}{path}")
}
