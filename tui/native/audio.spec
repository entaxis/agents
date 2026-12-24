systems 2

package live;

/// The recorder of both clients. A client has one, and all conversations
/// share it. Rust reports what a device did, and this system decides. Only a
/// key press or a click of the user leads to `record`: no model reply, tool
/// or pasted text can open the microphone. The keys and clicks of a program look
/// like those of a person, so a client that a program can use never records.
enum AudioPhase { idle, recording, recorded, playing, failed }
enum AudioProblem { tools, service, denied, absent, missing, gone, silent, hidden, driven }
enum AudioAction { play, tone, delete, input, output }

struct AudioDevice {
    name: String;
    label: String;
    preferred: Bool;
}

struct AudioChoice {
    action: AudioAction;
    label: String;
    device: String?;
}

struct AudioPage {
    phase: AudioPhase;
    line: String;
    control: Button?;
    target: String;
    level: Int;
    length: Int;
    limit: Int;
}

/// Milliseconds. A recording is held in memory.
fn recordingLimit() -> Int {
    120000
}

fn clock(ms: Int) -> String {
    let seconds: Int = floor(ms / 1000);
    let minutes: Int = floor(seconds / 60);
    let rest = seconds - minutes * 60;
    str(minutes) + (if rest < 10 { ":0" } else { ":" }) + str(rest)
}

/// The word for the default of the system in the place of a device's name. The
/// settings hold the choice.
fn systemDevice() -> String {
    "default"
}

/// The chosen device, or the default of the system. A chosen device that is
/// not connected gets no substitute.
fn resolved(choice: String, devices: List<AudioDevice>) -> List<AudioDevice> {
    filter(devices, |d| if choice == systemDevice() { d.preferred } else { d.name == choice })
}

fn resting(length: Int) -> AudioPhase {
    if length > 0 { AudioPhase.recorded } else { AudioPhase.idle }
}

fn failure(problem: AudioProblem?, speaking: Bool) -> String {
    let device = if speaking { "output" } else { "microphone" };
    if problem == AudioProblem.tools { "The PipeWire tools are missing · install pw-record, pw-play and pw-dump" }
    else if problem == AudioProblem.service { "No audio service · PipeWire does not answer" }
    else if problem == AudioProblem.denied { "No permission to use the " + device }
    else if problem == AudioProblem.absent { "No " + device + " found · connect one or choose one with /audio" }
    else if problem == AudioProblem.missing { "The chosen " + device + " is not connected · /audio to choose another" }
    else if problem == AudioProblem.gone { "The " + device + " went away" }
    else if problem == AudioProblem.silent { "The " + device + " does not start · /audio to choose another" }
    else if problem == AudioProblem.driven { "Only a person can record · start a client without --drive" }
    else { "Recording stopped · the window was not visible" }
}

/// A microphone that is muted or turned down still delivers samples. 20 is
/// -48 dB of full scale.
fn quiet(peak: Int) -> String {
    if peak < 20 { " · almost no sound, check the microphone's mute and volume" } else { "" }
}

/// The first recording says where it is kept.
fn promise(recordings: Int) -> String {
    if recordings == 1 { " · stays in memory, never leaves this computer" } else { "" }
}

fn marked(chosen: Bool) -> String {
    if chosen { "  · current" } else { "" }
}

fn offered(action: AudioAction, kind: String, chosen: String, devices: List<AudioDevice>) -> List<AudioChoice> {
    [AudioChoice {action: action, label: kind + " · System default" + marked(chosen == systemDevice()), device: systemDevice()}]
        + map(devices, |d| AudioChoice {action: action, label: kind + " · " + d.label + marked(chosen == d.name), device: d.name})
}

