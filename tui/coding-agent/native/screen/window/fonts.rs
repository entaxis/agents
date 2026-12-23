//! Text faces of the system. The window's own faces have one weight, so real
//! strong and italic text needs installed files. A missing file falls back.
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

pub(super) const STRONG: &str = "strong";
pub(super) const ITALIC: &str = "italic";

/// Regular, strong and italic files of one family. The first family with a
/// regular file wins.
const TEXT: [[&str; 3]; 5] = [
    [
        "/usr/share/fonts/adobe-source-sans/SourceSans3-Regular.otf",
        "/usr/share/fonts/adobe-source-sans/SourceSans3-Semibold.otf",
        "/usr/share/fonts/adobe-source-sans/SourceSans3-It.otf",
    ],
    [
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/noto/NotoSans-Italic.ttf",
    ],
    [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Italic.ttf",
    ],
    [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
    ],
    [
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Oblique.ttf",
    ],
];

const CODE: [&str; 5] = [
    "/usr/share/fonts/adobe-source-code-pro/SourceCodePro-Regular.otf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
];

/// Status marks, arrows and keyboard hints of the shared screen.
const SYMBOLS: [&str; 3] = [
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
];

fn read(path: &str) -> Option<Arc<FontData>> {
    Some(FontData::from_owned(std::fs::read(path).ok()?).into())
}

pub(super) fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let text = fonts.families[&FontFamily::Proportional].clone();
    let faces = TEXT
        .iter()
        .find_map(|[regular, strong, italic]| {
            Some([read(regular), read(strong), read(italic)]).filter(|f| f[0].is_some())
        })
        .unwrap_or_default();
    let families = [
        FontFamily::Proportional,
        FontFamily::Name(STRONG.into()),
        FontFamily::Name(ITALIC.into()),
    ];
    for ((face, family), name) in faces
        .into_iter()
        .zip(families)
        .zip(["text", STRONG, ITALIC])
    {
        let mut order = text.clone();
        if let Some(data) = face {
            fonts.font_data.insert(name.into(), data);
            order.insert(0, name.into());
        }
        fonts.families.insert(family, order);
    }
    if let Some(data) = CODE.iter().find_map(|path| read(path)) {
        fonts.font_data.insert("code".into(), data);
        if let Some(order) = fonts.families.get_mut(&FontFamily::Monospace) {
            order.insert(0, "code".into());
        }
    }
    if let Some(data) = SYMBOLS.iter().find_map(|path| read(path)) {
        fonts.font_data.insert("symbols".into(), data);
        for order in fonts.families.values_mut() {
            order.push("symbols".into());
        }
    }
    ctx.set_fonts(fonts);
}
