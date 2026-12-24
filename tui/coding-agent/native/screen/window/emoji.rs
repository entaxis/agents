//! Color emoji. egui draws outlines only, so each emoji keeps an empty place
//! in the text, and its picture from the system's emoji font goes there.
use eframe::egui::{
    Color32, ColorImage, FontId, Galley, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};
use ttf_parser::{
    Face, GlyphId, RasterImageFormat, gsub::SubstitutionSubtable, opentype_layout::Coverage,
};
use unicode_width::UnicodeWidthChar;

const FILES: [&str; 4] = [
    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
];

/// The font stays open as long as the program, like the text fonts.
static FONT: LazyLock<Option<Face<'static>>> = LazyLock::new(|| {
    let data = FILES.iter().find_map(|path| std::fs::read(path).ok())?;
    Face::parse(Vec::leak(data), 0).ok()
});

/// The first of 65536 private characters. Each one stands for a glyph of the
/// emoji font. No text font has a shape for them.
const PLACE: u32 = 0xf0000;
/// Takes no room. It keeps one character for each character of the source,
/// so that a cursor position means the same in both.
const EMPTY: char = '\u{200b}';
/// Room for one emoji, in units of the text size.
const ADVANCE: f32 = 1.24;
/// The longest joined emoji has ten characters.
const LONGEST: usize = 16;

pub(super) fn is_place(c: char) -> bool {
    (PLACE..=PLACE + 0xffff).contains(&(c as u32))
}

/// Characters that only select or join emoji. Alone they would show as boxes.
pub(super) fn is_joint(c: char) -> bool {
    matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{200d}' | '\u{20e3}' | '\u{e0020}'..='\u{e007f}')
}

/// All GSUB ligatures that start with one glyph, sorted longest first.
type LigatureMap = HashMap<GlyphId, Vec<(Vec<GlyphId>, GlyphId)>>;
static LIGATURES: LazyLock<LigatureMap> = LazyLock::new(|| {
    let mut index: HashMap<GlyphId, Vec<(Vec<GlyphId>, GlyphId)>> = HashMap::new();
    let Some(face) = FONT.as_ref() else {
        return index;
    };
    for lookup in face
        .tables()
        .gsub
        .into_iter()
        .flat_map(|table| table.lookups)
    {
        for subtable in lookup.subtables.into_iter::<SubstitutionSubtable>() {
            let SubstitutionSubtable::Ligature(ligature_table) = subtable else {
                continue;
            };
            let mut covered: Vec<(GlyphId, u16)> = Vec::new();
            match ligature_table.coverage {
                Coverage::Format1 { glyphs } => {
                    covered.extend(
                        glyphs
                            .into_iter()
                            .enumerate()
                            .map(|(at, glyph)| (glyph, at as u16)),
                    );
                }
                Coverage::Format2 { records } => {
                    for record in records {
                        for glyph in record.start.0..=record.end.0 {
                            let Some(at) = record.value.checked_add(glyph - record.start.0) else {
                                break;
                            };
                            covered.push((GlyphId(glyph), at));
                        }
                    }
                }
            }
            for (first, set_index) in covered {
                let Some(set) = ligature_table.ligature_sets.get(set_index) else {
                    continue;
                };
                for ligature in set {
                    let components: Vec<GlyphId> = ligature.components.into_iter().collect();
                    index
                        .entry(first)
                        .or_default()
                        .push((components, ligature.glyph));
                }
            }
        }
    }
    for list in index.values_mut() {
        list.sort_by_key(|(components, _)| std::cmp::Reverse(components.len()));
    }
    index
});

/// The glyph for the emoji at the start of `text`, and its length.
fn glyph(face: &Face<'_>, text: &[char]) -> Option<(GlyphId, usize)> {
    let first = *text.first()?;
    let id = face.glyph_index(first)?;
    // The font joins its glyphs without the variation selector.
    let rest: Vec<(usize, GlyphId)> = text
        .iter()
        .enumerate()
        .take(LONGEST)
        .skip(1)
        .filter(|(_, c)| **c != '\u{fe0f}')
        .map_while(|(at, c)| Some((at, face.glyph_index(*c)?)))
        .collect();
    let selected = |len: usize| len + usize::from(text.get(len) == Some(&'\u{fe0f}'));
    let joined = LIGATURES.get(&id).and_then(|ligatures| {
        ligatures.iter().find(|(components, _)| {
            !components.is_empty()
                && components.len() <= rest.len()
                && components
                    .iter()
                    .copied()
                    .eq(rest[..components.len()].iter().map(|r| r.1))
        })
    });
    if let Some((components, joined)) = joined {
        let last = rest[components.len() - 1].0;
        return Some((*joined, selected(last + 1)));
    }
    // Digits, arrows and signs are text until a selector asks for the emoji.
    let picture = match text.get(1) {
        Some('\u{fe0f}') => true,
        Some('\u{fe0e}') => false,
        _ => first.width() == Some(2) && !('\u{3000}'..='\u{33ff}').contains(&first),
    };
    picture.then(|| (id, selected(1)))
}

