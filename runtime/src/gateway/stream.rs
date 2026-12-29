//! Decode SSE inside the private gateway. Only validated answer text
//! reaches the display. Usage and function calls wait for a complete turn.
use super::{Route, Upstream, wire};
use agents_runtime::native::{Result, protocol::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
};
use zeroize::{Zeroize, Zeroizing};

/// The text, the thoughts and the arguments of one reply. Much more than a
/// route can bill.
const MOST: usize = 1024 * 1024;

/// Which limit of the gateway ended the reply.
pub(super) fn late(error: &ureq::Error) -> Option<&'static str> {
    match error {
        ureq::Error::Timeout(ureq::Timeout::PerRead) => Some("silent-stream"),
        ureq::Error::Timeout(ureq::Timeout::Global) => Some("long-stream"),
        ureq::Error::BodyExceedsLimit(_) => Some("oversized-stream"),
        _ => None,
    }
}

pub(super) fn events(reader: impl Read, mut receive: impl FnMut(&str) -> Result<()>) -> Result<()> {
    let mut data = String::new();
    for line in BufReader::new(reader).lines() {
        let line = line.map_err(|e| late(&e.into()).unwrap_or("interrupted-stream"))?;
        if line.is_empty() {
            if !data.is_empty() {
                receive(data.trim_end_matches('\n'))?;
                data.clear();
            }
        } else if let Some(fragment) = line.strip_prefix("data:") {
            data.push_str(fragment.strip_prefix(' ').unwrap_or(fragment));
            data.push('\n');
        }
    }
    if !data.is_empty() {
        return Err("incomplete-stream".into());
    }
    Ok(())
}

#[derive(Deserialize)]
struct Chunk {
    id: String,
    model: String,
    provider: Option<String>,
    choices: Vec<Choice>,
    usage: Option<wire::Usage>,
}

#[derive(Deserialize)]
struct Choice {
    index: u32,
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Delta {
    role: Option<String>,
    refusal: Option<String>,
    content: Option<String>,
    tool_calls: Option<Vec<ToolDelta>>,
    // Any value may stand in these three. They cannot make the stream invalid.
    #[serde(default)]
    reasoning: Value,
    #[serde(default)]
    reasoning_content: Value,
    #[serde(default)]
    reasoning_details: Value,
}

impl Delta {
    fn empty_assistant(&self) -> bool {
        matches!(self.role.as_deref(), None | Some("assistant"))
            && self.refusal.is_none()
            && self.content.as_deref().is_none_or(str::is_empty)
            && self.tool_calls.as_ref().is_none_or(Vec::is_empty)
    }
}

#[derive(Deserialize)]
struct ToolDelta {
    index: usize,
    id: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    function: FunctionDelta,
}

#[derive(Deserialize)]
struct FunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

/// The length of the text without an end that could be the start of the private
/// key.
pub(super) fn clear(text: &str, upstream: &Upstream) -> usize {
    let held = upstream.spellings().filter_map(|key| {
        (1..=key.len().min(text.len()))
            .rev()
            .find(|&n| text.ends_with(&key[..n]))
    });
    text.len() - held.max().unwrap_or(0)
}

/// Never display a suffix that could be the start of the private key,
/// including when the next event completes the key.
#[derive(Default)]
pub(super) struct Preview {
    pending: Zeroizing<String>,
}

impl Preview {
    pub(super) fn push(
        &mut self,
        text: &str,
        upstream: &Upstream,
        mut send: impl FnMut(String) -> Result<()>,
    ) -> Result<()> {
        self.pending.push_str(text);
        if upstream.private_in(&self.pending) {
            self.pending.zeroize();
            return Err("private-provider-reply".into());
        }
        let end = clear(&self.pending, upstream);
        if end > 0 {
            send(self.pending.drain(..end).collect())?;
        }
        Ok(())
    }

