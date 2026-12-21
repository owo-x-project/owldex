//! UI の印。線だけの SVG で、色は文字の色に従う。

macro_rules! icon {
    ($size:literal, $body:literal) => {
        concat!(
            "<svg width=\"",
            $size,
            "\" height=\"",
            $size,
            "\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">",
            $body,
            "</svg>"
        )
    };
}

pub const SIDEBAR: &str = icon!(
    "20",
    "<rect x=\"3.5\" y=\"4.5\" width=\"17\" height=\"15\" rx=\"2\"></rect><path d=\"M9 4.5v15\"></path>"
);
pub const SEARCH: &str = icon!(
    "18",
    "<circle cx=\"11\" cy=\"11\" r=\"7\"></circle><path d=\"M20 20l-3.5-3.5\"></path>"
);
pub const DOWNLOAD: &str = icon!("20", "<path d=\"M12 4v11M7 10l5 5 5-5M5 20h14\"></path>");
pub const DIFF: &str = icon!("20", "<path d=\"M12 4v8M8 8h8M8 18h8\"></path>");
pub const CLOSE: &str = icon!("16", "<path d=\"M6 6l12 12M18 6L6 18\"></path>");
pub const ARROW: &str = icon!("16", "<path d=\"M4 12h15M14 7l5 5-5 5\"></path>");
pub const DOCUMENT: &str = icon!(
    "14",
    "<path d=\"M6 3h8l4 4v14H6z\"></path><path d=\"M9 12h6M9 16h6\"></path>"
);
pub const FLASK: &str = icon!("14", "<path d=\"M9 3h6M10 3v6l-5 10h14l-5-10V3\"></path>");
pub const CODE: &str = icon!("14", "<path d=\"M8 7l-5 5 5 5M16 7l5 5-5 5\"></path>");
pub const COPY: &str = icon!(
    "14",
    "<rect x=\"8.5\" y=\"8.5\" width=\"12\" height=\"12\" rx=\"2\"></rect><path d=\"M15.5 8.5V5.5a2 2 0 0 0-2-2h-8a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h3\"></path>"
);
pub const CHEVRON: &str = icon!("16", "<path d=\"M6 9l6 6 6-6\"></path>");
pub const SUN: &str = icon!(
    "18",
    "<circle cx=\"12\" cy=\"12\" r=\"4\"></circle><path d=\"M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4\"></path>"
);
pub const MOON: &str = icon!(
    "18",
    "<path d=\"M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z\"></path>"
);
pub const PLUS: &str = icon!("16", "<path d=\"M12 5v14M5 12h14\"></path>");
pub const MINUS: &str = icon!("16", "<path d=\"M5 12h14\"></path>");
pub const FIT: &str = icon!(
    "16",
    "<path d=\"M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5\"></path>"
);
pub const EXPAND: &str = icon!(
    "16",
    "<path d=\"M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7\"></path>"
);
pub const MOVE: &str = icon!(
    "14",
    "<path d=\"M12 3v18M3 12h18M12 3l-3 3M12 3l3 3M12 21l-3-3M12 21l3-3M3 12l3-3M3 12l3 3M21 12l-3-3M21 12l-3 3\"></path>"
);
