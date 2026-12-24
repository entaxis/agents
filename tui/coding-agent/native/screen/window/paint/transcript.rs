use super::document::{Piece, Section};
use super::*;

impl Page<'_> {
    fn sections(
        &self,
        message: &Message,
        joined: bool,
        open: bool,
        group: Option<usize>,
        raw: bool,
        width: f32,
    ) -> Vec<Section> {
        let c = self.colors;
        match message {
            Message::Agent(text) => self.agent(text, width),
            Message::User(text) => vec![self.user(text, width)],
            Message::Tool(text) => vec![self.tool(text, joined, open, group, width)],
            Message::Proposal(text) => vec![self.proposal(text, raw, width)],
            Message::Summary(text) => vec![self.note(text, c.muted, 13.5, false, width)],
            Message::Note(text) => vec![self.note(text, c.text, 16., false, width)],
            Message::Error(text) => vec![self.note(text, c.error, 16., true, width)],
        }
    }

    /// Height, number of parts and laid-out sections of every message. Only a
    /// new or changed message is laid out for this, so a long chat stays cheap
    /// to draw and a repeated frame reuses the cached sections.
    fn measure(
        &mut self,
        log: &[Message],
        width: f32,
    ) -> Vec<(bool, f32, usize, Arc<Vec<Section>>)> {
        let scale = self.ui.ctx().pixels_per_point();
        let mut tool = false;
        log.iter()
            .enumerate()
            .map(|(n, message)| {
                let is_tool = matches!(message, Message::Tool(_));
                let joined = std::mem::replace(&mut tool, is_tool);
                let group = if is_tool && !joined {
                    let count = log[n..]
                        .iter()
                        .take_while(|m| matches!(m, Message::Tool(_)))
                        .count();
                    (count >= 2).then_some(count)
                } else {
                    None
                };
                let open = is_tool && self.canvas.tool_open.contains(&n);
                let raw = matches!(message, Message::Proposal(_))
                    && self.canvas.proposal_raw.contains(&n);
                let (kind, text) = match message {
                    Message::Agent(text) => (0, text),
                    Message::User(text) => (1, text),
                    Message::Tool(text) => (2, text),
                    Message::Proposal(text) => (3, text),
                    Message::Summary(text) => (4, text),
                    Message::Note(text) => (5, text),
                    Message::Error(text) => (6, text),
                };
                let id = Id::new((
                    kind,
                    text,
                    joined,
                    open,
                    group,
                    raw,
                    width.to_bits(),
                    scale.to_bits(),
                    self.theme,
                ));
                let sections = self.canvas.section(id).unwrap_or_else(|| {
                    Arc::new(self.sections(message, joined, open, group, raw, width))
                });
                let height = sections.iter().map(|s| s.gap + s.height).sum();
                let parts = sections.len();
                self.canvas.keep(id, height, parts, sections.clone());
                (joined, height, parts, sections)
            })
            .collect()
    }

    pub(super) fn transcript(&mut self, body: Rect, scroll: &mut usize, prior: usize) {
        if body.height() <= 1. {
            return;
        }
        let p = self.p.with_clip_rect(body);
        let width = body.width() - 26.;
        let log = self.view.transcript();
        let sizes = self.measure(log, width);
        let height: f32 = sizes.iter().map(|(_, height, _, _)| height).sum();
        let max = (height + 14. - body.height()).ceil().max(0.) as usize;
        self.canvas.overflow = max;
        self.canvas.page = body.height() as usize;
        anchor(scroll, prior, max);
        let modal = self.layout.focus == PageFocus::Palette;
        let mut direct = false;
        if !modal {
            let wheel = self.ui.input(|i| i.smooth_scroll_delta.y.round() as isize);
            direct = wheel != 0;
            *scroll = scroll.saturating_add_signed(wheel).min(max);
        }
        if max > 0 && !modal {
            direct |= self.scrollbar(&p, body, scroll, max);
        }
        let query = self
            .canvas
            .search
            .as_ref()
            .map_or(String::new(), |search| search.query.clone());
        let searching = !query.is_empty();
        let mut occurrences: Vec<Occurrence> = Vec::new();
        let target = (max - *scroll) as f32;
        let offset = self
            .canvas
            .follow(self.ui.ctx(), target, direct, body.height());
        let start = body.top() - offset;
        let mut y = start;
        for (n, (message, (_, height, parts, sections))) in log.iter().zip(sizes).enumerate() {
            // A part that is out of view still counts as seen.
            let shown: Vec<f32> = (0..parts)
                .map(|part| self.appear(("part", n, part), 0.))
                .collect();
            if y > body.bottom() || y + height < body.top() {
                // Off-screen messages still contribute matches while searching.
                if searching {
                    let mut section_y = y;
                    for (section, shown) in sections.iter().zip(&shown) {
                        let top = section_y + section.gap;
                        section_y = top + section.height;
                        let at = pos2(body.left(), top + 7. * (1. - shown));
                        occurrences.extend(self.section_occurrences(section, at, &query));
                    }
                }
                y += height;
                continue;
            }
            for (part, (section, shown)) in sections.iter().cloned().zip(shown).enumerate() {
                let top = y + section.gap;
                y = top + section.height;
                let at = pos2(body.left(), top + 7. * (1. - shown));
                if searching {
                    occurrences.extend(self.section_occurrences(&section, at, &query));
                }
                if top > body.bottom() || y < body.top() {
                    continue;
                }
                let mut p = p.clone();
                p.multiply_opacity(shown);
                let caret = self.view.busy
                    && n + 1 == log.len()
                    && part + 1 == parts
                    && matches!(message, Message::Agent(_));
                self.section(&p, at, section, (n, part), caret);
            }
        }
        if searching {
            if let Some(search) = self.canvas.search.as_mut() {
                search.total = occurrences.len();
                search.active = search.active.min(search.total.saturating_sub(1));
                search.occurrences = occurrences;
                if search.follow {
                    search.follow = false;
                    if let Some(first) = search
                        .occurrences
                        .get(search.active)
                        .and_then(|occurrence| occurrence.rects.first())
                    {
                        // A one-frame jump of the scroll value; `follow` glides
                        // the viewport there on the following frame.
                        let margin = 8.;
                        let mut desired = *scroll as f32;
                        if first.bottom() > body.bottom() - margin {
                            desired -= first.bottom() - (body.bottom() - margin);
                        }
                        if first.top() < body.top() + margin {
                            desired += (body.top() + margin) - first.top();
                        }
                        *scroll = desired.round().clamp(0., max as f32) as usize;
                    }
                }
            }
            if let Some(search) = self.canvas.search.as_ref() {
                let active = search.active;
                let highlight = p.clone();
                for (index, occurrence) in search.occurrences.iter().enumerate() {
                    let is_active = index == active;
                    for rect in &occurrence.rects {
                        let rect = rect.intersect(highlight.clip_rect());
                        if rect.is_positive() {
                            highlight.rect_filled(
                                rect,
                                2,
                                self.colors
                                    .accent
                                    .gamma_multiply(if is_active { 0.24 } else { 0.13 }),
                            );
                        }
                    }
                }
            }
        }
        if *scroll > 0 {
            self.latest(&p, body, scroll);
        }
    }

    /// Match the query inside the plain text of one rendered section.
    fn section_occurrences(&self, section: &Section, at: Pos2, query: &str) -> Vec<Occurrence> {
        let mut out = Vec::new();
        for piece in &section.pieces {
            if let Piece::Text { at: offset, galley, .. } = piece {
                let origin = at + *offset;
                for range in find_matches(galley.text(), query) {
                    let rects = glyph_rects(galley, range)
                        .into_iter()
                        .map(|rect| rect.translate(origin.to_vec2()))
                        .collect::<Vec<_>>();
                    if !rects.is_empty() {
                        out.push(Occurrence { rects });
                    }
                }
            }
        }
        out
    }

    /// The lightweight Ctrl+F bar in the top-right corner of the transcript.
    pub(super) fn search_bar(&mut self, body: Rect) {
        let Some(search) = self.canvas.search.as_ref() else {
            return;
        };
        let c = self.colors;
        let p = self.p.clone();
        let width = (body.width() * 0.72).clamp(230., 420.).min(body.width());
        let rect = area(body.right() - width, body.top() + 4., width, 34.);
        self.shadow(&p, rect, 9, 0.5);
        shell(&p, rect, 9, c.panel, c.edge);
        let edit = area(rect.left() + 12., rect.top() + 4., width - 118., 26.);
        if search.query.is_empty() {
            label(&p, edit.left_center(), Align2::LEFT_CENTER, "Search…", 14.5, c.muted);
        } else {
            let galley = p.layout_no_wrap(search.query.clone(), FontId::proportional(14.5), c.text);
            let at = pos2(edit.left(), edit.center().y - galley.size().y / 2.);
            emoji::paint(&p, at, galley.clone(), c.text);
            let caret = galley.pos_from_ccursor(CCursor::new(search.cursor));
            let x = (edit.left() + caret.left()).min(edit.right() - 2.);
            let y = edit.top();
            glow(&p, pos2(x, y + 11.), 10., c.accent.gamma_multiply(0.3));
            p.vline(x, y..=y + 20., (1.6, c.accent));
        }
        let counter = if search.total == 0 {
            "0 / 0".to_owned()
        } else {
            format!("{} / {}", search.active + 1, search.total)
        };
        let counter_galley = p.layout_no_wrap(clean(&counter), FontId::proportional(13.), Color::PLACEHOLDER);
        p.galley(
            pos2(
                rect.right() - 8. - counter_galley.size().x,
                rect.center().y - counter_galley.size().y / 2.,
            ),
            counter_galley,
            c.muted,
        );
        fit(
            &p,
            area(rect.left() + 12., rect.bottom() + 2., rect.width() - 24., 18.),
            "Shift+Enter ↑   Enter ↓   Esc close",
            FontId::proportional(12.),
            c.muted,
        );
    }

    /// Returns true while the pointer moves the page.
    fn scrollbar(&mut self, p: &Painter, body: Rect, scroll: &mut usize, max: usize) -> bool {
        let c = self.colors;
        let track = area(body.right() - 12., body.top(), 12., body.height());
        let h = (body.height() * body.height() / (body.height() + max as f32))
            .clamp(28_f32.min(body.height()), body.height());
        let travel = (body.height() - h).max(1.);
        let response = self
            .ui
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
            *scroll =
                (((body.bottom() - at.y - h / 2.) / travel).clamp(0., 1.) * max as f32) as usize;
        }
        let lit = self.ease("scrollbar-hover", response.hovered() || response.dragged());
        let y = body.top() + travel * (max - *scroll) as f32 / max as f32;
        p.rect_filled(
            track.shrink2(vec2(4., 0.)),
            2,
            c.edge.gamma_multiply(0.35 + 0.35 * lit),
        );
        let w = lerp(4.0..=7.0, lit);
        p.rect_filled(
            area(track.center().x - w / 2., y, w, h),
            4,
            mix(c.muted.gamma_multiply(0.6), c.accent, lit),
        );
        response.dragged()
    }

    /// A way back to the newest text for a page that is scrolled up.
    fn latest(&mut self, p: &Painter, body: Rect, scroll: &mut usize) {
        let c = self.colors;
        let shown = self.appear("latest", 0.);
        let mut p = p.clone();
        p.multiply_opacity(shown);
        let rect = Rect::from_center_size(
            pos2(
                body.center().x - 13.,
                body.bottom() - 24. + 8. * (1. - shown),
            ),
            vec2(104., 32.),
        );
        let hit = self.hit("latest", rect);
        let lit = self.ease("latest-hover", hit.hovered());
        self.shadow(&p, rect, 16, 0.6);
        shell(
            &p,
            rect,
            16,
            mix(c.panel, c.accent, 0.12 * lit),
            mix(c.edge, c.accent, 0.3 + 0.5 * lit),
        );
        label(
            &p,
            rect.center(),
            Align2::CENTER_CENTER,
            "↓  Latest",
            14.5,
            mix(c.text, c.accent, lit),
        );
        if hit.clicked() {
            *scroll = 0;
            self.ui.ctx().request_repaint();
        }
    }

    fn section(
        &mut self,
        p: &Painter,
        at: Pos2,
        section: Section,
        id: (usize, usize),
        caret: bool,
    ) {
        let c = self.colors;
        let origin = at.to_vec2();
        let modal = self.layout.focus == PageFocus::Palette;
        let mut end = None;
        for (n, piece) in section.pieces.into_iter().enumerate() {
            match piece {
                Piece::Fill {
                    rect,
                    radius,
                    fill,
                    edge,
                } => {
                    let width: f32 = if edge == Color::TRANSPARENT { 0. } else { 1. };
                    p.rect(
                        rect.translate(origin),
                        radius,
                        fill,
                        Stroke::new(width, edge),
                        StrokeKind::Inside,
                    );
                }
                Piece::Text {
                    at: offset,
                    galley,
                    links,
                    chips,
                } => {
                    let from = at + offset;
                    for (_, run) in runs(&galley, |s| chips.contains(&s)) {
                        let chip = run.translate(from.to_vec2()).expand2(vec2(3.5, 0.5));
                        shell(
                            p,
                            chip,
                            5,
                            c.blue.gamma_multiply(0.10),
                            c.blue.gamma_multiply(0.16),
                        );
                    }
                    let targets = runs(&galley, |s| links.iter().any(|(l, _)| *l == s));
                    for (k, (section, run)) in targets.into_iter().enumerate() {
                        let run = run.translate(from.to_vec2());
                        let line = Stroke::new(1_f32, c.blue.gamma_multiply(0.5));
                        p.hline(run.x_range(), run.bottom() - 1.5, line);
                        if !modal && let Some((_, url)) = links.iter().find(|(l, _)| *l == section)
                        {
                            self.link((id, n, k), p, run, url);
                        }
                    }
                    if let Some(glyph) = galley.rows.iter().rev().find_map(|row| row.glyphs.last())
                    {
                        end = Some(from + cell(glyph).right_center().to_vec2());
                    }
                    emoji::paint(p, from, galley, c.text);
                }
                Piece::Copy { rect, text } => {
                    self.copy((id, n), p, rect.translate(origin), text);
                }
                Piece::Task { at, done } => {
                    let rect = Rect::from_center_size(at + origin, Vec2::splat(15.));
                    if done {
                        p.rect_filled(rect, 4, c.accent);
                        check(p, rect.center(), 3.6, c.base);
                    } else {
                        shell(p, rect, 4, c.panel, c.muted);
                    }
                }
                Piece::Mark(at) => {
                    mark(
                        p,
                        at + origin,
                        8.,
                        c.accent,
                        if caret { self.pulse } else { 0.3 },
                    );
                }
                Piece::State { at, ok, rail } => self.state(p, at + origin, ok, rail),
                Piece::ToolRow { rect, open } => {
                    if !modal {
                        let rect = rect.translate(origin);
                        let clip = rect.intersect(p.clip_rect());
                        if clip.is_positive() {
                            let hit = self.hit(("tool-row", id.0), clip);
                            if hit.hovered() {
                                p.rect_filled(rect, 8, c.accent.gamma_multiply(0.05));
                            }
                            if hit.clicked() {
                                if open {
                                    self.canvas.tool_open.remove(&id.0);
                                } else {
                                    self.canvas.tool_open.insert(id.0);
                                }
                                self.ui.ctx().request_repaint();
                            }
                        }
                    }
                }
                Piece::RawToggle { rect, raw } => {
                    let rect = rect.translate(origin);
                    let clip = rect.intersect(p.clip_rect());
                    if clip.is_positive() {
                        shell(p, rect, 6, c.base.gamma_multiply(0.5), c.edge);
                        let mid = rect.center().x;
                        let left = Rect::from_min_max(rect.min, pos2(mid, rect.max.y));
                        let right = Rect::from_min_max(pos2(mid, rect.min.y), rect.max);
                        let active = if raw { right } else { left };
                        p.rect_filled(active.shrink(1.), 5, c.accent.gamma_multiply(0.18));
                        label(
                            p,
                            left.center(),
                            Align2::CENTER_CENTER,
                            "Diff",
                            12.,
                            if raw { c.muted } else { c.accent },
                        );
                        label(
                            p,
                            right.center(),
                            Align2::CENTER_CENTER,
                            "Raw",
                            12.,
                            if raw { c.accent } else { c.muted },
                        );
                        if !modal {
                            let hit = self.hit(("raw-toggle", id.0), clip);
                            if hit.clicked() {
                                if raw {
                                    self.canvas.proposal_raw.remove(&id.0);
                                } else {
                                    self.canvas.proposal_raw.insert(id.0);
                                }
                                self.ui.ctx().request_repaint();
                            }
                        }
                    }
                }
            }
        }
        if caret && let Some(at) = end {
            let bar = area(at.x + 4., at.y - 9., 3., 18.);
            glow(
                p,
                bar.center(),
                20.,
                c.accent.gamma_multiply(0.2 + 0.25 * self.pulse),
            );
            p.rect_filled(bar, 2, c.accent.gamma_multiply(0.55 + 0.45 * self.pulse));
        }
    }

    fn state(&self, p: &Painter, at: Pos2, ok: Option<bool>, rail: f32) {
        let c = self.colors;
        if rail > 0. {
            p.vline(at.x, at.y - 8. - rail..=at.y - 8., (1.5, c.edge));
        }
        match ok {
            Some(true) => {
                p.circle_filled(at, 8., c.accent.gamma_multiply(0.16));
                check(p, at, 3.4, c.accent);
            }
            Some(false) => {
                p.circle_filled(at, 8., c.error.gamma_multiply(0.20));
                for side in [-1., 1.] {
                    p.line_segment(
                        [at + vec2(-3. * side, -3.), at + vec2(3. * side, 3.)],
                        (1.6, c.error),
                    );
                }
            }
            None if self.view.busy => {
                glow(p, at, 17., c.warning.gamma_multiply(0.22));
                p.circle_stroke(at, 7., (1.8, c.warning.gamma_multiply(0.22)));
                let turn = self.canvas.clock() * 5.;
                let arc = (0..=14).map(|i| at + Vec2::angled(turn + i as f32 * 0.13) * 7.);
                p.add(Shape::line(arc.collect(), Stroke::new(1.8_f32, c.warning)));
            }
            None => {
                p.circle_filled(at, 3., c.muted);
            }
        }
    }

    /// Only a validated public web address opens, and only on a click.
    /// Its parsed host shows prominently first.
    fn link(&self, id: impl std::hash::Hash, p: &Painter, rect: Rect, url: &str) {
        let rect = rect.intersect(p.clip_rect());
        if !rect.is_positive() {
            return;
        }
        let Some((safe_url, host)) = safe_web_url(url) else {
            return;
        };
        let hit = self.hit(("link", id), rect);
        if hit.hovered() {
            p.rect_filled(
                rect.expand2(vec2(3., 1.)),
                4,
                self.colors.blue.gamma_multiply(0.13),
            );
        }
        if hit.clicked() {
            self.ui.ctx().open_url(egui::OpenUrl::new_tab(safe_url));
        }
        hit.on_hover_text(format!("{host}  ·  {}", clean(url)));
    }

    fn copy(&mut self, id: impl std::hash::Hash, p: &Painter, rect: Rect, text: String) {
        let c = self.colors;
        let id = Id::new(("copy", id));
        let clip = rect.intersect(p.clip_rect());
        if !clip.is_positive() {
            return;
        }
        let hit = self.hit(id, clip);
        let lit = self.ease((id, "hover"), hit.hovered());
        let done = self
            .canvas
            .copied
            .is_some_and(|(copied, at)| copied == id && self.canvas.now - at < 1.4);
        p.rect_filled(rect, 6, c.text.gamma_multiply(0.08 * lit));
        label(
            p,
            rect.center(),
            Align2::CENTER_CENTER,
            if done { "Copied" } else { "Copy" },
            13.,
            if done {
                c.accent
            } else {
                mix(c.muted, c.text, lit)
            },
        );
        if hit.clicked() {
            self.ui.ctx().copy_text(text);
            self.canvas.copied = Some((id, self.canvas.now));
            self.ui
                .ctx()
                .request_repaint_after(Duration::from_millis(1450));
        }
    }
}

