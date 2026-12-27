//! The settings of the app: their file beside the theme, the values that the
//! chats and the window use, and the open settings page.
use super::{Chat, Result, Theme, drive::Remote, problem, visible};
use agents_runtime::native::{
    RouteInfo,
    audio::Devices,
    report, routes,
    sandbox::Workspace,
    settings::{Around, Entry, Facts, Page, Setting, Settings},
    vendor,
    work::Walls,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const RAISES: &str = "raising-needs-a-person";
/// A settings file is a few short lines.
const MOST: u64 = 4096;
const PAGE: usize = 8;

/// The values of now. A turn runs with its own copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Values {
    pub calls: i64,
    pub cents: i64,
    pub agent: String,
    pub model: String,
    pub reads: bool,
    pub theme: Theme,
    pub effects: bool,
    pub motion: bool,
    /// The size of the text in the window, in percent.
    pub text: i64,
    /// The names of the chosen devices, or the word for the system's default.
    pub microphone: String,
    pub output: String,
}

impl Values {
    fn of(rules: &Settings) -> Result<Self> {
        Ok(Self {
            calls: rules.number(Setting::Calls)?,
            cents: rules.number(Setting::Budget)?,
            agent: rules.text(Setting::Agent)?,
            model: rules.text(Setting::Model)?,
            reads: rules.text(Setting::Access)? == "read",
            theme: Theme::parse(&rules.text(Setting::Theme)?).ok_or("invalid-setting")?,
            effects: rules.on(Setting::Effects)?,
            motion: rules.on(Setting::Motion)?,
            text: rules.number(Setting::Text)?,
            microphone: rules.text(Setting::Microphone)?,
            output: rules.text(Setting::Output)?,
        })
    }
}

/// The page while it is open.
pub(super) struct Open {
    pub page: Page,
    /// Counted over the rows of all sections.
    pub selected: usize,
    pub notice: String,
    facts: Facts,
}

pub(super) struct Preferences {
    rules: Settings,
    pub now: Values,
    pub open: Option<Open>,
    /// Absent when its place is in the project, where an agent could write.
    folder: Option<PathBuf>,
}

/// The folder of the settings and of the theme.
fn place() -> Option<PathBuf> {
    let root = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let state = root("XDG_STATE_HOME").or_else(|| Some(root("HOME")?.join(".local/state")))?;
    Some(state.join("entaxis/agents"))
}

/// A folder that is not there yet comes to lie in the first one that is.
fn outside(folder: &Path, project: &Path) -> bool {
    let real = folder.ancestors().find_map(|p| p.canonicalize().ok());
    real.is_some_and(|real| !real.starts_with(project))
}

fn read(path: &Path) -> String {
    let mut bytes = Vec::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(MOST).read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(text.as_bytes())?;
    file.persist(path)?;
    Ok(())
}

/// One setting on each line of `settings`, and the theme in a file of its
/// own. Which of them count is for the Spec to decide.
fn stored(folder: &Path) -> Vec<Entry> {
    let mut entries: Vec<_> = read(&folder.join("settings"))
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (name, text) = line.split_once(' ').unwrap_or((line, ""));
            Entry {
                name: visible(name),
                text: visible(text.trim()),
            }
        })
        .filter(|entry| entry.name != Setting::Theme.name())
        .collect();
    let theme = read(&folder.join("theme"));
    if !theme.trim().is_empty() {
        entries.push(Entry::new(Setting::Theme, visible(theme.trim())));
    }
    entries
}

