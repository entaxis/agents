use super::*;
use markdown::Paragraph;

#[derive(Clone, Copy)]
enum Style {
    Agent(bool),
    User,
    Tool,
    Error,
    Code,
    Meta,
}

impl Style {
    fn padding(self) -> f32 {
        match self {
            Self::User => 11.,
            Self::Tool | Self::Error => 7.,
            Self::Code => 2.,
            Self::Agent(_) | Self::Meta => 0.,
        }
    }
}

impl Page<'_> {
    pub(super) fn transcript(&mut self, body: Rect, scroll: &mut usize, prior: usize) {
        if body.height() <= 1. {
            return;
        }
        let p = self.p.with_clip_rect(body);
        let c = self.colors;
        let width = body.width() - 26.;
        let mut blocks = Vec::new();
        let mut height = 0.;
        let mut add = |galley: Arc<Galley>, style: Style, gap: f32| {
            height += gap;
            let block_height = galley.size().y + style.padding() * 2.;
            blocks.push((height, galley, style));
            height += block_height;
        };
        for message in self.view.transcript() {
            match message {
                Message::Agent(text) => {
                    for (n, (kind, raw)) in markdown::paragraphs(text).enumerate() {
                        let mut job = LayoutJob::default();
                        job.wrap.max_width = width - 52.;
                        let code = raw.replace('\t', "    ");
                        let mut style = Style::Agent(n == 0);
                        let mut size = 17.;
                        let spans = match kind {
                            Paragraph::Heading => {
                                size = 20.;
                                markdown::spans(raw, Ink::Strong)
                            }
                            Paragraph::Fence => {
                                style = Style::Code;
                                vec![(raw, Ink::Muted)]
                            }
                            Paragraph::Code(lang) => {
                                style = Style::Code;
                                markdown::highlight(&code, lang)
                            }
                            Paragraph::Quote => markdown::spans(raw, Ink::Quiet),
                            Paragraph::Bullet => {
                                let mut spans = vec![("•  ", Ink::Accent)];
                                spans.extend(markdown::spans(raw, Ink::Body));
                                spans
                            }
                            Paragraph::Text => markdown::spans(raw, Ink::Body),
                        };
                        job.first_row_min_height = if spans.is_empty() { 11. } else { 23. };
                        for (text, tone) in spans {
                            let mono = matches!(style, Style::Code) || tone == Ink::Muted;
                            let font_id = if mono {
                                FontId::monospace(15.)
                            } else {
                                FontId::proportional(
                                    size + if tone == Ink::Strong { 1. } else { 0. },
                                )
                            };
                            job.append(
                                &clean(text),
                                0.,
                                TextFormat {
                                    font_id,
                                    color: c.ink(tone),
                                    line_height: Some(size + 6.),
                                    ..Default::default()
                                },
                            );
                        }
                        let gap = if n == 0 {
                            14.
                        } else if matches!(style, Style::Code) {
                            0.
                        } else {
                            4.
                        };
                        add(p.layout_job(job), style, gap);
                    }
                }
                Message::User(text) => add(
                    p.layout(clean(text), FontId::proportional(17.), c.text, width * 0.78),
                    Style::User,
                    19.,
                ),
                Message::Tool(text) => add(
                    p.layout(clean(text), FontId::monospace(14.), c.blue, width - 34.),
                    Style::Tool,
                    5.,
                ),
                Message::Summary(text) => add(
                    p.layout(clean(text), FontId::proportional(13.), c.muted, width - 38.),
                    Style::Meta,
                    6.,
                ),
                Message::Proposal(text) => {
                    for part in text.lines() {
                        let ink = super::super::super::proposal_ink(part);
                        add(
                            p.layout(clean(part), FontId::monospace(14.), c.ink(ink), width - 52.),
                            Style::Code,
                            0.,
                        );
                    }
                }
                Message::Note(text) => add(
                    p.layout(clean(text), FontId::proportional(16.), c.text, width - 38.),
                    Style::Meta,
                    10.,
                ),
                Message::Error(text) => add(
                    p.layout(clean(text), FontId::proportional(16.), c.error, width - 38.),
                    Style::Error,
                    10.,
                ),
            }
        }
        let max = (height + 12. - body.height()).ceil().max(0.) as usize;
        self.canvas.overflow = max;
        self.canvas.page = body.height() as usize;
        anchor(scroll, prior, max);
        if self.layout.focus != PageFocus::Palette {
            let wheel = self.ui.input(|i| i.smooth_scroll_delta.y.round() as isize);
            *scroll = scroll.saturating_add_signed(wheel).min(max);
        }
        if max > 0 && self.layout.focus != PageFocus::Palette {
            let track = area(body.right() - 12., body.top(), 12., body.height());
            let h = (body.height() * body.height() / (body.height() + max as f32))
                .clamp(24_f32.min(body.height()), body.height());
            let travel = (body.height() - h).max(1.);
            let response =
                self.ui
                    .interact(track, Id::new("scrollbar"), Sense::CLICK | Sense::DRAG);
            if response.dragged() {
                *scroll = scroll
                    .saturating_add_signed(
                        (-response.drag_delta().y * max as f32 / travel).round() as isize
                    )
                    .min(max);
            } else if response.clicked()
                && let Some(at) = response.interact_pointer_pos()
            {
                *scroll = (((body.bottom() - at.y - h / 2.) / travel).clamp(0., 1.) * max as f32)
                    as usize;
            }
            let y = body.top() + travel * (max - *scroll) as f32 / max as f32;
            p.rect_filled(track.shrink2(vec2(5., 0.)), 2, c.edge);
            p.rect_filled(
                area(track.left() + 3., y, 6., h),
                3,
                if response.hovered() {
                    c.accent
                } else {
                    c.muted
                },
            );
        }
        let start = body.top() - (max - *scroll) as f32;
        for (offset, galley, style) in blocks {
            let y = start + offset;
            if y > body.bottom() {
                break;
            }
            let h = galley.size().y + style.padding() * 2.;
            if y + h < body.top() {
                continue;
            }
            let x = body.left();
            let dx = match style {
                Style::Agent(marked) => {
                    if marked {
                        mark(&p, pos2(x + 13., y + 11.), 8., c.accent, self.pulse);
                    }
                    36.
                }
                Style::Code => {
                    p.rect_filled(area(x + 26., y, width - 26., h + 0.5), 1, c.panel);
                    p.vline(x + 26., y..=y + h, (2., c.edge));
                    38.
                }
                Style::User => {
                    let dx = width - galley.size().x - 30.;
                    shell(
                        &p,
                        area(x + dx, y, width - dx, h),
                        14,
                        c.accent.gamma_multiply(0.09),
                        c.accent.gamma_multiply(0.19),
                    );
                    dx + 15.
                }
                Style::Tool | Style::Error => {
                    let hue = if matches!(style, Style::Error) {
                        c.error
                    } else {
                        c.blue
                    };
                    p.rect_filled(area(x + 7., y, width - 7., h), 7, hue.gamma_multiply(0.065));
                    p.vline(x + 11., (y + 5.)..=y + h - 5., (2., hue));
                    23.
                }
                Style::Meta => 36.,
            };
            p.galley(pos2(x + dx, y + style.padding()), galley, c.text);
        }
    }
}
