//! A call of the model that brings no answer, and tools that break. The rules and
//! the words are in `runtime/native/failure.spec`. This file holds the clock.
use super::{
    Result,
    live::*,
    protocol::{Quote, client},
};
use serde::de::DeserializeOwned;
use std::{
    io::{self, Read},
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

/// How long a provider may send nothing, for example while its model thinks.
pub const SILENCE: Duration = Duration::from_secs(120);
/// The most that one reply takes in all.
pub const REPLY: Duration = Duration::from_secs(30 * 60);
/// How much longer than the gateway a client waits. After a cancel only the
/// bill matters, and this is all the time that it has.
const BILL: Duration = Duration::from_secs(140);
/// How long a question about the settings of the gateway may take. A busy
/// gateway can answer late.
const QUESTION: Duration = Duration::from_secs(140);
/// How soon a cancel reaches a call that waits.
const TICK: Duration = Duration::from_millis(200);

/// The tests of this library run a hundred times as fast.
pub(super) fn span(time: Duration) -> Duration {
    if cfg!(test) { time / 100 } else { time }
}

fn ask<T: DeserializeOwned>(query: &str, values: &[(&str, Val)]) -> Result<T> {
    let mut answer = client(query, values)?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// Why a turn ended, in words.
pub fn failure(reason: &str) -> Result<String> {
    ask("failure", &[("reason", text(reason))])
}

/// What a person can check after an answer with an error from the provider. None
/// for every other reason.
pub fn refusal(reason: &str, route: Option<&str>) -> Option<String> {
    let route = route.map_or_else(none, text);
    ask("refusal", &[("reason", text(reason)), ("route", route)]).ok()?
}

/// The seconds before a call goes out again after this refusal, if it does.
pub(super) fn pause(reason: &str, tries: i64) -> Result<Option<u64>> {
    ask(
        "pause",
        &[("reason", text(reason)), ("tries", V2_Int(tries))],
    )
}

/// What the tool of one call did. The rules say what each name means.
#[derive(Clone, Copy, Debug)]
pub(super) enum ToolUse {
    Gave,
    Broke,
    Idle,
}

impl ToolUse {
    fn value(&self) -> Val {
        let name = match self {
            Self::Gave => "gave",
            Self::Broke => "broke",
            Self::Idle => "idle",
        };
        member("live::ToolUse", name)
    }
}

/// How many replies in a row had only tools that broke, with these calls. An
/// error when that ends the turn.
pub(super) fn broken(before: i64, calls: &[ToolUse]) -> Result<i64> {
    let calls = V2_ListOf(&calls.iter().map(ToolUse::value).collect());
    ask("broken", &[("before", V2_Int(before)), ("calls", calls)])
}

/// Wait before a new try. False when the person cancels.
pub(super) fn wait(pause: Duration, cancel: &AtomicBool) -> bool {
    let until = Instant::now() + pause;
    loop {
        if cancel.load(Ordering::Acquire) {
            return false;
        }
        let rest = until.saturating_duration_since(Instant::now());
        if rest.is_zero() {
            return true;
        }
        thread::sleep(rest.min(span(TICK)));
    }
}

/// The new quote, or in words what is worse than in the one of this turn.
pub(super) fn renewed(agreed: &Quote, offered: Quote) -> Result<Quote> {
    let quotes = [("agreed", agreed.value()), ("offered", offered.value())];
    ask::<Option<String>>("renewed", &quotes)?.map_or(Ok(offered), Err)
}

/// The connection of one call. The gateway ends each model call within its own
/// limits, so only a gateway that broke lets this time run out.
pub(super) struct Patient<'a> {
    pub connection: UnixStream,
    cancel: &'a AtomicBool,
    cancelled: bool,
    until: Instant,
    /// How long the answer may still take after a cancel.
    bill: Duration,
}

impl<'a> Patient<'a> {
    pub fn new(connection: UnixStream, cancel: &'a AtomicBool) -> Result<Self> {
        Self::within(connection, cancel, span(REPLY + BILL), span(BILL))
    }

    /// A question that costs nothing, so a cancel ends it at once.
    pub fn question(connection: UnixStream, cancel: &'a AtomicBool) -> Result<Self> {
        Self::within(connection, cancel, QUESTION, Duration::ZERO)
    }

    fn within(
        connection: UnixStream,
        cancel: &'a AtomicBool,
        limit: Duration,
        bill: Duration,
    ) -> Result<Self> {
        connection
            .set_read_timeout(Some(span(TICK)))
            .map_err(|_| "gateway-timeout")?;
        Ok(Self {
            connection,
            cancel,
            cancelled: false,
            until: Instant::now() + limit,
            bill,
        })
    }
}

impl Read for Patient<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        loop {
            let now = Instant::now();
            if !self.cancelled && self.cancel.load(Ordering::Acquire) {
                self.cancelled = true;
                // A gateway that has not sent the call yet refuses it then.
                let _ = self.connection.shutdown(Shutdown::Write);
                self.until = self.until.min(now + self.bill);
            }
            if now >= self.until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            match self.connection.read(bytes) {
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock) => {}
                read => return read,
            }
        }
    }
}
