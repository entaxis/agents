//! The supervisor selects an alias. Clients can request only their own
//! API, without forwarding a URL, authentication, or a routing override.
use super::{Config, Route, Upstream, Wire, stream, wire};
use agents_runtime::native::{Result, protocol::*};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn routes(config: &Config) -> Vec<RouteInfo> {
    config
        .routes
        .iter()
        .map(|r| {
            let has = |wire| {
                config
                    .upstreams
                    .iter()
                    .any(|u| r.upstreams.contains(&u.name) && u.wire == wire)
            };
            RouteInfo {
                alias: r.alias.clone(),
                codex: has(Wire::Responses),
                claude: has(Wire::Messages),
            }
        })
        .collect()
}

pub(super) fn incompatible(config: &Config, path: &str) -> Result<Vec<String>> {
    let required = match path {
        "/v1/responses" => Wire::Responses,
        "/v1/messages" => Wire::Messages,
        _ => return Err("unsupported-wire".into()),
    };
    Ok(config
        .upstreams
        .iter()
        .filter(|u| u.wire != required)
        .map(|u| u.name.clone())
        .collect())
}

pub(super) fn encode(
    route: &Route,
    upstream: &Upstream,
    request: &RelayRequest,
    quote: &Quote,
) -> Result<Vec<u8>> {
    #[derive(Deserialize)]
    struct Header {
        model: String,
        stream: Option<bool>,
    }
    let raw = request.body.get();
    let header: Header = serde_json::from_str(raw).map_err(|_| "invalid-model")?;
    let mut body: Value = serde_json::from_str(raw).map_err(|_| "invalid-request")?;
    let fields = body.as_object_mut().ok_or("invalid-request")?;
    let (keys, limit) = match upstream.wire {
        Wire::Responses if request.path == "/v1/responses" => (
            &[
                "input",
                "instructions",
                "tools",
                "tool_choice",
                "parallel_tool_calls",
                "reasoning",
                "text",
                "include",
                "max_output_tokens",
            ][..],
            "max_output_tokens",
        ),
        Wire::Messages if request.path == "/v1/messages" => (
            &[
                "messages",
                "system",
                "tools",
                "tool_choice",
                "thinking",
                "temperature",
                "stop_sequences",
                "max_tokens",
            ][..],
            "max_tokens",
        ),
        _ => return Err("unsupported-wire".into()),
    };
    fields.retain(|name, _| keys.contains(&name.as_str()));
    if let Some(tools) = fields.get_mut("tools") {
        let tools = tools.as_array_mut().ok_or("invalid-tools")?;
        if upstream.wire == Wire::Responses {
            // Codex advertises interactive namespaces even in an ephemeral
            // read-only thread. The terminal has no handler for them.
            tools.retain(|tool| tool["type"] != "namespace");
        }
        for tool in tools {
            // Hosted search, MCP, computer use and other server-side
            // effects are outside the supervised workspace grant.
            if !matches!(
                (upstream.wire, tool.get("type").and_then(Value::as_str)),
                (Wire::Responses, Some("function" | "custom"))
                    | (Wire::Messages, None | Some("custom"))
            ) || !tool["name"].is_string()
                || tool.get("model").is_some()
            {
                return Err("unsupported-tool".into());
            }
        }
    }
    let limit_value = match fields.get(limit) {
        Some(n) => n
            .as_i64()
            .filter(|n| *n > 0)
            .ok_or("invalid-output")?
            .min(route.output),
        None => route.output,
    };
    fields.insert(limit.into(), json!(limit_value));
    fields.insert("model".into(), json!(route.model));
    fields.insert("stream".into(), json!(header.stream.unwrap_or(false)));
    if upstream.wire == Wire::Responses {
        fields.insert("store".into(), json!(false));
    }
    let data = wire::packet(route, upstream, body)?;
    request.admit(quote, &header.model, data.len().max(raw.len()))?;
    Ok(data)
}

fn check_model(route: &Route, upstream: &Upstream, response: &Value) -> Result<()> {
    if !wire::matches_route(
        route,
        upstream,
        response["model"].as_str(),
        response["provider"].as_str(),
    ) {
        return Err("unrequested-model".into());
    }
    Ok(())
}

