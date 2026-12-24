//! 常駐プロセスが配る UI を、常駐プロセスを起動して HTTP で確かめる。

mod common;

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

use common::{
    decisions_wasm, diagram_repo, estimate_repo, git, git_repo, plan_wasm, probe_wasm, state_dir,
    wait_until,
};

/// テストのために起動した常駐プロセスと、止めないための SSE の接続。
struct Ui {
    child: Child,
    port: u16,
    events: BufReader<TcpStream>,
}

impl Ui {
    fn start(main: &Path) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_owldex"))
            .arg("daemon")
            .arg(main)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let info = state_dir(main).join("daemon.json");
        assert!(wait_until(30, || info.exists()), "常駐プロセスが起動しない");
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&info).unwrap()).unwrap();
        let port = json["port"].as_u64().unwrap() as u16;
        // 読み込みを終えるまでは、頼みを待たされる。
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET /events HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let mut events = BufReader::new(stream);
        let mut status = String::new();
        events.read_line(&mut status).unwrap();
        assert!(status.starts_with("HTTP/1.1 200"), "{status}");
        events
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        Self {
            child,
            port,
            events,
        }
    }

    /// GET して、状態の番号と本文を返す。
    fn get(&self, path: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            s,
            "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut raw = vec![];
        s.read_to_end(&mut raw).unwrap();
        let text = String::from_utf8_lossy(&raw).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, body.to_string())
    }

    /// GET して、状態の番号と、頭と、本文のバイト列を返す。
    fn get_raw(&self, path: &str) -> (u16, String, Vec<u8>) {
        self.get_with(path, "")
    }

    fn get_with(&self, path: &str, headers: &str) -> (u16, String, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            s,
            "GET {path} HTTP/1.1\r\nHost: x\r\n{headers}Connection: close\r\n\r\n"
        )
        .unwrap();
        let mut raw = vec![];
        s.read_to_end(&mut raw).unwrap();
        let at = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&raw[..at]).to_lowercase();
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head, raw[at + 4..].to_vec())
    }

    fn page(&self, path: &str) -> String {
        let (status, body) = self.get(path);
        assert_eq!(status, 200, "{path}: {body}");
        body
    }

    /// `name` の知らせを、`secs` 秒まで待つ。来たら中身を返す。
    fn wait_event(&mut self, name: &str, secs: u64) -> Option<String> {
        let end = std::time::Instant::now() + Duration::from_secs(secs);
        let mut event = String::new();
        loop {
            if std::time::Instant::now() > end {
                return None;
            }
            let mut line = String::new();
            match self.events.read_line(&mut line) {
                Ok(0) => panic!("SSE が切れた"),
                Ok(_) => {}
                Err(_) => continue,
            }
            let line = line.trim_end();
            if let Some(e) = line.strip_prefix("event:") {
                event = e.trim().to_string();
            } else if let Some(d) = line.strip_prefix("data:")
                && event == name
            {
                return Some(d.trim().to_string());
            }
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// UI の fixture を git のリポジトリにし、要件を指すコードとプラグインを置く。
fn repo(name: &str) -> PathBuf {
    let root = git_repo("ui", name);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("tests")).unwrap();
    // 要件を指すコードのコメントは、このリポジトリの検査が拾わないよう、ここで書く。
    std::fs::write(
        root.join("src/lib.rs"),
        "pub fn one() {}\n\n// owldex-impl: a.one\npub fn two() {}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("tests/a.rs"),
        "#[test]\nfn x() {}\n\n// owldex-test: a.one\n#[test]\nfn y() {}\n",
    )
    .unwrap();
    std::fs::copy(probe_wasm(), root.join("probe.wasm")).unwrap();
    std::fs::copy(decisions_wasm(), root.join("decisions.wasm")).unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "code"]);
    root
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~/:".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

// owldex-test: ui.server-rendered
// owldex-test: ui.readable
// owldex-test: ui.spec-tree
// owldex-test: ui.minimal
#[test]
fn 正本の_html_をサーバーで作り_目次とパンくずリストと一緒に返す() {
    let main = repo("render");
    let ui = Ui::start(&main);
    let page = ui.page("/specs/a/index.adoc");
    assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
    assert!(page.contains("<title>A</title>"), "{page}");
    assert!(page.contains("<h1>A</h1>"), "{page}");
    // 日本語の文の途中の改行は、空白として組まない。
    assert!(page.contains("最初の文。次の文。"), "{page}");
    // 目次は正本の木で、開いている文書の下に見出しを置く。
    assert!(
        page.contains(
            "<a class=\"tree-link current\" href=\"/specs/a/\"><span class=\"label\">A</span></a>"
        ),
        "{page}"
    );
    assert!(
        page.contains("href=\"#_要件\"><span class=\"label\">要件</span></a>"),
        "{page}"
    );
    assert!(
        page.contains("href=\"/specs/a/design.adoc\"><span class=\"label\">A の設計</span>"),
        "{page}"
    );
    // パンくずリストはノードだけを、index.adoc のタイトルで示す。
    assert!(
        page.contains("<a class=\"crumb\" href=\"/specs/\" title=\"ノードを開く\">例</a><span class=\"sep\" aria-hidden=\"true\">/</span><a class=\"crumb\" href=\"/specs/a/\" title=\"ノードを開く\">A</a></nav>"),
        "{page}"
    );
    // 下のノードがあれば、末尾のボタンで開く。
    let root = ui.page("/specs/index.adoc");
    assert!(
        root.contains("popovertarget=\"crumb-children\"") && root.contains("<div class=\"pop menu\" id=\"crumb-children\" popover><a href=\"/specs/a/\">A</a></div>"),
        "{root}"
    );
    // 見出しの印に説明を付け、補足の文は置かない。
    assert!(page.contains("title=\"差分\""), "{page}");
    // 英数字を組む欧文の書体を同梱して配る。
    let font = ui.get("/assets/inter.woff2");
    assert_eq!(font.0, 200);
    // ルートとノードは index.adoc を出す。
    assert!(ui.page("/").contains("<h1>例</h1>"));
    assert!(ui.page("/specs/a/").contains("<h1>A</h1>"));
    assert_eq!(ui.get("/specs/nothing.adoc").0, 404);
}

// owldex-test: ui.no-requirement-ids
// owldex-test: ui.requirement-cards
#[test]
fn 要件の見出しに_id_と設計とテストと実装の数を添える() {
    let main = repo("cards");
    let ui = Ui::start(&main);
    let page = ui.page("/specs/a/index.adoc");
    assert!(
        page.contains("<dt class=\"hdlist1 req\" id=\"a.one\">"),
        "{page}"
    );
    // ID は示さず、コピーのボタンに持たせる。
    assert!(
        page.contains(
            "data-copy=\"a.one\" title=\"ID をコピーする\" aria-label=\"ID をコピーする\"><svg"
        ),
        "{page}"
    );
    assert!(!page.contains(">a.one<"), "{page}");
    let one = &page[page.find("id=\"a.one\"").unwrap()..page.find("id=\"a.two\"").unwrap()];
    assert!(
        one.contains("title=\"設計からの参照\"")
            && one.contains(&format!("href=\"/search?q={}\"", enc("refs:a.one"))),
        "{one}"
    );
    assert!(one.contains("href=\"?code=test:a.one\""), "{one}");
    assert!(one.contains("href=\"?code=impl:a.one\""), "{one}");
    // 参照のない数は押せない。
    let two = &page[page.find("id=\"a.two\"").unwrap()..];
    assert!(
        !two[..two.find("</dt>").unwrap()].contains("code="),
        "{two}"
    );
}

// owldex-test: ui.code-preview
#[test]
fn テストと実装のコードを右のパネルに開き_コメントの行を目立たせる() {
    let main = repo("code");
    let ui = Ui::start(&main);
    let page = ui.page("/specs/a/index.adoc?code=test:a.one");
    let panel = &page[page.find("<aside").unwrap()..];
    assert!(
        panel.starts_with("<aside class=\"open\" id=\"panel\""),
        "{panel}"
    );
    assert!(panel.contains(">tests/a.rs</a>"), "{panel}");
    assert!(panel.contains("data-focus=\"3\""), "{panel}");
    assert!(panel.contains("class=\"language-rust\""), "{panel}");
    assert!(panel.contains("fn y() {}"), "{panel}");
    assert!(
        panel.contains("href=\"/specs/a/index.adoc\""),
        "閉じる: {panel}"
    );
    // 開いている数は差し色にする。
    assert!(page.contains("class=\"cnt on\""), "{page}");
    // 既定は閉じている。
    let closed = ui.page("/specs/a/index.adoc");
    assert!(
        closed.contains("<aside class=\"\" id=\"panel\""),
        "{closed}"
    );
}

