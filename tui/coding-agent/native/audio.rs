//! The recorder of the two clients. The generated Recorder holds the state;
//! this file opens and closes the streams it names. Only the key press of
//! the control and the menu of `/audio` call it.
use super::settings::{Preferences, Values};
use agents_runtime::native::{
    Result,
    audio::{
        Action, Capture, Choice, Device, Devices, Page, Phase, Playback, Problem, Recorder, length,
        level, tone,
    },
    settings::Setting,
};
use std::{collections::VecDeque, time::Duration};

/// The levels a client can draw, the newest last.
const LEVELS: usize = 48;

/// What the page shows of the recorder.
pub(super) struct Sound {
    pub page: Page,
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub levels: VecDeque<i64>,
}

#[derive(Default)]
pub(super) struct Voice {
    recorder: Recorder,
    capture: Option<Capture>,
    playback: Option<Playback>,
    kept: Vec<i16>,
    levels: VecDeque<i64>,
    /// The length at the newest level.
    drawn: i64,
    choices: Vec<Choice>,
}

type Found = std::result::Result<Devices, Problem>;

impl Voice {
    pub(super) fn sound(&self, review: bool) -> Result<Sound> {
        Ok(Sound {
            page: self.recorder.page(review)?,
            levels: self.levels.clone(),
        })
    }

    /// A stream is open. The page then needs a steady look at it.
    pub(super) fn open(&self) -> bool {
        self.capture.is_some() || self.playback.is_some()
    }

    /// The one control: record, or stop what runs. A client that a program
    /// can use does not even look for a microphone.
    pub(super) fn toggle(&mut self, driven: bool, device: &str) -> Result<()> {
        if self.open() {
            return self.stop();
        }
        if driven {
            return self.recorder.record(true, device, &[]);
        }
        self.record(device, Devices::scan())
    }

    fn record(&mut self, device: &str, found: Found) -> Result<()> {
        let found = match found {
            Ok(found) => found,
            Err(problem) => return self.recorder.fail(problem),
        };
        self.recorder.record(false, device, &found.inputs)?;
        let page = self.recorder.page(false)?;
        if page.phase != Phase::Recording {
            return Ok(());
        }
        self.kept.clear();
        self.levels.clear();
        self.drawn = 0;
        guard(&page.target);
        let limit = Duration::from_millis(page.limit as u64);
        match Capture::start(&page.target, limit) {
            Ok(capture) => self.capture = Some(capture),
            Err(problem) => self.recorder.fail(problem)?,
        }
        Ok(())
    }

    fn play(&mut self, test: bool, device: &str, outputs: &[Device]) -> Result<()> {
        self.recorder.play(test, device, outputs)?;
        let page = self.recorder.page(false)?;
        if page.phase != Phase::Playing {
            return Ok(());
        }
        guard(&page.target);
        let started = if test {
            Playback::start(&page.target, &tone())
        } else {
            Playback::start(&page.target, &self.kept)
        };
        match started {
            Ok(playback) => self.playback = Some(playback),
            Err(problem) => self.recorder.fail(problem)?,
        }
        Ok(())
    }

    /// Close the stream first, then tell the model.
    fn stop(&mut self) -> Result<()> {
        self.playback = None;
        self.keep()?;
        if matches!(
            self.recorder.page(false)?.phase,
            Phase::Recording | Phase::Playing
        ) {
            self.recorder.finish()?;
        }
        Ok(())
    }

    /// Close the microphone and hold what it heard.
    fn keep(&mut self) -> Result<()> {
        if let Some(capture) = self.capture.take() {
            self.kept = capture.finish();
            // At the limit the model has closed the recording itself.
            if self.recorder.page(false)?.phase == Phase::Recording {
                self.recorder.heard(length(&self.kept), level(&self.kept))?;
            }
        }
        Ok(())
    }

    /// Follow the open stream. A page that does not show it closes it.
    pub(super) fn poll(&mut self, shown: bool) -> Result<bool> {
        if !self.open() {
            return Ok(false);
        }
        if !shown {
            self.stop()?;
            return Ok(true);
        }
        let ended = if let Some(capture) = &self.capture {
            let progress = capture.progress();
            if progress.ended.is_none() {
                self.recorder.heard(progress.length, progress.level)?;
                if progress.length >= self.drawn + 40 {
                    self.drawn = progress.length;
                    if self.levels.len() == LEVELS {
                        self.levels.pop_front();
                    }
                    self.levels.push_back(progress.level);
                }
                if self.recorder.page(false)?.phase != Phase::Recording {
                    self.keep()?;
                    return Ok(true);
                }
            }
            progress.ended
        } else {
            self.playback.as_ref().and_then(Playback::ended)
        };
        match ended {
            None => return Ok(false),
            Some(None) => self.stop()?,
            Some(Some(problem)) => {
                self.keep()?;
                self.playback = None;
                self.recorder.fail(problem)?;
            }
        }
        Ok(true)
    }

