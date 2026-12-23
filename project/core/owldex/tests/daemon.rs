//! 常駐プロセスを、`owldex mcp` を Claude Code の代わりに起動して確かめる。

mod common;

use std::path::Path;

use common::{Mcp, daemon_locked, daemon_pid, git, git_repo, wait_until};
use serde_json::json;

/// 常駐プロセスが止まるまで待つ。止まるまでの待ちは 10 秒。
fn wait_stopped(main: &Path) -> bool {
    wait_until(20, || !daemon_locked(main) && daemon_pid(main).is_none())
}

/// このリポジトリを受け持つ常駐プロセスの数。worktree の直下は `main` か、その名前に続けたもの。
/// Linux でだけ数えられる。
#[cfg(target_os = "linux")]
fn daemons(main: &Path) -> Option<usize> {
    let prefix = main.to_str()?.as_bytes();
    let mut n = 0;
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let args: Vec<&[u8]> = cmdline.split(|b| *b == 0).collect();
        if args.len() >= 3 && args[1] == b"daemon" && args[2].starts_with(prefix) {
            n += 1;
        }
    }
    Some(n)
}

#[cfg(not(target_os = "linux"))]
fn daemons(_main: &Path) -> Option<usize> {
    None
}

// owldex-test: workspace.one-process
// owldex-test: workspace.clean-worktree
#[test]
fn 複数の_worktree_から_mcp_を起動しても常駐プロセスは_1_つだけ動く() {
    let main = git_repo("daemon", "one-process");
    let wt = main.with_file_name(format!(
        "{}-wt",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&wt);
    git(&main, &["worktree", "add", "-q", wt.to_str().unwrap()]);

    // 同時に起動する。
    let starts: Vec<_> = [&main, &wt, &main, &wt]
        .into_iter()
        .map(|p| {
            let p = p.clone();
            std::thread::spawn(move || Mcp::start(&p).0)
        })
        .collect();
    let mut sessions: Vec<Mcp> = starts.into_iter().map(|h| h.join().unwrap()).collect();

    let pid = daemon_pid(&main).expect("daemon.json がある");
    assert!(daemon_locked(&main));
    for s in &mut sessions {
        assert_eq!(s.text("check", json!({})), "問題はない");
    }
    assert_eq!(daemon_pid(&main), Some(pid));
    if daemons(&main).is_some() {
        assert!(
            wait_until(5, || daemons(&main) == Some(1)),
            "{:?}",
            daemons(&main)
        );
    }

    // 錠と状態は git の共通ディレクトリに置き、作業ツリーを汚さない。
    for dir in [&main, &wt] {
        let out = std::process::Command::new("git")
            .args(["status", "--porcelain", "--ignored"])
            .current_dir(dir)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "",
            "{}",
            dir.display()
        );
    }

    for s in sessions {
        s.close();
    }
    assert!(wait_stopped(&main));
}

// owldex-test: workspace.lifecycle
// owldex-test: claude-code.mcp-session
#[test]
fn つないでいる間は止まらず_接続がすべてなくなると止まる() {
    let main = git_repo("daemon", "lifecycle");
    let (a, _) = Mcp::start(&main);
    let (mut b, _) = Mcp::start(&main);
    let pid = daemon_pid(&main).unwrap();

    // 異常終了しても、OS が接続を閉じる。もう 1 つがつないでいる間は止まらない。
    a.kill();
    std::thread::sleep(std::time::Duration::from_secs(12));
    assert_eq!(daemon_pid(&main), Some(pid));
    assert_eq!(b.text("check", json!({})), "問題はない");

    // 標準入力が閉じたら MCP サーバーは終わり、接続がなくなった常駐プロセスも止まる。
    assert!(b.close().success());
    assert!(wait_stopped(&main));

    // また起動すると、新しい常駐プロセスが動く。
    let (mut c, _) = Mcp::start(&main);
    assert_ne!(daemon_pid(&main), Some(pid));
    assert_eq!(c.text("check", json!({})), "問題はない");
    c.close();
    assert!(wait_stopped(&main));
}

/// `check` の結果に `needle` が出る（`present`）か、出なくなるまで待つ。
fn wait_check(mcp: &mut Mcp, needle: &str, present: bool) -> String {
    let mut last = String::new();
    wait_until(10, || {
        last = mcp.text("check", json!({}));
        last.contains(needle) == present
    });
    last
}

