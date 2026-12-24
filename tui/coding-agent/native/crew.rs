//! The sub-agents of a chat as both clients show them: one row for each in the
//! chat, and a page with all that it did. `Delegation` in `sdk/delegation.spec`
//! decides their states and gives the words for them.
use super::{
    Instant, LIMIT, Message, Progress,
    activity::{Activity, tool_label},
    ending, introduced, price, problem,
    screen::Call,
    stream, visible,
};
use agents_runtime::native::delegate::{Row, Rows};

struct Member {
    row: Row,
    activity: Activity,
    log: Vec<Message>,
    preview: Option<usize>,
}

#[derive(Default)]
pub(super) struct Crew {
    /// The sub-agents of all calls of this chat, the newest call last.
    members: Vec<Member>,
    /// The first one of the newest call.
    pub newest: usize,
    /// Its row in the log of the chat.
    at: usize,
    /// The newest call still runs.
    open: bool,
}

/// What one does now, in one text.
fn doing(row: &Row) -> Option<String> {
    let doing = row.doing.as_ref()?;
    Some(tool_label(doing.tool, &doing.target).replacen("  ", " ", 1))
}

/// The row of a sub-agent in its chat. Two spaces part the title, the state,
/// the calls, the cost and what it does now.
fn call(place: usize, row: &Row) -> Call {
    let title = visible(&row.title);
    let title: Vec<_> = title.split_whitespace().collect();
    let plural = if row.calls == 1 { "" } else { "s" };
    let mut text = format!(
        "{}  {}  {} call{plural}  {}",
        title.join(" "),
        row.state,
        row.calls,
        price(row.units)
    );
    if let Some(doing) = doing(row) {
        text.push_str(&format!("  {doing}"));
    }
    let mut below = Vec::new();
    if !row.note.is_empty() {
        below.push(problem(&row.note));
    }
    if !row.changed.is_empty() {
        below.push(format!("changed {}", visible(&row.changed.join(", "))));
    }
    Call {
        text,
        reason: (!below.is_empty()).then(|| below.join(" · ")),
        subagent: Some(place),
        ..Call::default()
    }
}

impl Member {
    fn new(row: &Row) -> Self {
        Self {
            row: row.clone(),
            activity: Activity::default(),
            log: Vec::new(),
            preview: None,
        }
    }

    /// What the rules say about it now. `most` is its limit of model calls.
    fn take(&mut self, at: Instant, row: &Row, most: i64) {
        let ends = row.ended && !self.row.ended;
        self.row = row.clone();
        if !row.ended && row.state != "waiting" && !self.activity.running() {
            self.activity.start(&row.title);
            self.activity.most = most;
        }
        self.activity.stamp(at);
        if ends {
            self.end();
        }
    }

    fn end(&mut self) {
        if let Some(i) = self.preview.take() {
            self.log.remove(i);
        }
        let end = match self.row.state.as_str() {
            "done" => Ok(String::new()),
            "cancelled" => Err("cancelled".to_owned()),
            "stopped" => Err(format!("{LIMIT}{}", self.row.note)),
            _ => Err(self.row.note.clone()),
        };
        if let Err(error) = &end {
            self.log.push(ending(error));
        }
        // One that never got a place has no times.
        if self.activity.running() {
            self.activity.end(&end);
            self.log.push(Message::Summary(self.activity.summary()));
        }
    }

    fn hear(&mut self, at: Instant, step: Progress) {
        self.activity.stamp(at);
        match step {
            Progress::Prompt(text) => self.log.push(Message::User(visible(&text))),
            Progress::Delta(text) => {
                self.activity.text();
                stream(&mut self.preview, &mut self.log, &text);
            }
            Progress::Answer(text) => {
                if let Some(i) = self.preview.take() {
                    self.log.remove(i);
                }
                self.log.push(Message::Agent(visible(&text)));
            }
            step => {
                introduced(&mut self.preview, &mut self.log, &step);
                self.activity.observe(&step, true, &mut self.log);
            }
        }
    }
}

