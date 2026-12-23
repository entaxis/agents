//! Native input and pixel presentation. The controller owns every conversation,
//! focus, editor and command. Only transient pointer and viewport data stay here.
mod paint;
#[cfg(test)]
mod tests;

use super::super::{Controller, Surface};
use super::{ScreenAction, Theme, View, scroll};
use agents_runtime::native::Result;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use eframe::egui::{self, Context, Key, ViewportCommand};
use std::{collections::VecDeque, io, time::Duration};

fn install_symbols(ctx: &Context) {
    // Keep the built-in fonts for text. Add a system fallback for the shared
    // screen's tool status marks, arrows and keyboard hints.
    let mut fonts = egui::FontDefinitions::default();
    for path in [
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    ] {
        let Ok(data) = std::fs::read(path) else {
            continue;
        };
        fonts
            .font_data
            .insert("symbols".into(), egui::FontData::from_owned(data).into());
        for family in fonts.families.values_mut() {
            family.push("symbols".into());
        }
        ctx.set_fonts(fonts);
        break;
    }
}

pub(in crate::native) fn open(controller: Controller) -> Result<()> {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1140., 780.])
            .with_min_inner_size([480., 420.])
            .with_app_id("entaxis.agents"),
        ..Default::default()
    };
    eframe::run_native(
        "Entaxis",
        options,
        Box::new(move |cc| {
            let adapter = cc
                .wgpu_render_state
                .as_ref()
                .ok_or("wgpu-unavailable")?
                .adapter
                .get_info();
            eprintln!(
                "wgpu {:?} · {} ({:?})",
                adapter.backend, adapter.name, adapter.device_type
            );
            install_symbols(&cc.egui_ctx);
            Ok(Box::new(Window {
                controller,
                canvas: Canvas::default(),
                closing: false,
            }))
        }),
    )
    .map_err(|e| format!("window-unavailable · {e}"))
}

struct Window {
    controller: Controller,
    canvas: Canvas,
    closing: bool,
}

impl eframe::App for Window {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            self.closing = true;
            self.canvas.events.clear();
            for chat in &mut self.controller.chats {
                chat.cancel();
            }
            if self.controller.chats.iter().any(|c| c.activity.running()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        if !self.closing {
            ctx.input(|i| {
                for event in &i.events {
                    self.canvas.key(event);
                }
            });
        }
        let zoom = ctx.input(|i| i.zoom_delta());
        let limit = ctx
            .input(|i| (i.screen_rect().width() / 460.).min(i.screen_rect().height() / 390.))
            * ctx.zoom_factor();
        let next = (ctx.zoom_factor() * zoom).clamp(0.7, limit.clamp(0.7, 2.5));
        if (ctx.zoom_factor() - next).abs() > 0.001 {
            ctx.set_zoom_factor(next);
        }
        let surface = Surface::Window(&mut self.canvas, ctx);
        match self.controller.pump(surface, false) {
            Ok(true) => {}
            Ok(false) => self.closing = true,
            Err(error) => {
                eprintln!("{error}");
                self.closing = true;
                for chat in &mut self.controller.chats {
                    chat.cancel();
                }
            }
        }
        let running = self.controller.chats.iter().any(|c| c.activity.running());
        if self.closing && !running {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if running {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }

    fn on_exit(&mut self) {
        for chat in &mut self.controller.chats {
            chat.cancel();
        }
    }
}

#[derive(Default)]
pub(in crate::native) struct Canvas {
    pub(in crate::native) events: VecDeque<Event>,
    page: usize,
    overflow: usize,
}

impl Canvas {
    pub(in crate::native) fn navigate(&self, key: KeyEvent, scroll: &mut usize) -> bool {
        scroll::navigate(key, scroll, self.page, self.overflow)
    }

    fn push(&mut self, code: KeyCode, mods: KeyModifiers) {
        self.events.push_back(Event::Key(KeyEvent::new(code, mods)));
    }

    fn press(&mut self, code: KeyCode) {
        self.push(code, KeyModifiers::NONE);
    }

    fn action(&mut self, action: ScreenAction) {
        match action {
            ScreenAction::Agents => self.press(KeyCode::F(3)),
            ScreenAction::Stats => self.press(KeyCode::F(2)),
            ScreenAction::Theme => self.press(KeyCode::F(4)),
            ScreenAction::Back | ScreenAction::Cancel => self.press(KeyCode::Esc),
            ScreenAction::Create => self.push(KeyCode::Char('n'), KeyModifiers::CONTROL),
            ScreenAction::Approve => self.push(KeyCode::Char('y'), KeyModifiers::CONTROL),
            ScreenAction::Deny => self.push(KeyCode::Char('x'), KeyModifiers::CONTROL),
            ScreenAction::Select | ScreenAction::Send | ScreenAction::Save => {
                self.press(KeyCode::Enter)
            }
        }
    }

    fn move_to(&mut self, from: usize, to: usize, left: KeyCode, right: KeyCode) {
        for _ in 0..from.abs_diff(to) {
            self.press(if to < from { left } else { right });
        }
    }

    fn key(&mut self, input: &egui::Event) {
        match input {
            egui::Event::Copy => self.push(KeyCode::Char('c'), KeyModifiers::CONTROL),
            egui::Event::Cut => self.push(KeyCode::Char('x'), KeyModifiers::CONTROL),
            egui::Event::Paste(text) | egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                self.events.push_back(Event::Paste(text.clone()));
            }
            egui::Event::Text(text) => {
                for c in text.chars().filter(|c| !c.is_control()) {
                    self.press(KeyCode::Char(c));
                }
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                repeat,
                ..
            } => {
                let mut mods = KeyModifiers::NONE;
                if modifiers.shift {
                    mods |= KeyModifiers::SHIFT;
                }
                if modifiers.ctrl || modifiers.command {
                    mods |= KeyModifiers::CONTROL;
                }
                let code = match key {
                    Key::Enter => KeyCode::Enter,
                    Key::Escape => KeyCode::Esc,
                    Key::Tab if modifiers.shift => KeyCode::BackTab,
                    Key::Tab => KeyCode::Tab,
                    Key::Backspace => KeyCode::Backspace,
                    Key::Delete => KeyCode::Delete,
                    Key::Home => KeyCode::Home,
                    Key::End => KeyCode::End,
                    Key::PageUp => KeyCode::PageUp,
                    Key::PageDown => KeyCode::PageDown,
                    Key::ArrowUp => KeyCode::Up,
                    Key::ArrowDown => KeyCode::Down,
                    Key::ArrowLeft => KeyCode::Left,
                    Key::ArrowRight => KeyCode::Right,
                    Key::F2 => KeyCode::F(2),
                    Key::F3 => KeyCode::F(3),
                    Key::F4 => KeyCode::F(4),
                    Key::C
                    | Key::D
                    | Key::J
                    | Key::N
                    | Key::O
                    | Key::T
                    | Key::U
                    | Key::X
                    | Key::Y
                        if !repeat && mods.contains(KeyModifiers::CONTROL) =>
                    {
                        KeyCode::Char(key.name().as_bytes()[0].to_ascii_lowercase() as char)
                    }
                    _ => return,
                };
                self.push(code, mods);
            }
            _ => {}
        }
    }

    pub(in crate::native) fn draw(
        &mut self,
        ctx: &Context,
        view: &View<'_>,
        scroll: &mut usize,
        prior: usize,
        theme: Theme,
    ) -> io::Result<usize> {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| paint::draw(ui, self, view, theme, scroll, prior))
            .inner?;
        if !self.events.is_empty() {
            ctx.request_repaint();
        }
        Ok(self.overflow)
    }
}
