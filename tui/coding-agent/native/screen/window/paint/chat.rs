use super::*;
use egui::text::CCursor;

impl Page<'_> {
    pub(super) fn welcome(&mut self, body: Rect, focus: Pos2) {
        let c = self.colors;
        let p = self.p.with_clip_rect(body);
        let full = body.height() >= 235.;
        let mid = if full {
            focus + vec2(0., 78.)
        } else {
            body.center() - vec2(0., 40.)
        };
        let small = body.width() < 575.;
        if full {
            let shown = self.appear("mark", 0.);
            let mut p = p.clone();
            p.multiply_opacity(shown);
            mark(&p, focus, 21. + 5. * shown, c.accent, self.pulse);
        }
        let title_size = (body.width() / 14.).min(33.);
        let shown = self.appear("greeting", 0.05);
        let mut top = p.clone();
        top.multiply_opacity(shown);
        write(
            &top,
            mid + vec2(0., 8. * (1. - shown)),
            Align2::CENTER_CENTER,
            &self.layout.greeting,
            self.strong(title_size),
            c.text,
        );
        let total = body.width().min(645.);
        let width = total / self.layout.welcome.len() as f32;
        for i in 0..self.layout.welcome.len() {
            let shown = self.appear(("welcome-card", i), 0.10 + 0.05 * i as f32);
            let item = &self.layout.welcome[i];
            let rect = area(
                mid.x - total / 2. + width * i as f32 + 5.,
                mid.y + 38.,
                width - 10.,
                74.,
            );
            let hit = self.hit(("welcome", i), rect);
            self.canvas.part(&item.command, rect);
            let lit = self.ease(("welcome-hover", i), hit.hovered());
            let rect = rect.translate(vec2(0., 10. * (1. - shown) - 2. * lit));
            let mut p = p.clone();
            p.multiply_opacity(shown);
            self.shadow(&p, rect, 13, 0.25 + 0.75 * lit);
            shell(
                &p,
                rect,
                13,
                mix(c.panel, c.accent, 0.07 * lit),
                mix(c.edge, c.accent, lit),
            );
            let at = rect.left_top() + vec2(if small { 10. } else { 17. }, 23.);
            write(
                &p,
                at,
                Align2::LEFT_CENTER,
                &item.command,
                FontId::monospace(15.),
                c.accent,
            );
            fit(
                &p,
                area(at.x, at.y + 14., rect.right() - at.x - 6., 25.),
                &item.label,
                FontId::proportional(if small { 13.5 } else { 15.5 }),
                c.text,
            );
            if !small {
                p.arrow(
                    rect.right_top() + vec2(-28. + 2. * lit, 28. - 2. * lit),
                    vec2(9., -9.),
                    (1.4, mix(c.muted, c.accent, lit)),
                );
            }
            if hit.clicked() {
                self.canvas
                    .events
                    .push_back(Event::Paste(item.command.clone()));
                self.canvas.press(KeyCode::Enter);
            }
        }
    }

    pub(super) fn menu(&mut self, body: &mut Rect) {
        let c = self.colors;
        let palette = self.layout.focus == PageFocus::Palette;
        let selected = self.view.theme_picker.unwrap_or(self.view.selected);
        let row_h = if palette { 39. } else { 34. };
        let available = if palette {
            body.height()
        } else {
            body.height() - 24.
        };
        let room = (available / row_h).floor().max(1.) as usize;
        let rows = self.layout.menu_rows.min(room);
        let page = options(self.view, &self.layout, rows);
        let start = page.first;
        let count = page.shown + usize::from(page.more.is_some());
        let top = body.bottom() - count as f32 * row_h;
        if !palette {
            let card = area(
                body.left(),
                top - 7.,
                body.width(),
                count as f32 * row_h + 14.,
            );
            self.shadow(&self.p, card, 13, 0.8);
            shell(&self.p, card, 13, c.panel, c.edge);
        }
        // One bar moves between the options.
        let shift = self.glide(
            ("option-bar", palette),
            selected.saturating_sub(start) as f32,
            0.07,
        );
        let bar = area(
            body.left() + 6.,
            top + shift * row_h,
            body.width() - 12.,
            row_h - 2.,
        );
        self.p.rect_filled(bar, 8, c.accent.gamma_multiply(0.14));
        self.p.rect_filled(
            area(bar.left() + 2., bar.top() + 7., 3., bar.height() - 14.),
            2,
            c.accent,
        );
        for (index, item) in self
            .view
            .menu
            .iter()
            .enumerate()
            .skip(start)
            .take(page.shown)
        {
            let rect = area(
                body.left() + 6.,
                top + (index - start) as f32 * row_h,
                body.width() - 12.,
                row_h - 2.,
            );
            let r = self.hit(("option", index), rect);
            self.canvas.part(item, rect);
            let chosen = index == selected;
            let lit = self.ease(("option-hover", index), r.hovered() && !chosen);
            self.p
                .rect_filled(rect, 8, c.accent.gamma_multiply(0.07 * lit));
            let mut x = rect.left() + 16.;
            if palette && let Some(theme) = Theme::parse(item) {
                let swatch = Palette::new(theme);
                for (n, tint) in [swatch.base, swatch.accent, swatch.blue]
                    .into_iter()
                    .enumerate()
                {
                    self.p.circle(
                        pos2(x + 9. * n as f32, rect.center().y),
                        6.,
                        tint,
                        (1., swatch.edge),
                    );
                }
                x += 38.;
            }
            for (column, text) in [0., 104., 270.].into_iter().zip(describe(item)) {
                let room = rect.right() - x - column - 12.;
                fit(
                    &self.p,
                    area(x + column, rect.top(), room, rect.height()),
                    &text,
                    FontId::proportional(15.5),
                    if chosen { c.accent } else { c.text },
                );
            }
            if r.clicked() {
                self.canvas
                    .move_to(selected, index, KeyCode::Up, KeyCode::Down);
                self.canvas.press(KeyCode::Enter);
            }
        }
        if let Some(more) = &page.more {
            let rect = area(
                body.left() + 22.,
                top + page.shown as f32 * row_h,
                body.width() - 40.,
                row_h - 2.,
            );
            fit(&self.p, rect, more, FontId::proportional(13.5), c.muted);
        }
        body.max.y = top - 14.;
    }

    /// Text with a light that passes over it from left to right.
    pub(super) fn shimmer(&self, p: &Painter, at: Pos2, galley: Arc<Galley>, tint: Color) {
        let c = self.colors;
        let size = galley.size();
        if self.canvas.still {
            p.galley(at, galley, tint);
            return;
        }
        p.galley(at, galley.clone(), mix(tint, c.muted, 0.35));
        let band = 74.;
        let reach = size.x + band * 2.;
        let x = at.x - band + (self.canvas.clock() * 170.) % reach.max(260.);
        for (half, power) in [(1., 0.25), (0.66, 0.35), (0.33, 0.5)] {
            let half = band * half / 2.;
            let clip = Rect::from_x_y_ranges(x - half..=x + half, at.y..=at.y + size.y);
            p.with_clip_rect(p.clip_rect().intersect(clip))
                .galley_with_override_text_color(
                    at,
                    galley.clone(),
                    mix(tint, c.text, 0.75).gamma_multiply(power),
                );
        }
    }

    /// Returns the place of the way back to the newest text. It stands beside
    /// the status, or takes some height from the page, so that no text lies
    /// under it.
    pub(super) fn composer(&mut self, body: &mut Rect, scrolled: bool) -> Option<(Rect, usize)> {
        let p = self.p.clone();
        let c = self.colors;
        let view = self.view;
        let palette = self.layout.focus == PageFocus::Palette;
        let review = self.layout.focus == PageFocus::Review;
        let record = self.record_width();
        // The way back from a sub-agent has a longer name than the others.
        let back = self.layout.primary.action == ScreenAction::Back;
        let sent_width = if back { 140. } else { 85. };
        let buttons = if review { 314. } else { 55. + sent_width };
        let editor_width = (body.width() - buttons - record).max(40.);
        let mut job = LayoutJob::default();
        job.wrap.max_width = editor_width;
        let ghost = if view.draft.is_empty() {
            self.layout.placeholder.as_str()
        } else if view.cursor == view.draft.chars().count() {
            view.ghost
        } else {
            ""
        };
        for (text, tone) in [(view.draft, c.text), (ghost, c.muted)] {
            if !text.is_empty() {
                emoji::append(
                    &p,
                    &mut job,
                    text,
                    0.,
                    TextFormat {
                        font_id: FontId::proportional(17.),
                        color: tone,
                        line_height: Some(24.),
                        ..Default::default()
                    },
                );
            }
        }
        let draft = p.layout_job(job);
        let caret = draft.pos_from_ccursor(CCursor::new(view.cursor));
        let height = draft
            .size()
            .y
            .clamp(24., (self.layout.draft_limit as f32 * 24.).max(24.));
        let rect = area(
            body.left(),
            body.bottom() - height - 60.,
            body.width(),
            height + 60.,
        );
        self.shadow(&p, rect, 16, 0.7);
        let border = if view.busy { c.warning } else { c.accent };
        let typing = self.ease("typing", !view.busy && !view.draft.is_empty());
        shell(
            &p,
            rect,
            16,
            mix(c.panel, c.base, 0.12),
            mix(c.edge, border, 0.35 + 0.45 * typing),
        );
        let live = self.glide("beam", f32::from(u8::from(view.busy)), 0.35);
        if live > 0. {
            self.beam(
                &p,
                rect,
                16.,
                if review { c.warning } else { c.accent },
                1.,
                live,
            );
        }
        let draft_area = area(rect.left() + 19., rect.top() + 14., editor_width, height);
        let origin = draft_area.min - vec2(0., (caret.bottom() - height).max(0.));
        let clip = p.with_clip_rect(draft_area.expand(3.));
        if !palette {
            let hit = self
                .ui
                .interact(draft_area, Id::new("editor"), Sense::CLICK | Sense::DRAG)
                .on_hover_cursor(CursorIcon::Text);
            let len = view.draft.chars().count();
            self.canvas.part("editor", draft_area);
            if hit.double_clicked()
                && let Some(at) = hit.interact_pointer_pos()
            {
                let idx = draft.cursor_from_pos(at - origin).ccursor.index.min(len);
                let chars: Vec<char> = view.draft.chars().collect();
                let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
                let mut start = idx;
                while start > 0 && is_word(chars[start - 1]) {
                    start -= 1;
                }
                let mut end = idx;
                while end < chars.len() && is_word(chars[end]) {
                    end += 1;
                }
                self.canvas.draft_pick = (start < end).then_some((start, end));
                self.canvas.pick_anchor = Some(start);
            } else if hit.drag_started()
                && let Some(at) = hit.interact_pointer_pos()
            {
                let idx = draft.cursor_from_pos(at - origin).ccursor.index.min(len);
                self.canvas.pick_anchor = Some(idx);
                self.canvas.draft_pick = None;
            } else if hit.dragged()
                && let Some(anchor) = self.canvas.pick_anchor
                && let Some(at) = hit.interact_pointer_pos()
            {
                let idx = draft.cursor_from_pos(at - origin).ccursor.index.min(len);
                let (lo, hi) = (anchor.min(idx), anchor.max(idx));
                self.canvas.draft_pick = (lo < hi).then_some((lo, hi));
            } else if hit.clicked()
                && let Some(at) = hit.interact_pointer_pos()
            {
                self.canvas.draft_pick = None;
                self.canvas.pick_anchor = None;
                let to = draft.cursor_from_pos(at - origin).ccursor.index.min(len);
                let mut from = view.cursor;
                if to < from.abs_diff(to) {
                    self.canvas.press(KeyCode::Home);
                    from = 0;
                }
                if len - to < from.abs_diff(to) {
                    self.canvas.press(KeyCode::End);
                    from = len;
                }
                self.canvas.move_to(from, to, KeyCode::Left, KeyCode::Right);
            }
            if let Some((start, end)) = self.canvas.draft_pick {
                let (start, end) = (start.min(len), end.min(len));
                if start < end {
                    if self.canvas.pending_copy {
                        self.canvas.pending_copy = false;
                        let selected: String =
                            view.draft.chars().skip(start).take(end - start).collect();
                        self.ui.ctx().copy_text(selected);
                    }
                    for r in char_rects(&draft, start, end) {
                        clip.rect_filled(
                            r.translate(origin.to_vec2()),
                            2,
                            c.accent.gamma_multiply(0.24),
                        );
                    }
                } else {
                    self.canvas.draft_pick = None;
                }
            }
            self.canvas.pending_copy = false;
            // Left of a placeholder, not on its first letter.
            let lead = if view.draft.is_empty() { 3. } else { 1. };
            let x = origin.x + self.glide("caret-x", caret.left(), 0.05) - lead;
            let y = origin.y + self.glide("caret-y", caret.top(), 0.05) + 2.;
            glow(&clip, pos2(x, y + 10.), 13., c.accent.gamma_multiply(0.30));
            clip.vline(x, y..=y + 20., (1.8, c.accent));
        }
        emoji::paint(&clip, origin, draft, c.text);
        let left = rect.right() - 13. - sent_width;
        let sent = area(left, rect.top() + 12., sent_width, 40.);
        let primary = &self.layout.primary;
        let pressed = if review {
            self.choice(sent, primary)
        } else {
            !palette && self.button(sent, primary)
        };
        if pressed {
            self.canvas.action(primary.action);
        }
        let mut x = sent.left();
        for choice in self.layout.decisions.iter().rev() {
            let allow = choice.action == ScreenAction::Approve;
            let w = if allow { 108. } else { 68. };
            x -= w + 4.;
            if self.choice(area(x, sent.top(), w, sent.height()), choice) {
                self.canvas.action(choice.action);
            }
        }
        self.record(area(x - record, sent.top(), record - 4., sent.height()));
        let meta = area(
            rect.left() + 19.,
            rect.bottom() - 30.,
            rect.width() - 230.,
            20.,
        );
        fit(
            &p,
            meta,
            &view.access(),
            FontId::proportional(13.5),
            c.muted,
        );
        label(
            &p,
            pos2(sent.right() - 6., meta.center().y),
            Align2::RIGHT_CENTER,
            view.usage,
            13.5,
            c.muted,
        );
        body.max.y = rect.top() - 16.;
        // A narrow page leaves out the key of the way back.
        let way = if body.width() < 620. { 96. } else { 160. };
        let mut taken = 0;
        if view.status.is_empty() || palette {
            if scrolled {
                taken = 24;
                body.max.y -= taken as f32;
            }
        } else {
            let status = if view.busy
                && let Some(a) = view.activity
            {
                format!("{}  ·  {}", duration(a.elapsed()), view.status)
            } else {
                view.status.into()
            };
            let tint = if view.busy { c.warning } else { c.muted };
            let galley = p.layout(
                clean(&status),
                FontId::proportional(15.5),
                Color::PLACEHOLDER,
                (body.width() - if scrolled { way + 46. } else { 34. }).max(1.),
            );
            body.max.y -= galley.size().y;
            if view.busy {
                let dot = body.left_bottom() + vec2(13., 10.);
                glow(&p, dot, 15., tint.gamma_multiply(0.35));
                p.circle_filled(dot, 3. + self.pulse, tint);
                self.shimmer(&p, body.left_bottom() + vec2(36., 0.), galley, tint);
            } else {
                p.galley(body.left_bottom(), galley, tint);
            }
            body.max.y -= 13.;
        }
        let back = area(rect.right() - way, rect.top() - 38., way, 26.);
        scrolled.then_some((back, taken))
    }
}
