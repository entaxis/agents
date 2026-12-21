systems 2

package coding;

use runtime;

/// Private terminal state. Neither drafts nor unsupported lines are sent to a worker.
struct Draft {
    text: String;
    cursor: Int;
    invalid: Bool;
}

fn emptyDraft() -> Draft {
    Draft {text: "", cursor: 0, invalid: false}
}

/// Reject a whole paste on overflow or a second line. Truncating could submit a command.
fn insertLine(draft: Draft, text: String) -> Draft {
    if draft.invalid || len(text) + len(draft.text) > 256 || !matches_regex(text, "^[ -~]*$") {
        Draft {text: "", cursor: 0, invalid: true}
    } else {
        Draft {
            text: slice(draft.text, 0, draft.cursor) + text + slice(draft.text, draft.cursor, len(draft.text)),
            cursor: draft.cursor + len(text), invalid: false,
        }
    }
}

fn editLine(draft: Draft, key: Key) -> Draft {
    let n = len(draft.text);
    let at = draft.cursor;
    let back = key == Key.backspace && at > 0;
    let forward = key == Key.delete && at < n;
    if key == Key.clear || key == Key.escape || key == Key.backspace && draft.invalid {
        emptyDraft()
    } else if key == Key.suggest && n == 0 && !draft.invalid {
        insertLine(draft, runtime::codingSetup().prompt)
    } else {
        let start = if back { at - 1 } else { at };
        let end = if forward { at + 1 } else { at };
        let cursor = if key == Key.home { 0 } else if key == Key.end { n }
            else if key == Key.left && at > 0 { at - 1 } else if key == Key.right && at < n { at + 1 } else { start };
        Draft {
            text: if back || forward { slice(draft.text, 0, start) + slice(draft.text, end, n) } else { draft.text },
            cursor: cursor, invalid: draft.invalid,
        }
    }
}

extend system Terminal {
    operation insert(text: String) {
        require editing else inactive;
        update {
            draft: insertLine(state.draft, text), intent: Intent.idle,
            draftAt: if state.draft.text == "" { current } else { state.draftAt },
        };
    }

    /// A paste cannot operate review controls or confirm a cancellation.
    operation paste(text: String) {
        update {
            chat: true, confirming: false, panel: Panel.conversation,
            draft: insertLine(state.draft, text), intent: Intent.idle,
            draftAt: if state.draft.text == "" { current } else { state.draftAt },
        };
    }

    scenario explicitStart {
        step paste("/resume");
        step press(Key.enter);
        step expect { state.intent == Intent.idle; frame.chat; };
        step insert("run");
        step press(Key.enter);
        step expect { state.intent == Intent.idle; };
        step insert("/run");
        step press(Key.enter);
        expect { state.intent == Intent.start; }
    }

    scenario editingLine {
        step insert("s") refused(inactive);
        step press(Key.chat);
        step insert("/ru");
        step press(Key.home);
        step press(Key.right);
        step press(Key.delete);
        step insert("r");
        step press(Key.end);
        step insert("m");
        step press(Key.backspace);
        step insert("n");
        step expect { frame.draft.text == "/run"; frame.draft.cursor == 4; state.intent == Intent.idle; };
        step press(Key.enter);
        step expect { frame.draft == emptyDraft(); state.intent == Intent.start; };
        step press(Key.enter);
        step expect { state.intent == Intent.idle; };
        step insert("/run\n/quit");
        step press(Key.enter);
        step expect { frame.draft.invalid; state.intent == Intent.idle; };
        step press(Key.clear);
        step press(Key.suggest);
        step expect { frame.draft.text == runtime::codingSetup().prompt; };
        step press(Key.escape);
        expect { !frame.chat; frame.draft == emptyDraft(); }
    }
}
