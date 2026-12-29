//! Encode one normalized dialogue on the wire selected by agentic-dev.
//! Provider bodies end here. Never forward a raw message or provider error.
use super::config::{Route, Upstream, Wire};
use super::relay::collect_strings;
use agents_runtime::native::context::{Fit, Room, Shown, Touched, cost};
use agents_runtime::native::work::{Field, Fields, Given, Kind};
use agents_runtime::native::{Result, delegate, protocol::*};
use serde::{
    Deserialize,
    de::{Error, MapAccess, Visitor},
};
use serde_json::{Value, json};
use std::io::Write;
use zeroize::Zeroizing;

/// The beta header that a request with `block_binding` needs.
pub(super) const BINDING: &str = "thinking-binding-controls-2026-08-01";

/// The arguments of `delegate`. How many tasks it takes is a rule of the Spec.
fn tasks() -> Value {
    let most = delegate::limits().map_or(1, |limits| limits.tasks);
    json!({"type":"array","minItems":1,"maxItems":most,"items":{"type":"object",
    "properties":{
        "title":{"type":"string","description":"A short name of the part for the user. No two tasks have the same."},
        "instruction":{"type":"string","description":"Everything the sub-agent needs, in full. It sees nothing of this chat."}},
    "required":["title","instruction"],"additionalProperties":false}})
}

fn definition(tool: Tool, request: &Request) -> (&'static str, Value) {
    let path = json!({"type":"string","description":"Path relative to the project root. Use . for the root."});
    let string = json!({"type":"string"});
    let (description, properties) = match tool {
        Tool::ListFiles => (
            "List the entries of a directory: the size and lines of each file, the number of entries in each folder.",
            json!({"path":path}),
        ),
        Tool::ReadFile => (
            "Read a UTF-8 file. Give only the path: one call returns the whole file, up to 1000 lines or 32 KiB. The first line of the result is not file text. It says which lines follow and how many the file has. Give an offset only when that line names where the rest starts.",
            json!({"path":path,
            "offset":{"type":"integer","minimum":0,"description":"Lines to skip. Leave it out to start at the first line."},
            "limit":{"type":"integer","minimum":1,"maximum":READ_LINES,"description":"Leave it out to read as much as fits."}}),
        ),
        Tool::Search => (
            "Find literal text in the lines of one file, or of all files below a directory. Upper and lower case differ, but i:TEXT finds both. glob:PATTERN TEXT searches only files whose names match a pattern such as *.rs. skip:N and a space in front of any query leave out the first N matches, to read on. The first lines of the result say which matches follow and what was not searched: files over 1 MiB, and folders of builds and caches such as target, build and node_modules, unless path names one.",
            json!({"path":path,"query":string}),
        ),
        Tool::EditFile => (
            "Replace exactly one occurrence of before with after in an existing file.",
            json!({"path":path,"before":string,"after":string}),
        ),
        Tool::WriteFile => (
            "Create a new UTF-8 file and the missing folders of its path. Never overwrites.",
            json!({"path":path,"content":string}),
        ),
        Tool::RunCheck => (
            "Run one named check of the project (task check, task test, task build, or spec check) in the project folder and return its status and output.",
            json!({"task":{"type":"string","enum":request.programs()}}),
        ),
        Tool::RunShell => (
            "Run one opt-in shell command inside the workspace Bubblewrap sandbox with home secrets masked, a 60s timeout, and a 64 KiB output cap. The user approves each call.",
            json!({"command":string}),
        ),
        Tool::DeleteFile => (
            "Delete one file of the project. The user approves each call and sees what goes.",
            json!({"path":path}),
        ),
        Tool::Outline => (
            "Show the structure of one file without its text: the headings, functions, types or keys, each with its lines and with the offset and limit that read them. Use it before you read a large file. It knows Markdown, Spec, Rust, Go, TypeScript, JavaScript, Python, YAML, JSON and TOML.",
            json!({"path":path}),
        ),
        Tool::CreateFolder => (
            "Create a folder and the missing folders above it. Not needed before write_file, which creates them itself. The user approves each call.",
            json!({"path":path}),
        ),
        Tool::DeleteFolder => (
            "Delete a folder of the project with everything in it. The user approves each call and sees what goes. Refused for a folder with more than 1000 files and folders.",
            json!({"path":path}),
        ),
        Tool::MoveFile => (
            "Move or rename a file or a folder of the project to the path in to, and create the missing folders above that path. Never replaces something that exists. The user approves each call. Refused for a folder with more than 1000 files and folders.",
            json!({"path":path,"to":path}),
        ),
        Tool::Delegate => (
            "Hand parts of the work to sub-agents and wait for their answers. Each one starts with an empty context and has your other tools. What it reads stays out of your context.",
            json!({"tasks":tasks()}),
        ),
    };
    let required = properties
        .as_object()
        .unwrap()
        .keys()
        .filter(|name| !matches!(name.as_str(), "offset" | "limit"))
        .collect::<Vec<_>>();
    (
        description,
        json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}),
    )
}

