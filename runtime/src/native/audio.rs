//! Microphone and speaker through the tools of PipeWire: one `pw-record` or
//! `pw-play` per stream, always with a named device. The generated Recorder
//! decides when a stream opens. Samples stay in the memory of this process.
use super::{Result, live::*};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::value::RawValue;
use std::{
    io::{ErrorKind, Read, Write},
    os::fd::AsFd,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Mono, 16 bit. PipeWire converts from the rate of the device.
pub const RATE: usize = 16_000;
/// Silence after each playback. `pw-play` can end before the device has played
/// its last cycle, so nothing that is heard may be in it.
const TAIL: usize = RATE / 5;
/// A device may need this long before its first sample.
const START: Duration = Duration::from_secs(5);
/// A running stream without samples for this long has lost its device.
const STALL: Duration = Duration::from_secs(2);
/// A client that shows the recording asks for it at least this often.
const SHOWN: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Tools,
    Service,
    Denied,
    Missing,
    Gone,
    Silent,
    Hidden,
}

impl Problem {
    fn name(self) -> &'static str {
        match self {
            Self::Tools => "tools",
            Self::Service => "service",
            Self::Denied => "denied",
            Self::Missing => "missing",
            Self::Gone => "gone",
            Self::Silent => "silent",
            Self::Hidden => "hidden",
        }
    }

    /// The tools name a cause in their error text only.
    fn read(text: &str) -> Self {
        if text.contains("target not found") {
            Self::Missing
        } else if text.contains("ermission denied") || text.contains("not permitted") {
            Self::Denied
        } else if text.contains("onnect") {
            Self::Service
        } else {
            Self::Gone
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub label: String,
    /// The default of the system.
    pub preferred: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub inputs: Vec<Device>,
    pub outputs: Vec<Device>,
}

#[derive(Deserialize)]
struct Node {
    info: NodeInfo,
}
#[derive(Deserialize)]
struct NodeInfo {
    props: NodeProps,
}
#[derive(Deserialize)]
struct NodeProps {
    #[serde(rename = "media.class")]
    class: String,
    #[serde(rename = "node.name")]
    name: String,
    #[serde(rename = "node.description")]
    label: Option<String>,
}
#[derive(Deserialize)]
struct Metadata {
    metadata: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    key: String,
    value: Setting,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Setting {
    Named { name: String },
    Other(IgnoredAny),
}

impl Devices {
    pub fn scan() -> std::result::Result<Self, Problem> {
        // A service that hangs must not hold the page.
        let output = Command::new("timeout")
            .args(["2", "pw-dump"])
            .stdin(Stdio::null())
            .output()
            .map_err(|_| Problem::Tools)?;
        match output.status.code() {
            Some(0) => Ok(Self::parse(&output.stdout)),
            Some(126 | 127) => Err(Problem::Tools),
            Some(124) => Err(Problem::Service),
            _ => Err(
                match Problem::read(&String::from_utf8_lossy(&output.stderr)) {
                    Problem::Denied => Problem::Denied,
                    _ => Problem::Service,
                },
            ),
        }
    }

    fn parse(dump: &[u8]) -> Self {
        let mut found = Self::default();
        let mut defaults = [String::new(), String::new()];
        let items: Vec<&RawValue> = serde_json::from_slice(dump).unwrap_or_default();
        for item in items {
            if let Ok(node) = serde_json::from_str::<Node>(item.get()) {
                let props = node.info.props;
                let list = match props.class.as_str() {
                    "Audio/Source" | "Audio/Source/Virtual" => &mut found.inputs,
                    "Audio/Sink" => &mut found.outputs,
                    _ => continue,
                };
                list.push(Device {
                    label: props.label.unwrap_or_else(|| props.name.clone()),
                    name: props.name,
                    preferred: false,
                });
            } else if let Ok(settings) = serde_json::from_str::<Metadata>(item.get()) {
                for entry in settings.metadata {
                    if let Setting::Named { name } = entry.value {
                        match entry.key.as_str() {
                            "default.audio.source" => defaults[0] = name,
                            "default.audio.sink" => defaults[1] = name,
                            _ => {}
                        }
                    }
                }
            }
        }
        for (list, default) in [&mut found.inputs, &mut found.outputs]
            .into_iter()
            .zip(defaults)
        {
            for device in list {
                device.preferred = device.name == default;
            }
        }
        found
    }
}

/// The options tie the stream to this one device. Without them PipeWire
/// moves a stream whose device is missing to another one.
fn tool(program: &str, device: &str, latency: &str) -> Command {
    let mut command = Command::new(program);
    command
        .args(["--raw", "--format", "s16", "--channels", "1"])
        .args(["--rate", &RATE.to_string(), "--latency", latency])
        .args(["--target", device, "--properties"])
        .arg(
            "{ node.dont-fallback=true node.dont-reconnect=true node.dont-move=true \
             state.restore-props=false state.restore-target=false application.name=Entaxis }",
        );
    command
}

fn spawn(command: &mut Command) -> std::result::Result<Child, Problem> {
    command
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Problem::Tools)
}

/// Whether the pipe is ready within a tenth of a second. A closed pipe is.
fn ready(pipe: &impl AsFd, flags: PollFlags) -> bool {
    let wait = Timespec {
        tv_sec: 0,
        tv_nsec: 100_000_000,
    };
    poll(&mut [PollFd::new(pipe, flags)], Some(&wait)).is_ok_and(|n| n > 0)
}

fn kill(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// The outcome of a tool that ended by itself.
fn settled(mut child: Child, mut said: Vec<u8>) -> Option<Problem> {
    if child.wait().is_ok_and(|status| status.success()) {
        return None;
    }
    if let Some(errors) = child.stderr.take() {
        let _ = errors.take(4096).read_to_end(&mut said);
    }
    Some(Problem::read(&String::from_utf8_lossy(&said)))
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How loud the samples are: 0 is -60 dB of full scale or less, 100 is full.
pub fn level(samples: &[i16]) -> i64 {
    if samples.is_empty() {
        return 0;
    }
    let sum: f64 = samples.iter().map(|&s| f64::from(s).powi(2)).sum();
    let volume = (sum / samples.len() as f64).sqrt() / f64::from(i16::MAX);
    ((20. * volume.max(1e-6).log10() + 60.) / 0.6).clamp(0., 100.) as i64
}

/// Milliseconds.
pub fn length(samples: &[i16]) -> i64 {
    (samples.len() * 1000 / RATE) as i64
}

/// A quiet second of A4 without a click at its ends.
pub fn tone() -> Vec<i16> {
    (0..RATE)
        .map(|i| {
            let at = i as f32 / RATE as f32;
            let edge = (at.min(1. - at) / 0.02).min(1.);
            ((at * 440. * std::f32::consts::TAU).sin() * edge * 0.12 * f32::from(i16::MAX)) as i16
        })
        .collect()
}

struct Heard {
    samples: Vec<i16>,
    level: i64,
    asked: Instant,
    /// The stream is closed, with the reason if it is a failure.
    ended: Option<Option<Problem>>,
}

/// An open microphone. Dropping it closes the microphone before it returns.
pub struct Capture {
    heard: Arc<Mutex<Heard>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub struct Progress {
    pub length: i64,
    pub level: i64,
    pub ended: Option<Option<Problem>>,
}

impl Capture {
    pub fn start(device: &str, limit: Duration) -> std::result::Result<Self, Problem> {
        let count = RATE * limit.as_millis() as usize / 1000;
        Self::open(
            tool("pw-record", device, "40ms")
                .args(["--sample-count", &count.to_string(), "-"])
                .stdin(Stdio::null()),
            count,
        )
    }

    /// Take this many samples from what the command writes.
    fn open(command: &mut Command, count: usize) -> std::result::Result<Self, Problem> {
        let child = spawn(command.stdout(Stdio::piped()))?;
        let heard = Arc::new(Mutex::new(Heard {
            samples: Vec::new(),
            level: 0,
            asked: Instant::now(),
            ended: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn({
            let (heard, stop) = (heard.clone(), stop.clone());
            move || listen(child, &heard, &stop, count)
        });
        Ok(Self {
            heard,
            stop,
            thread: Some(thread),
        })
    }

    /// The recording goes on only while a client asks for its progress.
    pub fn progress(&self) -> Progress {
        let mut heard = lock(&self.heard);
        heard.asked = Instant::now();
        Progress {
            length: length(&heard.samples),
            level: heard.level,
            ended: heard.ended,
        }
    }

    /// Close the microphone and take what it heard.
    pub fn finish(mut self) -> Vec<i16> {
        self.close();
        std::mem::take(&mut lock(&self.heard).samples)
    }

    fn close(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.close();
    }
}

fn listen(mut child: Child, heard: &Mutex<Heard>, stop: &AtomicBool, count: usize) {
    let mut output = child.stdout.take();
    let start = Instant::now();
    let (mut last, mut odd) = (start, None);
    let mut bytes = [0; 4096];
    // A problem of this side, or the end of the tool.
    let cause = loop {
        let Some(pipe) = &mut output else {
            break None;
        };
        if stop.load(Ordering::Acquire) {
            break None;
        }
        if lock(heard).asked.elapsed() > SHOWN {
            break Some(Problem::Hidden);
        }
        if !ready(pipe, PollFlags::IN) {
            let begun = last != start;
            if last.elapsed() > if begun { STALL } else { START } {
                break Some(if begun {
                    Problem::Gone
                } else {
                    Problem::Silent
                });
            }
            continue;
        }
        let size = match pipe.read(&mut bytes) {
            Ok(0) => break None,
            Ok(size) => size,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break Some(Problem::Gone),
        };
        last = Instant::now();
        let mut fresh = Vec::with_capacity(size / 2 + 1);
        for &byte in &bytes[..size] {
            match odd.take() {
                Some(low) => fresh.push(i16::from_le_bytes([low, byte])),
                None => odd = Some(byte),
            }
        }
        let mut heard = lock(heard);
        heard.level = level(&fresh);
        heard.samples.extend(fresh);
        if heard.samples.len() >= count {
            heard.samples.truncate(count);
            break None;
        }
    };
    let ended = if stop.load(Ordering::Acquire) || lock(heard).samples.len() >= count {
        kill(child);
        None
    } else if cause.is_some() {
        kill(child);
        cause
    } else {
        match settled(child, Vec::new()) {
            // A microphone that has been heard was there.
            Some(Problem::Missing) if last != start => Some(Problem::Gone),
            cause => cause.or(Some(Problem::Gone)),
        }
    };
    lock(heard).ended = Some(ended);
}

/// A sound on its way to an output. Dropping it ends the sound.
pub struct Playback {
    ended: Arc<Mutex<Option<Option<Problem>>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Playback {
    pub fn start(device: &str, samples: &[i16]) -> std::result::Result<Self, Problem> {
        Self::open(
            tool("pw-play", device, "100ms")
                .arg("-")
                .stdout(Stdio::null()),
            samples,
        )
    }

    /// Hand the samples to the command.
    fn open(command: &mut Command, samples: &[i16]) -> std::result::Result<Self, Problem> {
        let child = spawn(command.stdin(Stdio::piped()))?;
        let bytes: Vec<u8> = samples
            .iter()
            .chain(&[0; TAIL])
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let ended = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn({
            let (ended, stop) = (ended.clone(), stop.clone());
            move || {
                let cause = speak(child, &bytes, &stop);
                *lock(&ended) = Some(cause);
            }
        });
        Ok(Self {
            ended,
            stop,
            thread: Some(thread),
        })
    }

    pub fn ended(&self) -> Option<Option<Problem>> {
        *lock(&self.ended)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn speak(mut child: Child, bytes: &[u8], stop: &AtomicBool) -> Option<Problem> {
    let (mut input, mut errors) = (child.stdin.take(), child.stderr.take());
    let (mut rest, mut said) = (bytes, Vec::new());
    let mut last = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) {
            kill(child);
            return None;
        }
        if rest.is_empty() {
            // The tool plays what is left in the pipe and exits.
            input = None;
        }
        if let Some(pipe) = &mut input {
            if ready(pipe, PollFlags::OUT) {
                // One page always fits into a pipe that is ready.
                match pipe.write(&rest[..rest.len().min(4096)]) {
                    Ok(size) => rest = &rest[size..],
                    Err(_) => {
                        child.stderr = errors;
                        return settled(child, said).or(Some(Problem::Gone));
                    }
                }
                last = Instant::now();
            }
        } else if let Some(pipe) = &mut errors
            && ready(pipe, PollFlags::IN)
        {
            let mut part = [0; 512];
            match pipe.read(&mut part) {
                Ok(size) if size > 0 => said.extend_from_slice(&part[..size]),
                _ => return settled(child, said),
            }
        }
        if last.elapsed() > START {
            kill(child);
            return Some(Problem::Gone);
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Idle,
    Recording,
    Recorded,
    Playing,
    Failed,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Play,
    Tone,
    Delete,
    Input,
    Output,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub action: Action,
    pub label: String,
    pub device: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub action: String,
    pub label: String,
    pub shortcut: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub phase: Phase,
    pub line: String,
    pub control: Option<Control>,
    pub target: String,
    pub level: i64,
    pub length: i64,
    pub limit: i64,
}

/// The binding of the generated Recorder.
pub struct Recorder {
    state: live_Recorder,
    world: V2_W,
    handle: V2_H,
}

impl Default for Recorder {
    fn default() -> Self {
        let (world, handle) = (V2_World(), V2_None());
        let state = live_Recorder_New(&Map_::default(), &Map_::default(), &world, &handle);
        Self {
            state,
            world,
            handle,
        }
    }
}

pub(super) fn listed(devices: &[Device]) -> Val {
    let devices = devices
        .iter()
        .map(|device| {
            record(
                "live::AudioDevice",
                &[
                    ("name", text(&device.name)),
                    ("label", text(&device.label)),
                    ("preferred", ValBool(device.preferred)),
                ],
            )
        })
        .collect();
    V2_ListOf(&devices)
}

impl Recorder {
    fn ask(&self, name: &str, fields: &[(&str, Val)]) -> Result<Map_<Val>> {
        let reply = live_Recorder_Call(
            &self.state,
            &key(name),
            &Map_::default(),
            &args(fields),
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*reply.outcome != b"answered" {
            return Err(reason(&reply.refusal));
        }
        Ok(reply.after)
    }

    pub fn page(&self, review: bool) -> Result<Page> {
        decode_record(
            "live::AudioPage",
            self.ask("page", &[("review", ValBool(review))])?,
        )
    }

    /// `microphone` and `speaker` are the chosen devices.
    pub fn choices(&self, microphone: &str, speaker: &str, found: &Devices) -> Result<Vec<Choice>> {
        let fields = [
            ("microphone", text(microphone)),
            ("speaker", text(speaker)),
            ("inputs", listed(&found.inputs)),
            ("outputs", listed(&found.outputs)),
        ];
        let reply = self.ask("choices", &fields)?;
        decode(reply.get(b"returns".as_slice()).ok_or("missing-choices")?)
    }

    fn fire(&mut self, name: &str, fields: &[(&str, Val)]) -> Result<()> {
        let (op, values, facts) = (key(name), args(fields), Map_::default());
        let reply = live_Recorder_Call(
            &self.state,
            &op,
            &facts,
            &values,
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*reply.outcome != b"moved" {
            return Err(reason(&reply.refusal));
        }
        let checked = live_Recorder_Check(
            &reply.next,
            &facts,
            true,
            &op,
            &values,
            &reply.after,
            &self.world,
            &self.handle,
        );
        if !checked.violations.is_empty() || !checked.unknown.is_empty() || !checked.open.is_empty()
        {
            return Err("invalid-recorder".into());
        }
        self.state = reply.next;
        Ok(())
    }

    pub fn record(&mut self, driven: bool, device: &str, inputs: &[Device]) -> Result<()> {
        self.fire(
            "record",
            &[
                ("driven", ValBool(driven)),
                ("device", text(device)),
                ("inputs", listed(inputs)),
            ],
        )
    }
    pub fn heard(&mut self, length: i64, level: i64) -> Result<()> {
        self.fire(
            "heard",
            &[("length", V2_Int(length)), ("level", V2_Int(level))],
        )
    }
    pub fn play(&mut self, tone: bool, device: &str, outputs: &[Device]) -> Result<()> {
        self.fire(
            "play",
            &[
                ("tone", ValBool(tone)),
                ("device", text(device)),
                ("outputs", listed(outputs)),
            ],
        )
    }
    pub fn finish(&mut self) -> Result<()> {
        self.fire("finish", &[])
    }
    pub fn fail(&mut self, problem: Problem) -> Result<()> {
        let problem = member("live::AudioProblem", problem.name());
        self.fire("fail", &[("problem", problem)])
    }
    pub fn dismiss(&mut self) -> Result<()> {
        self.fire("dismiss", &[])
    }
    pub fn delete(&mut self) -> Result<()> {
        self.fire("delete", &[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_list_names_microphones_and_outputs_and_their_defaults() {
        let dump = br#"[
            {"id":0,"type":"PipeWire:Interface:Core","info":{"props":{"node.name":1}}},
            {"id":3,"type":"PipeWire:Interface:Metadata","metadata":[
                {"subject":0,"key":"clock.rate","type":"","value":48000}]},
            {"id":5,"type":"PipeWire:Interface:Metadata","metadata":[
                {"subject":9,"key":"target.node","type":"Spa:Id","value":-1},
                {"subject":0,"key":"default.audio.source","value":{"name":"usb"}},
                {"subject":0,"key":"default.configured.audio.source","value":{"name":"pci"}},
                {"subject":0,"key":"default.audio.sink","value":{"name":"hdmi"}}]},
            {"id":6,"info":{"props":{"node.name":"pci","node.description":"Built-in","media.class":"Audio/Source"}}},
            {"id":7,"info":{"props":{"node.name":"usb","media.class":"Audio/Source","priority.session":12}}},
            {"id":8,"info":{"props":{"node.name":"hdmi","node.description":"Screen","media.class":"Audio/Sink"}}},
            {"id":9,"info":{"props":{"node.name":"app","media.class":"Stream/Input/Audio"}}},
            {"id":10,"info":{"props":{"node.name":"cam","media.class":"Video/Source"}}},
            {"id":11,"info":null}
        ]"#;
        let device = |name: &str, label: &str, preferred| Device {
            name: name.into(),
            label: label.into(),
            preferred,
        };
        assert_eq!(
            Devices::parse(dump),
            Devices {
                inputs: vec![device("pci", "Built-in", false), device("usb", "usb", true)],
                outputs: vec![device("hdmi", "Screen", true)],
            }
        );
        assert_eq!(Devices::parse(b"no json"), Devices::default());
    }

    #[test]
    fn the_error_text_of_a_tool_names_the_problem() {
        for (text, problem) in [
            (
                "stream node 79 error: defined target not found",
                Problem::Missing,
            ),
            ("can't connect: Host is down", Problem::Service),
            (
                "error: pw_context_connect() failed: Permission denied",
                Problem::Denied,
            ),
            ("can't connect: Operation not permitted", Problem::Denied),
            ("", Problem::Gone),
        ] {
            assert_eq!(Problem::read(text), problem, "{text}");
        }
    }

    /// `cat` stands in for a tool of PipeWire below. The test sits at its
    /// far end and sets the pace, so no device and no load has a part in it.
    const PACE: [usize; 6] = [1, 4096, 3, 9001, 700, 20_000];

    /// Samples that differ from all others near them, so a lost, doubled or
    /// moved one shows.
    fn numbered(count: usize) -> Vec<i16> {
        (0..count).map(|i| (i * 40_503) as u16 as i16).collect()
    }

    fn bytes(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    fn until(mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A capture of a tool that writes these samples and ends.
    fn capture(sent: &[i16], limit: usize) -> Capture {
        let (near, mut far) = std::io::pipe().unwrap();
        let capture = Capture::open(Command::new("cat").stdin(near), limit).unwrap();
        let sent = bytes(sent);
        std::thread::spawn(move || {
            let mut rest = &sent[..];
            for size in PACE.into_iter().cycle() {
                let (part, more) = rest.split_at(size.min(rest.len()));
                // A closed microphone takes no more.
                if part.is_empty() || far.write_all(part).is_err() {
                    break;
                }
                rest = more;
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        capture
    }

    #[test]
    fn a_capture_takes_every_sample_once_and_in_order_and_then_ends() {
        let sent = numbered(150_000);
        // The tool ends by itself, or the limit ends the capture.
        for (limit, end) in [(200_000, Some(Problem::Gone)), (100_000, None)] {
            let whole = &sent[..limit.min(sent.len())];
            let capture = capture(&sent, limit);
            until(|| {
                let progress = capture.progress();
                // The end comes with the last sample, not before it.
                if progress.ended.is_some() {
                    assert_eq!(progress.length, length(whole));
                }
                progress.ended.is_some()
            });
            assert_eq!(capture.progress().ended, Some(end));
            assert!(capture.finish() == whole);
        }
    }

    #[test]
    fn a_stopped_capture_keeps_what_it_heard_until_then() {
        let sent = numbered(150_000);
        let capture = capture(&sent, 200_000);
        until(|| capture.progress().length > 1000);
        let heard = capture.finish();
        assert!(length(&heard) > 1000 && sent.starts_with(&heard));
    }

    #[test]
    fn a_playback_hands_over_every_sample_once_and_in_order_and_then_ends() {
        let samples = numbered(400_000);
        let sent = bytes(&[&samples[..], &[0; TAIL]].concat());
        let (mut far, near) = std::io::pipe().unwrap();
        let mut command = Command::new("cat");
        let playback = Playback::open(command.stdout(near), &samples).unwrap();
        // The far end closes with the tool, not with this process.
        drop(command);
        let mut heard: Vec<u8> = Vec::new();
        for size in PACE.into_iter().cycle() {
            // The tool cannot be done while more is left than both pipes and
            // `cat`'s own buffer (up to 256 KiB in GNU coreutils) can hold.
            if sent.len() > heard.len() + 524_288 {
                assert_eq!(playback.ended(), None);
            }
            let mut part = vec![0; size];
            let size = far.read(&mut part).unwrap();
            if size == 0 {
                break;
            }
            heard.extend(&part[..size]);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(heard == sent);
        until(|| playback.ended().is_some());
        assert_eq!(playback.ended(), Some(None));
    }

    #[test]
    fn the_tools_are_told_the_form_of_the_samples_and_one_device() {
        for program in ["pw-record", "pw-play"] {
            let command = tool(program, "mic", "40ms");
            let words: Vec<_> = command.get_args().filter_map(|w| w.to_str()).collect();
            let words = words.join(" ");
            assert!(words.starts_with("--raw --format s16 --channels 1 --rate 16000 "));
            assert!(words.contains(" --target mic "));
            assert!(words.contains("node.dont-fallback=true node.dont-reconnect=true"));
        }
        assert_eq!(length(&numbered(24_000)), 1500);
    }

    #[test]
    fn the_level_follows_the_loudness_and_the_tone_is_quiet() {
        assert_eq!(level(&[]), 0);
        assert_eq!(level(&[0; 64]), 0);
        assert_eq!(level(&[i16::MAX; 64]), 100);
        assert_eq!(level(&[i16::MIN; 64]), 100);
        let tone = tone();
        assert_eq!(length(&tone), 1000);
        assert_eq!(tone[0], 0);
        assert!((50..70).contains(&level(&tone)), "{}", level(&tone));
        assert!(tone.iter().all(|s| s.unsigned_abs() < 4000));
    }

    #[test]
    fn the_recorder_binds_every_operation_of_the_model() {
        let mic = [Device {
            name: "mic".into(),
            label: "Desk".into(),
            preferred: true,
        }];
        let mut recorder = Recorder::default();
        recorder.record(false, "default", &mic).unwrap();
        assert_eq!(
            recorder.record(false, "default", &mic).unwrap_err(),
            "still-open"
        );
        recorder.heard(1500, 40).unwrap();
        let page = recorder.page(true).unwrap();
        assert_eq!(
            (page.phase, page.target.as_str()),
            (Phase::Recording, "mic")
        );
        assert_eq!((page.level, page.length, page.limit), (40, 1500, 120_000));
        assert_eq!(page.control.unwrap().action, "record");
        recorder.finish().unwrap();
        recorder.play(false, "mic", &mic).unwrap();
        for problem in [
            Problem::Tools,
            Problem::Service,
            Problem::Denied,
            Problem::Missing,
            Problem::Gone,
            Problem::Silent,
            Problem::Hidden,
        ] {
            recorder.fail(problem).unwrap();
            assert_eq!(recorder.page(false).unwrap().phase, Phase::Failed);
        }
        recorder.dismiss().unwrap();
        let found = Devices {
            inputs: mic.to_vec(),
            outputs: Vec::new(),
        };
        let choices = recorder.choices("mic", "default", &found).unwrap();
        let actions: Vec<_> = choices.iter().map(|c| c.action).collect();
        assert_eq!(
            actions,
            [
                Action::Play,
                Action::Delete,
                Action::Tone,
                Action::Input,
                Action::Input,
                Action::Output
            ]
        );
        assert_eq!(choices[4].device.as_deref(), Some("mic"));
        recorder.delete().unwrap();
        assert_eq!(recorder.page(false).unwrap().phase, Phase::Idle);
    }
}
