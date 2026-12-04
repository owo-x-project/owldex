//! 検査の「範囲」の節の要件を、実行ファイルを起動して確かめる。

mod common;

use common::{fixture, owldex};

// owldex-test: check.no-suppression
#[test]
fn 規則を無視させる指定を受け付けない() {
    for flag in ["--ignore", "--allow", "--disable"] {
        let out = owldex(&fixture("broken"), &["check", flag, "broken-reference"]);
        assert_eq!(out.status.code(), Some(2), "{flag} を受け付けた");
    }
}