impl Crew {
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// The first rows of a call come right after the row of its tool.
    pub fn show(&mut self, at: Instant, rows: &Rows, most: i64, log: &mut Vec<Message>) {
        if !self.open {
            (self.newest, self.at) = (self.members.len(), log.len());
            for row in &rows.rows {
                log.push(Message::Tool(call(self.members.len(), row)));
                self.members.push(Member::new(row));
            }
        }
        for (n, row) in rows.rows.iter().enumerate() {
            if let Some(message) = log.get_mut(self.at + n) {
                *message = Message::Tool(call(self.newest + n, row));
            }
            if let Some(member) = self.members.get_mut(self.newest + n) {
                member.take(at, row, most);
            }
        }
        self.open = !rows.ended;
    }

    /// What the one at this place of the newest call did.
    pub fn hear(&mut self, at: Instant, who: usize, step: Progress) {
        if let Some(member) = self.members.get_mut(self.newest + who) {
            member.hear(at, step);
        }
    }

    /// The turn is over, also when its call did not end by the rules.
    pub fn close(&mut self) {
        self.open = false;
        for member in &mut self.members[self.newest..] {
            if member.activity.running() {
                member.activity.end(&Err("cancelled".into()));
            }
        }
    }

    /// The one that asks, by its number in the newest call.
    pub fn asker(&self, number: usize) -> Option<usize> {
        let place = self.newest + number.checked_sub(1)?;
        (place < self.members.len()).then_some(place)
    }

    /// The question of this one is still open.
    pub fn asks(&self, place: usize) -> bool {
        self.members.get(place).is_some_and(|m| m.row.asks)
    }

    pub fn activity(&mut self, place: usize) -> Option<&mut Activity> {
        self.members.get_mut(place).map(|m| &mut m.activity)
    }

    pub fn page(&self, place: usize) -> Option<(&Activity, &[Message])> {
        let member = self.members.get(place)?;
        Some((&member.activity, &member.log))
    }

