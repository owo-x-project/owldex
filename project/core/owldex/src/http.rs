//! 常駐プロセスの HTTP につなぐ、標準ライブラリだけで書いた小さなクライアント。
//! 相手は自分の常駐プロセスの localhost だけなので、HTTP/1.1 の要るところだけを扱う。

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

use anyhow::{Context, Result, bail};

fn connect(port: u16, timeout: Option<Duration>) -> Result<TcpStream> {
    let addr = ([127, 0, 0, 1], port).into();
    let stream = match timeout {
        Some(t) => TcpStream::connect_timeout(&addr, t),
        None => TcpStream::connect(addr),
    }
    .context("常駐プロセスにつなげない")?;
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    Ok(stream)
}

/// JSON を POST して、応答の JSON を返す。`timeout` は 1 回の読み書きの待ちの上限。
pub fn post_json(
    port: u16,
    path: &str,
    body: &serde_json::Value,
    timeout: Option<Duration>,
) -> Result<serde_json::Value> {
    let body = serde_json::to_vec(body)?;
    let mut stream = connect(port, timeout)?;
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    let (status, mut body) = read_response(BufReader::new(stream))?;
    let mut buf = vec![];
    body.read_to_end(&mut buf)?;
    if !(200..300).contains(&status) {
        bail!(
            "常駐プロセスが {status} を返した: {}",
            String::from_utf8_lossy(&buf)
        );
    }
    serde_json::from_slice(&buf).context("常駐プロセスの応答を読めない")
}

/// 常駐プロセスに届かなかった誤りか。届かなかったなら、頼みは処理されていない。
pub fn unreachable(e: &anyhow::Error) -> bool {
    e.to_string() == "常駐プロセスにつなげない"
}

/// SSE の流れ。開いている間を、常駐プロセスへの接続とする。
pub struct EventStream {
    body: BufReader<Box<dyn Read + Send>>,
}

impl EventStream {
    pub fn open(port: u16, path: &str) -> Result<Self> {
        let mut stream = connect(port, Some(Duration::from_secs(5)))?;
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAccept: text/event-stream\r\n\r\n"
        )?;
        // 常駐プロセスは何もなくても 15 秒ごとに空の知らせを送る。その数倍のあいだ何も届かなければ、
        // 固まったか接続が途切れたとみなし、流れを閉じる。
        let (status, body) = read_response_then(BufReader::new(stream), |s| {
            s.set_read_timeout(Some(Duration::from_secs(60)))
        })?;
        if status != 200 {
            bail!("常駐プロセスが {status} を返した");
        }
        Ok(Self {
            body: BufReader::new(body),
        })
    }

    /// 次の知らせの名前と中身。流れが閉じたら `None`。
    pub fn next(&mut self) -> Option<(String, String)> {
        let mut event = String::new();
        let mut data: Vec<String> = vec![];
        loop {
            let mut line = String::new();
            if self.body.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if event.is_empty() && data.is_empty() {
                    continue;
                }
                let name = if event.is_empty() {
                    "message".to_string()
                } else {
                    event
                };
                return Some((name, data.join("\n")));
            }
            if let Some(v) = line.strip_prefix("event:") {
                event = v.trim_start().to_string();
            } else if let Some(v) = line.strip_prefix("data:") {
                data.push(v.strip_prefix(' ').unwrap_or(v).to_string());
            }
        }
    }
}

/// 状態の行と頭を読み、状態の番号と、本文を読むものを返す。
fn read_response(reader: BufReader<TcpStream>) -> Result<(u16, Box<dyn Read + Send>)> {
    read_response_then(reader, |_| Ok(()))
}

/// `read_response` と同じだが、頭を読んだあとで `then` を接続に施す。
fn read_response_then(
    mut reader: BufReader<TcpStream>,
    then: impl FnOnce(&TcpStream) -> std::io::Result<()>,
) -> Result<(u16, Box<dyn Read + Send>)> {
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .with_context(|| format!("応答を読めない: {status_line:?}"))?;
    let mut length: Option<usize> = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            bail!("応答の頭の途中で切れた");
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim();
            if k.eq_ignore_ascii_case("content-length") {
                length = v.parse().ok();
            } else if k.eq_ignore_ascii_case("transfer-encoding")
                && v.eq_ignore_ascii_case("chunked")
            {
                chunked = true;
            }
        }
    }
    then(reader.get_ref())?;
    let rest = reader;
    let body: Box<dyn Read + Send> = if chunked {
        Box::new(Chunked {
            inner: rest,
            left: 0,
            done: false,
        })
    } else if let Some(n) = length {
        Box::new(rest.take(n as u64))
    } else {
        Box::new(rest)
    };
    Ok((status, body))
}

/// `Transfer-Encoding: chunked` の本文。
struct Chunked {
    inner: BufReader<TcpStream>,
    left: usize,
    done: bool,
}

impl Read for Chunked {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        if self.left == 0 {
            let mut line = String::new();
            if self.inner.read_line(&mut line)? == 0 {
                self.done = true;
                return Ok(0);
            }
            let size = line.trim().split(';').next().unwrap_or("");
            self.left = usize::from_str_radix(size, 16).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "chunk の大きさを読めない")
            })?;
            if self.left == 0 {
                self.done = true;
                return Ok(0);
            }
        }
        let want = buf.len().min(self.left);
        let n = self.inner.read(&mut buf[..want])?;
        if n == 0 {
            self.done = true;
            return Ok(0);
        }
        self.left -= n;
        if self.left == 0 {
            let mut crlf = String::new();
            self.inner.read_line(&mut crlf)?;
        }
        Ok(n)
    }
}
