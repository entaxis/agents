//! A program's hand on the window. Its input enters as events of egui, one
//! step per frame, and its pictures are the frames that the GPU drew.
use super::super::{Landmark, sight};
use super::Canvas;
use crate::native::drive::{self, Input, Step, Stroke};
use agents_runtime::native::{
    Result,
    drive::{Area, Order, Reply},
};
use eframe::{
    egui::{
        self, Color32, Context, Event, FontId, IconData, Id, Key, LayerId, Modifiers,
        MouseWheelUnit, PointerButton, RawInput, Rect, Stroke as Edge, StrokeKind, Vec2,
        ViewportCommand, pos2, vec2,
    },
    icon_data::IconDataExt,
};
use std::{cell::RefCell, collections::VecDeque, mem, time::Instant};

#[derive(Default)]
pub(in crate::native) struct Hand {
    on: bool,
    /// The parts of the last frame, under the names that a person reads.
    parts: RefCell<Vec<(String, Area)>>,
    /// The events of the next frames.
    frames: VecDeque<Vec<Event>>,
    /// The size that the window has to get.
    size: Option<Vec2>,
    pictures: Vec<Order>,
}

impl Hand {
    pub(super) fn new(on: bool) -> Self {
        Self {
            on,
            ..Self::default()
        }
    }

    pub(super) fn clear(&mut self) {
        self.parts.get_mut().clear();
    }
}

fn modifiers(stroke: &Stroke) -> Modifiers {
    Modifiers {
        ctrl: stroke.ctrl,
        command: stroke.ctrl,
        shift: stroke.shift,
        ..Modifiers::NONE
    }
}

