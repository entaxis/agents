systems 2

package live;

/// Prompts are inert until Enter. No slash command may reach a model.
enum Intent { idle, submit, help, usage, clear, quit, unknown }
enum Key { left, right, home, end, backspace, delete, clear, older, newer }

struct Screen {
    draft: String;
    cursor: Int;
    intent: Intent;
    pending: String?;
    previous: List<Round>;
    spent: Int;
}

fn interpret(text: String) -> Intent {
    if text == "" { Intent.idle }
    else if text == "/help" { Intent.help }
    else if text == "/usage" { Intent.usage }
    else if text == "/reset" { Intent.clear }
    else if text == "/quit" || text == "/exit" { Intent.quit }
    else if startswith(text, "/") { Intent.unknown }
    else { Intent.submit }
}

/// The conversation is local to one terminal. Reset clears context, never
/// the amount already spent. Failed or cancelled turns add no context.
system Repl {
    state {
        draft: String = "";
        cursor: Int = 0;
        recalled: Int = 0;
        intent: Intent = Intent.idle;
        pending: String? = null;
        previous: List<Round> = [];
        spent: Int = 0;
    }

    let view = Screen {
        draft: state.draft, cursor: state.cursor, intent: state.intent,
        pending: state.pending, previous: state.previous, spent: state.spent,
    };

    invariant state.cursor >= 0 && state.cursor <= len(state.draft);
    invariant len(state.previous) <= 32;
    invariant state.recalled >= 0 && state.recalled <= len(state.previous);
    invariant (state.intent == Intent.submit) == (state.pending != null);
    invariant state.spent >= 0;

    operation insert(text: String) {
        require state.pending == null else busy;
        require len(state.draft) + len(text) <= 16384 else too-long;
        let pos = state.cursor;
        update {
            draft: slice(state.draft, 0, pos) + text + slice(state.draft, pos, len(state.draft)),
            cursor: pos + len(text), intent: Intent.idle, recalled: 0,
        };
    }

    operation edit(key: Key) {
        require state.pending == null else busy;
        let end = len(state.draft);
        let at = state.cursor;
        let prev: Int = max(0, at - 1);
        let next: Int = min(end, at + 1);
        let recall = key == Key.older || key == Key.newer;
        let index: Int = if key == Key.older { min(len(state.previous), state.recalled + 1) }
            else { max(0, state.recalled - 1) };
        let recalled = if index > 0 { state.previous[len(state.previous) - index].prompt } else { "" };
        let draft = if recall { recalled } else if key == Key.clear { "" }
            else if key == Key.backspace { slice(state.draft, 0, prev) + slice(state.draft, at, end) }
            else if key == Key.delete { slice(state.draft, 0, at) + slice(state.draft, next, end) }
            else { state.draft };
        update {
            draft: draft, intent: Intent.idle, recalled: if recall { index } else { 0 },
            cursor: if key == Key.home || key == Key.clear { 0 }
                else if recall || key == Key.end { len(draft) }
                else if key == Key.left || key == Key.backspace { prev }
                else if key == Key.right { next } else { at },
        };
    }

    operation enter() {
        require state.pending == null else busy;
        let text = trim(state.draft);
        let command = interpret(text);
        update {
            draft: "", cursor: 0, recalled: 0, intent: command,
            pending: if command == Intent.submit { text } else { null },
            previous: if command == Intent.clear { [] } else { state.previous },
        };
    }

    operation finish(reply: String?, units: Int) {
        require state.pending != null else idle;
        require reply == null || trim(reply) != "" else empty;
        require units >= 0 else bad-charge;
        let prior = if len(state.previous) == 32 { slice(state.previous, 1, 32) } else { state.previous };
        update {
            intent: Intent.idle, pending: null, spent: state.spent + units,
            previous: if reply == null { state.previous }
                else { append(prior, Round {prompt: state.pending, answer: reply}) },
        };
    }

    scenario conversation {
        step insert("Café");
        step edit(Key.left);
        step insert("f");
        step enter();
        step enter() refused(busy);
        step finish("Yes", 14);
        step edit(Key.older);
        step expect { state.draft == "Caffé"; };
        step edit(Key.clear);
        step insert("/reset");
        step enter();
        expect { len(state.previous) == 0; state.intent == Intent.clear; state.spent == 14; }
    }

    scenario editing-bounds {
        step edit(Key.left);
        step insert("ab");
        step edit(Key.right) expect { state.cursor == 2; };
        step edit(Key.left);
        step edit(Key.delete) expect { state.draft == "a"; state.cursor == 1; };
        step enter();
        step finish("Yes", 1);
        step edit(Key.older);
        step edit(Key.older) expect { state.draft == "a"; state.recalled == 1; };
        step edit(Key.newer);
        step edit(Key.newer) expect { state.draft == ""; state.recalled == 0; };
    }

    scenario local {
        step insert("/nonsense");
        step enter();
        step expect { state.intent == Intent.unknown; state.pending == null; };
        step insert("What does this do?");
        step enter();
        step finish(null, 3);
        expect { state.spent == 3; len(state.previous) == 0; }
    }
}