    /// The entries of the menu. Without a device list there is none, and the
    /// page names the problem.
    pub(super) fn menu(&mut self, now: &Values) -> Result<Vec<String>> {
        self.stop()?;
        match Devices::scan() {
            Ok(found) => {
                self.choices = self
                    .recorder
                    .choices(&now.microphone, &now.output, &found)?;
            }
            Err(problem) => {
                self.choices.clear();
                self.recorder.fail(problem)?;
            }
        }
        Ok(self.choices.iter().map(|c| c.label.clone()).collect())
    }

    /// The settings keep the choice of a device.
    pub(super) fn choose(&mut self, index: usize, prefs: &mut Preferences) -> Result<()> {
        let choice = self.choices.get(index).ok_or("no-match")?.clone();
        let setting = match choice.action {
            Action::Play | Action::Tone => {
                return match Devices::scan() {
                    Ok(found) => self.play(
                        choice.action == Action::Tone,
                        &prefs.now.output,
                        &found.outputs,
                    ),
                    Err(problem) => self.recorder.fail(problem),
                };
            }
            Action::Delete => {
                self.recorder.delete()?;
                self.kept = Vec::new();
                return Ok(());
            }
            Action::Input => Setting::Microphone,
            Action::Output => Setting::Output,
        };
        self.recorder.dismiss()?;
        if prefs.look(setting, &choice.device.ok_or("no-match")?)? {
            Ok(())
        } else {
            Err("settings-not-saved".into())
        }
    }

    /// Clear the message of a failure.
    pub(super) fn dismiss(&mut self) -> Result<()> {
        if self.open() {
            return Ok(());
        }
        self.recorder.dismiss()
    }

    /// The client ends: no stream and no recording stay.
    pub(super) fn close(&mut self) {
        let _ = self.stop();
        let _ = self.recorder.delete();
        self.kept = Vec::new();
    }
}

