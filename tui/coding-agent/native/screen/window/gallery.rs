//! Pictures of the real pages, drawn on the GPU without a window. Set
//! `ENTAXIS_GALLERY` to a directory and run the ignored test.
use super::super::{
    super::audio::tests as audio,
    Activity, Message, SessionRow,
    tests::{members, sample, settings, subagents},
};
use super::*;
use agents_runtime::native::{Progress, Usage, protocol::Tool, repl::Need};
use eframe::{
    egui::{FullOutput, Pos2, RawInput, Rect, Vec2, mutex::RwLock},
    egui_wgpu::{RenderState, Renderer, ScreenDescriptor},
    icon_data::IconDataExt,
    wgpu,
};
use std::{
    path::PathBuf,
    pin::pin,
    sync::Arc,
    task::{Poll, Waker},
    time::Instant,
};

const ANSWER: &str = "\
# Retry policy

The client retries **only** on `503`, with *full* jitter. A ~~fixed~~ delay \
made every client return at once. See [the design](https://example.com/retry) \
and `src/client/retry.rs`.

## What changed

| Case | Before | After | Attempts |
|:-----|:------:|-------|---------:|
| `503` with `Retry-After` | ignored | **waits** for the header, up to 30 s | 5 |
| `500` ❌ | retried | returned to the caller | 1 |
| Timeout | retried | retried when the call is *idempotent*, which the caller declares | 3 |

- One budget covers all attempts
  - A cancelled call stops the wait
  - The budget comes from `Options::deadline`
- Each wait is recorded

1. Read the header
2. Clamp it to the budget
10. Return the last error

- [x] Unit tests
- [ ] Load test

🚀 Ready for review 👩‍💻👍🏽 — ⚠️ the load test is still open, ✅ `cargo test` passes in 🇩🇪 and 🇫🇷.

> [!WARNING]
> A proxy that rewrites `503` to `500` hides the retry.

> Quoted text keeps a quiet tone.

```rust
/// Wait before the next attempt.
pub fn delay(attempt: u32, base: Duration) -> Duration {
    let cap = base * 2u32.pow(attempt.min(6)); // 64 times
    if cap.is_zero() { return base; }
    Duration::from_millis(random(0, cap.as_millis() as u64))
}
```

---

The table above has the full list.
";

const SOURCE: &str = "\
//! Retries of the client.
use std::time::Duration;

pub struct Options {
    pub attempts: u32,
    pub deadline: Duration,
}

/// Wait before the next attempt.
pub fn delay(attempt: u32, base: Duration) -> Duration {
    let cap = base * 2u32.pow(attempt.min(6)); // 64 times
    if cap.is_zero() { return base; }
    Duration::from_millis(random(0, cap.as_millis() as u64))
}
";

const FOUND: &str = "\
src/client/retry.rs:31: let after = headers.get(\"Retry-After\");
src/client/retry.rs:44: // Retry-After wins over the computed delay.
docs/limits.md:12: The server sends Retry-After with each 503.
";

fn ready<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    let mut cx = std::task::Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = work.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

fn state() -> RenderState {
    let instance = wgpu::Instance::new(&Default::default());
    let adapter = ready(instance.request_adapter(&Default::default())).expect("adapter");
    let (device, queue) = ready(adapter.request_device(&Default::default(), None)).expect("device");
    let target_format = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = Renderer::new(&device, target_format, None, 1, true);
    RenderState {
        available_adapters: Vec::new(),
        adapter,
        device,
        queue,
        target_format,
        renderer: Arc::new(RwLock::new(renderer)),
    }
}

struct Studio {
    state: RenderState,
    folder: PathBuf,
}

/// One picture: `scroll` in points from the end, `pointer` in points.
struct Shot<'a> {
    name: &'a str,
    size: Vec2,
    scale: f32,
    theme: Theme,
    scroll: usize,
    pointer: Option<Pos2>,
}

