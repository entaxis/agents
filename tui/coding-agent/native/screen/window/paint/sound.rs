//! The recorder in the window: its control beside the primary button and its
//! row above the prompt.
use super::*;
use agents_runtime::native::audio::Phase;

impl Page<'_> {
    /// The room the control takes from the prompt.
    pub(super) fn record_width(&self) -> f32 {
        let control = self
            .view
            .audio
            .and_then(|sound| sound.page.control.as_ref());
        if control.is_some() { 78. } else { 0. }
    }

    pub(super) fn record(&mut self, rect: Rect) {
        let Some(sound) = self.view.audio else {
            return;
        };
        let Some(control) = &sound.page.control else {
            return;
        };
        let button = Button {
            action: ScreenAction::Record,
            label: control.label.clone(),
            shortcut: control.shortcut.clone(),
        };
        if sound.page.phase == Phase::Recording {
            let c = self.colors;
            shell(
                &self.p,
                rect,
                10,
                c.error.gamma_multiply(0.16),
                c.error.gamma_multiply(0.55),
            );
        }
        if self.button(rect, &button, false) {
            self.canvas.action(button.action);
        }
    }

    pub(super) fn sound(&mut self, body: &mut Rect) {
        let Some(sound) = self.view.audio.filter(|s| !s.page.line.is_empty()) else {
            return;
        };
        let c = self.colors;
        let recording = sound.page.phase == Phase::Recording;
        let tint = match sound.page.phase {
            Phase::Recording | Phase::Failed => c.error,
            Phase::Playing => c.accent,
            _ => c.muted,
        };
        let row = area(body.left(), body.bottom() - 34., body.width(), 34.);
        shell(
            &self.p,
            row,
            12,
            mix(c.panel, tint, 0.10),
            mix(c.edge, tint, if recording { 0.7 } else { 0.25 }),
        );
        let dot = pos2(row.left() + 19., row.center().y);
        if recording {
            glow(
                &self.p,
                dot,
                15.,
                tint.gamma_multiply(0.3 + 0.3 * self.pulse),
            );
        }
        self.p
            .circle_filled(dot, if recording { 5. } else { 3.5 }, tint);
        let mut edge = row.right() - 16.;
        if recording {
            // The newest level stands at the right.
            let count = ((row.width() * 0.28 / 5.) as usize).min(sound.levels.len());
            for (i, &level) in sound.levels.iter().rev().take(count).enumerate() {
                let tall = 2. + level as f32 * 0.20;
                let x = edge - 5. * i as f32;
                self.p.vline(
                    x,
                    row.center().y - tall / 2.0..=row.center().y + tall / 2.,
                    (2.6, mix(c.accent, c.warning, (level as f32 - 75.) / 20.)),
                );
            }
            edge -= 5. * count as f32 + 8.;
        }
        fit(
            &self.p,
            area(row.left() + 34., row.top(), edge - row.left() - 34., 34.),
            &sound.page.line,
            FontId::proportional(15.),
            if recording {
                c.text
            } else {
                mix(c.text, c.muted, 0.4)
            },
        );
        body.max.y = row.top() - 12.;
    }
}