// owldex-test: ui.worktrees
// owldex-test: ui.diff
#[test]
fn ほかの_worktree_の正本を開き_描画した文書の上とソースで差分を示す() {
    let main = repo("worktrees");
    let wt = main.with_file_name(format!(
        "{}-wt",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&wt);
    git(
        &main,
        &["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()],
    );
    let doc = wt.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(
        &doc,
        text.replace("最初の文。", "最初の新しい文。")
            .replace("[[a.two]]二つめ::\n二つめの文。\n", "")
            .replace("== 表示", "[[a.three]]三つめ::\n足した文。\n\n== 表示"),
    )
    .unwrap();
    let name = wt.file_name().unwrap().to_string_lossy().into_owned();
    let ui = Ui::start(&main);

    // worktree の名前は git が付けた名前で、URL に含める。
    let page = ui.page(&format!("/w/{name}/specs/a/index.adoc"));
    assert!(page.contains("最初の新しい文。"), "{page}");
    assert!(
        page.contains(&format!("data-worktree=\"{name}\"")),
        "{page}"
    );
    assert!(
        page.contains("href=\"/specs/a/index.adoc\">main</a>"),
        "{page}"
    );
    assert!(!ui.page("/specs/a/index.adoc").contains("最初の新しい文。"));

    // 描画した文書の上の強調。比べる相手は、ほかの worktree と、今のブランチの origin。
    let diff = ui.page(&format!("/w/{name}/specs/a/index.adoc?diff=main"));
    assert!(diff.contains("最初の<ins>新しい</ins>文。"), "{diff}");
    assert!(
        diff.contains("class=\"hdlist1 diff-ins req\" id=\"a.three\""),
        "{diff}"
    );
    assert!(
        diff.contains("class=\"hdlist1 diff-del req\" id=\"a.two\""),
        "{diff}"
    );
    assert!(diff.contains("data-diff-worktree=\"\""), "{diff}");
    assert!(diff.contains("<option value=\"/w/"), "{diff}");
    // origin にないブランチは、比べる相手に出さず、指定しても受け付けない。
    assert!(!diff.contains(">origin/side</option>"), "{diff}");
    assert_eq!(
        ui.get(&format!("/w/{name}/specs/a/index.adoc?diff=origin/side"))
            .0,
        404
    );
    // 差分の間は、正本へのリンクにも差分を付け続ける。
    assert!(diff.contains("/specs/a/index.adoc?diff=main"), "{diff}");
    // 目次に変更の数を添える。文書は変わった行のまとまりの数、ノードは下を合わせた数、見出しは節の中の印の数。
    let side = between(&diff, "<nav id=\"side\"", "</nav>");
    assert!(
        side.contains(
            "<span class=\"label\">A</span><span class=\"chg\" title=\"変更の数\">3</span>"
        ),
        "{side}"
    );
    assert!(
        side.contains("href=\"#_要件\"><span class=\"label\">要件</span><span class=\"chg\" title=\"変更の数\">"),
        "{side}"
    );
    assert!(
        !ui.page(&format!("/w/{name}/specs/a/index.adoc"))
            .contains("class=\"chg\"")
    );

    // ソースの差分。
    let source = ui.page(&format!(
        "/w/{name}/specs/a/index.adoc?diff=main&view=source"
    ));
    assert!(source.contains("data-lines=\""), "{source}");
    assert!(source.contains("最初の新しい文。"), "{source}");

    // 知らない相手は受け付けない。
    assert_eq!(
        ui.get(&format!("/w/{name}/specs/a/index.adoc?diff=..%2Fx"))
            .0,
        404
    );
}

// owldex-test: ui.diff
#[test]
fn push_していない変更を_git_show_で読んだ版と比べる() {
    let origin = repo("upstream-origin");
    let clone = origin.with_file_name(format!(
        "{}-clone",
        origin.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&clone);
    git(
        origin.parent().unwrap(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    for f in ["probe.wasm", "decisions.wasm"] {
        std::fs::copy(origin.join(f), clone.join(f)).unwrap();
    }
    let doc = clone.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(&doc, text.replace("二つめの文。", "二つめの直した文。")).unwrap();
    let ui = Ui::start(&clone);
    let diff = ui.page("/specs/a/index.adoc?diff=origin/main");
    assert!(diff.contains("二つめの<ins>直した</ins>文。"), "{diff}");
    assert!(diff.contains(">origin/main</option>"), "{diff}");
}

// owldex-test: ui.live-update
#[test]
fn ファイルが変わると_sse_でパスを知らせ_取り直すと新しい中身になる() {
    let main = repo("live");
    let mut ui = Ui::start(&main);
    ui.page("/specs/a/index.adoc");
    let doc = main.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    // 見張りが動き出す前に書いた変更は知らされないので、知らせが来るまで書き直す。
    let mut data = None;
    for i in 0..10 {
        std::fs::write(&doc, text.replace("最初の文。", &format!("変えた文{i}。"))).unwrap();
        data = ui.wait_event("changed", 3);
        if data.is_some() {
            break;
        }
    }
    let data = data.expect("changed が来ない");
    assert!(data.contains("\"worktree\":\"\""), "{data}");
    assert!(data.contains("docs/specs/a/index.adoc"), "{data}");
    assert!(ui.page("/specs/a/index.adoc").contains("変えた文"));
}

// owldex-test: ui.no-build-step
// owldex-test: ui.partial-navigation
#[test]
fn 素の_javascript_と同梱した部品を配る() {
    let main = repo("assets");
    let ui = Ui::start(&main);
    let page = ui.page("/specs/a/index.adoc");
    for src in [
        "/assets/idiomorph.js",
        "/assets/highlight.js",
        "/assets/app.js",
    ] {
        assert!(page.contains(&format!("src=\"{src}\"")), "{page}");
        assert_eq!(ui.get(src).0, 200, "{src}");
    }
    let app = ui.get("/assets/app.js").1;
    assert!(app.contains("Idiomorph.morph"), "差し替え");
    assert!(app.contains("pointerover"), "先読み");
    assert!(app.contains("new EventSource("), "SSE");
    assert!(ui.get("/assets/highlight.js").1.contains("hljs"));
    assert_eq!(ui.get("/assets/none.js").0, 404);
}

#[test]
fn 検索欄の_q_に結果を返し_問いだけなら条件の一覧を返す() {
    let main = repo("search");
    let ui = Ui::start(&main);
    let page = ui.page(&format!("/search?q={}", enc("二つめ")));
    assert!(
        page.contains("<a class=\"hit\" href=\"/specs/a/index.adoc#a.two\""),
        "{page}"
    );
    let help = ui.page("/search?q=%3F");
    for syntax in [
        "kind:requirement",
        "under:",
        "refs:",
        "has:test",
        "worktree:",
    ] {
        assert!(help.contains(syntax), "{syntax}: {help}");
    }
    let bad = ui.page(&format!("/search?q={}", enc("kind:x")));
    assert!(bad.contains("search-error"), "{bad}");
}

// owldex-test: ui.plugin-placement
// owldex-test: ui.plugin-tiers
// owldex-test: plugins.decisions.show-beside-specs
#[test]
fn プラグインの表示を本文の中と横のパネルとページと付随ファイルのページに置く() {
    let main = repo("plugins");
    let ui = Ui::start(&main);

    // 本文の中: 付随ファイルを指す image:: とブロックのマクロ。
    let page = ui.page("/specs/a/index.adoc");
    assert!(
        page.contains("<svg data-probe=\"image docs/specs/a/refund.flow.d2"),
        "{page}"
    );
    assert!(page.contains("<div class=\"std-table\">"), "{page}");
    // 横の表示への入り口。probe は index.adoc の横には何も出さない。
    assert!(
        page.contains("?side=decisions\">取捨選択の記録</a>"),
        "{page}"
    );
    assert!(!page.contains("side=probe"), "{page}");
    // プラグインのページへの入り口。
    assert!(
        page.contains("href=\"/pages/probe/overview\">概要</a>"),
        "{page}"
    );

    // 横のパネル: 取捨選択の記録を about の指す正本の横に。
    let side = ui.page("/specs/a/index.adoc?side=decisions");
    let panel = &side[side.find("<aside").unwrap()..];
    assert!(panel.contains("<h3>別の案</h3>"), "{panel}");
    assert!(panel.contains("外の理由"), "{panel}");

    // 横のパネル: 独自の部品は、プラグインの JS を読んでタグで描く。
    let design = ui.page("/specs/a/design.adoc?side=probe");
    assert!(
        design.contains("src=\"/plugins/probe/view.js\""),
        "{design}"
    );
    assert!(design.contains("<probe-view data-json="), "{design}");
    assert_eq!(ui.get("/plugins/probe/view.js").0, 200);

    // プラグインのページと、付随ファイルそのものの表示。
    assert!(
        ui.page("/pages/probe/overview")
            .contains("<p>page overview</p>")
    );
    assert!(
        ui.page("/files/a/refund.flow.d2")
            .contains("data-probe=\"file docs/specs/a/refund.flow.d2\"")
    );
    assert_eq!(ui.get("/files/a/refund.flow.d2?raw=1").1, "a -> b\n");
}

/// `<tag` で始まる最初の要素から、`end` までの部分。
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text
        .find(start)
        .unwrap_or_else(|| panic!("{start} がない: {text}"));
    let rest = &text[from..];
    &rest[..rest.find(end).map_or(rest.len(), |i| i + end.len())]
}

/// HTML 属性の値だけを返す（between は区切りも含む）。
fn attribute<'a>(html: &'a str, name: &str) -> &'a str {
    html.split_once(&format!("{name}=\""))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(value, _)| value)
        .unwrap_or_else(|| panic!("{name} がない: {html}"))
}

// owldex-test: ui.standard-table
// owldex-test: ui.live-update
#[test]
fn 標準の部品の表を_前の文とまとまりと小計と合計と閉じた内訳と並べ替えの値で描く() {
    let main = repo("table");
    let ui = Ui::start(&main);
    let page = ui.page("/specs/a/index.adoc");
    let table = between(&page, "<div class=\"std-table\">", "</table></div>");

    // 表の前に置く文を、1 行ずつ段落にする。
    assert!(
        table.starts_with("<div class=\"std-table\"><p class=\"std-lead\">前の文 1</p><p class=\"std-lead\">前の文 2</p><input"),
        "{table}"
    );
    // 行が 10 を超えるので、絞り込みの欄を置く。
    assert!(
        table.contains("<input class=\"std-filter\" type=\"search\""),
        "{table}"
    );
    // 列の見出し。数値の列は右に寄せる。
    assert!(
        table.contains("<th data-col=\"0\" title=\"押すたびに昇順、降順、元の順\">名前</th><th class=\"num\" data-col=\"1\""),
        "{table}"
    );
    // まとまりごとに名前の行、行、小計の行。数値は列の小数の桁数で示し、並べ替えには元の値を使う。
    assert!(
        table.contains("<tbody class=\"std-group\" data-name=\"新規\"><tr class=\"std-group-name\"><th colspan=\"3\">新規</th></tr>"),
        "{table}"
    );
    assert!(
        table.contains("<tr class=\"std-row\" data-i=\"4\" data-key=\"a5\"><td data-sort=\"a5\">a5</td><td class=\"num\" data-sort=\"5\">5.00</td><td class=\"nw\" data-sort=\"\"></td>"),
        "{table}"
    );
    assert!(
        table.contains("<tr class=\"std-subtotal\"><td data-sort=\"小計\">小計</td><td class=\"num\" data-sort=\"21\">21.00</td></tr></tbody>"),
        "{table}"
    );
    // 内訳のある行には印を付け、内訳はすぐ下に閉じて置く。描き直しで開いた行を最初のセルの文字で見分ける。
    assert!(
        table.contains("<tr class=\"std-row has-detail\" data-i=\"1\" data-key=\"a2\"><td data-sort=\"a2\"><span class=\"std-toggle\" aria-hidden=\"true\"></span>a2</td>"),
        "{table}"
    );
    let detail = between(
        table,
        "<tr class=\"std-detail\" hidden>",
        "</tr></tbody></table>",
    );
    assert!(
        detail.contains("<td class=\"num\" data-sort=\"1.5\">1.5</td>"),
        "{detail}"
    );
    // リンクのセルは、ほかのリンクと同じく a で移る。
    assert!(
        table.contains("<a href=\"/specs/a/design.adoc\">設計 | 本</a>"),
        "{table}"
    );
    // 合計の行はいくつでも、見出しの直後に置く。
    assert!(
        table.contains(
            "</thead><tbody class=\"std-totals\"><tr class=\"std-total\"><td data-sort=\"新規の合計\">新規の合計</td>"
        ),
        "{table}"
    );
    // どのセルも短い列は折り返さない。長いセルのある最初の列は折り返す。
    assert!(
        table.contains("<td class=\"nw\" data-sort=\"設計 | 本\">"),
        "{table}"
    );
    assert!(
        table.contains(
            "<td data-sort=\"合計\">合計</td><td class=\"num\" data-sort=\"231\">231.00</td>"
        ),
        "{table}"
    );

    // 動きは JS が足し、morph で差し替えた後に覚えた状態を当て直す。
    let js = ui.page("/assets/app.js");
    assert!(
        js.split_once("function swap(").is_some_and(|(_, rest)| {
            rest.split_once("function afterSwap()")
                .is_some_and(|(swap, _)| {
                    swap.contains("window.Idiomorph.morph(main, incoming, options)")
                        && swap.contains("applyParts();")
                })
        }),
        "差し替えの後に部品の状態を当て直す"
    );
}

// owldex-test: ui.standard-diagram
// owldex-test: ui.live-update
#[test]
fn 標準の部品の図は_svg_を拡大と移動のための層に入れて埋め込む() {
    let main = repo("diagram");
    let ui = Ui::start(&main);
    let page = ui.page("/files/a/refund.flow.d2");
    // viewBox のない SVG には、幅に収めて縮められるよう、width と height から viewBox を足す。
    assert!(
        page.contains("<div class=\"std-diagram\" title=\"Ctrl か ⌘ を押しながらホイールで拡大、ドラッグで移動、ダブルクリックで元に戻す。タッチでは 2 本の指で移動し、つまんで拡大する\"><div class=\"std-diagram-view\"><svg viewBox=\"0 0 400 200\" xmlns=\"http://www.w3.org/2000/svg\" width=\"400\""),
        "{page}"
    );
    // 拡大と移動ができると分かるよう、移動の印と、縮小、倍率、拡大、元に戻すのボタンを置く。
    let tools = between(&page, "<div class=\"std-diagram-tools\">", "</div>");
    for part in [
        "ドラッグで移動",
        "2 本の指で移動",
        "data-zoom=\"out\"",
        ">100%<",
        "data-zoom=\"in\"",
        "data-zoom=\"reset\"",
        "aria-label=\"全画面で開く\"",
        "aria-label=\"閉じる\"",
    ] {
        assert!(tools.contains(part), "{part}: {tools}");
    }
    let css = ui.page("/assets/app.css");
    assert!(
        css.contains(".std-diagram-view > svg { display: block; max-width: 100%; height: auto; }")
    );
    assert!(css.contains("max-height: 100vh; overflow: hidden;"));
    let js = ui.page("/assets/app.js");
    // 何も押さないホイールはページのスクロールに任せる。
    assert!(js.contains("if (!d || !(e.ctrlKey || e.metaKey || isFull(d))) return;"));
    // 全画面のモーダルは、図の部品を popover で最前面に出し、差し替えでも開いたままにする。
    assert!(js.contains("d.setAttribute('popover', 'manual');"));
    assert!(js.contains("!(name === 'popover' && node.classList.contains('std-diagram'))"));
    assert!(css.contains(".std-diagram:popover-open::backdrop"));
    // タッチは 1 本の指をページのスクロールに任せ、2 本の指で図を動かす。
    assert!(css.contains("touch-action: pan-x pan-y;"));
    assert!(js.contains("if (touch && pointers.size < 2 && !isFull(d)) return;"));
    assert!(js.contains("document.querySelectorAll('.std-diagram').forEach(applyDiagram);"));
}

// owldex-test: plugins.plan.derived-status
#[test]
fn 作業計画のページに早見表をフローの図で出す() {
    let main = repo("plan");
    std::fs::copy(plan_wasm(), main.join("plan.wasm")).unwrap();
    let toml = main.join("docs/owldex.toml");
    let mut decl = std::fs::read_to_string(&toml).unwrap();
    decl.push_str("\n[plugins.plan]\npath = \"plan.wasm\"\n");
    std::fs::write(&toml, decl).unwrap();
    std::fs::create_dir_all(main.join("docs/plans/main")).unwrap();
    std::fs::write(
        main.join("docs/plans/main/phase-01-auto-first.md"),
        "# 最初\n",
    )
    .unwrap();
    std::fs::write(
        main.join("docs/plans/main/phase-02-discussion-next.md"),
        "# 次\n",
    )
    .unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "plan"]);
    let ui = Ui::start(&main);

    let page = ui.page("/specs/index.adoc");
    assert!(
        page.contains("href=\"/pages/plan/overview\">早見表</a>"),
        "{page}"
    );
    let overview = ui.page("/pages/plan/overview");
    // 早見表はフローの図。フェーズを箱に、待つものを矢印にし、着手できるフェーズを目立たせる。
    let svg = between(&overview, "<div class=\"std-diagram\"", "</svg>");
    assert!(
        svg.contains("<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"plan-flow\""),
        "{svg}"
    );
    assert!(svg.contains(">main</text>"), "{svg}");
    assert!(
        svg.contains(">01 · 進める</text>") && svg.contains(">02 · 相談</text>"),
        "{svg}"
    );
    assert_eq!(svg.matches("marker-end=").count(), 1, "{svg}");
    assert_eq!(svg.matches(">着手できる</text>").count(), 1, "{svg}");
    assert_eq!(svg.matches(">待ち</text>").count(), 1, "{svg}");
}