fn schema(wire: Wire, tool: Tool, request: &Request) -> Value {
    let (description, parameters) = definition(tool, request);
    function_schema(wire, tool.name(), description, parameters)
}

fn finish_schema(wire: Wire, fields: &[Field]) -> Value {
    let properties = fields
        .iter()
        .map(|f| {
            let ty = match f.kind {
                Kind::Text => "string",
                Kind::Flag => "boolean",
                Kind::Number => "integer",
            };
            (f.name.clone(), json!({"type":ty}))
        })
        .collect::<serde_json::Map<_, _>>();
    let required = fields
        .iter()
        .filter(|f| f.required)
        .map(|f| &f.name)
        .collect::<Vec<_>>();
    function_schema(
        wire,
        "finish",
        "Submit the required result to the runner and end this task.",
        json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}),
    )
}

fn function_schema(wire: Wire, name: &str, description: &str, parameters: Value) -> Value {
    match wire {
        Wire::ChatCompletions => {
            json!({"type":"function","function":{"name":name,"description":description,"parameters":parameters}})
        }
        Wire::Responses => {
            json!({"type":"function","name":name,"description":description,"parameters":parameters})
        }
        Wire::Messages => json!({"name":name,"description":description,"input_schema":parameters}),
    }
}

fn observation(result: &Observation) -> Result<String> {
    serde_json::to_string(result).map_err(|_| "invalid-observation".into())
}

/// The bytes that a result adds to a packet, inside the message of its call.
fn weight(result: &Observation) -> Result<usize> {
    // The two quotes and the comma belong to the message.
    Ok(cost(&observation(result)?)? - 3)
}

/// The bytes of a round without its results.
fn calls(wire: Wire, round: &ToolRound, own: &[&Thoughts]) -> Result<usize> {
    let mut items = Vec::new();
    history(&mut items, wire, round, own, &mut std::iter::empty())?;
    let mut size = 0;
    for item in &items {
        size += cost(item)?;
    }
    for entry in round.entries() {
        size -= weight(&entry.result)?;
    }
    Ok(size)
}