// owldex-test: workspace.all-worktrees
// owldex-test: check.speed
#[test]
fn ファイルの変更で検査の結果が変わり_git_が無視するファイルは扱わない() {
    let main = git_repo("daemon", "watch");
    let (mut mcp, _) = Mcp::start(&main);

    // 正本の変更。
    let a = main.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&a).unwrap();
    std::fs::write(
        &a,
        text.replace("見張りで変わる文。", "xref:nothing.adoc[ない] を指す。"),
    )
    .unwrap();
    let out = wait_check(&mut mcp, "参照の先 `a/nothing.adoc` がない", true);
    assert!(
        out.contains("docs/specs/a/index.adoc:10:1: error[broken-reference]"),
        "{out}"
    );
    std::fs::write(&a, &text).unwrap();
    wait_check(&mut mcp, "broken-reference", false);

    // 新しくできたディレクトリの中のコードからの参照。
    std::fs::create_dir_all(main.join("lib/deep")).unwrap();
    std::fs::write(main.join("lib/deep/x.rs"), "// owldex-impl: a.nothing\n").unwrap();
    let out = wait_check(&mut mcp, "lib/deep/x.rs:1:", true);
    assert!(out.contains("a.nothing"), "{out}");
    std::fs::remove_dir_all(main.join("lib")).unwrap();
    wait_check(&mut mcp, "lib/deep/x.rs", false);

    // git が無視するディレクトリのファイルは扱わない。
    std::fs::create_dir_all(main.join("target/deep")).unwrap();
    std::fs::write(main.join("target/deep/y.rs"), "// owldex-impl: a.nothing\n").unwrap();
    std::fs::write(main.join("src/seen.rs"), "// owldex-impl: a.nothing\n").unwrap();
    let out = wait_check(&mut mcp, "src/seen.rs", true);
    assert!(!out.contains("target/"), "{out}");
    mcp.close();
}

