systems 2

package live;

use agentic-sdk;

/// A program can take a person's place at either client: it sees the same
/// page and enters the same keys and clicks. Both clients report one sight.
enum Voice { user, agent, tool, proposal, note, error, summary }

/// The text is what the page shows: an open output and the command of a check
/// stand below the row of their call. `part` opens and closes the output.
struct Utterance {
    voice: Voice;
    text: String;
    part: String?;
}

/// Where a part is, from the top left corner: points of the window, or cells
/// of the terminal.
struct Area {
    x: Int;
    y: Int;
    width: Int;
    height: Int;
}

/// A part of the page that a person can use. The `focus` keys move the
/// selection to it, if it can hold one, and the `press` key uses it. In the
/// terminal only what takes a click there has an area.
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
    card: String;
    running: Bool;
    need: Need;
    active: Bool;
}

/// Every message in full, also what is out of view. `below` is the distance
/// to the latest text and 0 when the page follows it. `labels` is what stands
/// around the messages when the page has room for all of it, and `lead` is the
/// button that looks like the answer to `Enter`.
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
    labels: List<String>;
    lead: String?;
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
    lacks(String),
    streams(String),
    offers(String),
    part(String),
    chats(Int),
    unasked,
    neutral,
}

fn shown(sight: Sight, text: String) -> Bool {
    contains(sight.status, text) || any(sight.messages, |m| contains(m.text, text)) || any(sight.labels, |l| contains(l, text))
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
            Sign.text(text) => shown(sight, text),
            Sign.lacks(text) => !shown(sight, text),
            Sign.streams(text) => sight.busy && any(lastTurn(sight), |m| m.voice == Voice.agent && contains(m.text, text)),
            Sign.offers(item) => contains(sight.menu, item),
            Sign.part(name) => any(sight.parts, |p| p.name == name),
            Sign.chats(count) => len(sight.chats) == count,
            Sign.unasked => !sight.review && !any(lastTurn(sight), |m| m.voice == Voice.proposal),
            Sign.neutral => sight.lead == null,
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
        step shows(sample(true, [said(Voice.user, "Go"), said(Voice.agent, "One, two")]), Sign.streams("One")) expect { result; };
        step shows(sample(true, [said(Voice.user, "Go")]), Sign.idle) expect { !result; };
        step shows(sample(false, [said(Voice.user, "Go"), said(Voice.agent, "One"), said(Voice.summary, "1s")]), Sign.answered) expect { result; };
        step shows(sample(false, [said(Voice.agent, "One"), said(Voice.summary, "1s"), said(Voice.user, "Go"), said(Voice.error, "No"), said(Voice.summary, "1s")]), Sign.answered) expect { !result; };
        step shows(sample(false, []), Sign.answered) expect { !result; };
        step shows(sample(false, []), Sign.text("Ready")) expect { result; };
        step shows(sample(false, []), Sign.lacks("Ready")) expect { !result; };
        step shows(sample(false, []), Sign.text("Enter sends")) expect { result; };
        step shows(sample(false, []), Sign.neutral) expect { !result; };
        step shows(sample(false, []), Sign.part("Chats")) expect { result; };
        step shows(sample(false, []), Sign.part("Latest")) expect { !result; };
        step shows(sample(false, [said(Voice.user, "Go"), said(Voice.proposal, "+ 1"), said(Voice.user, "On")]), Sign.unasked) expect { result; };
        step shows(sample(false, [said(Voice.user, "Go"), said(Voice.proposal, "+ 1")]), Sign.unasked) expect { !result; };
    }
}

fn said(voice: Voice, text: String) -> Utterance {
    Utterance {voice: voice, text: text, part: null}
}

fn sample(busy: Bool, messages: List<Utterance>) -> Sight {
    Sight {
        page: LivePage.chat, focus: PageFocus.editor, theme: "terminal", draft: "", cursor: 0, status: "Ready",
        busy: busy, review: false, messages: messages, below: 0, menu: [], selected: 0, chats: [],
        parts: [Part {name: "Chats", area: null, focus: null, press: "Ctrl+O"}],
        labels: ["Enter sends"], lead: "Send",
    }
}

/// What the synthetic model service sends for one request. A held answer
/// stops after its start until the scenario lets it go on.
struct Held {
    start: String;
    rest: String;
}

/// A reply for a sub-agent. `costly` is a text whose bill takes the whole
/// context.
enum PartReply {
    text(String),
    held(Held),
    call(agentic-sdk::WorkspaceAction),
    costly(String),
}

/// Sub-agents ask at the same time, so a script for one names its title. One
/// that asks without a script for its title gets an error of the service.
struct Titled {
    title: String;
    reply: PartReply;
}

/// `always` repeats its call for each request until there is a next script.
enum Script {
    text(String),
    cut(String),
    lines(Int),
    held(Held),
    call(agentic-sdk::WorkspaceAction),
    always(agentic-sdk::WorkspaceAction),
    titled(Titled),
}