fn store(folder: &Path, entries: &[Entry]) -> io::Result<()> {
    let (theme, rest): (Vec<_>, Vec<_>) = entries
        .iter()
        .partition(|entry| entry.name == Setting::Theme.name());
    let lines: String = rest
        .iter()
        .map(|entry| format!("{} {}\n", entry.name, entry.text))
        .collect();
    write(&folder.join("settings"), &lines)?;
    let file = folder.join("theme");
    match theme.first() {
        Some(theme) => write(&file, &format!("{}\n", theme.text)),
        None => match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

fn can_write(workspace: Option<&Workspace>) -> bool {
    workspace.is_none_or(Workspace::can_write)
}

/// What a change has to respect. No chat gets a budget below what it has
/// spent and reserved.
fn around<'a>(
    chats: &[Chat],
    routes: &'a [RouteInfo],
    remote: Option<&Remote>,
) -> Result<Around<'a>> {
    let mut floor = 0;
    for chat in chats {
        let held = chat.turn.units + chat.turn.pending.unwrap_or(0);
        floor = floor.max(chat.ui.screen()?.spent + held);
    }
    Ok(Around {
        floor,
        routes,
        writable: can_write(chats.first().and_then(|chat| chat.run.workspace.as_ref())),
        driven: remote.is_some_and(Remote::acting),
        trial: remote.is_some_and(|remote| remote.trial),
    })
}

/// A path below the home folder starts with `~`.
fn short(path: &str) -> String {
    let home = env::var("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.into(),
    }
}

fn shortened(walls: Walls) -> Walls {
    let paths = |list: Vec<String>| list.iter().map(|path| short(path)).collect();
    Walls {
        read: paths(walls.read),
        write: paths(walls.write),
        empty: paths(walls.empty),
        network: walls.network,
    }
}

fn check_description(can_write: bool, reviewer: bool) -> String {
    if !reviewer && can_write {
        "Runs task check/test/build or spec check in the project folder (600 s limit)".into()
    } else {
        "Not offered (read-only)".into()
    }
}

/// Ask the running app, not a text about it. The sandboxes are those that
/// the next turn of this chat starts its tools in.
fn measure(
    chat: &Chat,
    remote: Option<&Remote>,
    renderer: String,
    devices: Devices,
) -> Result<Facts> {
    let run = chat.next()?;
    let workspace = run.workspace.as_ref();
    let asks = !run.reviewer && workspace.is_some_and(Workspace::asks);
    let walls = |changes| -> Result<Option<Walls>> {
        let walls = workspace.map(|w| w.walls(changes)).transpose()?;
        Ok(walls.map(shortened))
    };
    let gateway = &run.gateway;
    let check = workspace.map(|w| check_description(w.can_write(), run.reviewer));
    Ok(Facts {
        project: workspace.map(|w| short(&w.root().to_string_lossy())),
        writable: can_write(workspace),
        asks,
        reading: walls(false)?,
        changing: if asks { walls(true)? } else { None },
        vendor: vendor::walls(workspace).ok().map(shortened),
        check,
        agent: chat.agent.clone(),
        alias: run.model.clone(),
        routes: routes(gateway).unwrap_or_default(),
        devices,
        socket: short(&gateway.to_string_lossy()),
        gateway: report(gateway, &run.model).unwrap_or_default(),
        version: env!("CARGO_PKG_VERSION").into(),
        renderer,
        remote: remote.map(|remote| remote.name.clone()),
        trial: remote.is_some_and(|remote| remote.trial),
    })
}

fn refusal(reason: &str, facts: &Facts) -> String {
    match reason {
        "below-spent" => "A chat has already spent or reserved more than that".into(),
        "project-is-read-only" => {
            "The running app is part of this project, so its agents only read it".into()
        }
        "started-read-only" => "This app was started with --read-only".into(),
        "no-route" if facts.routes.is_empty() => "The gateway names no route".into(),
        "no-route" => "The gateway has no route for this agent".into(),
        "no-device" => "No device found".into(),
        RAISES => "Only a person can raise this".into(),
        _ => problem(reason),
    }
}

impl Preferences {
    /// The defaults of the Spec, without a file and without a start option.
    pub fn standard() -> Result<Values> {
        Ok(Self::at(None, None, &[], &[])?.now)
    }

    /// `given` holds the options at the start. They win over the file.
    pub fn load(
        project: Option<&Workspace>,
        given: &[Entry],
        routes: &[RouteInfo],
    ) -> Result<Self> {
        Self::at(place(), project.map(Workspace::root), given, routes)
    }

