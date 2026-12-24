systems 2

package recording;

use runtime;
use coding;
use agentic-sdk;

/// One recorded run and one terminal attached to it. Each scenario ends in an example state of the screen.
system Desk {
    part run: runtime::RecordedRun;
    part terminal: coding::Terminal;

    state {
        name: String = "New task";
        promised: coding::Intent = coding::Intent.idle;
    }

    let status: runtime::Status? = parts.run.let.status;
    let frame: coding::Frame = parts.terminal.let.frame;
    let offered: List<Offer> = offersOf(frame, parts.terminal.confirming, parts.terminal.details, parts.terminal.let.movable,
        parts.terminal.let.active, parts.terminal.let.paused, parts.terminal.let.running);
    let source: agentic-sdk::Patch = agentic-sdk::retry_patch(runtime::codingSetup().candidate);
    let banner: List<String> = split(frame.banner.text, "   /   ");

    let view: Screen = Screen {
        name: state.name,
        run: parts.terminal.params.run,
        revision: frame.revision,
        task: frame.prompt,
        status: banner[0],
        detail: join_with(slice(banner, 1, len(banner)), ", "),
        tone: frame.banner.tone,
        question: if parts.terminal.confirming { "Cancel this run?" } else { "" },
        refusal: refusal(status),
        participants: participants(status),
        file: source.file,
        before: source.before,
        after: if status != null && status.change != null { status.change.after } else { "" },
        note: note(status),
        checks: checks(status),
        receipts: if status == null { [] } else { map(status.checks, |value| receipt(value)) },
        messages: opening(status) + map(parts.terminal.replies, |line| message(line)),
        editing: frame.editing,
        draft: frame.draft.text,
        offers: offered,
    };

    // The offers as data and the terminal's own line of keys name the same actions.
    invariant all(offered, |offer| contains(frame.keys, "[" + offer.stroke + "] " + offer.label));
    invariant len(split(frame.keys, "[")) == len(offered) + 1;
    invariant all(offered, |offer| any(bindings(frame.editing), |bound| bound.stroke == offer.stroke && bound.key == offer.key));

    event Seen { snapshot: runtime::Status; }
    event Step {}
    event Pressed { key: coding::Key; }
    deliver { Seen: [terminal.attach]; Step: [run.advance]; Pressed: [terminal.press]; }

    /// The recorded worker sends its pending action.
    operation dispatch() {
        require parts.run.stage == runtime::Stage.ready else busy;
        emit Step;
        update {};
    }

    /// The worker sends its pending action, saves the receipt and applies it.
    operation act() {
        require parts.run.stage == runtime::Stage.ready else busy;
        for part in range(3) { emit Step; }
        update {};
    }

    /// The terminal reads the public status, as it does from a host.
    operation refresh() {
        require status != null else no-run;
        emit Seen {snapshot: status};
        update {};
    }

    /// The person takes an action the screen offers.
    operation take(stroke: String) {
        let found = filter(offered, |offer| offer.stroke == stroke);
        require len(found) == 1 else not-offered;
        emit Pressed {key: found[0].key};
        update { promised: found[0].intent };
    }

    operation title(name: String) {
        update { name: name };
    }

    query records(id: String) -> String {
        unit(id, view)
    }

    scenario start {
        step title("New task");
        step records("start");
        expect { status == null; view.status == "New task"; len(view.offers) == 5; }
    }

    scenario working {
        step title("Working");
        step run.start(owner: 7, request: "begin", expected: 0, run: "r1", prompt: runtime::codingSetup().prompt, paused: false);
        step act();
        step act();
        step dispatch();
        step refresh();
        step records("working");
        expect { view.status == "Running"; view.after == ""; len(view.receipts) == 1; }
    }

    scenario waiting {
        step title("Waiting for tests");
        step run.start(owner: 7, request: "begin", expected: 0, run: "r1", prompt: runtime::codingSetup().prompt, paused: false);
        step act();
        step act();
        step act();
        step act();
        step act();
        step dispatch();
        step refresh();
        step terminal.press(key: coding::Key.chat);
        step terminal.insert(text: "What changed?");
        step terminal.press(key: coding::Key.enter);
        step terminal.insert(text: "What did you check?");
        step records("waiting");
        expect { view.after != ""; len(view.receipts) == 1; all(view.checks, |check| check.result == "waiting"); }
    }

    scenario question {
        step title("Question");
        step run.start(owner: 7, request: "begin", expected: 0, run: "r1", prompt: runtime::codingSetup().prompt, paused: false);
        step act();
        step act();
        step act();
        step act();
        step dispatch();
        step refresh();
        step terminal.press(key: coding::Key.cancel);
        step records("question");
        expect { view.question != ""; len(view.offers) == 2; }
    }

    scenario done {
        step title("Done");
        step run.start(owner: 7, request: "begin", expected: 0, run: "r1", prompt: runtime::codingSetup().prompt, paused: false);
        step act();
        step act();
        step act();
        step act();
        step act();
        step act();
        step act();
        step refresh();
        step terminal.press(key: coding::Key.chat);
        step terminal.insert(text: "Why 404?");
        step terminal.press(key: coding::Key.enter);
        step terminal.insert(text: "What about 429?");
        step terminal.press(key: coding::Key.enter);
        step records("done");
        expect { view.status == "Ready for review"; len(view.receipts) == 2; all(view.checks, |check| check.result == "pass"); }
    }

    scenario blocked {
        step title("Blocked");
        step run.start(owner: 7, request: "begin", expected: 0, run: "r1", prompt: runtime::codingSetup().prompt, paused: false);
        step act();
        step act();
        step act();
        step act();
        step act();
        step dispatch();
        step run.lost(call: agentic-sdk::retry_call("r1", 3));
        step run.resume(owner: 7, request: "again", expected: 18, single: false) refused(needs-reconciliation);
        step refresh();
        step records("blocked");
        expect { view.status == "Blocked"; view.refusal != ""; view.tone == coding::Tone.bad; all(view.offers, |offer| offer.intent != coding::Intent.resume); }
    }
}
