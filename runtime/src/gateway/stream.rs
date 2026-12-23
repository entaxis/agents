//! Decode SSE inside the private gateway. Only validated answer text
//! reaches the display. Usage and function calls wait for a complete turn.
use super::{Route, Upstream, wire};
use agents_runtime::native::{Result, protocol::*};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Read};

pub(super) fn events(reader: impl Read, mut receive: impl FnMut(&str) -> Result<()>) -> Result<()> {
    let mut data = String::new();
    for line in BufReader::new(reader).lines() {
        let line = line.map_err(|_| "interrupted-stream")?;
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
    index: u32,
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

/// Never display a suffix that could be the start of the private key,
/// including when the next event completes the key.
#[derive(Default)]
pub(super) struct Preview {
    pending: String,
}

impl Preview {
    pub(super) fn push(
        &mut self,
        text: &str,
        upstream: &Upstream,
        mut send: impl FnMut(String) -> Result<()>,
    ) -> Result<()> {
        self.pending.push_str(text);
        let mut end = self.pending.len();
        if let Some(key) = &upstream.secret {
            if self.pending.contains(key.as_str()) {
                return Err("private-provider-reply".into());
            }
            end -= (1..=key.len().min(end))
                .rev()
                .find(|&n| self.pending.ends_with(&key[..n]))
                .unwrap_or(0);
        }
        if end > 0 {
            send(self.pending.drain(..end).collect())?;
        }
        Ok(())
    }

    pub(super) fn finish(self, mut send: impl FnMut(String) -> Result<()>) -> Result<()> {
        if !self.pending.is_empty() {
            send(self.pending)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Answer {
    text: String,
    preview: Preview,
    call: Option<(String, String, String)>,
}

impl Answer {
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
        if !text.is_empty() {
            if !calls.is_empty() || self.call.is_some() {
                return Err("mixed-stream".into());
            }
            self.text.push_str(&text);
            self.preview.push(&text, upstream, send)?;
        }
        if calls.is_empty() {
            return Ok(());
        }
        let [call]: [ToolDelta; 1] = calls.try_into().map_err(|_| "too-many-tools")?;
        if call.index != 0 || !self.text.is_empty() {
            return Err("invalid-tool".into());
        }
        match (
            &mut self.call,
            call.id,
            call.kind,
            call.function.name,
            call.function.arguments,
        ) {
            (None, Some(id), Some(kind), Some(name), args) if kind == "function" => {
                self.call = Some((id, name, args.unwrap_or_default()));
            }
            (Some((_, _, args)), None, None, None, Some(fragment)) => args.push_str(&fragment),
            _ => return Err("invalid-tool-fragment".into()),
        }
        Ok(())
    }
}

pub(super) fn chat(
    route: &Route,
    upstream: &Upstream,
    reader: impl Read,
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
    let content = match (done && outcome.is_ok(), finish.as_deref(), answer.call) {
        (true, Some("stop"), None) if !answer.text.trim().is_empty() => {
            let _ = answer.preview.finish(send);
            Content::Answer(answer.text)
        }
        (true, Some("tool_calls"), Some((id, name, args)))
            if !upstream
                .secret
                .as_ref()
                .is_some_and(|s| id.contains(s.as_str()) || args.contains(s.as_str())) =>
        {
            wire::function(id, name, &args)
                .filter(|content| {
                    !upstream.secret.as_ref().is_some_and(|s| {
                        serde_json::to_string(content)
                            .unwrap_or_default()
                            .contains(s.as_str())
                    })
                })
                .unwrap_or(Content::Invalid)
        }
        _ => Content::Invalid,
    };
    Response::Billed { bill, content }
}
