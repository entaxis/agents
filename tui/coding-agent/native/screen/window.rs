//! Native input and pixel presentation. The controller owns every conversation,
//! focus, editor and command. Only transient pointer and viewport data stay here.
mod effects;
mod emoji;
mod fonts;
#[cfg(test)]
mod gallery;
mod paint;
mod remote;
#[cfg(test)]
mod tests;

use super::super::{Controller, Surface, drive::DriveOptions, settings::Values, settle};
use super::{Opens, ScreenAction, Theme, View, scroll};
use agents_runtime::native::{Result, settings::Setting};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use eframe::egui::{self, Context, Id, Key, Rect, ViewportCommand};
use paint::Section;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    sync::Arc,
    time::Duration,
};

pub(in crate::native) fn open(mut controller: Controller, drive: DriveOptions) -> Result<()> {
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
            let state = cc.wgpu_render_state.as_ref().ok_or("wgpu-unavailable")?;
            let adapter = state.adapter.get_info();
            let renderer = format!(
                "wgpu {:?} · {} ({:?})",
                adapter.backend, adapter.name, adapter.device_type
            );
            eprintln!("{renderer}");
            fonts::install(&cc.egui_ctx);
            effects::install(state);
            let ctx = cc.egui_ctx.clone();
            controller.remote = drive.open(None, move || ctx.request_repaint())?;
            Ok(Box::new(Window {
                controller,
                canvas: Canvas {
                    lights: true,
                    renderer,
                    hand: remote::Hand::new(drive.on()),
                    ..Canvas::default()
                },
                closing: false,
                needs: 0,
                size: 0.,
                zoom: cc.egui_ctx.zoom_factor(),
            }))
        }),
    )
    .map_err(|e| format!("window-unavailable · {e}"))
}

struct Window {
    controller: Controller,
    canvas: Canvas,
    closing: bool,
    /// The count in the window title.
    needs: usize,
    /// The size of the text in percent. A slow wheel moves it by less than one.
    size: f32,
    /// The zoom of the last frame.
    zoom: f32,
}

impl Window {
    /// The setting holds the size of the text. Ctrl with the wheel, plus or
    /// minus changes it too. A small window shows less than the setting.
    fn resize(&mut self, ctx: &Context) {
        let prefs = &mut self.controller.prefs;
        if self.size.round() as i64 != prefs.now.text {
            self.size = prefs.now.text as f32;
        }
        let zoom = ctx.zoom_factor();
        // Ctrl+0 sets the zoom to exactly one.
        self.size = if zoom == 1. && self.zoom != 1. {
            100.
        } else {
            let wish = zoom / self.zoom * ctx.input(|i| i.zoom_delta());
            (self.size * wish).clamp(70., 250.)
        };
        let text = self.size.round() as i64;
        if text != prefs.now.text
            && let Err(error) = prefs.look(Setting::Text, &text.to_string())
        {
            eprintln!("{error}");
        }
        let limit = ctx
            .input(|i| (i.screen_rect().width() / 460.).min(i.screen_rect().height() / 390.))
            * zoom;
        let next = (prefs.now.text as f32 / 100.).clamp(0.7, limit.clamp(0.7, 2.5));
        self.zoom = zoom;
        if (zoom - next).abs() > 0.001 {
            ctx.set_zoom_factor(next);
            self.zoom = next;
        }
    }

    /// The title counts the chats that need the user. A turn that stops while
    /// the window is in the background asks the desktop for attention.
    fn announce(&mut self, ctx: &Context, working: usize) {
        let needs = self.controller.needs;
        if needs != self.needs {
            self.needs = needs;
            let title = match needs {
                0 => "Entaxis".to_owned(),
                n => format!("({n}) Entaxis"),
            };
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
        if self.controller.working() < working && !ctx.input(|i| i.focused) {
            let kind = egui::UserAttentionType::Informational;
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(kind));
        }
    }
}