    /// The status on the page of a sub-agent.
    pub fn status(&self, place: usize) -> String {
        let Some(Member { row, .. }) = self.members.get(place) else {
            return String::new();
        };
        let mut status = format!("{} · {}", visible(&row.title), row.state);
        if let Some(doing) = doing(row) {
            status.push_str(&format!(" · {doing}"));
        }
        status
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{Chat, Need, Update, charged, permission::Decision, remark, sample, screen};
    use super::*;
    use agents_runtime::native::{Usage, delegate::Doing, protocol::Tool};
    use std::sync::mpsc;

    pub(in crate::native) fn row(title: &str, state: &str, calls: i64) -> Row {
        Row {
            title: title.into(),
            state: state.into(),
            note: String::new(),
            doing: None,
            asks: false,
            queued: false,
            ended: !matches!(state, "waiting" | "working"),
            calls,
            units: 30 * calls,
            changed: Vec::new(),
        }
    }

    fn rows(rows: Vec<Row>, held: i64) -> Update {
        Update::Step(Progress::Delegated(Rows {
            spent: rows.iter().map(|r| r.units).sum(),
            held,
            ended: rows.iter().all(|r| r.ended),
            next: None,
            rows,
        }))
    }

    fn sub(who: usize, step: Progress) -> Update {
        let step = Box::new(step);
        Update::Step(Progress::Sub { who, step })
    }

    /// A chat whose agent hands work to two sub-agents now.
    fn chat() -> Chat {
        let mut chat = Chat::new(sample(), "native".into());
        chat.activity.start("Explain the project");
        for event in [
            Update::Step(charged(1)),
            Update::Step(Progress::Tool {
                tool: Tool::Delegate,
                target: "2 sub-agents".into(),
                to: None,
            }),
            rows(
                vec![row("Start", "waiting", 0), row("Limits", "waiting", 0)],
                0,
            ),
            sub(0, Progress::Prompt("Do this part: Start\n\nRead.".into())),
            sub(1, Progress::Prompt("Do this part: Limits\n\nLook.".into())),
        ] {
            chat.update(Instant::now(), event);
        }
        chat
    }

    fn texts(log: &[Message]) -> Vec<&str> {
        log.iter()
            .filter_map(|message| match message {
                Message::Tool(call) => Some(call.text.as_str()),
                Message::User(text)
                | Message::Agent(text)
                | Message::Note(text)
                | Message::Error(text) => Some(text.as_str()),
                Message::Proposal(_) | Message::Summary(_) => None,
            })
            .collect()
    }

    fn page(chat: &Chat, place: usize) -> Vec<&str> {
        texts(chat.crew.page(place).unwrap().1)
    }

    #[test]
    fn a_sub_agent_has_a_row_in_the_chat_and_a_page_of_its_own() {
        let mut chat = chat();
        let mut reading = row("Start", "working", 1);
        reading.doing = Some(Doing {
            tool: Tool::ReadFile,
            target: "notes.txt".into(),
        });
        let mut failed = row("Limits", "failed", 1);
        failed.note = "gateway-read".into();
        for event in [
            rows(vec![reading, row("Limits", "working", 1)], 100),
            sub(0, Progress::Delta("The no".into())),
        ] {
            chat.update(Instant::now(), event);
        }
        assert_eq!(
            texts(&chat.log),
            [
                "delegate  2 sub-agents",
                "Start  working  1 call  USD 0.000030  read_file notes.txt",
                "Limits  working  1 call  USD 0.000030",
            ]
        );
        assert_eq!(chat.status, "0 of 2 sub-agents ready");
        assert_eq!(page(&chat, 0), ["Do this part: Start\n\nRead.", "The no"]);
        // What they spent and what their calls can still cost.
        assert_eq!((chat.turn.paid(), chat.turn.held()), (9 + 60, Some(100)));

        for event in [
            sub(0, Progress::Answer("The notes hold one word.".into())),
            rows(vec![row("Start", "done", 2), failed], 0),
            Update::Step(Progress::Charged(Usage {
                turns: 1,
                units: 9 + 90,
                ..Usage::default()
            })),
            Update::Step(Progress::Observed {
                ok: true,
                output: "[1] Start: done".into(),
            }),
        ] {
            chat.update(Instant::now(), event);
        }
        assert_eq!((chat.turn.paid(), chat.turn.held()), (99, None));
        let shown = texts(&chat.log);
        assert!(shown[0].starts_with("delegate  2 sub-agents  ✓"));
        assert_eq!(shown[1], "Start  done  2 calls  USD 0.000060");
        assert_eq!(
            page(&chat, 0),
            ["Do this part: Start\n\nRead.", "The notes hold one word."]
        );
        let Message::Tool(limits) = &chat.log[2] else {
            panic!("no row")
        };
        assert_eq!(limits.reason, Some(problem("gateway-read")));
        // Only the call itself has an output, with the report.
        assert_eq!(screen::outputs(&chat.log).collect::<Vec<_>>(), [0]);
        // The bill of the sub-agents belongs to their call.
        let costs: Vec<_> = chat.activity.steps.iter().map(|s| s.cost).collect();
        assert_eq!(costs, [90]);
    }

    /// The page of a sub-agent quotes them as the chat does.
    #[test]
    fn words_of_a_sub_agent_beside_a_change_are_quoted() {
        let mut chat = chat();
        chat.update(
            Instant::now(),
            rows(
                vec![row("Start", "working", 1), row("Limits", "waiting", 0)],
                0,
            ),
        );
        let (tool, target) = (Tool::WriteFile, "guide.md".into());
        for step in [
            Progress::Delta("I write it.".into()),
            Progress::Tool {
                tool,
                target,
                to: None,
            },
        ] {
            chat.update(Instant::now(), sub(0, step));
        }
        assert_eq!(page(&chat, 0)[1], remark("I write it."));
    }

    #[test]
    fn a_page_of_a_sub_agent_gives_the_chat_back_where_it_was() {
        let mut chat = chat();
        let ended = vec![row("Start", "done", 1), row("Limits", "done", 1)];
        chat.update(Instant::now(), rows(ended, 0));
        (chat.scroll, chat.overflow) = (40, 100);
        let visited = |chat: &Chat| chat.ui.screen().unwrap().visited;
        chat.visit(None).unwrap();
        assert_eq!((visited(&chat), chat.scroll), (Some(0), 0));
        (chat.scroll, chat.overflow) = (7, 10);
        chat.visit(None).unwrap();
        assert_eq!((visited(&chat), chat.scroll), (Some(1), 0));
        chat.leave().unwrap();
        assert_eq!(visited(&chat), None);
        assert_eq!((chat.scroll, chat.overflow), (40, 100));
        chat.leave().unwrap();
        // A second call of the chat has its own rows, and its first one opens.
        chat.update(Instant::now(), rows(vec![row("Third", "waiting", 0)], 0));
        chat.visit(None).unwrap();
        assert_eq!(visited(&chat), Some(2));
        assert_eq!(page(&chat, 2), Vec::<&str>::new());
    }

    #[test]
    fn compact_on_the_page_of_a_sub_agent_gives_the_chat_back() {
        let mut chat = chat();
        let ended = vec![row("Start", "done", 1), row("Limits", "done", 1)];
        chat.update(Instant::now(), rows(ended, 0));
        for rounds in [1, 3] {
            while chat.ui.screen().unwrap().previous.len() < rounds {
                chat.ui.insert("Go on").unwrap();
                chat.ui.enter().unwrap();
                chat.ui.finish(Some("Done"), 1).unwrap();
            }
            chat.visit(Some(1)).unwrap();
            assert!(chat.visiting());
            chat.ui.insert("/compact").unwrap();
            chat.enter(false, &[], &[]).unwrap();
            assert!(!chat.visiting());
            assert_eq!(chat.ui.screen().unwrap().visited, None);
            // Its rows stay, and each one still opens its own page.
            assert!(texts(&chat.log).contains(&"Limits  done  1 call  USD 0.000030"));
            assert_eq!(page(&chat, 1), ["Do this part: Limits\n\nLook."]);
        }
    }

    #[test]
    fn a_question_of_a_sub_agent_waits_in_the_chat() {
        let mut chat = chat();
        let asks = |state: &str, asks| {
            let mut one = row("Start", state, 1);
            (one.asks, one.ended) = (asks, false);
            one.doing = asks.then(|| Doing {
                tool: Tool::WriteFile,
                target: "guide.md".into(),
            });
            one
        };
        let limits = || row("Limits", "working", 1);
        let ask = |chat: &mut Chat| {
            let (reply, answer) = mpsc::channel();
            let text = "write_file".into();
            let asker = Some(1);
            chat.update(
                Instant::now(),
                rows(vec![asks("asks you", true), limits()], 0),
            );
            let (tool, target) = (Tool::WriteFile, "guide.md".into());
            let to = None;
            chat.update(Instant::now(), sub(0, Progress::Tool { tool, target, to }));
            chat.update(Instant::now(), Update::Approval { text, asker, reply });
            answer
        };
        let answer = ask(&mut chat);
        assert_eq!(
            (chat.need(), chat.activity.label()),
            (Need::Approval, "Awaiting approval")
        );
        chat.decide(Decision::Allow);
        assert_eq!(answer.recv(), Ok(Decision::Allow));
        assert_eq!(chat.status, "Approved once");
        let mut wrote = asks("working", false);
        wrote.changed = vec!["guide.md".into()];
        chat.update(Instant::now(), rows(vec![wrote, limits()], 0));
        // The next prompt of the chat can read about it.
        let deed = chat.turn.tools.last().unwrap();
        assert_eq!(
            (&*deed.tool, &*deed.target, &*deed.end),
            ("write_file", "guide.md", "done")
        );

        // The time ends a question. Nobody can answer it any more.
        let answer = ask(&mut chat);
        let mut late = row("Start", "stopped", 1);
        late.note = "the time of the prompt was over".into();
        chat.update(Instant::now(), rows(vec![late, limits()], 0));
        assert!(chat.approval.is_none() && answer.recv().is_err());
        let last = page(&chat, 0).last().copied();
        assert_eq!(
            last,
            Some("Stopped at a limit · the time of the prompt was over")
        );
    }

    #[test]
    fn an_older_gateway_is_named_once() {
        let mut chat = Chat::new(sample(), "native".into());
        for _ in 0..2 {
            chat.update(Instant::now(), Update::Step(Progress::OlderGateway));
        }
        let shown = texts(&chat.log);
        assert_eq!(shown.len(), 1);
        assert!(shown[0].contains("gateway is older than this app"));
    }
}