fn button(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

/// The desktop turns two shortcuts into events of their own.
fn press(stroke: &Stroke) -> Result<Vec<Event>> {
    match stroke.key.as_str() {
        "C" => return Ok(vec![Event::Copy]),
        "X" => return Ok(vec![Event::Cut]),
        _ => {}
    }
    let key = Key::from_name(&stroke.key).ok_or("unknown-key")?;
    Ok([true, false]
        .map(|pressed| button(key, modifiers(stroke), pressed))
        .into())
}

fn typed(text: &str) -> Vec<Event> {
    let mut events = Vec::new();
    for c in text.chars() {
        // Ctrl+J is the new line of the editor, and Enter sends the draft.
        let (key, mods) = if c == '\n' {
            (Some(Key::J), Modifiers::CTRL)
        } else {
            (Key::from_name(&c.to_string()), Modifiers::NONE)
        };
        events.extend(key.map(|key| button(key, mods, true)));
        if c != '\n' {
            events.push(Event::Text(c.into()));
        }
        events.extend(key.map(|key| button(key, mods, false)));
    }
    events
}

impl Canvas {
    /// Keep the place of a part for a program.
    pub(super) fn part(&self, name: &str, rect: Rect) {
        if self.hand.on {
            let area = Area {
                x: rect.left().floor() as i64,
                y: rect.top().floor() as i64,
                width: rect.width().round() as i64,
                height: rect.height().round() as i64,
            };
            self.hand.parts.borrow_mut().push((name.to_owned(), area));
        }
    }

    /// Keep the places of the marks on a track, one mark in each `cell`.
    pub(super) fn marks(&self, marks: &[Option<(Landmark, usize)>], track: Rect, cell: f32) {
        if self.hand.on {
            for (n, name) in sight::marks(marks) {
                let top = track.top() + n as f32 * cell;
                let rows = top..=top + cell - 1.;
                self.part(&name, Rect::from_x_y_ranges(track.x_range(), rows));
            }
        }
    }

    pub(in crate::native) fn drawn(&self) -> Vec<(String, Area)> {
        self.hand.parts.borrow().clone()
    }

    /// Add the next events of the program. Those of the person go first.
    pub(super) fn feed(&mut self, input: &mut RawInput) {
        if input.events.is_empty()
            && let Some(events) = self.hand.frames.pop_front()
        {
            if let Some(Event::Key { modifiers, .. }) = events.first() {
                input.modifiers = *modifiers;
            }
            input.events = events;
        }
    }

    pub(in crate::native) fn perform(&mut self, ctx: &Context, step: Step) -> Result<()> {
        let frames = &mut self.hand.frames;
        match step {
            Step::Picture(order) => {
                if self.hand.pictures.is_empty() {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                }
                self.hand.pictures.push(order);
            }
            Step::Enter(inputs) => {
                for input in inputs {
                    match input {
                        Input::Click { x, y } => {
                            let pos = pos2(x as f32, y as f32);
                            frames.push_back(vec![Event::PointerMoved(pos)]);
                            for pressed in [true, false] {
                                frames.push_back(vec![Event::PointerButton {
                                    pos,
                                    button: PointerButton::Primary,
                                    pressed,
                                    modifiers: Modifiers::NONE,
                                }]);
                            }
                        }
                        Input::Key(stroke) => frames.push_back(press(&stroke)?),
                        Input::Text(text) => frames.push_back(typed(&text)),
                        Input::Wheel { up } => frames.push_back(vec![Event::MouseWheel {
                            unit: MouseWheelUnit::Line,
                            delta: vec2(0., if up { 1. } else { -1. }),
                            modifiers: Modifiers::NONE,
                        }]),
                        Input::Size {
                            width: width @ 480..=8000,
                            height: height @ 420..=8000,
                        } => {
                            let size = vec2(width as f32, height as f32);
                            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                            self.hand.size = Some(size);
                        }
                        Input::Size { .. } => {
                            return Err("The window has 480 by 420 points or more".into());
                        }
                    }
                }
            }
        }
        ctx.request_repaint();
        Ok(())
    }

    /// All input of the last act went through the page. An act that is `late`
    /// ends here, for example when the desktop keeps the window's size.
    pub(in crate::native) fn settled(&mut self, ctx: &Context, late: bool) -> bool {
        if late {
            self.hand.frames.clear();
            self.hand.size = None;
        }
        let (size, wheel) = ctx.input(|i| (i.screen_rect().size(), i.smooth_scroll_delta));
        self.hand
            .size
            .take_if(|wanted| (*wanted - size).abs().max_elem() < 1.);
        let settled = self.events.is_empty()
            && self.hand.frames.is_empty()
            && self.hand.size.is_none()
            && wheel == Vec2::ZERO;
        if !settled {
            ctx.request_repaint();
        }
        settled
    }

    /// Answer with the frame that the GPU gave back.
    pub(super) fn develop(&mut self, ctx: &Context) {
        let now = Instant::now();
        self.hand.pictures.retain(|order| order.until > now);
        if self.hand.pictures.is_empty() {
            return;
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        let Some(image) = image else {
            ctx.request_repaint();
            return;
        };
        let picture = IconData {
            rgba: image.as_raw().to_vec(),
            width: image.width() as u32,
            height: image.height() as u32,
        };
        let picture = picture.to_png_bytes();
        for order in mem::take(&mut self.hand.pictures) {
            match &picture {
                Ok(png) => order.image(png.clone()),
                Err(why) => order.answer(Reply::Refused(why.clone())),
            }
        }
    }
}

/// A frame and a label over every page while a program can use the window.
/// The label stands in the margin below the page.
pub(super) fn sign(ctx: &Context) {
    let Some(text) = drive::sign() else {
        return;
    };
    let layer = LayerId::new(egui::Order::Foreground, Id::new("remote-control"));
    let p = ctx.layer_painter(layer);
    let bounds = ctx.screen_rect();
    let tint = Color32::from_rgb(0xff, 0x8a, 0x4c);
    let ink = Color32::from_rgb(0x1b, 0x12, 0x0c);
    p.rect_stroke(bounds, 0, Edge::new(2_f32, tint), StrokeKind::Inside);
    let label = p.layout_no_wrap(text.into(), FontId::proportional(11.), ink);
    let size = label.size();
    let tab = Rect::from_min_size(
        pos2(
            bounds.center().x - size.x / 2. - 10.,
            bounds.bottom() - size.y,
        ),
        size + vec2(20., 0.),
    );
    p.rect_filled(tab, 3, tint);
    p.galley(tab.min + vec2(10., 0.), label, ink);
}

#[cfg(test)]
mod tests {
    use super::super::super::{Call, Message, Theme, View, sight, tests::sample};
    use super::*;
    use crossterm::event::{Event as Entry, KeyCode, KeyModifiers};

    /// Draw frames as the window does until the act is over.
    fn act(ctx: &Context, canvas: &mut Canvas, inputs: Vec<Input>) -> Vec<Entry> {
        work(ctx, canvas, &sample(), &mut 0, inputs)
    }

    fn work(
        ctx: &Context,
        canvas: &mut Canvas,
        view: &View<'_>,
        scroll: &mut usize,
        inputs: Vec<Input>,
    ) -> Vec<Entry> {
        canvas.perform(ctx, Step::Enter(inputs)).unwrap();
        for _ in 0..20 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(900., 700.))),
                ..RawInput::default()
            };
            canvas.feed(&mut input);
            let _ = ctx.run(input, |ctx| {
                let events = ctx.input(|i| i.events.clone());
                for event in &events {
                    canvas.key(event);
                }
                let prior = canvas.overflow;
                canvas
                    .draw(ctx, view, scroll, prior, Theme::Terminal)
                    .unwrap();
            });
            if canvas.hand.frames.is_empty() {
                return canvas.events.drain(..).collect();
            }
        }
        panic!("the act does not end");
    }

    fn page(canvas: &Canvas) -> agents_runtime::native::drive::Sight {
        sight(&sample(), Theme::Terminal, 0, &[], &canvas.drawn(), true).unwrap()
    }

    #[test]
    fn a_program_opens_an_output_and_goes_to_a_mark() {
        let ctx = Context::default();
        let mut canvas = Canvas {
            hand: Hand::new(true),
            still: true,
            ..Canvas::default()
        };
        let call = Call {
            text: "read_file  a.txt  ✓  1ms".into(),
            output: Some("one".into()),
            ..Call::default()
        };
        let long = ["A line"; 90].join("\n\n");
        let log = [
            Message::User("Go".into()),
            Message::Tool(call),
            Message::Agent(long.clone()),
            Message::User("On".into()),
            Message::Agent(long),
        ];
        let view = View {
            messages: &log,
            opened: Some(0),
            ..sample()
        };
        let click = |canvas: &Canvas, name: &str| {
            let drawn = canvas.drawn();
            let part = drawn.iter().find(|(part, _)| part == name);
            let area = part.unwrap_or_else(|| panic!("{name} in {drawn:?}")).1;
            vec![Input::Click {
                x: area.x + area.width / 2,
                y: area.y + area.height / 2,
            }]
        };
        let mut scroll = 0;
        let rest = vec![Input::Key(Stroke {
            ctrl: false,
            shift: false,
            key: "F2".into(),
        })];
        work(&ctx, &mut canvas, &view, &mut scroll, rest);
        assert!(!canvas.drawn().iter().any(|(name, _)| name == "Output 1"));
        let first = click(&canvas, "Prompt mark 1");
        work(&ctx, &mut canvas, &view, &mut scroll, first);
        assert_eq!(scroll, canvas.overflow);
        let output = click(&canvas, "Open output");
        work(&ctx, &mut canvas, &view, &mut scroll, output);
        assert_eq!(canvas.chosen, None);
        let row = click(&canvas, "Output 1");
        work(&ctx, &mut canvas, &view, &mut scroll, row);
        assert_eq!(canvas.chosen, Some(0));
    }

    #[test]
    fn a_program_clicks_the_parts_and_types_like_a_person() {
        let ctx = Context::default();
        let mut canvas = Canvas {
            hand: Hand::new(true),
            still: true,
            ..Canvas::default()
        };
        let key = |name: &str, ctrl| {
            Input::Key(Stroke {
                ctrl,
                shift: false,
                key: name.into(),
            })
        };
        assert_eq!(act(&ctx, &mut canvas, vec![key("F2", false)]).len(), 1);

        let sight = page(&canvas);
        let part = |name: &str| sight.parts.iter().find(|p| p.name == name).unwrap();
        assert!(part("editor").area.is_some());
        let area = part("Agents").area.unwrap();
        let click = Input::Click {
            x: area.x + area.width / 2,
            y: area.y + area.height / 2,
        };
        let clicked = act(&ctx, &mut canvas, vec![click]);
        assert!(matches!(clicked[..], [Entry::Key(k)] if k.code == KeyCode::F(3)));

        let entered = act(
            &ctx,
            &mut canvas,
            vec![Input::Text("Aé\n".into()), key("X", true), key("Y", true)],
        );
        let entered: Vec<_> = entered
            .iter()
            .map(|event| match event {
                Entry::Key(k) => (k.code, k.modifiers),
                other => panic!("{other:?}"),
            })
            .collect();
        let ctrl = KeyModifiers::CONTROL;
        assert_eq!(
            entered,
            [
                (KeyCode::Char('A'), KeyModifiers::NONE),
                (KeyCode::Char('é'), KeyModifiers::NONE),
                (KeyCode::Char('j'), ctrl),
                (KeyCode::Char('x'), ctrl),
                (KeyCode::Char('y'), ctrl),
            ]
        );
    }

    #[test]
    fn a_window_without_the_option_keeps_no_parts() {
        let ctx = Context::default();
        let mut canvas = Canvas::default();
        let view = sample();
        let _ = ctx.run(RawInput::default(), |ctx| {
            canvas.draw(ctx, &view, &mut 0, 0, Theme::Terminal).unwrap();
        });
        assert!(canvas.drawn().is_empty());
        assert!(drive::sign().is_none());
    }
}
