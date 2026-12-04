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
    git(
        &main,
        &["worktree", "remove", "--force", wt.to_str().unwrap()],
    );
    assert!(wait_until(10, || mcp.text("search", query.clone()) == "見つからない"));
    mcp.close();
}
