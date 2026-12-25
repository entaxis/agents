//! Pixel layout of the live page. No terminal buffers, cell widths or escape codes.
mod chat;
mod document;
mod sessions;
mod settings;
mod sound;
mod transcript;

pub(super) use document::Section;

use super::super::super::{
    activity::{DENIED, Kind, Step, duration},
    describe, dollars, drive, price,
};
use super::super::{
    Activity, Button, Call, Ink, Landmark, Layout, LivePage, Message, Opens, PageFocus,
    ScreenAction, Theme, View, anchor, chart, excerpt, highlight, layout, markdown, options,
    overview, printable, scroll::LATEST,
};
use super::effects::{self, Light, Shapes};
use super::{Canvas, Occurrence, emoji, fonts};
use agents_runtime::native::repl::Need;
use crossterm::event::{Event, KeyCode};
use eframe::egui::{
    self, Align2, Color32 as Color, CornerRadius, CursorIcon, FontFamily, FontId, Galley, Id,
    Painter, Pos2, Rect, Response, Sense, Shadow, Shape, Stroke, StrokeKind, Ui, Vec2, lerp, pos2,
    text::{CCursor, LayoutJob, TextFormat},
    vec2,
};
use std::{io, sync::Arc, time::Duration};

/// A page below this width has a low header, with the route below its line.
const NARROW: f32 = 740.;
const LOW: f32 = 54.;

fn rgb(n: u32) -> Color {
    Color::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

#[derive(Clone, Copy)]
struct Palette {
    base: Color,
    panel: Color,
    edge: Color,
    text: Color,
    muted: Color,
    accent: Color,
    blue: Color,
    warning: Color,
    error: Color,
    keyword: Color,
    literal: Color,
    shade: Color,
}

impl Palette {
    fn new(theme: Theme) -> Self {
        let [
            base,
            panel,
            edge,
            text,
            muted,
            accent,
            blue,
            warning,
            error,
            keyword,
            literal,
        ] = match theme {
            Theme::Terminal => [
                0x0d1119, 0x151c28, 0x29354a, 0xe9eff8, 0x97a8c0, 0x64e4c8, 0x90b9ff, 0xf6c978,
                0xff9189, 0xd4a5ff, 0xafe098,
            ],
            Theme::Dark => [
                0x080a10, 0x13151e, 0x292d3b, 0xf2f1ff, 0x9ca6c2, 0x9bafff, 0x78d5ed, 0xf0cd88,
                0xff8eab, 0xcf9ffc, 0x94dcca,
            ],
            Theme::Light => [
                0xf3f6f9, 0xffffff, 0xd2dce6, 0x192638, 0x52667c, 0x007864, 0x1d579c, 0x8c5300,
                0xb82f49, 0x7233a0, 0x35702a,
            ],
            Theme::Warm => [
                0x1b1716, 0x27211f, 0x433832, 0xf6ece0, 0xc3aa98, 0xffb875, 0xe2be94, 0xffd798,
                0xff8e82, 0xe0a1c9, 0xc8d984,
            ],
            Theme::Mono => [
                0x121212, 0x1d1d1d, 0x383838, 0xf4f4f4, 0xb1b1b1, 0xf9f9f9, 0xcfcfcf, 0xeeeeee,
                0xffffff, 0xdedede, 0xc8c8c8,
            ],
        }
        .map(rgb);
        Self {
            base,
            panel,
            edge,
            text,
            muted,
            accent,
            blue,
            warning,
            error,
            keyword,
            literal,
            shade: Color::from_black_alpha(if theme == Theme::Light { 26 } else { 92 }),
        }
    }

    fn ink(self, tone: Ink) -> Color {
        match tone {
            Ink::Body | Ink::Strong | Ink::Emphasis => self.text,
            Ink::Quiet | Ink::Ghost | Ink::Struck => self.muted,
            Ink::Accent | Ink::Selected => self.accent,
            Ink::Muted | Ink::Link => self.blue,
            Ink::Warning | Ink::Number => self.warning,
            Ink::Error => self.error,
            Ink::Keyword => self.keyword,
            Ink::Literal => self.literal,
        }
    }
}

fn mix(from: Color, to: Color, t: f32) -> Color {
    from.lerp_to_gamma(to, t.clamp(0., 1.))
}

fn area(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w.max(1.), h.max(1.)))
}

