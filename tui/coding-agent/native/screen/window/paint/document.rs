//! A message as measured sections. Each section holds what to draw, relative
//! to its own top left corner, so that scrolling only moves an origin.
use super::super::super::super::permission;
use super::*;
use egui::text::LayoutSection;
use markdown::{Kind, Lead, Marker, Rich, columns, notice};
use pulldown_cmark::Alignment;

/// A character that takes no room or turns the text around. Whoever approves a
/// change has to see that it is there.
fn unseen(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{00ad}'
                | '\u{061c}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{e0000}'..='\u{e007f}'
        )
}

/// How a tool call ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::native::screen::window) enum End {
    Done,
    Failed,
    /// The user runs it.
    Handed,
    /// The user did not allow it.
    Denied,
    /// A tool or the app did not allow it.
    Refused,
}

#[derive(Clone)]
pub(in crate::native::screen::window) enum Piece {
    Text {
        at: Vec2,
        galley: Arc<Galley>,
        links: Vec<(u32, String)>,
        chips: Vec<u32>,
    },
    Fill {
        rect: Rect,
        radius: CornerRadius,
        fill: Color,
        edge: Color,
    },
    /// A picture from a file of the workspace. Without its pixels it is a
    /// labelled box of the same size.
    Picture {
        rect: Rect,
        texture: Option<egui::TextureHandle>,
        title: String,
        detail: String,
    },
    Task {
        at: Pos2,
        done: bool,
    },
    Copy {
        rect: Rect,
        text: String,
    },
    Mark(Pos2),
    /// A tool call: `None` while it has no result.
    State {
        at: Pos2,
        end: Option<End>,
        /// Length of the line to the call above.
        rail: f32,
    },
    /// The row of a tool call that opens its output.
    Toggle {
        rect: Rect,
        open: bool,
    },
    /// A proposal header control with `Diff` on the left and `Raw` on the
    /// right. `raw` says which half is selected.
    RawToggle {
        rect: Rect,
        raw: bool,
    },
}

#[derive(Clone, Default)]
pub(in crate::native::screen::window) struct Section {
    pub gap: f32,
    pub height: f32,
    pub pieces: Vec<Piece>,
}

const BODY: f32 = 17.;
const LINE: f32 = 26.;
const GUTTER: f32 = 36.;
/// Room for the chip around inline code, on each side of its text.
const CHIP: f32 = 4.;

fn plain(at: Vec2, galley: Arc<Galley>) -> Piece {
    Piece::Text {
        at,
        galley,
        links: Vec::new(),
        chips: Vec::new(),
    }
}

fn fill(rect: Rect, radius: u8, fill: Color, edge: Color) -> Piece {
    Piece::Fill {
        rect,
        radius: CornerRadius::same(radius),
        fill,
        edge,
    }
}

/// A chip that starts a wrapped row gets its room there too, so that its edge
/// stands where the text of the other rows starts.
pub(super) fn hang(galley: &mut Arc<Galley>, chips: &[u32]) {
    let scale = galley.pixels_per_point;
    let by = vec2((CHIP * scale).round() / scale, 0.);
    for n in 1..galley.rows.len() {
        let first = galley.rows[n].glyphs.first();
        if !first.is_some_and(|g| g.pos.x < 1. && chips.contains(&g.section_index)) {
            continue;
        }
        let galley = Arc::make_mut(galley);
        let row = &mut galley.rows[n];
        for glyph in &mut row.glyphs {
            glyph.pos += by;
        }
        for vertex in &mut row.visuals.mesh.vertices {
            vertex.pos += by;
        }
        row.visuals.mesh_bounds = row.visuals.mesh_bounds.translate(by);
        row.rect.max += by;
        galley.mesh_bounds = galley.mesh_bounds.union(row.visuals.mesh_bounds);
        galley.rect = galley.rect.union(row.rect);
    }
}

/// The button that copies a whole message, at the right of its top.
fn corner(width: f32, top: f32) -> Rect {
    area(width - 64., top, 58., 22.)
}

fn rows(top: u8, bottom: u8) -> CornerRadius {
    CornerRadius {
        nw: top,
        ne: top,
        sw: bottom,
        se: bottom,
    }
}

fn line_break(job: &mut LayoutJob, format: TextFormat) {
    let start = job.text.len();
    job.text.push('\n');
    job.sections.push(LayoutSection {
        leading_space: 0.,
        byte_range: start..start + 1,
        format,
    });
}