// owldex-test: ui.no-requirement-ids
// owldex-test: plugins.estimate.table
// owldex-test: plugins.estimate.diff
// owldex-test: plugins.estimate.summary
#[test]
fn 見積もりのページに見積もり表を出し_差分の設定で選んだ_worktree_と比べた差分の見積もりを出す() {
    let (main, _wt, name) = estimate_repo("estimate");
    let ui = Ui::start(&main);

    let page = ui.page("/specs/index.adoc");
    assert!(
        page.contains("href=\"/pages/estimate/table\">見積もり表</a>"),
        "{page}"
    );
    let page = ui.page("/pages/estimate/table");
    // 内訳の表が中に入るので、外側の表の終わりまでを取る。
    let table = between(&page, "<div class=\"std-table\">", "</table></div>");
    assert!(table.contains(">合計（人日）</th>"), "{table}");
    assert!(
        table.contains("<tbody class=\"std-group\" data-name=\"a\">"),
        "{table}"
    );
    // a.one: 2 × (0.5, 2.0, 1.0) × 1.2。行を開くと種類ごとの工数が見える。
    assert!(table.contains(">設計あり<"), "{table}");
    assert!(table.contains(">8.4<"), "{table}");
    assert!(table.contains("std-detail"), "{table}");
    // 表の前に 3 つの合計を置く。
    assert!(
        table.starts_with("<div class=\"std-table\"><p class=\"std-lead\">残り 8.4 / 全体 13.7</p><p class=\"std-lead\">実装ありで補正した全体 11.9</p>"),
        "{table}"
    );
    assert!(table.contains(">実装あり<"), "{table}");
    assert!(table.contains(">AI のトークン</th>"), "{table}");
    // 要件は見出しを要件へのリンクにし、ID は示さずにコピーのボタンに持たせる。ID の列は置かない。
    assert!(
        table.contains("<td class=\"req-cell\" data-sort=\"一つめ\"><span class=\"std-toggle\" aria-hidden=\"true\"></span><a href=\"/specs/a/index.adoc#a.one\">一つめ</a><button class=\"req-id\" type=\"button\" data-copy=\"a.one\""),
        "{table}"
    );
    assert!(
        !table.contains(">a.one<") && !table.contains(">ID</th>"),
        "{table}"
    );
    // トークンは K、M で縮める。
    assert!(table.contains(">3.4M<"), "{table}");
    // 合計は見出しの直後に置く。8.4 + 実装ありの 3.5
    let foot = between(table, "<tbody class=\"std-totals\">", "</tbody>");
    assert!(foot.contains(">11.9<"), "{foot}");

    // worktree のページで main と比べる。
    let diff = ui.page(&format!("/w/{name}/pages/estimate/table?diff=main"));
    let table = between(&diff, "<div class=\"std-table\">", "</table></div>");
    assert!(table.contains(">区分</th>"), "{table}");
    for kind in [">改修<", ">削除<", ">新規<"] {
        assert!(table.contains(kind), "{kind}: {table}");
    }
    assert!(!table.contains("std-lead"), "{table}");
    let foot = between(table, "<tbody class=\"std-totals\">", "</tbody>");
    // 新規: a.one の増えた画面 1 × 3.5 × 1.2 と、実装ありの a.three の画面 1 × 3.5 × 1.0 = 7.7
    // 改修: a.one の画面 2 × 3.5 × 0.5 × 1.2 と、main で実装ありの a.two の画面 1 × 3.5 × 0.5 × 1.0 = 5.95
    assert!(
        foot.contains(">新規分<") && foot.contains(">7.7<"),
        "{foot}"
    );
    assert!(
        foot.contains(">改修分（削除を含む）<") && foot.contains(">6.0<"),
        "{foot}"
    );
    assert!(foot.contains(">13.7<"), "{foot}");
    // 差分の設定の小窓は、比べる相手を選んだ状態で出る。
    assert!(diff.contains("diff=main"), "{diff}");
}

