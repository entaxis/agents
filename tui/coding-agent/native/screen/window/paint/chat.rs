use super::*;
use egui::text::CCursor;

impl Page<'_> {
    pub(super) fn welcome(&mut self, body: Rect) {
        let c = self.colors;
        let p = self.p.with_clip_rect(body);
        let full = body.height() >= 235.;
        let mid = body.center() - vec2(0., if full { 4. } else { 40. });
        let small = body.width() < 575.;
        if full {
            glow(
                &p,
                mid - vec2(0., 72.),
                220.,
                c.accent.gamma_multiply(0.055),
            );
            mark(&p, mid - vec2(0., 74.), 26., c.accent, self.pulse);
            self.ui
                .ctx()
                .request_repaint_after(Duration::from_millis(50));
        }
        let title_size = (body.width() / 14.).min(32.);
        label(
            &p,
            mid,
            Align2::CENTER_CENTER,
            &self.layout.greeting,
            title_size,
            c.text,
        );
        let total = body.width().min(645.);
        let width = total / self.layout.welcome.len() as f32;
        for (i, item) in self.layout.welcome.iter().enumerate() {
            let rect = area(
                mid.x - total / 2. + width * i as f32 + 5.,
                mid.y + 38.,
                width - 10.,
                74.,
            );
            let hit = self.hit(("welcome", i), rect);
            let tint = if hit.hovered() { c.accent } else { c.edge };
            shell(&p, rect, 13, c.panel, tint);
            let at = rect.left_top() + vec2(if small { 10. } else { 17. }, 23.);
            p.text(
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
                if small { 13. } else { 15. },
                c.text,
            );
            if !small {
                p.arrow(
                    rect.right_top() + vec2(-28., 28.),
                    vec2(9., -9.),
                    (1.4, if hit.hovered() { tint } else { c.muted }),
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
        let count = self
            .layout
            .menu_rows
            .min((available / row_h).floor().max(1.) as usize);
        let start = (selected + 1).saturating_sub(count);
        let top = body.bottom() - count as f32 * row_h;
        if !palette {
            shell(
                &self.p,
                area(
                    body.left(),
                    top - 7.,
                    body.width(),
                    count as f32 * row_h + 14.,
                ),
                13,
                c.panel,
                c.edge,
            );
        }
        for (index, item) in self.view.menu.iter().enumerate().skip(start).take(count) {
            let rect = area(
                body.left() + 6.,
                top + (index - start) as f32 * row_h,
                body.width() - 12.,
                row_h - 2.,
            );
            let r = self.hit(("option", index), rect);
            let chosen = index == selected;
            if chosen || r.hovered() {
                self.p.rect_filled(
                    rect,
                    8,
                    c.accent.gamma_multiply(if chosen { 0.14 } else { 0.07 }),
                );
            }
            let mut x = rect.left() + 16.;
            if palette && let Some(theme) = Theme::parse(item) {
                let swatch = Palette::new(theme);
                self.p
                    .circle_filled(pos2(x, rect.center().y), 6., swatch.accent);
                x += 22.;
            }
            let color = if chosen { c.accent } else { c.text };
            if chosen {
                self.p.rect_filled(
                    area(rect.left() + 2., rect.top() + 7., 3., rect.height() - 14.),
                    2,
                    color,
                );
            }
            fit(
                &self.p,
                area(x, rect.top(), rect.right() - x - 12., rect.height()),
                &describe(item),
                15.,
                color,
            );
            if r.clicked() {
                self.canvas
                    .move_to(selected, index, KeyCode::Up, KeyCode::Down);
                self.canvas.press(KeyCode::Enter);
            }
        }
        body.max.y = top - 14.;
    }

    pub(super) fn composer(&mut self, body: &mut Rect) {
        let p = &self.p;
        let c = self.colors;
        let view = self.view;
        let palette = self.layout.focus == PageFocus::Palette;
        let review = self.layout.focus == PageFocus::Review;
        let editor_width = (body.width() - if review { 314. } else { 140. }).max(40.);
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
                job.append(
                    &clean(text),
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
        let pulse = if view.busy {
            0.3 + self.pulse * 0.4
        } else {
            0.34
        };
        let border = if view.busy { c.warning } else { c.accent };
        shell(p, rect, 16, c.panel, border.gamma_multiply(pulse));
        let draft_area = area(rect.left() + 19., rect.top() + 14., editor_width, height);
        let origin = draft_area.min - vec2(0., (caret.bottom() - height).max(0.));
        let clip = p.with_clip_rect(draft_area.expand(1.));
        if !view.busy && !palette {
            let hit = self
                .ui
                .interact(draft_area, Id::new("editor"), Sense::CLICK)
                .on_hover_cursor(CursorIcon::Text);
            if hit.clicked()
                && let Some(at) = hit.interact_pointer_pos()
            {
                let len = view.draft.chars().count();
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
            let x = origin.x + caret.left();
            let y = origin.y + caret.top() + 2.;
            clip.vline(x, y..=y + 20., (1.7, c.accent));
        }
        clip.galley(origin, draft, c.text);
        let sent = area(rect.right() - 98., rect.top() + 12., 85., 40.);
        if !palette && self.button(sent, &self.layout.primary, !review) {
            self.canvas.action(self.layout.primary.action);
        }
        let mut x = sent.left();
        for choice in self.layout.decisions.iter().rev() {
            let allow = choice.action == ScreenAction::Approve;
            let w = if allow { 108. } else { 68. };
            x -= w + 4.;
            if self.button(area(x, sent.top(), w, sent.height()), choice, allow) {
                self.canvas.action(choice.action);
            }
        }
        let meta = area(
            rect.left() + 19.,
            rect.bottom() - 30.,
            rect.width() - 230.,
            20.,
        );
        fit(p, meta, &view.access(), 13., c.muted);
        label(
            p,
            pos2(sent.left() - 14., meta.center().y),
            Align2::RIGHT_CENTER,
            view.usage,
            13.,
            c.muted,
        );
        body.max.y = rect.top() - 16.;
        if !view.status.is_empty() && !palette {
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
                FontId::proportional(15.),
                tint,
                (body.width() - 34.).max(1.),
            );
            body.max.y -= galley.size().y;
            if view.busy {
                let dot = body.left_bottom() + vec2(10., 10.);
                glow(p, dot, 15., tint.gamma_multiply(0.35));
                p.circle_filled(dot, 3. + self.pulse, tint);
            }
            p.galley(
                body.left_bottom() + vec2(if view.busy { 24. } else { 0. }, 0.),
                galley,
                tint,
            );
            body.max.y -= 13.;
        }
    }
}