impl Page<'_> {
    fn rich(
        &self,
        rich: &Rich,
        size: f32,
        line: f32,
        strong: bool,
        tone: Color,
        width: f32,
    ) -> Piece {
        let c = self.colors;
        let mut job = LayoutJob::default();
        job.wrap.max_width = width.max(24.);
        job.first_row_min_height = line;
        let mut links = Vec::new();
        let mut chips = Vec::new();
        let mut code = false;
        // Code is smaller than the text around it. A lower line that sits at
        // the bottom of the row puts both on one baseline.
        let regular = FontId::proportional(size);
        let drop = self.ascent(regular) - self.ascent(FontId::monospace(size * 0.89));
        for span in rich {
            let section = job.sections.len() as u32;
            let mono = span.ink == Ink::Muted;
            let mut format = TextFormat {
                font_id: match span.ink {
                    Ink::Muted => FontId::monospace(size * 0.89),
                    Ink::Strong => self.strong(size),
                    Ink::Emphasis if !strong => FontId::new(size, self.italic.clone()),
                    _ if strong => self.strong(size),
                    _ => FontId::proportional(size),
                },
                color: match span.ink {
                    Ink::Muted => c.blue,
                    Ink::Struck => c.muted,
                    _ => tone,
                },
                line_height: Some(if mono { line - drop.max(0.) } else { line }),
                ..Default::default()
            };
            if span.ink == Ink::Struck {
                format.strikethrough = Stroke::new(1_f32, c.muted);
            }
            if span.link.is_some() {
                format.color = c.blue;
            }
            let space = if mono || code { CHIP } else { 0. };
            if mono {
                chips.push(section);
                let mut text = clean(&span.text);
                // A short command stays on one row.
                if text.chars().count() <= 28 {
                    text = text.replace(' ', "\u{a0}");
                }
                job.append(&text, space, format);
            } else {
                emoji::append(&self.p, &mut job, &span.text, space, format);
            }
            if let Some(url) = &span.link {
                let parts = section..job.sections.len() as u32;
                links.extend(parts.map(|part| (part, url.clone())));
            }
            code = mono;
        }
        if !chips.is_empty() {
            job.wrap.max_width -= CHIP;
        }
        let mut galley = self.p.layout_job(job);
        hang(&mut galley, &chips);
        Piece::Text {
            at: Vec2::ZERO,
            galley,
            links,
            chips,
        }
    }

    /// Break the rows of a text that stand beside a button, so that they end
    /// before it. `room` is the width there and `deep` the end of the button.
    /// The rows below keep the whole width.
    fn beside(&self, galley: &mut Arc<Galley>, chips: &[u32], room: f32, deep: f32) {
        let near = |galley: &Galley| {
            let near = galley.rows.iter().take_while(|row| row.rect.top() < deep);
            near.count()
        };
        let mut rows = galley.rows[..near(galley)].iter();
        if rows.all(|row| row.rect.right() <= room) {
            return;
        }
        let whole = galley.job.clone();
        let mut job = LayoutJob::clone(&whole);
        job.wrap.max_width = room.max(24.);
        let narrow = self.p.layout_job(job.clone());
        job.wrap.max_width = whole.wrap.max_width;
        let mut added = Vec::new();
        let mut end = 0;
        for row in &narrow.rows[..near(&narrow)] {
            let glyphs = job.text[end..].chars().take(row.glyphs.len());
            end += glyphs.map(char::len_utf8).sum::<usize>();
            let breaks = !row.ends_with_newline && end < job.text.len();
            if breaks {
                let parts = &mut job.sections;
                let last = parts.iter().rposition(|s| s.byte_range.start < end);
                let last = last.unwrap_or_default();
                parts[last].byte_range.end += 1;
                for part in &mut parts[last + 1..] {
                    part.byte_range.start += 1;
                    part.byte_range.end += 1;
                }
                job.text.insert(end, '\n');
            }
            added.push(breaks);
            end = (end + 1).min(job.text.len());
        }
        *galley = self.p.layout_job(job);
        // The text stays the source, without these breaks.
        let laid = Arc::make_mut(galley);
        laid.job = whole;
        for (row, added) in laid.rows.iter_mut().zip(added) {
            row.ends_with_newline &= !added;
        }
        hang(galley, chips);
    }

    /// Code with a header and a copy button. Added and removed lines of a
    /// diff get a tint across the card.
    /// Card head shared by code and proposal blocks: the header panel, its
    /// name, the optional Diff/Raw switch and the copy button.
    fn header(
        &self,
        x: f32,
        title: &str,
        text: &str,
        width: f32,
        toggle: Option<bool>,
    ) -> (Vec<Piece>, f32) {
        let c = self.colors;
        let card = width - x;
        let head = 31.;
        let mut pieces = vec![
            Piece::Fill {
                rect: area(x + 1., 1., card - 2., head - 1.),
                radius: rows(10, 0),
                fill: c.panel,
                edge: Color::TRANSPARENT,
            },
            fill(
                area(x + 1., head, card - 2., 1.),
                0,
                c.edge,
                Color::TRANSPARENT,
            ),
        ];
        let name = self
            .p
            .layout_no_wrap(clean(title), FontId::monospace(12.5), c.muted);
        pieces.push(plain(vec2(x + 14., (head - name.size().y) / 2.), name));
        if let Some(raw) = toggle {
            pieces.push(Piece::RawToggle {
                rect: area(width - 178., 4., 104., head - 8.),
                raw,
            });
        }
        pieces.push(Piece::Copy {
            rect: area(width - 64., 4., 58., head - 8.),
            text: text.into(),
        });
        (pieces, head)
    }

    fn code(
        &self,
        x: f32,
        title: &str,
        text: &str,
        lines: Vec<Vec<(&str, Ink)>>,
        width: f32,
    ) -> Section {
        let c = self.colors;
        let card = width - x;
        let mut job = LayoutJob::default();
        job.wrap.max_width = (card - 28.).max(24.);
        let mut marks = Vec::new();
        let last = lines.len().saturating_sub(1);
        for (n, spans) in lines.into_iter().enumerate() {
            marks.push(match spans.first() {
                Some((part, Ink::Literal)) if part.starts_with('+') => Some(c.literal),
                Some((part, Ink::Error)) if part.starts_with('-') => Some(c.error),
                _ => None,
            });
            for (part, ink) in spans {
                emoji::append(
                    &self.p,
                    &mut job,
                    part,
                    0.,
                    TextFormat {
                        font_id: FontId::monospace(14.5),
                        color: c.ink(ink),
                        line_height: Some(21.),
                        ..Default::default()
                    },
                );
            }
            if n < last {
                line_break(
                    &mut job,
                    TextFormat {
                        font_id: FontId::monospace(14.5),
                        line_height: Some(21.),
                        ..Default::default()
                    },
                );
            }
        }
        let galley = self.p.layout_job(job);
        let pad = 11.;
        let (header, head) = self.header(x, title, text, width, None);
        let height = head + pad * 2. + galley.size().y;
        let deep = mix(c.panel, c.base, 0.45);
        let mut pieces = vec![fill(area(x, 0., card, height), 11, deep, c.edge)];
        pieces.extend(header);
        let mut line = 0;
        for row in &galley.rows {
            if let Some(tint) = marks.get(line).copied().flatten() {
                pieces.push(fill(
                    area(
                        x + 1.,
                        head + pad + row.rect.top(),
                        card - 2.,
                        row.rect.height(),
                    ),
                    0,
                    tint.gamma_multiply(0.10),
                    Color::TRANSPARENT,
                ));
            }
            line += usize::from(row.ends_with_newline);
        }
        pieces.push(plain(vec2(x + 14., head + pad), galley));
        Section {
            gap: 12.,
            height,
            pieces,
        }
    }

    /// One decoded diff line, highlighted by the file language with glyphs
    /// for tabs, trailing spaces and control characters.
    fn diff_line(&self, job: &mut LayoutJob, line: &str, language: &str, font: FontId, row: f32) {
        let c = self.colors;
        let trailing = line.chars().rev().take_while(|ch| *ch == ' ').count();
        let total = line.chars().count();
        let mut at = 0;
        for (part, ink) in highlight::lines(line, language).into_iter().flatten() {
            for ch in part.chars() {
                let base = c.ink(ink);
                let (glyph, color) = if ch == '\t' {
                    ('→', c.muted)
                } else if ch == ' ' && total - at <= trailing {
                    ('·', c.muted)
                } else if unseen(ch) {
                    ('�', c.warning)
                } else {
                    (ch, base)
                };
                job.append(
                    &glyph.to_string(),
                    0.,
                    TextFormat {
                        font_id: font.clone(),
                        color,
                        line_height: Some(row),
                        ..Default::default()
                    },
                );
                at += 1;
            }
        }
    }

    /// A proposal card showing decoded sides, line numbers and highlighting. A
    /// long line goes on below, so that nothing of a change is out of view.
    fn diff(&self, x: f32, parsed: &permission::ProposalParts, raw: &str, width: f32) -> Section {
        let c = self.colors;
        let card = width - x;
        let (pad, row) = (11., 21.);
        let font = FontId::monospace(14.5);
        let format = |color| TextFormat {
            font_id: font.clone(),
            color,
            line_height: Some(row),
            ..Default::default()
        };
        let number = |n: usize| {
            let text = if n > 0 { n.to_string() } else { String::new() };
            self.p
                .layout_no_wrap(text, FontId::monospace(12.5), c.muted)
        };
        let path = parsed.footer.as_ref().and_then(|f| f.path.as_deref());
        let language = path
            .and_then(|path| path.rsplit_once('.'))
            .map_or("", |(_, end)| end);
        let digits = parsed.entries.iter().map(|entry| entry.number).max();
        let gutter = digits.map_or(0., |n| number(n).size().x + 12.);

        let mut body = LayoutJob::default();
        body.wrap.max_width = (card - 28. - gutter).max(24.);
        body.wrap.break_anywhere = true;
        let mut marks = Vec::new();
        for entry in &parsed.entries {
            if !marks.is_empty() {
                line_break(&mut body, format(c.text));
            }
            let tone = if entry.sign == '-' {
                c.error
            } else {
                c.literal
            };
            marks.push((entry.number, tone.gamma_multiply(0.10)));
            body.append(&format!("{} ", entry.sign), 0., format(tone));
            self.diff_line(&mut body, &entry.text, language, font.clone(), row);
        }
        let notes = parsed.notes.iter().map(String::as_str);
        let label = parsed.footer.iter().map(|footer| footer.raw.as_str());
        for note in notes.chain(label) {
            if !marks.is_empty() {
                line_break(&mut body, format(c.text));
            }
            marks.push((0, Color::TRANSPARENT));
            let ink = super::super::super::proposal_ink(note);
            body.append(&clean(note), 0., format(c.ink(ink)));
        }
        let galley = self.p.layout_job(body);
        let (header, head) = self.header(x, "Proposed change", raw, width, Some(false));
        let height = head + pad * 2. + galley.size().y;
        let deep = mix(c.panel, c.base, 0.45);
        let mut pieces = vec![fill(area(x, 0., card, height), 11, deep, c.edge)];
        pieces.extend(header);
        let top = head + pad;
        let mut line = 0;
        let mut starts = true;
        for row in &galley.rows {
            let (n, tint) = marks.get(line).copied().unwrap_or((0, Color::TRANSPARENT));
            let (y, high) = (top + row.rect.top(), row.rect.height());
            if tint != Color::TRANSPARENT {
                let rect = area(x + 1., y, card - 2., high);
                pieces.push(fill(rect, 0, tint, Color::TRANSPARENT));
            }
            if starts && n > 0 {
                let text = number(n);
                let left = x + 14. + gutter - 12. - text.size().x;
                pieces.push(plain(vec2(left, y + (high - text.size().y) / 2.), text));
            }
            starts = row.ends_with_newline;
            line += usize::from(starts);
        }
        pieces.push(plain(vec2(x + 14. + gutter, top), galley));
        Section {
            gap: 12.,
            height,
            pieces,
        }
    }

    fn table(&self, x: f32, align: &[Alignment], cells: &[Vec<Rich>], width: f32) -> Section {
        let c = self.colors;
        let count = cells.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let pad = vec2(13., 7.);
        let room = width - x;
        let measure =
            |cell: &Rich, head: bool, width: f32| self.rich(cell, 15.5, 22., head, c.text, width);
        let wide = |piece: &Piece| match piece {
            Piece::Text { galley, .. } => galley.size(),
            _ => Vec2::ZERO,
        };
        let grid: Vec<Vec<Piece>> = cells
            .iter()
            .enumerate()
            .map(|(n, row)| {
                row.iter()
                    .map(|cell| measure(cell, n == 0, 4000.))
                    .collect()
            })
            .collect();
        let natural: Vec<f32> = (0..count)
            .map(|i| {
                let widest = grid.iter().filter_map(|row| row.get(i)).map(|p| wide(p).x);
                widest.fold(18., f32::max).ceil() + 1. + pad.x * 2.
            })
            .collect();
        let widths = columns(&natural, room);
        let total: f32 = widths.iter().sum();
        let mut pieces = Vec::new();
        let mut y = 0.;
        for (n, row) in grid.into_iter().enumerate() {
            let mut texts = Vec::new();
            let mut tall: f32 = 22.;
            let mut left = x;
            for (i, piece) in row.into_iter().enumerate() {
                let free = widths[i] - pad.x * 2.;
                let piece = if wide(&piece).x > free {
                    measure(&cells[n][i], n == 0, free)
                } else {
                    piece
                };
                let size = wide(&piece);
                let shift = match align.get(i) {
                    Some(Alignment::Right) => free - size.x,
                    Some(Alignment::Center) => (free - size.x) / 2.,
                    _ => 0.,
                };
                tall = tall.max(size.y);
                if let Piece::Text {
                    galley,
                    links,
                    chips,
                    ..
                } = piece
                {
                    texts.push(Piece::Text {
                        at: vec2(left + pad.x + shift.max(0.), y + pad.y),
                        galley,
                        links,
                        chips,
                    });
                }
                left += widths[i];
            }
            let high = tall + pad.y * 2.;
            let end = n + 1 == cells.len();
            if n == 0 || n % 2 == 0 {
                pieces.push(Piece::Fill {
                    rect: area(x + 1., y + 1., total - 2., high - 1.),
                    radius: rows(if n == 0 { 10 } else { 0 }, if end { 10 } else { 0 }),
                    fill: if n == 0 {
                        mix(c.panel, c.accent, 0.10)
                    } else {
                        c.edge.gamma_multiply(0.20)
                    },
                    edge: Color::TRANSPARENT,
                });
            }
            if n > 0 {
                let tone = if n == 1 {
                    mix(c.edge, c.accent, 0.35)
                } else {
                    c.edge.gamma_multiply(0.7)
                };
                pieces.push(fill(
                    area(x + 1., y, total - 2., 1.),
                    0,
                    tone,
                    Color::TRANSPARENT,
                ));
            }
            pieces.extend(texts);
            y += high;
        }
        let mut left = x;
        for w in &widths[..count - 1] {
            left += w;
            let tone = c.edge.gamma_multiply(0.45);
            pieces.push(fill(
                area(left, 1., 1., y - 2.),
                0,
                tone,
                Color::TRANSPARENT,
            ));
        }
        pieces.insert(
            0,
            fill(
                area(x, 0., total, y),
                11,
                c.panel.gamma_multiply(0.75),
                c.edge,
            ),
        );
        Section {
            gap: 12.,
            height: y,
            pieces,
        }
    }

    pub(super) fn agent(&self, text: &str, width: f32) -> Vec<Section> {
        let c = self.colors;
        let body = FontId::proportional(BODY);
        let half = self.ui.fonts(|fonts| fonts.row_height(&body)) / 2.;
        let number = self.ascent(body) - self.ascent(self.strong(16.));
        let button = corner(width, 2.);
        let mut out: Vec<Section> = Vec::new();
        let mut above: Vec<Lead> = Vec::new();
        for (n, block) in markdown::blocks(text).into_iter().enumerate() {
            let mut x = GUTTER;
            let mut top = 0.;
            let mut leads = Vec::new();
            let mut tone = c.text;
            let mut bars = Vec::new();
            for (depth, lead) in block.leads.iter().enumerate() {
                match *lead {
                    Lead::Quote(_, kind) => {
                        let shared = above.get(depth) == Some(lead);
                        let ink = kind.map_or(c.muted, |k| c.ink(notice(k).1));
                        bars.push((x, shared, ink, kind.is_some()));
                        x += 18.;
                        if let Some(kind) = kind.filter(|_| !shared) {
                            let name = self.p.layout_no_wrap(notice(kind).0, self.strong(15.), ink);
                            leads.push(plain(vec2(x, top + 8.), name));
                            top += 31.;
                        } else if kind.is_none() {
                            tone = mix(c.muted, c.text, 0.35);
                        }
                    }
                    Lead::List(size) => {
                        let gutter = 24. + 9. * size.saturating_sub(3) as f32;
                        let mid = top + half;
                        if depth + 1 == block.leads.len() {
                            match block.marker {
                                Some(Marker::Bullet) => {
                                    let nested = block.leads[..depth]
                                        .iter()
                                        .any(|l| matches!(l, Lead::List(_)));
                                    let r = if nested { 2.2 } else { 2.8 };
                                    leads.push(Piece::Fill {
                                        rect: Rect::from_center_size(
                                            pos2(x + 10., mid + 1.),
                                            Vec2::splat(r * 2.),
                                        ),
                                        radius: CornerRadius::same(3),
                                        fill: if nested { Color::TRANSPARENT } else { c.accent },
                                        edge: c.accent,
                                    });
                                }
                                Some(Marker::Number(value)) => {
                                    let galley = self.p.layout_no_wrap(
                                        format!("{value}."),
                                        self.strong(16.),
                                        c.accent,
                                    );
                                    let left = x + gutter - 7. - galley.size().x;
                                    leads.push(plain(vec2(left, top + number), galley));
                                }
                                Some(Marker::Task(done)) => leads.push(Piece::Task {
                                    at: pos2(x + 9., mid),
                                    done,
                                }),
                                None => {}
                            }
                        }
                        x += gutter;
                    }
                }
            }
            let listed = matches!(block.leads.last(), Some(Lead::List(_)));
            let card = matches!(
                block.kind,
                Kind::Code { .. } | Kind::Table { .. } | Kind::Image { .. }
            );
            let share = |piece: &mut Piece| {
                if let Piece::Text { galley, chips, .. } = piece
                    && n == 0
                {
                    let room = button.left() - 8. - x;
                    self.beside(galley, chips, room, button.bottom() - top);
                }
            };
            let mut section = match block.kind {
                Kind::Heading(level, rich) => {
                    let size = [26., 22., 19.5, 18., 17., 16.][level.clamp(1, 6) - 1];
                    let line = f32::round(size * 1.36);
                    let mut piece = self.rich(&rich, size, line, true, tone, width - x);
                    share(&mut piece);
                    self.text(piece, x, if level < 3 { 22. } else { 18. })
                }
                Kind::Text(rich) => {
                    let mut piece = self.rich(&rich, BODY, LINE, false, tone, width - x);
                    share(&mut piece);
                    let tight = listed && !block.gap;
                    self.text(piece, x, if tight { 4. } else { 11. })
                }
                Kind::Code { language, text } => {
                    let is_svg = language.eq_ignore_ascii_case("svg")
                        || text.trim_start().starts_with("<svg");
                    if is_svg && let Some(rendered) = self.svg_picture(x, &text, width) {
                        rendered
                    } else {
                        let title = if language.is_empty() {
                            "code"
                        } else {
                            &language
                        };
                        self.code(x, title, &text, highlight::lines(&text, &language), width)
                    }
                }
                Kind::Table { align, rows } => self.table(x, &align, &rows, width),
                Kind::Image { src, alt } => self.picture(x, &src, &alt, width),
                Kind::Rule => Section {
                    gap: 16.,
                    height: 1.,
                    pieces: vec![fill(
                        area(x, 0., width - x, 1.),
                        0,
                        c.edge,
                        Color::TRANSPARENT,
                    )],
                },
            };
            if top > 0. {
                for piece in &mut section.pieces {
                    piece.lower(top);
                }
                section.height += top;
            }
            let covered = section.pieces.iter().any(|piece| piece.under(button, card));
            section.height = section.height.max(if leads.is_empty() { 0. } else { LINE });
            for (at, shared, ink, notice) in bars.into_iter().rev() {
                let start = if shared { -section.gap } else { 0. };
                let high = section.height - start;
                section.pieces.insert(
                    0,
                    fill(
                        area(at, start, 3., high),
                        1,
                        ink.gamma_multiply(0.75),
                        Color::TRANSPARENT,
                    ),
                );
                if notice {
                    section.pieces.insert(
                        0,
                        fill(
                            area(at, start, width - at, high + 1.),
                            2,
                            ink.gamma_multiply(0.07),
                            Color::TRANSPARENT,
                        ),
                    );
                }
            }
            section.pieces.extend(leads);
            if n == 0 {
                section.gap = 18.;
                if covered {
                    // A card has a top of its own, so it goes below the button.
                    for piece in &mut section.pieces {
                        piece.lower(button.bottom());
                    }
                    section.height += button.bottom();
                }
                section.pieces.push(Piece::Mark(pos2(13., 13.)));
            }
            above = block.leads;
            out.push(section);
        }
        if let Some(first) = out.first_mut() {
            first.pieces.push(Piece::Copy {
                rect: button,
                text: text.into(),
            });
            first.height = first.height.max(button.bottom());
        }
        out
    }

    /// The place of a picture. Until its pixels are read it is a box that
    /// names the file and shows its text alternative.
    fn svg_picture(&self, x: f32, svg_source: &str, width: f32) -> Option<Section> {
        let room = (width - x).clamp(160., 560.);
        let animated = svg_is_animated(svg_source);
        let frame_svg: std::borrow::Cow<'_, str> = if animated {
            let t = self.p.ctx().input(|i| i.time) as f32;
            let quantized = (t * 20.0).floor() / 20.0;
            self.p
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
            std::borrow::Cow::Owned(animate_svg_at(svg_source, quantized))
        } else {
            std::borrow::Cow::Borrowed(svg_source)
        };
        let (rgba, pw, ph) = rasterize_svg(&frame_svg, room.round() as u32)?;
        let aspect = (ph as f32 / pw.max(1) as f32).clamp(0.25, 2.5);
        let w = (pw as f32).min(room);
        let h = (w * aspect).clamp(64., 420.);
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(svg_source, &mut hasher);
        let key = format!("svg-{:016x}", std::hash::Hasher::finish(&hasher));
        let image = egui::ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], &rgba);
        let texture = self
            .p
            .ctx()
            .load_texture(key, image, egui::TextureOptions::LINEAR);
        Some(Section {
            gap: 11.,
            height: h,
            pieces: vec![Piece::Picture {
                rect: area(x, 0., w, h),
                texture: Some(texture),
                title: if animated { "SVG (animated)" } else { "SVG" }.into(),
                detail: format!("{pw}×{ph}"),
            }],
        })
    }

    fn picture(&self, x: f32, src: &str, alt: &str, width: f32) -> Section {
        let room = (width - x).max(120.);
        let w = room.min(520.);
        let h = 160.;
        let name = src
            .rsplit(['/', '\\'])
            .find(|part| !part.is_empty())
            .unwrap_or(src);
        let title = match alt.trim() {
            "" => name,
            alt => alt,
        };
        Section {
            gap: 11.,
            height: h,
            pieces: vec![Piece::Picture {
                rect: area(x, 0., w, h),
                texture: None,
                title: clean(title),
                detail: clean(src),
            }],
        }
    }

    fn text(&self, mut piece: Piece, x: f32, gap: f32) -> Section {
        let mut height = 0.;
        if let Piece::Text { at, galley, .. } = &mut piece {
            *at = vec2(x, 0.);
            height = galley.size().y;
        }
        Section {
            gap,
            height,
            pieces: vec![piece],
        }
    }

    pub(super) fn user(&self, text: &str, width: f32) -> Section {
        let c = self.colors;
        let mut job = emoji::simple(&self.p, text, FontId::proportional(BODY), c.text);
        job.wrap.max_width = width * 0.76;
        for section in &mut job.sections {
            section.format.line_height = Some(24.);
        }
        let galley = self.p.layout_job(job);
        let size = galley.size() + vec2(32., 20.);
        let x = width - size.x;
        Section {
            gap: 22.,
            height: size.y,
            pieces: vec![
                fill(
                    area(x, 0., size.x, size.y),
                    16,
                    mix(c.panel, c.accent, 0.13),
                    mix(c.edge, c.accent, 0.30),
                ),
                plain(vec2(x + 16., 10.), galley),
            ],
        }
    }

    pub(super) fn proposal(&self, text: &str, raw: bool, width: f32) -> Section {
        if raw {
            let lines = text
                .lines()
                .map(|part| vec![(part, super::super::super::proposal_ink(part))])
                .collect();
            self.code(GUTTER, "Proposed change", text, lines, width)
        } else {
            let parsed = permission::parse_proposal(text);
            self.diff(GUTTER, &parsed, text, width)
        }
    }

    /// The output of a call on a card below its row.
    pub(super) fn output(&self, call: &Call, width: f32) -> Option<Section> {
        let output = call.output.as_deref()?;
        let (size, text) = excerpt(output, 120);
        let mut words = call.text.split("  ");
        let language = match (words.next(), words.next()) {
            (Some("read_file"), Some(path)) if !call.failed() => {
                path.rsplit_once('.').map_or("", |(_, end)| end)
            }
            _ => "",
        };
        let lines = highlight::outline(&call.text, text)
            .unwrap_or_else(|| highlight::lines(text, language));
        let mut section = self.code(GUTTER + 4., &size, output, lines, width);
        section.gap = 4.;
        Some(section)
    }

    /// The command of a check on a card below its row.
    pub(super) fn command(&self, call: &Call, width: f32) -> Option<Section> {
        let command = call.command.as_deref()?;
        let lines = highlight::lines(command, "sh");
        let mut section = self.code(GUTTER + 4., "Terminal", command, lines, width);
        section.gap = 4.;
        Some(section)
    }

    /// One tool call on one row. Calls that follow each other share a rail.
    /// `group` names the size of a parallel batch on its first row.
    pub(super) fn tool(
        &self,
        call: &Call,
        joined: bool,
        open: bool,
        group: Option<usize>,
        width: f32,
    ) -> Section {
        let c = self.colors;
        let text = call.text.as_str();
        let mut doing = "";
        let (head, end, note) = if call.delegated() {
            let mut parts = text.splitn(5, "  ");
            let mut part = || parts.next().unwrap_or_default();
            let (title, state) = (part(), part());
            let end = match state {
                "done" => Some(End::Done),
                "failed" => Some(End::Failed),
                "stopped" => Some(End::Refused),
                "cancelled" => Some(End::Denied),
                // It ended with the app.
                _ if call.past => Some(End::Denied),
                _ => None,
            };
            let note = format!("{state}  ·  {}  ·  {}", part(), part());
            doing = part();
            (title, end, note)
        } else if let Some((head, time)) = text.rsplit_once("  ✓  ") {
            (head, Some(End::Done), time.to_owned())
        } else if let Some((head, time)) = text.rsplit_once("  failed  ") {
            (head, Some(End::Failed), format!("failed  {time}"))
        } else if let Some((head, time)) = text.rsplit_once("  refused  ") {
            (head, Some(End::Refused), format!("refused  {time}"))
        } else if let Some(head) = text.strip_suffix(DENIED) {
            (head, Some(End::Denied), DENIED.trim().to_owned())
        } else if let (Some(_), Some((head, note))) = (&call.command, text.rsplit_once("  ")) {
            (head, Some(End::Handed), note.to_owned())
        } else {
            (text, None, String::new())
        };
        let (name, target) = head.split_once("  ").unwrap_or((head, doing));
        let row = 30.;
        let mid = |galley: &Galley| (row - galley.size().y) / 2.;
        let mut pieces = Vec::new();
        let mut height = row;
        if let Some(reason) = &call.reason {
            let font = FontId::proportional(14.5);
            let wrap = width - GUTTER - 32.;
            let galley = self.p.layout(clean(reason), font, c.text, wrap);
            height += galley.size().y + 8.;
            pieces.push(plain(vec2(GUTTER + 4., row - 2.), galley));
        }
        let line = area(GUTTER - 4., 1., width - GUTTER + 4., row - 2.);
        let rect = line.with_max_y(height - 1.);
        if end == Some(End::Failed) {
            let tint = c.error.gamma_multiply(0.09);
            pieces.insert(0, fill(rect, 8, tint, Color::TRANSPARENT));
        }
        if call.output.is_some() || call.subagent.is_some() {
            pieces.push(Piece::Toggle { rect: line, open });
        }
        pieces.push(Piece::State {
            at: pos2(13., row / 2.),
            end,
            rail: if joined { row - 14. } else { 0. },
        });
        let mut x = GUTTER + 4.;
        let mut right = width - 28.;
        if !note.is_empty() {
            let tone = match end {
                Some(End::Done | End::Denied) => c.muted,
                Some(End::Failed) => c.error,
                Some(End::Handed | End::Refused) | None => c.warning,
            };
            let galley = self
                .p
                .layout_no_wrap(clean(&note), FontId::proportional(13.5), tone);
            right -= galley.size().x;
            pieces.push(plain(vec2(right, mid(&galley)), galley));
        }
        let mut job = LayoutJob::simple_singleline(clean(name), FontId::monospace(14.), c.text);
        job.wrap.max_width = (right - x - 14.).max(40.);
        job.wrap.max_rows = 1;
        let title = self.p.layout_job(job);
        let at = vec2(x, mid(&title));
        x += title.size().x + 12.;
        pieces.push(plain(at, title));
        if let Some(count) = group.filter(|&n| n >= 2) {
            let badge = self.p.layout_no_wrap(
                format!("{count} tools"),
                FontId::proportional(11.5),
                c.accent,
            );
            let bw = badge.size().x + 12.;
            let bh = 18.;
            let by = (row - bh) / 2.;
            pieces.push(fill(
                area(x, by, bw, bh),
                9,
                c.accent.gamma_multiply(0.12),
                c.accent.gamma_multiply(0.32),
            ));
            pieces.push(plain(vec2(x + 6., (row - badge.size().y) / 2.), badge));
            x += bw + 10.;
        }
        if !target.is_empty() && right - x > 40. {
            let mut job =
                LayoutJob::simple_singleline(clean(target), FontId::monospace(14.), c.blue);
            job.wrap.max_width = right - x - 14.;
            job.wrap.max_rows = 1;
            let galley = self.p.layout_job(job);
            pieces.push(plain(vec2(x, mid(&galley)), galley));
        }
        Section {
            gap: if joined { 0. } else { 12. },
            height,
            pieces,
        }
    }

    pub(super) fn note(
        &self,
        text: &str,
        tone: Color,
        size: f32,
        boxed: bool,
        width: f32,
    ) -> Section {
        let mut galley = self.p.layout(
            clean(text),
            FontId::proportional(size),
            tone,
            width - GUTTER - 14.,
        );
        let button = corner(width, 4.);
        let mut y = 0.;
        if boxed {
            y = 9.;
            let room = button.left() - 8. - (GUTTER + 10.);
            self.beside(&mut galley, &[], room, button.bottom() - y);
        }
        let mut height = galley.size().y;
        let mut pieces = Vec::new();
        if boxed {
            height = (height + 18.).max(26.);
            pieces.push(fill(
                area(GUTTER - 4., 0., width - GUTTER + 4., height),
                9,
                tone.gamma_multiply(0.08),
                tone.gamma_multiply(0.28),
            ));
            pieces.push(Piece::Copy {
                rect: button,
                text: text.into(),
            });
        }
        pieces.push(plain(
            vec2(GUTTER + if boxed { 10. } else { 0. }, y),
            galley,
        ));
        Section {
            gap: if boxed { 12. } else { 9. },
            height,
            pieces,
        }
    }
}