pub(super) fn clean(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' => c,
            c if emoji::is_joint(c) => '\u{200b}',
            c if emoji::is_place(c) => '�',
            c => printable(c),
        })
        .collect()
}

fn write(p: &Painter, at: Pos2, align: Align2, text: &str, font: FontId, color: Color) -> Rect {
    let galley = p.layout_job(emoji::simple(p, text, font, color));
    let rect = align.anchor_size(at, galley.size());
    emoji::paint(p, rect.min, galley, color);
    rect
}

fn label(p: &Painter, at: Pos2, align: Align2, text: &str, size: f32, color: Color) {
    write(p, at, align, text, FontId::proportional(size), color);
}

/// The top of the sign of remote control: above a wide header, and below the
/// line of a narrow one, where it would touch the logo.
pub(super) fn sign_top(bounds: Rect) -> f32 {
    let narrow = bounds.width() < NARROW;
    bounds.top() + if narrow { LOW } else { 0. }
}

fn fit(p: &Painter, rect: Rect, text: &str, font: FontId, color: Color) -> f32 {
    let mut job = emoji::simple(p, text, font, color);
    job.break_on_newline = false;
    job.wrap.max_width = rect.width().max(1.);
    job.wrap.max_rows = 1;
    let galley = p.layout_job(job);
    let width = galley.size().x;
    let at = rect.left_center() - vec2(0., galley.size().y / 2.);
    emoji::paint(p, at, galley, color);
    width
}

fn shell(p: &Painter, rect: Rect, radius: u8, bg: Color, edge: Color) {
    p.rect(
        rect,
        radius,
        bg,
        Stroke::new(1_f32, edge),
        StrokeKind::Inside,
    );
}

fn glow(p: &Painter, at: Pos2, radius: f32, tint: Color) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(at, tint);
    // Two rings approximate a round falloff without a visible rim.
    for ring in [0.45, 1.] {
        let color = if ring < 1. {
            tint.gamma_multiply(0.36)
        } else {
            Color::TRANSPARENT
        };
        for i in 0..48 {
            let angle = std::f32::consts::TAU * i as f32 / 48.;
            mesh.colored_vertex(at + Vec2::angled(angle) * radius * ring, color);
        }
    }
    for i in 0..48 {
        let next = (i + 1) % 48;
        mesh.add_triangle(0, 1 + i, 1 + next);
        mesh.add_triangle(1 + i, 49 + i, 49 + next);
        mesh.add_triangle(1 + i, 49 + next, 1 + next);
    }
    p.add(Shape::mesh(mesh));
}

fn mark(p: &Painter, at: Pos2, size: f32, tint: Color, pulse: f32) {
    glow(p, at, size * 2.6, tint.gamma_multiply(0.14 + pulse * 0.08));
    for side in [-1., 1.] {
        let points = [(0.56, -0.86), (0.96, -0.86), (0.96, 0.86), (0.56, 0.86)]
            .map(|(x, y)| at + vec2(side * x, y) * size);
        p.add(Shape::line(points.to_vec(), Stroke::new(size * 0.15, tint)));
    }
    p.circle_filled(at, size * (0.25 + 0.06 * pulse), tint);
}

/// The font's box around a glyph. A row can be higher than its font, and
/// then the text stands at the top of the row.
pub(super) fn cell(glyph: &egui::epaint::text::Glyph) -> Rect {
    let top = glyph.pos.y - glyph.font_ascent;
    Rect::from_min_max(
        pos2(glyph.pos.x, top),
        pos2(glyph.max_x(), top + glyph.font_height),
    )
}

/// The boxes of the glyphs in each layout section that `wanted` names, one
/// per row, relative to the text.
fn runs(galley: &Galley, wanted: impl Fn(u32) -> bool) -> Vec<(u32, Rect)> {
    let mut out: Vec<(u32, Rect)> = Vec::new();
    for row in &galley.rows {
        let mut last = None;
        // The space at which a row wraps is not part of the run.
        let end = row.glyphs.iter().rposition(|g| !g.chr.is_whitespace());
        for glyph in &row.glyphs[..end.map_or(0, |end| end + 1)] {
            let section = glyph.section_index;
            if wanted(section) {
                let part = cell(glyph);
                match out.last_mut() {
                    Some((_, run)) if last == Some(section) => *run = run.union(part),
                    _ => out.push((section, part)),
                }
            }
            last = Some(section);
        }
    }
    out
}

