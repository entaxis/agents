systems 2

package live;

use agents;

/// A program can take a person's place at either client: it sees the same
/// page and enters the same keys and clicks. Both clients report one sight.
enum Voice { user, agent, tool, proposal, note, error, summary }

struct Utterance {
    voice: Voice;
    text: String;
}

/// Where the window draws a part, in points from the top left corner.
struct Area {
    x: Int;
    y: Int;
    width: Int;
    height: Int;
}

/// A part of the page that a person can use. The `focus` keys move the
/// selection to it, if it can hold one, and the `press` key uses it. Only the
/// window has areas.
struct Part {
    name: String;
    area: Area?;
    focus: List<String>?;
    press: String?;
}

struct ChatEntry {
    title: String;
    agent: String;
    model: String;
    state: String;
    last: String;
    running: Bool;
    unread: Bool;
    active: Bool;
}

/// Every message in full, also what is out of view. `below` is the distance
/// to the latest text and 0 when the page follows it.
struct Sight {
    page: LivePage;
    focus: PageFocus;
    theme: String;
    draft: String;
    cursor: Int;
    status: String;
    busy: Bool;
    review: Bool;
    messages: List<Utterance>;
    below: Int;
    menu: List<String>;
    selected: Int;
    chats: List<ChatEntry>;
    parts: List<Part>;
}

/// What a person can wait for.
enum Sign {
    idle,
    answered,
    review,
    latest,
    earlier,
    page(LivePage),
    focus(PageFocus),
    theme(String),
    draft(String),
    text(String),
    streams(String),
    offers(String),
    chats(Int),
}

/// The messages from the last prompt on.
fn lastTurn(sight: Sight) -> List<Utterance> {
    let prompts = filter(range(len(sight.messages)), |i| sight.messages[i].voice == Voice.user);
    if len(prompts) == 0 { [] } else { slice(sight.messages, last(prompts), len(sight.messages)) }
}

fn answeredTurn(turn: List<Utterance>) -> Bool {
    any(range(len(turn)), |i| i > 0 && turn[i].voice == Voice.summary && turn[i - 1].voice == Voice.agent)
}

system Drive {
    query shows(sight: Sight, sign: Sign) -> Bool {
        match sign {
            Sign.idle => !sight.busy,
            Sign.answered => !sight.busy && answeredTurn(lastTurn(sight)),
            Sign.review => sight.review,
            Sign.latest => sight.below == 0,
            Sign.earlier => sight.below > 0,
            Sign.page(page) => sight.page == page,
            Sign.focus(focus) => sight.focus == focus,
            Sign.theme(theme) => sight.theme == theme,
            Sign.draft(draft) => sight.draft == draft,
            Sign.text(text) => contains(sight.status, text) || any(sight.messages, |m| contains(m.text, text)),
            Sign.streams(text) => sight.busy && any(lastTurn(sight), |m| m.voice == Voice.agent && contains(m.text, text)),
            Sign.offers(item) => contains(sight.menu, item),
            Sign.chats(count) => len(sight.chats) == count,
        }
    }

    /// Whoever drives a client could approve a change to the project. Only a
    /// client that was started for a test project takes that answer from it.
    query decide(driven: Bool, trial: Bool) -> Bool {
        require !driven || trial else approval-needs-a-person;
        true
    }

    scenario approval {
        step decide(false, false) expect { result; };
        step decide(true, false) refused(approval-needs-a-person);
        step decide(true, true) expect { result; };
    }

    scenario signs {
        step shows(sample(true, [Utterance {voice: Voice.user, text: "Go"}, Utterance {voice: Voice.agent, text: "One, two"}]), Sign.streams("One")) expect { result; };
        step shows(sample(true, [Utterance {voice: Voice.user, text: "Go"}]), Sign.idle) expect { !result; };
        step shows(sample(false, [Utterance {voice: Voice.user, text: "Go"}, Utterance {voice: Voice.agent, text: "One"}, Utterance {voice: Voice.summary, text: "1s"}]), Sign.answered) expect { result; };
        step shows(sample(false, [Utterance {voice: Voice.agent, text: "One"}, Utterance {voice: Voice.summary, text: "1s"}, Utterance {voice: Voice.user, text: "Go"}, Utterance {voice: Voice.error, text: "No"}, Utterance {voice: Voice.summary, text: "1s"}]), Sign.answered) expect { !result; };
        step shows(sample(false, []), Sign.answered) expect { !result; };
        step shows(sample(false, []), Sign.text("Ready")) expect { result; };
    }
}

fn sample(busy: Bool, messages: List<Utterance>) -> Sight {
    Sight {
        page: LivePage.chat, focus: PageFocus.editor, theme: "terminal", draft: "", cursor: 0, status: "Ready",
        busy: busy, review: false, messages: messages, below: 0, menu: [], selected: 0, chats: [], parts: [],
    }
}

/// What the synthetic model service sends for one request. A held answer
/// stops after its start until the scenario lets it go on.
struct Held {
    start: String;
    rest: String;
}

enum Script {
    text(String),
    lines(Int),
    held(Held),
    call(agents::WorkspaceAction),
}

fn keyName(name: String) -> Bool {
    matches_regex(name, "^(((Ctrl|Shift)\\+)?(Enter|Esc|Tab|Up|Down|Left|Right|Home|End|PageUp|PageDown|Backspace|Delete)|F[2-4]|Ctrl\\+[A-Z])$")
}

