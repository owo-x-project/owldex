//! 公式と URL のプラグインの wasm を取得する。

use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig};

/// 取得が終わるまでに待つ時間。
pub(crate) const TIMEOUT: Duration = Duration::from_secs(60);

/// 公式のプラグインの、owldex のリポジトリの GitHub Releases の URL。
pub(crate) fn official_url(name: &str, version: &str) -> String {
    format!(
        "https://github.com/owo-x-project/owldex/releases/download/plugin-{name}-v{version}/{name}.wasm"
    )
}

/// `url` から本文を取得する。リダイレクトをたどり、プロキシの環境変数を使い、
/// 証明書は OS の証明書ストアで確かめる。200 のほかの状態は誤りにし、やり直さない。
/// 誤りは原因の説明。
pub(crate) fn fetch(url: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let explain = |e: ureq::Error| match e {
        ureq::Error::Timeout(_) => format!("{} 秒で終わらない", timeout.as_secs()),
        e => format!("接続できない: {e}"),
    };
    let mut response = agent.get(url).call().map_err(explain)?;
    let status = response.status();
    if status != 200 {
        return Err(format!("状態 {} が返った", status.as_u16()));
    }
    response
        .body_mut()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()
        .map_err(explain)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    use super::*;

    // owldex-test: plugin-host.official-fetch
    #[test]
    fn 公式の版から_github_releases_の_url_を組み立てる() {
        assert_eq!(
            official_url("plan", "0.3.0"),
            "https://github.com/owo-x-project/owldex/releases/download/plugin-plan-v0.3.0/plan.wasm"
        );
    }

    #[test]
    fn 時間内に終わらなければ時間切れを原因にする() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        // 要求を受けて読むが、返さない。
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0; 1024];
            while stream.read(&mut buf).is_ok_and(|n| n > 0) {}
        });
        let e = fetch(&format!("http://{addr}/slow.wasm"), Duration::from_secs(1)).unwrap_err();
        assert_eq!(e, "1 秒で終わらない");
    }

    #[test]
    fn 本文の途中で止まっても時間切れを原因にする() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        // 頭と本文の一部を返し、残りを返さない。
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0; 1024];
            let _ = stream.read(&mut buf);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nabc")
                .unwrap();
            while stream.read(&mut buf).is_ok_and(|n| n > 0) {}
        });
        let e = fetch(&format!("http://{addr}/slow.wasm"), Duration::from_secs(1)).unwrap_err();
        assert_eq!(e, "1 秒で終わらない");
    }
}