fn history(
    items: &mut Vec<Value>,
    wire: Wire,
    round: &ToolRound,
    own: &[&Thoughts],
    shown: &mut impl Iterator<Item = Shown>,
) -> Result<()> {
    let said = own.iter().find(|t| t.lead(round)).map(|t| &t.said);
    let list = said.and_then(Value::as_array).cloned().unwrap_or_default();
    let mut calls = Vec::new();
    let mut outputs = Vec::new();
    for entry in round.entries() {
        let id = &entry.call.id;
        let name = entry.call.action.tool().name();
        let action = serde_json::to_value(&entry.call.action).map_err(|_| "invalid-action")?;
        let args = action.get(name).ok_or("missing-action")?;
        let result = observation(&shown.next().unwrap_or(Shown::Whole).result(entry))?;
        match wire {
            Wire::ChatCompletions => {
                calls.push(json!({"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}}));
                outputs.push(json!({"role":"tool","tool_call_id":id,"content":result}));
            }
            Wire::Responses => {
                calls.push(json!({"type":"function_call","call_id":id,"name":name,"arguments":args.to_string()}));
                outputs.push(json!({"type":"function_call_output","call_id":id,"output":result}));
            }
            Wire::Messages => {
                calls.push(json!({"type":"tool_use","id":id,"name":name,"input":args}));
                outputs.push(json!({"type":"tool_result","tool_use_id":id,"content":result,"is_error":!entry.result.ok}));
            }
        }
    }
    match wire {
        Wire::ChatCompletions => {
            let mut message = json!({"role":"assistant","content":null,"tool_calls":calls});
            for name in WORDS {
                if let Some(words) = said.and_then(|said| said.get(name)) {
                    message[name] = words.clone();
                }
            }
            items.push(message);
            items.extend(outputs);
        }
        Wire::Responses => {
            items.extend(list);
            items.extend(calls);
            items.extend(outputs);
        }
        Wire::Messages => {
            let content = [list, calls].concat();
            items.push(json!({"role":"assistant","content":content}));
            items.push(json!({"role":"user","content":outputs}));
        }
    }
    Ok(())
}

fn extra_history(items: &mut Vec<Value>, wire: Wire, entries: &[ExtraExchange]) -> Result<()> {
    for entry in entries {
        let result = observation(&entry.observation)?;
        match wire {
            Wire::ChatCompletions => {
                items.push(json!({
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": entry.id,
                        "type": "function",
                        "function": {"name": entry.name, "arguments": entry.arguments}
                    }]
                }));
                items.push(json!({"role": "tool", "tool_call_id": entry.id, "content": result}));
            }
            Wire::Responses => {
                items.push(json!({
                    "type": "function_call",
                    "call_id": entry.id,
                    "name": entry.name,
                    "arguments": entry.arguments
                }));
                items.push(json!({
                    "type": "function_call_output",
                    "call_id": entry.id,
                    "output": result
                }));
            }
            Wire::Messages => {
                let input: Value =
                    serde_json::from_str(&entry.arguments).map_err(|_| "invalid-action")?;
                items.push(json!({
                    "role": "assistant",
                    "content": [{"type": "tool_use", "id": entry.id, "name": entry.name, "input": input}]
                }));
                items.push(json!({
                    "role": "user",
                    "content": [{"type": "tool_result", "tool_use_id": entry.id, "content": result, "is_error": !entry.observation.ok}]
                }));
            }
        }
    }
    Ok(())
}

fn user(content: String) -> Value {
    json!({"role":"user","content":content})
}

fn conversation(round: &Round) -> [Value; 2] {
    [
        json!({"role":"user","content":round.prompt}),
        json!({"role":"assistant","content":round.answer}),
    ]
}

/// The thoughts of this model at this upstream. No other gets them.
pub(super) fn own<'a>(r: &Route, u: &Upstream, request: &'a Request) -> Vec<&'a Thoughts> {
    let all = request.thoughts.iter().flatten();
    all.filter(|t| t.upstream == u.name && t.model == r.model)
        .collect()
}

pub fn encode(r: &Route, u: &Upstream, request: &Request, streaming: bool) -> Result<Vec<u8>> {
    let own = own(r, u, request);
    match fitted(r, u, request, streaming, &own) {
        // They are a help. Without room for them beside the newest call, the
        // request goes on without them.
        Err(_) if !own.is_empty() => fitted(r, u, request, streaming, &[]),
        packet => packet,
    }
}

fn fitted(
    r: &Route,
    u: &Upstream,
    request: &Request,
    streaming: bool,
    own: &[&Thoughts],
) -> Result<Vec<u8>> {
    // Keep the existing conservative wire bound, including the output reserve.
    // A turn's cumulative billed tokens cannot predict the next packet size.
    let budget = usize::try_from(r.context - r.output - 1024).map_err(|_| "context-full")?;
    let render = |fit: &Fit| render(r, u, request, streaming, own, fit);
    let full = render(&Fit::default())?;
    if full.len() <= budget {
        return Ok(full);
    }
    if !request.fields.is_empty() {
        return Err("context-full".into());
    }

    // Weigh each part as this wire encodes it, with its comma. The session
    // and the request stay as they are: the next packet starts from all of it.
    let rounds = request.history.len();
    let bare = Fit {
        earlier: request.previous.len(),
        rounds,
        shown: vec![],
    };
    let note = if rounds > 0 {
        cost(&user(removed(rounds)?))?
    } else {
        0
    };
    let earlier = request.previous.iter().map(|round| -> Result<usize> {
        let [prompt, answer] = conversation(round);
        Ok(cost(&prompt)? + cost(&answer)?)
    });
    let room = Room {
        budget,
        base: render(&bare)?.len() - note,
        note,
        earlier: earlier.collect::<Result<_>>()?,
        // The client knows them and has made room before.
        touched: &Touched::new(),
    };
    let fit = room.fit(&request.history, |round| calls(u.wire, round, own), weight)?;
    if !own.is_empty() && fit.rounds == rounds {
        return Err("context-full".into());
    }
    let packet = render(&fit)?;
    // The sizes above are exact. The provider's bound rests on this check.
    if packet.len() > budget {
        return Err("context-full".into());
    }
    Ok(packet)
}

