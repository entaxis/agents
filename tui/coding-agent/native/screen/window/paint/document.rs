//! A message as measured sections. Each section holds what to draw, relative
//! to its own top left corner, so that scrolling only moves an origin.
use super::*;
use egui::text::LayoutSection;
use markdown::{Kind, Lead, Marker, Rich, columns, notice};
use pulldown_cmark::Alignment;

/// How a tool call ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    Done,
    Failed,
    /// The user runs it.
    Handed,
    /// The user did not allow it.
    Denied,
    /// A tool or the app did not allow it.
    Refused,
}

pub(super) enum Piece {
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
}

#[derive(Default)]
pub(super) struct Section {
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

fn rows(top: u8, bottom: u8) -> CornerRadius {
    CornerRadius {
        nw: top,
        ne: top,
        sw: bottom,
        se: bottom,
    }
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

    /// Code with a header and a copy button. Added and removed lines of a
    /// diff get a tint across the card.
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
                let format = TextFormat {
                    font_id: FontId::monospace(14.5),
                    line_height: Some(21.),
                    ..Default::default()
                };
                let start = job.text.len();
                job.text.push('\n');
                job.sections.push(LayoutSection {
                    leading_space: 0.,
                    byte_range: start..start + 1,
                    format,
                });
            }
        }
        let galley = self.p.layout_job(job);
        let (head, pad) = (31., 11.);
        let height = head + pad * 2. + galley.size().y;
        let deep = mix(c.panel, c.base, 0.45);
        let mut pieces = vec![
            fill(area(x, 0., card, height), 11, deep, c.edge),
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
        let name = self
            .p
            .layout_no_wrap(clean(title), FontId::monospace(12.5), c.muted);
        pieces.push(plain(vec2(x + 14., (head - name.size().y) / 2.), name));
        pieces.push(Piece::Copy {
            rect: area(width - 64., 4., 58., head - 8.),
            text: text.into(),
        });
        pieces.push(plain(vec2(x + 14., head + pad), galley));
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
                            let name =
                                self.p
                                    .layout_no_wrap(notice(kind).0.into(), self.strong(15.), ink);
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
            let mut section = match block.kind {
                Kind::Heading(level, rich) => {
                    let size = [26., 22., 19.5, 18., 17., 16.][level.clamp(1, 6) - 1];
                    let line = f32::round(size * 1.36);
                    let piece = self.rich(&rich, size, line, true, tone, width - x);
                    self.text(piece, x, if level < 3 { 22. } else { 18. })
                }
                Kind::Text(rich) => {
                    let piece = self.rich(&rich, BODY, LINE, false, tone, width - x);
                    let tight = listed && !block.gap;
                    self.text(piece, x, if tight { 4. } else { 11. })
                }
                Kind::Code { language, text } => {
                    let title = if language.is_empty() {
                        "code"
                    } else {
                        &language
                    };
                    self.code(x, title, &text, highlight::lines(&text, &language), width)
                }
                Kind::Table { align, rows } => self.table(x, &align, &rows, width),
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
                section.pieces.push(Piece::Mark(pos2(13., 13.)));
            }
            above = block.leads;
            out.push(section);
        }
        out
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

    pub(super) fn proposal(&self, text: &str, width: f32) -> Section {
        let lines = text
            .lines()
            .map(|part| vec![(part, super::super::super::proposal_ink(part))])
            .collect();
        self.code(GUTTER, "Proposed change", text, lines, width)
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
    pub(super) fn tool(&self, call: &Call, joined: bool, open: bool, width: f32) -> Section {
        let c = self.colors;
        let text = call.text.as_str();
        let mut doing = "";
        let (head, end, note) = if call.subagent.is_some() {
            let mut parts = text.splitn(5, "  ");
            let mut part = || parts.next().unwrap_or_default();
            let (title, state) = (part(), part());
            let end = match state {
                "done" => Some(End::Done),
                "failed" => Some(End::Failed),
                "stopped" => Some(End::Refused),
                "cancelled" => Some(End::Denied),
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
        x += title.size().x + 14.;
        pieces.push(plain(at, title));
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
        let galley = self.p.layout(
            clean(text),
            FontId::proportional(size),
            tone,
            width - GUTTER - 14.,
        );
        let mut height = galley.size().y;
        let mut pieces = Vec::new();
        let mut y = 0.;
        if boxed {
            y = 9.;
            height += 18.;
            pieces.push(fill(
                area(GUTTER - 4., 0., width - GUTTER + 4., height),
                9,
                tone.gamma_multiply(0.08),
                tone.gamma_multiply(0.28),
            ));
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
    fn lower(&mut self, by: f32) {
        match self {
            Self::Text { at, .. } => at.y += by,
            Self::Fill { rect, .. } | Self::Copy { rect, .. } | Self::Toggle { rect, .. } => {
                *rect = rect.translate(vec2(0., by));
            }
            Self::Task { at, .. } | Self::Mark(at) | Self::State { at, .. } => at.y += by,
        }
    }
}