// owldex-test: workspace.all-worktrees
#[test]
fn 無視するディレクトリと入れ子のリポジトリの中は扱わず_管理しているファイルと移してきたものは扱う()
{
    let main = git_repo("daemon", "watch-sift");
    let bad = "// owldex-impl: a.nothing\n";
    std::fs::create_dir_all(main.join("target")).unwrap();
    std::fs::write(main.join("target/kept.rs"), "").unwrap();
    git(&main, &["add", "-f", "target/kept.rs"]);
    let (mut mcp, _) = Mcp::start(&main);

    // 無視するディレクトリへの書き込みが続いた後でも、その中の git が管理しているファイルは扱う。
    for i in 0..50 {
        let dir = main.join(format!("target/deep/{i}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("y.rs"), bad).unwrap();
    }
    // submodule ではない、入れ子のリポジトリ。
    let nested = main.join("nested");
    std::fs::create_dir_all(nested.join("src")).unwrap();
    git(&nested, &["init", "-q"]);
    std::fs::write(nested.join("src/z.rs"), bad).unwrap();
    std::fs::write(main.join("src/first.rs"), bad).unwrap();
    wait_check(&mut mcp, "src/first.rs", true);
    std::fs::write(nested.join("src/again.rs"), bad).unwrap();
    std::fs::write(main.join("target/deep/again.rs"), bad).unwrap();
    std::fs::write(main.join("target/kept.rs"), bad).unwrap();
    let out = wait_check(&mut mcp, "target/kept.rs", true);
    assert!(out.contains("target/kept.rs"), "{out}");
    assert!(!out.contains("nested/"), "{out}");
    assert!(!out.contains("target/deep"), "{out}");

    // Windows では、中を 1 段ずつ見張っているディレクトリの名前を変えられないので、確かめない。
    if !cfg!(windows) {
        // 入れ子のリポジトリが丸ごとなくなり、同じ名前のふつうのディレクトリができたら扱う。
        let away = main.with_file_name(format!(
            "{}-away",
            main.file_name().unwrap().to_string_lossy()
        ));
        let _ = std::fs::remove_dir_all(&away);
        std::fs::rename(&nested, &away).unwrap();
        std::fs::create_dir_all(nested.join("src")).unwrap();
        std::fs::write(nested.join("src/plain.rs"), bad).unwrap();
        let out = wait_check(&mut mcp, "nested/src/plain.rs", true);
        assert!(out.contains("nested/src/plain.rs"), "{out}");
    }

    // 外から移してきたディレクトリは、中のファイルの知らせがなくても読む。移して出したら消す。
    let outside = main.with_file_name(format!(
        "{}-outside",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(outside.join("in/deep")).unwrap();
    std::fs::write(outside.join("in/deep/m.rs"), bad).unwrap();
    std::fs::rename(outside.join("in"), main.join("moved")).unwrap();
    let out = wait_check(&mut mcp, "moved/deep/m.rs", true);
    assert!(out.contains("moved/deep/m.rs"), "{out}");
    if cfg!(windows) {
        std::fs::remove_dir_all(main.join("moved")).unwrap();
    } else {
        std::fs::rename(main.join("moved"), outside.join("out")).unwrap();
    }
    let out = wait_check(&mut mcp, "moved/deep/m.rs", false);
    assert!(!out.contains("moved/deep/m.rs"), "{out}");

    // 無視するのをやめたら、その後の変更を扱う。
    std::fs::write(main.join(".gitignore"), "").unwrap();
    std::fs::write(main.join("src/second.rs"), bad).unwrap();
    wait_check(&mut mcp, "src/second.rs", true);
    std::fs::create_dir_all(main.join("target/new")).unwrap();
    std::fs::write(main.join("target/new/n.rs"), bad).unwrap();
    let out = wait_check(&mut mcp, "target/new/n.rs", true);
    assert!(out.contains("target/new/n.rs"), "{out}");
    mcp.close();
}

/// 見張りのために開くファイルが、ディレクトリの数に応じて増えない。
// owldex-test: workspace.watch-scale
#[cfg(target_os = "macos")]
#[test]
fn ディレクトリが多くても見張りで開くファイルは増えない() {
    let main = git_repo("daemon", "watch-scale");
    for i in 0..200 {
        let dir = main.join(format!("src/a/b/c/d{i}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x.rs"), "").unwrap();
    }
    let (mut mcp, _) = Mcp::start(&main);
    let out = std::process::Command::new("lsof")
        .args(["-p", &daemon_pid(&main).unwrap().to_string()])
        .output()
        .unwrap();
    let open = String::from_utf8_lossy(&out.stdout).lines().count();
    assert!((1..200).contains(&open), "開いているファイル: {open}");

    std::fs::write(
        main.join("src/a/b/c/d199/x.rs"),
        "// owldex-impl: a.nothing\n",
    )
    .unwrap();
    let out = wait_check(&mut mcp, "d199/x.rs", true);
    assert!(out.contains("d199/x.rs"), "{out}");
    mcp.close();
}

// owldex-test: workspace.all-worktrees
#[test]
fn worktree_の追加と削除に追従し_それぞれの正本を受け持つ() {
    let main = git_repo("daemon", "worktrees");
    let (mut mcp, _) = Mcp::start(&main);
    let name = format!("{}-added", main.file_name().unwrap().to_string_lossy());
    let wt = main.with_file_name(&name);
    let _ = std::fs::remove_dir_all(&wt);

    // 常駐プロセスが動いたあとで加えた worktree を探せる。
    git(&main, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    std::fs::write(
        wt.join("docs/specs/a/index.adoc"),
        std::fs::read_to_string(wt.join("docs/specs/a/index.adoc"))
            .unwrap()
            .replace("見張りで変わる文。", "worktree だけの文。"),
    )
    .unwrap();
    let query = json!({ "text": "worktree だけの文", "kind": "requirement", "worktree": &name });
    let mut out = String::new();
    assert!(
        wait_until(10, || {
            out = mcp.text("search", query.clone());
            out.contains("a.one")
        }),
        "{out}"
    );
    assert_eq!(
        out,
        format!("[{name}] docs/specs/a/index.adoc:9:1: requirement a.one 一つめ（一致: 10:1）")
    );
    // 今の worktree（メイン）には、その文はない。
    assert_eq!(
        mcp.text("search", json!({ "text": "worktree だけの文" })),
        "見つからない"
    );

    // その worktree から起動した MCP サーバーは、その worktree の正本を見る。
    let (mut other, _) = Mcp::start(&wt);
    let out = other.text(
        "search",
        json!({ "text": "worktree だけの文", "kind": "requirement" }),
    );
    assert_eq!(
        out,
        "docs/specs/a/index.adoc:9:1: requirement a.one 一つめ（一致: 10:1）"
    );
    other.close();

    // 消した worktree は受け持たない。
    let removed = std::process::Command::new("git")
        .args(["worktree", "remove", "--force", wt.to_str().unwrap()])
        .current_dir(&main)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&removed.stderr);
    // Windows では見張りや git の読み取りと削除が競合し、作業ディレクトリだけが
    // 残ることがある。git はその場合も管理情報を消す。登録解除は必ず確かめる。
    let sharing_conflict = cfg!(windows) && stderr.contains("Permission denied");
    assert!(removed.status.success() || sharing_conflict, "{stderr}");
    assert!(
        !main.join(".git/worktrees").join(&name).exists(),
        "{stderr}"
    );
    assert!(wait_until(10, || mcp.text("search", query.clone()) == "見つからない"));
    // 見張りが登録解除を反映してから、残った作業ディレクトリを片付ける。
    // 他の失敗や、最後まで残るディレクトリは見逃さない。
    assert!(
        wait_until(10, || match std::fs::remove_dir_all(&wt) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => {
                if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145)) {
                    false
                } else {
                    panic!("worktree の削除に失敗: {e}");
                }
            }
        }),
        "{} が残っている: {stderr}",
        wt.display()
    );
    mcp.close();
}

fn daemon_json(main: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(common::state_dir(main).join("daemon.json")).unwrap())
        .unwrap()
}