pub(super) fn decode(
    route: &Route,
    upstream: &Upstream,
    reader: impl std::io::Read,
    streaming: bool,
    mut send: impl FnMut(String) -> Result<()>,
) -> Result<Response> {
    let mut body = String::new();
    let mut usage = Value::Null;
    let mut done = false;
    let mut final_usage = false;
    let mut decoded = String::new();
    let mut parts = String::new();
    // Tool arguments are JSON in a string: whole ones, and pieces. Each stands
    // with the place of its call in the reply.
    let mut whole = Vec::new();
    let mut pieces = BTreeMap::<_, String>::new();
    // Whether the reply says that it ended at its output limit.
    let mut cut = false;
    let mut preview = stream::Preview::default();
    if streaming {
        stream::events(reader, |data| {
            if data == "[DONE]" && done {
                return Ok(());
            }
            let mut item: Value = serde_json::from_str(data).map_err(|_| "invalid-event")?;
            let ty = item["type"]
                .as_str()
                .ok_or("missing-event-type")?
                .to_owned();
            if done
                || !ty
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_'))
            {
                return Err("invalid-event".into());
            }
            match (upstream.wire, ty.as_str()) {
                // Without its usage a cut reply cannot be settled.
                (Wire::Responses, "response.completed" | "response.incomplete")
                    if ty == "response.completed"
                        || at_limit(&item["response"]) && item["response"]["usage"].is_object() =>
                {
                    cut = ty == "response.incomplete";
                    let response = &mut item["response"];
                    check_model(route, upstream, response)?;
                    response["model"] = json!(route.alias);
                    usage = response["usage"].clone();
                    done = true;
                }
                (Wire::Responses, _) if ty.starts_with("response.") => {
                    if let Some(response) = item.get_mut("response") {
                        check_model(route, upstream, response)?;
                        response["model"] = json!(route.alias);
                    }
                    if let Some(delta) = item["delta"].as_str() {
                        parts.push_str(delta);
                        if ty == "response.output_text.delta" {
                            preview.push(delta, upstream, &mut send)?;
                        } else if ty == "response.function_call_arguments.delta" {
                            let call = item["output_index"].as_u64();
                            pieces.entry(call).or_default().push_str(delta);
                        }
                    }
                }
                (Wire::Messages, "message_start") if usage.is_null() => {
                    let message = &mut item["message"];
                    check_model(route, upstream, message)?;
                    message["model"] = json!(route.alias);
                    usage = message["usage"].clone();
                }
                (Wire::Messages, "message_delta") if usage.is_object() && !final_usage => {
                    let delta = item["usage"].as_object().ok_or("missing-usage")?;
                    for (key, value) in delta {
                        if !value.is_null() {
                            usage[key] = value.clone();
                        }
                    }
                    final_usage = delta.get("output_tokens").is_some_and(Value::is_i64);
                    cut |= item["delta"]["stop_reason"] == "max_tokens";
                }
                (Wire::Messages, "message_stop") if final_usage => done = true,
                (
                    Wire::Messages,
                    "ping" | "content_block_start" | "content_block_delta" | "content_block_stop",
                ) => {
                    for key in ["text", "partial_json", "thinking"] {
                        if let Some(delta) = item["delta"][key].as_str() {
                            parts.push_str(delta);
                        }
                    }
                    let piece = item["delta"]["partial_json"].as_str();
                    if piece.is_some() || item["content_block"]["type"] == "tool_use" {
                        let call = item["index"].as_u64();
                        let text = pieces.entry(call).or_default();
                        text.push_str(piece.unwrap_or_default());
                    }
                    if ty == "content_block_delta"
                        && item["delta"]["type"] == "text_delta"
                        && let Some(delta) = item["delta"]["text"].as_str()
                    {
                        preview.push(delta, upstream, &mut send)?;
                    }
                }
                _ => return Err("unsupported-event".into()),
            }
            collect_strings(&item, &mut decoded);
            whole.extend(arguments(&item));
            body.push_str(&format!("event: {ty}\ndata: {item}\n\n"));
            Ok(())
        })?;
        if !done {
            return Err("incomplete-stream".into());
        }
    } else {
        let mut item: Value = serde_json::from_reader(reader).map_err(|_| "invalid-reply")?;
        check_model(route, upstream, &item)?;
        item["model"] = json!(route.alias);
        usage = item["usage"].clone();
        collect_strings(&item, &mut decoded);
        whole.extend(arguments(&item));
        cut = at_limit(&item);
        body = item.to_string();
    }
    whole.extend(pieces);
    let last = whole.iter().map(|(call, _)| *call).max();
    // An empty text belongs to a call that takes nothing or has only begun.
    for (call, text) in whole.iter().filter(|(_, text)| !text.is_empty()) {
        let unfinished = cut && Some(*call) == last;
        decoded.push_str(&strings(text, unfinished).ok_or("invalid-arguments")?);
    }
    if [&parts, &decoded, &body]
        .iter()
        .any(|v| upstream.private_in(v))
    {
        return Err("private-provider-reply".into());
    }
    let usage = serde_json::from_value(usage).map_err(|_| "missing-usage")?;
    let bill = wire::bill(&usage, route, upstream).ok_or("invalid-usage")?;
    if bill.units > route.cost(route.context, route.output)? {
        return Err("unbounded-charge".into());
    }
    preview.finish(send)?;
    Ok(Response::Relayed {
        bill,
        body,
        streaming,
    })
}