system Recorder {
    state {
        phase: AudioPhase = AudioPhase.idle;
        target: String = "";
        label: String = "";
        speaking: Bool = false;
        tone: Bool = false;
        length: Int = 0;
        level: Int = 0;
        peak: Int = 0;
        recordings: Int = 0;
        problem: AudioProblem? = null;
    }

    let open = state.phase == AudioPhase.recording || state.phase == AudioPhase.playing;

    invariant open == (state.target != "");
    invariant state.length >= 0 && state.length <= recordingLimit();
    invariant state.level >= 0 && state.level <= 100;
    invariant state.phase == AudioPhase.recording || state.level == 0;
    invariant state.phase != AudioPhase.idle || state.length == 0;
    invariant state.phase != AudioPhase.recorded || state.length > 0;
    invariant (state.phase == AudioPhase.failed) == (state.problem != null);

    /// What the prompt area shows. During a review the two decisions take the
    /// room of the control, except that an open microphone can be stopped.
    query page(review: Bool) -> AudioPage {
        let kept = clock(state.length);
        AudioPage {
            phase: state.phase,
            line: if state.phase == AudioPhase.idle { "" }
                else if state.phase == AudioPhase.recording { "Recording " + kept + " of " + clock(recordingLimit())
                    + (if state.length < 3000 { "" } else { quiet(state.peak) }) + " · Ctrl+R stops" + promise(state.recordings) + " · " + state.label }
                else if state.phase == AudioPhase.playing { (if state.tone { "Test tone" } else { "Playing " + kept }) + " · Ctrl+R stops · " + state.label }
                else if state.phase == AudioPhase.failed { failure(state.problem, state.speaking) + (if state.length > 0 { " · kept " + kept } else { "" }) }
                else { "Recorded " + kept + (if state.length == recordingLimit() { ", the limit" } else { "" })
                    + quiet(state.peak) + " · /audio to play or delete" },
            control: if review && state.phase != AudioPhase.recording { null }
                else { Button {action: ScreenAction.record, label: if open { "Stop" } else { "Record" }, shortcut: "Ctrl+R"} },
            target: state.target, level: state.level, length: state.length, limit: recordingLimit(),
        }
    }

    /// The menu of `/audio`.
    query choices(microphone: String, speaker: String, inputs: List<AudioDevice>, outputs: List<AudioDevice>) -> List<AudioChoice> {
        require !open else still-open;
        let kept: List<AudioChoice> = if state.length == 0 { [] } else { [
            AudioChoice {action: AudioAction.play, label: "Play the recording · " + clock(state.length), device: null},
            AudioChoice {action: AudioAction.delete, label: "Delete the recording", device: null},
        ] };
        kept + [AudioChoice {action: AudioAction.tone, label: "Play a test tone", device: null}]
            + offered(AudioAction.input, "Microphone", microphone, inputs)
            + offered(AudioAction.output, "Output", speaker, outputs)
    }

    /// A new recording replaces the last one.
    operation record(driven: Bool, device: String, inputs: List<AudioDevice>) {
        require !open else still-open;
        let found = if driven { [] } else { resolved(device, inputs) };
        let ready = len(found) > 0;
        update {
            phase: if ready { AudioPhase.recording } else { AudioPhase.failed },
            target: if ready { found[0].name } else { "" },
            label: if ready { found[0].label } else { "" },
            length: if ready { 0 } else { state.length },
            peak: if ready { 0 } else { state.peak },
            recordings: if ready { state.recordings + 1 } else { state.recordings },
            problem: if ready { null } else if driven { AudioProblem.driven } else if device == systemDevice() { AudioProblem.absent } else { AudioProblem.missing },
            speaking: false, tone: false, level: 0,
        };
    }

    /// The microphone closes at the limit.
    operation heard(length: Int, level: Int) {
        require state.phase == AudioPhase.recording else not-recording;
        require length >= state.length else runs-backwards;
        require level >= 0, level <= 100 else invalid-level;
        let full = length >= recordingLimit();
        update {
            phase: if full { AudioPhase.recorded } else { AudioPhase.recording },
            target: if full { "" } else { state.target },
            length: if full { recordingLimit() } else { length },
            level: if full { 0 } else { level },
            peak: if level > state.peak { level } else { state.peak },
        };
    }

    operation play(tone: Bool, device: String, outputs: List<AudioDevice>) {
        require !open else still-open;
        require tone || state.length > 0 else nothing-recorded;
        let found = resolved(device, outputs);
        let ready = len(found) > 0;
        update {
            phase: if ready { AudioPhase.playing } else { AudioPhase.failed },
            target: if ready { found[0].name } else { "" },
            label: if ready { found[0].label } else { "" },
            problem: if ready { null } else if device == systemDevice() { AudioProblem.absent } else { AudioProblem.missing },
            speaking: true, tone: tone,
        };
    }

    /// The user stopped, the page left the screen, or all sound was played.
    operation finish() {
        require open else not-open;
        update { phase: resting(state.length), target: "", level: 0 };
    }

    /// What was heard before a failure stays.
    operation fail(problem: AudioProblem) {
        update { phase: AudioPhase.failed, problem: problem, target: "", level: 0 };
    }

    operation dismiss() {
        require !open else still-open;
        update { phase: resting(state.length), problem: null };
    }

    operation delete() {
        require !open else still-open;
        update { phase: AudioPhase.idle, problem: null, length: 0, peak: 0 };
    }

    scenario record-and-play {
        step page(false) expect { result.phase == AudioPhase.idle; result.line == ""; result.control.label == "Record"; };
        step finish() refused(not-open);
        step play(false, "default", []) refused(nothing-recorded);
        step record(false, "default", [{name: "usb", label: "Desk", preferred: false}, {name: "pci", label: "Built-in", preferred: true}]);
        step page(false) expect {
            result.target == "pci"; result.control.label == "Stop";
            result.line == "Recording 0:00 of 2:00 · Ctrl+R stops · stays in memory, never leaves this computer · Built-in";
        };
        step heard(65200, 48);
        step heard(65100, 48) refused(runs-backwards);
        step heard(65300, 101) refused(invalid-level);
        step page(false) expect { result.level == 48; result.line == "Recording 1:05 of 2:00 · Ctrl+R stops · stays in memory, never leaves this computer · Built-in"; };
        step finish();
        step page(false) expect { result.phase == AudioPhase.recorded; result.target == ""; result.level == 0; result.line == "Recorded 1:05 · /audio to play or delete"; };
        step play(false, "default", [{name: "hdmi", label: "Screen", preferred: true}]);
        step page(false) expect { result.target == "hdmi"; result.line == "Playing 1:05 · Ctrl+R stops · Screen"; };
        step finish();
        step delete();
        step page(false) expect { result.phase == AudioPhase.idle; result.length == 0; };
    }

    scenario one-stream-at-a-time {
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]);
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]) refused(still-open);
        step play(true, "default", [{name: "out", label: "Desk", preferred: true}]) refused(still-open);
        step choices("default", "default", [], []) refused(still-open);
        step delete() refused(still-open);
        step dismiss() refused(still-open);
        step finish() expect { state.phase == AudioPhase.idle; };
        step play(true, "default", [{name: "out", label: "Desk", preferred: true}]);
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]) refused(still-open);
        step heard(10, 1) refused(not-recording);
    }

    scenario closes-at-the-limit {
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]);
        step heard(119999, 9) expect { state.phase == AudioPhase.recording; };
        step heard(120040, 9) expect { state.phase == AudioPhase.recorded; state.target == ""; state.length == 120000; };
        step heard(120080, 9) refused(not-recording);
        step page(false) expect { result.line == "Recorded 2:00, the limit · almost no sound, check the microphone's mute and volume · /audio to play or delete"; };
    }

    scenario a-silent-microphone-is-named-while-it-records {
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]);
        step heard(2900, 12);
        step page(false) expect { result.line == "Recording 0:02 of 2:00 · Ctrl+R stops · stays in memory, never leaves this computer · Desk"; };
        step heard(3000, 12);
        step page(false) expect { result.line == "Recording 0:03 of 2:00 · almost no sound, check the microphone's mute and volume · Ctrl+R stops · stays in memory, never leaves this computer · Desk"; };
        step heard(3100, 45);
        step heard(3200, 0);
        step page(false) expect { result.line == "Recording 0:03 of 2:00 · Ctrl+R stops · stays in memory, never leaves this computer · Desk"; };
    }

    scenario the-first-recording-says-where-it-stays {
        step record(false, "default", []);
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]);
        step page(false) expect { result.line == "Recording 0:00 of 2:00 · Ctrl+R stops · stays in memory, never leaves this computer · Desk"; };
        step heard(500, 40);
        step finish();
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]);
        step page(false) expect { result.line == "Recording 0:00 of 2:00 · Ctrl+R stops · Desk"; };
    }

    scenario a-lost-device-keeps-what-was-heard {
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]);
        step heard(7000, 60);
        step fail(AudioProblem.gone);
        step page(false) expect { result.phase == AudioPhase.failed; result.target == ""; result.line == "The microphone went away · kept 0:07"; };
        step dismiss() expect { state.phase == AudioPhase.recorded; };
        step play(false, "default", []);
        step page(false) expect { result.line == "No output found · connect one or choose one with /audio · kept 0:07"; };
        step record(false, "default", []);
        step page(false) expect { result.line == "No microphone found · connect one or choose one with /audio · kept 0:07"; };
    }

    scenario a-chosen-device-has-no-substitute {
        step choices("usb", "default", [{name: "usb", label: "Desk", preferred: false}], [{name: "hdmi", label: "Screen", preferred: true}]) expect {
            map(result, |c| c.label) == ["Play a test tone", "Microphone · System default", "Microphone · Desk  · current",
                "Output · System default  · current", "Output · Screen"];
            map(result, |c| c.device) == [null, "default", "usb", "default", "hdmi"];
        };
        step record(false, "usb", [{name: "pci", label: "Built-in", preferred: true}]) expect { state.phase == AudioPhase.failed; state.target == ""; };
        step page(false) expect { result.line == "The chosen microphone is not connected · /audio to choose another"; };
        step dismiss() expect { state.phase == AudioPhase.idle; };
        step record(false, "default", [{name: "pci", label: "Built-in", preferred: true}]) expect { state.target == "pci"; };
    }

    scenario a-client-open-to-a-program-does-not-record {
        step record(true, "default", [{name: "mic", label: "Desk", preferred: true}]) expect { state.phase == AudioPhase.failed; state.target == ""; };
        step page(false) expect { result.line == "Only a person can record · start a client without --drive"; };
        step heard(10, 1) refused(not-recording);
    }

    scenario a-review-leaves-room-for-stop-only {
        step page(true) expect { result.control == null; };
        step record(false, "default", [{name: "mic", label: "Desk", preferred: true}]);
        step page(true) expect { result.control.label == "Stop"; };
    }
}