impl Piece {
    /// Whether a button there would lie over this text, or over this card.
    fn under(&self, button: Rect, card: bool) -> bool {
        match self {
            Self::Text { at, galley, .. } => {
                let mut glyphs = galley.rows.iter().flat_map(|row| &row.glyphs);
                glyphs.any(|glyph| {
                    !glyph.chr.is_whitespace() && cell(glyph).translate(*at).intersects(button)
                })
            }
            Self::Fill { rect, .. } => card && rect.intersects(button),
            Self::Picture { rect, .. } => card && rect.intersects(button),
            _ => false,
        }
    }

    fn lower(&mut self, by: f32) {
        match self {
            Self::Text { at, .. } => at.y += by,
            Self::Fill { rect, .. }
            | Self::Picture { rect, .. }
            | Self::Copy { rect, .. }
            | Self::Toggle { rect, .. }
            | Self::RawToggle { rect, .. } => {
                *rect = rect.translate(vec2(0., by));
            }
            Self::Task { at, .. } | Self::Mark(at) | Self::State { at, .. } => at.y += by,
        }
    }
}

fn svg_is_animated(src: &str) -> bool {
    src.contains("<animate")
}

fn xml_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(start) = tag.find(&needle) {
            let rest = &tag[start + needle.len()..];
            if let Some(end) = rest.find(quote) {
                return Some(&rest[..end]);
            }
        }
    }
    None
}

