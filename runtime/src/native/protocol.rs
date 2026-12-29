//! The private protocol between trusted local processes, never the upstream wire.
use super::{
    Result,
    context::{EXCHANGE, Room, Touched, calls, cost, packed},
    live::*,
    sandbox::Found,
    work::{Field, Fields},
};
use serde::{Deserialize, Serialize};
use std::mem::take;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The byte cap that the host sets for every route, 0 when none is set.
static CONTEXT_CAP_BYTES: AtomicUsize = AtomicUsize::new(0);

pub fn set_context_kib_cap(kib: Option<usize>) {
    CONTEXT_CAP_BYTES.store(kib.unwrap_or(0).saturating_mul(1024), Ordering::Relaxed);
}

/// The host's context cap in KiB, or `None` when no cap is set.
pub fn context_kib_cap() -> Option<usize> {
    let bytes = CONTEXT_CAP_BYTES.load(Ordering::Relaxed);
    if bytes == 0 { None } else { Some(bytes / 1024) }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub alias: String,
    pub context: i64,
    pub output: i64,
    pub ceiling: i64,
    pub revision: i64,
}

impl Quote {
    pub(crate) fn value(&self) -> Val {
        record(
            "live::Quote",
            &[
                ("alias", text(&self.alias)),
                ("context", V2_Int(self.context)),
                ("output", V2_Int(self.output)),
                ("ceiling", V2_Int(self.ceiling)),
                ("revision", V2_Int(self.revision)),
            ],
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Round {
    pub prompt: String,
    pub answer: String,
}

fn previous(rounds: &[Round]) -> Val {
    V2_ListOf(
        &rounds
            .iter()
            .map(|r| {
                record(
                    "live::Round",
                    &[("prompt", text(&r.prompt)), ("answer", text(&r.answer))],
                )
            })
            .collect(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    ListFiles,
    ReadFile,
    Search,
    EditFile,
    WriteFile,
    RunCheck,
    DeleteFile,
    Outline,
    CreateFolder,
    DeleteFolder,
    MoveFile,
    Delegate,
    RunShell,
}

impl Tool {
    /// A person decides about each call of these tools. No run without a
    /// person has them. The rule for a chat is `askedTools` in the Spec.
    pub fn needs_person(self) -> bool {
        matches!(
            self,
            Self::DeleteFile
                | Self::CreateFolder
                | Self::DeleteFolder
                | Self::MoveFile
                | Self::RunShell
        )
    }

    pub const ALL: [Self; 13] = [
        Self::ListFiles,
        Self::ReadFile,
        Self::Search,
        Self::EditFile,
        Self::WriteFile,
        Self::RunCheck,
        Self::DeleteFile,
        Self::Outline,
        Self::CreateFolder,
        Self::DeleteFolder,
        Self::MoveFile,
        Self::Delegate,
        Self::RunShell,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::ListFiles => "list_files",
            Self::ReadFile => "read_file",
            Self::Search => "search",
            Self::EditFile => "edit_file",
            Self::WriteFile => "write_file",
            Self::RunCheck => "run_check",
            Self::DeleteFile => "delete_file",
            Self::Outline => "outline",
            Self::CreateFolder => "create_folder",
            Self::DeleteFolder => "delete_folder",
            Self::MoveFile => "move_file",
            Self::Delegate => "delegate",
            Self::RunShell => "run_shell",
        }
    }
    pub(crate) fn value(self) -> Val {
        member("agentic-sdk::Tool", self.name())
    }
}

/// The name of what is wrong with the arguments of a call, one of `Fault` in
/// `runtime/native/activity.spec`. Only the Spec makes one.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Fault(String);

impl Fault {
    pub fn name(&self) -> &str {
        &self.0
    }
}

/// `why` is for the model and `fault` for a record.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Objection {
    pub fault: Option<Fault>,
    pub why: String,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Task {
    Check,
    Test,
    Build,
    Validate,
}
impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Test => "test",
            Self::Build => "build",
            Self::Validate => "validate",
        }
    }
}

// JSON unit variants also accept {"build":null}. Require a literal string on this wire.
fn task_name<'de, D: serde::Deserializer<'de>>(decoder: D) -> std::result::Result<Task, D::Error> {
    let name = String::deserialize(decoder)?;
    Task::deserialize(serde::de::value::StringDeserializer::new(name))
}

/// The lines that one read takes at most, and takes when a call names no limit.
pub const READ_LINES: i64 = 1000;

fn whole<const N: i64>() -> i64 {
    N
}

// Some endpoints make a parameter that can be left out one that can be null.
fn or_whole<'de, D: serde::Deserializer<'de>, const N: i64>(
    decoder: D,
) -> std::result::Result<i64, D::Error> {
    Ok(Option::deserialize(decoder)?.unwrap_or(N))
}

/// One part of the work for one sub-agent.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelegatedTask {
    pub title: String,
    pub instruction: String,
}