/// The in-transcript search overlay. The query and its active match live here;
/// the matches themselves are recomputed from the transcript on every frame.
#[derive(Default)]
struct Search {
    query: String,
    cursor: usize,
    active: usize,
    total: usize,
    /// Bring the active match into view on the next frame.
    follow: bool,
    /// One highlight list per match, in screen coordinates.
    occurrences: Vec<Occurrence>,
}

struct Occurrence {
    rects: Vec<Rect>,
}

impl eframe::App for Window {
    fn raw_input_hook(&mut self, _: &Context, input: &mut egui::RawInput) {
        self.canvas.feed(input);
    }

    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.canvas.develop(ctx);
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
        self.resize(ctx);
        let working = self.controller.working();
        let surface = Surface::Window(&mut self.canvas, ctx);
        let wake_ctx = ctx.clone();
        self.controller.wake = Some(Box::new(move || wake_ctx.request_repaint()));
        match self.controller.pump(surface, false) {
            Ok(true) => {}
            Ok(false) => {
                self.closing = true;
                self.controller.remote = None;
            }
            Err(error) => {
                eprintln!("{error}");
                self.closing = true;
                for chat in &mut self.controller.chats {
                    chat.cancel();
                }
            }
        }
        self.announce(ctx, working);
        if self.closing {
            self.controller.voice.close();
        }
        remote::sign(ctx);
        let running = self.controller.chats.iter().any(|c| c.activity.running());
        if self.closing && !running {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if running || self.controller.voice.open() {
            // Progress comes in between frames. Motion needs a full rate, and
            // only while somebody can see it. A page at rest wakes on events
            // and only ticks a slow clock for the elapsed time.
            let shown = ctx.input(|i| i.focused) && !self.canvas.still;
            let delay = if self.canvas.still {
                Duration::from_millis(250)
            } else if shown {
                Duration::from_millis(16)
            } else {
                Duration::from_millis(32)
            };
            ctx.request_repaint_after(delay);
        }
    }

    fn on_exit(&mut self) {
        let controller = &mut self.controller;
        controller.voice.close();
        for chat in &mut controller.chats {
            chat.cancel();
        }
        if let Err(error) = settle(&mut controller.chats, &controller.sessions) {
            eprintln!("{error}");
        }
    }
}

/// Close the window with its button, without a display.
#[cfg(test)]
pub(in crate::native) fn close(controller: Controller) {
    let mut window = Window {
        controller,
        canvas: Canvas::default(),
        closing: true,
        needs: 0,
        size: 0.,
        zoom: 1.,
    };
    eframe::App::on_exit(&mut window);
}

#[derive(Default)]
pub(in crate::native) struct Canvas {
    pub(in crate::native) events: VecDeque<Event>,
    page: usize,
    overflow: usize,
    /// The shader pipeline is ready.
    lights: bool,
    /// The settings turn its light off.
    dim: bool,
    /// Draw every state at rest.
    still: bool,
    /// The graphics interface and the adapter.
    pub(in crate::native) renderer: String,
    /// The chosen row of the settings page, how far the page is scrolled, and
    /// its size.
    settings: Option<(usize, f32, egui::Vec2)>,
    busy: bool,
    running: bool,
    now: f64,
    step: f32,
    flow: f32,
    frame: u64,
    slot: u32,
    sent: Option<f64>,
    seen: HashMap<Id, (f64, u64)>,
    sections: HashMap<Id, (Arc<Vec<Section>>, u64)>,
    /// Proposal message indices shown as their exact quoted text.
    pub(in crate::native) proposal_raw: HashSet<usize>,
    offset: Option<f32>,
    followed: bool,
    copied: Option<(Id, f64)>,
    search: Option<Search>,
    draft_pick: Option<(usize, usize)>,
    pick_anchor: Option<usize>,
    pending_copy: bool,
    /// The row that a click chose, and where its message stood. The page
    /// keeps it there when its output opens.
    pub(in crate::native) chosen: Option<Opens>,
    held: Option<(usize, f32)>,
    hand: remote::Hand,
}