/// Case-insensitive matches in byte ranges of `text`. ASCII folding keeps the
/// byte lengths of both strings, so the ranges stay valid for the source.
pub(super) fn find_matches(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    if text.is_empty() || query.is_empty() {
        return Vec::new();
    }
    let hay = text.to_ascii_lowercase();
    let needle = query.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = hay.get(from..).and_then(|rest| rest.find(&needle)) {
        let start = from + at;
        out.push(start..start + needle.len());
        from = start + needle.len().max(1);
    }
    out
}

/// The cells of the glyphs covered by a byte range of a galley's source text.
fn glyph_rects(galley: &Galley, range: std::ops::Range<usize>) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    let mut chars = galley.text().char_indices();
    for row in &galley.rows {
        for glyph in &row.glyphs {
            let Some((index, _)) = chars.next() else {
                return out;
            };
            if index >= range.start && index < range.end {
                let part = cell(glyph);
                match out.last_mut() {
                    Some(last) if (last.right() - part.left()).abs() < 0.5 => {
                        *last = last.union(part);
                    }
                    _ => out.push(part),
                }
            }
        }
        // The implicit newline between rows is in the text, but has no glyph.
        if row.ends_with_newline {
            chars.next();
        }
    }
    out
}

/// The cells of a character range of a galley, for draft-selection painting.
fn char_rects(galley: &Galley, start: usize, end: usize) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    let mut index = 0usize;
    for row in &galley.rows {
        for glyph in &row.glyphs {
            if index >= start && index < end {
                let part = cell(glyph);
                match out.last_mut() {
                    Some(last) if (last.right() - part.left()).abs() < 0.5 => {
                        *last = last.union(part);
                    }
                    _ => out.push(part),
                }
            }
            index += 1;
        }
        if row.ends_with_newline {
            index += 1;
        }
    }
    out
}

struct Page<'a> {
    ui: &'a Ui,
    p: Painter,
    colors: Palette,
    canvas: &'a mut Canvas,
    view: &'a View<'a>,
    layout: Layout,
    theme: Theme,
    pulse: f32,
    strong: FontFamily,
    italic: FontFamily,
}

pub(super) fn draw(
    ui: &Ui,
    canvas: &mut Canvas,
    view: &View<'_>,
    theme: Theme,
    scroll: &mut usize,
    prior: usize,
) -> io::Result<()> {
    let rect = ui.max_rect();
    let colors = Palette::new(theme);
    let p = ui.painter().clone();
    p.rect_filled(rect, 0, colors.base);
    let (em, line, families) = ui.fonts(|fonts| {
        let font = FontId::proportional(17.);
        (
            fonts.glyph_width(&font, 'n'),
            fonts.row_height(&font) + 6.,
            fonts.families(),
        )
    });
    let cols = (rect.width() / em) as usize;
    let rows = (rect.height() / line) as usize;
    let Some(layout) = layout(view, cols, rows)? else {
        return Ok(());
    };
    // A face that is not installed keeps the regular one.
    let face = |name: &str| {
        let family = FontFamily::Name(name.into());
        if families.contains(&family) {
            family
        } else {
            FontFamily::Proportional
        }
    };
    let running = view.busy
        || view
            .sessions
            .is_some_and(|all| all.iter().any(|s| s.activity.running()));
    canvas.begin(ui.ctx(), view.busy, running);
    let pulse = if canvas.still {
        0.5
    } else {
        (canvas.now * 2.6).sin() as f32 * 0.5 + 0.5
    };
    let mut page = Page {
        ui,
        p,
        colors,
        strong: face(fonts::STRONG),
        italic: face(fonts::ITALIC),
        canvas,
        view,
        layout,
        theme,
        pulse,
    };
    page.draw(rect, scroll, prior);
    page.canvas.end();
    Ok(())
}

