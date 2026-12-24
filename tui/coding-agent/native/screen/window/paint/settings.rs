//! The settings page. A click on a row takes its next value, and the arrows
//! beside a value go both ways.
use super::*;
use agents_runtime::native::settings::{Page as Settings, Row};

const TITLE: f32 = 40.;
const GAP: f32 = 16.;
const PAD: f32 = 18.;

/// The texts of a row, and its place from the top of the page.
struct Item<'a> {
    row: &'a Row,
    label: Arc<Galley>,
    /// The value of a fact. A setting has its value between two arrows.
    value: Option<Arc<Galley>>,
    note: Option<Arc<Galley>>,
    top: f32,
    height: f32,
}

impl Page<'_> {
    fn paragraph(&self, text: &str, size: f32, color: Color, width: f32) -> Arc<Galley> {
        let mut job = emoji::simple(&self.p, text, FontId::proportional(size), color);
        job.wrap.max_width = width.max(1.);
        self.p.layout_job(job)
    }

    fn item<'a>(&self, row: &'a Row, top: f32, width: f32) -> Item<'a> {
        let c = self.colors;
        let inner = width - 2. * PAD;
        let narrow = width < 600.;
        if row.setting.is_some() {
            let room = inner - control(width) - 14.;
            let label = self.paragraph(&row.label, 16., c.text, room);
            let note = self.paragraph(&row.note, 13.5, c.muted, room);
            let height = label.size().y + note.size().y + 22.;
            return Item {
                row,
                label,
                value: None,
                note: Some(note),
                top,
                height: height.max(54.),
            };
        }
        let (side, room) = if narrow {
            (inner, inner)
        } else {
            (270., inner - 284.)
        };
        let label = self.paragraph(&row.label, 14.5, c.muted, side);
        let value = self.paragraph(&row.value, 15., c.text, room);
        let height = if narrow {
            label.size().y + value.size().y + 2.
        } else {
            label.size().y.max(value.size().y)
        };
        Item {
            row,
            label,
            value: Some(value),
            note: None,
            top,
            height: height + 16.,
        }
    }

    /// The question of the reset, in the colour of an approval.
    fn question(&self, body: &mut Rect, text: &str) {
        let tint = self.colors.warning;
        let text = self.paragraph(text, 15., tint, body.width() - 2. * PAD);
        let rect = area(body.left(), body.top(), body.width(), text.size().y + 20.);
        let (back, edge) = (tint.gamma_multiply(0.10), tint.gamma_multiply(0.45));
        shell(&self.p, rect, 12, back, edge);
        emoji::paint(&self.p, rect.min + vec2(PAD, 10.), text, tint);
        body.min.y = rect.bottom() + 12.;
    }

    pub(super) fn settings(&mut self, mut body: Rect, page: &Settings) {
        let c = self.colors;
        if page.asks {
            self.question(&mut body, &page.notice);
        }
        let clip = self.p.clip_rect().intersect(body.expand2(vec2(30., 2.)));
        let p = self.p.with_clip_rect(clip);
        let palette = self.layout.focus == PageFocus::Palette;
        let selected = self.view.selected;

        let mut sections = Vec::new();
        let mut top = 0.;
        let mut chosen = 0.0..0.;
        let mut count = 0;
        for section in &page.sections {
            let start = top;
            top += TITLE;
            let mut items = Vec::new();
            for row in &section.rows {
                let item = self.item(row, top, body.width());
                if count == selected {
                    // The first row brings the title into view with it.
                    let from = if items.is_empty() { start } else { top };
                    chosen = from..top + item.height;
                }
                count += 1;
                top += item.height;
                items.push(item);
            }
            sections.push((section.title.as_str(), start, items));
            top += GAP;
        }

        // The page moves for the pointer. A key works on the chosen row, so it
        // brings that row back into view, and so does another size.
        let overflow = (top - GAP - body.height()).max(0.);
        let first = (usize::MAX, 0., Vec2::ZERO);
        let (last, mut goal, size) = self.canvas.settings.unwrap_or(first);
        let key = |event: &egui::Event| matches!(event, egui::Event::Key { pressed: true, .. });
        let keyed = self.ui.input(|i| i.events.iter().any(key));
        if last != selected || size != body.size() || keyed {
            let least = chosen.end + 8. - body.height();
            goal = goal.max(least).min((chosen.start - 8.).max(0.));
        }
        if !palette {
            goal -= self.ui.input(|i| i.raw_scroll_delta.y);
        }
        goal = goal.clamp(0., overflow);
        // The bar of the chat, beside the cards. It counts from the end.
        let max = overflow.ceil() as usize;
        if max > 0 && !palette {
            let mut side = body;
            side.max.x += 14.;
            let place = max - (goal.ceil() as usize).min(max);
            let mut scroll = place;
            self.scrollbar(&p, side, &mut scroll, max, &[]);
            if scroll != place {
                goal = ((max - scroll) as f32).min(overflow);
            }
        }
        self.canvas.settings = Some((selected, goal, body.size()));
        let shift = body.top() - self.glide("settings-top", goal, 0.1);

        let mut index = 0;
        for (n, (title, start, items)) in sections.iter().enumerate() {
            let shown = self.appear(("settings-card", n), 0.04 * n as f32);
            let mut p = p.clone();
            p.multiply_opacity(shown);
            let place = pos2(body.left() + 2., shift + start + 21.);
            write(
                &p,
                place,
                Align2::LEFT_CENTER,
                title,
                self.strong(17.),
                c.text,
            );
            let height = items.iter().map(|item| item.height).sum();
            let card = area(body.left(), shift + start + TITLE, body.width(), height);
            self.shadow(&p, card, 14, 0.2);
            shell(&p, card, 14, c.panel, c.edge);
            for (at, item) in items.iter().enumerate() {
                let rect = area(body.left(), shift + item.top, body.width(), item.height);
                if at > 0 {
                    let line = Stroke::new(1_f32, c.edge.gamma_multiply(0.55));
                    p.hline(rect.shrink2(vec2(PAD, 0.)).x_range(), rect.top(), line);
                }
                if rect.intersects(clip) {
                    self.setting(
                        &p,
                        rect,
                        item,
                        index,
                        !palette && body.contains(rect.center()),
                    );
                }
                index += 1;
            }
        }
    }

    fn setting(&mut self, p: &Painter, rect: Rect, item: &Item<'_>, index: usize, open: bool) {
        let c = self.colors;
        let selected = self.view.selected;
        let hit = self.hit(("setting", index), rect);
        if open {
            self.canvas.part(&item.row.label, rect);
        }
        let lit = self.ease(("setting-hover", index), hit.hovered());
        let pick = self.ease(("setting-pick", index), index == selected);
        let back = rect.shrink2(vec2(5., 3.));
        let strength = 0.11 * pick + 0.05 * lit;
        p.rect_filled(back, 10, c.accent.gamma_multiply(strength));
        let bar = area(back.left() + 2., back.top() + 8., 3., back.height() - 16.);
        p.rect_filled(bar, 2, c.accent.gamma_multiply(pick));

        let at = rect.left_top() + vec2(PAD, 0.);
        if let Some(value) = &item.value {
            let label = item.label.size().y;
            let narrow = rect.width() < 600.;
            let below = if narrow {
                vec2(0., label + 10.)
            } else {
                vec2(284., 8.)
            };
            emoji::paint(p, at + vec2(0., 8.), item.label.clone(), c.muted);
            emoji::paint(p, at + below, value.clone(), c.text);
            if hit.on_hover_cursor(CursorIcon::Default).clicked() {
                self.pick(index);
            }
            return;
        }
        let height = item.label.size().y + item.note.as_ref().map_or(0., |note| note.size().y + 2.);
        let top = at + vec2(0., (rect.height() - height) / 2.);
        emoji::paint(p, top, item.label.clone(), c.text);
        if let Some(note) = &item.note {
            let below = top + vec2(0., item.label.size().y + 2.);
            emoji::paint(p, below, note.clone(), c.muted);
        }

        let width = control(rect.width());
        let field = area(
            rect.right() - PAD - width,
            rect.center().y - 17.,
            width,
            34.,
        );
        shell(
            p,
            field,
            10,
            mix(c.panel, c.base, 0.55),
            mix(c.edge, c.accent, 0.5 * pick + 0.2 * lit),
        );
        let text = self.p.layout_no_wrap(
            clean(&item.row.value),
            self.strong(15.),
            mix(c.text, c.accent, pick),
        );
        let room = width - 72.;
        if text.size().x <= room {
            let at = field.center() - text.size() / 2.;
            p.galley(at, text, c.text);
        } else {
            let inside = area(field.left() + 36., field.top(), room, field.height());
            fit(p, inside, &item.row.value, self.strong(14.), c.text);
        }
        for (name, sign, code, x) in [
            ("less", "‹", KeyCode::Left, field.left()),
            ("more", "›", KeyCode::Right, field.right() - 36.),
        ] {
            let arrow = area(x, field.top(), 36., field.height());
            let hit = self.hit((name, index), arrow);
            let lit = self.ease((name, "hover", index), hit.hovered());
            let round = Rect::from_center_size(arrow.center(), vec2(26., 26.));
            p.rect_filled(round, 8, c.accent.gamma_multiply(0.14 * lit));
            write(
                p,
                arrow.center() - vec2(0., 1.),
                Align2::CENTER_CENTER,
                sign,
                FontId::proportional(20.),
                mix(c.muted, c.accent, lit),
            );
            if hit.clicked() {
                self.pick(index);
                self.canvas.press(code);
            }
        }
        if hit.clicked() {
            self.pick(index);
            self.canvas.press(KeyCode::Enter);
        }
    }

    /// Move the selection to a row. A dialog above the page keeps its keys.
    fn pick(&mut self, index: usize) {
        if self.layout.focus != PageFocus::Palette {
            let selected = self.view.selected;
            self.canvas
                .move_to(selected, index, KeyCode::Up, KeyCode::Down);
        }
    }
}

/// The width of a value with its arrows.
fn control(width: f32) -> f32 {
    if width < 600. { 204. } else { 270. }
}