/// A person in front of a client. `task drive:check` runs every scenario of
/// this system against the final terminal and window programs, with a
/// synthetic model service, a real gateway and a new project each time.
/// `trial` tells whether the client was started for a test project.
system Person {
    params { trial: Bool = true; }

    state { held: Bool = false; }

    /// The model service gets its next reply.
    operation answers(script: Script) {
        update { held: match script { Script.held(answer) => true, _ => state.held } };
    }

    /// The model service sends the rest of a held answer.
    operation resumes() {
        require state.held else nothing-held;
        update { held: false };
    }

    operation types(text: String) {
        require text != "" else nothing-to-type;
        update {};
    }

    operation presses(key: String) {
        require keyName(key) else unknown-key;
        require params.trial || key != "Ctrl+Y" && key != "Ctrl+X" else approval-needs-a-person;
        update {};
    }

    operation clicks(part: String) {
        require params.trial || part != "Allow once" && part != "Deny" else approval-needs-a-person;
        update {};
    }

    /// Move the selection to a part without using it.
    operation focuses(part: String) {
        update {};
    }

    /// Notches of the wheel, up for a positive number.
    operation scrolls(notches: Int) {
        require notches != 0 else nothing-to-scroll;
        update {};
    }

    /// Wait for the sign. The scenario fails when it does not come.
    operation sees(sign: Sign) {
        update {};
    }

    /// A file of the project holds exactly this text.
    operation finds(file: String, text: String) {
        update {};
    }

    scenario streamed-table {
        step answers(Script.held(Held {start: "| File | Lines |\n|:--|--:|\n| `a.rs` | 12 |\n", rest: "| `b.rs` | 34 |\n\nTwo files."}));
        step types("Which files are there?");
        step presses("Enter");
        step sees(Sign.streams("| `a.rs` | 12 |"));
        step resumes();
        step sees(Sign.answered);
        step sees(Sign.text("| `b.rs` | 34 |"));
        step sees(Sign.text("Two files."));
        step sees(Sign.focus(PageFocus.editor));
    }

    scenario theme-menu {
        step types("/");
        step sees(Sign.focus(PageFocus.choices));
        step sees(Sign.offers("/theme"));
        step clicks("/theme");
        step sees(Sign.focus(PageFocus.palette));
        step focuses("dark");
        step sees(Sign.theme("dark"));
        step presses("Esc");
        step sees(Sign.theme("terminal"));
        step sees(Sign.focus(PageFocus.editor));
        step sees(Sign.draft(""));
    }

    scenario two-chats {
        step answers(Script.held(Held {start: "The first part", rest: " and the end."}));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.streams("The first part"));
        step presses("Ctrl+N");
        step sees(Sign.chats(2));
        step types("A draft for later");
        step clicks("Agents");
        step sees(Sign.page(LivePage.agents));
        step clicks("Chat 1");
        step sees(Sign.streams("The first part"));
        step sees(Sign.draft(""));
        step resumes();
        step sees(Sign.answered);
        step sees(Sign.text("The first part and the end."));
        step clicks("Agents");
        step clicks("Chat 2");
        step sees(Sign.draft("A draft for later"));
    }

    scenario reviewed-edit {
        step answers(Script.call(agents::WorkspaceAction.edit_file(agents::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("You denied the edit."));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("+ \"second\""));
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("You denied the edit."));
        step finds("notes.txt", "first\n");
        step answers(Script.call(agents::WorkspaceAction.edit_file(agents::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("The note is changed."));
        step types("Try again");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The note is changed."));
        step finds("notes.txt", "second\n");
    }

    scenario refused-call {
        step answers(Script.call(agents::WorkspaceAction.edit_file(agents::EditFile {path: "../notes.txt", before: "first", after: "second"})));
        step answers(Script.text("I stay inside the project."));
        step types("Change the note next door");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Refused: the path must be relative to the project"));
        step sees(Sign.text("I stay inside the project."));
        step finds("notes.txt", "first\n");
    }

    scenario cancelled-answer {
        step answers(Script.held(Held {start: "This takes long", rest: " and longer."}));
        step types("Take your time");
        step presses("Enter");
        step sees(Sign.streams("This takes long"));
        step clicks("Cancel");
        step sees(Sign.text("Cancelling"));
        step resumes();
        step sees(Sign.idle);
        step sees(Sign.text("Cancelled"));
        step answers(Script.text("Ready for more."));
        step types("Next question");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Ready for more."));
    }

    scenario long-answer {
        step answers(Script.lines(120));
        step types("Count to 120");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.latest);
        step scrolls(5);
        step sees(Sign.earlier);
        step clicks("Latest");
        step sees(Sign.latest);
        step presses("PageUp");
        step sees(Sign.earlier);
        step presses("Ctrl+End");
        step sees(Sign.latest);
    }

    scenario approval-stays-with-the-person {
        given { params: {trial: false} }
        step answers(Script.call(agents::WorkspaceAction.edit_file(agents::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once") refused(approval-needs-a-person);
        step presses("Ctrl+Y") refused(approval-needs-a-person);
        step sees(Sign.review);
        step finds("notes.txt", "first\n");
        step presses("Esc");
        step sees(Sign.idle);
        step sees(Sign.text("Cancelled"));
        step finds("notes.txt", "first\n");
    }
}