impl Page<'_> {
    fn strong(&self, size: f32) -> FontId {
        FontId::new(size, self.strong.clone())
    }

    /// Distance from the top of a line to the baseline.
    fn ascent(&self, font: FontId) -> f32 {
        let galley = self.p.layout_no_wrap("x".into(), font, Color::PLACEHOLDER);
        let glyph = galley.rows.first().and_then(|row| row.glyphs.first());
        glyph.map_or(0., |glyph| glyph.pos.y)
    }

    /// Ease a state from 0 to 1. Without motion it changes at once.
    fn ease(&self, id: impl std::hash::Hash, on: bool) -> f32 {
        if self.canvas.still {
            return f32::from(u8::from(on));
        }
        self.ui.ctx().animate_bool_with_time_and_easing(
            Id::new(id),
            on,
            0.14,
            egui::emath::easing::cubic_out,
        )
    }

    fn glide(&self, id: impl std::hash::Hash, value: f32, seconds: f32) -> f32 {
        let seconds = if self.canvas.still { 0. } else { seconds };
        self.ui
            .ctx()
            .animate_value_with_time(Id::new(id), value, seconds)
    }

    /// Progress of a part that came onto the page, from 0 to 1.
    fn appear(&mut self, id: impl std::hash::Hash, delay: f32) -> f32 {
        let age = self.canvas.age(Id::new(id)) - delay;
        if self.canvas.still || age >= 0.22 {
            return 1.;
        }
        self.ui.ctx().request_repaint();
        egui::emath::easing::cubic_out((age / 0.22).clamp(0., 1.))
    }

    fn hit(&self, id: impl std::hash::Hash, rect: Rect) -> Response {
        // The Repl owns keyboard focus, including Enter and Tab. Request
        // pointer clicks only, even after the user has clicked this control.
        self.ui
            .interact(rect, Id::new(id), Sense::CLICK)
            .on_hover_cursor(CursorIcon::PointingHand)
    }

    fn shadow(&self, p: &Painter, rect: Rect, radius: u8, lift: f32) {
        let shadow = Shadow {
            offset: [0, (3. + 5. * lift) as i8],
            blur: (14. + 14. * lift) as u8,
            spread: 0,
            color: self.colors.shade.gamma_multiply(0.55 + 0.45 * lift),
        };
        p.add(shadow.as_shape(rect, CornerRadius::same(radius)));
    }

    /// Light that runs along the outline of a shape. Slots are per frame.
    fn beam(
        &mut self,
        p: &Painter,
        rect: Rect,
        radius: f32,
        tint: Color,
        energy: f32,
        opacity: f32,
    ) {
        let slot = self.canvas.slot;
        if !self.canvas.lights || self.canvas.dim || slot >= effects::SLOTS {
            return;
        }
        self.canvas.slot += 1;
        let light = Light {
            area: rect,
            time: self.canvas.clock(),
            energy,
            pointer: None,
            base: self.colors.base,
            first: tint,
            second: self.colors.blue,
        };
        p.add(effects::shape(
            slot,
            p.clip_rect().intersect(self.ui.max_rect()),
            light,
            Shapes::Beam {
                radius,
                opacity: opacity * p.opacity(),
            },
        ));
    }

    fn backdrop(&mut self, bounds: Rect, focus: Option<(Pos2, f32)>) {
        if !self.canvas.lights || self.canvas.dim {
            return;
        }
        let energy = self.ui.ctx().animate_bool_with_time(
            Id::new("energy"),
            self.canvas.running,
            if self.canvas.still { 0. } else { 1.2 },
        );
        let light = Light {
            area: bounds,
            time: self.canvas.clock(),
            energy,
            pointer: self.ui.input(|i| i.pointer.hover_pos()),
            base: self.colors.base,
            first: self.colors.accent,
            second: self.colors.blue,
        };
        let ripple = self.canvas.ripple();
        if ripple < 1.4 {
            self.ui.ctx().request_repaint();
        }
        self.p.add(effects::shape(
            0,
            bounds,
            light,
            Shapes::Backdrop { focus, ripple },
        ));
    }

    /// What the pointer does to a button: its answer, how far it is lit and
    /// where it stands, a little smaller while the pointer holds it.
    fn press(&self, rect: Rect, item: &Button) -> (Response, f32, Rect) {
        let response = self.hit(("button", &item.label), rect);
        self.canvas.part(&item.label, rect);
        let hover = self.ease(("button-hover", &item.label), response.hovered());
        let down = response.is_pointer_button_down_on();
        let rect = if down { rect.shrink(1.) } else { rect };
        (response, hover, rect)
    }

    /// A button beside an action that waits for the user. All of them look
    /// the same, since `Enter` presses none, and each one names its key.
    fn choice(&self, rect: Rect, item: &Button) -> bool {
        let c = self.colors;
        let (response, hover, rect) = self.press(rect, item);
        shell(
            &self.p,
            rect,
            10,
            c.text.gamma_multiply(0.04 + 0.06 * hover),
            mix(c.edge, c.muted, 0.3 + 0.7 * hover),
        );
        for (text, y, size, tint) in [
            (&item.label, -7., 14.5, c.text),
            (&item.shortcut, 9.5, 12., c.muted),
        ] {
            let at = rect.center() + vec2(0., y);
            label(&self.p, at, Align2::CENTER_CENTER, text, size, tint);
        }
        response.clicked()
    }

    fn button(&self, rect: Rect, item: &Button) -> bool {
        let c = self.colors;
        let primary = self.layout.lead.as_ref() == Some(&item.label);
        let (response, hover, rect) = self.press(rect, item);
        let tint = if item.action == ScreenAction::Cancel {
            c.warning
        } else {
            c.accent
        };
        let active = item.action == ScreenAction::Stats && self.view.details;
        let lit = hover.max(f32::from(u8::from(active)));
        if primary {
            if hover > 0. {
                self.p.add(
                    Shadow {
                        offset: [0, 2],
                        blur: 18,
                        spread: 0,
                        color: tint.gamma_multiply(0.38 * hover),
                    }
                    .as_shape(rect, CornerRadius::same(11)),
                );
            }
            self.p
                .rect_filled(rect, 11, mix(tint.gamma_multiply(0.9), tint, hover));
        } else if lit > 0. {
            shell(
                &self.p,
                rect,
                10,
                tint.gamma_multiply(0.10 * lit),
                tint.gamma_multiply(0.30 * lit),
            );
        }
        let color = if primary {
            c.base
        } else {
            mix(c.text, tint, lit)
        };
        write(
            &self.p,
            rect.center(),
            Align2::CENTER_CENTER,
            &item.label,
            if primary {
                self.strong(15.5)
            } else {
                FontId::proportional(15.5)
            },
            color,
        );
        let clicked = response.clicked();
        response.on_hover_text(&item.shortcut);
        clicked
    }

    /// The shared hint line with each key on a small cap. Hints without room
    /// are left out from the right.
    fn hints(&self, rect: Rect) {
        let c = self.colors;
        let hints: Vec<_> = self.layout.hints.iter().chain(&self.layout.more).collect();
        let mut count = hints.len();
        let galley = loop {
            let galley = self.p.layout_job(self.keys(&hints[..count]));
            if count <= 1 || galley.size().x <= rect.width() {
                break galley;
            }
            count -= 1;
        };
        let at = rect.left_center() - vec2(0., galley.size().y / 2.);
        for (_, key) in runs(&galley, |section| section % 3 == 1) {
            let cap = key.translate(at.to_vec2()).expand2(vec2(6., 1.));
            shell(&self.p, cap, 5, c.panel, mix(c.edge, c.muted, 0.18));
        }
        self.p.galley(at, galley, c.muted);
    }

    fn keys(&self, hints: &[&String]) -> LayoutJob {
        let c = self.colors;
        let mut job = LayoutJob::default();
        for (n, part) in hints.iter().enumerate() {
            let (key, rest) = part.split_once(' ').unwrap_or((part.as_str(), ""));
            if n > 0 {
                job.append(
                    "   ",
                    0.,
                    TextFormat::simple(FontId::proportional(13.5), c.muted),
                );
            } else {
                job.append("", 0., TextFormat::default());
            }
            job.append(
                &clean(key),
                6.,
                TextFormat::simple(FontId::proportional(13.), mix(c.muted, c.text, 0.6)),
            );
            job.append(
                &clean(&format!(" {rest}")),
                9.,
                TextFormat::simple(FontId::proportional(13.5), c.muted),
            );
        }
        job
    }

    fn draw(&mut self, bounds: Rect, scroll: &mut usize, prior: usize) {
        let c = self.colors;
        let narrow = bounds.width() < NARROW;
        let margin = if narrow { 16. } else { 34. };
        let height = if narrow { LOW } else { 64. };
        let side = if self.layout.sidebar > 0 { 306. } else { 0. };
        let width = (bounds.width() - 2. * margin).min(980. + side);
        let x = bounds.center().x - width / 2.;
        let header = area(x, bounds.top(), width, height);
        // The overview and the settings are no page of one chat.
        let board = self.layout.page != LivePage::Chat;
        if self.view.settings.is_none() {
            self.canvas.settings = None;
        }
        let info = if narrow {
            let sign = drive::sign().map_or(0., |_| 14.);
            area(x, header.bottom() + 6. + sign, width, 24.)
        } else {
            Rect::NOTHING
        };
        let top = if narrow {
            info.bottom() + 10.
        } else {
            header.bottom() + 16.
        };
        let page = area(x, top, width, bounds.bottom() - top - 14.);
        let welcome = !board
            && self.view.messages.is_empty()
            && self.view.menu.is_empty()
            && self.view.draft.is_empty();
        let focus = welcome.then(|| {
            let room = page.width() - side;
            let mid = pos2(page.left() + room / 2., page.top() + page.height() * 0.33);
            (mid, 250.)
        });
        self.backdrop(bounds, focus);

        let bar = Rect::from_x_y_ranges(bounds.x_range(), bounds.top()..=header.bottom());
        self.p.rect_filled(bar, 0, c.base.gamma_multiply(0.45));
        self.p.hline(
            bounds.x_range(),
            header.bottom(),
            Stroke::new(1_f32, c.edge.gamma_multiply(0.8)),
        );
        let by = header.center().y;
        mark(&self.p, pos2(x + 13., by), 11., c.accent, self.pulse);
        let name = write(
            &self.p,
            pos2(x + 38., by),
            Align2::LEFT_CENTER,
            &self.layout.title,
            self.strong(20.),
            c.text,
        );
        let mut edge = header.right();
        for action in self.layout.toolbar.iter().rev() {
            let w = if narrow { 76. } else { 92. };
            let rect = area(edge - w, by - 17., w, 34.);
            if self.button(rect, action) {
                self.canvas.action(action.action);
            }
            edge -= w + 4.;
        }
        let mut info = if narrow {
            info
        } else {
            area(name.right() + 22., by - 15., edge - name.right() - 34., 30.)
        };
        if let Some(item) = &self.layout.attention {
            let (width, clicked) = self.attention(info.right_center(), info.height(), item);
            info.max.x -= width + 14.;
            if clicked {
                self.canvas.action(item.action);
            }
        }
        self.route(info, board);

        let mut body = page;
        if side > 0. {
            let panel = area(body.right() - side + 20., top, side - 20., body.height());
            self.activity(panel);
            body.max.x -= side;
        } else if self.layout.stats > 0 {
            self.compact_activity(&mut body);
        }
        let foot = area(body.left(), body.bottom() - 20., body.width(), 20.);
        let notice = match self.view.settings {
            // The question stands above the list, and its keys stand here.
            Some(page) if page.asks => "",
            Some(_) => self.view.status,
            None => &self.view.background,
        };
        if board && !notice.is_empty() {
            fit(&self.p, foot, notice, FontId::proportional(13.5), c.muted);
        } else {
            self.hints(foot);
        }
        body.max.y -= 32.;
        if let Some(settings) = self.view.settings {
            self.settings(body, settings);
        } else if board {
            self.sessions(body);
        } else {
            let back = self.composer(&mut body, *scroll > 0);
            self.sound(&mut body);
            if self.layout.focus != PageFocus::Palette && !self.view.menu.is_empty() {
                self.menu(&mut body);
            }
            if self.view.messages.is_empty() {
                self.canvas.overflow = 0;
                *scroll = 0;
                if let Some((mid, _)) = focus {
                    self.welcome(body, mid);
                }
            } else {
                let taken = back.map_or(0, |(_, taken)| taken);
                self.transcript(body, scroll, prior, taken);
                if let Some((back, _)) = back.filter(|_| *scroll > 0) {
                    self.latest(back, scroll);
                }
            }
            self.search_bar(body);
        }
        let open = self.layout.focus == PageFocus::Palette;
        let shown = self.ease("palette", open);
        if open {
            self.palette(bounds, width, shown);
        }
    }

    /// How many chats need the user, at the right end of the header. Returns
    /// its width and a click.
    fn attention(&self, end: Pos2, height: f32, item: &Button) -> (f32, bool) {
        let c = self.colors;
        let text = self
            .p
            .layout_no_wrap(clean(&item.label), self.strong(14.5), c.warning);
        let width = text.size().x + 40.;
        let rect = area(end.x - width, end.y - height / 2., width, height);
        let hit = self.hit("attention", rect);
        self.canvas.part(&item.label, rect);
        let lit = self.ease("attention-hover", hit.hovered());
        shell(
            &self.p,
            rect,
            15,
            c.warning.gamma_multiply(0.10 + 0.08 * lit),
            c.warning.gamma_multiply(0.35 + 0.35 * lit),
        );
        let dot = rect.left_center() + vec2(15., 0.);
        glow(&self.p, dot, 11., c.warning.gamma_multiply(0.4));
        self.p.circle_filled(dot, 3.5, c.warning);
        let at = pos2(rect.left() + 26., rect.center().y - text.size().y / 2.);
        self.p.galley(at, text, c.warning);
        let clicked = hit.clicked();
        hit.on_hover_text(&item.shortcut);
        (width, clicked)
    }

    /// The agent and model of this chat, or the counts of the overview. In a
    /// chat the pill is a clickable shortcut to the model menu.
    fn route(&mut self, info: Rect, board: bool) {
        let c = self.colors;
        let route = if let Some(sessions) = self.view.sessions {
            overview::counts(sessions)
        } else {
            format!("{}  ·  {}", self.view.agent, self.view.model)
        };
        let font = FontId::proportional(14.5);
        let text = self.p.layout_no_wrap(clean(&route), font.clone(), c.blue);
        let live = self.canvas.running;
        let lead = if live { 24. } else { 12. };
        let tag = area(
            info.left(),
            info.top(),
            (text.size().x + lead + 14.).min(info.width()),
            info.height(),
        );
        let hit = if board {
            None
        } else {
            Some(
                self.hit("route", tag)
                    .on_hover_cursor(CursorIcon::PointingHand),
            )
        };
        let hover = hit
            .as_ref()
            .map_or(0., |response| self.ease(('r', 'o'), response.hovered()));
        shell(
            &self.p,
            tag,
            15,
            c.blue.gamma_multiply(0.10 + 0.08 * hover),
            c.blue.gamma_multiply(0.20 + 0.30 * hover),
        );
        if live {
            let dot = pos2(tag.left() + 14., tag.center().y);
            glow(
                &self.p,
                dot,
                11.,
                c.warning.gamma_multiply(0.25 + 0.3 * self.pulse),
            );
            self.p.circle_filled(dot, 3., c.warning);
        }
        fit(
            &self.p,
            area(
                tag.left() + lead,
                tag.top(),
                tag.width() - lead - 8.,
                tag.height(),
            ),
            &route,
            font,
            c.blue,
        );
        if !board && info.right() - tag.right() > 120. {
            fit(
                &self.p,
                area(
                    tag.right() + 14.,
                    info.top(),
                    info.right() - tag.right() - 18.,
                    info.height(),
                ),
                &self.view.background,
                FontId::proportional(14.),
                c.muted,
            );
        }
        if let Some(hit) = hit {
            let clicked = hit.clicked();
            hit.on_hover_text("Open the model menu");
            if clicked {
                self.canvas.events.push_back(Event::Paste("/model ".into()));
            }
        }
    }

    fn palette(&mut self, bounds: Rect, width: f32, shown: f32) {
        let c = self.colors;
        self.p
            .rect_filled(bounds, 0, Color::from_black_alpha((125. * shown) as u8));
        let w = (width - 16.).min(422.);
        let mut dialog = Rect::from_center_size(
            bounds.center() + vec2(0., 10. * (1. - shown)),
            vec2(w, 84. + 39. * self.view.menu.len() as f32),
        );
        let p = self.p.clone();
        self.p.multiply_opacity(shown);
        self.shadow(&self.p, dialog, 18, 1.);
        shell(&self.p, dialog, 18, c.panel, c.edge);
        write(
            &self.p,
            dialog.left_top() + vec2(21., 24.),
            Align2::LEFT_CENTER,
            &self.layout.greeting,
            self.strong(18.),
            c.text,
        );
        let foot = area(
            dialog.left() + 17.,
            dialog.bottom() - 32.,
            dialog.width() - 34.,
            20.,
        );
        self.hints(foot);
        dialog = dialog.shrink2(vec2(10., 40.));
        self.menu(&mut dialog);
        self.p = p;
    }
}
