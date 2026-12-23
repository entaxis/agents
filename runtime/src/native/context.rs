//! Which tool results a request still carries when it has no room for all.
//! The Spec decides in `fit`. This file weighs the results and writes the
//! line that takes the place of one.
use super::{
    Result,
    live::*,
    protocol::{Action, Exchange, Observation, ToolRound, answer, held, structure},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Shown {
    Whole,
    Newer,
    Changed,
    Room,
    Large,
}

const REMOVED: &str = "[Removed to save room: ";

impl Shown {
    fn reason(self) -> &'static str {
        match self {
            Self::Whole => "",
            Self::Newer => "A later result of the same call replaces it",
            Self::Changed => {
                "A later call changed this file. Call it again if you need the new text"
            }
            Self::Room => "Call it again if you still need it",
            Self::Large => "It is too large for this model. Ask for a smaller part, with a limit",
        }
    }

    /// The result as this request shows it. A line stays the line it is: a
    /// client can have removed the text before the gateway does.
    pub fn result(self, entry: &Exchange) -> Observation {
        if self == Self::Whole || entry.result.output.starts_with(REMOVED) {
            return entry.result.clone();
        }
        let (action, output) = (&entry.call.action, &entry.result.output);
        let facts = match action {
            Action::Outline { .. } => structure(output).map(|(items, _)| items),
            Action::ListFiles { .. } => output
                .strip_prefix('[')
                .and_then(|line| line.split([':', '.', ']']).next())
                .filter(|count| count.ends_with(" entry") || count.ends_with(" entries")),
            _ => held(output).map(|(lines, _)| lines),
        };
        let lines = match (facts, action) {
            (Some(facts), _) => facts.to_owned(),
            // The tool of an older client does not say what it read.
            (None, Action::ReadFile { offset, .. }) => {
                format!("{} lines from offset {offset}", output.lines().count())
            }
            _ => format!("{} lines", output.lines().count()),
        };
        let why = match (self, action) {
            (Self::Changed, Action::ListFiles { .. }) => {
                "A later call created or deleted a file below it. Call it again if you need the new list"
            }
            _ => self.reason(),
        };
        let (tool, target) = (action.tool().name(), action.target());
        Observation {
            ok: true,
            output: format!("{REMOVED}{tool} {target}, {lines}. {why}.]"),
        }
    }
}

/// The part of a dialogue that fits: the earlier exchanges from `earlier` on,
/// the rounds from `rounds` on, and each result in those rounds.
#[derive(Debug, Default, Deserialize)]
pub struct Fit {
    pub earlier: usize,
    pub rounds: usize,
    pub shown: Vec<Shown>,
}

/// The call without the texts of a change. The rule needs only its file.
fn target(action: &Action) -> Action {
    match action {
        Action::EditFile { path, .. } => Action::EditFile {
            path: path.clone(),
            before: String::new(),
            after: String::new(),
        },
        Action::WriteFile { path, .. } => Action::WriteFile {
            path: path.clone(),
            content: String::new(),
        },
        _ => action.clone(),
    }
}

/// The bytes that a value adds to a JSON array.
pub fn cost(value: &impl Serialize) -> Result<usize> {
    serde_json::to_vec(value)
        .map(|bytes| bytes.len() + 1)
        .map_err(|_| "cannot-encode".into())
}

/// The room of a dialogue and what already takes a part of it: `base` always,
/// `note` when a round goes, and each earlier exchange.
pub struct Room {
    pub budget: usize,
    pub base: usize,
    pub note: usize,
    pub earlier: Vec<usize>,
}

impl Room {
    /// `calls` weighs a round without its results and `result` weighs one.
    pub fn fit(
        &self,
        history: &[ToolRound],
        calls: impl Fn(&ToolRound) -> Result<usize>,
        result: impl Fn(&Observation) -> Result<usize>,
    ) -> Result<Fit> {
        let size = |n: usize| V2_Int(n as i64);
        let piece = |entry: &Exchange| -> Result<Val> {
            let mut line = 0;
            for shown in [Shown::Newer, Shown::Changed, Shown::Room, Shown::Large] {
                line = line.max(result(&shown.result(entry))?);
            }
            Ok(record(
                "live::Piece",
                &[
                    ("action", target(&entry.call.action).value()),
                    ("ok", ValBool(entry.result.ok)),
                    ("whole", size(result(&entry.result)?)),
                    ("line", size(line)),
                ],
            ))
        };
        let round = |round: &ToolRound| -> Result<Val> {
            let results = round.entries().iter().map(piece).collect::<Result<_>>()?;
            Ok(record(
                "live::Weight",
                &[
                    ("calls", size(calls(round)?)),
                    ("results", V2_ListOf(&results)),
                ],
            ))
        };
        let rounds = history.iter().map(round).collect::<Result<_>>()?;
        let earlier = self.earlier.iter().map(|n| size(*n)).collect();
        let fields = answer(
            "fit",
            &[
                ("budget", size(self.budget)),
                ("base", size(self.base)),
                ("note", size(self.note)),
                ("earlier", V2_ListOf(&earlier)),
                ("rounds", V2_ListOf(&rounds)),
            ],
        )?;
        decode_record("live::Fit", fields)
    }
}
