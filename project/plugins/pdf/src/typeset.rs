//! 文書モデルを、同梱した Typst のテンプレートとフォントで PDF に組む。

use std::collections::HashMap;
use std::sync::OnceLock;

use typst::diag::{FileError, FileResult, Severity, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

/// 同梱した Typst のテンプレート。
const TEMPLATE: &str = include_str!("../template/owldex.typ");

const MAIN: &str = "#import \"/owldex.typ\": render\n#render(json(\"/model.json\"))\n";

/// 同梱したフォント。OS のフォントは読まない。
// owldex-impl: plugins.pdf.same-output
const FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/NotoSansJP-Regular.otf"),
    include_bytes!("../fonts/NotoSansJP-Bold.otf"),
    include_bytes!("../fonts/DejaVuSansMono.ttf"),
    include_bytes!("../fonts/DejaVuSansMono-Bold.ttf"),
    include_bytes!("../fonts/DejaVuSansMono-Oblique.ttf"),
    include_bytes!("../fonts/DejaVuSansMono-BoldOblique.ttf"),
];

struct Shared {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| {
        let fonts: Vec<Font> = FONTS
            .iter()
            .flat_map(|data| Font::iter(Bytes::new(*data)))
            .collect();
        Shared {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
        }
    })
}

fn id(path: &str) -> FileId {
    RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(path).expect("テンプレートのパスは正しい"),
    )
    .intern()
}

struct Owldex {
    main: FileId,
    sources: HashMap<FileId, Source>,
    files: HashMap<FileId, Bytes>,
}

impl World for Owldex {
    fn library(&self) -> &LazyHash<Library> {
        &shared().library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &shared().book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.sources
            .get(&id)
            .cloned()
            .ok_or_else(|| FileError::NotFound(id.vpath().get_with_slash().into()))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files
            .get(&id)
            .cloned()
            .ok_or_else(|| FileError::NotFound(id.vpath().get_with_slash().into()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        shared().fonts.get(index).cloned()
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        // 表紙に日付を載せないので使わない。いつ書き出しても同じ PDF にするため、決まった日を返す。
        Datetime::from_ymd(2000, 1, 1)
    }
}

/// 文書モデルの JSON と、テンプレートが読むファイルから PDF を組む。
pub fn pdf(model: &str, files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, String> {
    let main = id("/main.typ");
    let template = id("/owldex.typ");
    let mut sources = HashMap::new();
    sources.insert(main, Source::new(main, MAIN.to_string()));
    sources.insert(template, Source::new(template, TEMPLATE.to_string()));
    let mut map = HashMap::new();
    map.insert(id("/model.json"), Bytes::new(model.as_bytes().to_vec()));
    for (path, data) in files {
        map.insert(id(&path), Bytes::new(data));
    }
    let world = Owldex {
        main,
        sources,
        files: map,
    };
    let warned = typst::compile::<typst_layout::PagedDocument>(&world);
    let doc = warned.output.map_err(|e| diagnostics(&e))?;
    let options = typst_pdf::PdfOptions {
        ident: typst::foundations::Smart::Custom("owldex".to_string()),
        creator: typst::foundations::Smart::Custom(None),
        ..Default::default()
    };
    typst_pdf::pdf(&doc, &options).map_err(|e| diagnostics(&e))
}

fn diagnostics(list: &[SourceDiagnostic]) -> String {
    list.iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| format!("Typst: {}", d.message))
        .collect::<Vec<_>>()
        .join("\n")
}