impl DelegatedTask {
    pub(super) fn value(&self) -> Val {
        record(
            "agentic-sdk::DelegatedWork",
            &[
                ("title", text(&self.title)),
                ("instruction", text(&self.instruction)),
            ],
        )
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Action {
    ListFiles {
        path: String,
    },
    /// A model that names no range asks for the whole file. The gateway fills
    /// in both numbers, so a client from before this rule can read the call.
    ReadFile {
        path: String,
        #[serde(default = "whole::<0>", deserialize_with = "or_whole::<_, 0>")]
        offset: i64,
        #[serde(
            default = "whole::<READ_LINES>",
            deserialize_with = "or_whole::<_, READ_LINES>"
        )]
        limit: i64,
    },
    Search {
        path: String,
        query: String,
    },
    EditFile {
        path: String,
        before: String,
        after: String,
    },
    WriteFile {
        path: String,
        content: String,
    },
    RunCheck {
        #[serde(deserialize_with = "task_name")]
        task: Task,
    },
    DeleteFile {
        path: String,
    },
    Outline {
        path: String,
    },
    CreateFolder {
        path: String,
    },
    DeleteFolder {
        path: String,
    },
    MoveFile {
        path: String,
        to: String,
    },
    Delegate {
        tasks: Vec<DelegatedTask>,
    },
    RunShell {
        command: String,
    },
}

impl Action {
    pub fn tool(&self) -> Tool {
        match self {
            Self::ListFiles { .. } => Tool::ListFiles,
            Self::ReadFile { .. } => Tool::ReadFile,
            Self::Search { .. } => Tool::Search,
            Self::EditFile { .. } => Tool::EditFile,
            Self::WriteFile { .. } => Tool::WriteFile,
            Self::RunCheck { .. } => Tool::RunCheck,
            Self::DeleteFile { .. } => Tool::DeleteFile,
            Self::Outline { .. } => Tool::Outline,
            Self::CreateFolder { .. } => Tool::CreateFolder,
            Self::DeleteFolder { .. } => Tool::DeleteFolder,
            Self::MoveFile { .. } => Tool::MoveFile,
            Self::Delegate { .. } => Tool::Delegate,
            Self::RunShell { .. } => Tool::RunShell,
        }
    }

    pub fn target(&self) -> &str {
        match self {
            Self::ListFiles { path }
            | Self::ReadFile { path, .. }
            | Self::Search { path, .. }
            | Self::EditFile { path, .. }
            | Self::WriteFile { path, .. }
            | Self::DeleteFile { path }
            | Self::Outline { path } => path,
            Self::CreateFolder { path } => path,
            Self::DeleteFolder { path } => path,
            Self::MoveFile { path, .. } => path,
            Self::RunCheck { task } => task.name(),
            Self::RunShell { command } => command,
            Self::Delegate { tasks } => match tasks.len() {
                1 => "1 sub-agent",
                2 => "2 sub-agents",
                3 => "3 sub-agents",
                4 => "4 sub-agents",
                5 => "5 sub-agents",
                6 => "6 sub-agents",
                _ => "sub-agents",
            },
        }
    }

