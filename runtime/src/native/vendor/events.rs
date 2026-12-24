//! Decode just the event fields that the terminal consumes. All completion
//! signals belong to the thread and turn (or session) opened by this process.
use super::{ChildStdin, Deserialize, Progress, Result, Run, Vendor, Write};
use crate::native::protocol::Tool;
use serde_json::json;

pub(super) enum Session {
    Codex(Box<Codex>),
    Claude(Claude),
}

fn send(input: &mut impl Write, data: &serde_json::Value) -> Result<()> {
    writeln!(input, "{data}")
        .and_then(|_| input.flush())
        .map_err(|_| "vendor-input".into())
}

impl Session {
    pub(super) fn start(
        vendor: Vendor,
        mut input: ChildStdin,
        options: &Run,
        prompt: String,
    ) -> Result<Self> {
        match vendor {
            Vendor::Codex => {
                send(
                    &mut input,
                    &json!({"id":1,"method":"initialize","params":{
                        "clientInfo":{"name":"entaxis","title":"Entaxis","version":env!("CARGO_PKG_VERSION")}
                    }}),
                )?;
                Ok(Self::Codex(Box::new(Codex {
                    input,
                    state: CodexState::default(),
                    prompt,
                    model: options.model.clone(),
                    instructions: options.instructions.clone(),
                })))
            }
            Vendor::Claude => {
                input
                    .write_all(prompt.as_bytes())
                    .map_err(|_| "vendor-input")?;
                drop(input);
                Ok(Self::Claude(Claude::default()))
            }
        }
    }

    pub(super) fn interrupt(&mut self) {
        if let Self::Codex(session) = self
            && let (Some(thread), Some(turn)) = (&session.state.thread, &session.state.turn)
        {
            let _ = send(
                &mut session.input,
                &json!({"id":4,"method":"turn/interrupt","params":{"threadId":thread,"turnId":turn}}),
            );
        }
    }

