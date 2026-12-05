//! 公式プラグイン `pdf` を本体から読み込み、図のプラグインの表示を入れて書き出せることを確かめる。

mod common;

use common::{diagram_repo, git, owldex, pdf_wasm, stdout};

// owldex-test: plugins.pdf.target
// owldex-test: plugins.pdf.plugin-views
// owldex-test: plugin-host.export-target
// owldex-test: plugin-host.plugin-views
#[test]
fn 図を入れて正本の全体とノードと文書を書き出し_対象が違えば誤りにする() {
    let main = diagram_repo("pdf-export");
    std::fs::copy(pdf_wasm(), main.join("pdf.wasm")).unwrap();
    let mut toml = std::fs::read_to_string(main.join("docs/owldex.toml")).unwrap();
    toml.push_str("\n[plugins.pdf]\npath = \"pdf.wasm\"\n");
    std::fs::write(main.join("docs/owldex.toml"), toml).unwrap();
    std::fs::write(
        main.join(".gitignore"),
        "/diagram.wasm\n/pdf.wasm\n/.owldex/\n",
    )
    .unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "pdf を足す"]);

    // 描けない図があっても、その説明を置いて書き出す。
    let out = owldex(&main, &["export", "pdf"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(stdout(&out), "wrote: .owldex/out/pdf/specs.pdf\n");
    let pdf = std::fs::read(main.join(".owldex/out/pdf/specs.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    // 同じ正本からは同じ PDF になる。
    owldex(&main, &["export", "pdf"]);
    assert_eq!(
        std::fs::read(main.join(".owldex/out/pdf/specs.pdf")).unwrap(),
        pdf
    );

    let out = owldex(&main, &["export", "pdf", "--target", "docs/specs/a"]);
    assert_eq!(stdout(&out), "wrote: .owldex/out/pdf/a.pdf\n", "{out:?}");
    let out = owldex(
        &main,
        &["export", "pdf", "--target", "docs/specs/architecture.adoc"],
    );
    assert_eq!(
        stdout(&out),
        "wrote: .owldex/out/pdf/architecture.pdf\n",
        "{out:?}"
    );

    let out = owldex(
        &main,
        &["export", "pdf", "--target", "docs/specs/a/order.flow.d2"],
    );
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("ノードでも文書でもない"), "{err}");
    let out = owldex(&main, &["export", "pdf", "--target", "docs/shared"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("docs/specs/ の外"), "{err}");
}
