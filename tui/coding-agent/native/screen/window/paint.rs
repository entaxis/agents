//! Pixel layout of the live page. No terminal buffers, cell widths or escape codes.
mod chat;
mod sessions;
mod transcript;

use super::super::super::{activity::duration, describe, dollars};
use super::super::{
    Activity, Button, Ink, Layout, LivePage, Message, PageFocus, ScreenAction, Theme, View, anchor,
    layout, markdown, overview, printable,
};
use super::Canvas;
use crossterm::event::{Event, KeyCode};
use eframe::egui::{
    self, Align2, Color32 as Color, CursorIcon, FontId, Galley, Id, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use std::{io, sync::Arc, time::Duration};

fn rgb(n: u32) -> Color {
    Color::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

#[derive(Clone, Copy)]
struct Palette {
    base: Color,
    panel: Color,
    edge: Color,
    text: Color,
    muted: Color,
    accent: Color,
    blue: Color,
    warning: Color,
    error: Color,
    keyword: Color,
    literal: Color,
}

impl Palette {
    fn new(theme: Theme) -> Self {
        let [
            base,
            panel,
            edge,
            text,
            muted,
            accent,
            blue,
            warning,
            error,
            keyword,
            literal,
        ] = match theme {
            Theme::Terminal => [
                0x0d1119, 0x151c28, 0x29354a, 0xe9eff8, 0x97a8c0, 0x64e4c8, 0x90b9ff, 0xf6c978,
                0xff9189, 0xd4a5ff, 0xafe098,
            ],
            Theme::Dark => [
                0x080a10, 0x13151e, 0x292d3b, 0xf2f1ff, 0x9ca6c2, 0x9bafff, 0x78d5ed, 0xf0cd88,
                0xff8eab, 0xcf9ffc, 0x94dcca,
            ],
            Theme::Light => [
                0xf3f6f9, 0xffffff, 0xd2dce6, 0x192638, 0x52667c, 0x007864, 0x1d579c, 0x8c5300,
                0xb82f49, 0x7233a0, 0x35702a,
            ],
            Theme::Warm => [
                0x1b1716, 0x27211f, 0x433832, 0xf6ece0, 0xc3aa98, 0xffb875, 0xe2be94, 0xffd798,
                0xff8e82, 0xe0a1c9, 0xc8d984,
            ],
            Theme::Mono => [
                0x121212, 0x1d1d1d, 0x383838, 0xf4f4f4, 0xb1b1b1, 0xf9f9f9, 0xcfcfcf, 0xeeeeee,
                0xffffff, 0xdedede, 0xc8c8c8,
            ],
        }
        .map(rgb);
        Self {
            base,
            panel,
            edge,
            text,
            muted,
            accent,
            blue,
            warning,
            error,
            keyword,
            literal,
        }
    }

    fn ink(self, tone: Ink) -> Color {
        match tone {
            Ink::Body | Ink::Strong => self.text,
            Ink::Quiet | Ink::Ghost => self.muted,
            Ink::Accent | Ink::Selected => self.accent,
            Ink::Muted => self.blue,
            Ink::Warning | Ink::Number => self.warning,
            Ink::Error => self.error,
            Ink::Keyword => self.keyword,
            Ink::Literal => self.literal,
        }
    }
}

fn area(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w.max(1.), h.max(1.)))
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\n' { c } else { printable(c) })
        .collect()
}

fn label(p: &Painter, at: Pos2, align: Align2, text: &str, size: f32, color: Color) {
    p.text(at, align, clean(text), FontId::proportional(size), color);
}

fn fit(p: &Painter, rect: Rect, text: &str, size: f32, color: Color) {
    let mut job = LayoutJob::simple_singleline(clean(text), FontId::proportional(size), color);
    job.wrap.max_width = rect.width().max(1.);
    job.wrap.max_rows = 1;
    let galley = p.layout_job(job);
    p.galley(
        rect.left_center() - vec2(0., galley.size().y / 2.),
        galley,
        color,
    );
}

