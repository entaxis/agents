//! A message as measured sections. Each section holds what to draw, relative
//! to its own top left corner, so that scrolling only moves an origin.
use super::*;
use super::super::super::super::permission;
use egui::text::LayoutSection;
use markdown::{Kind, Lead, Marker, Rich, columns, notice};
use pulldown_cmark::Alignment;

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
        ok: Option<bool>,
        /// Length of the line to the call above.
        rail: f32,
    },
    /// The whole 30px surface of a tool row, for the expand/collapse click.
    ToolRow {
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
            // Room for the chip around inline code.
            let space = if mono || code { 4. } else { 0. };
            if mono {
                chips.push(section);
                job.append(&clean(&span.text), space, format);
            } else {
                emoji::append(&self.p, &mut job, &span.text, space, format);
            }
            if let Some(url) = &span.link {
                let parts = section..job.sections.len() as u32;
                links.extend(parts.map(|part| (part, url.clone())));
            }
            code = mono;
        }
        Piece::Text {
            at: Vec2::ZERO,
            galley: self.p.layout_job(job),
            links,
            chips,
        }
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
            fill(area(x + 1., head, card - 2., 1.), 0, c.edge, Color::TRANSPARENT),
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
                } else if ch.is_control()
                    || matches!(
                        ch,
                        '\u{061c}'
                            | '\u{200e}'..='\u{200f}'
                            | '\u{2028}'..='\u{202e}'
                            | '\u{2066}'..='\u{2069}'
                    )
                {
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

    /// A proposal card showing decoded sides, line numbers and highlighting.
    fn diff(&self, x: f32, parsed: &permission::ProposalParts, raw: &str, width: f32) -> Section {
        let c = self.colors;
        let card = width - x;
        let pad = 11.;
        let row = 21.;
        let font = FontId::monospace(14.5);
        let number_font = FontId::monospace(12.5);
        let language = parsed
            .footer
            .as_ref()
            .and_then(|footer| footer.path.as_deref())
            .and_then(|path| path.rsplit_once('.'))
            .map(|(_, ext)| ext)
            .unwrap_or("");
        let digits = parsed
            .entries
            .iter()
            .map(|entry| entry.number)
            .max()
            .unwrap_or(0)
            .to_string()
            .len()
            .max(1);
        let number_break = TextFormat {
            font_id: number_font.clone(),
            line_height: Some(row),
            ..Default::default()
        };
        let body_break = TextFormat {
            font_id: font.clone(),
            line_height: Some(row),
            ..Default::default()
        };

        let mut numbers = LayoutJob::default();
        let mut body = LayoutJob::default();
        let mut marks = Vec::new();
        let last = parsed.entries.len().saturating_sub(1);
        for (n, entry) in parsed.entries.iter().enumerate() {
            let tone = if entry.sign == '-' { c.error } else { c.literal };
            marks.push(Some(tone));
            numbers.append(
                &format!("{:>width$}", entry.number, width = digits),
                0.,
                TextFormat {
                    font_id: number_font.clone(),
                    color: c.muted,
                    line_height: Some(row),
                    ..Default::default()
                },
            );
            body.append(
                &format!("{} ", entry.sign),
                0.,
                TextFormat {
                    font_id: font.clone(),
                    color: tone,
                    line_height: Some(row),
                    ..Default::default()
                },
            );
            self.diff_line(&mut body, &entry.text, language, font.clone(), row);
            if n < last {
                line_break(&mut numbers, number_break.clone());
                line_break(&mut body, body_break.clone());
            }
        }
        if let Some(footer) = &parsed.footer {
            if !parsed.entries.is_empty() {
                line_break(&mut numbers, number_break.clone());
                line_break(&mut body, body_break.clone());
            }
            numbers.append(
                "",
                0.,
                TextFormat {
                    font_id: number_font,
                    color: c.muted,
                    line_height: Some(row),
                    ..Default::default()
                },
            );
            body.append(
                &clean(&footer.raw),
                0.,
                TextFormat {
                    font_id: font,
                    color: c.warning,
                    line_height: Some(row),
                    ..Default::default()
                },
            );
            marks.push(None);
        }
        let number_galley = self.p.layout_job(numbers);
        let body_galley = self.p.layout_job(body);
        let galley_height = number_galley.size().y.max(body_galley.size().y);
        let (header, head) = self.header(x, "Proposed change", raw, width, Some(false));
        let height = head + pad * 2. + galley_height;
        let deep = mix(c.panel, c.base, 0.45);
        let mut pieces = vec![fill(area(x, 0., card, height), 11, deep, c.edge)];
        pieces.extend(header);
        let body_top = head + pad;
        let mut line = 0;
        for row in &body_galley.rows {
            if let Some(tint) = marks.get(line).copied().flatten() {
                pieces.push(fill(
                    area(
                        x + 1.,
                        body_top + row.rect.top(),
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
        let gutter = number_galley.size().x + 12.;
        pieces.push(plain(vec2(x + 14., body_top), number_galley));
        pieces.push(plain(vec2(x + 14. + gutter, body_top), body_galley));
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
        if let Some(first) = out.first_mut() {
            first.pieces.push(Piece::Copy {
                rect: area(width - 64., 2., 58., 22.),
                text: text.into(),
            });
            first.height = first.height.max(24.);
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

    /// One tool call on one row. Calls that follow each other share a rail.
    /// Clicking toggles an expanded detail card; `group` badges the first row
    /// of a parallel batch of two or more consecutive calls.
    pub(super) fn tool(
        &self,
        text: &str,
        joined: bool,
        open: bool,
        group: Option<usize>,
        width: f32,
    ) -> Section {
        let c = self.colors;
        let (summary, detail) = super::super::super::tool_parts(text);
        let (head, result) = if let Some((head, time)) = summary.rsplit_once("  ✓  ") {
            (head, Some((true, time)))
        } else if let Some((head, time)) = summary.rsplit_once("  failed  ") {
            (head, Some((false, time)))
        } else {
            (summary, None)
        };
        let (name, target) = head.split_once("  ").unwrap_or((head, ""));
        let row_h = 30.;
        let mid = |galley: &Galley| (row_h - galley.size().y) / 2.;
        let mut pieces = Vec::new();
        pieces.push(Piece::ToolRow {
            rect: area(GUTTER - 4., 0., width - GUTTER + 4., row_h),
            open,
        });
        if let Some((false, _)) = result {
            pieces.push(fill(
                area(GUTTER - 4., 1., width - GUTTER + 4., row_h - 2.),
                8,
                c.error.gamma_multiply(0.09),
                Color::TRANSPARENT,
            ));
        }
        pieces.push(Piece::State {
            at: pos2(13., row_h / 2.),
            ok: result.map(|(ok, _)| ok),
            rail: if joined { row_h - 14. } else { 0. },
        });
        let title = self
            .p
            .layout_no_wrap(clean(name), FontId::monospace(14.), c.text);
        let mut x = GUTTER + 4.;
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
            let by = (row_h - bh) / 2.;
            pieces.push(fill(
                area(x, by, bw, bh),
                9,
                c.accent.gamma_multiply(0.12),
                c.accent.gamma_multiply(0.32),
            ));
            pieces.push(plain(vec2(x + 6., (row_h - badge.size().y) / 2.), badge));
            x += bw + 10.;
        }
        let mut end = width - 10.;
        if let Some((ok, time)) = result {
            let note = if ok {
                time.to_owned()
            } else {
                format!("failed  {time}")
            };
            let galley = self.p.layout_no_wrap(
                clean(&note),
                FontId::proportional(13.5),
                if ok { c.muted } else { c.error },
            );
            end -= galley.size().x;
            pieces.push(plain(vec2(end, mid(&galley)), galley));
        }
        if !target.is_empty() && end - x > 40. {
            let mut job =
                LayoutJob::simple_singleline(clean(target), FontId::monospace(14.), c.blue);
            job.wrap.max_width = end - x - 14.;
            job.wrap.max_rows = 1;
            let galley = self.p.layout_job(job);
            pieces.push(plain(vec2(x, mid(&galley)), galley));
        }
        let mut height = row_h;
        if open {
            let body = detail.filter(|d| !d.is_empty()).unwrap_or(summary);
            let card_x = GUTTER;
            let card_w = (width - card_x).max(40.);
            let galley = self.p.layout(
                clean(body),
                FontId::monospace(13.),
                c.muted,
                (card_w - 22.).max(20.),
            );
            let card_h = galley.size().y + 18.;
            pieces.push(fill(
                area(card_x, row_h + 4., card_w, card_h),
                8,
                mix(c.panel, c.base, 0.45),
                c.edge,
            ));
            pieces.push(plain(vec2(card_x + 11., row_h + 13.), galley));
            height += card_h + 8.;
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
            height = (height + 18.).max(26.);
            pieces.push(fill(
                area(GUTTER - 4., 0., width - GUTTER + 4., height),
                9,
                tone.gamma_multiply(0.08),
                tone.gamma_multiply(0.28),
            ));
            pieces.push(Piece::Copy {
                rect: area(width - 64., 4., 58., 22.),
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
    fn lower(&mut self, by: f32) {
        match self {
            Self::Text { at, .. } => at.y += by,
            Self::Fill { rect, .. }
            | Self::Copy { rect, .. }
            | Self::ToolRow { rect, .. }
            | Self::RawToggle { rect, .. } => {
                *rect = rect.translate(vec2(0., by));
            }
            Self::Task { at, .. } | Self::Mark(at) | Self::State { at, .. } => at.y += by,
        }
    }
}