fn render(
    r: &Route,
    u: &Upstream,
    request: &Request,
    streaming: bool,
    own: &[&Thoughts],
    fit: &Fit,
) -> Result<Vec<u8>> {
    let mut items = Vec::new();
    if u.wire == Wire::ChatCompletions && !request.instructions.is_empty() {
        items.push(json!({"role":"system","content":request.instructions}));
    }
    for round in &request.previous[fit.earlier..] {
        items.extend(conversation(round));
    }
    // A note stands behind the tool results. A model reads it last, and the
    // text before it stays the same from call to call.
    let mut said = spoken(&request.prompt)?.into_iter();
    items.extend(said.next().map(user));
    if fit.rounds > 0 {
        items.push(user(removed(fit.rounds)?));
    }
    let mut shown = fit.shown.iter().copied();
    for round in &request.history[fit.rounds..] {
        history(&mut items, u.wire, round, own, &mut shown)?;
    }
    extra_history(&mut items, u.wire, &request.extra_history)?;
    items.extend(said.map(user));
    let work = !request.fields.is_empty();
    let mut tools = request.tools.clone();
    // In a chat the terminal turn disables tool choice entirely. Some
    // endpoints still need definitions for tool results in that turn.
    // A worker must instead see only finish when its grant list is empty.
    if !work && tools.is_empty() {
        for entry in request.history.iter().flat_map(ToolRound::entries) {
            let t = entry.call.action.tool();
            if !tools.contains(&t) {
                tools.push(t);
            }
        }
    }
    let mut schemas = tools
        .iter()
        .map(|t| schema(u.wire, *t, request))
        .collect::<Vec<_>>();
    schemas.extend(request.extra_tools.iter().map(|tool| {
        function_schema(
            u.wire,
            &tool.name,
            &tool.description,
            tool.input_schema.clone(),
        )
    }));
    if work {
        schemas.push(finish_schema(u.wire, &request.fields));
    }
    let choice = if work {
        "required"
    } else if request.tools.is_empty() && request.extra_tools.is_empty() {
        "none"
    } else {
        "auto"
    };
    let mut body = match u.wire {
        Wire::ChatCompletions => {
            json!({"model":r.model,"messages":items,"max_tokens":r.output,"stream":false})
        }
        Wire::Responses => {
            json!({"model":r.model,"input":items,"instructions":request.instructions,"max_output_tokens":r.output,"store":false,"stream":false})
        }
        Wire::Messages => {
            json!({"model":r.model,"messages":items,"system":request.instructions,"max_tokens":r.output,"stream":false})
        }
    };
    if !schemas.is_empty() {
        body["tools"] = json!(schemas);
        if u.wire == Wire::Messages {
            body["tool_choice"] = if choice != "none" {
                json!({"type":if work {"any"}else{"auto"},"disable_parallel_tool_use":true})
            } else {
                json!({"type":"none"})
            };
        } else {
            body["tool_choice"] = json!(choice);
            body["parallel_tool_calls"] =
                json!(u.wire == Wire::ChatCompletions && request.parallel());
        }
    }
    if u.wire == Wire::Messages && !own.is_empty() {
        // Some models refuse a thought when anything before it has changed, for
        // example an older result. The provider leaves such a thought out.
        body["thinking"] = json!({"type":"adaptive",
            "block_binding":{"prefix_mismatch_behavior":"drop_block"}});
    }
    if streaming && !work && u.wire == Wire::ChatCompletions {
        body["stream"] = json!(true);
        body["stream_options"] = json!({"include_usage":true});
    }
    packet(r, u, body)
}

pub(super) fn packet(r: &Route, u: &Upstream, mut body: Value) -> Result<Vec<u8>> {
    if let Some(effort) = &r.effort {
        // The route decides. A supervised client keeps its other wishes.
        match body.get_mut("reasoning").and_then(Value::as_object_mut) {
            Some(wishes) => {
                wishes.insert("effort".into(), json!(effort));
            }
            None => body["reasoning"] = json!({"effort":effort}),
        }
    }
    if u.openrouter() {
        let provider = r.provider.as_ref().ok_or("provider-required")?;
        body["provider"] = json!({
            "order":[provider.slug],"only":[provider.slug],"allow_fallbacks":false,
            "require_parameters":true,"data_collection":"deny","zdr":true,
            "max_price":{"prompt":r.prompt_micros_per_million as f64/1e6,
                "completion":r.completion_micros_per_million as f64/1e6,"request":0},
        });
    }
    serde_json::to_vec(&body).map_err(|_| "cannot-encode".into())
}