    pub(super) fn at(
        folder: Option<PathBuf>,
        project: Option<&Path>,
        given: &[Entry],
        routes: &[RouteInfo],
    ) -> Result<Self> {
        let folder = folder.filter(|folder| project.is_none_or(|root| outside(folder, root)));
        let mut rules = Settings::default();
        let kept = folder.as_deref().map(stored).unwrap_or_default();
        rules.load(&kept, given, routes)?;
        Ok(Self {
            now: Values::of(&rules)?,
            rules,
            open: None,
            folder,
        })
    }

    fn refresh(&mut self) -> Result<()> {
        if let Some(open) = &mut self.open {
            open.page = self.rules.page(&open.facts)?;
        }
        Ok(())
    }

    fn settle(&mut self) -> Result<bool> {
        self.now = Values::of(&self.rules)?;
        self.refresh()?;
        let kept = self.rules.kept()?;
        let folder = self.folder.as_deref();
        Ok(folder.is_some_and(|folder| store(folder, &kept).is_ok()))
    }

    /// Change how the app looks or sounds. This works without the page too.
    /// The answer tells whether the file has it.
    pub fn look(&mut self, setting: Setting, text: &str) -> Result<bool> {
        let free = Around {
            floor: 0,
            routes: &[],
            writable: true,
            driven: false,
            trial: false,
        };
        self.rules.change(setting, text, &free)?;
        self.settle()
    }

    /// Open the page with the facts of one chat.
    pub fn show(
        &mut self,
        chat: &Chat,
        remote: Option<&Remote>,
        renderer: String,
        devices: Devices,
    ) -> Result<()> {
        let facts = measure(chat, remote, renderer, devices)?;
        self.rules.keep()?;
        self.open = Some(Open {
            page: self.rules.page(&facts)?,
            selected: 0,
            notice: String::new(),
            facts,
        });
        Ok(())
    }