// owldex-test: plugins.diagram.embed
// owldex-test: plugins.diagram.errors
// owldex-test: plugins.diagram.imports
// owldex-test: ui.live-update
// owldex-test: ui.map
#[test]
fn 図のプラグインは_image_の位置に図を描き_描けない図には説明を出し_取り込んだファイルを書き換えると描き直す()
 {
    let main = diagram_repo("ui-diagram");
    let mut ui = Ui::start(&main);
    let page = ui.page("/specs/architecture.adoc");
    assert!(
        page.contains("<div class=\"std-diagram\" title=\"Ctrl か ⌘ を押しながらホイールで拡大、ドラッグで移動、ダブルクリックで元に戻す。タッチでは 2 本の指で移動し、つまんで拡大する\"><div class=\"std-diagram-view\"><?xml"),
        "{page}"
    );
    assert!(page.contains("開発者"), "{page}");

    // 同じ常駐プロセスで遅延取得も確かめる。
    let (status, head, body) = ui.get_with("/specs/architecture.adoc", "X-Owldex-Deferred: 1\r\n");
    assert_eq!(status, 200, "{head}");
    let deferred = String::from_utf8(body).unwrap();
    let diagram_part = attribute(&deferred, "data-part-url");
    assert!(
        !deferred.contains("<div class=\"std-diagram\""),
        "{deferred}"
    );
    assert!(ui.page(diagram_part).contains("開発者"));

    // 地図の右のパネルでも、図は文書の URL から取って描く。
    let map = ui.page("/map");
    let point = map
        .split("id=\"point:")
        .filter_map(|p| p.split('"').next())
        .find(|k| {
            let url = format!("/map?at={}", enc(k));
            k.starts_with("architecture.adoc") && ui.page(&url).contains("std-diagram")
        })
        .expect("図のある点がない");
    let (_, _, body) = ui.get_with(
        &format!("/map?at={}", enc(point)),
        "X-Owldex-Deferred: 1\r\n",
    );
    let deferred = String::from_utf8(body).unwrap();
    assert!(!deferred.contains("std-diagram"), "{deferred}");
    let part = attribute(&deferred, "data-part-url");
    assert!(part.starts_with("/specs/architecture.adoc?part="), "{part}");
    assert!(!part.contains("at="), "{part}");
    assert!(ui.page(part).contains("開発者"));

    // 検査と同じ説明を、図の位置に出す。
    let page = ui.page("/specs/a/index.adoc");
    assert!(
        page.contains("<p class=\"plugin-error\">プラグイン `diagram`: 表示できない: docs/specs/a/bad.flow.d2:2:21: expected &quot;opacity&quot; to be a number between 0.0 and 1.0</p>"),
        "{page}"
    );

    // ブラウザーの遅延取得でも、同じエラーを空欄や取得失敗に置き換えない。
    let (status, _, body) = ui.get_with("/specs/a/index.adoc", "X-Owldex-Deferred: 1\r\n");
    assert_eq!(status, 200);
    let deferred = String::from_utf8(body).unwrap();
    let error_part = deferred
        .rsplit_once("data-part-url=\"")
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0;
    let error = ui.page(error_part);
    assert!(
        error.contains("class=\"plugin-error\"")
            && error.contains("docs/specs/a/bad.flow.d2:2:21: expected &quot;opacity&quot;"),
        "{error}"
    );

    // docs/specs/ の外の取り込んだファイルを書き換えると、描き直す。
    std::fs::write(
        main.join("docs/shared/people.d2"),
        "dev: 設計者 {shape: person}\n",
    )
    .unwrap();
    let changed = ui.wait_event("changed", 10).expect("変更が知らされない");
    assert!(changed.contains("docs/shared/people.d2"), "{changed}");
    let page = ui.page("/specs/architecture.adoc");
    assert!(page.contains("設計者"), "{page}");
    assert!(!page.contains("開発者"), "{page}");
    let updated = ui.page(diagram_part);
    assert!(updated.contains("設計者"), "{updated}");
    assert!(!updated.contains("開発者"), "{updated}");
}

