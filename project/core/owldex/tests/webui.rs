//! `owldex webui` を、既定のブラウザの代わりに URL を書き留めるだけのコマンドで確かめる。
//! 差し替えるのは Linux の `xdg-open` なので、Linux でだけ動かす。

#![cfg(target_os = "linux")]

mod common;

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpStream,
};

use common::{daemon_locked, daemon_pid, git_repo, wait_until};

// owldex-test: workspace.lifecycle
#[test]
fn webui_は常駐プロセスを起動してブラウザで開き_ui_の接続が続く間は止まらない() {
    use std::os::unix::fs::PermissionsExt;
    let main = git_repo("daemon", "webui");
    let bin = main.with_file_name(format!(
        "{}-bin",
        main.file_name().unwrap().to_string_lossy()
    ));
    std::fs::create_dir_all(&bin).unwrap();
    let opened = bin.join("opened");
    let script = bin.join("xdg-open");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$1\" > '{}'\n", opened.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_owldex"))
        .arg("webui")
        .current_dir(main.join("docs"))
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let url = String::from_utf8(out.stdout).unwrap().trim().to_string();
    assert!(wait_until(5, || std::fs::read_to_string(&opened)
        .is_ok_and(|u| u.trim() == url)));
    let port: u16 = url
        .trim_start_matches("http://127.0.0.1:")
        .trim_end_matches('/')
        .parse()
        .unwrap();

    // ページを開き、SSE でつなぐ。
    let mut page = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        page,
        "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut status = String::new();
    BufReader::new(&page).read_line(&mut status).unwrap();
    assert!(status.starts_with("HTTP/1.1 200"), "{status}");
    let mut events = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(events, "GET /events HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut status = String::new();
    BufReader::new(&events).read_line(&mut status).unwrap();
    assert!(status.starts_with("HTTP/1.1 200"), "{status}");

    let pid = daemon_pid(&main).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(12));
    assert_eq!(daemon_pid(&main), Some(pid));

    // UI を閉じると止まる。
    drop(events);
    assert!(wait_until(20, || !daemon_locked(&main) && daemon_pid(&main).is_none()));
}