#[derive(Deserialize)]
struct Report {
    usage: Usage,
    model: Option<String>,
    provider: Option<String>,
}
#[derive(Deserialize)]
pub(super) struct Usage {
    prompt_tokens: Option<i64>,
    completion_tokens: Option<i64>,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    total_tokens: Option<i64>,
    cache_creation_input_tokens: Option<i64>,
    cache_read_input_tokens: Option<i64>,
    cost: Option<f64>,
    // Any value may stand in these two. They cannot make the bill invalid.
    completion_tokens_details: Option<Value>,
    output_tokens_details: Option<Value>,
}

impl Usage {
    /// The part of the output that the model spent on thinking, if the
    /// provider counts it.
    pub(super) fn thinking(&self) -> Option<i64> {
        [&self.completion_tokens_details, &self.output_tokens_details]
            .into_iter()
            .flatten()
            .find_map(|details| {
                // The second name is the one of Messages.
                let count = details.get("reasoning_tokens");
                count.or_else(|| details.get("thinking_tokens"))?.as_i64()
            })
    }
}

pub(super) fn bill(u: &Usage, r: &Route, upstream: &Upstream) -> Option<Bill> {
    let (mut input, mut output) = match upstream.wire {
        Wire::ChatCompletions => (u.prompt_tokens?, u.completion_tokens?),
        _ => (u.input_tokens?, u.output_tokens?),
    };
    if input < 0 || output < 0 {
        return None;
    }
    if upstream.wire == Wire::Messages {
        for extra in [u.cache_creation_input_tokens, u.cache_read_input_tokens]
            .into_iter()
            .flatten()
        {
            if extra < 0 {
                return None;
            }
            input = input.checked_add(extra)?;
        }
    }
    if let Some(total) = u.total_tokens {
        if total < input.checked_add(output)? {
            return None;
        }
        output = output.max(total - input);
    }
    if input == 0 || output > r.output || input > r.context - output {
        return None;
    }
    let units = match u.cost {
        Some(cost) if cost.is_finite() && cost >= 0.0 => (cost * 1e6).ceil() as i64,
        None if !upstream.openrouter() => r.cost(input, output).ok()?,
        _ => return None,
    };
    let thinking = u.thinking().filter(|count| (0..=output).contains(count));
    if let Some(thinking) = thinking {
        // Numbers alone. A caller finds its call by the input and output.
        let _ = writeln!(
            std::io::stdout(),
            "usage {} input {input} output {output} thinking {thinking}",
            r.alias
        );
    }
    Some(Bill {
        input,
        output,
        units,
        thinking,
    })
}

#[derive(Deserialize)]
struct Chat {
    choices: Vec<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    index: Option<u32>,
    finish_reason: String,
    message: Message,
}
#[derive(Deserialize)]
struct Message {
    role: String,
    content: Option<String>,
    tool_calls: Option<Vec<FunctionCall>>,
    refusal: Option<String>,
}
#[derive(Deserialize)]
struct FunctionCall {
    id: String,
    index: Option<usize>,
    #[serde(rename = "type")]
    kind: String,
    function: Function,
}
#[derive(Deserialize)]
struct Function {
    name: String,
    arguments: String,
}