/// Split text into plain runs and places for emoji. The number of characters
/// stays the same.
fn split(text: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let face = FONT.as_ref();
    let candidate = |c: char| c >= '\u{203c}' || matches!(c, '©' | '®' | '#' | '*' | '0'..='9');
    if face.is_none() || !text.chars().any(|c| c >= '\u{203c}') {
        return vec![(false, text.into())];
    }
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let found = face
            .filter(|_| candidate(chars[at]))
            .and_then(|face| glyph(face, &chars[at..]))
            .and_then(|(id, len)| Some((char::from_u32(PLACE + u32::from(id.0))?, len)));
        let (place, len) = found.unwrap_or((chars[at], 1));
        match out.last_mut() {
            Some((kind, run)) if *kind == found.is_some() => run.push(place),
            _ => out.push((found.is_some(), place.into())),
        }
        if let Some((_, run)) = out.last_mut() {
            run.extend(std::iter::repeat_n(EMPTY, len - 1));
        }
        at += len;
    }
    out
}

/// Add text to a layout, with an empty place for each emoji.
pub(super) fn append(p: &Painter, job: &mut LayoutJob, text: &str, space: f32, format: TextFormat) {
    let mut space = space;
    for (emoji, run) in split(text) {
        if emoji {
            let size = format.font_id.size;
            // No font has these characters. The substitute decides the width.
            let (width, line) = p.fonts(|fonts| {
                let width = fonts.glyph_width(&FontId::proportional(20.), '\u{f0000}') / 20.;
                (width.max(0.2), fonts.row_height(&format.font_id))
            });
            let place = TextFormat {
                font_id: FontId::proportional(size * ADVANCE / width),
                color: Color32::TRANSPARENT,
                line_height: Some(format.line_height.unwrap_or(line)),
                ..Default::default()
            };
            job.append(&run, space, place);
        } else {
            job.append(&super::paint::clean(&run), space, format.clone());
        }
        space = 0.;
    }
}

/// One text in one font.
pub(super) fn simple(p: &Painter, text: &str, font: FontId, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    append(p, &mut job, text, 0., TextFormat::simple(font, color));
    job
}

/// Paint a text, and the emoji in their places.
pub(super) fn paint(p: &Painter, at: Pos2, galley: Arc<Galley>, color: Color32) {
    p.galley(at, galley.clone(), color);
    for row in &galley.rows {
        let places = row.glyphs.iter().filter(|glyph| is_place(glyph.chr));
        for place in places {
            let size = place.advance_width / ADVANCE;
            // Stand on the baseline of the text beside it.
            let beside = row
                .glyphs
                .iter()
                .find(|glyph| glyph.advance_width > 0. && !is_place(glyph.chr));
            let base = beside.map_or(row.rect.top() + size * 0.98, |glyph| glyph.pos.y);
            let center = at + vec2(place.pos.x + place.advance_width / 2., base - size * 0.35);
            let space = Rect::from_center_size(center, vec2(size, size) * 1.3);
            if !p.clip_rect().intersects(space) {
                continue;
            }
            let scale = p.ctx().pixels_per_point();
            let width = (size * 1.14 * scale).round().clamp(1., 256.) as u32;
            let id = place.chr as u32 - PLACE;
            if let Some(texture) = picture(p, GlyphId(id as u16), width) {
                // Whole pixels keep the picture sharp.
                let area = texture.size_vec2() / scale;
                let corner = ((center - area / 2.).to_vec2() * scale).round() / scale;
                let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
                let area = Rect::from_min_size(corner.to_pos2(), area);
                p.image(texture.id(), area, whole, Color32::WHITE);
            }
        }
    }
}

type Pictures = Arc<Mutex<HashMap<(u16, u32), Option<TextureHandle>>>>;

/// The picture of a glyph in the size that the screen needs.
fn picture(p: &Painter, id: GlyphId, width: u32) -> Option<TextureHandle> {
    let (ctx, store) = (p.ctx(), Id::new("emoji"));
    let key = (id.0, width);
    let known: Pictures = ctx.data(|data| data.get_temp(store)).unwrap_or_default();
    if let Some(entry) = known.lock().unwrap().get(&key) {
        return entry.clone();
    }
    let texture = pixels(id, width).map(|image| {
        ctx.load_texture(
            format!("emoji-{}-{width}", id.0),
            image,
            TextureOptions::LINEAR,
        )
    });
    known.lock().unwrap().insert(key, texture.clone());
    ctx.data_mut(|data| data.insert_temp::<Pictures>(store, known));
    texture
}

