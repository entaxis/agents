use super::*;

/// The height of one row of text in a card.
const ROW: f32 = 19.;

impl Page<'_> {
    pub(super) fn sessions(&mut self, body: Rect) {
        let c = self.colors;
        let clip = self.p.clip_rect().intersect(body.expand2(vec2(30., 2.)));
        let p = self.p.with_clip_rect(clip);
        let sessions = self.view.sessions.unwrap_or_default();
        let selected = self.view.selected;
        let palette = self.layout.focus == PageFocus::Palette;
        fit(
            &p,
            area(body.left(), body.top(), body.width() - 210., 25.),
            &self.view.access(),
            FontId::proportional(15.5),
            c.muted,
        );
        label(
            &p,
            body.right_top() + vec2(0., 12.),
            Align2::RIGHT_CENTER,
            &overview::spent(sessions, self.layout.compact),
            14.5,
            c.muted,
        );
        let room = body.height() - 35.;
        let most = overview::cards((room / ROW) as usize, 6, sessions.len());
        let tall = most > 1 || body.height() >= 410.;
        let h = if tall { 102. + ROW } else { 92. };
        // Cards with more than one row of text share the page and all fit.
        let first = if most > 1 {
            0
        } else {
            (selected + 1).saturating_sub((room / h).floor().max(1.) as usize)
        };
        let mono = FontId::monospace(13.5);
        let glyph = self.ui.fonts(|f| f.glyph_width(&mono, 'n'));
        let cols = ((body.width() - 88.) / glyph) as usize;
        if !palette {
            let wheel = self.ui.input(|i| i.raw_scroll_delta.y);
            if wheel > 0. && selected > 0 {
                self.canvas.press(KeyCode::Up);
            }
            if wheel < 0. && selected + 1 < sessions.len() {
                self.canvas.press(KeyCode::Down);
            }
        }
        let slide = self.glide("board-top", first as f32, 0.12);
        let mut top = body.top() + 35. - slide * h;
        for (i, s) in sessions.iter().enumerate() {
            let text = if tall { s.text(cols, most) } else { Vec::new() };
            let size = if tall {
                90. + text.len() as f32 * ROW
            } else {
                80.
            };
            let size = self.glide(("card-size", i), size, 0.18);
            let rect = area(body.left(), top, body.width(), size);
            top += size + 12.;
            let inside = rect.bottom() >= body.top() + 30. && rect.bottom() <= body.bottom() + 4.;
            if most == 1 && !inside {
                continue;
            }
            let order = i.saturating_sub(first) as f32;
            let shown = self.appear(("session-card", i), 0.035 * order);
            let mut p = p.clone();
            p.multiply_opacity(shown);
            let hit = self.hit(("session", i), rect);
            if !palette {
                self.canvas.part(&format!("Chat {}", i + 1), rect);
            }
            let chosen = i == selected;
            let lit = self.ease(("session-hover", i), hit.hovered());
            let pick = self.ease(("session-pick", i), chosen);
            let rect = rect.translate(vec2(0., 12. * (1. - shown) - 1.5 * lit));
            self.shadow(&p, rect, 14, 0.15 + 0.55 * lit.max(pick));
            shell(
                &p,
                rect,
                14,
                mix(c.panel, c.accent, 0.05 * pick + 0.03 * lit),
                mix(mix(c.edge, c.muted, 0.6 * lit), c.accent, pick),
            );
            let need = match s.need {
                Need::None => None,
                Need::Reply => Some(c.accent),
                Need::Failure => Some(c.error),
                Need::Approval => Some(c.warning),
            };
            if s.activity.running() {
                self.beam(&p, rect, 14., c.warning, 0.9, 0.85);
            }
            let marker = rect.left_top() + vec2(32., 29.);
            p.circle_filled(marker, 17., c.accent.gamma_multiply(0.07 + 0.09 * pick));
            if s.activity.running() {
                glow(
                    &p,
                    marker,
                    30.,
                    c.warning.gamma_multiply(0.14 + 0.24 * self.pulse),
                );
                let turn = self.canvas.clock() * 3.4;
                let arc = (0..=20).map(|n| marker + Vec2::angled(turn + n as f32 * 0.11) * 17.);
                p.add(Shape::line(arc.collect(), Stroke::new(1.8_f32, c.warning)));
            }
            write(
                &p,
                marker,
                Align2::CENTER_CENTER,
                &format!("{:02}", i + 1),
                self.strong(14.5),
                mix(c.muted, c.accent, pick),
            );
            if let Some(tint) = need {
                let dot = marker + vec2(12., -12.);
                glow(&p, dot, 14., tint.gamma_multiply(0.4));
                p.circle_filled(dot, 4.5, tint);
            }
            let at = rect.left_top() + vec2(64., 11.);
            fit(
                &p,
                area(at.x, at.y, rect.width() - 210., 26.),
                s.title(),
                self.strong(18.),
                c.text,
            );
            let current = if s.active { "  ·  current" } else { "" };
            fit(
                &p,
                area(at.x, at.y + 28., rect.width() - 230., 20.),
                &format!("{}  ·  {}{current}", s.agent, s.model),
                FontId::proportional(14.5),
                c.blue,
            );
            if tall {
                // While a card grows, its text stays inside.
                let clip = rect.with_max_y(rect.bottom() - 16.);
                let page = p.with_clip_rect(p.clip_rect().intersect(clip));
                for (n, (row, strength)) in text.iter().enumerate() {
                    let mut job = LayoutJob::default();
                    for run in row.0.chunk_by(|a, b| a.1 == b.1) {
                        let part: String = run.iter().map(|(ch, _)| ch).collect();
                        let format = TextFormat {
                            font_id: mono.clone(),
                            color: c.ink(run[0].1),
                            ..Default::default()
                        };
                        emoji::append(&p, &mut job, &part, 0., format);
                    }
                    let mut page = page.clone();
                    page.multiply_opacity(0.85 * strength);
                    let place = pos2(at.x, at.y + 55. + n as f32 * ROW);
                    emoji::paint(&page, place, page.layout_job(job), c.text);
                }
                let track = area(at.x, rect.bottom() - 13., rect.right() - at.x - 20., 4.);
                self.lane(&p, track, s.activity);
            }
            let state = rect.right_top() + vec2(-20., 25.);
            label(
                &p,
                state,
                Align2::RIGHT_CENTER,
                s.activity.label(),
                14.5,
                phase(s.activity, c),
            );
            label(
                &p,
                state + vec2(0., 24.),
                Align2::RIGHT_CENTER,
                &price(s.spent),
                13.5,
                c.muted,
            );
            let mut cancelled = false;
            if s.activity.running() && !palette {
                let cancel_rect = area(rect.right() - 84., rect.bottom() - 36., 66., 22.);
                let cancel_hit = self.hit(("session-cancel", i), cancel_rect);
                let cancel_lit = self.ease(("session-cancel-hover", i), cancel_hit.hovered());
                shell(
                    &p,
                    cancel_rect,
                    6,
                    c.warning.gamma_multiply(0.12 + 0.14 * cancel_lit),
                    c.warning.gamma_multiply(0.45 + 0.4 * cancel_lit),
                );
                label(
                    &p,
                    cancel_rect.center(),
                    Align2::CENTER_CENTER,
                    "Cancel",
                    12.5,
                    c.warning,
                );
                if cancel_hit.clicked() {
                    self.canvas.move_to(selected, i, KeyCode::Up, KeyCode::Down);
                    self.canvas.press(KeyCode::Char('x'));
                    cancelled = true;
                }
            }
            if !cancelled && hit.clicked() && !palette {
                self.canvas.move_to(selected, i, KeyCode::Up, KeyCode::Down);
                self.canvas.action(self.layout.primary.action);
            }
        }
    }

    /// One step on the time of the turn. Its text has a color of its own.
    fn span(&self, p: &Painter, track: Rect, step: &Step, now: Duration) {
        let c = self.colors;
        let place = |at: Duration| {
            let part = at.as_secs_f32() / now.as_secs_f32().max(0.001);
            track.left() + track.width() * part.min(1.)
        };
        let bar = |from: Duration, to: Duration, tint: Color| {
            let from = place(from).min(track.right() - 2.);
            let to = place(to).max(from + 2.);
            let rect = Rect::from_x_y_ranges(from..=to, track.y_range());
            p.rect_filled(rect, (track.height() / 2.) as u8, tint);
        };
        let end = step.end.unwrap_or(now);
        bar(
            step.start,
            step.text.unwrap_or(end),
            c.ink(overview::tone(step)),
        );
        if let Some(text) = step.text {
            bar(text, end, c.accent);
        }
    }

    /// All steps of the turn on one track.
    fn lane(&self, p: &Painter, track: Rect, a: &Activity) {
        let c = self.colors;
        let radius = (track.height() / 2.) as u8;
        p.rect_filled(track, radius, c.edge.gamma_multiply(0.55));
        for step in &a.steps {
            self.span(p, track, step, a.elapsed());
        }
        if a.running() {
            glow(
                p,
                track.right_center(),
                10.,
                c.warning.gamma_multiply(0.4 + 0.4 * self.pulse),
            );
            p.circle_filled(track.right_center(), track.height() * 0.7, c.warning);
        }
    }

    pub(super) fn compact_activity(&self, body: &mut Rect) {
        let Some(a) = self.view.activity else {
            return;
        };
        let p = &self.p;
        let c = self.colors;
        let rect = area(body.left(), body.top(), body.width(), 66.);
        shell(p, rect, 11, c.panel.gamma_multiply(0.92), c.edge);
        let inner = rect.shrink2(vec2(14., 6.));
        let title = format!(
            "Activity   ·   {}   ·   {}",
            a.label(),
            duration(a.elapsed())
        );
        fit(
            p,
            area(inner.left(), inner.top(), inner.width() - 140., 23.),
            &title,
            FontId::proportional(15.5),
            phase(a, c),
        );
        label(
            p,
            inner.right_top() + vec2(0., 12.),
            Align2::RIGHT_CENTER,
            &overview::tokens(a),
            13.5,
            c.text,
        );
        let values = overview::metrics(a);
        let detail = values
            .iter()
            .take(3)
            .map(|(k, v)| format!("{k}  {v}"))
            .collect::<Vec<_>>()
            .join("      ");
        fit(
            p,
            area(inner.left(), inner.top() + 24., inner.width(), 21.),
            &detail,
            FontId::proportional(13.5),
            c.muted,
        );
        self.lane(
            p,
            area(inner.left(), rect.bottom() - 11., inner.width(), 4.),
            a,
        );
        body.min.y += 78.;
    }

    pub(super) fn activity(&mut self, rect: Rect) {
        let Some(a) = self.view.activity else {
            return;
        };
        let c = self.colors;
        self.shadow(&self.p, rect, 15, 0.4);
        let p = self.p.with_clip_rect(rect);
        shell(&p, rect, 15, c.panel.gamma_multiply(0.94), c.edge);
        let inner = rect.shrink(18.);
        let x = inner.left();
        let end = inner.right();
        let width = inner.width();
        let title = |y: f32, text: &str| {
            write(
                &p,
                pos2(x, y),
                Align2::LEFT_CENTER,
                text,
                self.strong(17.),
                c.text,
            );
        };
        let mut y = inner.top() + 10.;
        title(y, &overview::heading(self.view));
        write(
            &p,
            pos2(end, y),
            Align2::RIGHT_CENTER,
            &duration(a.elapsed()),
            FontId::monospace(14.5),
            c.muted,
        );
        y += 33.;
        let color = phase(a, c);
        if a.running() {
            glow(&p, pos2(x + 5., y), 18., color.gamma_multiply(0.3));
        }
        let beat = if a.running() { self.pulse } else { 0. };
        p.circle_filled(pos2(x + 5., y), 4. + beat, color);
        let state = p.layout_no_wrap(
            clean(a.label()),
            FontId::proportional(15.5),
            Color::PLACEHOLDER,
        );
        let at = pos2(x + 19., y - state.size().y / 2.);
        if a.running() {
            self.shimmer(&p, at, state, color);
        } else {
            p.galley(at, state, color);
        }
        y += 23.;
        self.lane(&p, area(x, y, width, 8.), a);
        y += 23.;
        let mut key = x;
        let waits = a.steps.iter().any(|step| step.kind == Kind::Wait);
        let legend = [
            ("Model", c.blue),
            ("Text", c.accent),
            ("Tools", c.warning),
            ("You", c.muted),
        ];
        for (name, tint) in legend.into_iter().take(if waits { 4 } else { 3 }) {
            p.circle_filled(pos2(key + 4., y), 3.5, tint);
            let text = write(
                &p,
                pos2(key + 13., y),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(13.),
                c.muted,
            );
            key = text.right() + 16.;
        }
        let pair = |y: &mut f32, name: &str, value: &str| {
            *y += 25.;
            let at = pos2(end, *y);
            let font = FontId::proportional(14.5);
            let value = write(&p, at, Align2::RIGHT_CENTER, value, font.clone(), c.text);
            let room = area(x, *y - 10., value.left() - x - 12., 20.);
            fit(&p, room, name, font, c.muted);
        };
        y += 4.;
        for (name, value) in overview::metrics(a) {
            pair(&mut y, name, &value);
        }
        y += 25.;
        p.hline(inner.x_range(), y, (1., c.edge));
        y += 25.;
        title(y, overview::BUDGET);
        y += 21.;
        let limit = self.view.budget.max(1);
        let portion = |n: i64| n.clamp(0, limit) as f32 / limit as f32;
        let used = self.view.spent;
        let held = self.view.held;
        let track = area(x, y, width, 7.);
        p.rect_filled(track, 3, c.edge);
        let reserved = self.glide("held", portion(used + held.unwrap_or_default()), 0.35);
        let spent = self.glide("spent", portion(used), 0.35);
        for (part, tint) in [
            (reserved, c.warning.gamma_multiply(0.75)),
            (spent, c.accent),
        ] {
            if part > 0. {
                p.rect_filled(area(x, y, width * part, 7.), 3, tint);
            }
        }
        pair(&mut y, "Used", &dollars(used));
        pair(&mut y, "Limit", &dollars(limit));
        if let Some(held) = held {
            pair(&mut y, "Reserved", &dollars(held));
        }
        if a.times.len() > 1 && inner.bottom() - y > 135. {
            y += 38.;
            title(y, "Turn times");
            let max = a.times.iter().max().map_or(0., Duration::as_secs_f32);
            for (i, time) in a.times.iter().rev().enumerate() {
                let h = 3. + 17. * time.as_secs_f32() / max.max(0.001);
                p.rect_filled(
                    area(end - 6. - i as f32 * 7., y + 10. - h, 5., h),
                    2,
                    if i == 0 {
                        c.accent
                    } else {
                        c.accent.gamma_multiply(0.45)
                    },
                );
            }
        }
        y += 38.;
        if inner.bottom() - y < 30. {
            return;
        }
        title(y, "Steps");
        let size = 33.;
        let available = ((inner.bottom() - y - 12.) / size) as usize;
        if a.steps.is_empty() {
            label(
                &p,
                pos2(x, y + 30.),
                Align2::LEFT_CENTER,
                "Send a prompt to begin",
                14.5,
                c.muted,
            );
        }
        let skip = a.steps.len().saturating_sub(available);
        y += 24.;
        for (n, step) in a.steps.iter().enumerate().skip(skip) {
            let shown = self.appear(("step", step.start, n), 0.);
            let mut p = p.clone();
            p.multiply_opacity(shown);
            let time = write(
                &p,
                pos2(end, y),
                Align2::RIGHT_CENTER,
                &duration(step.time(a.elapsed())),
                FontId::monospace(12.5),
                if step.end.is_none() { c.text } else { c.muted },
            );
            let mut edge = time.left();
            if step.cost > 0 {
                let cost = write(
                    &p,
                    pos2(edge - 10., y),
                    Align2::RIGHT_CENTER,
                    &dollars(step.cost),
                    FontId::proportional(12.5),
                    c.muted,
                );
                edge = cost.left();
            }
            fit(
                &p,
                area(x, y - 10., edge - 10. - x, 20.),
                &step.name,
                FontId::proportional(14.5),
                if step.failed { c.error } else { c.text },
            );
            let track = area(x, y + 12., width, 4.);
            let name = format!("Step {} · {}", n + 1, step.name);
            self.canvas.part(&name, track);
            p.rect_filled(track, 2, c.edge.gamma_multiply(0.45));
            self.span(&p, track, step, a.elapsed());
            y += size;
        }
    }
}

fn phase(a: &Activity, c: Palette) -> Color {
    if a.running() || a.label() == "Limit reached" {
        c.warning
    } else if a.label() == "Failed" {
        c.error
    } else {
        c.accent
    }
}