// owldex-test: ui.export
#[test]
fn 書き出しの小窓に形式と今いる所の対象を出し_書き出したファイルをダウンロードさせる() {
    let main = repo("export");
    let ui = Ui::start(&main);

    // 文書では、今の文書、今のノード、正本の全体から選べる。
    let page = ui.page("/specs/a/index.adoc");
    let menu = between(
        &page,
        "<div class=\"pop export-menu\" id=\"export-menu\"",
        "</button></div>",
    );
    assert!(menu.contains("data-url=\"/export/\""), "{menu}");
    assert!(
        menu.contains("<option value=\"list\" title=\"文書のパスの一覧\" data-target data-against>文書の一覧</option>"),
        "{menu}"
    );
    assert!(
        menu.contains("<option value=\"docs/specs/a/index.adoc\">今の文書</option><option value=\"docs/specs/a\">今のノード</option><option value=\"\">正本の全体</option>"),
        "{menu}"
    );
    // 差分を表示していなければ、比べる相手は示さない。
    assert!(!menu.contains("export-against"), "{menu}");
    // 正本の文書でないページでは、正本の全体だけを選べる。
    let search = ui.page("/search?q=x");
    let menu = between(&search, "<select name=\"target\"", "</select>");
    assert!(
        !menu.contains("今の文書") && !menu.contains("今のノード"),
        "{menu}"
    );

    // 1 つのファイルは、そのままダウンロードさせる。
    let (status, head, body) = ui.get_raw("/export/count?target=docs/specs/a/index.adoc");
    assert_eq!(status, 200, "{head}");
    assert!(
        head.contains("content-disposition: attachment; filename=\"count.txt\""),
        "{head}"
    );
    let body = String::from_utf8(body).unwrap();
    assert!(body.ends_with(" target docs/specs/a/index.adoc"), "{body}");

    // 書き出せないときは、その説明を返す。
    let (status, body) = ui.get("/export/nothing");
    assert_eq!(status, 422, "{body}");
    assert!(body.contains("書き出しの形式 `nothing` はない"), "{body}");
}

// owldex-test: ui.export
#[test]
fn ほかの_worktree_との差分を表示している間は_その_worktree_と比べて書き出す() {
    let (main, _wt, name) = estimate_repo("export-against");
    let ui = Ui::start(&main);
    let page = ui.page(&format!("/w/{name}/specs/a/index.adoc?diff=main"));
    let menu = between(
        &page,
        "<div class=\"pop export-menu\" id=\"export-menu\"",
        "</button></div>",
    );
    assert!(
        menu.contains(&format!("data-url=\"/w/{name}/export/\"")),
        "{menu}"
    );
    assert!(
        menu.contains("<div class=\"row export-against\" data-against=\"main\"><span class=\"against\">main と比べる</span></div>"),
        "{menu}"
    );
    let (status, head, body) = ui.get_raw(&format!("/w/{name}/export/estimate-xlsx?against=main"));
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert!(
        head.contains("filename=\"estimate-against-main.xlsx\""),
        "{head}"
    );
    assert!(
        head.contains(
            "content-type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        ),
        "{head}"
    );
    assert!(common::xlsx_part(&body, "xl/workbook.xml").contains("見積もり概要"));
}

// owldex-test: ui.export
#[test]
fn 複数のファイルになる書き出しは_1_つの_zip_にまとめてダウンロードさせる() {
    let main = diagram_repo("ui-export-zip");
    let mut ui = Ui::start(&main);
    let (status, body) = ui.get("/export/svg");
    assert_eq!(status, 422, "{body}");
    assert!(body.contains("docs/specs/a/bad.flow.d2:2:21"), "{body}");

    std::fs::remove_file(main.join("docs/specs/a/bad.flow.d2")).unwrap();
    ui.wait_event("changed", 10).expect("変更が知らされない");
    let (status, head, body) = ui.get_raw("/export/svg");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert!(head.contains("content-type: application/zip"), "{head}");
    assert!(head.contains("filename=\"svg.zip\""), "{head}");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(body)).unwrap();
    let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["a/order.flow.svg", "system.context.svg"]);
    let mut svg = String::new();
    zip.by_name("system.context.svg")
        .unwrap()
        .read_to_string(&mut svg)
        .unwrap();
    assert!(svg.contains("開発者"), "{svg}");
}

// owldex-test: ui.partial-navigation
#[test]
fn 同じ目次と変更のない応答は再利用できる() {
    let main = repo("ui-cache");
    let ui = Ui::start(&main);
    let path = "/specs/a/index.adoc";
    let deferred = "X-Owldex-Deferred: 1\r\n";
    let (status, head, body) = ui.get_with(path, deferred);
    assert_eq!(status, 200, "{head}");
    assert!(head.contains("private, no-cache"), "{head}");
    let page = String::from_utf8(body).unwrap();
    let key = attribute(&page, "data-tree-key");
    let etag = head.lines().find_map(|l| l.strip_prefix("etag: ")).unwrap();
    let etag = etag.replacen("w/", "W/", 1);
    let (status, head, body) = ui.get_with(path, &format!("{deferred}If-None-Match: {etag}\r\n"));
    assert_eq!(status, 304, "{head}");
    assert!(body.is_empty());
    let (status, head, body) = ui.get_with(
        "/specs/a/design.adoc",
        &format!("{deferred}X-Owldex-Tree: {key}\r\n"),
    );
    assert_eq!(status, 200, "{head}");
    let page = String::from_utf8(body).unwrap();
    assert!(page.contains("data-tree-partial"), "{page}");
}

// owldex-test: plugins.batch.scope
// owldex-test: plugins.batch.views
// owldex-test: plugins.batch.export
#[test]
fn batch_page_scope_and_export() {
    let root = git_repo("plugin-batch", "batch-page");
    std::fs::copy(common::batch_wasm(), root.join("batch.wasm")).unwrap();
    std::fs::create_dir_all(root.join("docs/specs/platform/deep")).unwrap();
    std::fs::create_dir_all(root.join("docs/specs/platform-tools")).unwrap();
    std::fs::create_dir_all(root.join("docs/specs/empty")).unwrap();
    std::fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.batch]\npath = \"batch.wasm\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/specs/index.adoc"),
        "= Root\n\nbatch-index::[]\n\n== ノード\n\n* xref:empty/index.adoc[Empty]\n* xref:platform/index.adoc[Platform]\n* xref:platform-tools/index.adoc[Tools]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/specs/platform/index.adoc"),
        "= Platform\n\n== ノード\n\n* xref:deep/index.adoc[Deep]\n",
    )
    .unwrap();
    std::fs::write(root.join("docs/specs/empty/index.adoc"), "= Empty\n").unwrap();
    for (node, id) in [("platform/deep", "daily"), ("platform-tools", "tools")] {
        let dir = root.join("docs/specs").join(node);
        std::fs::write(
            dir.join("index.adoc"),
            format!("= {id}\n\nimage::jobs.batch.yaml[Jobs]\n"),
        )
        .unwrap();
        let trigger = if id == "daily" {
            "{type: cron, expression: '15 */2 * * *', timezone: UTC}"
        } else {
            "{type: manual}"
        };
        std::fs::write(
            dir.join("jobs.batch.yaml"),
            format!("version: 1\njobs:\n- id: {id}\n  name: {id}-job\n  description: purpose\n  trigger: {trigger}\n"),
        )
        .unwrap();
    }
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "batch"]);
    let ui = Ui::start(&root);
    let page = ui.page("/pages/batch/index?scope=platform");
    let main = between(&page, "<main id=\"main\">", "</main>");
    assert!(main.contains("reference-catalog"), "{main}");
    assert!(main.contains("<h2><a href=\"../../specs/platform/deep/\">platform/deep"));
    assert!(!main.contains("reference-meta"));
    assert!(main.contains("daily-job"), "{main}");
    assert!(!main.contains("tools-job"), "{main}");
    let schedule = [
        "協定世界時（UTC）で毎日00:15から22:15まで、2時間ごと",
        "日本時間では毎日01:15から23:15まで、2時間ごと",
    ];
    let attached = ui.page("/specs/platform/deep/");
    let embedded_index = ui.page("/specs/");
    for line in schedule {
        assert!(main.contains(line), "{main}");
        assert!(attached.contains(line), "{attached}");
        assert!(embedded_index.contains(line), "{embedded_index}");
    }
    assert!(!main.contains("15 */2 * * *"), "{main}");
    let (status, _, data) = ui.get_raw("/export/batch-xlsx?target=docs/specs/platform");
    assert_eq!(status, 200);
    let strings = common::xlsx_part(&data, "xl/sharedStrings.xml");
    assert!(strings.contains("daily-job"), "{strings}");
    assert!(!strings.contains("tools-job"), "{strings}");
    for line in schedule {
        assert!(strings.contains(line), "{strings}");
    }
    assert!(!strings.contains("15 */2 * * *"), "{strings}");
    for internal in [
        "<t>ID</t>",
        "所属ノード",
        "定義元",
        "docs/specs/platform",
        "#daily",
    ] {
        assert!(!strings.contains(internal), "{strings}");
    }
    assert!(common::xlsx_part(&data, "xl/workbook.xml").contains("ジョブ仕様"));
    let (status, _, _) = ui.get_raw("/export/batch-xlsx?target=docs/specs/missing");
    assert_eq!(status, 422);
    let empty = ui.page("/pages/batch/index?scope=empty");
    assert!(empty.contains("0 件"), "{empty}");
}