impl Canvas {
    pub(in crate::native) fn adopt(&mut self, now: &Values) {
        self.dim = !now.effects;
        self.still = !now.motion;
    }

    fn begin(&mut self, ctx: &Context, busy: bool, running: bool) {
        let now = ctx.input(|i| i.time);
        // A page at rest draws no frames. Light goes on from where it stopped.
        self.step = (now - self.now).clamp(0., 0.05) as f32;
        self.now = now;
        if !self.still {
            self.flow = (self.flow + self.step) % 3600.;
        }
        if busy && !self.busy && self.frame > 0 {
            self.sent = Some(now);
        }
        self.busy = busy;
        self.running = running;
        self.frame += 1;
        self.slot = 1;
        self.followed = false;
        self.hand.clear();
    }

    fn end(&mut self) {
        let frame = self.frame;
        self.seen.retain(|_, (_, last)| *last == frame);
        self.sections.retain(|_, (_, last)| *last == frame);
        if !self.followed {
            self.offset = None;
        }
    }

    fn section(&self, id: Id) -> Option<Arc<Vec<Section>>> {
        self.sections.get(&id).map(|(sections, _)| sections.clone())
    }

    fn keep(&mut self, id: Id, sections: Arc<Vec<Section>>) {
        self.sections.insert(id, (sections, self.frame));
    }

    fn clock(&self) -> f32 {
        self.flow
    }

    /// Seconds since a part came onto the page. The first page is complete.
    fn age(&mut self, id: Id) -> f32 {
        let (now, frame) = (self.now, self.frame);
        let first = if frame == 1 { f64::NEG_INFINITY } else { now };
        let part = self.seen.entry(id).or_insert((first, frame));
        part.1 = frame;
        (now - part.0) as f32
    }

    /// Seconds since the last prompt was sent, for one wave of light.
    fn ripple(&self) -> f32 {
        match self.sent {
            Some(at) if !self.still => (self.now - at) as f32,
            _ => 9.,
        }
    }

