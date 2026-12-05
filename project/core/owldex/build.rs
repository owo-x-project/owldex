//! UI に同梱する書体の、配る名前と中身の表を作る。書体は `ui/vendor/<名前>-<版>/` に、
//! fontsource の `wght.css` と `files/*.woff2` を置いたもの。

use std::{env, fs, path::Path};

/// 同梱する書体のディレクトリ。
const FONTS: [&str; 3] = [
    "noto-sans-jp-5.3.1",
    "noto-serif-jp-5.3.1",
    "jetbrains-mono-5.3.0",
];

fn main() {
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/vendor");
    let mut entries = vec![];
    for font in FONTS {
        let dir = vendor.join(font);
        println!("cargo:rerun-if-changed={}", dir.display());
        entries.push((format!("{font}/wght.css"), dir.join("wght.css")));
        let mut files: Vec<_> = fs::read_dir(dir.join("files"))
            .expect("書体のファイルのディレクトリがない")
            .map(|e| e.expect("ディレクトリを読めない").path())
            .filter(|p| p.extension().is_some_and(|e| e == "woff2"))
            .collect();
        files.sort();
        for f in files {
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            entries.push((format!("{font}/files/{name}"), f));
        }
    }
    let mut out = String::from(
        "/// 同梱する書体の、`/assets/fonts/` からの名前と中身。\npub static FONTS: &[(&str, &[u8])] = &[\n",
    );
    for (name, path) in entries {
        out.push_str(&format!(
            "    ({name:?}, include_bytes!({:?})),\n",
            path.display().to_string()
        ));
    }
    out.push_str("];\n");
    let dest = Path::new(&env::var("OUT_DIR").unwrap()).join("fonts.rs");
    fs::write(dest, out).expect("書体の表を書けない");
}
