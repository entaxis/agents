use super::*;

impl Page<'_> {
    pub(super) fn sessions(&mut self, body: Rect) {
        let c = self.colors;
        let p = self.p.with_clip_rect(body);
        let sessions = self.view.sessions.unwrap_or_default();
        let selected = self.view.selected;
        let palette = self.layout.focus == PageFocus::Palette;
        let sum = dollars(sessions.iter().map(|s| s.spent).sum());
        let count = format!(
            "{} session{}",
            sessions.len(),
            if sessions.len() == 1 { "" } else { "s" }
        );
        fit(
            &p,
            area(body.left(), body.top(), body.width() - 150., 25.),
            &format!("{count}   ·   {}", self.view.access()),
            15.,
            c.muted,
        );
        label(
            &p,
            body.right_top() + vec2(0., 12.),
            Align2::RIGHT_CENTER,
            &sum,
            14.,
            c.muted,
        );
        let h = if body.height() >= 410. { 117. } else { 92. };
        let visible = ((body.height() - 35.) / h).floor().max(1.) as usize;
        let first = (selected + 1).saturating_sub(visible);
        if !palette {
            let wheel = self.ui.input(|i| i.raw_scroll_delta.y);
            if wheel > 0. && selected > 0 {
                self.canvas.press(KeyCode::Up);
            }
            if wheel < 0. && selected + 1 < sessions.len() {
                self.canvas.press(KeyCode::Down);
            }
        }
        for (i, s) in sessions.iter().enumerate().skip(first).take(visible) {
            let rect = area(
                body.left(),
                body.top() + 35. + (i - first) as f32 * h,
                body.width(),
                h - 10.,
            );
            let hit = self.hit(("session", i), rect);
            let chosen = i == selected;
            shell(
                &p,
                rect,
                14,
                c.panel,
                if chosen {
                    c.accent
                } else if hit.hovered() {
                    c.muted
                } else {
                    c.edge
                },
            );
            let marker = rect.left_top() + vec2(32., 29.);
            if s.activity.running() {
                glow(
                    &p,
                    marker,
                    28.,
                    c.warning.gamma_multiply(0.14 + 0.24 * self.pulse),
                );
            }
            p.circle_filled(
                marker,
                17.,
                c.accent.gamma_multiply(if chosen { 0.15 } else { 0.07 }),
            );
            label(
                &p,
                marker,
                Align2::CENTER_CENTER,
                &format!("{:02}", i + 1),
                14.,
                if chosen { c.accent } else { c.muted },
            );
            if s.unread {
                p.circle_filled(marker + vec2(12., -12.), 4., c.accent);
            }
            let at = rect.left_top() + vec2(64., 11.);
            fit(
                &p,
                area(at.x, at.y, rect.width() - 210., 26.),
                s.title(),
                18.,
                c.text,
            );
            let current = if s.active { "  ·  current" } else { "" };
            fit(
                &p,
                area(at.x, at.y + 28., rect.width() - 230., 20.),
                &format!("{}  ·  {}{current}", s.agent, s.model),
                14.,
                c.blue,
            );
            if h > 95. {
                fit(
                    &p,
                    area(at.x, at.y + 57., rect.width() - 88., 23.),
                    &s.last,
                    15.,
                    c.muted,
                );
            }
            let state = rect.right_top() + vec2(-20., 25.);
            label(
                &p,
                state,
                Align2::RIGHT_CENTER,
                s.activity.label(),
                14.,
                phase(s.activity, c),
            );
            label(
                &p,
                state + vec2(0., 24.),
                Align2::RIGHT_CENTER,
                &dollars(s.spent),
                13.,
                c.muted,
            );
            if hit.clicked() && !palette {
                self.canvas.move_to(selected, i, KeyCode::Up, KeyCode::Down);
                self.canvas.action(self.layout.primary.action);
            }
        }
    }

    pub(super) fn compact_activity(&self, body: &mut Rect) {
        let Some(a) = self.view.activity else {
            return;
        };
        let p = &self.p;
        let c = self.colors;
        let rect = area(body.left(), body.top(), body.width(), 58.);
        shell(p, rect, 11, c.panel, c.edge);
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
            15.,
            phase(a, c),
        );
        label(
            p,
            inner.right_top() + vec2(0., 12.),
            Align2::RIGHT_CENTER,
            &overview::tokens(a),
            13.,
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
            13.,
            c.muted,
        );
        body.min.y += 70.;
    }

    pub(super) fn activity(&self, rect: Rect) {
        let Some(a) = self.view.activity else {
            return;
        };
        let c = self.colors;
        let p = self.p.with_clip_rect(rect);
        shell(&p, rect, 15, c.panel, c.edge);
        let inner = rect.shrink(18.);
        let x = inner.left();
        let end = inner.right();
        let mut y = inner.top() + 10.;
        label(&p, pos2(x, y), Align2::LEFT_CENTER, "Activity", 19., c.text);
        label(
            &p,
            pos2(end, y),
            Align2::RIGHT_CENTER,
            &duration(a.elapsed()),
            15.,
            c.muted,
        );
        y += 37.;
        let color = phase(a, c);
        if a.running() {
            glow(&p, pos2(x + 5., y), 18., color.gamma_multiply(0.3));
        }
        p.circle_filled(pos2(x + 5., y), 4. + self.pulse, color);
        label(
            &p,
            pos2(x + 19., y),
            Align2::LEFT_CENTER,
            a.label(),
            15.,
            color,
        );
        y += 15.;
        let pair = |y: &mut f32, name: &str, value: &str| {
            *y += 26.;
            label(&p, pos2(x, *y), Align2::LEFT_CENTER, name, 14., c.muted);
            label(&p, pos2(end, *y), Align2::RIGHT_CENTER, value, 14., c.text);
        };
        for (name, value) in overview::metrics(a) {
            pair(&mut y, name, &value);
        }
        y += 28.;
        p.hline(inner.x_range(), y, (1., c.edge));
        y += 29.;
        label(
            &p,
            pos2(x, y),
            Align2::LEFT_CENTER,
            "Session budget",
            17.,
            c.text,
        );
        y += 22.;
        let width = inner.width();
        let limit = self.view.budget.max(1);
        let portion = |n: i64| width * n.clamp(0, limit) as f32 / limit as f32;
        p.rect_filled(area(x, y, width, 6.), 3, c.edge);
        let used = self.view.spent;
        if let Some(held) = self.view.held {
            p.rect_filled(area(x, y, portion(used + held), 6.), 3, c.warning);
        }
        if used > 0 {
            p.rect_filled(area(x, y, portion(used), 6.), 3, c.accent);
        }
        pair(&mut y, "Used", &dollars(used));
        pair(&mut y, "Limit", &dollars(limit));
        if let Some(held) = self.view.held {
            pair(&mut y, "Reserved", &dollars(held));
        }
        if a.times.len() > 1 && inner.bottom() - y > 135. {
            y += 38.;
            label(
                &p,
                pos2(x, y),
                Align2::LEFT_CENTER,
                "Turn times",
                16.,
                c.text,
            );
            let max = a
                .times
                .iter()
                .copied()
                .max()
                .unwrap_or_default()
                .as_secs_f32()
                .max(0.001);
            for (i, time) in a.times.iter().enumerate() {
                let h = 19. * time.as_secs_f32() / max;
                p.rect_filled(
                    area(
                        end - 8. - (a.times.len() - 1 - i) as f32 * 7.,
                        y + 9. - h,
                        5.,
                        h,
                    ),
                    2,
                    c.accent,
                );
            }
        }
        y += 40.;
        if inner.bottom() - y < 30. {
            return;
        }
        label(
            &p,
            pos2(x, y),
            Align2::LEFT_CENTER,
            "Latest events",
            17.,
            c.text,
        );
        let available = ((inner.bottom() - y - 8.) / 25.) as usize;
        if a.events.is_empty() {
            label(
                &p,
                pos2(x, y + 30.),
                Align2::LEFT_CENTER,
                "Send a prompt to begin",
                14.,
                c.muted,
            );
        }
        for (time, name) in a
            .events
            .iter()
            .skip(a.events.len().saturating_sub(available))
        {
            y += 25.;
            label(
                &p,
                pos2(x, y),
                Align2::LEFT_CENTER,
                &duration(*time),
                13.,
                c.muted,
            );
            fit(
                &p,
                area(x + 63., y - 10., width - 63., 20.),
                name,
                14.,
                if name.contains("fail") {
                    c.error
                } else {
                    c.text
                },
            );
        }
    }
}

fn phase(a: &Activity, c: Palette) -> Color {
    if a.running() {
        c.warning
    } else if a.label() == "Failed" {
        c.error
    } else {
        c.accent
    }
}