    /// A key on the open page. No key reaches the chat behind it.
    pub fn key(
        &mut self,
        key: KeyEvent,
        chats: &[Chat],
        remote: Option<&mut Remote>,
    ) -> Result<()> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let asked = self.open.as_ref().is_some_and(|open| open.page.asks);
        let resets = ctrl && key.code == KeyCode::Char('l');
        if asked && !resets {
            self.rules.keep()?;
            self.refresh()?;
        }
        let Some(open) = &mut self.open else {
            return Ok(());
        };
        let last = open.page.rows().count().saturating_sub(1);
        open.notice.clear();
        let up = key.code != KeyCode::Left;
        match key.code {
            // These answer the question of the reset and do nothing else.
            KeyCode::Esc | KeyCode::F(5) | KeyCode::Enter | KeyCode::Left | KeyCode::Right
                if asked =>
            {
                open.notice = "Nothing was reset".into();
            }
            KeyCode::Esc | KeyCode::F(5) => self.open = None,
            KeyCode::Char('c') if ctrl => self.open = None,
            KeyCode::Up | KeyCode::BackTab => open.selected = open.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => open.selected = last.min(open.selected + 1),
            KeyCode::PageUp => open.selected = open.selected.saturating_sub(PAGE),
            KeyCode::PageDown => open.selected = last.min(open.selected + PAGE),
            KeyCode::Home => open.selected = 0,
            KeyCode::End => open.selected = last,
            KeyCode::Char('r') if ctrl => {
                open.notice = "Recording works in the chat, not on this page".into();
            }
            _ if resets && !asked => {
                self.rules.ask_reset()?;
                self.refresh()?;
            }
            _ if resets => {
                let routes = open.facts.routes.clone();
                let around = around(chats, &routes, remote.as_deref())?;
                let done = self.rules.reset(&around);
                // A refusal ends the question too.
                self.rules.keep()?;
                self.refresh()?;
                self.tell(done.map(|()| "Everything is back to the defaults"), remote)?;
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Left => {
                let row = open.page.rows().nth(open.selected);
                let Some(setting) = row.and_then(|row| row.setting) else {
                    return Ok(());
                };
                let routes = open.facts.routes.clone();
                let done = match self.rules.next(setting, up, &open.facts)? {
                    Some(text) => {
                        let around = around(chats, &routes, remote.as_deref())?;
                        self.rules.change(setting, &text, &around).map(|()| "")
                    }
                    None if setting == Setting::Model => Err("no-route".into()),
                    None if matches!(setting, Setting::Microphone | Setting::Output) => {
                        Err("no-device".into())
                    }
                    None if up => Ok("This is the highest value"),
                    None => Ok("This is the lowest value"),
                };
                self.tell(done, remote)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Say on the page what came of a key. A program that asked for more than
    /// it may gets the refusal as its answer too.
    fn tell(&mut self, done: Result<&str>, remote: Option<&mut Remote>) -> Result<()> {
        let notice = match &done {
            Ok(said) if self.settle()? => (*said).to_owned(),
            Ok(_) => "This holds until the app ends · could not save the settings".into(),
            Err(reason) => {
                if reason == RAISES
                    && let Some(remote) = remote
                {
                    remote.deny(reason);
                }
                let facts = self.open.as_ref().map(|open| &open.facts);
                facts.map_or_else(String::new, |facts| refusal(reason, facts))
            }
        };
        if let Some(open) = &mut self.open {
            open.notice = notice;
        }
        Ok(())
    }

    /// A chat takes the limits for its next prompt. A running turn keeps its
    /// own.
    pub fn apply(&self, chats: &mut [Chat]) {
        for chat in chats.iter_mut().filter(|chat| !chat.activity.running()) {
            chat.run.max_turns = self.now.calls;
            chat.run.budget = self.now.cents * 10_000;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::sample, *};
    use agents_runtime::native::audio::Device;

    fn opened(folder: &Path) -> (Preferences, Vec<Chat>) {
        opened_with(folder, Devices::default())
    }

    fn opened_with(folder: &Path, devices: Devices) -> (Preferences, Vec<Chat>) {
        let mut prefs = Preferences::at(Some(folder.into()), None, &[], &[]).unwrap();
        let chats = vec![Chat::new(sample(), "native".into())];
        let renderer = "a test".into();
        prefs.show(&chats[0], None, renderer, devices).unwrap();
        (prefs, chats)
    }

    fn press(prefs: &mut Preferences, chats: &[Chat], codes: &[KeyCode]) -> String {
        for code in codes {
            let key = KeyEvent::new(*code, KeyModifiers::NONE);
            prefs.key(key, chats, None).unwrap();
        }
        prefs.open.as_ref().unwrap().notice.clone()
    }

    const RESET: &str = "Everything is back to the defaults";

    /// What the page says after a key with Ctrl.
    fn control(prefs: &mut Preferences, chats: &[Chat], letter: char) -> String {
        let key = KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL);
        prefs.key(key, chats, None).unwrap();
        let open = prefs.open.as_ref().unwrap();
        if open.notice.is_empty() {
            open.page.notice.clone()
        } else {
            open.notice.clone()
        }
    }

    #[test]
    fn a_change_is_kept_beside_the_theme_until_the_reset() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("entaxis/agents");
        let (mut prefs, chats) = opened(&folder);
        let first = prefs.now.clone();
        assert_eq!((first.calls, first.cents, first.reads), (64, 25, false));
        assert_eq!(press(&mut prefs, &chats, &[KeyCode::Right]), "");
        assert_eq!(read(&folder.join("settings")), "calls 96\n");
        assert!(!folder.join("theme").exists());
        assert!(prefs.look(Setting::Theme, "dark").unwrap());
        assert_eq!(read(&folder.join("theme")), "dark\n");
        assert!(prefs.look(Setting::Theme, "pink").is_err());

        let next = Preferences::at(Some(folder.clone()), None, &[], &[]).unwrap();
        assert_eq!(next.now, prefs.now);
        assert_eq!((next.now.calls, next.now.theme), (96, Theme::Dark));
        // An option wins for one start and does not touch the file.
        let given = [Entry::new(Setting::Calls, "2")];
        let given = Preferences::at(Some(folder.clone()), None, &given, &[]).unwrap();
        assert_eq!(given.now.calls, 2);
        assert_eq!(read(&folder.join("settings")), "calls 96\n");

        assert!(control(&mut prefs, &chats, 'l').starts_with("Reset all settings"));
        assert_eq!(control(&mut prefs, &chats, 'l'), RESET);
        assert_eq!(prefs.now, first);
        assert_eq!(read(&folder.join("settings")), "");
        assert!(!folder.join("theme").exists());
    }

    /// The key that records in the chat must not take the settings.
    #[test]
    fn a_reset_asks_first_and_the_recording_key_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (mut prefs, chats) = opened(dir.path());
        press(&mut prefs, &chats, &[KeyCode::Right]);
        let said = control(&mut prefs, &chats, 'r');
        assert!(said.starts_with("Recording works in the chat"), "{said}");
        for code in [KeyCode::Esc, KeyCode::F(5), KeyCode::Enter, KeyCode::Left] {
            assert!(control(&mut prefs, &chats, 'l').ends_with("Esc keeps them"));
            assert_eq!(press(&mut prefs, &chats, &[code]), "Nothing was reset");
            assert_eq!(prefs.now.calls, 96);
        }
        // Another key ends the question and does its own work.
        control(&mut prefs, &chats, 'l');
        assert_eq!(press(&mut prefs, &chats, &[KeyCode::Down]), "");
        assert_eq!(prefs.open.as_ref().unwrap().selected, 1);
        // So does a page that was closed in between.
        control(&mut prefs, &chats, 'l');
        prefs.open = None;
        prefs
            .show(&chats[0], None, "a test".into(), Devices::default())
            .unwrap();
        assert!(control(&mut prefs, &chats, 'l').ends_with("Esc keeps them"));
        assert_eq!(read(&dir.path().join("settings")), "calls 96\n");
    }

    #[test]
    fn a_chosen_device_is_kept_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let select = |prefs: &mut Preferences, setting| {
            let open = prefs.open.as_mut().unwrap();
            let mut rows = open.page.rows();
            open.selected = rows.position(|row| row.setting == Some(setting)).unwrap();
        };
        let devices = Devices {
            inputs: vec![Device {
                name: "usb.mic".into(),
                label: "Desk microphone".into(),
                preferred: false,
            }],
            outputs: Vec::new(),
        };
        let (mut prefs, chats) = opened_with(dir.path(), devices);
        select(&mut prefs, Setting::Output);
        let said = press(&mut prefs, &chats, &[KeyCode::Right]);
        assert_eq!(said, "No device found");
        select(&mut prefs, Setting::Microphone);
        press(&mut prefs, &chats, &[KeyCode::Right]);
        let kept = read(&dir.path().join("settings"));
        assert_eq!(kept, "microphone usb.mic\n");
        let open = prefs.open.as_ref().unwrap();
        let row = open.page.rows().nth(open.selected).unwrap();
        assert_eq!(row.value, "Desk microphone");

        // The device is gone at the next start. It is named, not replaced.
        let (mut prefs, _) = opened(dir.path());
        assert_eq!(prefs.now.microphone, "usb.mic");
        select(&mut prefs, Setting::Microphone);
        let open = prefs.open.as_ref().unwrap();
        let row = open.page.rows().nth(open.selected).unwrap();
        assert_eq!(row.value, "usb.mic, not found");
    }