fn heldBack(script: Script) -> Bool {
    match script {
        Script.held(answer) => true,
        Script.titled(answer) => match answer.reply { PartReply.held(part) => true, _ => false },
        _ => false,
    }
}

fn keyName(name: String) -> Bool {
    matches_regex(name, "^(((Ctrl|Shift)\\+)?(Enter|Esc|Tab|Up|Down|Left|Right|Home|End|PageUp|PageDown|Backspace|Delete)|F[2-6]|Ctrl\\+[A-Z])$")
}

/// A person in front of a client. `task drive:check` runs every scenario of
/// this system against the final terminal and window programs, with a
/// synthetic model service, a real gateway and a new project each time.
/// `trial` tells whether the client was started for a test project, and
/// `turns` how many replies of the model one prompt may take, and `cents` what
/// a chat may cost.
system Person {
    params { trial: Bool = true; turns: Int = 64; cents: Int = 25; }

    state { held: Bool = false; }

    /// The model service gets its next reply.
    operation answers(script: Script) {
        update { held: heldBack(script) || state.held };
    }

    /// Send this many prompts, each after the answer to the one before. The
    /// model service has a short answer for each, and each one must show.
    operation prompts(count: Int) {
        require count > 0 else nothing-to-send;
        require !state.held else answer-is-held;
        update {};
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

    /// Step a row of the settings page up or down. A program cannot give an
    /// agent more calls or more money than the person did.
    operation raises(part: String) {
        require params.trial || part != "Model calls per prompt" && part != "Budget of a chat" else raising-needs-a-person;
        update {};
    }

    operation lowers(part: String) {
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

    /// The project has no file of this name.
    operation misses(file: String) {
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
        step sees(Sign.text("more, keep typing or press ↓"));
        step clicks("/theme");
        step sees(Sign.focus(PageFocus.palette));
        step focuses("dark");
        step sees(Sign.theme("dark"));
        step presses("Esc");
        step sees(Sign.theme("terminal"));
        step sees(Sign.focus(PageFocus.editor));
        step sees(Sign.draft(""));
    }

    /// A running turn goes on behind the page. A change stays for the next
    /// prompt, and the page shows it again.
    scenario settings-page {
        step answers(Script.held(Held {start: "The first part", rest: " and the end."}));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.streams("The first part"));
        step presses("F5");
        step sees(Sign.page(LivePage.settings));
        step sees(Sign.focus(PageFocus.settings));
        step sees(Sign.text("Model calls per prompt  64"));
        step raises("Model calls per prompt");
        step sees(Sign.text("Model calls per prompt  96"));
        step lowers("Budget of a chat");
        step sees(Sign.text("Budget of a chat  USD 0.10"));
        step clicks("Effects");
        step sees(Sign.text("Effects  Off"));
        step sees(Sign.text("Model route  scenario  Set at start"));
        step sees(Sign.text("Network of a tool  none"));
        step sees(Sign.text("Who approves a change  you, each one by itself"));
        step sees(Sign.text("Limit of the route  none"));
        step sees(Sign.text("Remote control  on as"));
        step resumes();
        step presses("Esc");
        step sees(Sign.page(LivePage.chat));
        step sees(Sign.answered);
        step sees(Sign.text("The first part and the end."));
        step types("/settings");
        step presses("Enter");
        step sees(Sign.text("Model calls per prompt  96"));
        step sees(Sign.text("Effects  Off"));
        step clicks("Reset all");
        step clicks("Reset now");
        step sees(Sign.text("Model calls per prompt  64"));
        step sees(Sign.text("Effects  On"));
        step presses("Esc");
        step sees(Sign.focus(PageFocus.editor));
    }

    /// The key that records in the chat changes no setting here, and all
    /// settings go only after a second word.
    scenario reset-asks-first {
        step presses("F5");
        step sees(Sign.page(LivePage.settings));
        step raises("Model calls per prompt");
        step sees(Sign.text("Model calls per prompt  96"));
        step presses("Ctrl+R");
        step sees(Sign.text("Recording works in the chat"));
        step sees(Sign.text("Model calls per prompt  96"));
        step clicks("Reset all");
        step sees(Sign.text("Reset all settings to their defaults?"));
        step sees(Sign.text("Model calls per prompt  96"));
        step presses("Esc");
        step sees(Sign.text("Nothing was reset"));
        step sees(Sign.page(LivePage.settings));
        step sees(Sign.text("Model calls per prompt  96"));
        step presses("Ctrl+L");
        step clicks("Keep");
        step sees(Sign.lacks("Reset now"));
        step sees(Sign.text("Model calls per prompt  96"));
        step presses("Ctrl+L");
        step sees(Sign.text("Reset now"));
        step presses("Ctrl+L");
        step sees(Sign.text("Everything is back to the defaults"));
        step sees(Sign.text("Model calls per prompt  64"));
        step presses("Esc");
        step sees(Sign.focus(PageFocus.editor));
    }

    /// The person decides what an agent may use. A program can still give it
    /// less.
    scenario raising-stays-with-the-person {
        given { params: {trial: false} }
        step presses("F5");
        step sees(Sign.page(LivePage.settings));
        step raises("Model calls per prompt") refused(raising-needs-a-person);
        step raises("Budget of a chat") refused(raising-needs-a-person);
        step sees(Sign.text("Model calls per prompt  64"));
        step lowers("Model calls per prompt");
        step sees(Sign.text("Model calls per prompt  48"));
    }

    scenario two-chats {
        step answers(Script.held(Held {start: "The first part", rest: " and the end."}));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.streams("The first part"));
        step presses("Ctrl+N");
        step sees(Sign.chats(2));
        step types("A draft for later");
        step clicks("Chats");
        step sees(Sign.page(LivePage.agents));
        step clicks("Chat 1");
        step sees(Sign.streams("The first part"));
        step sees(Sign.draft(""));
        step resumes();
        step sees(Sign.answered);
        step sees(Sign.text("The first part and the end."));
        step clicks("Chats");
        step clicks("Chat 2");
        step sees(Sign.draft("A draft for later"));
    }

    scenario reviewed-edit {
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("You denied the edit."));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("+ \"second\""));
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("You denied the edit."));
        step finds("notes.txt", "first\n");
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("The note is changed."));
        step types("Try again");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The note is changed."));
        step finds("notes.txt", "second\n");
    }

    /// A chat offers `run_check`. Without a local Taskfile it refuses without
    /// asking the person and without walking up to a parent folder.
    scenario run-check {
        step answers(Script.call(agentic-sdk::WorkspaceAction.run_check(agentic-sdk::RunCheck {task: agentic-sdk::CheckTask.test})));
        step answers(Script.text("There is no Taskfile.yml in this project."));
        step types("Test the project");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("run_check  test"));
        step sees(Sign.text("There is no Taskfile.yml in this project."));
        step sees(Sign.unasked);
    }

    /// A new file brings the missing folders of its path. The question names
    /// them, and none is there before the answer.
    scenario folders-of-a-new-file {
        step answers(Script.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "docs/guide/intro.md", content: "# Intro\n"})));
        step answers(Script.text("The guide stays away."));
        step types("Start a guide");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("new folder \"docs\"\nnew folder \"docs/guide\"\nwrite_file \"docs/guide/intro.md\""));
        step misses("docs");
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("The guide stays away."));
        step misses("docs");
        step answers(Script.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "docs/guide/intro.md", content: "# Intro\n"})));
        step answers(Script.text("The guide is there."));
        step types("Do it now");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The guide is there."));
        step finds("docs/guide/intro.md", "# Intro\n");
        step answers(Script.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "notes.txt/a/b.md", content: "x"})));
        step answers(Script.text("A file is in the way."));
        step types("Write below the note");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("A file is in the way."));
        step sees(Sign.unasked);
        step finds("notes.txt", "first\n");
    }

    /// A new folder comes with the folders above it, after one question. One
    /// that is there already needs no question.
    scenario reviewed-folder {
        step answers(Script.call(agentic-sdk::WorkspaceAction.create_folder(agentic-sdk::CreateFolder {path: "docs/guide"})));
        step answers(Script.text("The folder stays away."));
        step types("Make a folder for the guide");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("new folder \"docs\"\nnew folder \"docs/guide\"\ncreate_folder \"docs/guide\""));
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("The folder stays away."));
        step misses("docs");
        step answers(Script.call(agentic-sdk::WorkspaceAction.create_folder(agentic-sdk::CreateFolder {path: "docs/guide"})));
        step answers(Script.call(agentic-sdk::WorkspaceAction.create_folder(agentic-sdk::CreateFolder {path: "docs"})));
        step answers(Script.text("The folder is there."));
        step types("Make it now");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The folder is there."));
        step sees(Sign.text("create_folder  docs  ✓"));
        step answers(Script.call(agentic-sdk::WorkspaceAction.create_folder(agentic-sdk::CreateFolder {path: "notes.txt"})));
        step answers(Script.text("A file has that name."));
        step types("Make a folder of the note");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("A file has that name."));
        step sees(Sign.unasked);
        step finds("notes.txt", "first\n");
    }

    /// A person decides about each delete, and reads first that nobody can
    /// bring the content back.
    scenario reviewed-delete {
        step answers(Script.call(agentic-sdk::WorkspaceAction.delete_file(agentic-sdk::DeleteFile {path: "notes.txt"})));
        step answers(Script.text("The note stays."));
        step types("Delete the note");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("! Git does not hold this content. Nobody can restore it"));
        step sees(Sign.text("1 line, 6 B"));
        step sees(Sign.text("delete_file \"notes.txt\""));
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("The note stays."));
        step finds("notes.txt", "first\n");
        step answers(Script.call(agentic-sdk::WorkspaceAction.delete_file(agentic-sdk::DeleteFile {path: "notes.txt"})));
        step answers(Script.text("The note is gone."));
        step types("Delete it now");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The note is gone."));
        step misses("notes.txt");
    }

    /// A move names both paths, and never takes the place of something else.
    scenario reviewed-move {
        step answers(Script.call(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "notes.txt", to: "docs/note.txt"})));
        step answers(Script.text("The note stays."));
        step types("Move the note");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("new folder \"docs\"\nmove_file \"notes.txt\" → \"docs/note.txt\""));
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("The note stays."));
        step finds("notes.txt", "first\n");
        step misses("docs");
        step answers(Script.call(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "notes.txt", to: "docs/note.txt"})));
        step answers(Script.text("The note has moved."));
        step types("Move it now");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The note has moved."));
        step finds("docs/note.txt", "first\n");
        step misses("notes.txt");
        step answers(Script.call(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "docs/note.txt", to: "docs"})));
        step answers(Script.text("The folder is in the way."));
        step types("Name it like the folder");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Not done: something has the new path already"));
        step sees(Sign.unasked);
        step finds("docs/note.txt", "first\n");
    }

    /// A folder goes with everything in it, after one question.
    scenario reviewed-folder-delete {
        step answers(Script.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "docs/guide/intro.md", content: "# Intro\n"})));
        step answers(Script.text("The guide is there."));
        step types("Write a guide");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step finds("docs/guide/intro.md", "# Intro\n");
        step answers(Script.call(agentic-sdk::WorkspaceAction.delete_folder(agentic-sdk::DeleteFolder {path: "docs"})));
        step answers(Script.text("The guide stays."));
        step types("Delete the guide");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("1 file, 8 B: \"docs/guide/intro.md\""));
        step sees(Sign.text("delete_folder \"docs\""));
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("The guide stays."));
        step finds("docs/guide/intro.md", "# Intro\n");
        step answers(Script.call(agentic-sdk::WorkspaceAction.delete_folder(agentic-sdk::DeleteFolder {path: "docs"})));
        step answers(Script.text("The guide is gone."));
        step types("Delete it now");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The guide is gone."));
        step misses("docs");
        step finds("notes.txt", "first\n");
    }

    scenario tool-output {
        step answers(Script.call(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "notes.txt", offset: 0, limit: 10})));
        step answers(Script.text("The note has one word."));
        step types("Read the note");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.lacks("\nfirst"));
        step clicks("Output 1");
        step sees(Sign.text("\nfirst"));
        step clicks("Output 1");
        step sees(Sign.lacks("\nfirst"));
        step presses("Ctrl+E");
        step sees(Sign.text("\nfirst"));
        step presses("Esc");
        step sees(Sign.lacks("\nfirst"));
    }

    /// The row of an outline tells how much there is, and its rows name lines.
    scenario outline-of-a-file {
        step answers(Script.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "guide.md", content: "# Guide\n\n## Install\nRun it.\n"})));
        step answers(Script.text("The guide is there."));
        step types("Write a guide");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step answers(Script.call(agentic-sdk::WorkspaceAction.outline(agentic-sdk::FileOutline {path: "guide.md"})));
        step answers(Script.text("The guide has one part."));
        step types("What is in the guide?");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("outline  guide.md  ✓  2 items"));
        step sees(Sign.lacks("3 to 4  2  2    ## Install"));
        step clicks("Output 2");
        step sees(Sign.text("1 to 4  0  4  # Guide"));
        step sees(Sign.text("3 to 4  2  2    ## Install"));
    }

    scenario chat-that-needs-you {
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("The note stays."));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step presses("Ctrl+N");
        step sees(Sign.chats(2));
        step sees(Sign.lacks("Change the note"));
        step sees(Sign.part("1 needs you"));
        step clicks("1 needs you");
        step sees(Sign.text("Change the note"));
        step sees(Sign.review);
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("The note stays."));
        step finds("notes.txt", "first\n");
        step presses("Ctrl+G");
        step sees(Sign.text("No other chat needs you"));
    }

    scenario refused-call {
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "../notes.txt", before: "first", after: "second"})));
        step answers(Script.text("I stay inside the project."));
        step types("Change the note next door");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Refused: the path must be relative to the project"));
        step sees(Sign.text("I stay inside the project."));
        step finds("notes.txt", "first\n");
    }

    /// The agent wants more replies than one prompt may take. The page says
    /// which limit ended the prompt, and the chat goes on.
    /// The answer reached the output limit of its route. Its text stays, and the
    /// next prompt gets the rest.
    scenario answer-that-was-cut-off {
        step answers(Script.cut("The first half."));
        step answers(Script.text("The second half."));
        step types("Explain it");
        step presses("Enter");
        step sees(Sign.text("cut off at the limit of 9 tokens"));
        step sees(Sign.idle);
        step sees(Sign.text("The first half."));
        step types("continue");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("The second half."));
    }

    scenario named-limit {
        given { params: {turns: 2} }
        step answers(Script.always(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "notes.txt", offset: 0, limit: 10})));
        step types("Read the note until you know it");
        step presses("Enter");
        step sees(Sign.idle);
        step answers(Script.text("I used all my replies."));
        step types("What happened?");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("I used all my replies."));
        step sees(Sign.text("limit"));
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

    /// A chat goes on after its prompts are more than one request takes.
    scenario many-prompts {
        step prompts(36);
        step sees(Sign.text("Answer 1."));
        step sees(Sign.latest);
    }

    /// The page says it when a request leaves the oldest prompts out.
    scenario forgotten-prompts {
        step prompts(33);
        step sees(Sign.lacks("The oldest prompts and answers"));
        step answers(Script.text("The chat goes on."));
        step types("Do you still know the first one?");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("The chat goes on."));
        step sees(Sign.text("The oldest prompts and answers of this chat no longer fit. The model does not see them"));
    }

    /// Text that a person types during an answer stays a draft, and only an
    /// `Enter` after the answer sends it.
    scenario draft-during-answer {
        step answers(Script.held(Held {start: "The first part", rest: " and the end."}));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.streams("The first part"));
        step types("And the tests?");
        step sees(Sign.draft("And the tests?"));
        step sees(Sign.text("Draft kept. Send it when this answer is done."));
        step presses("Enter");
        step sees(Sign.draft("And the tests?"));
        step resumes();
        step sees(Sign.answered);
        step sees(Sign.text("The first part and the end."));
        step sees(Sign.draft("And the tests?"));
        step sees(Sign.lacks("Draft kept"));
        step answers(Script.text("They pass."));
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("They pass."));
        step sees(Sign.draft(""));
    }

    /// No key of a draft decides about an action.
    scenario draft-during-approval {
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("The note stays."));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step types("yes, allow it\nx and y");
        step presses("Enter");
        step presses("Tab");
        step sees(Sign.draft("yes, allow it\nx and y"));
        step sees(Sign.text("Draft kept"));
        step sees(Sign.review);
        step finds("notes.txt", "first\n");
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("The note stays."));
        step sees(Sign.draft("yes, allow it\nx and y"));
        step finds("notes.txt", "first\n");
    }

    /// The row of a call says who stopped it and why, with its output closed.
    scenario denied-and-refused {
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("You denied the edit."));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Deny");
        step sees(Sign.answered);
        step sees(Sign.text("edit_file  notes.txt  denied by you"));
        step sees(Sign.lacks("  failed  "));
        step sees(Sign.lacks("Action denied"));
        step answers(Script.call(agentic-sdk::WorkspaceAction.delete_folder(agentic-sdk::DeleteFolder {path: "notes.txt"})));
        step answers(Script.text("The note is no folder."));
        step types("Delete the folder of the note");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Not done: this is not a folder"));
        step sees(Sign.text("delete_folder  notes.txt  refused  "));
        step sees(Sign.lacks("  failed  "));
        step finds("notes.txt", "first\n");
    }

    /// A look at an output does not move the page.
    scenario output-and-back {
        step answers(Script.call(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "notes.txt", offset: 0, limit: 10})));
        step answers(Script.lines(120));
        step types("Read the note and count to 120");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.latest);
        step presses("Ctrl+E");
        step sees(Sign.text("\nfirst"));
        step sees(Sign.earlier);
        step presses("Esc");
        step sees(Sign.lacks("\nfirst"));
        step sees(Sign.latest);
        step scrolls(5);
        step sees(Sign.earlier);
        step presses("Ctrl+E");
        step presses("Esc");
        step sees(Sign.lacks("\nfirst"));
        step sees(Sign.earlier);
    }

    /// The page names a key as a person presses it. A letter alone belongs to
    /// the prompt.
    scenario keys-by-their-names {
        step answers(Script.call(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "notes.txt", offset: 0, limit: 10})));
        step answers(Script.lines(120));
        step types("Read the note and count to 120");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Ctrl+E output"));
        step sees(Sign.text("Ctrl+O chats"));
        step sees(Sign.text("Ctrl+T activity"));
        step sees(Sign.lacks("^"));
        step sees(Sign.lacks("Ctrl+End"));
        step types("e");
        step sees(Sign.draft("e"));
        step sees(Sign.lacks("\nfirst"));
        step presses("Ctrl+E");
        step sees(Sign.text("\nfirst"));
        step sees(Sign.earlier);
        step sees(Sign.text("Ctrl+End"));
        step sees(Sign.draft("e"));
        step presses("Ctrl+End");
        step sees(Sign.latest);
        step sees(Sign.lacks("Ctrl+End"));
    }

    /// A chat is a chat on every page. The old commands still work.
    scenario one-word-for-each-thing {
        step sees(Sign.part("Chats"));
        step sees(Sign.lacks("session"));
        step types("/");
        step sees(Sign.offers("/chats"));
        step sees(Sign.offers("/activity"));
        step presses("Esc");
        step types("/agents");
        step presses("Enter");
        step sees(Sign.page(LivePage.agents));
        step sees(Sign.text("1 chat"));
        step sees(Sign.text("Chat budget"));
        step sees(Sign.lacks("ession"));
        step presses("Esc");
        step types("/stats");
        step presses("Enter");
        step sees(Sign.text("Chat budget"));
        step types("/activity");
        step presses("Enter");
        step sees(Sign.lacks("Chat budget"));
        step types("/chats");
        step presses("Enter");
        step sees(Sign.page(LivePage.agents));
    }

    /// An approval has no default answer.
    scenario neutral-approval {
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"})));
        step answers(Script.text("The note stays."));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.neutral);
        step sees(Sign.text("Ctrl+Y"));
        step sees(Sign.text("Ctrl+X"));
        step presses("Enter");
        step sees(Sign.review);
        step finds("notes.txt", "first\n");
        step clicks("Deny");
        step sees(Sign.answered);
        step finds("notes.txt", "first\n");
    }

    /// Two parts of the work are read apart from the chat. The chat gets their
    /// answers, and each row opens to what its sub-agent did.
    scenario two-subagents {
        step answers(Script.call(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [
            agentic-sdk::DelegatedWork {title: "Start", instruction: "Read the notes and report."},
            agentic-sdk::DelegatedWork {title: "Limits", instruction: "Look for limits and report."},
        ]})));
        step answers(Script.titled(Titled {title: "Start", reply: PartReply.call(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "notes.txt", offset: 0, limit: 10}))}));
        step answers(Script.titled(Titled {title: "Start", reply: PartReply.text("The notes hold one word.")}));
        step answers(Script.titled(Titled {title: "Limits", reply: PartReply.text("There are no limits.")}));
        step answers(Script.text("Both parts are read."));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Both parts are read."));
        step sees(Sign.text("delegate  2 sub-agents  ✓"));
        step sees(Sign.text("Start  done  2 calls"));
        step sees(Sign.text("Limits  done  1 call"));
        step sees(Sign.lacks("The notes hold one word."));
        step sees(Sign.unasked);
        step clicks("Sub-agent 1");
        step sees(Sign.text("Do this part: Start"));
        step sees(Sign.text("Read the notes and report."));
        step sees(Sign.text("The notes hold one word."));
        step sees(Sign.lacks("Both parts are read."));
        step sees(Sign.lacks("\nfirst"));
        step presses("Ctrl+E");
        step sees(Sign.text("\nfirst"));
        step presses("Esc");
        step sees(Sign.lacks("\nfirst"));
        step sees(Sign.text("The notes hold one word."));
        step sees(Sign.text("Esc back to the chat"));
        step presses("Esc");
        step sees(Sign.text("Both parts are read."));
        step sees(Sign.lacks("The notes hold one word."));
        step sees(Sign.text("F6 sub-agents"));
        step presses("F6");
        step presses("F6");
        step sees(Sign.text("There are no limits."));
        step sees(Sign.lacks("Both parts are read."));
        step presses("F6");
        step sees(Sign.text("Both parts are read."));
        step clicks("Output 1");
        step sees(Sign.text("[1] Start: done\nThe notes hold one word."));
    }

    /// The question names the one that asks. The other one goes on meanwhile,
    /// and its page does not hide the question.
    scenario subagent-writes-a-file {
        step answers(Script.call(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [
            agentic-sdk::DelegatedWork {title: "Guide", instruction: "Write guide.md."},
            agentic-sdk::DelegatedWork {title: "Limits", instruction: "Look for limits and report."},
        ]})));
        step answers(Script.titled(Titled {title: "Guide", reply: PartReply.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "guide.md", content: "# Guide\n"}))}));
        step answers(Script.titled(Titled {title: "Guide", reply: PartReply.text("The guide is there.")}));
        step answers(Script.titled(Titled {title: "Limits", reply: PartReply.call(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "notes.txt", offset: 0, limit: 10}))}));
        step answers(Script.titled(Titled {title: "Limits", reply: PartReply.text("There are no limits.")}));
        step answers(Script.text("The guide is written."));
        step types("Write the documentation");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("write_file \"guide.md\""));
        step sees(Sign.text("asked by sub-agent 1, Guide"));
        step sees(Sign.text("Guide  asks you"));
        step sees(Sign.text("Limits  done  2 calls"));
        step misses("guide.md");
        step clicks("Sub-agent 2");
        step sees(Sign.text("There are no limits."));
        step sees(Sign.part("1 needs you"));
        step presses("Ctrl+Y");
        step misses("guide.md");
        step clicks("1 needs you");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("The guide is written."));
        step sees(Sign.text("Guide  done  2 calls"));
        step sees(Sign.text("changed guide.md"));
        step finds("guide.md", "# Guide\n");
    }

    /// Both want the same edit. The second one is compared with the file as it
    /// is then, so nobody is asked about it and the first edit stands alone.
    scenario subagents-edit-one-file {
        step answers(Script.call(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [
            agentic-sdk::DelegatedWork {title: "One", instruction: "Change the note."},
            agentic-sdk::DelegatedWork {title: "Two", instruction: "Change the note."},
        ]})));
        step answers(Script.titled(Titled {title: "One", reply: PartReply.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"}))}));
        step answers(Script.titled(Titled {title: "One", reply: PartReply.text("One is ready.")}));
        step answers(Script.titled(Titled {title: "Two", reply: PartReply.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"}))}));
        step answers(Script.titled(Titled {title: "Two", reply: PartReply.text("Two is ready.")}));
        step answers(Script.text("The note is changed."));
        step types("Change the note");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("asks you"));
        step sees(Sign.text("waits to ask you"));
        step clicks("Allow once");
        step sees(Sign.text("Approved once"));
        step sees(Sign.answered);
        step sees(Sign.text("One  done  2 calls"));
        step sees(Sign.text("Two  done  2 calls"));
        step finds("notes.txt", "second\n");
    }

    /// Each question comes on its own. Either one can be the first.
    scenario subagents-ask-in-turn {
        step answers(Script.call(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [
            agentic-sdk::DelegatedWork {title: "One", instruction: "Change the note."},
            agentic-sdk::DelegatedWork {title: "Two", instruction: "Write guide.md."},
        ]})));
        step answers(Script.titled(Titled {title: "One", reply: PartReply.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"}))}));
        step answers(Script.titled(Titled {title: "One", reply: PartReply.text("One is ready.")}));
        step answers(Script.titled(Titled {title: "Two", reply: PartReply.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "guide.md", content: "# Guide\n"}))}));
        step answers(Script.titled(Titled {title: "Two", reply: PartReply.text("Two is ready.")}));
        step answers(Script.text("Both files are ready."));
        step types("Change the note and write the guide");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("asks you"));
        step sees(Sign.text("waits to ask you"));
        step clicks("Allow once");
        step sees(Sign.text("Approved once"));
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.answered);
        step sees(Sign.text("One  done  2 calls"));
        step sees(Sign.text("Two  done  2 calls"));
        step finds("notes.txt", "second\n");
        step finds("guide.md", "# Guide\n");
    }

    /// The service has no reply for one of them. The other one still answers.
    scenario one-subagent-fails {
        step answers(Script.call(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [
            agentic-sdk::DelegatedWork {title: "Start", instruction: "Read the notes and report."},
            agentic-sdk::DelegatedWork {title: "Limits", instruction: "Look for limits and report."},
        ]})));
        step answers(Script.titled(Titled {title: "Limits", reply: PartReply.text("There are no limits.")}));
        step answers(Script.text("One part is missing."));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Start  failed"));
        step sees(Sign.text("Limits  done  1 call"));
        step sees(Sign.text("One part is missing."));
    }

    /// A file that a sub-agent wrote stays, and its row names it.
    scenario cancelled-subagents {
        step answers(Script.call(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [
            agentic-sdk::DelegatedWork {title: "Guide", instruction: "Write guide.md."},
            agentic-sdk::DelegatedWork {title: "Limits", instruction: "Look for limits and report."},
        ]})));
        step answers(Script.titled(Titled {title: "Guide", reply: PartReply.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "guide.md", content: "# Guide\n"}))}));
        step answers(Script.titled(Titled {title: "Guide", reply: PartReply.held(Held {start: "The guide", rest: " is there."})}));
        step answers(Script.titled(Titled {title: "Limits", reply: PartReply.text("There are no limits.")}));
        step types("Write the documentation");
        step presses("Enter");
        step sees(Sign.review);
        step clicks("Allow once");
        step sees(Sign.text("Guide  working"));
        step sees(Sign.text("Limits  done  1 call"));
        step clicks("Cancel");
        step sees(Sign.text("Cancelling"));
        step resumes();
        step sees(Sign.idle);
        step sees(Sign.text("Cancelled"));
        step sees(Sign.text("Guide  cancelled"));
        step sees(Sign.text("changed guide.md"));
        step sees(Sign.text("Limits  done  1 call"));
        step finds("guide.md", "# Guide\n");
        step clicks("Sub-agent 2");
        step sees(Sign.text("There are no limits."));
        step answers(Script.text("Ready for more."));
        step presses("Esc");
        step types("Next question");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Ready for more."));
    }

    /// One reply takes most of the budget. The other sub-agent stops before its
    /// call, and the chat can still use what is there.
    scenario budget-ends-for-subagents {
        given { params: {cents: 1} }
        step answers(Script.call(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [
            agentic-sdk::DelegatedWork {title: "One", instruction: "Read a lot."},
            agentic-sdk::DelegatedWork {title: "Two", instruction: "Read a lot."},
        ]})));
        step answers(Script.titled(Titled {title: "One", reply: PartReply.costly("One is read.")}));
        step answers(Script.titled(Titled {title: "Two", reply: PartReply.costly("Two is read.")}));
        step answers(Script.text("Half of it is read."));
        step types("Read it all");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("Half of it is read."));
        step sees(Sign.text("  done  1 call"));
        step sees(Sign.text("  stopped  0 calls"));
        step sees(Sign.text("raise it in /settings"));
    }

    /// The counts name what they count, and the panel names its chat.
    scenario counted-chats {
        step answers(Script.held(Held {start: "The first part", rest: " and the end."}));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.streams("The first part"));
        step presses("Ctrl+N");
        step sees(Sign.chats(2));
        step sees(Sign.text("2 of 2 chats  ·  1 running"));
        step presses("Ctrl+O");
        step sees(Sign.text("2 chats  ·  1 running"));
        step sees(Sign.text("Activity · Chat 2"));
        step focuses("Chat 1");
        step sees(Sign.text("Activity · Chat 1"));
        step resumes();
        step sees(Sign.text("2 chats  ·  none running"));
    }

    /// A cost has no more digits than a person needs. A proposal shows its
    /// lines and says it when the last one has no line break.
    scenario short-costs-and-changes {
        step sees(Sign.text("USD 0.00"));
        step sees(Sign.lacks("USD 0.000000"));
        step answers(Script.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "draft.txt", content: "one\n\ntwo\n"})));
        step answers(Script.text("The draft is there."));
        step types("Write a draft");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("+ \"one\"\n+ \"\"\n+ \"two\"\nwrite_file"));
        step clicks("Allow once");
        step sees(Sign.answered);
        step finds("draft.txt", "one\n\ntwo\n");
        step answers(Script.call(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "other.txt", content: "one"})));
        step answers(Script.text("No other file."));
        step types("Write another one");
        step presses("Enter");
        step sees(Sign.review);
        step sees(Sign.text("no line break at the end of the file"));
        step clicks("Deny");
        step sees(Sign.answered);
        step misses("other.txt");
    }

    scenario approval-stays-with-the-person {
        given { params: {trial: false} }
        step answers(Script.call(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "notes.txt", before: "first", after: "second"})));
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

    /// An @-prefix of a file of the workspace completes its path with Tab.
    /// Tab on plain text without an @ leaves the draft as it is.
    scenario at-mention-completion {
        step types("Look at notes");
        step sees(Sign.draft("Look at notes"));
        step presses("Tab");
        step sees(Sign.draft("Look at notes"));
        step types(" @not");
        step sees(Sign.draft("Look at notes @not"));
        step presses("Tab");
        step sees(Sign.draft("Look at notes @notes.txt"));
    }

    /// `/usage` shows the spend and the context, and `/reset` clears the chat
    /// while the spend stays.
    scenario usage-and-reset {
        given { params: {cents: 25} }
        step answers(Script.text("The note has one word."));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("The note has one word."));
        step types("/usage");
        step presses("Enter");
        step sees(Sign.text("USD 0.000011 spent of USD 0.250000 · 1 exchange · ~"));
        step sees(Sign.text("/ 32.7k ctx"));
        step types("/reset");
        step presses("Enter");
        step sees(Sign.lacks("Explain the project"));
        step sees(Sign.lacks("The note has one word."));
        step sees(Sign.text("USD 0.000011 spent of USD 0.250000 · 0 exchanges · ~"));
        step sees(Sign.text("/ 32.7k ctx"));
        step answers(Script.text("A fresh start."));
        step types("Start again");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("A fresh start."));
        step sees(Sign.lacks("Explain the project"));
    }

    /// `/changes` says that the chat changed nothing yet, and `/export` writes
    /// its JSON trace to the state folder.
    scenario changes-and-export {
        step types("/changes");
        step presses("Enter");
        step sees(Sign.text("No workspace changes in this chat yet."));
        step answers(Script.text("The note has one word."));
        step types("Explain the project");
        step presses("Enter");
        step sees(Sign.answered);
        step sees(Sign.text("The note has one word."));
        step types("/export");
        step presses("Enter");
        step sees(Sign.text("Exported trace to "));
        step sees(Sign.text(".json"));
    }

    scenario mcp-status {
        step types("/mcp");
        step presses("Enter");
        step sees(Sign.text("No MCP servers configured"));
    }
}
