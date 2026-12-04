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
pub const DIFF: &str = icon!("20", "<path d=\"M12 4v8M8 8h8M8 18h8\"></path>");
pub const CLOSE: &str = icon!("16", "<path d=\"M6 6l12 12M18 6L6 18\"></path>");
pub const ARROW: &str = icon!("16", "<path d=\"M4 12h15M14 7l5 5-5 5\"></path>");
pub const DOCUMENT: &str = icon!(
    "14",
    "<path d=\"M6 3h8l4 4v14H6z\"></path><path d=\"M9 12h6M9 16h6\"></path>"
);
pub const FLASK: &str = icon!("14", "<path d=\"M9 3h6M10 3v6l-5 10h14l-5-10V3\"></path>");
pub const CODE: &str = icon!("14", "<path d=\"M8 7l-5 5 5 5M16 7l5 5-5 5\"></path>");