fn pixels(id: GlyphId, width: u32) -> Option<ColorImage> {
    let source = FONT.as_ref()?.glyph_raster_image(id, u16::MAX)?;
    if source.format != RasterImageFormat::PNG {
        return None;
    }
    let format = image::ImageFormat::Png;
    let image = image::load_from_memory_with_format(source.data, format).ok()?;
    let mut image = image.into_rgba8();
    // Scale colors by their opacity first, or the edges turn dark.
    for pixel in image.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let scaled = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
        pixel.0 = [scaled(r), scaled(g), scaled(b), a];
    }
    let height = (width * image.height())
        .div_ceil(image.width().max(1))
        .max(1);
    let filter = image::imageops::FilterType::Triangle;
    let image = image::imageops::resize(&image, width, height, filter);
    Some(ColorImage::from_rgba_premultiplied(
        [width as usize, height as usize],
        &image,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joined_emoji_become_one_picture_and_text_stays_text() {
        if FONT.is_none() {
            eprintln!("skipped: this machine has no color emoji font");
            return;
        }
        for emoji in [
            "✅",
            "🚀",
            "⚠️",
            "❤️",
            "👍🏽",
            "👩‍💻",
            "🏳️‍🌈",
            "🇩🇪",
            "1️⃣",
            "❤️‍🔥",
            "👨‍👩‍👧‍👦",
        ] {
            let text = format!("a {emoji} b");
            let runs = split(&text);
            let places: String = runs.iter().filter(|r| r.0).map(|r| r.1.as_str()).collect();
            let count = places.chars().filter(|c| is_place(*c)).count();
            assert_eq!(count, 1, "{emoji}: {runs:?}");
            let kept: usize = runs.iter().map(|r| r.1.chars().count()).sum();
            assert_eq!(kept, text.chars().count(), "{emoji}");
            let id = places.chars().next().unwrap() as u32 - PLACE;
            assert!(pixels(GlyphId(id as u16), 24).is_some(), "{emoji}");
        }
        for text in ["2026 #1 *", "a → b ✓ ✔", "日本語 〰", "☎︎", "©"] {
            assert_eq!(split(text), [(false, text.to_owned())], "{text}");
        }
        assert_eq!(split("🚀🚀").len(), 1);
    }

    #[test]
    fn preindexed_ligatures_match_the_font() {
        let Some(face) = FONT.as_ref() else {
            eprintln!("skipped: this machine has no color emoji font");
            return;
        };
        for emoji in ["👩‍💻", "🏳️‍🌈", "🇩🇪", "1️⃣", "❤️‍🔥", "👨‍👩‍👧‍👦"]
        {
            let chars: Vec<char> = emoji.chars().collect();
            let (got, _) = glyph(face, &chars).unwrap_or_else(|| panic!("{emoji} did not join"));
            let first = face
                .glyph_index(chars[0])
                .unwrap_or_else(|| panic!("{emoji}: no glyph for first character"));
            let rest: Vec<GlyphId> = chars[1..]
                .iter()
                .filter(|c| **c != '\u{fe0f}')
                .map(|c| {
                    face.glyph_index(*c)
                        .unwrap_or_else(|| panic!("{emoji}: no glyph for a component"))
                })
                .collect();
            let expected = face
                .tables()
                .gsub
                .into_iter()
                .flat_map(|table| table.lookups)
                .flat_map(|lookup| lookup.subtables.into_iter::<SubstitutionSubtable>())
                .filter_map(|table| match table {
                    SubstitutionSubtable::Ligature(table) => {
                        table.ligature_sets.get(table.coverage.get(first)?)
                    }
                    _ => None,
                })
                .flatten()
                .filter(|joined| {
                    let count = usize::from(joined.components.len());
                    count > 0
                        && count <= rest.len()
                        && joined
                            .components
                            .into_iter()
                            .eq(rest[..count].iter().copied())
                })
                .max_by_key(|joined| joined.components.len())
                .unwrap_or_else(|| panic!("{emoji}: font has no joining ligature"));
            assert_eq!(got, expected.glyph, "{emoji}");

            let list = LIGATURES
                .get(&first)
                .unwrap_or_else(|| panic!("{emoji}: first glyph is not pre-indexed"));
            let lengths: Vec<usize> = list
                .iter()
                .map(|(components, _)| components.len())
                .collect();
            let mut sorted = lengths.clone();
            sorted.sort();
            sorted.reverse();
            assert_eq!(lengths, sorted, "{emoji}: ligatures are not longest first");
            let components: Vec<GlyphId> = expected.components.into_iter().collect();
            assert!(
                list.contains(&(components, got)),
                "{emoji}: pre-index is missing the join"
            );
        }
    }
}