struct UniqueFields;
impl<'de> Visitor<'de> for UniqueFields {
    type Value = Fields;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("one result per field")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Fields, A::Error> {
        let mut values = Fields::new();
        while let Some((name, value)) = map.next_entry::<String, Given>()? {
            if values.insert(name, value).is_some() {
                return Err(A::Error::custom("duplicate-field"));
            }
        }
        Ok(values)
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn function(
    id: String,
    name: String,
    args: &str,
) -> std::result::Result<Content, Reading> {
    function_with_extras(id, name, args, &[])
}

pub(super) fn function_with_extras(
    id: String,
    name: String,
    args: &str,
    extras: &[ExtraTool],
) -> std::result::Result<Content, Reading> {
    let tool = Tool::ALL.into_iter().find(|tool| tool.name() == name);
    let is_extra = tool.is_none() && name != "finish" && extras.iter().any(|t| t.name == name);
    if tool.is_none() && name != "finish" && !is_extra {
        return Err(Reading::Unknown);
    }
    if !args.trim_start().starts_with('{') {
        return Err(Reading::Broken);
    }
    let broken = |e: serde_json::Error| match e.is_data() {
        true => Reading::Unfit,
        false => Reading::Broken,
    };
    let mut decoder = serde_json::Deserializer::from_str(args);
    if is_extra {
        let obj = Box::<serde_json::value::RawValue>::deserialize(&mut decoder).map_err(broken)?;
        decoder.end().map_err(broken)?;
        return Ok(Content::ExtraCall {
            id,
            name,
            arguments: obj.get().to_owned(),
        });
    }
    let Some(tool) = tool else {
        let fields = serde::Deserializer::deserialize_map(&mut decoder, UniqueFields);
        let fields = fields.map_err(broken)?;
        decoder.end().map_err(broken)?;
        return Ok(Content::Finish { id, fields });
    };
    let obj = Box::<serde_json::value::RawValue>::deserialize(&mut decoder).map_err(broken)?;
    decoder.end().map_err(broken)?;
    let raw = format!(r#"{{"{}":{}}}"#, tool.name(), obj.get());
    let action: Action = serde_json::from_str(&raw).map_err(broken)?;
    Ok(Content::Call(Call { id, action }))
}

// A stream index must never cause unbounded allocation. The Spec refuses a
// group long before this, and says so with the number of its calls. Admission
// of the complete typed batch and all its grants belongs to NativeSession.
pub(super) const MAX_CALLS: usize = 64;

/// One call, or a group of reads, or the rule that they break. Text beside
/// them is a remark of the model. It never becomes a part of the action or the
/// approval. The model gets it back with its thoughts.
#[allow(dead_code)]
pub(super) fn functions(calls: Vec<(String, String, String)>, parallel: bool) -> Option<Content> {
    functions_with_extras(calls, parallel, &[])
}

pub(super) fn functions_with_extras(
    calls: Vec<(String, String, String)>,
    parallel: bool,
    extras: &[ExtraTool],
) -> Option<Content> {
    let calls: Vec<_> = calls
        .into_iter()
        .map(|(id, name, args)| (name.clone(), function_with_extras(id, name, &args, extras)))
        .collect();
    if calls.len() == 1 && matches!(calls[0].1, Ok(Content::ExtraCall { .. })) {
        return calls.into_iter().next().and_then(|(_, call)| call.ok());
    }
    if let Some(why) = misfit(&calls, parallel).ok()? {
        return Some(Content::Unfit(why));
    }
    let mut calls: Vec<_> = calls
        .into_iter()
        .filter_map(|(_, call)| call.ok())
        .collect();
    if calls.len() == 1 {
        return calls.pop();
    }
    let reads = calls.into_iter().map(|content| match content {
        Content::Call(call) => Some(call),
        _ => None,
    });
    Content::reads(reads.collect::<Option<_>>()?)
}

/// The text of a reply that ended at the output limit. That can be in the
/// middle of the private key.
pub(super) fn cut(mut text: String, u: &Upstream) -> Content {
    text.truncate(super::stream::clear(&text, u));
    Content::Cut(text)
}

fn chat(
    bytes: &[u8],
    parallel: bool,
    extras: &[ExtraTool],
    remark: &mut String,
) -> Option<Content> {
    let response: Chat = serde_json::from_slice(bytes).ok()?;
    let [choice]: [Choice; 1] = response.choices.try_into().ok()?;
    let m = choice.message;
    if choice.index.is_some_and(|i| i != 0) || m.role != "assistant" || m.refusal.is_some() {
        return None;
    }
    let calls = m.tool_calls.unwrap_or_default();
    match choice.finish_reason.as_str() {
        "stop" if calls.is_empty() => Some(Content::Answer(m.content?)),
        "length" if calls.is_empty() => Some(Content::Cut(m.content.unwrap_or_default())),
        "tool_calls" => {
            if calls.len() > MAX_CALLS {
                return None;
            }
            let mut list = Vec::with_capacity(calls.len());
            for (index, call) in calls.into_iter().enumerate() {
                if call.kind != "function" || call.index.is_some_and(|i| i != index) {
                    return None;
                }
                list.push((call.id, call.function.name, call.function.arguments));
            }
            *remark = m.content.unwrap_or_default();
            functions_with_extras(list, parallel, extras)
        }
        _ => None,
    }
}

#[derive(Deserialize)]
struct Responses {
    status: String,
    incomplete_details: Option<Incomplete>,
    output: Vec<Output>,
}
#[derive(Deserialize)]
struct Incomplete {
    reason: String,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Output {
    Message {
        role: String,
        content: Vec<Text>,
    },
    FunctionCall {
        call_id: String,
        name: String,
        arguments: String,
    },
    Reasoning,
}
#[derive(Deserialize)]
struct Text {
    #[serde(rename = "type")]
    kind: String,
    text: String,
}

fn responses(bytes: &[u8], extras: &[ExtraTool], remark: &mut String) -> Option<Content> {
    let response: Responses = serde_json::from_slice(bytes).ok()?;
    let end = response.incomplete_details.map(|why| why.reason);
    let cut = match (response.status.as_str(), end.as_deref()) {
        ("completed", _) => false,
        ("incomplete", Some("max_output_tokens")) => true,
        _ => return None,
    };
    let mut texts = Vec::new();
    let mut calls = Vec::new();
    for item in response.output {
        match item {
            Output::Reasoning => {}
            Output::Message { role, content }
                if role == "assistant" && content.iter().all(|c| c.kind == "output_text") =>
            {
                texts.push(content.into_iter().map(|c| c.text).collect::<String>());
            }
            Output::Message { .. } => return None,
            Output::FunctionCall {
                call_id,
                name,
                arguments,
            } => calls.push((call_id, name, arguments)),
        }
    }
    if cut {
        return calls.is_empty().then(|| Content::Cut(texts.concat()));
    }
    if calls.is_empty() {
        let [text] = <[String; 1]>::try_from(texts).ok()?;
        return Some(Content::Answer(text));
    }
    *remark = texts.concat();
    functions_with_extras(calls, false, extras)
}

#[derive(Deserialize)]
struct Messages {
    role: String,
    stop_reason: String,
    content: Vec<Block>,
}
#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
    name: Option<String>,
    input: Option<Box<serde_json::value::RawValue>>,
    text: Option<String>,
}
fn messages(bytes: &[u8], extras: &[ExtraTool], remark: &mut String) -> Option<Content> {
    let mut response: Messages = serde_json::from_slice(bytes).ok()?;
    if response.role != "assistant" {
        return None;
    }
    response.content.retain(|b| !thinks(&b.kind));
    match response.stop_reason.as_str() {
        end @ ("end_turn" | "max_tokens") if response.content.iter().all(|b| b.kind == "text") => {
            let texts = response.content.into_iter().map(|b| b.text);
            let text = texts.collect::<Option<String>>()?;
            Some(match end {
                "end_turn" => Content::Answer(text),
                _ => Content::Cut(text),
            })
        }
        "tool_use" => {
            let mut calls = Vec::new();
            for b in response.content {
                match b.kind.as_str() {
                    "text" => remark.push_str(&b.text?),
                    "tool_use" => calls.push((b.id?, b.name?, b.input?.get().to_owned())),
                    _ => return None,
                }
            }
            functions_with_extras(calls, false, extras)
        }
        _ => None,
    }
}

/// The block or item of a thought on the wires that have one.
fn thinks(kind: &str) -> bool {
    matches!(kind, "thinking" | "redacted_thinking" | "reasoning")
}

/// The fields of a chat message that go back beside its calls.
const WORDS: [&str; 4] = [
    "content",
    "reasoning",
    "reasoning_content",
    "reasoning_details",
];

/// What a chat message says beside its calls. None without a thought.
pub(super) fn words(mut message: Value) -> Option<Value> {
    let fields = message.as_object_mut()?;
    fields.retain(|name, value| match value {
        Value::String(text) => WORDS.contains(&name.as_str()) && !text.trim().is_empty(),
        Value::Array(list) => name == "reasoning_details" && !list.is_empty(),
        _ => false,
    });
    // Both plain fields only repeat the details. A provider wants one form.
    if fields.contains_key("reasoning_details") {
        fields.retain(|name, _| matches!(name.as_str(), "content" | "reasoning_details"));
    }
    fields
        .keys()
        .any(|name| name != "content")
        .then_some(message)
}

/// All that a reply holds beside its calls, in its order and as its provider
/// sent it. None without a thought that the provider can read again.
fn said(wire: Wire, bytes: &[u8]) -> Option<Value> {
    let mut reply: Value = serde_json::from_slice(bytes).ok()?;
    let (list, call) = match wire {
        Wire::ChatCompletions => return words(reply.pointer_mut("/choices/0/message")?.take()),
        Wire::Responses => ("output", "function_call"),
        Wire::Messages => ("content", "tool_use"),
    };
    let mut items = reply.get_mut(list)?.as_array_mut().map(std::mem::take)?;
    // A provider sends an empty text and does not take it back.
    let blank = |item: &Value| item["text"].as_str().is_some_and(|s| s.trim().is_empty());
    items.retain(|item| item["type"] != call && !blank(item));
    let mut thoughts = items
        .iter()
        .filter(|item| item["type"].as_str().is_some_and(thinks))
        .peekable();
    thoughts.peek()?;
    // The provider stores no reply, so an item of the Responses wire has to
    // bring its own text.
    let whole = |item: &Value| {
        wire == Wire::Messages
            || item["encrypted_content"].is_string()
            || item["content"].as_array().is_some_and(|c| !c.is_empty())
    };
    thoughts.all(whole).then_some(Value::Array(items))
}

/// Whether the credential stands in a thought, also behind escaped letters.
pub(super) fn leaks(u: &Upstream, said: &Value) -> bool {
    let mut words = Zeroizing::new(String::new());
    collect_strings(said, &mut words);
    u.private_in(&words)
}

/// The thoughts that go to the client beside this content.
pub(super) fn thoughts(
    r: &Route,
    u: &Upstream,
    content: &Content,
    said: impl FnOnce() -> Option<Value>,
) -> Option<Box<Thoughts>> {
    let call = match content {
        Content::Call(call) => call,
        Content::Reads(calls) => calls.first()?,
        _ => return None,
    };
    Some(Box::new(Thoughts {
        call: call.id.clone(),
        upstream: u.name.clone(),
        model: r.model.clone(),
        said: said()?,
    }))
}

pub(super) fn matches_route(
    r: &Route,
    u: &Upstream,
    model: Option<&str>,
    provider: Option<&str>,
) -> bool {
    let model_ok = model.is_some_and(|id| {
        id == r.model
            || id.strip_prefix(&r.model).is_some_and(|suffix| {
                suffix.len() == 11
                    && suffix.starts_with('-')
                    && suffix[1..].bytes().all(|c| c.is_ascii_digit() || c == b'-')
            })
    });
    let pinned = !u.openrouter()
        || r.provider
            .as_ref()
            .is_some_and(|p| Some(p.name.as_str()) == provider);
    model_ok && pinned
}

/// The settled reply, and the text that the model wrote beside its call.
#[cfg_attr(not(test), allow(dead_code))]
pub fn decode(r: &Route, u: &Upstream, bytes: &[u8], parallel: bool) -> (Response, String) {
    decode_with_extras(r, u, bytes, parallel, &[])
}

pub fn decode_with_extras(
    r: &Route,
    u: &Upstream,
    bytes: &[u8],
    parallel: bool,
    extras: &[ExtraTool],
) -> (Response, String) {
    let mut remark = String::new();
    let response = settled(r, u, bytes, parallel, extras, &mut remark);
    if remark.trim().is_empty()
        || matches!(
            response,
            Response::Uncertain(_)
                | Response::Billed {
                    content: Content::Invalid | Content::Unfit(_),
                    ..
                }
        )
    {
        remark.clear();
    }
    (response, remark)
}

fn settled(
    r: &Route,
    u: &Upstream,
    bytes: &[u8],
    parallel: bool,
    extras: &[ExtraTool],
    remark: &mut String,
) -> Response {
    let Ok(report) = serde_json::from_slice::<Report>(bytes) else {
        return Response::Uncertain("missing-usage".into());
    };
    let Some(bill) = bill(&report.usage, r, u) else {
        return Response::Uncertain("invalid-usage".into());
    };
    let content = if matches_route(r, u, report.model.as_deref(), report.provider.as_deref()) {
        match u.wire {
            Wire::ChatCompletions => chat(bytes, parallel, extras, remark),
            Wire::Messages => messages(bytes, extras, remark),
            Wire::Responses => responses(bytes, extras, remark),
        }
    } else {
        None
    };
    let content = match content {
        Some(Content::Answer(answer)) if !answer.trim().is_empty() => Content::Answer(answer),
        Some(Content::Call(c)) => Content::Call(c),
        Some(Content::Reads(calls)) => Content::Reads(calls),
        Some(Content::ExtraCall {
            id,
            name,
            arguments,
        }) => Content::ExtraCall {
            id,
            name,
            arguments,
        },
        Some(Content::Finish { id, fields }) => Content::Finish { id, fields },
        Some(Content::Unfit(why)) => Content::Unfit(why),
        Some(Content::Cut(text)) => cut(text, u),
        _ => Content::Invalid,
    };
    let thoughts = thoughts(r, u, &content, || said(u.wire, bytes));
    Response::Billed {
        bill,
        content,
        thoughts,
    }
}