impl Studio {
    fn upload(&self, output: &FullOutput) {
        let mut renderer = self.state.renderer.write();
        for (id, delta) in &output.textures_delta.set {
            renderer.update_texture(&self.state.device, &self.state.queue, *id, delta);
        }
    }

    fn take(&self, shot: Shot<'_>, view: &View<'_>) {
        let ctx = Context::default();
        fonts::install(&ctx);
        let mut canvas = Canvas {
            lights: true,
            ..Canvas::default()
        };
        let mut scroll = shot.scroll;
        let mut last = None;
        let mut spent = Duration::ZERO;
        for frame in 0..50 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, shot.size)),
                time: Some(frame as f64 / 60.),
                focused: true,
                ..RawInput::default()
            };
            input
                .viewports
                .entry(input.viewport_id)
                .or_default()
                .native_pixels_per_point = Some(shot.scale);
            if let Some(at) = shot.pointer {
                input.events.push(egui::Event::PointerMoved(at));
            }
            let start = Instant::now();
            let output = ctx.run(input, |ctx| {
                let prior = canvas.overflow;
                canvas
                    .draw(ctx, view, &mut scroll, prior, shot.theme)
                    .unwrap();
            });
            spent = start.elapsed();
            self.upload(&output);
            last = Some(output);
        }
        let output = last.unwrap();
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        let size = shot.size * shot.scale;
        let (width, height) = (size.x as u32, size.y as u32);
        let pixels = self.render(&jobs, width, height, output.pixels_per_point);
        let icon = egui::IconData {
            rgba: pixels,
            width,
            height,
        };
        let file = self.folder.join(format!("{}.png", shot.name));
        std::fs::write(&file, icon.to_png_bytes().unwrap()).unwrap();
        println!(
            "{} · layout {:.1} ms",
            file.display(),
            spent.as_secs_f64() * 1e3
        );
    }

    fn render(
        &self,
        jobs: &[egui::ClippedPrimitive],
        width: u32,
        height: u32,
        pixels_per_point: f32,
    ) -> Vec<u8> {
        let RenderState { device, queue, .. } = &self.state;
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.state.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&Default::default());
        let screen = ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point,
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut renderer = self.state.renderer.write();
        let mut work = renderer.update_buffers(device, queue, &mut encoder, jobs, &screen);
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, jobs, &screen);
        }
        let stride = (width * 4).next_multiple_of(256);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(stride * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            extent,
        );
        work.push(encoder.finish());
        queue.submit(work);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::Maintain::Wait);
        let data = buffer.slice(..).get_mapped_range();
        data.chunks(stride as usize)
            .flat_map(|row| row[..width as usize * 4].iter().copied())
            .collect()
    }
}

const HANDED: &str = "The app runs no checks. Run this yourself: task test";

enum Beat {
    Event(Progress),
    Text,
    Ask,
    Decide,
    Time,
    End,
    Fail,
}

enum Stage {
    Reading,
    Asking,
    Checked,
    Failed,
    Done,
}

