//! Which tool results a request still carries when it has no room for all.
//! The Spec decides in `fit`. This file weighs the results and writes the
//! line that takes the place of one.
use super::{
    Result,
    live::*,
    protocol::{Action, Exchange, Observation, ToolRound, answer, held, structure},
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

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

/// The file that a call changes.
fn change(action: &Action) -> Option<&str> {
    match action {
        Action::EditFile { path, .. }
        | Action::WriteFile { path, .. }
        | Action::DeleteFile { path } => Some(path),
        _ => None,
    }
}

/// The parts of a path. It can start with `.`.
fn parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| *part != ".").collect()
}

/// Every folder above a file that a call creates or deletes.
fn above(action: &Action) -> Vec<Vec<&str>> {
    let (Action::WriteFile { path, .. } | Action::DeleteFile { path }) = action else {
        return Vec::new();
    };
    let parts = parts(path);
    (0..parts.len()).map(|n| parts[..n].to_vec()).collect()
}

/// The bytes that a value adds to a JSON array.
pub fn cost(value: &impl Serialize) -> Result<usize> {
    serde_json::to_vec(value)
        .map(|bytes| bytes.len() + 1)
        .map_err(|_| "cannot-encode".into())
}

/// The bytes of a value that a message holds as text. A wire sends each
/// result and the arguments of a call in this way.
pub fn packed(value: &impl Serialize) -> Result<usize> {
    cost(&serde_json::to_string(value).map_err(|_| "cannot-encode")?)
}

/// What a wire writes at most around a call with its result, around a round,
/// and around an earlier exchange.
const CALL: usize = 101;
const ROUND: usize = 63;
pub const EXCHANGE: usize = 40;

/// The bytes of a round without its results, on the wire that takes the most.
/// Only the gateway knows the wire of a route.
pub fn calls(round: &ToolRound) -> Result<usize> {
    round.entries().iter().try_fold(ROUND, |size, entry| {
        Ok(size + CALL + 2 * cost(&entry.call.id)? + packed(&entry.call.action)?)
    })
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
        // From the newest result to the oldest, so that one pass finds what
        // came after each.
        let (mut calls_after, mut changed_after) = (HashSet::new(), HashSet::new());
        let mut moved_after = HashSet::new();
        let mut age = 0;
        let mut rounds = Vec::with_capacity(history.len());
        for round in history.iter().rev() {
            let mut all = calls(round)?;
            let mut results = Vec::with_capacity(round.entries().len());
            for entry in round.entries().iter().rev() {
                let (action, ok) = (&entry.call.action, entry.result.ok);
                let whole = result(&entry.result)?;
                let mut line = 0;
                for shown in [Shown::Newer, Shown::Changed, Shown::Room, Shown::Large] {
                    line = line.max(result(&shown.result(entry))?);
                }
                let changed = match action {
                    Action::ListFiles { path } => moved_after.contains(&parts(path)),
                    _ => changed_after.contains(action.target()),
                };
                results.push(record(
                    "live::Piece",
                    &[
                        ("tool", action.tool().value()),
                        ("ok", ValBool(ok)),
                        ("saves", V2_Int(whole as i64 - line as i64)),
                        ("age", size(age)),
                        ("again", ValBool(calls_after.contains(action))),
                        ("changed", ValBool(changed)),
                    ],
                ));
                if ok {
                    calls_after.insert(action);
                    changed_after.extend(change(action));
                    moved_after.extend(above(action));
                }
                all += whole;
                age += 1;
            }
            results.reverse();
            rounds.push(record(
                "live::Weight",
                &[("size", size(all)), ("results", V2_ListOf(&results))],
            ));
        }
        rounds.reverse();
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