    /// The top of the visible part of a page. It follows `target` in short
    /// steps, or at once for a pointer and for a far jump.
    fn follow(&mut self, ctx: &Context, target: f32, direct: bool, page: f32) -> f32 {
        self.followed = true;
        let from = self.offset.unwrap_or(target);
        let left = target - from;
        let next = if direct || self.still || left.abs() < 0.5 || left.abs() > page * 1.5 {
            target
        } else {
            ctx.request_repaint();
            from + left * (1. - (-self.step.max(0.008) * 18.).exp())
        };
        self.offset = Some(next);
        next
    }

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
            ScreenAction::Settings => self.press(KeyCode::F(5)),
            ScreenAction::Reset => self.push(KeyCode::Char('l'), KeyModifiers::CONTROL),
            ScreenAction::Back | ScreenAction::Cancel => self.press(KeyCode::Esc),
            ScreenAction::Create => self.push(KeyCode::Char('n'), KeyModifiers::CONTROL),
            ScreenAction::Approve => self.push(KeyCode::Char('y'), KeyModifiers::CONTROL),
            ScreenAction::Deny => self.push(KeyCode::Char('x'), KeyModifiers::CONTROL),
            ScreenAction::Attend => self.push(KeyCode::Char('g'), KeyModifiers::CONTROL),
            ScreenAction::Record => self.push(KeyCode::Char('r'), KeyModifiers::CONTROL),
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
        if self.search.is_some() {
            self.search_key(input);
            return;
        }
        match input {
            egui::Event::Copy => {
                if self.draft_pick.is_some() {
                    self.pending_copy = true;
                } else {
                    self.push(KeyCode::Char('c'), KeyModifiers::CONTROL);
                }
            }
            egui::Event::Cut => {
                self.draft_pick = None;
                self.pick_anchor = None;
                self.push(KeyCode::Char('x'), KeyModifiers::CONTROL);
            }
            egui::Event::Paste(text) | egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                self.draft_pick = None;
                self.pick_anchor = None;
                self.events.push_back(Event::Paste(text.clone()));
            }
            egui::Event::Text(text) => {
                self.draft_pick = None;
                self.pick_anchor = None;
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
                let ctrl = modifiers.ctrl || modifiers.command;
                if *key == Key::F && ctrl && !repeat {
                    self.search = Some(Search::default());
                    return;
                }
                if *key == Key::C && ctrl && !repeat && self.draft_pick.is_some() {
                    self.pending_copy = true;
                    return;
                }
                // GUI users add newlines with Shift+Enter, the same edit as Ctrl+J.
                if *key == Key::Enter && modifiers.shift {
                    self.draft_pick = None;
                    self.pick_anchor = None;
                    self.push(KeyCode::Char('j'), KeyModifiers::CONTROL);
                    return;
                }
                let mut mods = KeyModifiers::NONE;
                if modifiers.shift {
                    mods |= KeyModifiers::SHIFT;
                }
                if ctrl {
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
                    Key::F5 => KeyCode::F(5),
                    Key::F6 => KeyCode::F(6),
                    Key::C
                    | Key::D
                    | Key::E
                    | Key::G
                    | Key::J
                    | Key::L
                    | Key::N
                    | Key::O
                    | Key::R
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
                self.draft_pick = None;
                self.pick_anchor = None;
                self.push(code, mods);
            }
            _ => {}
        }
    }

    /// While the search overlay is open every key edits the query, not the chat.
    fn search_key(&mut self, input: &egui::Event) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        match input {
            egui::Event::Paste(text) | egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                let at = search
                    .query
                    .char_indices()
                    .nth(search.cursor)
                    .map_or(search.query.len(), |(index, _)| index);
                search.query.insert_str(at, &clean);
                search.cursor += clean.chars().count();
                search.active = 0;
                search.follow = true;
            }
            egui::Event::Text(text) => {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                let at = search
                    .query
                    .char_indices()
                    .nth(search.cursor)
                    .map_or(search.query.len(), |(index, _)| index);
                search.query.insert_str(at, &clean);
                search.cursor += clean.chars().count();
                search.active = 0;
                search.follow = true;
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let ctrl = modifiers.ctrl || modifiers.command;
                match key {
                    Key::Escape => self.search = None,
                    Key::F if ctrl => self.search = None,
                    Key::Enter if modifiers.shift => self.search_prev(),
                    Key::Enter | Key::ArrowDown => self.search_next(),
                    Key::ArrowUp => self.search_prev(),
                    Key::Backspace if search.cursor > 0 => {
                        let at = search
                            .query
                            .char_indices()
                            .nth(search.cursor - 1)
                            .map_or(0, |(index, _)| index);
                        search.query.remove(at);
                        search.cursor -= 1;
                        search.active = 0;
                        search.follow = true;
                    }
                    Key::Delete if search.cursor < search.query.chars().count() => {
                        let at = search
                            .query
                            .char_indices()
                            .nth(search.cursor)
                            .map_or(search.query.len(), |(index, _)| index);
                        search.query.remove(at);
                        search.active = 0;
                        search.follow = true;
                    }
                    Key::ArrowLeft if search.cursor > 0 => search.cursor -= 1,
                    Key::ArrowRight if search.cursor < search.query.chars().count() => {
                        search.cursor += 1;
                    }
                    Key::Home => search.cursor = 0,
                    Key::End => search.cursor = search.query.chars().count(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn search_next(&mut self) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        search.active = (search.active + 1) % search.total.max(1);
        search.follow = true;
    }

    fn search_prev(&mut self) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        search.active = (search.active + search.total.max(1) - 1) % search.total.max(1);
        search.follow = true;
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