fn parse_svg_dur(raw: Option<&str>) -> f32 {
    let Some(s) = raw.map(str::trim) else {
        return 2.0;
    };
    if let Some(ms) = s.strip_suffix("ms") {
        ms.trim()
            .parse::<f32>()
            .ok()
            .filter(|v| *v > 0.0)
            .map_or(2.0, |v| v / 1000.0)
    } else if let Some(sec) = s.strip_suffix('s') {
        sec.trim()
            .parse::<f32>()
            .ok()
            .filter(|v| *v > 0.0)
            .unwrap_or(2.0)
    } else {
        s.parse::<f32>().ok().filter(|v| *v > 0.0).unwrap_or(2.0)
    }
}

fn lerp_tuple(a: &str, b: &str, frac: f32) -> String {
    let nums = |s: &str| -> Vec<f32> {
        s.split(|c: char| c.is_whitespace() || c == ',')
            .filter(|t| !t.is_empty())
            .filter_map(|t| t.parse::<f32>().ok())
            .collect()
    };
    let va = nums(a);
    let vb = nums(b);
    if va.is_empty() || va.len() != vb.len() {
        return if frac < 0.5 { a.trim() } else { b.trim() }.to_string();
    }
    va.iter()
        .zip(vb.iter())
        .map(|(x, y)| {
            let v = x + (y - x) * frac;
            if (v - v.round()).abs() < 0.01 {
                format!("{}", v.round() as i64)
            } else {
                format!("{v:.2}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn sample_keyframe(tag: &str, t_secs: f32) -> Option<String> {
    let dur = parse_svg_dur(xml_attr(tag, "dur"));
    let phase = (t_secs.rem_euclid(dur)) / dur;
    let stops: Vec<&str> = if let Some(vals) = xml_attr(tag, "values") {
        vals.split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect()
    } else if let (Some(from), Some(to)) = (xml_attr(tag, "from"), xml_attr(tag, "to")) {
        vec![from.trim(), to.trim()]
    } else {
        return None;
    };
    if stops.len() < 2 {
        return stops.first().map(|s| (*s).to_string());
    }
    let segs = (stops.len() - 1) as f32;
    let pos = (phase * segs).min(segs - 1e-4);
    let idx = pos.floor() as usize;
    let frac = pos - idx as f32;
    Some(lerp_tuple(stops[idx], stops[idx + 1], frac))
}

fn set_xml_attr(open_tag: &str, attr: &str, value: &str) -> String {
    for quote in ['"', '\''] {
        let needle = format!("{attr}={quote}");
        if let Some(start) = open_tag.find(&needle) {
            let after = start + needle.len();
            if let Some(end) = open_tag[after..].find(quote) {
                let mut out = String::with_capacity(open_tag.len() + value.len());
                out.push_str(&open_tag[..after]);
                out.push_str(value);
                out.push_str(&open_tag[after + end..]);
                return out;
            }
        }
    }
    if let Some(close) = open_tag.rfind('>') {
        let mut out = String::with_capacity(open_tag.len() + attr.len() + value.len() + 4);
        out.push_str(&open_tag[..close]);
        out.push(' ');
        out.push_str(attr);
        out.push_str("=\"");
        out.push_str(value);
        out.push('"');
        out.push_str(&open_tag[close..]);
        return out;
    }
    open_tag.to_string()
}

/// Evaluate simple SMIL `<animate>` and `<animateTransform>` tags at `t_secs`,
/// applying interpolated values onto their immediate parent element so `resvg`
/// renders the frame at `t_secs`.
fn animate_svg_at(src: &str, t_secs: f32) -> String {
    let mut out = src.to_string();
    let mut cursor = 0usize;
    while let Some(rel) = out[cursor..].find("<animate") {
        let anim_start = cursor + rel;
        let Some(end_rel) = out[anim_start..].find('>') else {
            break;
        };
        let anim_end = anim_start + end_rel + 1;
        let anim_tag = out[anim_start..anim_end].to_string();
        let is_transform = anim_tag.starts_with("<animateTransform");
        let patch = if is_transform {
            let kind = xml_attr(&anim_tag, "type").unwrap_or("rotate");
            sample_keyframe(&anim_tag, t_secs)
                .map(|v| ("transform".to_string(), format!("{kind}({v})")))
        } else {
            xml_attr(&anim_tag, "attributeName")
                .and_then(|attr| sample_keyframe(&anim_tag, t_secs).map(|v| (attr.to_string(), v)))
        };
        if let Some((attr, val)) = patch {
            // Find the nearest enclosing opening tag before `anim_start`.
            let before = &out[..anim_start];
            let mut search_end = before.len();
            while let Some(lt) = before[..search_end].rfind('<') {
                let slice = &before[lt..search_end];
                if !slice.starts_with("</")
                    && !slice.starts_with("<!")
                    && !slice.starts_with("<?")
                    && !slice.starts_with("<animate")
                    && let Some(gt_rel) = slice.find('>')
                    && !slice[..gt_rel].ends_with('/')
                {
                    let parent_end = lt + gt_rel + 1;
                    let parent_tag = &out[lt..parent_end];
                    let updated = set_xml_attr(parent_tag, &attr, &val);
                    let delta = updated.len() as isize - parent_tag.len() as isize;
                    out.replace_range(lt..parent_end, &updated);
                    cursor = (anim_end as isize + delta).max(0) as usize;
                    break;
                }
                if lt == 0 {
                    cursor = anim_end;
                    break;
                }
                search_end = lt;
            }
        } else {
            cursor = anim_end;
        }
    }
    out
}

fn rasterize_svg(svg_source: &str, max_width: u32) -> Option<(Vec<u8>, u32, u32)> {
    use std::{
        collections::HashMap,
        hash::{Hash, Hasher},
        sync::{Mutex, OnceLock},
    };
    type Raster = Option<(Vec<u8>, u32, u32)>;
    type SvgCache = Mutex<HashMap<(u64, u32), Raster>>;
    static CACHE: OnceLock<SvgCache> = OnceLock::new();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    svg_source.hash(&mut hasher);
    let key = (hasher.finish(), max_width);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    let rendered = (|| {
        let opt = resvg::usvg::Options::default();
        let tree = resvg::usvg::Tree::from_str(svg_source, &opt).ok()?;
        let size = tree.size();
        if size.width() <= 0. || size.height() <= 0. {
            return None;
        }
        let target_w = max_width.clamp(64, 1024) as f32;
        let scale = (target_w / size.width()).min(2.0);
        let pw = (size.width() * scale).round().clamp(16., 1024.) as u32;
        let ph = (size.height() * scale).round().clamp(16., 1024.) as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph)?;
        let transform = resvg::tiny_skia::Transform::from_scale(
            pw as f32 / size.width(),
            ph as f32 / size.height(),
        );
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        // Convert premultiplied RGBA from tiny-skia to unmultiplied RGBA for egui::ColorImage.
        let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
        for px in pixmap.pixels() {
            let c = px.demultiply();
            rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
        }
        Some((rgba, pw, ph))
    })();
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 32 {
            guard.clear();
        }
        guard.insert(key, rendered.clone());
    }
    rendered
}

#[test]
fn svg_animator_interpolates_animate_values() {
    let svg = r##"<svg width="100" height="40"><circle cx="10" cy="20" r="5"><animate attributeName="cx" values="10;50;10" dur="2s"/></circle></svg>"##;
    assert!(svg_is_animated(svg));
    assert!(animate_svg_at(svg, 0.5).contains("cx=\"30\""));
    assert!(animate_svg_at(svg, 1.0).contains("cx=\"50\""));
}

#[test]
fn svg_animator_applies_rotate_transform() {
    let svg = r##"<svg width="32" height="32"><g><animateTransform attributeName="transform" type="rotate" from="0 16 16" to="360 16 16" dur="4s"/><rect width="8" height="8"/></g></svg>"##;
    assert!(animate_svg_at(svg, 1.0).contains("transform=\"rotate(90 16 16)\""));
}

#[test]
fn svg_rasterizer_renders_valid_svg() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="24" fill="#165f50"/></svg>"##;
    let (rgba, w, h) = rasterize_svg(svg, 128).expect("valid SVG should rasterize");
    assert_eq!(w, 128);
    assert_eq!(h, 128);
    assert_eq!(rgba.len(), (w * h * 4) as usize);
    assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    assert!(rasterize_svg("not an svg", 128).is_none());
}

#[test]
fn change_marks_invisible_characters() {
    for ch in "\u{0}\u{1b}\u{7f}\u{ad}\u{200b}\u{200d}\u{202e}\u{2060}\u{2066}\u{feff}".chars() {
        assert!(unseen(ch), "{ch:?}");
    }
    assert!(!"a é ß 漢 🚀 — “”".chars().any(unseen));
}