/// A test must never reach the devices of the machine it runs on.
fn guard(device: &str) {
    assert!(
        !cfg!(test) || device.starts_with("entaxis-test-"),
        "{device} is a real device"
    );
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use agents_runtime::native::audio::{Control, RATE};
    use std::{
        io::{Read, Write},
        process::{Child, Command, Stdio},
        thread::JoinHandle,
        time::Instant,
    };

    fn sound(phase: Phase, line: &str, control: &str) -> Sound {
        Sound {
            page: Page {
                phase,
                line: line.into(),
                control: Some(Control {
                    action: "record".into(),
                    label: control.into(),
                    shortcut: "Ctrl+R".into(),
                }),
                target: String::new(),
                level: 62,
                length: 7400,
                limit: 120_000,
            },
            levels: VecDeque::new(),
        }
    }

    /// An open microphone, for pictures and page tests.
    pub(in super::super) fn recording() -> Sound {
        Sound {
            levels: (0..LEVELS as i64)
                .map(|i| 34 + (i * 37) % 50 - (i * 11) % 23)
                .collect(),
            ..sound(
                Phase::Recording,
                "Recording 0:07 of 2:00 · Ctrl+R stops · stays in memory, never leaves this computer · Desk microphone",
                "Stop",
            )
        }
    }

    pub(in super::super) fn recorded() -> Sound {
        sound(
            Phase::Recorded,
            "Recorded 0:07 · /audio to play or delete",
            "Record",
        )
    }

    fn run(program: &str, words: &[&str]) -> String {
        let output = Command::new(program).args(words).output().unwrap();
        assert!(output.status.success(), "{program} {words:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    /// A PipeWire for one test: an output, and a microphone that hears it.
    /// The profile `policy` links streams and looks for no device. The long
    /// cycle leaves time for a pool that stops its jobs for a part of each
    /// tenth of a second.
    const SERVICE: &str = r#"
        context.properties = {
            core.daemon = true
            core.name = pipewire-0
            support.dbus = false
            default.clock.quantum = 8192
            default.clock.min-quantum = 8192
            default.clock.max-quantum = 8192
        }
        context.spa-libs = {
            audio.convert.* = audioconvert/libspa-audioconvert
            audio.adapt = audioconvert/libspa-audioconvert
            support.* = support/libspa-support
        }
        context.modules = [
            { name = libpipewire-module-protocol-native }
            { name = libpipewire-module-metadata }
            { name = libpipewire-module-spa-node-factory }
            { name = libpipewire-module-client-node }
            { name = libpipewire-module-access }
            { name = libpipewire-module-adapter }
            { name = libpipewire-module-link-factory }
            { name = libpipewire-module-session-manager }
        ]
        context.objects = [
            { factory = adapter args = {
                factory.name = support.null-audio-sink
                node.name = entaxis-test-out media.class = Audio/Sink
                object.linger = true audio.position = [ MONO ] } }
            { factory = adapter args = {
                factory.name = support.null-audio-sink
                node.name = entaxis-test-mic media.class = Audio/Source/Virtual
                object.linger = true audio.position = [ MONO ] } }
        ]
        context.exec = [ { path = wireplumber args = "--profile policy" } ]
    "#;
    const OUT: &str = "entaxis-test-out";
    const MIC: &str = "entaxis-test-mic";
    const PRIVATE: &str = "entaxis-sound-";

    /// Whether this process sees the service of a test and nothing else. If
    /// it does not, this starts one and runs the test there, in a process of
    /// its own: every tool finds the service through the environment.
    fn cable() -> bool {
        let dir = std::env::var("PIPEWIRE_RUNTIME_DIR").unwrap_or_default();
        if !dir.contains(PRIVATE) {
            serve();
            return false;
        }
        let only =
            |list: &[Device], name| list.len() == 1 && list[0].name == name && list[0].preferred;
        until("virtual device", || {
            Devices::scan().is_ok_and(|d| only(&d.inputs, MIC) && only(&d.outputs, OUT))
        });
        let ends = [format!("{OUT}:monitor_MONO"), format!("{MIC}:input_MONO")];
        run("pw-link", &[&ends[0], &ends[1]]);
        true
    }

    fn serve() {
        let thread = std::thread::current();
        let test = thread.name().unwrap();
        for program in [
            "bwrap",
            "pipewire",
            "wireplumber",
            "pw-cli",
            "pw-dump",
            "pw-link",
            "pw-play",
            "pw-record",
        ] {
            let found = Command::new(program).arg("--version").output();
            assert!(
                found.is_ok_and(|o| o.status.success()),
                "not run: {test}: {program} is missing"
            );
        }
        // A socket path has room for 107 bytes.
        let state = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        let dir = tempfile::Builder::new()
            .prefix(PRIVATE)
            .tempdir_in(state.join(".local/state"))
            .unwrap();
        let (dir, config) = (dir.path(), dir.path().join("service.conf"));
        std::fs::write(&config, SERVICE).unwrap();
        // It sees no device and no service of this computer, and it ends
        // with this thread, also when that is killed.
        let mut service = Command::new("bwrap")
            .args(["--die-with-parent", "--ro-bind", "/", "/", "--dev", "/dev"])
            .args(["--tmpfs", "/run", "--bind"])
            .args([dir, dir])
            .args(["pipewire", "-c"])
            .arg(&config)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .envs(["HOME", "XDG_RUNTIME_DIR", "PIPEWIRE_RUNTIME_DIR"].map(|name| (name, dir)))
            .envs(["PIPEWIRE_DEBUG", "WIREPLUMBER_DEBUG"].map(|name| (name, "0")))
            .spawn()
            .unwrap();
        let ran = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "--nocapture", test])
            .env("PIPEWIRE_RUNTIME_DIR", dir)
            .status();
        let _ = service.kill();
        let _ = service.wait();
        assert!(ran.unwrap().success(), "{test} failed in its own process");
    }

    fn unplug_microphone() {
        run("pw-cli", &["destroy", MIC]);
    }

    /// The reference on the other side of the adapter: the PipeWire tools
    /// at another rate and format than the adapter uses.
    fn reference(program: &str, device: &str, more: &str) -> Command {
        let mut command = Command::new(program);
        command
            .args(["--raw", "--format", "f32", "--rate", "48000"])
            .args(["--channels", "1", "--target", device, "--properties"])
            .arg(format!(
                "{{ node.dont-fallback=true node.dont-reconnect=true \
                 state.restore-props=false state.restore-target=false {more} }}"
            ));
        command
    }

    fn feed(device: &str, hertz: f32, seconds: f32) -> Child {
        let mut child = reference("pw-play", device, "")
            .arg("-")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let bytes: Vec<u8> = (0..(48_000. * seconds) as usize)
            .map(|i| (i as f32 / 48_000. * hertz * std::f32::consts::TAU).sin() * 0.2)
            // The end that `pw-play` can lose.
            .chain(std::iter::repeat_n(0., 9600))
            .flat_map(f32::to_le_bytes)
            .collect();
        let mut input = child.stdin.take().unwrap();
        std::thread::spawn(move || input.write_all(&bytes));
        child
    }

    /// Record the monitor of an output for some seconds. The first samples
    /// are there when this returns.
    fn monitor(device: &str, seconds: usize) -> JoinHandle<Vec<f32>> {
        let mut child = reference("pw-record", device, "stream.capture.sink=true")
            .args(["--sample-count", &(48_000 * seconds).to_string(), "-"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdout.take().unwrap();
        let mut bytes = vec![0; 4 * 4800];
        pipe.read_exact(&mut bytes).unwrap();
        // `pw-record` drops samples while its pipe is full.
        std::thread::spawn(move || {
            pipe.read_to_end(&mut bytes).unwrap();
            child.wait().unwrap();
            // It ends with 1 at its sample count, so the count is the proof.
            assert_eq!(bytes.len(), 4 * 48_000 * seconds);
            let (samples, _) = bytes.as_chunks::<4>();
            samples.iter().map(|&b| f32::from_le_bytes(b)).collect()
        })
    }

    /// The frequency and the seconds of the one sound in a recording.
    fn measure(samples: &[f32], rate: usize) -> (f32, f32) {
        let loud = |s: &f32| s.abs() > 0.02;
        let first = samples.iter().position(loud).expect("no sound");
        let last = samples.iter().rposition(loud).unwrap();
        let sound = &samples[first..=last];
        // A device goes on without a stream that is late, with silence.
        let holes: Vec<usize> = sound
            .split(|s| s.abs() >= 0.0005)
            .map(|quiet| quiet.len() * 1000 / rate)
            .filter(|&ms| ms > 0)
            .collect();
        assert!(
            holes.is_empty(),
            "device ran dry, {} holes of {holes:?} ms",
            holes.len()
        );
        let rises = sound.windows(2).filter(|w| w[0] < 0. && w[1] >= 0.).count();
        let seconds = sound.len() as f32 / rate as f32;
        (rises as f32 / seconds, seconds)
    }

    fn scaled(samples: &[i16]) -> Vec<f32> {
        samples.iter().map(|&s| f32::from(s) / 32768.).collect()
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(12), "no {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "needs the PipeWire programs"]
    fn virtual_microphone_gives_a_known_tone_at_16_khz() {
        if !cable() {
            return;
        }
        let capture = Capture::start(MIC, Duration::from_secs(3)).unwrap();
        until("sample", || capture.progress().length > 100);
        let mut source = feed(OUT, 1000., 1.5);
        let mut levels = Vec::new();
        until("end at the limit", || {
            let progress = capture.progress();
            levels.push(progress.level);
            progress.ended.is_some()
        });
        assert!(source.wait().unwrap().success());
        assert_eq!(capture.progress().ended, Some(None));
        assert!(levels.contains(&0) && levels.iter().any(|&l| l > 60));
        let samples = capture.finish();
        assert_eq!(samples.len(), 3 * RATE);
        let (hertz, seconds) = measure(&scaled(&samples), RATE);
        println!("recorded {hertz:.1} Hz for {seconds:.2} s");
        assert!((hertz - 1000.).abs() < 5., "{hertz} Hz");
        assert!((seconds - 1.5).abs() < 0.05, "{seconds} s");
    }

    #[test]
    #[ignore = "needs the PipeWire programs"]
    fn virtual_output_plays_the_test_tone_on_its_monitor() {
        if !cable() {
            return;
        }
        let listener = monitor(OUT, 3);
        let playback = Playback::start(OUT, &tone()).unwrap();
        until("end of the tone", || playback.ended().is_some());
        assert_eq!(playback.ended(), Some(None));
        let (hertz, seconds) = measure(&listener.join().unwrap(), 48_000);
        println!("played {hertz:.1} Hz for {seconds:.2} s");
        assert!((hertz - 440.).abs() < 5., "{hertz} Hz");
        assert!((seconds - 1.).abs() < 0.05, "{seconds} s");
    }

    #[test]
    #[ignore = "needs the PipeWire programs"]
    fn virtual_microphone_that_goes_away_or_is_not_shown_closes() {
        if !cable() {
            return;
        }
        let missing = Capture::start("entaxis-test-none", Duration::from_secs(9)).unwrap();
        until("refusal", || missing.progress().ended.is_some());
        assert_eq!(missing.progress().ended, Some(Some(Problem::Missing)));

        let unseen = Capture::start(MIC, Duration::from_secs(9)).unwrap();
        std::thread::sleep(Duration::from_millis(2600));
        assert_eq!(unseen.progress().ended, Some(Some(Problem::Hidden)));

        let capture = Capture::start(MIC, Duration::from_secs(9)).unwrap();
        until("sample", || capture.progress().length > 300);
        unplug_microphone();
        until("loss", || capture.progress().ended.is_some());
        assert_eq!(capture.progress().ended, Some(Some(Problem::Gone)));
        assert!(length(&capture.finish()) > 300);
    }

    /// The window without a display: keys and clicks reach the same
    /// controller as in the terminal.
    #[cfg(feature = "gpu")]
    mod window {
        use super::super::super::{
            Controller, Surface, drive::Remote, screen::window::Canvas, settings::Preferences,
        };
        use super::*;
        use agents_runtime::native::Run;
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
        use eframe::egui::{self, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};

        struct Client {
            controller: Controller,
            canvas: Canvas,
            ctx: egui::Context,
            texts: Vec<(String, Pos2)>,
            clock: Instant,
            settings: tempfile::TempDir,
        }

        impl Client {
            fn new() -> Self {
                let run = Run {
                    gateway: "/nonexistent/entaxis-test".into(),
                    model: "code".into(),
                    instructions: String::new(),
                    workspace: None,
                    #[cfg(feature = "worker")]
                    task: None,
                    allowed: None,
                    reviewer: true,
                    delegates: false,
                    max_turns: 1,
                    budget: 1,
                    timeout: Duration::from_secs(1),
                };
                let mut controller = Controller::new(run, &[], false, false).unwrap();
                // A test neither uses nor changes the settings of the user.
                let settings = tempfile::tempdir().unwrap();
                let folder = Some(settings.path().into());
                controller.prefs = Preferences::at(folder, None, &[], &[]).unwrap();
                Self {
                    controller,
                    canvas: Canvas::default(),
                    ctx: egui::Context::default(),
                    texts: Vec::new(),
                    clock: Instant::now(),
                    settings,
                }
            }

            fn frame(&mut self, events: Vec<egui::Event>) {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1140., 780.))),
                    time: Some(self.clock.elapsed().as_secs_f64()),
                    focused: true,
                    events,
                    ..RawInput::default()
                };
                let (controller, canvas) = (&mut self.controller, &mut self.canvas);
                let output = self.ctx.run(input, |ctx| {
                    controller
                        .pump(Surface::Window(canvas, ctx), false)
                        .unwrap();
                });
                self.texts = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Text(t) => {
                            Some((t.galley.job.text.clone(), t.pos + t.galley.size() / 2.))
                        }
                        _ => None,
                    })
                    .collect();
            }

            fn press(&mut self, code: KeyCode, mods: KeyModifiers) {
                self.canvas
                    .events
                    .push_back(Event::Key(KeyEvent::new(code, mods)));
                self.settle();
            }

            /// A key that a frame takes is drawn by a later one.
            fn settle(&mut self) {
                for _ in 0..3 {
                    self.frame(Vec::new());
                }
            }

            fn click(&mut self, label: &str) {
                let at = self.texts.iter().find(|(text, _)| text == label);
                let pos = at
                    .unwrap_or_else(|| panic!("no {label}: {:?}", self.texts))
                    .1;
                self.frame(vec![egui::Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    self.frame(vec![egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }]);
                }
                self.settle();
            }

            fn shows(&self, part: &str) -> bool {
                self.texts.iter().any(|(text, _)| text.contains(part))
            }

            /// Open `/audio` and take the entry with this text.
            fn choose(&mut self, entry: &str) {
                for c in "/audio".chars() {
                    self.press(KeyCode::Char(c), KeyModifiers::NONE);
                }
                self.press(KeyCode::Enter, KeyModifiers::NONE);
                let choices = &self.controller.voice.choices;
                let index = choices.iter().position(|c| c.label.contains(entry));
                for _ in 0..index.unwrap_or_else(|| panic!("no {entry}: {choices:?}")) {
                    self.press(KeyCode::Down, KeyModifiers::NONE);
                }
                self.press(KeyCode::Enter, KeyModifiers::NONE);
            }

            fn phase(&self) -> Phase {
                self.controller.voice.recorder.page(false).unwrap().phase
            }
        }

        #[test]
        fn a_client_that_a_program_can_use_does_not_record() {
            let mut client = Client::new();
            let (_program, orders) = std::sync::mpsc::channel();
            client.controller.remote = Some(Remote::new(orders, true));
            client.settle();
            client.press(KeyCode::Char('r'), KeyModifiers::CONTROL);
            for _ in 0..2 {
                assert_eq!(client.phase(), Phase::Failed);
                assert!(!client.controller.voice.open());
                assert!(client.shows("Only a person can record"));
                client.click("Record");
            }
        }

        #[test]
        #[ignore = "needs the PipeWire programs"]
        fn virtual_devices_serve_the_whole_client() {
            if !cable() {
                return;
            }
            let mut client = Client::new();
            client.settle();
            client.choose(&format!("Microphone · {}", MIC));
            client.choose(&format!("Output · {}", OUT));
            let stored = std::fs::read_to_string(client.settings.path().join("settings"));
            assert_eq!(stored.unwrap(), format!("microphone {MIC}\noutput {OUT}\n"));

            // Text that names the command or carries its control character
            // opens nothing.
            client
                .canvas
                .events
                .push_back(Event::Paste("/audio\n\u{12}".into()));
            client.settle();
            assert_eq!(client.phase(), Phase::Idle);
            client.press(KeyCode::Char('u'), KeyModifiers::CONTROL);

            client.click("Record");
            assert_eq!(client.phase(), Phase::Recording);
            let mut source = feed(OUT, 700., 0.6);
            let mut levels = Vec::new();
            until("second of sound", || {
                client.frame(Vec::new());
                let page = client.controller.voice.recorder.page(false).unwrap();
                levels.push(page.level);
                page.length > 1600
            });
            assert!(source.wait().unwrap().success());
            assert!(client.shows("Recording 0:01 of 2:00"));
            assert!(levels.contains(&0) && levels.iter().any(|&l| l > 60));
            client.click("Stop");
            assert_eq!(client.phase(), Phase::Recorded);
            assert!(!client.controller.voice.open());
            assert!(client.shows("Recorded 0:01"));

            let listener = monitor(OUT, 4);
            client.choose("Play the recording");
            assert_eq!(client.phase(), Phase::Playing);
            until("end of the recording", || {
                client.frame(Vec::new());
                client.phase() == Phase::Recorded
            });
            let (hertz, seconds) = measure(&listener.join().unwrap(), 48_000);
            println!("client played {hertz:.1} Hz for {seconds:.2} s");
            assert!((hertz - 700.).abs() < 5., "{hertz} Hz");
            assert!((seconds - 0.6).abs() < 0.05, "{seconds} s");

            // A page that does not show the recorder closes the microphone.
            for key in [KeyCode::F(3), KeyCode::F(4), KeyCode::F(5)] {
                client.press(KeyCode::Char('r'), KeyModifiers::CONTROL);
                until("sample", || {
                    client.frame(Vec::new());
                    client.controller.voice.drawn > 0
                });
                client.press(key, KeyModifiers::NONE);
                assert_eq!(client.phase(), Phase::Recorded);
                assert!(!client.controller.voice.open());
                client.press(KeyCode::Esc, KeyModifiers::NONE);
            }

            client.press(KeyCode::Char('r'), KeyModifiers::CONTROL);
            until("sample", || {
                client.frame(Vec::new());
                client.controller.voice.drawn > 0
            });
            unplug_microphone();
            until("loss", || {
                client.frame(Vec::new());
                client.phase() == Phase::Failed
            });
            client.settle();
            assert!(client.shows("The microphone went away · kept 0:0"));
            client.press(KeyCode::Char('r'), KeyModifiers::CONTROL);
            assert!(client.shows("The chosen microphone is not connected"));
            client.choose("Delete the recording");
            assert_eq!(client.phase(), Phase::Idle);
            assert!(client.controller.voice.kept.is_empty());
        }
    }
}