fn check(p: &Painter, at: Pos2, size: f32, tint: Color) {
    let points = [(-1., 0.05), (-0.25, 0.8), (1.05, -0.75)].map(|(x, y)| at + vec2(x, y) * size);
    p.add(Shape::line(points.to_vec(), Stroke::new(1.8_f32, tint)));
}

/// Validate a Markdown link before opening it in the system browser.
/// Rejects non-HTTP(S) schemes, embedded credentials, control characters,
/// whitespace, loopback, link-local, unspecified, and private-network targets.
pub(in crate::native::screen::window) fn safe_web_url(raw: &str) -> Option<(String, String)> {
    if raw.is_empty() || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let parsed = url::Url::parse(raw).ok()?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let host = parsed.host()?;
    let display = match host {
        url::Host::Domain(domain) => {
            let lower = domain.to_ascii_lowercase();
            let trimmed = lower.trim_end_matches('.');
            if trimmed.is_empty() || trimmed == "localhost" || trimmed.ends_with(".localhost") {
                return None;
            }
            domain.to_owned()
        }
        url::Host::Ipv4(ip) => {
            if ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_multicast()
                || ip.is_documentation()
            {
                return None;
            }
            ip.to_string()
        }
        url::Host::Ipv6(ip) => {
            if ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.to_ipv4_mapped().is_some_and(|v4| {
                    v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
                })
            {
                return None;
            }
            ip.to_string()
        }
    };
    Some((parsed.into(), display))
}

#[cfg(test)]
mod link_tests {
    use super::safe_web_url;

    #[test]
    fn safe_web_url_allows_public_https_and_rejects_deceptive_or_local_urls() {
        assert_eq!(
            safe_web_url("https://example.com/docs?q=1"),
            Some((
                "https://example.com/docs?q=1".into(),
                "example.com".into()
            ))
        );
        for blocked in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://trusted.com@evil.com/path",
            "https://user:pass@example.com/",
            "http://localhost:8080/admin",
            "http://sub.localhost./",
            "http://127.0.0.1:3000/",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/",
            "http://172.16.0.1/",
            "http://192.168.1.1/",
            "http://0.0.0.0/",
            "http://[::1]:8080/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "https://example.com/\nfoo",
            "https://example.com/with space",
        ] {
            assert_eq!(safe_web_url(blocked), None, "should reject {blocked}");
        }
    }
}