/// A prompt with two or three model calls and tools between them.
fn work(stage: Stage, log: &mut Vec<Message>) -> Activity {
    let mut activity = Activity::default();
    let start = Instant::now();
    activity.start("Explain the retry policy of the client");
    activity.most = 64;
    let mut step = |ms: u64, beat: Beat| {
        activity.stamp(start + Duration::from_millis(ms));
        match beat {
            Beat::Event(event) => activity.observe(&event, true, log),
            Beat::Text => activity.text(),
            Beat::Ask => activity.ask(),
            Beat::Decide => {
                activity.resume();
            }
            Beat::Time => {}
            Beat::End => activity.end(&Ok("ok".into())),
            Beat::Fail => activity.end(&Err("no answer".into())),
        }
    };
    let tool = |tool, target: &str| {
        Beat::Event(Progress::Tool {
            tool,
            target: target.into(),
            to: None,
        })
    };
    let usage = |turns| {
        Beat::Event(Progress::Charged(Usage {
            units: 4200 * turns,
            input: 5120 * turns,
            output: 640 * turns,
            turns,
            thinking: None,
        }))
    };
    let call = |turn| Beat::Event(Progress::Reserved { turn, ceiling: 100 });
    let result = |ok, output: &str| {
        Beat::Event(Progress::Observed {
            ok,
            output: output.into(),
        })
    };
    step(40, call(1));
    step(1900, usage(1));
    step(1950, tool(Tool::ReadFile, "src/client/retry.rs"));
    step(1960, tool(Tool::Search, "Retry-After"));
    step(1970, tool(Tool::ReadFile, "docs/missing.md"));
    step(2600, result(true, SOURCE));
    step(3400, result(true, FOUND));
    step(3500, result(false, "No file at docs/missing.md"));
    step(3600, call(2));
    step(5200, Beat::Text);
    match stage {
        Stage::Reading => {
            step(6900, tool(Tool::Search, "fn delay"));
            step(8200, Beat::Time);
        }
        Stage::Asking => {
            step(6100, usage(2));
            step(6150, tool(Tool::EditFile, "src/client/retry.rs"));
            step(6160, Beat::Ask);
            step(9400, Beat::Time);
        }
        Stage::Checked => {
            step(6100, usage(2));
            step(6150, tool(Tool::EditFile, "src/client/retry.rs"));
            step(6160, Beat::Ask);
            step(12_300, Beat::Decide);
            step(12_340, result(true, "Replaced one match"));
            step(12_350, call(3));
            step(13_900, usage(3));
            step(13_910, tool(Tool::RunCheck, "test"));
            step(13_911, result(false, HANDED));
            step(13_950, call(4));
            step(14_800, Beat::Text);
            step(16_500, usage(4));
            step(16_500, Beat::End);
        }
        Stage::Failed => step(9300, Beat::Fail),
        Stage::Done => {
            step(8100, usage(2));
            step(8100, Beat::End);
        }
    }
    activity
}

fn titled(stage: Stage, title: &str) -> Activity {
    let mut activity = work(stage, &mut Vec::new());
    activity.title = title.into();
    activity
}

fn card<'a>(
    agent: &'a str,
    activity: &'a Activity,
    state: &str,
    log: &'a [Message],
    need: Need,
) -> SessionRow<'a> {
    SessionRow {
        agent,
        model: "code",
        activity,
        state: state.into(),
        log,
        spent: 8400,
        active: false,
        need,
    }
}

fn board<'a>(rows: &'a [SessionRow<'a>], done: &'a Activity) -> View<'a> {
    View {
        sessions: Some(rows),
        needs: rows.iter().filter(|row| row.need != Need::None).count(),
        activity: Some(done),
        details: true,
        spent: 8400,
        ..sample()
    }
}