    pub(super) fn finish(mut self, mut send: impl FnMut(String) -> Result<()>) -> Result<()> {
        let remaining = std::mem::take(&mut *self.pending);
        if !remaining.is_empty() {
            send(remaining)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Answer {
    text: Zeroizing<String>,
    preview: Preview,
    calls: BTreeMap<usize, (String, String, String)>,
    invalid_tools: bool,
    /// `reasoning` and `reasoning_content`.
    thoughts: [String; 2],
    details: Vec<Value>,
    size: usize,
}

/// A provider cuts one thought into pieces of the same type and index. The
/// signature can come last, and an encrypted thought comes whole.
fn join(details: &mut Vec<Value>, item: Value) {
    let cut = matches!(
        item["type"].as_str(),
        Some("reasoning.text" | "reasoning.summary")
    );
    let whole = details
        .last_mut()
        .filter(|last| cut && last["type"] == item["type"] && last["index"] == item["index"]);
    let (Some(Value::Object(whole)), Value::Object(piece)) = (whole, &item) else {
        details.push(item);
        return;
    };
    for (name, value) in piece {
        match (whole.entry(name).or_insert(Value::Null), value) {
            (Value::String(text), Value::String(more)) if name == "text" || name == "summary" => {
                text.push_str(more)
            }
            (field, value) if field.is_null() => *field = value.clone(),
            _ => {}
        }
    }
}

impl Answer {
    fn fragments(&mut self, calls: Vec<ToolDelta>) -> Option<()> {
        let mut seen = [false; wire::MAX_CALLS];
        for call in calls {
            let index = call.index;
            if index >= seen.len() || seen[index] {
                return None;
            }
            seen[index] = true;
            match (
                self.calls.get_mut(&index),
                call.id,
                call.kind.as_deref(),
                call.function.name,
                call.function.arguments,
            ) {
                (None, Some(id), Some("function"), Some(name), args) => {
                    self.calls
                        .insert(index, (id, name, args.unwrap_or_default()));
                }
                (Some((_, _, args)), None, None | Some("function"), None, Some(fragment)) => {
                    args.push_str(&fragment)
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn append(
        &mut self,
        delta: Delta,
        upstream: &Upstream,
        send: &mut impl FnMut(String) -> Result<()>,
    ) -> Result<()> {
        if delta.refusal.is_some() || delta.role.is_some_and(|s| s != "assistant") {
            return Err("invalid-assistant".into());
        }
        let text = delta.content.unwrap_or_default();
        let calls = delta.tool_calls.unwrap_or_default();
        let args = |call: &ToolDelta| call.function.arguments.as_ref().map_or(0, String::len);
        let parts = [delta.reasoning, delta.reasoning_content];
        let thoughts = |part: &Value| part.as_str().map_or(0, str::len);
        self.size += text.len() + calls.iter().map(args).sum::<usize>();
        self.size += parts.iter().map(thoughts).sum::<usize>();
        if delta.reasoning_details.is_array() {
            self.size += delta.reasoning_details.to_string().len();
        }
        if self.size > MOST {
            return Err("oversized-stream".into());
        }
        if self.invalid_tools {
            return Ok(());
        }
        for (whole, part) in self.thoughts.iter_mut().zip(&parts) {
            whole.push_str(part.as_str().unwrap_or_default());
        }
        if let Value::Array(items) = delta.reasoning_details {
            items
                .into_iter()
                .for_each(|item| join(&mut self.details, item));
        }
        if !text.is_empty() {
            self.text.push_str(&text);
            self.preview.push(&text, upstream, send)?;
        }
        if !calls.is_empty() {
            // A malformed list still consumes one billable turn. Drain
            // through usage without forwarding text or partial actions.
            self.invalid_tools = self.fragments(calls).is_none();
        }
        Ok(())
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn chat(
    route: &Route,
    upstream: &Upstream,
    reader: impl Read,
    parallel: bool,
    send: impl FnMut(String) -> Result<()>,
) -> Response {
    chat_with_extras(route, upstream, reader, parallel, &[], send)
}

pub(super) fn chat_with_extras(
    route: &Route,
    upstream: &Upstream,
    reader: impl Read,
    parallel: bool,
    extras: &[ExtraTool],
    mut send: impl FnMut(String) -> Result<()>,
) -> Response {
    let mut answer = Answer::default();
    let mut id = None;
    let mut finish = None;
    let mut done = false;
    let mut bill = None;
    let outcome = events(reader, |data| {
        if done {
            return Err("extra-event".into());
        }
        if data == "[DONE]" {
            done = true;
            return Ok(());
        }
        let chunk: Chunk = serde_json::from_str(data).map_err(|_| "invalid-event")?;
        if chunk.id.is_empty()
            || id.as_ref().is_some_and(|i| i != &chunk.id)
            || !wire::matches_route(
                route,
                upstream,
                Some(&chunk.model),
                chunk.provider.as_deref(),
            )
        {
            return Err("wrong-stream".into());
        }
        id = Some(chunk.id);
        if !chunk.choices.is_empty() {
            let [choice]: [Choice; 1] = chunk.choices.try_into().map_err(|_| "multiple-choices")?;
            if choice.index != 0 {
                return Err("wrong-choice".into());
            }
            if finish.is_none() {
                answer.append(choice.delta, upstream, &mut send)?;
                finish = choice.finish_reason;
            } else if chunk.usage.is_none()
                || choice.finish_reason != finish
                || !choice.delta.empty_assistant()
            {
                // OpenRouter echoes the finish on the usage chunk. Only an
                // empty, matching echo may reach the single settlement below.
                return Err("duplicate-finish".into());
            }
        }
        if let Some(usage) = chunk.usage {
            if bill.is_some() || finish.is_none() {
                return Err("unexpected-usage".into());
            }
            bill = Some(wire::bill(&usage, route, upstream).ok_or("invalid-usage")?);
        }
        Ok(())
    });
    let Some(bill) = bill else {
        return Response::Uncertain(outcome.err().unwrap_or_else(|| "missing-usage".into()));
    };
    let complete = done && outcome.is_ok() && !answer.invalid_tools;
    let [reasoning, alias] = &answer.thoughts;
    let said = wire::words(json!({"content":*answer.text,"reasoning":reasoning,
        "reasoning_content":alias,"reasoning_details":answer.details}));
    let content = match (complete, finish.as_deref()) {
        (true, Some("stop")) if answer.calls.is_empty() && !answer.text.trim().is_empty() => {
            let _ = answer.preview.finish(send);
            Content::Answer(std::mem::take(&mut *answer.text))
        }
        (true, Some("length")) if answer.calls.is_empty() => {
            wire::cut(std::mem::take(&mut *answer.text), upstream)
        }
        (true, Some("tool_calls"))
            if answer.calls.keys().copied().eq(0..answer.calls.len())
                && !answer.calls.values().any(|(id, name, args)| {
                    [id, name, args].iter().any(|s| upstream.private_in(s))
                })
                && !said
                    .as_ref()
                    .is_some_and(|said| wire::leaks(upstream, said)) =>
        {
            let content =
                wire::functions_with_extras(answer.calls.into_values().collect(), parallel, extras)
                    .filter(|content| {
                        !upstream.private_in(&serde_json::to_string(content).unwrap_or_default())
                    })
                    .unwrap_or(Content::Invalid);
            if !matches!(content, Content::Invalid | Content::Unfit(_)) {
                let _ = answer.preview.finish(send);
            }
            content
        }
        _ => Content::Invalid,
    };
    let thoughts = wire::thoughts(route, upstream, &content, || said);
    Response::Billed {
        bill,
        content,
        thoughts,
    }
}