    #[test]
    fn a_damaged_file_falls_back_to_the_defaults_and_the_page_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_owned();
        let bad = "calls 4000\nbudget 50\naccess write\nshell on\n\n\u{1b}[31m\n";
        fs::write(folder.join("settings"), bad).unwrap();
        fs::write(folder.join("theme"), "pink").unwrap();
        let (prefs, _) = opened(&folder);
        let now = &prefs.now;
        assert_eq!((now.calls, now.cents, now.reads), (64, 50, false));
        assert_eq!(now.theme, Theme::Terminal);
        let page = &prefs.open.as_ref().unwrap().page;
        for (setting, sound) in [
            (Setting::Calls, false),
            (Setting::Budget, true),
            (Setting::Access, false),
            (Setting::Theme, false),
        ] {
            let mut rows = page.rows();
            let row = rows.find(|row| row.setting == Some(setting)).unwrap();
            let note = "The stored value is not valid";
            assert_eq!(row.note.starts_with(note), !sound, "{row:?}");
        }
        assert!(page.notice.contains("shell"));
        assert!(!page.notice.contains('\u{1b}'));

        fs::write(folder.join("settings"), vec![0xff; 100_000]).unwrap();
        assert_eq!(opened(&folder).0.now.calls, 64);
        fs::remove_file(folder.join("settings")).unwrap();
        fs::create_dir(folder.join("settings")).unwrap();
        let (mut prefs, chats) = opened(&folder);
        let said = press(&mut prefs, &chats, &[KeyCode::Right]);
        assert!(said.ends_with("could not save the settings"), "{said}");
        assert_eq!(prefs.now.calls, 96);
    }

    /// An agent can write in its project, so no setting comes from there.
    #[test]
    fn settings_in_the_project_are_neither_read_nor_written() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = root.join("project");
        fs::create_dir_all(project.join("state")).unwrap();
        fs::write(project.join("state/settings"), "calls 128\n").unwrap();
        std::os::unix::fs::symlink(project.join("state"), root.join("link")).unwrap();
        for (folder, free) in [
            (project.join("state"), false),
            (project.join("state/new/agents"), false),
            (root.join("link"), false),
            (root.join("link/new"), false),
            (root.join("state/agents"), true),
        ] {
            let prefs = Preferences::at(Some(folder.clone()), Some(&project), &[], &[]);
            let mut prefs = prefs.unwrap();
            assert_eq!(prefs.now.calls, 64);
            let saved = prefs.look(Setting::Theme, "dark").unwrap();
            assert_eq!(saved, free, "{folder:?}");
            assert_eq!(folder.join("theme").exists(), free);
        }
    }

    #[test]
    fn a_running_turn_and_the_spent_money_bound_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let (mut prefs, mut chats) = opened(dir.path());
        chats[0].activity.start("Go");
        press(&mut prefs, &chats, &[KeyCode::Right]);
        prefs.apply(&mut chats);
        assert_eq!(chats[0].run.max_turns, 16);
        chats[0].activity.end(&Ok("ok".into()));
        prefs.apply(&mut chats);
        assert_eq!(chats[0].run.max_turns, 96);

        // The step down from 25 cents is 10 cents.
        chats[0].turn.units = 90_000;
        chats[0].turn.pending = Some(10_001);
        let said = press(&mut prefs, &chats, &[KeyCode::Down, KeyCode::Left]);
        assert!(said.contains("already spent"), "{said}");
        assert_eq!(prefs.now.cents, 25);
        chats[0].turn.pending = Some(10_000);
        assert_eq!(press(&mut prefs, &chats, &[KeyCode::Left]), "");
        assert_eq!(prefs.now.cents, 10);
    }

    /// Every setting has its row, and no key on the page allows a change
    /// without asking.
    #[test]
    fn the_page_offers_no_change_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        let (mut prefs, chats) = opened(dir.path());
        let row = |prefs: &Preferences| {
            let open = prefs.open.as_ref().unwrap();
            open.page.rows().nth(open.selected).unwrap().clone()
        };
        while row(&prefs).setting != Some(Setting::Access) {
            press(&mut prefs, &chats, &[KeyCode::Down]);
        }
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(row(&prefs).value);
            press(&mut prefs, &chats, &[KeyCode::Enter]);
        }
        let choices = ["Ask before changes", "Read only"];
        assert_eq!(seen, [choices, choices].concat());
        press(&mut prefs, &chats, &[KeyCode::End]);
        assert_eq!(row(&prefs).setting, None);
        let kept = prefs.now.clone();
        press(&mut prefs, &chats, &[KeyCode::Enter, KeyCode::Right]);
        assert_eq!(prefs.now, kept);
    }

    #[test]
    fn settings_describes_checks_without_running_them() {
        assert!(check_description(true, false).contains("600 s limit"));
        assert_eq!(check_description(false, false), "Not offered (read-only)");
        assert_eq!(check_description(true, true), "Not offered (read-only)");
    }
}