#[test]
#[ignore = "needs a GPU and ENTAXIS_GALLERY"]
fn pages_as_pictures() {
    let folder = PathBuf::from(std::env::var_os("ENTAXIS_GALLERY").expect("ENTAXIS_GALLERY"));
    std::fs::create_dir_all(&folder).unwrap();
    let studio = Studio {
        state: state(),
        folder,
    };
    effects::install(&studio.state);
    let shot = |name| Shot {
        name,
        size: Vec2::new(1140., 780.),
        scale: 1.,
        theme: Theme::Terminal,
        scroll: 0,
        pointer: None,
    };
    let ready = View {
        activity: None,
        ..sample()
    };
    studio.take(
        Shot {
            pointer: Some(Pos2::new(570., 470.)),
            ..shot("welcome")
        },
        &ready,
    );
    for (name, theme) in [
        ("welcome-light", Theme::Light),
        ("welcome-warm", Theme::Warm),
        ("welcome-dark", Theme::Dark),
    ] {
        studio.take(
            Shot {
                theme,
                ..shot(name)
            },
            &ready,
        );
    }
    studio.take(
        Shot {
            size: Vec2::new(480., 420.),
            ..shot("welcome-small")
        },
        &ready,
    );

    let (open, kept) = (audio::recording(), audio::recorded());
    for (name, width, sound) in [
        ("recording", 1140., &open),
        ("recording-small", 480., &open),
        ("recorded", 1140., &kept),
    ] {
        studio.take(
            Shot {
                size: Vec2::new(width, 780.),
                ..shot(name)
            },
            &View {
                audio: Some(sound),
                ..sample()
            },
        );
    }

    let mut log = vec![Message::User(
        "Explain the retry policy of the client, and list what changed 🙏".into(),
    )];
    let done = work(Stage::Done, &mut log);
    log.push(Message::Agent(ANSWER.into()));
    log.push(Message::Summary(done.summary()));
    let chat = View {
        activity: Some(&done),
        details: true,
        spent: 8400,
        messages: &log,
        ..sample()
    };
    for (name, theme, scroll) in [
        ("answer-end", Theme::Terminal, 0),
        ("answer-middle", Theme::Terminal, 480),
        ("answer-top", Theme::Terminal, 5000),
        ("answer-light", Theme::Light, 760),
        ("answer-dark", Theme::Dark, 760),
    ] {
        studio.take(
            Shot {
                theme,
                scroll,
                ..shot(name)
            },
            &chat,
        );
    }
    studio.take(
        Shot {
            size: Vec2::new(520., 640.),
            scroll: 820,
            ..shot("answer-small")
        },
        &View {
            details: false,
            ..chat
        },
    );
    // The first part of an answer beside its `Copy`.
    let starts = [
        "I can't run it myself: I have no shell and no task runner, only file reads and writes.",
        "## A heading that is longer than one row of a small window",
        "- `task check --all` is the first item of this list, and it goes on below\n- Next",
        "```sh\ntask check\n```",
        "| Task | What it does |\n|--|--|\n| check | Reads every specification of the project |",
        "> [!NOTE]\n> A note has a name above its text.",
        "Done.",
    ];
    let mut starts: Vec<Message> = starts.map(|text| Message::Agent(text.into())).into();
    let error = "The gateway did not answer in time, so this turn ended without a reply.";
    starts.push(Message::Error(error.into()));
    studio.take(
        Shot {
            size: Vec2::new(563., 1100.),
            ..shot("answer-copy")
        },
        &View {
            messages: &starts,
            ..sample()
        },
    );
    studio.take(
        Shot {
            scale: 2.,
            size: Vec2::new(760., 620.),
            scroll: 700,
            ..shot("answer-sharp")
        },
        &View {
            details: false,
            activity: Some(&done),
            background: String::new(),
            messages: &log,
            ..sample()
        },
    );

    // A picture the reply names is a labelled box with its alt text and path.
    let picture = [Message::Agent(
        "The retry budget over time:\n\n![Retry budget over time](docs/retry-budget.png)\n\nThe chart comes from `docs/retry-budget.png`.\nThe boxes above and below stay where they are.\n"
            .into(),
    )];
    studio.take(
        shot("picture"),
        &View {
            messages: &picture,
            ..sample()
        },
    );

    for (name, theme, size, details, opened) in [
        ("output", Theme::Terminal, Vec2::new(1140., 780.), true, 0),
        (
            "output-light",
            Theme::Light,
            Vec2::new(1140., 780.),
            false,
            1,
        ),
        ("output-dark", Theme::Dark, Vec2::new(1140., 780.), true, 2),
        (
            "output-small",
            Theme::Terminal,
            Vec2::new(520., 640.),
            false,
            0,
        ),
    ] {
        studio.take(
            Shot {
                theme,
                size,
                pointer: Some(Pos2::new(size.x * 0.4, 205.)),
                ..shot(name)
            },
            &View {
                activity: Some(&done),
                spent: 8400,
                messages: &log,
                details,
                opened: Some(opened),
                reveal: true,
                ..sample()
            },
        );
    }

    // A long chat has to stay cheap: compare its layout time with the others.
    let long: Vec<Message> = (0..60)
        .flat_map(|n| {
            [
                Message::User(format!("Question {n}")),
                Message::Agent(format!("{n}. {ANSWER}")),
            ]
        })
        .collect();
    studio.take(
        shot("long"),
        &View {
            messages: &long,
            ..sample()
        },
    );
    let mut mapped: Vec<Message> = long.into_iter().take(12).collect();
    mapped.insert(
        5,
        Message::Tool("read_file  docs/missing.md  failed  2ms".to_owned().into()),
    );
    mapped.insert(
        8,
        Message::Proposal("+ \"new\"\nwrite_file \"src/backoff.rs\" · create file".into()),
    );
    mapped.push(Message::Error("The gateway did not answer.".into()));
    for (name, theme, size) in [
        ("map", Theme::Terminal, Vec2::new(1140., 780.)),
        ("map-light", Theme::Light, Vec2::new(1140., 780.)),
        ("map-small", Theme::Dark, Vec2::new(520., 640.)),
    ] {
        studio.take(
            Shot {
                theme,
                size,
                scroll: 2400,
                ..shot(name)
            },
            &View {
                messages: &mapped,
                ..sample()
            },
        );
    }

    let mut log = vec![Message::User("Rename the delay function.".into())];
    let busy = work(Stage::Reading, &mut log);
    let view = View {
        activity: Some(&busy),
        details: true,
        spent: 4200,
        held: Some(30000),
        busy: true,
        status: "Reading  ·  Esc cancel",
        messages: &log,
        ..sample()
    };
    studio.take(shot("busy"), &view);
    let mut log = vec![Message::User("Rename the delay function.".into())];
    let asking = work(Stage::Asking, &mut log);
    log.push(Message::Proposal(
        "src/client/retry.rs\n- pub fn delay(attempt: u32) -> Duration {\n+ pub fn backoff(attempt: u32) -> Duration {".into(),
    ));
    studio.take(
        shot("review"),
        &View {
            audio: Some(&open),
            activity: Some(&asking),
            details: true,
            spent: 8400,
            busy: true,
            approval: true,
            read_only: false,
            status: "Ctrl+Y once  ·  Ctrl+X deny  ·  Esc cancel",
            messages: &log,
            ..sample()
        },
    );

    let chat = subagents();
    let mut leading = work(Stage::Reading, &mut Vec::new());
    leading.members = members();
    let mut part = vec![Message::User(
        "Do this part: Guide\n\nRead src/client and write guide.md.".into(),
    )];
    let member = titled(Stage::Done, "Guide");
    work(Stage::Done, &mut part);
    part.push(Message::Agent("The guide is written.".into()));
    for (name, theme, size, visited) in [
        ("sub-agents", Theme::Terminal, Vec2::new(1140., 780.), None),
        (
            "sub-agents-light",
            Theme::Light,
            Vec2::new(1140., 780.),
            None,
        ),
        ("sub-agents-small", Theme::Dark, Vec2::new(520., 640.), None),
        (
            "sub-agent",
            Theme::Terminal,
            Vec2::new(1140., 780.),
            Some(0),
        ),
        (
            "sub-agent-small",
            Theme::Dark,
            Vec2::new(520., 640.),
            Some(0),
        ),
    ] {
        let (activity, messages) = match visited {
            Some(_) => (&member, &part[..]),
            None => (&leading, &chat[..]),
        };
        studio.take(
            Shot {
                theme,
                size,
                ..shot(name)
            },
            &View {
                activity: Some(activity),
                details: true,
                spent: 8400,
                held: Some(30000),
                busy: true,
                needs: 1,
                status: "1 of 2 sub-agents ready",
                messages,
                subagents: 2,
                visited,
                ..sample()
            },
        );
    }

    let mut checks = vec![Message::User("Rename it, then run the tests.".into())];
    let checked = work(Stage::Checked, &mut checks);
    checks.push(Message::Agent(
        "`delay` is now `backoff`. Please run the tests and tell me what fails.".into(),
    ));
    checks.push(Message::Summary(checked.summary()));
    for (name, theme, size) in [
        ("steps", Theme::Terminal, Vec2::new(1440., 1000.)),
        ("steps-light", Theme::Light, Vec2::new(1440., 1000.)),
        ("steps-small", Theme::Dark, Vec2::new(520., 640.)),
    ] {
        studio.take(
            Shot {
                theme,
                size,
                ..shot(name)
            },
            &View {
                activity: Some(&checked),
                details: true,
                spent: 12600,
                messages: &checks,
                ..sample()
            },
        );
    }

    let idle = Activity::default();
    let part: String = ANSWER.split_inclusive('\n').take(9).collect();
    let live = [Message::Agent(part)];
    let reply = [Message::Agent(ANSWER.into())];
    let short = [Message::Agent("Both tests pass.".into())];
    let failed = [Message::Error("The gateway did not answer.".into())];
    let writing = titled(Stage::Reading, "Compare the two retry clients");
    let editing = titled(Stage::Asking, "Rename the delay function");
    let tested = titled(Stage::Done, "Run the tests of the client");
    let broken = titled(Stage::Failed, "Read the limits of the server");
    let rows = [
        SessionRow {
            active: true,
            ..card("Native", &done, "", &reply, Need::None)
        },
        card("Claude Code", &writing, "Responding…", &live, Need::None),
        card(
            "Native",
            &editing,
            "Open this chat to review · Edit",
            &log,
            Need::Approval,
        ),
        card("Codex", &tested, "", &short, Need::Reply),
    ];
    for (name, theme, size) in [
        ("agents", Theme::Terminal, Vec2::new(1140., 780.)),
        ("agents-light", Theme::Light, Vec2::new(1140., 780.)),
        ("agents-dark", Theme::Dark, Vec2::new(1440., 1000.)),
        ("agents-small", Theme::Terminal, Vec2::new(520., 640.)),
    ] {
        studio.take(
            Shot {
                theme,
                size,
                pointer: Some(Pos2::new(size.x * 0.4, size.y * 0.5)),
                ..shot(name)
            },
            &board(&rows, &done),
        );
    }
    studio.take(shot("agents-two"), &board(&rows[..2], &done));
    let many: Vec<_> = (0..12)
        .map(|n| match n % 4 {
            0 => card("Native", &done, "", &reply, Need::None),
            1 => card("Codex", &writing, "Responding…", &live, Need::None),
            2 => card("Claude Code", &broken, "", &failed, Need::Failure),
            _ => card("Native", &idle, "", &[], Need::None),
        })
        .collect();
    studio.take(shot("agents-many"), &board(&many, &done));
    let (page, older) = (settings(false), settings(true));
    for (name, theme, size, selected, page) in [
        (
            "settings",
            Theme::Terminal,
            Vec2::new(1280., 860.),
            1,
            &page,
        ),
        (
            "settings-light",
            Theme::Light,
            Vec2::new(1280., 860.),
            4,
            &page,
        ),
        (
            "settings-dark",
            Theme::Dark,
            Vec2::new(1280., 860.),
            15,
            &page,
        ),
        (
            "settings-end",
            Theme::Terminal,
            Vec2::new(1280., 860.),
            40,
            &page,
        ),
        (
            "settings-older",
            Theme::Light,
            Vec2::new(800., 700.),
            40,
            &older,
        ),
        (
            "settings-800",
            Theme::Terminal,
            Vec2::new(800., 700.),
            0,
            &page,
        ),
        ("settings-520", Theme::Dark, Vec2::new(520., 640.), 3, &page),
        (
            "settings-520-facts",
            Theme::Terminal,
            Vec2::new(520., 640.),
            14,
            &page,
        ),
    ] {
        studio.take(
            Shot {
                theme,
                size,
                pointer: Some(Pos2::new(size.x * 0.4, 260.)),
                ..shot(name)
            },
            &View {
                settings: Some(page),
                selected: selected.min(page.rows().count() - 1),
                ..sample()
            },
        );
    }
    let menu = ["terminal", "dark", "light", "warm", "mono"].map(String::from);
    studio.take(
        shot("themes"),
        &View {
            theme_picker: Some(1),
            menu: &menu,
            messages: &log,
            ..sample()
        },
    );
}