/// Whether a Responses reply says that it ended at its output limit.
fn at_limit(response: &Value) -> bool {
    response["incomplete_details"]["reason"] == "max_output_tokens"
}

/// The arguments of each function call that an event or a reply holds as one
/// text, with the place of the call. A custom call holds plain text instead.
fn arguments(item: &Value) -> impl Iterator<Item = (Option<u64>, String)> {
    let output = [&item["output"], &item["response"]["output"]];
    let output = output.into_iter().filter_map(Value::as_array);
    let calls = output.flat_map(|calls| (0..).map(Some).zip(calls));
    let place = item["output_index"].as_u64();
    calls
        .chain([(place, item), (place, &item["item"])])
        .filter(|(_, call)| {
            matches!(
                call["type"].as_str(),
                Some("function_call" | "response.function_call_arguments.done")
            )
        })
        .filter_map(|(place, call)| Some((place, call["arguments"].as_str()?.to_owned())))
}

/// Every name and string of a JSON text as its reader decodes them, also
/// under a repeated name. An unfinished text can stop anywhere, but what it
/// holds must be the start of JSON.
fn strings(mut text: &str, unfinished: bool) -> Option<String> {
    let ends_early = |text: &str| {
        let read = serde_json::from_str::<IgnoredAny>(text);
        read.is_err_and(|e| e.is_eof())
    };
    // After a sign or a decimal point the reader wants a digit first.
    let started = unfinished && (ends_early(text) || ends_early(&format!("{text}0")));
    if !started {
        serde_json::from_str::<IgnoredAny>(text).ok()?;
    }
    let mut out = String::new();
    while let Some(start) = text.find('"') {
        text = &text[start..];
        let mut next = serde_json::Deserializer::from_str(text).into_iter::<String>();
        let Some(Ok(string)) = next.next() else {
            return open_string(text).filter(|_| started).map(|end| out + &end);
        };
        out.push_str(&string);
        out.push('\n');
        text = &text[next.byte_offset()..];
    }
    Some(out)
}

/// A string without its end, up to the last escape that is complete. At most
/// 11 letters go: a surrogate pair without its last digit.
fn open_string(text: &str) -> Option<String> {
    (0..12).find_map(|n| {
        let (head, escape) = text.split_at_checked(text.len().checked_sub(n)?)?;
        let second = escape.get(6..).unwrap_or_default();
        if !(second.is_empty() || second == "\\" || second.starts_with("\\u")) {
            return None;
        }
        serde_json::from_str(&format!("{head}\"")).ok()
    })
}

pub(super) fn collect_strings(item: &Value, out: &mut String) {
    match item {
        Value::Array(values) => values.iter().for_each(|v| collect_strings(v, out)),
        Value::Object(object) => object.iter().for_each(|(key, v)| {
            out.push_str(key);
            collect_strings(v, out)
        }),
        Value::String(s) => out.push_str(s),
        _ => (),
    }
}