    /// The new path of a move.
    pub fn to(&self) -> Option<&str> {
        match self {
            Self::MoveFile { to, .. } => Some(to),
            _ => None,
        }
    }

    /// Why the session refuses the arguments of this action.
    pub fn objection(&self) -> Result<Objection> {
        let answer = client("objection", &[("action", self.value())])?;
        decode_record("live::Objection", answer)
    }

    pub(super) fn value(&self) -> Val {
        let data = match self {
            Self::ListFiles { path } => record("agentic-sdk::ListFiles", &[("path", text(path))]),
            Self::ReadFile {
                path,
                offset,
                limit,
            } => record(
                "agentic-sdk::ReadFile",
                &[
                    ("path", text(path)),
                    ("offset", V2_Int(*offset)),
                    ("limit", V2_Int(*limit)),
                ],
            ),
            Self::Search { path, query } => record(
                "agentic-sdk::FileSearch",
                &[("path", text(path)), ("query", text(query))],
            ),
            Self::EditFile {
                path,
                before,
                after,
            } => record(
                "agentic-sdk::EditFile",
                &[
                    ("path", text(path)),
                    ("before", text(before)),
                    ("after", text(after)),
                ],
            ),
            Self::WriteFile { path, content } => record(
                "agentic-sdk::WriteFile",
                &[("path", text(path)), ("content", text(content))],
            ),
            Self::RunCheck { task } => record(
                "agentic-sdk::RunCheck",
                &[("task", member("agentic-sdk::CheckTask", task.name()))],
            ),
            Self::DeleteFile { path } => record("agentic-sdk::DeleteFile", &[("path", text(path))]),
            Self::Outline { path } => record("agentic-sdk::FileOutline", &[("path", text(path))]),
            Self::CreateFolder { path } => {
                record("agentic-sdk::CreateFolder", &[("path", text(path))])
            }
            Self::DeleteFolder { path } => {
                record("agentic-sdk::DeleteFolder", &[("path", text(path))])
            }
            Self::MoveFile { path, to } => record(
                "agentic-sdk::MoveFile",
                &[("path", text(path)), ("to", text(to))],
            ),
            Self::Delegate { tasks } => record(
                "agentic-sdk::Delegate",
                &[(
                    "tasks",
                    V2_ListOf(&tasks.iter().map(DelegatedTask::value).collect()),
                )],
            ),
            Self::RunShell { command } => {
                record("agentic-sdk::RunShell", &[("command", text(command))])
            }
        };
        V2_Ctor(
            &key("agentic-sdk::WorkspaceAction"),
            &key(self.tool().name()),
            &data,
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub id: String,
    pub action: Action,
}
impl Call {
    pub(crate) fn value(&self) -> Val {
        record(
            "agentic-sdk::WorkspaceCall",
            &[("id", text(&self.id)), ("action", self.action.value())],
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub ok: bool,
    pub output: String,
}
impl Observation {
    pub(crate) fn value(&self) -> Val {
        record(
            "agentic-sdk::WorkspaceResult",
            &[("ok", ValBool(self.ok)), ("output", text(&self.output))],
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub call: Call,
    pub result: Observation,
}

impl Exchange {
    pub(crate) fn value(&self) -> Val {
        record(
            "agentic-sdk::WorkspaceObservation",
            &[("call", self.call.value()), ("result", self.result.value())],
        )
    }
}

// Keep the original single-exchange shape on the socket. Only a v2
// client can receive a group and send it back as one ordered array.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum ToolRound {
    Single(Exchange),
    Batch(Vec<Exchange>),
}

impl ToolRound {
    pub fn entries(&self) -> &[Exchange] {
        match self {
            Self::Single(entry) => std::slice::from_ref(entry),
            Self::Batch(entries) => entries,
        }
    }

    fn entries_mut(&mut self) -> &mut [Exchange] {
        match self {
            Self::Single(entry) => std::slice::from_mut(entry),
            Self::Batch(entries) => entries,
        }
    }
}

impl Serialize for ToolRound {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        match self.entries() {
            [entry] => entry.serialize(serializer),
            entries => entries.serialize(serializer),
        }
    }
}

/// Stands among the names of `Response::Tools` when the gateway can add the
/// thinking tokens to a bill. No tool has this name.
pub const THINKING: &str = "thinking";
/// The same for `Content::Unfit`.
pub const REASONS: &str = "reasons";
/// The same for `Content::Cut`.
pub const CUT: &str = "cut";

/// Stands there too when the gateway gives `Thoughts` and takes them back.
pub const THOUGHTS: &str = "thoughts";

/// What a model wrote before and beside its call, as its provider sent it. A
/// model without them loses its plan at each call. They are private to the
/// model that wrote them: the client holds them for one prompt and hands them
/// to no view, record or log, and Debug does not show them.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thoughts {
    /// The ID of the first call in the reply.
    pub call: String,
    /// Only this model at this upstream gets them back.
    pub upstream: String,
    pub model: String,
    /// In the form of the wire of the upstream.
    pub said: serde_json::Value,
}

impl std::fmt::Debug for Thoughts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Thoughts")
    }
}

impl Thoughts {
    /// Whether they stand before the calls of this round.
    pub fn lead(&self, round: &ToolRound) -> bool {
        round
            .entries()
            .first()
            .is_some_and(|e| e.call.id == self.call)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtraTool {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtraExchange {
    pub id: String,
    pub name: String,
    pub arguments: String,
    pub observation: Observation,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: i64,
    pub quote: Quote,
    pub previous: Vec<Round>,
    pub fields: Vec<Field>,
    pub instructions: String,
    pub prompt: String,
    pub tools: Vec<Tool>,
    pub history: Vec<ToolRound>,
    /// Dynamic tool definitions, for example allowlisted MCP tools.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_tools: Vec<ExtraTool>,
    /// Prior dynamic tool calls and results for this prompt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_history: Vec<ExtraExchange>,
    /// Asks for the thinking tokens in the bill. A client from before them
    /// cannot read such a bill, and an older gateway cannot read this field.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thinking: bool,
    /// What the model thought before the calls in `history`, the oldest
    /// first. An empty list asks for the thoughts of the reply. Nothing at all
    /// stands here for a gateway from before them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thoughts: Option<Vec<Thoughts>>,
    /// Asks for the rule that a refused reply breaks, in the same way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reasons: bool,
    /// Asks for the text of a reply that was cut off, in the same way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Quote {
        alias: String,
    },
    Infer(Request),
    Stream(Request),
    Routes {},
    /// Which tools the gateway can describe. An older gateway refuses this.
    Tools {},
    /// What a person may know about a route. An older gateway refuses this.
    Detail {
        alias: String,
    },
    Relay(RelayRequest),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteInfo {
    pub alias: String,
    pub codex: bool,
    pub claude: bool,
}

/// A route without its credential, a header or the place of either. Prices
/// are millionths of a dollar for a million tokens. The limit counts tokens
/// since the start of the gateway, and 0 means that none is set.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteDetail {
    pub alias: String,
    pub model: String,
    pub upstreams: Vec<String>,
    pub provider: Option<String>,
    pub prompt: i64,
    pub completion: i64,
    pub limit: i64,
    pub used: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayRequest {
    pub alias: String,
    pub path: String,
    pub body: Box<serde_json::value::RawValue>,
    pub budget: i64,
}

impl RelayRequest {
    pub fn admit(&self, quote: &Quote, model: &str, size: usize) -> Result<()> {
        let accepted = ingress(
            "admitRelay",
            &[
                ("quote", quote.value()),
                ("model", text(model)),
                ("budget", V2_Int(self.budget)),
                ("size", V2_Int(size as i64)),
            ],
        )?;
        if self.alias == quote.alias && decode::<bool>(&accepted)? {
            Ok(())
        } else {
            Err("invalid-relay".into())
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bill {
    pub input: i64,
    pub output: i64,
    pub units: i64,
    /// The part of `output` that went into thinking, if the provider counts it
    /// and the request asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Content {
    Answer(String),
    Call(Call),
    Reads(Vec<Call>),
    ExtraCall {
        id: String,
        name: String,
        arguments: String,
    },
    Finish {
        id: String,
        fields: Fields,
    },
    Invalid,
    /// Calls that break a rule, and the rule in words for the model.
    Unfit(String),
    /// All text of a reply without a call that ended at the output limit.
    Cut(String),
}

impl Content {
    pub fn reads(calls: Vec<Call>) -> Option<Self> {
        let values = V2_ListOf(&calls.iter().map(Call::value).collect());
        decode::<bool>(&ingress("reads", &[("calls", values)]).ok()?)
            .ok()?
            .then_some(Self::Reads(calls))
    }
}

/// Why nobody can run a call that the model wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// No tool has its name.
    Unknown,
    /// Its arguments are no JSON object.
    Broken,
    /// Its tool has other parameters.
    Unfit,
}

/// The rule that the calls of one reply break, in words, if they break one.
pub fn misfit(
    calls: &[(String, std::result::Result<Content, Reading>)],
    parallel: bool,
) -> Result<Option<String>> {
    let written = |(name, call): &(String, std::result::Result<Content, Reading>)| {
        let (reading, call) = match call {
            Ok(Content::Call(call)) => ("fits", call.value()),
            Ok(_) => ("fits", none()),
            Err(Reading::Unknown) => ("unknown", none()),
            Err(Reading::Broken) => ("broken", none()),
            Err(Reading::Unfit) => ("unfit", none()),
        };
        let reading = member("live::Reading", reading);
        let parts = [("name", text(name)), ("reading", reading), ("call", call)];
        record("live::Written", &parts)
    };
    let calls = V2_ListOf(&calls.iter().map(written).collect());
    let values = [("calls", calls), ("parallel", ValBool(parallel))];
    decode(&ingress("misfit", &values)?)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Quote(Quote),
    Routes(Vec<RouteInfo>),
    /// Names, so that a client can skip a tool it does not know.
    Tools(Vec<String>),
    Detail(RouteDetail),
    Delta(String),
    Relayed {
        bill: Bill,
        body: String,
        streaming: bool,
    },
    Billed {
        bill: Bill,
        content: Content,
        /// Only for a request that asks for them, and only beside a call.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thoughts: Option<Box<Thoughts>>,
    },
    Refused(String),
    Uncertain(String),
}

pub(crate) fn client(op: &str, values: &[(&str, Val)]) -> Result<Map_<Val>> {
    let (w, h) = (V2_World(), V2_None());
    let client = live_ModelClient_New(&Map_::default(), &Map_::default(), &w, &h);
    let response = live_ModelClient_Call(
        &client,
        &key(op),
        &Map_::default(),
        args(values),
        &Map_::default(),
        &Val::default(),
        &w,
        &h,
    );
    if &*response.outcome != b"answered" {
        return Err(reason(&response.refusal));
    }
    Ok(response.after)
}

/// The first line of an outline. `items` is None for a type of file without one.
pub fn outlined(lines: usize, size: &str, items: Option<usize>, hidden: usize) -> Result<String> {
    let mut values = vec![
        ("lines", V2_Int(lines as i64)),
        ("size", text(size)),
        ("hidden", V2_Int(hidden as i64)),
    ];
    values.extend(items.map(|items| ("items", V2_Int(items as i64))));
    let mut answer = client("outlined", &values)?;
    let line = answer.remove(b"returns".as_slice());
    decode(&line.ok_or("missing-outline")?)
}

/// What a person reads before this goes. A line with `!` is a warning.
pub fn going(found: &Found) -> Result<Vec<String>> {
    let count = |files: usize| V2_Int(files as i64);
    let first = |names: &mut dyn Iterator<Item = &String>| {
        V2_ListOf(
            &names
                .take(5)
                .map(|name| text(&format!("{name:?}")))
                .collect(),
        )
    };
    let what = record(
        "live::Going",
        &[
            ("folder", ValBool(found.folder)),
            ("files", count(found.files.len())),
            ("size", text(&found.size)),
            ("names", first(&mut found.files.iter().map(|f| &f.path))),
            ("lost", count(found.lost.len())),
            ("lostNames", first(&mut found.lost.iter())),
        ],
    );
    let mut values = vec![("what", what)];
    values.extend(found.lines.map(|lines| ("lines", count(lines))));
    let mut answer = client("going", &values)?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-facts")?,
    )
}

/// How many items an outline holds, in the words of `outlined`, and its rows.
pub fn structure(output: &str) -> Option<(&str, &str)> {
    let (line, rows) = output.split_once('\n')?;
    let facts = line.strip_prefix('[')?.split(". ").next()?;
    let items = facts.rsplit(", ").next()?;
    (items.ends_with(" item") || items.ends_with(" items")).then_some((items, rows))
}

/// The fields of the record that a query of the gateway returns.
pub(super) fn answer(op: &str, values: &[(&str, Val)]) -> Result<Map_<Val>> {
    let (w, h) = (V2_World(), V2_None());
    let service = live_ModelIngress_New(&Map_::default(), &Map_::default(), &w, &h);
    let response = live_ModelIngress_Call(
        &service,
        &key(op),
        &Map_::default(),
        &args(values),
        &Map_::default(),
        &Val::default(),
        &w,
        &h,
    );
    if &*response.outcome != b"answered" {
        return Err(reason(&response.refusal));
    }
    Ok(response.after)
}

fn ingress(op: &str, values: &[(&str, Val)]) -> Result<Val> {
    answer(op, values)?
        .remove(b"returns".as_slice())
        .ok_or("missing-gateway-result".into())
}

/// The first line of a read. It stands before the text of the file.
pub fn extent(offset: i64, shown: usize, total: usize, split: bool) -> Result<String> {
    let mut answer = client(
        "extent",
        &[
            ("offset", V2_Int(offset)),
            ("shown", V2_Int(shown as i64)),
            ("total", V2_Int(total as i64)),
            ("split", ValBool(split)),
        ],
    )?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-extent")?,
    )
}

/// The lines that a read holds, in the words of `extent`, and their text.
pub fn held(output: &str) -> Option<(&str, &str)> {
    let (line, text) = output.split_once('\n')?;
    let line = line.strip_prefix('[')?.strip_suffix(']')?;
    let lines = line.split(". ").next()?;
    (lines.starts_with("lines ") && lines.contains(" of ")).then_some((lines, text))
}

/// Why nobody can read a reply with this many output tokens.
pub(crate) fn unreadable(output: i64, quote: &Quote) -> Result<String> {
    let values = [("output", V2_Int(output)), ("limit", V2_Int(quote.output))];
    decode(&ingress("unreadable", &values)?)
}

/// Whether this text of a reply that was cut off is the answer.
pub(crate) fn answers(cut: &str, task: bool) -> Result<bool> {
    let values = [("text", text(cut)), ("task", ValBool(task))];
    decode(&ingress("answers", &values)?)
}

/// Whether the model may replace a reply that was refused for this reason.
pub(crate) fn replaceable(reason: &str, task: bool) -> Result<bool> {
    let values = [("reason", text(reason)), ("task", ValBool(task))];
    decode(&ingress("replaceable", &values)?)
}

/// The prompt, then the note to the model when the prompt has one.
pub fn spoken(prompt: &str) -> Result<Vec<String>> {
    decode(&ingress("spoken", &[("prompt", text(prompt))])?)
}

/// The earlier exchanges that one request takes.
pub fn recent(prior: &[Round]) -> &[Round] {
    &prior[prior.len().saturating_sub(32)..]
}

/// The line that stands for the oldest prompts and answers when they are gone.
pub fn forgotten() -> Result<String> {
    decode(&ingress("forgotten", &[])?)
}

/// The line that stands for the oldest rounds when they are gone.
pub fn removed(rounds: usize) -> Result<String> {
    decode(&ingress("removed", &[("rounds", V2_Int(rounds as i64))])?)
}

pub fn price(input: i64, output: i64, prompt_rate: i64, completion_rate: i64) -> Result<i64> {
    decode(&ingress(
        "price",
        &[
            ("promptTokens", V2_Int(input)),
            ("output", V2_Int(output)),
            ("promptRate", V2_Int(prompt_rate)),
            ("completionRate", V2_Int(completion_rate)),
        ],
    )?)
}

fn schema(fields: &[Field]) -> Val {
    V2_ListOf(
        &fields
            .iter()
            .map(|f| {
                record(
                    "live::Field",
                    &[
                        ("name", text(&f.name)),
                        ("kind", member("live::Kind", f.kind.name())),
                        ("required", ValBool(f.required)),
                    ],
                )
            })
            .collect(),
    )
}

impl Request {
    /// Work requires a nonempty result schema. Its existing grant only covers check and test.
    pub fn programs(&self) -> &'static [Task] {
        if self.fields.is_empty() {
            &[Task::Check, Task::Test, Task::Build, Task::Validate]
        } else {
            &[Task::Check, Task::Test]
        }
    }

    pub fn allows_program(&self, action: &Action) -> bool {
        match action {
            Action::RunCheck { task } => self.programs().contains(task),
            _ => true,
        }
    }

    pub fn parallel(&self) -> bool {
        self.version == 2 && !self.tools.is_empty() && self.fields.is_empty()
    }

    pub fn with_extra_tools(mut self, extra_tools: Vec<ExtraTool>) -> Self {
        self.extra_tools = extra_tools;
        self
    }

    pub fn allows_extra_tool(&self, name: &str) -> bool {
        self.extra_tools.iter().any(|t| t.name == name)
    }

    pub(crate) fn project(
        request: Val,
        quote: &Quote,
        prior: &[Round],
        fields: &[Field],
        (call, limit): (i64, i64),
        refusal: &str,
    ) -> Result<Self> {
        let mut fields = client(
            "project",
            &[
                ("request", request),
                ("quote", quote.value()),
                ("previous", previous(recent(prior))),
                ("fields", schema(fields)),
                ("call", V2_Int(call)),
                ("limit", V2_Int(limit)),
                ("refusal", text(refusal)),
            ],
        )?;
        let names = [
            "version",
            "quote",
            "previous",
            "fields",
            "instructions",
            "prompt",
            "tools",
            "history",
        ]
        .map(key);
        let values = names
            .iter()
            .map(|k| fields.remove(k).ok_or("missing-projection".into()))
            .collect::<Result<_>>()?;
        let names = names.into_iter().collect();
        decode(&V2_RecOf(&key("live::Request"), &names, &values))
    }

    /// The bytes that this request can fill on its route. The gateway defines
    /// the tools on offer, and those of older calls when there are none.
    fn room(&self) -> Result<usize> {
        let called = |tool: &Tool| {
            let mut entries = self.history.iter().flat_map(ToolRound::entries);
            entries.any(|entry| entry.call.action.tool() == *tool)
        };
        let tools = Tool::ALL
            .iter()
            .filter(|tool| self.tools.contains(tool) || called(tool))
            .count();
        let cap = CONTEXT_CAP_BYTES.load(Ordering::Relaxed);
        let mut values = vec![
            ("quote", self.quote.value()),
            ("tools", V2_Int(tools as i64)),
        ];
        if cap > 0 {
            values.push(("maxBytes", V2_Int(cap as i64)));
        }
        let mut answer = client("roomCapped", &values)?;
        let size: i64 = decode(&answer.remove(b"returns".as_slice()).ok_or("missing-room")?)?;
        usize::try_from(size).map_err(|_| "invalid-room".into())
    }

    /// A chat that has outgrown its route gives up its oldest results here, by
    /// the rule that the gateway applies. A gateway from before that rule cuts
    /// every result to one short length, so it must get a request that fits.
    /// `older` says that the chat has exchanges before those of this request.
    /// Only the client knows what sub-agents have `touched`. The thoughts before
    /// a call go with its round. A task keeps every round, so it gives up its
    /// oldest thoughts alone.
    pub fn framed(mut self, older: bool, touched: &Touched) -> Result<Self> {
        let budget = self.room()?;
        let mut previous = take(&mut self.previous);
        let mut history = take(&mut self.history);
        let mut thoughts = self.thoughts.take();
        let calls = |round: &ToolRound| -> Result<usize> {
            let mut own = thoughts.iter().flatten().filter(|t| t.lead(round));
            own.try_fold(calls(round)?, |size, own| Ok(size + cost(own)?))
        };
        let line = forgotten()?;
        let room = Room {
            budget,
            base: cost(&self)? + cost(&line)?,
            note: if history.is_empty() {
                0
            } else {
                cost(&removed(history.len())?)?
            },
            earlier: previous
                .iter()
                .map(|round| Ok(cost(round)? + EXCHANGE))
                .collect::<Result<_>>()?,
            touched,
        };
        let mut size = room.base + room.earlier.iter().sum::<usize>();
        for round in &history {
            size += calls(round)?;
            for entry in round.entries() {
                size += packed(&entry.result)?;
            }
        }
        if !self.fields.is_empty() {
            if let Some(thoughts) = &mut thoughts {
                while size > budget && !thoughts.is_empty() {
                    size = size.saturating_sub(cost(&thoughts.remove(0))?);
                }
            }
            (self.previous, self.history, self.thoughts) = (previous, history, thoughts);
            return Ok(self);
        }
        // Without room even for the prompt, the gateway refuses the request.
        let fit = if size > budget {
            room.fit(&history, calls, packed).ok()
        } else {
            None
        };
        // No thought takes the place of the newest call.
        let gone = fit.as_ref().is_none_or(|fit| fit.rounds == history.len());
        if size > budget && gone && thoughts.iter().flatten().next().is_some() {
            (self.previous, self.history) = (previous, history);
            self.thoughts = Some(vec![]);
            return self.framed(older, touched);
        }
        let mut lines = String::new();
        if older || fit.as_ref().is_some_and(|fit| fit.earlier > 0) {
            lines.push_str(&format!("\n\n{line}"));
        }
        if let Some(fit) = fit {
            previous.drain(..fit.earlier);
            history.drain(..fit.rounds);
            if fit.rounds > 0 {
                lines.push_str(&format!("\n\n{}", removed(fit.rounds)?));
            }
            let entries = history.iter_mut().flat_map(ToolRound::entries_mut);
            for (entry, shown) in entries.zip(fit.shown) {
                entry.result = shown.result(entry);
            }
            if let Some(thoughts) = &mut thoughts {
                thoughts.retain(|t| history.iter().any(|round| t.lead(round)));
            }
        }
        let said = spoken(&self.prompt)?[0].len();
        self.prompt.insert_str(said, &lines);
        (self.previous, self.history, self.thoughts) = (previous, history, thoughts);
        Ok(self)
    }

    fn exchanges(&self) -> Val {
        V2_ListOf(
            &self
                .history
                .iter()
                .map(|round| V2_ListOf(&round.entries().iter().map(Exchange::value).collect()))
                .collect(),
        )
    }

    pub fn finish(&self, id: &str) -> Result<()> {
        if decode::<bool>(&ingress(
            "finish",
            &[
                ("fields", schema(&self.fields)),
                ("history", self.exchanges()),
                ("id", text(id)),
            ],
        )?)? {
            Ok(())
        } else {
            Err("invalid-finish".into())
        }
    }

    pub fn admit(&self, current: &Quote) -> Result<()> {
        let body = record(
            "live::Request",
            &[
                ("version", V2_Int(self.version)),
                ("quote", self.quote.value()),
                ("previous", previous(&self.previous)),
                ("fields", schema(&self.fields)),
                ("instructions", text(&self.instructions)),
                ("prompt", text(&self.prompt)),
                (
                    "tools",
                    V2_ListOf(&self.tools.iter().map(|t| t.value()).collect()),
                ),
                ("history", self.exchanges()),
            ],
        );
        if decode::<bool>(&ingress(
            "admit",
            &[("body", body), ("current", current.value())],
        )?)? {
            Ok(())
        } else {
            Err("rejected".into())
        }
    }
}