// owldex-test: plugins.api.contract
// owldex-test: plugins.database.contract
#[test]
fn reference_pages_render_http_contracts_and_share_the_database_route() {
    let root = git_repo("api", "reference-pages");
    std::fs::copy(common::api_wasm(), root.join("api.wasm")).unwrap();
    std::fs::copy(common::database_wasm(), root.join("database.wasm")).unwrap();
    std::fs::write(root.join(".gitignore"), "/*.wasm\n/.owldex/\n").unwrap();
    std::fs::write(
        root.join("docs/owldex.toml"),
        "[plugins.api]\npath = \"api.wasm\"\n[plugins.database]\npath = \"database.wasm\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/specs/platform/index.adoc"),
        "= Platform\n\nimage::service.openapi.yaml[API]\n\nimage::sample.schema.dbml[DB]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/specs/platform/service.openapi.yaml"),
        include_str!("../../../../docs/specs/example/api/sample.openapi.yaml"),
    )
    .unwrap();
    std::fs::write(
        root.join("docs/specs/platform/sample.schema.dbml"),
        include_str!("../../../../docs/specs/example/database/sample.schema.dbml"),
    )
    .unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "reference fixtures"]);
    let ui = Ui::start(&root);

    let page = ui.page("/pages/api/index?scope=platform");
    let body = between(&page, "<main id=\"main\">", "</main>");
    assert!(body.contains("<h2><a href=\"../../specs/platform/\">platform"));
    assert!(!body.contains("href=\"../../files/"));
    let spec = between(body, "class=\"reference-description\"", "<aside");
    for label in [
        "クエリパラメータ",
        "リクエストヘッダー",
        "Cookie の読み取り",
        "レスポンスヘッダー",
        "Cookie の設定",
    ] {
        assert!(spec.contains(label), "{label}: {spec}");
    }
    let examples = between(body, "<aside class=\"reference-examples\"", "</aside>");
    for snippet in [
        "GET /orders/{id}?include={include} HTTP/1.1",
        "X-Request-Id: {X-Request-Id}",
        "Cookie: locale={locale}",
        "HTTP/1.1 200 OK",
        "Set-Cookie: locale=ja; Path=/; SameSite=Lax",
        "ord-123",
        "HTTP/1.1 404 Not Found",
        "order_not_found",
    ] {
        assert!(examples.contains(snippet), "{snippet}: {examples}");
    }

    let page = ui.page("/pages/database/index?scope=platform");
    let sidebar = between(&page, "<div id=\"side-links\">", "</nav>");
    assert!(sidebar.contains("href=\"/pages/database/index\">テーブル一覧</a>"));
    assert!(!sidebar.contains("href=\"/pages/database/er"));
    assert!(page.contains("class=\"reference-catalog\""));
    assert!(page.contains("<h3><code>orders</code></h3>"));
    assert!(!page.contains("<code>public.orders</code>"));
    assert!(page.contains("db-view=er&amp;scope=platform"));

    let er = ui.page("/pages/database/index?db-view=er&scope=platform");
    let body = between(&er, "<main id=\"main\">", "</main>");
    assert!(body.contains("class=\"std-diagram\""), "{body}");
    assert!(body.contains("/pages/database/index?scope=platform"));
    let (status, headers, _) = ui.get_raw("/pages/database/er?scope=platform");
    assert_eq!(status, 307);
    assert!(headers.contains("location: /pages/database/index?db-view=er&scope=platform"));
}

// owldex-test: ui.spec-tree
// owldex-test: plugins.wiki.page
// owldex-test: search.places
#[test]
fn 置き場の文書を正本と同じ形で開き_目次と一覧と検索から移れる() {
    let main = common::wiki_repo("ui");
    let ui = Ui::start(&main);

    let page = ui.page("/places/wiki/aws/rotate-key.adoc");
    assert!(page.contains("<h1>キーを入れ替える</h1>"), "{page}");
    // 正本への xref と、同じ置き場の文書への xref を UI の URL にする。
    assert!(
        page.contains("href=\"/specs/a/index.adoc#a.one\""),
        "{page}"
    );
    assert!(
        page.contains("href=\"/places/wiki/aws/limits.adoc#quota\""),
        "{page}"
    );
    // 正本の目次の下に、置き場の目次を並べる。
    assert!(page.contains("href=\"/places/wiki/\""), "{page}");
    assert!(page.contains("呼び出しの上限"), "{page}");

    let listing = ui.page("/places/wiki/aws/");
    assert!(
        listing.contains(
            "href=\"/places/wiki/aws/limits.adoc\">呼び出しの上限</a> — API の呼び出しの上限"
        ),
        "{listing}"
    );

    let list = ui.page("/pages/wiki/list");
    assert!(
        list.contains("href=\"../../places/wiki/aws/limits.adoc\""),
        "{list}"
    );
    assert!(list.contains("古い"), "{list}");

    let found = ui.page("/search?q=in:wiki+%E4%B8%8A%E9%99%90");
    assert!(found.contains("/places/wiki/aws/limits.adoc"), "{found}");
    assert!(!found.contains("/specs/a/index.adoc"), "{found}");
}

// owldex-test: ui.spec-tree
#[test]
fn 置き場の文書の横の図を正本と同じく描く() {
    let main = diagram_repo("ui-wiki-diagram");
    std::fs::copy(common::wiki_wasm(), main.join("wiki.wasm")).unwrap();
    let toml = main.join("docs/owldex.toml");
    let decl = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        format!("{decl}\n[plugins.wiki]\npath = \"wiki.wasm\"\n"),
    )
    .unwrap();
    std::fs::create_dir_all(main.join("docs/wiki/release")).unwrap();
    std::fs::copy(
        main.join("docs/specs/a/order.flow.d2"),
        main.join("docs/wiki/release/order.flow.d2"),
    )
    .unwrap();
    std::fs::write(
        main.join("docs/wiki/release/order.adoc"),
        "= 注文を流す\n:description: 注文を流す手順\n:toc: left\n:wiki-type: task\n\n== 手順\n\nimage::order.flow.d2[注文の流れ]\n",
    )
    .unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "wiki"]);
    let ui = Ui::start(&main);
    let page = ui.page("/places/wiki/release/order.adoc");
    assert!(page.contains("<svg"), "{page}");
}

// owldex-test: ui.map
// owldex-test: ui.map-stable
#[test]
fn 正本全体の地図を開き_選んだ点の本文と参照を右のパネルに出す() {
    let main = repo("map");
    let ui = Ui::start(&main);
    let page = ui.page("/map");
    // 目次の一番上から開け、上の帯で見せ方を選べる。
    assert!(
        page.contains(
            "<a class=\"tree-link current\" href=\"/map\"><span class=\"label\">全体</span></a>"
        ),
        "{page}"
    );
    assert!(
        page.contains("aria-current=\"page\" href=\"/map\">地図</a>"),
        "{page}"
    );
    assert!(
        ui.page("/specs/a/")
            .contains("<a class=\"tree-link\" href=\"/map\">")
    );
    // ノードは島、要件と中身のある節は点。リンクだけの節は点にしない。
    assert!(page.contains("id=\"isle:a\""), "{page}");
    assert!(
        page.contains("class=\"dot requirement\" id=\"point:a.one\""),
        "{page}"
    );
    assert!(
        page.contains("class=\"dot\" id=\"point:a/design.adoc\""),
        "{page}"
    );
    assert!(!page.contains("#_ノード"), "{page}");
    assert!(!page.contains("panel-inner"), "{page}");
    assert_eq!(page, ui.page("/map"), "同じ正本なのに違う地図になった");

    let page = ui.page("/map?at=a.one");
    let panel = between(&page, "<div class=\"point-panel\">", "</aside>");
    assert!(
        panel.contains("href=\"/specs/a/index.adoc#a.one\">A</a>"),
        "{panel}"
    );
    assert!(panel.contains("最初の文。次の文。"), "{panel}");
    assert!(!panel.contains("二つめの文。"), "{panel}");
    let refs = between(panel, "ここを参照している", "</ul>");
    assert!(refs.contains("href=\"/map?at=a/design.adoc\""), "{refs}");
    assert!(!panel.contains("ここが参照している"), "{panel}");
    assert!(page.contains("class=\"ib close\" href=\"/map\""), "{page}");
    // 本文の xref は、地図でその点を選ぶ。
    let page = ui.page("/map?at=a/design.adoc");
    let panel = between(&page, "<div class=\"point-panel\">", "</aside>");
    assert!(panel.contains("data-point=\"a.one\">一つめ</a>"), "{panel}");
    // 消えた点を指す URL でも、地図は開ける。
    assert!(!ui.page("/map?at=a.gone").contains("panel-inner"));
}

