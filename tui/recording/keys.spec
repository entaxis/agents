systems 2

package recording;

use coding;

/// How a key is written, and the key of the terminal model it stands for.
struct Binding {
    stroke: String;
    key: coding::Key;
}

/// Keys that mean the same whether or not a line is being typed.
fn common() -> List<Binding> {
    [
        Binding {stroke: "Enter", key: coding::Key.enter},
        Binding {stroke: "Esc", key: coding::Key.escape},
        Binding {stroke: "Ctrl+C", key: coding::Key.quit},
        Binding {stroke: "Home", key: coding::Key.home},
        Binding {stroke: "End", key: coding::Key.end},
        Binding {stroke: "Left", key: coding::Key.left},
        Binding {stroke: "Right", key: coding::Key.right},
        Binding {stroke: "Backspace", key: coding::Key.backspace},
        Binding {stroke: "Delete", key: coding::Key.delete},
    ]
}

/// While a line is typed, letters are text.
fn bindings(editing: Bool) -> List<Binding> {
    if editing {
        [Binding {stroke: "Tab", key: coding::Key.suggest}, Binding {stroke: "Ctrl+U", key: coding::Key.clear}] + common()
    } else {
        [
            Binding {stroke: "s", key: coding::Key.step},
            Binding {stroke: "d", key: coding::Key.inspect},
            Binding {stroke: "Tab", key: coding::Key.inspect},
            Binding {stroke: "c", key: coding::Key.cancel},
            Binding {stroke: "y", key: coding::Key.confirm},
            Binding {stroke: "n", key: coding::Key.escape},
            Binding {stroke: "i", key: coding::Key.chat},
            Binding {stroke: "q", key: coding::Key.quit},
        ] + common()
    }
}

/// An action the person can take now and the intent the terminal answers with.
struct Offer {
    key: coding::Key;
    stroke: String;
    label: String;
    intent: coding::Intent;
}

/// Sending a line can start or move a run. Any other line only gets a reply.
fn sending(draft: String, paused: Bool, movable: Bool) -> coding::Intent {
    let asked = coding::topic(draft);
    if asked == coding::Topic.quit { coding::Intent.detach }
    else if asked == coding::Topic.run || asked == coding::Topic.step || asked == coding::Topic.resume && paused {
        coding::actionFor(paused, movable, asked == coding::Topic.step)
    } else { coding::Intent.idle }
}

/// What the terminal offers in its present state. Desk holds this list to the terminal's own line of keys.
fn offersOf(frame: coding::Frame, confirming: Bool, details: Bool, movable: Bool, active: Bool, paused: Bool, running: Bool) -> List<Offer> {
    if confirming {
        [
            Offer {key: coding::Key.confirm, stroke: "y", label: "Cancel run", intent: if running { coding::Intent.interrupt } else { coding::Intent.cancel }},
            Offer {key: coding::Key.escape, stroke: "Esc", label: "Keep run", intent: coding::Intent.idle},
        ]
    } else if frame.chat {
        [
            Offer {key: coding::Key.enter, stroke: "Enter", label: "Send", intent: sending(frame.draft.text, paused, movable)},
            Offer {key: coding::Key.escape, stroke: "Esc", label: "Review", intent: coding::Intent.idle},
            Offer {key: coding::Key.quit, stroke: "Ctrl+C", label: "Quit", intent: coding::Intent.detach},
        ]
    } else {
        (if movable {
            [
                Offer {key: coding::Key.enter, stroke: "Enter", label: "Run", intent: coding::actionFor(paused, movable, false)},
                Offer {key: coding::Key.step, stroke: "s", label: "Step", intent: coding::actionFor(paused, movable, true)},
            ]
        } else { [] })
            + (if active { [Offer {key: coding::Key.cancel, stroke: "c", label: "Cancel", intent: coding::Intent.idle}] } else { [] })
            + [
                Offer {key: coding::Key.inspect, stroke: "d", label: if details { "Diff" } else { "Proof" }, intent: coding::Intent.idle},
                Offer {key: coding::Key.chat, stroke: "i", label: "Chat", intent: coding::Intent.idle},
                Offer {key: coding::Key.quit, stroke: "q", label: "Detach", intent: coding::Intent.detach},
            ]
    }
}