fn shell(p: &Painter, rect: Rect, radius: u8, bg: Color, edge: Color) {
    p.rect(
        rect,
        radius,
        bg,
        Stroke::new(1_f32, edge),
        StrokeKind::Inside,
    );
}

fn glow(p: &Painter, at: Pos2, radius: f32, tint: Color) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(at, tint);
    for i in 0..=48 {
        let angle = std::f32::consts::TAU * i as f32 / 48.;
        mesh.colored_vertex(at + Vec2::angled(angle) * radius, Color::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn mark(p: &Painter, at: Pos2, size: f32, tint: Color, pulse: f32) {
    glow(p, at, size * 2.6, tint.gamma_multiply(0.10 + pulse * 0.06));
    for side in [-1., 1.] {
        let points = [(0.56, -0.86), (0.96, -0.86), (0.96, 0.86), (0.56, 0.86)]
            .map(|(x, y)| at + vec2(side * x, y) * size);
        p.add(Shape::line(points.to_vec(), Stroke::new(size * 0.15, tint)));
    }
    p.circle_filled(at, size * (0.25 + 0.06 * pulse), tint);
}

struct Page<'a> {
    ui: &'a Ui,
    p: Painter,
    colors: Palette,
    canvas: &'a mut Canvas,
    view: &'a View<'a>,
    layout: Layout,
    pulse: f32,
}

pub(super) fn draw(
    ui: &Ui,
    canvas: &mut Canvas,
    view: &View<'_>,
    theme: Theme,
    scroll: &mut usize,
    prior: usize,
) -> io::Result<()> {
    let rect = ui.max_rect();
    let colors = Palette::new(theme);
    let p = ui.painter().clone();
    p.rect_filled(rect, 0, colors.base);
    let (em, line) = ui.fonts(|fonts| {
        let font = FontId::proportional(17.);
        (fonts.glyph_width(&font, 'n'), fonts.row_height(&font) + 6.)
    });
    let cols = (rect.width() / em) as usize;
    let rows = (rect.height() / line) as usize;
    let Some(layout) = layout(view, cols, rows)? else {
        return Ok(());
    };
    let pulse = ui.input(|i| (i.time * 2.6).sin() as f32 * 0.5 + 0.5);
    let mut page = Page {
        ui,
        p,
        colors,
        canvas,
        view,
        layout,
        pulse,
    };
    page.draw(rect, scroll, prior);
    Ok(())
}

impl Page<'_> {
    fn hit(&self, id: impl std::hash::Hash, rect: Rect) -> Response {
        // The Repl owns keyboard focus, including Enter and Tab. Request
        // pointer clicks only, even after the user has clicked this control.
        self.ui
            .interact(rect, Id::new(id), Sense::CLICK)
            .on_hover_cursor(CursorIcon::PointingHand)
    }

    fn button(&self, rect: Rect, item: &Button, primary: bool) -> bool {
        let c = self.colors;
        let response = self.hit(("button", &item.label), rect);
        let tint = if item.action == ScreenAction::Cancel {
            c.warning
        } else {
            c.accent
        };
        let active = item.action == ScreenAction::Stats && self.view.details;
        if primary {
            self.p.rect_filled(
                rect,
                10,
                if response.hovered() {
                    tint
                } else {
                    tint.gamma_multiply(0.92)
                },
            );
        } else if response.hovered() || active {
            shell(
                &self.p,
                rect,
                9,
                tint.gamma_multiply(0.09),
                tint.gamma_multiply(0.28),
            );
        }
        let color = if primary {
            c.base
        } else if active || response.hovered() {
            tint
        } else {
            c.text
        };
        label(
            &self.p,
            rect.center(),
            Align2::CENTER_CENTER,
            &item.label,
            15.,
            color,
        );
        let clicked = response.clicked();
        response.on_hover_text(&item.shortcut);
        clicked
    }

    fn draw(&mut self, bounds: Rect, scroll: &mut usize, prior: usize) {
        let c = self.colors;
        let narrow = bounds.width() < 740.;
        let margin = if narrow { 16. } else { 34. };
        let height = if narrow { 54. } else { 68. };
        let side = if self.layout.sidebar > 0 { 286. } else { 0. };
        let width = (bounds.width() - 2. * margin).min(980. + side);
        let x = bounds.center().x - width / 2.;
        let header = area(x, bounds.top(), width, height);
        self.p.hline(
            bounds.x_range(),
            header.bottom(),
            Stroke::new(1_f32, c.edge),
        );
        let by = header.center().y;
        mark(&self.p, pos2(x + 13., by), 11., c.accent, self.pulse);
        label(
            &self.p,
            pos2(x + 38., by),
            Align2::LEFT_CENTER,
            &self.layout.title,
            21.,
            c.text,
        );
        let mut edge = header.right();
        for action in self.layout.toolbar.iter().rev() {
            let w = if narrow { 76. } else { 92. };
            let rect = area(edge - w, by - 17., w, 34.);
            if self.button(rect, action, false) {
                self.canvas.action(action.action);
            }
            edge -= w + 4.;
        }
        let board = self.layout.page == LivePage::Agents;
        let mut top = header.bottom() + 16.;
        let info = if narrow {
            top += 30.;
            area(x, top - 40., width, 24.)
        } else {
            area(x + 144., by - 16., edge - x - 156., 32.)
        };
        let route = if let Some(sessions) = self.view.sessions {
            overview::counts(sessions)
        } else {
            format!("{}  ·  {}", self.view.agent, self.view.model)
        };
        let tag = area(
            info.left(),
            info.top(),
            (self
                .p
                .layout_no_wrap(route.clone(), FontId::proportional(15.), c.blue)
                .size()
                .x
                + 26.)
                .min(info.width()),
            info.height(),
        );
        self.p.rect_filled(tag, 14, c.blue.gamma_multiply(0.09));
        fit(&self.p, tag.shrink2(vec2(12., 0.)), &route, 15., c.blue);
        if !board && edge - tag.right() > 140. {
            fit(
                &self.p,
                area(
                    tag.right() + 16.,
                    info.top(),
                    edge - tag.right() - 20.,
                    info.height(),
                ),
                &self.view.background,
                14.,
                c.muted,
            );
        }
        let mut body = area(x, top, width, bounds.bottom() - top - 15.);
        if side > 0. {
            let panel = area(body.right() - side + 20., top, side - 20., body.height());
            self.activity(panel);
            body.max.x -= side;
        } else if self.layout.stats > 0 {
            self.compact_activity(&mut body);
        }
        let mut hints = self.layout.hints.as_str();
        if board && !self.view.background.is_empty() {
            hints = &self.view.background;
        }
        fit(
            &self.p,
            area(body.left(), body.bottom() - 18., body.width(), 18.),
            hints,
            13.,
            c.muted,
        );
        body.max.y -= 30.;
        if board {
            self.sessions(body);
        } else {
            self.composer(&mut body);
            if self.layout.focus != PageFocus::Palette && !self.view.menu.is_empty() {
                self.menu(&mut body);
            }
            if self.view.messages.is_empty() {
                self.canvas.overflow = 0;
                *scroll = 0;
                if self.view.menu.is_empty() && self.view.draft.is_empty() {
                    self.welcome(body);
                }
            } else {
                self.transcript(body, scroll, prior);
            }
        }
        if self.layout.focus == PageFocus::Palette {
            self.p.rect_filled(bounds, 0, Color::from_black_alpha(115));
            let w = (width - 16.).min(422.);
            let mut dialog = Rect::from_center_size(
                bounds.center(),
                vec2(w, 84. + 39. * self.view.menu.len() as f32),
            );
            shell(&self.p, dialog, 18, c.panel, c.edge);
            label(
                &self.p,
                dialog.left_top() + vec2(21., 24.),
                Align2::LEFT_CENTER,
                &self.layout.greeting,
                19.,
                c.text,
            );
            label(
                &self.p,
                dialog.left_bottom() + vec2(21., -21.),
                Align2::LEFT_CENTER,
                &self.layout.hints,
                13.,
                c.muted,
            );
            dialog = dialog.shrink2(vec2(10., 40.));
            self.menu(&mut dialog);
        }
    }
}