// owldex-test: workspace.newest-version
#[test]
fn 古い版の常駐プロセスは新しい版の_mcp_がつなぐと入れ替わる() {
    let main = git_repo("daemon", "newest-version");
    let (mut old, _) = Mcp::start(&main);
    let pid = daemon_pid(&main).unwrap();
    assert_eq!(daemon_json(&main)["version"], env!("CARGO_PKG_VERSION"));

    // 動いている常駐プロセスを古い版に見せる。
    let mut info = daemon_json(&main);
    info["version"] = json!("0.0.1");
    std::fs::write(
        common::state_dir(&main).join("daemon.json"),
        serde_json::to_vec(&info).unwrap(),
    )
    .unwrap();

    let (mut new, _) = Mcp::start(&main);
    let swapped = daemon_pid(&main).unwrap();
    assert_ne!(swapped, pid);
    assert_eq!(daemon_json(&main)["version"], env!("CARGO_PKG_VERSION"));
    assert!(!common::state_dir(&main).join("next-version").exists());
    assert_eq!(new.text("check", json!({})), "問題はない");

    // つないでいた MCP サーバーは、つなぎ直して入れ替わった常駐プロセスを使う。
    assert!(wait_until(20, || old.call("check", json!({}))
        == ("問題はない".to_string(), false)));
    assert_eq!(daemon_pid(&main), Some(swapped));

    old.close();
    new.close();
    assert!(wait_stopped(&main));
}

// owldex-test: workspace.newest-version
#[test]
fn 止めるよう頼まれた常駐プロセスは頼んだ版を残し_それより古い常駐プロセスは立たない() {
    let main = git_repo("daemon", "next-version");
    let (mcp, _) = Mcp::start(&main);
    let port = daemon_json(&main)["port"].as_u64().unwrap();
    let next = common::state_dir(&main).join("next-version");

    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
    let body = r#"{"version":"99.0.0"}"#;
    std::io::Write::write_all(
        &mut stream,
        format!(
            "POST /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    )
    .unwrap();
    let mut reply = String::new();
    std::io::Read::read_to_string(&mut stream, &mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    assert!(daemon_pid(&main).is_none());
    assert_eq!(std::fs::read_to_string(&next).unwrap(), "99.0.0");
    mcp.kill();
    assert!(wait_stopped(&main));

    // `next-version` より古い常駐プロセスは、`daemon.json` を書かずに終わる。
    let out = common::owldex(&main, &["daemon", main.to_str().unwrap()]);
    assert!(out.status.success());
    assert!(daemon_pid(&main).is_none());
    assert_eq!(std::fs::read_to_string(&next).unwrap(), "99.0.0");

    // 新しい版の常駐プロセスが止まって `next-version` が古くなれば、版を下げても起動できる。
    std::fs::write(&next, "0.0.1").unwrap();
    let (mut mcp, _) = Mcp::start(&main);
    assert_eq!(mcp.text("check", json!({})), "問題はない");
    assert!(!next.exists());
    mcp.close();
    assert!(wait_stopped(&main));
}

// owldex-test: workspace.newest-version
#[test]
fn 同じ実行ファイルでも配布の版が新しければ常駐プロセスを入れ替える() {
    let main = git_repo("daemon", "release-version");
    let (old, _) = Mcp::start_with_release(&main, "1.0.0");
    let pid = daemon_pid(&main).unwrap();
    assert_eq!(daemon_json(&main)["version"], "1.0.0");

    let (mut new, _) = Mcp::start_with_release(&main, "1.0.1");
    assert_ne!(daemon_pid(&main), Some(pid));
    assert_eq!(daemon_json(&main)["version"], "1.0.1");
    assert_eq!(new.text("check", json!({})), "問題はない");
    old.close();
    new.close();
    assert!(wait_stopped(&main));
}