extend system Desk {
    /// The recorded key list. It presses every key of the terminal model once or more and meets every intent.
    scenario keys {
        step terminal.press(key: coding::Key.inspect);
        step terminal.press(key: coding::Key.inspect);
        step terminal.press(key: coding::Key.enter);
        step expect { parts.terminal.intent == coding::Intent.start; };
        step terminal.press(key: coding::Key.step);
        step expect { parts.terminal.intent == coding::Intent.pauseAtStart; };
        step run.start(owner: 7, request: "begin", expected: 0, run: "r1", prompt: runtime::codingSetup().prompt, paused: true);
        step refresh();
        step terminal.press(key: coding::Key.step);
        step expect { parts.terminal.intent == coding::Intent.step; };
        step terminal.press(key: coding::Key.cancel);
        step terminal.press(key: coding::Key.escape);
        step expect { !parts.terminal.confirming; parts.terminal.intent == coding::Intent.idle; };
        step terminal.press(key: coding::Key.cancel);
        step terminal.press(key: coding::Key.confirm);
        step expect { parts.terminal.intent == coding::Intent.cancel; };
        step terminal.press(key: coding::Key.enter);
        step expect { parts.terminal.intent == coding::Intent.resume; };
        step run.resume(owner: 7, request: "go", expected: 1, single: false);
        step refresh();
        step terminal.press(key: coding::Key.chat);
        step terminal.press(key: coding::Key.suggest);
        step terminal.press(key: coding::Key.clear);
        step terminal.insert(text: "/chekks");
        step terminal.press(key: coding::Key.home);
        step terminal.press(key: coding::Key.end);
        step terminal.press(key: coding::Key.left);
        step terminal.press(key: coding::Key.left);
        step terminal.press(key: coding::Key.backspace);
        step terminal.insert(text: "c");
        step terminal.press(key: coding::Key.right);
        step terminal.press(key: coding::Key.left);
        step terminal.press(key: coding::Key.delete);
        step terminal.insert(text: "k");
        step expect { frame.draft.text == "/checks"; };
        step terminal.press(key: coding::Key.enter);
        step expect { len(parts.terminal.replies) == 2; parts.terminal.intent == coding::Intent.idle; };
        step terminal.press(key: coding::Key.escape);
        step terminal.press(key: coding::Key.cancel);
        step terminal.press(key: coding::Key.confirm);
        step expect { parts.terminal.intent == coding::Intent.interrupt; };
        step terminal.press(key: coding::Key.quit);
        expect { parts.terminal.intent == coding::Intent.detach; }
    }

    /// Each action the screen offers gives the intent it names.
    scenario promises {
        step take("d");
        step expect { parts.terminal.details; parts.terminal.intent == state.promised; };
        step take("Enter");
        step expect { state.promised == coding::Intent.start; parts.terminal.intent == state.promised; };
        step take("s");
        step expect { state.promised == coding::Intent.pauseAtStart; parts.terminal.intent == state.promised; };
        step take("y") refused(not-offered);
        step take("i");
        step expect { frame.chat; parts.terminal.intent == state.promised; };
        step terminal.insert(text: "/run");
        step take("Enter");
        step expect { state.promised == coding::Intent.start; parts.terminal.intent == state.promised; };
        step take("Esc");
        step run.start(owner: 7, request: "begin", expected: 0, run: "r1", prompt: runtime::codingSetup().prompt, paused: true);
        step refresh();
        step take("s");
        step expect { state.promised == coding::Intent.step; parts.terminal.intent == state.promised; };
        step take("Enter");
        step expect { state.promised == coding::Intent.resume; parts.terminal.intent == state.promised; };
        step take("c");
        step take("Esc");
        step expect { !parts.terminal.confirming; parts.terminal.intent == state.promised; };
        step take("c");
        step take("y");
        step expect { state.promised == coding::Intent.cancel; parts.terminal.intent == state.promised; };
        step run.resume(owner: 7, request: "go", expected: 1, single: false);
        step refresh();
        step take("Enter") refused(not-offered);
        step take("c");
        step take("y");
        step expect { state.promised == coding::Intent.interrupt; parts.terminal.intent == state.promised; };
        step take("i");
        step take("Ctrl+C");
        step expect { state.promised == coding::Intent.detach; parts.terminal.intent == state.promised; };
        step take("Esc");
        step take("q");
        expect { state.promised == coding::Intent.detach; parts.terminal.intent == state.promised; }
    }
}