// owldex-test: ui.map-diff
#[test]
fn 地図に_ほかの_worktree_や_push_していない差分を重ねる() {
    let main = repo("map-diff");
    // 消えるノードと、ほかの文書へ移る要件。
    std::fs::create_dir_all(main.join("docs/specs/old")).unwrap();
    std::fs::write(
        main.join("docs/specs/old/index.adoc"),
        "= 古い\n:description: 古い\n\n== 要件\n\n[[old.gone]]消える::\n消える文。\n\n[[old.moved]]移る::\n移る文。\n",
    )
    .unwrap();
    let long = main.join("docs/specs/a/long.adoc");
    let text =
        "= 長い\n:description: 長い\n\n[#two]\n== 二つの段落\n\n変わらない段落。\n\n直す段落。\n";
    std::fs::write(&long, text).unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "old"]);
    git(&main, &["remote", "add", "origin", "."]);
    git(&main, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let wt = main.with_file_name(format!(
        "{}-wt",
        main.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&wt);
    git(
        &main,
        &["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()],
    );
    let doc = main.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(
        &doc,
        text.replace("最初の文。", "最初の新しい文。").replace(
            "== 表示",
            "[[old.moved]]移る::\n移る文。\n\n[[a.three]]三つめ::\n足した文。\n\n== 表示",
        ),
    )
    .unwrap();
    std::fs::remove_dir_all(main.join("docs/specs/old")).unwrap();
    let text = std::fs::read_to_string(&long).unwrap();
    std::fs::write(&long, text.replace("直す段落", "直した段落")).unwrap();
    let name = wt.file_name().unwrap().to_string_lossy().into_owned();
    let ui = Ui::start(&main);
    let isle = |page: &str| {
        between(page, "id=\"isle:a\"", "</g>")
            .split("<circle")
            .nth(1)
            .unwrap()
            .to_string()
    };
    let plain = isle(&ui.page("/map"));

    for against in ["origin/main".to_string(), name] {
        let q = format!("diff={}", enc(&against).replace('/', "%2F"));
        let page = ui.page(&format!("/map?{q}"));
        for want in [
            "class=\"dot requirement changed modified\" id=\"point:a.one\"",
            "class=\"dot requirement changed added\" id=\"point:a.three\"",
            "class=\"dot requirement changed gone\" id=\"point:-old.gone\"",
            // 本文の変わっていない、移っただけの要件。
            "class=\"dot requirement\" id=\"point:old.moved\"",
            // 変わった要件を参照する設計。
            "class=\"dot candidate\" id=\"point:a/design.adoc\"",
            "見直しの候補<b>",
        ] {
            assert!(page.contains(want), "{against}: {want}\n{page}");
        }
        assert!(!page.contains("point:-old.moved"), "{page}");
        assert!(
            page.contains(&format!("<p>{against} との差分</p>")),
            "{page}"
        );
        assert_eq!(isle(&page), plain, "差分で島が動いた");
        // 地図には、描画とソースの切り替えがない。
        assert!(!page.contains(">ソース</a>"), "{page}");

        let page = ui.page(&format!("/map?at=a.one&{q}"));
        let panel = between(&page, "<div class=\"point-panel\">", "</aside>");
        assert!(panel.contains("最初の<ins>新しい</ins>文。"), "{panel}");
        // 本文のすべてが変わったなら、2 度は出さない。
        assert!(!panel.contains("<h3>全文</h3>"), "{panel}");
        let page = ui.page(&format!("/map?at=a/long.adoc%23two&{q}"));
        let panel = between(&page, "<div class=\"point-panel\">", "</aside>");
        let (first, whole) = panel.split_once("<h3>全文</h3>").unwrap();
        assert!(!first.contains("変わらない段落。"), "{panel}");
        assert!(
            first.contains("<ins>") && whole.contains("<ins>"),
            "{panel}"
        );
        assert!(whole.contains("変わらない段落。"), "{panel}");
        let page = ui.page(&format!("/map?at=-old.gone&{q}"));
        let panel = between(&page, "<div class=\"point-panel\">", "</aside>");
        assert!(panel.contains("消える文。"), "{panel}");
        assert!(panel.contains("消えた</p>"), "{panel}");
        assert!(!panel.contains("文書で開く"), "{panel}");
        let page = ui.page(&format!("/map?at=a/design.adoc&{q}"));
        let panel = between(&page, "<div class=\"point-panel\">", "</aside>");
        let to = between(panel, "変わったか消えた参照先", "</ul>");
        assert!(to.contains("<a class=\"modified\" href="), "{to}");
        assert!(to.contains("data-point=\"a.one\""), "{to}");
    }
    // ふだんの地図に、差分の色は残らない。
    assert!(!ui.page("/map").contains("changed"));
}

// owldex-test: ui.review-code
#[test]
fn 要件が変わったのに変わっていないコードと_印のない要件を_地図のパネルと一覧に示す() {
    let main = repo("review-code");
    let doc = main.join("docs/specs/a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(
        &doc,
        text.replace("最初の文。", "最初の新しい文。")
            .replace("== 表示", "[[a.three]]三つめ::\n足した文。\n\n== 表示"),
    )
    .unwrap();
    git(&main, &["remote", "add", "origin", "."]);
    git(&main, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let ui = Ui::start(&main);
    let panel = |at: &str| {
        let page = ui.page(&format!("/map?at={at}&diff=origin/main"));
        between(&page, "<div class=\"point-panel\">", "</aside>").to_string()
    };
    let one = panel("a.one");
    let links = between(&one, "指しているコードに変更なし", "</ul>");
    assert!(links.contains("実装 src/lib.rs"), "{one}");
    assert!(links.contains("テスト tests/a.rs"), "{one}");
    assert!(panel("a.three").contains("コードからの印なし"));
    // 地図の点は変えない。
    let map = ui.page("/map?diff=origin/main");
    assert!(
        map.contains("class=\"dot requirement changed modified\" id=\"point:a.one\""),
        "{map}"
    );
    let list = || ui.page("/outline?diff=origin/main");
    let page = list();
    let review = between(&page, "id=\"review\"", "</section>");
    assert!(review.contains("id=\"stale:a.one\""), "{review}");
    assert!(review.contains("code=impl"), "{review}");
    let unmarked = review.split("コードからの印なし").nth(1).unwrap();
    assert!(
        unmarked.contains("三つめ") && !unmarked.contains("一つめ"),
        "{review}"
    );
    // リンクの先で、そのコードを開ける。
    let href = links.split("href=\"").nth(1).unwrap();
    let href = href.split(['"', '#']).next().unwrap().replace("&amp;", "&");
    assert!(ui.page(&href).contains("pub fn two()"), "{href}");
    // 差分を見ていなければ出さない。
    assert!(!ui.page("/map?at=a.one").contains("変更なし"));

    // コードの片方でも直せば、候補から外す。印は変わらないので、使い回しが切れるまで待つ。
    let code = main.join("src/lib.rs");
    let text = std::fs::read_to_string(&code).unwrap();
    std::fs::write(&code, text.replace("pub fn two()", "pub fn second()")).unwrap();
    assert!(wait_until(20, || !list().contains("id=\"stale:a.one\"")));
}

// owldex-test: ui.map-coverage
#[test]
fn 地図をコードからの印で色分けし_件数を見出しの印と揃える() {
    let main = repo("map-code");
    let ui = Ui::start(&main);
    let page = ui.page("/map?color=code");
    assert!(
        page.contains("aria-current=\"page\" href=\"/map?color=code\">進み具合</a>"),
        "{page}"
    );
    assert!(
        page.contains("class=\"dot requirement code-both\" id=\"point:a.one\""),
        "{page}"
    );
    assert!(
        page.contains("class=\"dot requirement code-none\" id=\"point:a.two\""),
        "{page}"
    );
    let legend = between(&page, "<div class=\"map-legend\">", "</main>");
    assert!(legend.contains("<p>コードからの印</p>"), "{legend}");
    assert!(
        legend.contains("<i class=\"code-both\"></i>テストと実装<b>1</b>"),
        "{legend}"
    );
    let panel = ui.page("/map?at=a.two&color=code");
    assert!(panel.contains("コードからの印なし"), "{panel}");
    assert!(!page.contains("未実装") && !panel.contains("未実装"));
    // 差分を選ぶと、色分けではなく差分を見せる。
    let main_only = ui.page("/map");
    assert!(main_only.contains("href=\"/map?color=code\">進み具合</a>"));
    assert!(!main_only.contains("code-both"));
}

// owldex-test: ui.outline
#[test]
fn 正本全体を一覧で開き_本文を項目ごとに取る() {
    let main = repo("outline");
    let ui = Ui::start(&main);
    let page = ui.page("/outline");
    assert!(
        page.contains("aria-current=\"page\" href=\"/outline\">一覧</a>"),
        "{page}"
    );
    assert!(ui.page("/map").contains("href=\"/outline\">一覧</a>"));
    let main_part = between(&page, "<main id=\"main\">", "</main>");
    // ノードは閉じておき、見出しだけを置く。本文は開いたときに取る。
    assert!(
        main_part.contains("<details class=\"node\" id=\"node:a\">"),
        "{main_part}"
    );
    let item = between(main_part, "id=\"item:a.one\"", "</details>");
    assert!(item.contains("一つめ"), "{item}");
    assert!(
        item.contains("href=\"/specs/a/index.adoc#a.one\""),
        "{item}"
    );
    assert!(!main_part.contains("最初の文。"), "{main_part}");
    let url = item.split("data-part-url=\"").nth(1).unwrap();
    let url = url.split('"').next().unwrap();
    let body = ui.page(url);
    assert!(body.contains("最初の文。次の文。"), "{body}");
    assert!(!body.contains("<main"), "{body}");
    // 本文の xref は、一覧の中の項目へ移る。
    let body = ui.page("/outline?item=a/design.adoc");
    assert!(body.contains("href=\"/outline#item:a.one\""), "{body}");
    assert!(!main_part.contains("変わっていない"), "{main_part}");
}

// owldex-test: ui.outline
#[test]
fn 一覧で差分を見て_題だけの変更や消えた文書や見た目に出ない変更も漏らさない() {
    let main = repo("outline-diff");
    let specs = main.join("docs/specs");
    let write = |path: &str, text: &str| {
        std::fs::create_dir_all(specs.join(path).parent().unwrap()).unwrap();
        std::fs::write(specs.join(path), text).unwrap();
    };
    write("t/index.adoc", "= 題\n:description: 古い説明\n\n文。\n");
    write(
        "c/index.adoc",
        "= 注\n:description: 注\n\n// 古い注\n文。\n",
    );
    write(
        "g/index.adoc",
        "= 消す\n:description: 消す\n\n== 要件\n\n[[g.one]]消える要件::\n消える文。\n",
    );
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "old"]);
    git(&main, &["remote", "add", "origin", "."]);
    git(&main, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    write("t/index.adoc", "= 題\n:description: 新しい説明\n\n文。\n");
    write(
        "c/index.adoc",
        "= 注\n:description: 注\n\n// 新しい注\n文。\n",
    );
    std::fs::remove_dir_all(specs.join("g")).unwrap();
    let doc = specs.join("a/index.adoc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(
        &doc,
        text.replace("最初の文。", "最初の新しい文。")
            .replace("== 表示", "[[a.three]]三つめ::\n足した文。\n\n== 表示"),
    )
    .unwrap();
    let ui = Ui::start(&main);
    let page = ui.page("/outline?diff=origin/main");
    let page = between(&page, "<main id=\"main\">", "</main>");
    for want in [
        "<span class=\"added\">増えた要件<b>1</b></span>",
        "<span class=\"modified\">変わった要件<b>1</b></span>",
        "<span class=\"gone\">消えた要件<b>1</b></span>",
        // 変わった段落と、増えた要件の全文は、その場で示す。
        "最初の<ins>新しい</ins>文。",
        "足した文。",
        "消える文。",
        "文書の説明: <del>古い説明</del> <ins>新しい説明</ins>",
        "注: 見た目に出ない変更がある。",
        "id=\"review:a/design.adoc\"",
    ] {
        assert!(page.contains(want), "{want}\n{page}");
    }
    let one = page.find("id=\"item:a.one\" open").unwrap();
    // 変わっていない要件は、数を示した折りたたみの中に置く。
    let rest = page.find("id=\"rest:a\"").unwrap();
    assert!(one < rest && rest < page.find("id=\"item:a.two\"").unwrap());
    assert!(!page.contains("id=\"rest:a\" open"), "{page}");
    // 本文のリンクは比べる相手で変わるので、変わっていない項目も、差分に切り替えたら取り直す。
    let version = |page: &str| {
        let item = between(page, "id=\"item:a.two\"", "</details>").to_string();
        let v = item.split("data-version=\"").nth(1).unwrap();
        v.split('"').next().unwrap().to_string()
    };
    assert_ne!(version(page), version(&ui.page("/outline")));
    // 差分のまま、変わった要件の全文を取れる。
    let body = ui.page("/outline?diff=origin/main&item=a.one");
    assert!(body.contains("<ins>新しい</ins>"), "{body}");
}

// owldex-test: ui.outline
// owldex-test: ui.map-diff
#[test]
fn ほかの文書へ移っただけの要件を変わったものとせず_ノードは親のすぐ下に並べる() {
    let main = repo("outline-move");
    let specs = main.join("docs/specs");
    let write = |path: &str, text: &str| {
        std::fs::create_dir_all(specs.join(path).parent().unwrap()).unwrap();
        std::fs::write(specs.join(path), text).unwrap();
    };
    let link = "== まとめ\n\n=== 中\n\n文。\n\n== 案内\n\nxref:#_まとめ[まとめ] を見る。\n";
    write("m/index.adoc", &format!("= M\n:description: M\n\n{link}"));
    write("m-kit/index.adoc", "= KIT\n:description: K\n\n文。\n");
    write("m/sub/index.adoc", "= SUB\n:description: S\n\n文。\n");
    let moved = |one: &str, two: &str| {
        format!(
            "\n== 要件\n\n[[m.one]]移る要件::\nxref:{one}[一つめ] と xref:{two}[もう一方]。\n\n[[m.two]]一緒に移る要件::\n文。\n"
        )
    };
    // ノードごと移すときは、節や図へのリンクの書き方は変わらない。
    let whole = "= W\n:description: W\n\n== 要件\n\n[[w.one]]節を指す要件::\nxref:#_補足[補足] と xref:design.adoc#_作り[作り]。\n\n[[w.two]]図のある要件::\n+\nimage::x.png[図]\n\n== 補足\n\n文。\n";
    write("w-old/index.adoc", whole);
    write(
        "w-old/design.adoc",
        "= 作り\n:description: W\n\n== 作り\n\n文。\n",
    );
    let head = "= SUB\n:description: S\n\n文。\n";
    write(
        "m/sub/index.adoc",
        &format!("{head}{}", moved("../../a/index.adoc#a.one", "#m.two")),
    );
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "old"]);
    git(&main, &["remote", "add", "origin", "."]);
    git(&main, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    write("m/sub/index.adoc", head);
    std::fs::rename(specs.join("w-old"), specs.join("w-new")).unwrap();
    write(
        "m/moved.adoc",
        &format!(
            "= 移した先\n:description: M\n{}",
            moved("../a/index.adoc#a.one", "#m.two")
        ),
    );
    let ui = Ui::start(&main);
    let page = ui.page("/outline?diff=origin/main");
    for kind in ["増えた", "変わった", "消えた"] {
        assert!(
            page.contains(&format!("{kind}要件<b>0</b>")),
            "{kind}\n{page}"
        );
    }
    let page = ui.page("/outline");
    let at = |id: &str| page.find(&format!("id=\"node:{id}\"")).unwrap();
    assert!(at("m") < at("m/sub") && at("m/sub") < at("m-kit"), "{page}");
    // 一覧の項目にならない見出しへのリンクは、文書で開く。
    let body = ui.page(&format!("/outline?item=m/index.adoc%23{}", enc("_案内")));
    assert!(
        body.contains("href=\"/specs/m/index.adoc#_まとめ\""),
        "{body}"
    );
}

// owldex-test: ui.map
#[test]
fn 正本が空でも地図を開ける() {
    let main = git_repo("ui", "map-empty");
    std::fs::remove_dir_all(main.join("docs/specs")).unwrap();
    let ui = Ui::start(&main);
    assert!(ui.page("/map").contains("まだ要件も節もない"));
    assert!(ui.page("/outline").contains("まだ要件も節もない"));
}
