//! Decode SSE inside the private gateway. Only validated answer text
//! reaches the display. Usage and function calls wait for a complete turn.
use super::{Route, Upstream, wire};
use agents_runtime::native::{Result, protocol::*};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
};
use zeroize::{Zeroize, Zeroizing};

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
        let mut end = self.pending.len();
        if let Some(key) = &upstream.secret {
            if self.pending.contains(key.as_str()) {
                self.pending.zeroize();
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
        if self.invalid_tools {
            return Ok(());
        }
        if !text.is_empty() {
            if !self.calls.is_empty() {
                self.invalid_tools = true;
                return Ok(());
            }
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

pub(super) fn chat(
    route: &Route,
    upstream: &Upstream,
    reader: impl Read,
    parallel: bool,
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
    let content = match (complete, finish.as_deref()) {
        (true, Some("stop")) if answer.calls.is_empty() && !answer.text.trim().is_empty() => {
            let _ = answer.preview.finish(send);
            Content::Answer(std::mem::take(&mut *answer.text))
        }
        (true, Some("tool_calls"))
            if answer.calls.keys().copied().eq(0..answer.calls.len())
                && !upstream.secret.as_ref().is_some_and(|s| {
                    answer.calls.values().any(|(id, name, args)| {
                        id.contains(s.as_str())
                            || name.contains(s.as_str())
                            || args.contains(s.as_str())
                    })
                }) =>
        {
            let content = wire::functions(
                answer.calls.into_values().collect(),
                parallel,
                !answer.text.is_empty(),
            )
            .filter(|content| {
                !upstream.secret.as_ref().is_some_and(|s| {
                    serde_json::to_string(content)
                        .unwrap_or_default()
                        .contains(s.as_str())
                })
            })
            .unwrap_or(Content::Invalid);
            if !matches!(content, Content::Invalid) {
                let _ = answer.preview.finish(send);
            }
            content
        }
        _ => Content::Invalid,
    };
    Response::Billed { bill, content }
}

pub(super) fn responses(
    route: &Route,
    upstream: &Upstream,
    reader: impl Read,
    parallel: bool,
    mut send: impl FnMut(String) -> Result<()>,
) -> Response {
    // A Responses turn settles one output item: a message or one call.
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum Item {
        Message {
            role: String,
            #[serde(default)]
            content: Vec<ContentPart>,
        },
        FunctionCall {
            call_id: String,
            name: String,
            #[serde(default)]
            arguments: String,
        },
        #[serde(other)]
        Other,
    }
    #[derive(Deserialize)]
    struct ContentPart {
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        text: Option<String>,
    }
    #[derive(Deserialize)]
    struct Event {
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        output_index: Option<usize>,
        #[serde(default)]
        item: Option<Item>,
        #[serde(default)]
        delta: Option<String>,
        #[serde(default)]
        response: Option<Body>,
    }
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        status: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        provider: Option<String>,
        #[serde(default)]
        usage: Option<wire::Usage>,
        #[serde(default)]
        output: Option<Vec<Item>>,
    }

    let mut id = None;
    let mut text_index = None;
    let mut call = None::<(usize, String, String, String)>;
    let mut text = Zeroizing::new(String::new());
    let mut preview = Preview::default();
    let mut invalid = false;
    let mut done = false;
    let mut bill = None;
    let outcome = events(reader, |data| {
        if done {
            return Err("extra-event".into());
        }
        let event: Event = serde_json::from_str(data).map_err(|_| "invalid-event")?;
        match event.kind.as_str() {
            "response.created" => {
                let body = event.response.as_ref().ok_or("invalid-event")?;
                if body.id.as_deref().is_none_or(str::is_empty)
                    || !wire::matches_route(
                        route,
                        upstream,
                        body.model.as_deref(),
                        body.provider.as_deref(),
                    )
                {
                    return Err("wrong-stream".into());
                }
                id = body.id.clone();
            }
            "response.output_item.added" => {
                let index = event.output_index.ok_or("invalid-event")?;
                match event.item.ok_or("invalid-event")? {
                    Item::Message { role, .. } => {
                        if role != "assistant" || text_index.is_some() || call.is_some() {
                            return Err("invalid-item".into());
                        }
                        text_index = Some(index);
                    }
                    Item::FunctionCall {
                        call_id,
                        name,
                        arguments,
                    } => {
                        if call.is_some() || text_index.is_some() || !arguments.is_empty() {
                            return Err("invalid-item".into());
                        }
                        call = Some((index, call_id, name, String::new()));
                    }
                    Item::Other => invalid = true,
                }
            }
            "response.output_text.delta" => {
                let index = event.output_index.ok_or("invalid-event")?;
                let delta = event.delta.ok_or("invalid-event")?;
                if text_index != Some(index) {
                    return Err("wrong-item".into());
                }
                text.push_str(&delta);
                preview.push(&delta, upstream, &mut send)?;
            }
            "response.function_call_arguments.delta" => {
                let index = event.output_index.ok_or("invalid-event")?;
                let delta = event.delta.ok_or("invalid-event")?;
                match call.as_mut() {
                    Some((i, _, _, args)) if *i == index => args.push_str(&delta),
                    _ => return Err("wrong-item".into()),
                }
            }
            "response.output_item.done" => {
                let index = event.output_index.ok_or("invalid-event")?;
                match event.item.ok_or("invalid-event")? {
                    Item::Message { role, .. } => {
                        if text_index != Some(index) || role != "assistant" {
                            return Err("wrong-item".into());
                        }
                    }
                    Item::FunctionCall {
                        call_id,
                        name,
                        arguments,
                    } => match call.as_mut() {
                        Some((i, id, n, args)) if *i == index && *id == call_id && *n == name => {
                            if *args != arguments {
                                invalid = true;
                            }
                            *args = arguments;
                        }
                        _ => return Err("wrong-item".into()),
                    },
                    Item::Other => invalid = true,
                }
            }
            "response.completed" => {
                let body = event.response.as_ref().ok_or("invalid-event")?;
                if body.status.as_deref() != Some("completed")
                    || body.id.as_deref() != id.as_deref()
                    || !wire::matches_route(
                        route,
                        upstream,
                        body.model.as_deref(),
                        body.provider.as_deref(),
                    )
                {
                    return Err("wrong-stream".into());
                }
                let usage = body.usage.as_ref().ok_or("missing-usage")?;
                let meaningful = body
                    .output
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter(|item| !matches!(item, Item::Other))
                    .collect::<Vec<_>>();
                match meaningful.as_slice() {
                    [Item::Message { role, content }] => {
                        if role != "assistant" || text_index.is_none() {
                            return Err("wrong-stream".into());
                        }
                        let mut final_text = String::new();
                        for part in content {
                            if part.kind != "output_text" {
                                invalid = true;
                                continue;
                            }
                            final_text.push_str(part.text.as_deref().unwrap_or_default());
                        }
                        if final_text.as_str() != text.as_str() {
                            invalid = true;
                        }
                    }
                    [Item::FunctionCall {
                        call_id,
                        name,
                        arguments,
                    }] => {
                        let Some((_, id, n, args)) = call.as_ref() else {
                            return Err("wrong-stream".into());
                        };
                        if id != call_id || n != name || args != arguments {
                            invalid = true;
                        }
                    }
                    _ => invalid = true,
                }
                bill = Some(wire::bill(usage, route, upstream).ok_or("invalid-usage")?);
                done = true;
            }
            _ => return Err("unsupported-event".into()),
        }
        Ok(())
    });
    let Some(bill) = bill else {
        return Response::Uncertain(outcome.err().unwrap_or_else(|| "missing-usage".into()));
    };
    let complete = done && outcome.is_ok() && !invalid;
    let content = if !complete {
        Content::Invalid
    } else if let Some((_, call_id, name, args)) = call {
        if text_index.is_some()
            || !text.trim().is_empty()
            || upstream.secret.as_ref().is_some_and(|s| {
                call_id.contains(s.as_str())
                    || name.contains(s.as_str())
                    || args.contains(s.as_str())
            })
        {
            Content::Invalid
        } else {
            let content = wire::functions(vec![(call_id, name, args)], parallel, false)
                .filter(|content| {
                    !upstream.secret.as_ref().is_some_and(|s| {
                        serde_json::to_string(content)
                            .unwrap_or_default()
                            .contains(s.as_str())
                    })
                })
                .unwrap_or(Content::Invalid);
            if !matches!(content, Content::Invalid) {
                let _ = preview.finish(send);
            }
            content
        }
    } else if text_index.is_some() && !text.trim().is_empty() {
        let _ = preview.finish(send);
        Content::Answer(std::mem::take(&mut *text))
    } else {
        Content::Invalid
    };
    Response::Billed { bill, content }
}

pub(super) fn messages(
    route: &Route,
    upstream: &Upstream,
    reader: impl Read,
    parallel: bool,
    mut send: impl FnMut(String) -> Result<()>,
) -> Response {
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum Event {
        MessageStart {
            #[serde(default)]
            message: Option<MessageBody>,
        },
        ContentBlockStart {
            index: Option<usize>,
            #[serde(default)]
            content_block: Option<ContentBlock>,
        },
        ContentBlockDelta {
            index: Option<usize>,
            #[serde(default)]
            delta: Option<BlockDelta>,
        },
        ContentBlockStop {
            index: Option<usize>,
        },
        MessageDelta {
            #[serde(default)]
            delta: Option<DeltaBody>,
            #[serde(default)]
            usage: Option<serde_json::Value>,
        },
        MessageStop,
        Ping,
        #[serde(other)]
        Other,
    }
    #[derive(Deserialize)]
    struct MessageBody {
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        role: Option<String>,
        #[serde(default)]
        provider: Option<String>,
        #[serde(default)]
        usage: Option<serde_json::Value>,
    }
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum ContentBlock {
        Text {},
        ToolUse {
            #[serde(default)]
            id: Option<String>,
            #[serde(default)]
            name: Option<String>,
        },
        #[serde(other)]
        Other,
    }
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum BlockDelta {
        TextDelta {
            #[serde(default)]
            text: Option<String>,
        },
        InputJsonDelta {
            #[serde(default)]
            partial_json: Option<String>,
        },
        #[serde(other)]
        Other,
    }
    #[derive(Deserialize)]
    struct DeltaBody {
        #[serde(default)]
        stop_reason: Option<String>,
    }

    let mut id = None::<String>;
    let mut usage = None::<serde_json::Value>;
    let mut blocks = BTreeMap::<usize, ()>::new();
    let mut call = None::<(usize, String, String, String)>;
    let mut text = Zeroizing::new(String::new());
    let mut preview = Preview::default();
    let mut stop = None::<String>;
    let mut invalid = false;
    let mut final_usage = false;
    let mut done = false;
    let outcome = events(reader, |data| {
        if done {
            return Err("extra-event".into());
        }
        let event: Event = serde_json::from_str(data).map_err(|_| "invalid-event")?;
        match event {
            Event::MessageStart { message } => {
                let message = message.ok_or("invalid-event")?;
                if message.role.as_deref() != Some("assistant")
                    || message.id.as_deref().is_none_or(str::is_empty)
                    || !message.usage.as_ref().is_some_and(serde_json::Value::is_object)
                    || !wire::matches_route(
                        route,
                        upstream,
                        message.model.as_deref(),
                        message.provider.as_deref(),
                    )
                {
                    return Err("wrong-stream".into());
                }
                id = message.id.clone();
                usage = message.usage;
            }
            Event::ContentBlockStart {
                index,
                content_block,
            } => {
                let index = index.ok_or("invalid-event")?;
                if blocks.insert(index, ()).is_some() {
                    return Err("duplicate-block".into());
                }
                match content_block.ok_or("invalid-event")? {
                    ContentBlock::Text { .. } => {}
                    ContentBlock::ToolUse { id, name, .. } => {
                        let id = id.filter(|s| !s.is_empty()).ok_or("invalid-event")?;
                        let name = name.filter(|s| !s.is_empty()).ok_or("invalid-event")?;
                        if call.is_some() {
                            invalid = true;
                        } else {
                            call = Some((index, id, name, String::new()));
                        }
                    }
                    ContentBlock::Other => invalid = true,
                }
            }
            Event::ContentBlockDelta { index, delta } => {
                let index = index.ok_or("invalid-event")?;
                if !blocks.contains_key(&index) {
                    return Err("wrong-block".into());
                }
                match delta.ok_or("invalid-event")? {
                    BlockDelta::TextDelta { text: Some(delta) } => {
                        if call.as_ref().is_some_and(|(i, _, _, _)| *i == index) {
                            return Err("wrong-block".into());
                        }
                        text.push_str(&delta);
                        preview.push(&delta, upstream, &mut send)?;
                    }
                    BlockDelta::InputJsonDelta {
                        partial_json: Some(delta),
                    } => match call.as_mut() {
                        Some((i, _, _, args)) if *i == index => args.push_str(&delta),
                        _ => return Err("wrong-block".into()),
                    },
                    _ => invalid = true,
                }
            }
            Event::ContentBlockStop { index } => {
                let index = index.ok_or("invalid-event")?;
                if blocks.remove(&index).is_none() {
                    return Err("wrong-block".into());
                }
            }
            Event::MessageDelta { delta, usage: extra } => {
                if final_usage || done {
                    return Err("duplicate-delta".into());
                }
                let delta = delta.ok_or("invalid-event")?;
                let reason = delta.stop_reason.ok_or("invalid-event")?;
                if !matches!(reason.as_str(), "end_turn" | "tool_use") {
                    return Err("invalid-event".into());
                }
                let extra = extra
                    .as_ref()
                    .and_then(serde_json::Value::as_object)
                    .ok_or("invalid-event")?;
                let base = usage
                    .as_mut()
                    .and_then(serde_json::Value::as_object_mut)
                    .ok_or("missing-usage")?;
                for (key, value) in extra {
                    if !value.is_null() {
                        base.insert(key.clone(), value.clone());
                    }
                }
                final_usage = extra.get("output_tokens").is_some_and(|v| !v.is_null());
                stop = Some(reason);
            }
            Event::MessageStop => {
                if !final_usage || stop.is_none() {
                    return Err("incomplete-stream".into());
                }
                done = true;
            }
            Event::Ping => {}
            Event::Other => return Err("unsupported-event".into()),
        }
        Ok(())
    });
    let bill = usage
        .as_ref()
        .and_then(|u| serde_json::from_value::<wire::Usage>(u.clone()).ok())
        .and_then(|u| wire::bill(&u, route, upstream));
    let Some(bill) = bill else {
        return Response::Uncertain(outcome.err().unwrap_or_else(|| "missing-usage".into()));
    };
    let complete = done && outcome.is_ok() && !invalid && blocks.is_empty();
    let content = match (complete, stop.as_deref()) {
        (true, Some("end_turn")) if call.is_none() && !text.trim().is_empty() => {
            let _ = preview.finish(send);
            Content::Answer(std::mem::take(&mut *text))
        }
        (true, Some("tool_use")) => match call {
            Some((_, call_id, name, args))
                if text.trim().is_empty()
                    && !upstream.secret.as_ref().is_some_and(|s| {
                        call_id.contains(s.as_str())
                            || name.contains(s.as_str())
                            || args.contains(s.as_str())
                    }) =>
            {
                let content = wire::functions(vec![(call_id, name, args)], parallel, false)
                    .filter(|content| {
                        !upstream.secret.as_ref().is_some_and(|s| {
                            serde_json::to_string(content)
                                .unwrap_or_default()
                                .contains(s.as_str())
                        })
                    })
                    .unwrap_or(Content::Invalid);
                if !matches!(content, Content::Invalid) {
                    let _ = preview.finish(send);
                }
                content
            }
            _ => Content::Invalid,
        },
        _ => Content::Invalid,
    };
    Response::Billed { bill, content }
}