    pub(super) fn consume(
        &mut self,
        line: &[u8],
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Option<String>> {
        match self {
            Self::Codex(c) => c.consume(
                serde_json::from_slice(line).map_err(|_| "codex-event")?,
                emit,
            ),
            Self::Claude(c) => c.consume(
                serde_json::from_slice(line).map_err(|_| "claude-event")?,
                emit,
            ),
        }
    }
}

#[derive(Deserialize)]
struct Identity {
    id: String,
}

#[derive(Deserialize)]
struct Turn {
    id: String,
    status: Option<String>,
}

#[derive(Deserialize)]
struct Response {
    thread: Option<Identity>,
    turn: Option<Identity>,
}

#[derive(Deserialize)]
struct Item {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
    #[serde(rename = "commandActions", default)]
    actions: Vec<Action>,
}

#[derive(Deserialize)]
struct Action {
    #[serde(rename = "type")]
    kind: String,
    path: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    thread_id: Option<String>,
    turn_id: Option<String>,
    turn: Option<Turn>,
    item: Option<Item>,
    delta: Option<String>,
}

#[derive(Deserialize)]
struct Frame {
    id: Option<u64>,
    method: Option<String>,
    params: Option<Box<serde_json::value::RawValue>>,
    result: Option<Response>,
    error: Option<Box<serde_json::value::RawValue>>,
}

#[derive(Default)]
struct CodexState {
    initialized: bool,
    thread: Option<String>,
    turn: Option<String>,
    answer: Option<String>,
}

impl CodexState {
    fn notify(
        &mut self,
        method: &str,
        event: Event,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Option<String>> {
        let turn = event
            .turn
            .as_ref()
            .map(|t| &t.id)
            .or(event.turn_id.as_ref());
        if self.thread.is_none()
            || self.thread != event.thread_id
            || self.turn.is_none()
            || self.turn.as_ref() != turn
        {
            return Err("foreign-codex-turn".into());
        }
        match method {
            "item/agentMessage/delta" => {
                emit(Progress::Delta(event.delta.ok_or("invalid-delta")?))?
            }
            "item/completed" => {
                let item = event.item.ok_or("invalid-item")?;
                if item.kind == "agentMessage" {
                    self.answer = Some(item.text.ok_or("invalid-answer")?);
                }
            }
            "item/started" => {
                let item = event.item.ok_or("invalid-item")?;
                for action in item.actions {
                    let tool = match action.kind.as_str() {
                        "read" => Tool::ReadFile,
                        "listFiles" => Tool::ListFiles,
                        "search" => Tool::Search,
                        _ => continue,
                    };
                    emit(Progress::Tool {
                        tool,
                        target: action.path.or(action.name).unwrap_or_default(),
                        to: None,
                    })?;
                }
            }
            "turn/completed" => {
                self.turn = None;
                return match event.turn.and_then(|t| t.status).as_deref() {
                    Some("completed") => Ok(Some(self.answer.take().ok_or("missing-answer")?)),
                    Some("interrupted") => Err("cancelled".into()),
                    _ => Err("codex-failed".into()),
                };
            }
            _ => {}
        }
        Ok(None)
    }
}

pub(super) struct Codex {
    input: ChildStdin,
    state: CodexState,
    model: String,
    instructions: String,
    prompt: String,
}

impl Codex {
    fn consume(
        &mut self,
        frame: Frame,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Option<String>> {
        if frame.error.is_some() {
            return Err("codex-refused".into());
        }
        if let Some(method) = frame.method {
            // Unexpected server requests never grant extra permissions.
            if frame.id.is_some() {
                return Err("codex-request-denied".into());
            }
            if matches!(
                method.as_str(),
                "item/agentMessage/delta" | "item/started" | "item/completed" | "turn/completed"
            ) {
                let event = serde_json::from_str(frame.params.ok_or("missing-event")?.get())
                    .map_err(|_| "invalid-event")?;
                return self.state.notify(&method, event, emit);
            }
            return Ok(None);
        }

        let result = frame.result.ok_or("missing-codex-result")?;
        match frame.id {
            Some(1) if !self.state.initialized => {
                self.state.initialized = true;
                send(&mut self.input, &json!({"method":"initialized"}))?;
                send(
                    &mut self.input,
                    &json!({"id":2,"method":"thread/start","params":{
                        "model":self.model,"modelProvider":"gateway","ephemeral":true,
                        "approvalPolicy":"never","sandbox":"read-only","developerInstructions":self.instructions
                    }}),
                )?;
            }
            Some(2) if self.state.initialized && self.state.thread.is_none() => {
                let thread = result.thread.ok_or("missing-thread")?.id;
                send(
                    &mut self.input,
                    &json!({"id":3,"method":"turn/start","params":{
                        "threadId":thread,"input":[{"type":"text","text":self.prompt}]
                    }}),
                )?;
                self.state.thread = Some(thread);
            }
            Some(3) if self.state.thread.is_some() && self.state.turn.is_none() => {
                self.state.turn = Some(result.turn.ok_or("missing-turn")?.id);
            }
            _ => return Err("unexpected-codex-reply".into()),
        }
        Ok(None)
    }
}

#[derive(Deserialize)]
struct Message {
    #[serde(rename = "type")]
    kind: String,
    session_id: Option<String>,
    subtype: Option<String>,
    is_error: Option<bool>,
    result: Option<String>,
    event: Option<Box<serde_json::value::RawValue>>,
}

#[derive(Deserialize)]
struct Stream {
    delta: Option<Part>,
    content_block: Option<Part>,
}

#[derive(Deserialize)]
struct Part {
    #[serde(rename = "type")]
    kind: Option<String>,
    text: Option<String>,
    name: Option<String>,
}

#[derive(Default)]
pub(super) struct Claude {
    session: Option<String>,
}

impl Claude {
    fn consume(
        &mut self,
        msg: Message,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Option<String>> {
        if msg.kind == "system" && msg.subtype.as_deref() == Some("init") && self.session.is_none()
        {
            self.session = Some(msg.session_id.ok_or("missing-session")?);
            return Ok(None);
        }
        if !matches!(msg.kind.as_str(), "stream_event" | "result") {
            return Ok(None);
        }
        if self.session.is_none() || self.session != msg.session_id {
            return Err("foreign-claude-session".into());
        }
        if msg.kind == "result" {
            if msg.subtype.as_deref() != Some("success") || msg.is_error != Some(false) {
                return Err("claude-failed".into());
            }
            self.session = None;
            return Ok(Some(msg.result.ok_or("missing-answer")?));
        }
        // System notifications can carry a string in the same field.
        let event: Stream = serde_json::from_str(msg.event.ok_or("missing-event")?.get())
            .map_err(|_| "invalid-event")?;
        if let Some(part) = event.delta
            && part.kind.as_deref() == Some("text_delta")
        {
            emit(Progress::Delta(part.text.ok_or("invalid-delta")?))?;
        }
        if let Some(part) = event.content_block
            && part.kind.as_deref() == Some("tool_use")
        {
            let tool = match part.name.as_deref() {
                Some("Read") => Tool::ReadFile,
                Some("Grep") => Tool::Search,
                Some("Glob") => Tool::ListFiles,
                _ => return Err("tool-denied".into()),
            };
            emit(Progress::Tool {
                tool,
                target: String::new(),
                to: None,
            })?;
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codex_cannot_complete_a_different_turn_or_repeat_a_result() {
        let mut state = CodexState {
            initialized: true,
            thread: Some("thread".into()),
            turn: Some("turn".into()),
            answer: Some("final".into()),
        };
        let mut completed = |id: &str| {
            let event = serde_json::from_value(
                json!({"threadId":"thread","turn":{"id":id,"status":"completed"}}),
            )
            .unwrap();
            state.notify("turn/completed", event, &mut |_| Ok(()))
        };
        assert_eq!(completed("another").unwrap_err(), "foreign-codex-turn");
        assert_eq!(completed("turn").unwrap().as_deref(), Some("final"));
        assert!(completed("turn").is_err());
    }

    #[test]
    fn claude_binds_the_final_message_to_the_initial_session() {
        let mut state = Claude::default();
        let mut message =
            |data| state.consume(serde_json::from_value(data).unwrap(), &mut |_| Ok(()));
        message(json!({"type":"system","subtype":"init","session_id":"a"})).unwrap();
        message(
            json!({"type":"system","subtype":"ui_invalidate","event":"ui.render","session_id":"a"}),
        )
        .unwrap();
        message(json!({"type":"stream_event","session_id":"a","event":{"type":"message_delta","delta":{"stop_reason":"end_turn"}}})).unwrap();
        assert!(message(json!({"type":"result","subtype":"success","session_id":"b","result":"wrong","is_error":false})).is_err());
        let end = json!({"type":"result","subtype":"success","session_id":"a","result":"yes","is_error":false});
        assert_eq!(message(end.clone()).unwrap().as_deref(), Some("yes"));
        assert!(message(end).is_err());
    }
}
