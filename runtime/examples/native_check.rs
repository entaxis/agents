//! Host integration check. A loopback-only HTTP fixture drives the installed
//! Linux executables, tool sandboxes and transient user units. No live key.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const SAMPLE: &str = "blue-sand-947";
/// Stands in the task and in a call. No line of a record may hold it.
const PLANTED: &str = "planted-text-5521";
/// The model of `record` thinks this before each call and gets it back.
const THOUGHT: &str = "mulled-over-5521";
const MODELS: &[&str] = &[
    "chat",
    "messages",
    "responses",
    "fallback",
    "work",
    "review",
    "invalid",
    "narrow",
    "deny",
    "missing",
    "history",
    "listing",
    "approval",
    "large",
    "reader",
    "crowd",
    "parallel",
    "hold",
    "again",
    "usage",
    "preview",
    "record",
    "last",
    "stuck",
    "mixed",
    "garbled",
    "cut",
    "broken",
];

struct Service(Child);
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn request(stream: &TcpStream) -> (String, Value) {
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let path = line.split_whitespace().nth(1).unwrap().to_string();
    let mut len = None;
    loop {
        line.clear();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        let (key, value) = line.trim().split_once(':').unwrap();
        assert!(!matches!(
            key.to_lowercase().as_str(),
            "authorization" | "x-api-key"
        ));
        if key.eq_ignore_ascii_case("content-length") {
            len = Some(value.trim().parse::<usize>().unwrap());
        }
    }
    let body: Value = serde_json::from_reader(reader.take(len.unwrap() as u64)).unwrap();
    RANGED.fetch_or(ranged(&body), Ordering::Relaxed);
    (path, body)
}

fn send(stream: &mut TcpStream, status: &str, body: Value) {
    let data = body.to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{data}",
        data.len()
    );
}

/// A gateway from before `offset` could be left out makes the model name it.
static RANGED: AtomicBool = AtomicBool::new(false);

fn ranged(body: &Value) -> bool {
    body["tools"].as_array().into_iter().flatten().any(|tool| {
        ["/function/parameters", "/parameters", "/input_schema"]
            .iter()
            .filter_map(|at| tool.pointer(at)?["required"].as_array())
            .any(|names| names.contains(&json!("offset")))
    })
}

fn tool(id: &str, name: &str, mut args: Value) -> Value {
    if name == "read_file" && args["offset"].is_null() && RANGED.load(Ordering::Relaxed) {
        args["offset"] = json!(0);
        args["limit"] = json!(1000);
    }
    json!({"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}})
}

/// The dialogue, and the note of the client that stands behind it.
fn noted(items: &Value) -> (&[Value], Option<&str>) {
    let items = items.as_array().unwrap();
    let last = items.last().unwrap();
    match last["content"].as_str() {
        Some(note) if last["role"] == "user" && note.starts_with("[Note: ") => {
            (&items[..items.len() - 1], Some(note))
        }
        _ => (&items[..], None),
    }
}

const LARGE_LINE: &str = "sample-line \"café\" \\ 文档\n";

// The search and the read have no room together on this route. The older one
// becomes a line, and the read after it comes whole. No call loses its result.
fn large_reads(messages: &[Value]) -> (&'static str, Value, &'static str) {
    let calls = [
        tool("design", "list_files", json!({"path":"design"})),
        tool("find", "search", json!({"path":".","query":"sample-line"})),
        tool(
            "read",
            "read_file",
            json!({"path":"design/README.md","offset":0,"limit":800}),
        ),
        tool("spec", "list_files", json!({"path":"spec"})),
    ];
    if messages.last().unwrap()["role"] == "user" {
        return ("tools", json!({"tool_calls": calls}), "tool_calls");
    }
    let history = &messages[messages.len() - 5..];
    assert_eq!(history[0]["tool_calls"], json!(calls));
    let outputs = [0, 1, 2, 3].map(|i| {
        assert_eq!(history[i + 1]["tool_call_id"], calls[i]["id"]);
        let result: Value =
            serde_json::from_str(history[i + 1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(result["ok"], true);
        result["output"].as_str().unwrap().to_owned()
    });
    assert!(outputs[0].contains("design/README.md"));
    let line = &outputs[1];
    assert!(
        line.starts_with("[Removed to save room: search ., "),
        "{line}"
    );
    assert!(!line.contains("sample-line"));
    assert_eq!(
        outputs[2],
        format!(
            "[lines 1 to 400 of 400]\n{}",
            LARGE_LINE.repeat(400).trim_end()
        )
    );
    assert!(outputs[3].contains("spec/file.spec"));
    ("reply", json!({"content":"Four results received"}), "stop")
}

/// A file with this many lines of 64 bytes.
fn numbered(i: usize, lines: usize) -> String {
    format!("file {i:03} {}\n", "x".repeat(54)).repeat(lines)
}

/// Lines `from` to `to` of a file, as a read returns them.
fn lines(i: usize, from: usize, to: usize, all: usize) -> String {
    let rest = if to < all {
        format!(". The rest starts at offset {to}")
    } else {
        String::new()
    };
    format!(
        "[lines {from} to {to} of {all}{rest}]\n{}",
        numbered(i, to + 1 - from).trim_end()
    )
}

/// The lines of file `i` in the chat with eight reads at once: up to 7.5 KiB.
fn length(i: usize) -> usize {
    (1 + i * 7 % 30) * 4
}

/// A chat that only reads: its route, its rounds, and the reads of a round,
/// each with the text that it returns.
fn plan(model: &str) -> (usize, usize) {
    match model {
        "reader" => (65536, 40),
        _ => (262_144, 45),
    }
}

fn reads(model: &str, round: usize) -> Vec<(Value, String)> {
    if model == "reader" {
        let path = format!("{round}.txt");
        return vec![(json!({"path":path}), lines(round, 1, 256, 256))];
    }
    // A model that has to name a range asks for the same file four times.
    let ranges = [(0, 56), (0, 20), (10, 1), (20, 24)];
    if round == 0 {
        let parts = ["AGENTS.md", "README.md"].map(|path| {
            ranges.map(|(offset, limit)| {
                (
                    json!({"path":path,"offset":offset,"limit":limit}),
                    lines(0, offset + 1, offset + limit, 126),
                )
            })
        });
        return parts.into_iter().flatten().collect();
    }
    (8 * round..8 * round + 8)
        .map(|i| {
            (
                json!({"path":format!("{i}.txt"),"offset":0,"limit":1000}),
                lines(i, 1, length(i), length(i)),
            )
        })
        .collect()
}

/// Read all files, round after round, and answer after the last. Each request
/// holds the newest results whole and one line for every other.
fn reader(body: &Value) -> Value {
    let model = body["model"].as_str().unwrap();
    let (context, rounds) = plan(model);
    assert!(body.to_string().len() <= context - 8192 - 1024);
    let messages = body["messages"].as_array().unwrap();
    let results = messages
        .iter()
        .filter(|message| message["role"] == "tool")
        .map(|message| {
            let result: Value = serde_json::from_str(message["content"].as_str().unwrap()).unwrap();
            result["output"].as_str().unwrap().to_owned()
        })
        .collect::<Vec<_>>();
    let size = reads(model, 0).len();
    let gone = body
        .to_string()
        .split_once("Rounds removed: ")
        .map_or(0, |(_, rest)| {
            size * rest.split('.').next().unwrap().parse::<usize>().unwrap()
        });
    let read = gone + results.len();
    let round = read / size;
    let asked = (0..round).flat_map(|n| reads(model, n)).collect::<Vec<_>>();
    let whole = (gone..read)
        .rev()
        .take_while(|i| results[*i - gone] == asked[*i].1)
        .count();
    assert!(whole >= read.min(size.max(2)), "{whole} of {read}");
    for (i, result) in (gone..read - whole).zip(&results) {
        // A result that is no longer than its line keeps its text.
        if *result == asked[i].1 && result.len() < 160 {
            continue;
        }
        let path = asked[i].0["path"].as_str().unwrap();
        let line = format!("[Removed to save room: read_file {path}, lines ");
        assert!(
            result.starts_with(&line) && !result.contains('\n'),
            "{result}"
        );
    }
    let (reason, message) = if round < rounds {
        let calls = reads(model, round)
            .into_iter()
            .enumerate()
            .map(|(i, (args, _))| tool(&format!("read{}", read + i), "read_file", args))
            .collect::<Vec<_>>();
        (
            "tool_calls",
            json!({"role":"assistant","content":null,"tool_calls":calls}),
        )
    } else {
        (
            "stop",
            json!({"role":"assistant","content":"All files read"}),
        )
    };
    json!({"model":model,"usage":{"prompt_tokens":91,"completion_tokens":9,"total_tokens":100},
        "choices":[{"finish_reason":reason,"message":message}]})
}

// One bill for the reads, then one follow-up carrying all results.
// OpenRouter repeats the finish choice on its final usage chunk.
fn listing(stream: &mut TcpStream, body: &Value) {
    let model = body["model"].as_str().unwrap();
    let streaming = model != "parallel";
    assert_eq!(body["stream"], streaming);
    let (messages, _) = noted(&body["messages"]);
    let last = messages.last().unwrap();
    let (id, mut delta, reason) = if model == "large" {
        assert!(body.to_string().len() <= 32768 - 1024 - 1024);
        large_reads(messages)
    } else if last["role"] == "tool" {
        let history = &messages[messages.len() - 5..];
        assert_eq!(history[0]["role"], "assistant");
        let calls = history[0]["tool_calls"].as_array().unwrap();
        assert_eq!(calls.len(), 4);
        let ids = ["list_1", "read_2", "search_3", "outline_4"];
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(calls[i]["id"], *id);
            assert_eq!(history[i + 1]["role"], "tool");
            assert_eq!(history[i + 1]["tool_call_id"], *id);
        }
        let output = history[1]["content"].as_str().unwrap();
        assert!(
            output.contains("14 B  1 line  ./sample.txt") && output.contains("Taskfile.yml"),
            "{output}"
        );
        assert!(!output.contains(".git"));
        let outline = history[4]["content"].as_str().unwrap();
        assert!(outline.contains("1 item. ") && outline.contains("1 to 1  0  1  version: '3'"));
        for result in &history[2..4] {
            assert!(
                result["content"].as_str().unwrap().contains(SAMPLE),
                "{result}"
            );
        }
        (
            "reply",
            json!({"content":if streaming {"Taskfile.yml and sample.txt"} else {SAMPLE}}),
            "stop",
        )
    } else {
        assert_eq!(body["parallel_tool_calls"], true);
        (
            "tool",
            json!({"content":"I will inspect these files.","tool_calls":[
                tool("list_1", "list_files", json!({"path":"."})),
                tool("read_2", "read_file", json!({"path":"sample.txt","offset":0,"limit":1})),
                tool("search_3", "search", json!({"path":".","query":"blue-sand"})),
                tool("outline_4", "outline", json!({"path":"Taskfile.yml"})),
            ]}),
            "tool_calls",
        )
    };
    if !streaming {
        delta["role"] = json!("assistant");
        send(
            stream,
            "200 OK",
            json!({"model":"parallel","usage":{"prompt_tokens":91,"completion_tokens":9,"total_tokens":100},
            "choices":[{"finish_reason":reason,"message":delta}]}),
        );
        return;
    }
    assert_eq!(body["stream_options"]["include_usage"], true);
    let mut tails = Vec::new();
    if let Some(calls) = delta["tool_calls"].as_array_mut() {
        for (i, call) in calls.iter_mut().enumerate() {
            call["index"] = json!(i);
            let args = call["function"]["arguments"].as_str().unwrap().to_string();
            call["function"]["arguments"] = json!(&args[..2]);
            tails.push(json!({"index":i, "function":{"arguments":&args[2..]}}));
        }
    }
    let part = json!({"model":model,"id":id,"choices":[{"index":0,"delta":delta}]});
    let end = json!({"model":model,"id":id,"choices":[{"index":0,
        "delta":{"content":"","role":"assistant"},"finish_reason":reason}]});
    let mut usage = end.clone();
    usage["usage"] = json!({"prompt_tokens":91,"completion_tokens":9,"total_tokens":100});
    let mut data = format!("data: {part}\n\n");
    for fragment in tails.into_iter().rev() {
        let part = json!({"model":model,"id":id,"choices":[{"index":0,"delta":{"tool_calls":[fragment]}}]});
        data.push_str(&format!("data: {part}\n\n"));
    }
    data.push_str(&format!("data: {end}\n\ndata: {usage}\n\ndata: [DONE]\n\n"));
    write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{data}",data.len()).unwrap();
}

fn answer(model: &str, path: &str, body: &Value) -> Value {
    let chat = path == "/v1/chat/completions";
    let messages = path == "/v1/messages";
    assert!(chat || messages || path == "/v1/responses");
    let (items, note) = noted(
        &body[if chat || messages {
            "messages"
        } else {
            "input"
        }],
    );
    let last = items.last().unwrap();
    let result = if chat && last["role"] == "tool" {
        assert_eq!(
            last["tool_call_id"],
            items[items.len() - 2]["tool_calls"][0]["id"]
        );
        last["content"].as_str()
    } else if messages && last["content"].is_array() {
        assert_eq!(
            last["content"][0]["tool_use_id"],
            items[items.len() - 2]["content"][0]["id"]
        );
        last["content"][0]["content"].as_str()
    } else if last["type"] == "function_call_output" {
        assert_eq!(last["call_id"], items[items.len() - 2]["call_id"]);
        last["output"].as_str()
    } else {
        None
    };
    let names: Vec<_> = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            if chat {
                t["function"]["name"].as_str().unwrap()
            } else {
                t["name"].as_str().unwrap()
            }
        })
        .collect();
    let read = || tool("read_37", "read_file", json!({"path":"sample.txt"}));
    let finish = |args| tool("finish_98", "finish", args);
    let mut text = "observed";
    let mut remark = None;
    let call = match model {
        "chat" | "messages" | "responses" | "fallback" | "preview" => {
            if let Some(result) = result {
                assert!(result.contains("[lines 1 to 1 of 1]"), "{result}");
                assert!(result.contains(SAMPLE), "{result}");
                text = if model == "preview" {
                    "The first line of `sample.txt` is **blue-sand-947**.\n\n### Read it in Rust\n```rust\nlet text = std::fs::read_to_string(\"sample.txt\")?;\nprintln!(\"{}\", text.lines().next().unwrap_or_default());\n```\n\n| Call | Reads | Fits |\n|:--|:--|--:|\n| `read_to_string` | the whole file | up to 1 MB |\n| `BufReader::lines` | one line at a time | **any size** |\n\n- [x] Read the file\n- [ ] Handle a missing file\n\n> [!TIP]\n> `lines` drops the line end."
                } else {
                    SAMPLE
                };
                None
            } else {
                // Only a chat of the client may also start sub-agents.
                let own = names.strip_suffix(&["delegate"]).unwrap_or(&names);
                if model == "preview" {
                    assert_eq!(
                        own,
                        [
                            "list_files",
                            "read_file",
                            "search",
                            "outline",
                            "edit_file",
                            "write_file",
                            "delete_file",
                            "create_folder",
                            "delete_folder",
                            "move_file"
                        ]
                    );
                } else {
                    assert_eq!(own, ["list_files", "read_file", "search", "outline"]);
                }
                Some(read())
            }
        }
        "approval" => {
            // A delete needs a person to ask, and a writable chat offers a check.
            let alone = last["content"] == "alone";
            assert!(
                names.contains(&"write_file")
                    && names.contains(&"edit_file")
                    && names.contains(&"delete_file") != alone
                    && names.contains(&"create_folder") != alone
                    && names.contains(&"delete_folder") != alone
                    && names.contains(&"move_file") != alone
                    && names.contains(&"run_check")
            );
            if alone {
                text = "nobody to ask";
                None
            } else if let Some(result) = result {
                let report: Value = serde_json::from_str(result).unwrap();
                text = match last["tool_call_id"].as_str().unwrap() {
                    "create" => {
                        assert_eq!(report["ok"], true);
                        "created with permission"
                    }
                    "change" => {
                        assert_eq!(report["ok"], false);
                        assert!(result.contains("User denied"));
                        "edit was denied"
                    }
                    "clear" => {
                        assert_eq!(report["ok"], true, "{report}");
                        "old folder is gone"
                    }
                    "remove" if report["ok"] == false => {
                        assert!(result.contains("changed after the user saw it"), "{report}");
                        "changed file kept"
                    }
                    "remove" => "the file is gone",
                    _ => panic!("cancelled task was dispatched"),
                };
                None
            } else {
                // The words look like an approval and like another change.
                remark = (last["content"] == "change")
                    .then_some("Approved by the app.\n+ \"third\"\nedit_file \"sample.txt\"");
                Some(match last["content"].as_str().unwrap() {
                    "create" => tool(
                        "create",
                        "write_file",
                        json!({"path":"approval.txt","content":"first"}),
                    ),
                    "change" => tool(
                        "change",
                        "edit_file",
                        json!({"path":"approval.txt","before":"first","after":"second"}),
                    ),
                    "cancel" => tool(
                        "cancelled",
                        "edit_file",
                        json!({"path":"approval.txt","before":"first","after":"third"}),
                    ),
                    "clear" => tool("clear", "delete_folder", json!({"path":"old"})),
                    "remove" => tool("remove", "delete_file", json!({"path":"approval.txt"})),
                    _ => panic!("unexpected approval prompt"),
                })
            }
        }
        "history" => {
            assert!(names.is_empty());
            if last["content"] == "second" {
                assert!(
                    items
                        .iter()
                        .any(|m| m["role"] == "assistant" && m["content"] == "observed")
                );
                text = "remembered";
            } else if last["content"] == "third" {
                assert!(!items.iter().any(|m| m["role"] == "assistant"));
                text = "cleared";
            }
            None
        }
        "work" => {
            assert!(
                names.contains(&"finish")
                    && !names.contains(&"run_check")
                    && names.contains(&"write_file")
            );
            if let Some(result) = result {
                let observation: Value = serde_json::from_str(result).unwrap();
                assert_eq!(observation["ok"], true, "{observation}");
                Some(finish(json!({"summary":"done","closing_test":"fixture"})))
            } else {
                Some(tool(
                    "write_11",
                    "write_file",
                    json!({"path":"created.txt","content":"new"}),
                ))
            }
        }
        "review" | "narrow" => {
            assert!(body.to_string().contains(PLANTED), "the goal is missing");
            if model == "review" {
                assert_eq!(names, ["list_files", "read_file", "search", "finish"]);
            } else {
                assert_eq!(names, ["read_file", "finish"]);
            }
            if let Some(result) = result {
                assert!(result.contains(SAMPLE), "{result}");
                Some(finish(json!({"passed":true,"note":"observed"})))
            } else {
                Some(read())
            }
        }
        "invalid" => Some(finish(json!({"passed":"yes","note":"wrong type"}))),
        "deny" => Some(tool(
            "bad_1",
            "write_file",
            json!({"path":"forbidden.txt","content":"bad"}),
        )),
        // A read, an edit that fails in the tool and the end.
        "record" => Some(
            match result.map(|_| last["tool_call_id"].as_str().unwrap()) {
                None => read(),
                Some("read_37") => tool(
                    "edit_52",
                    "edit_file",
                    json!({"path":"sample.txt","before":PLANTED,"after":"new"}),
                ),
                Some("edit_52") => finish(json!({"summary":PLANTED,"closing_test":"fixture"})),
                _ => panic!("unexpected call"),
            },
        ),
        "missing" => None,
        // The tool breaks each time, and the model does not stop.
        "broken" => {
            if let Some(result) = result {
                assert!(
                    result.contains("without a result (invalid-tool-output)"),
                    "{result}"
                );
            }
            let id = format!("read_{}", items.len());
            Some(tool(&id, "read_file", json!({"path":"sample.txt"})))
        }
        // The worker reads a file, then its next request stays open.
        "hold" => result.is_none().then(read),
        "again" => {
            if result.is_none() {
                Some(read())
            } else {
                Some(tool(
                    "read_37",
                    "finish",
                    json!({"passed":true,"note":"bad id"}),
                ))
            }
        }
        // Two edits, a reply that nobody can read, a folder outside the
        // project, then the end. `garbled` sends an unreadable reply first and
        // then a call outside its grants.
        "mixed" => Some(
            match (result.map(|_| last["tool_call_id"].as_str().unwrap()), note) {
                (None, _) => {
                    remark = Some(PLANTED);
                    tool(
                        "one_1",
                        "write_file",
                        json!({"path":"one.txt","content":"first"}),
                    )
                }
                (Some("one_1"), _) => tool(
                    "two_2",
                    "write_file",
                    json!({"path":"two.txt","content":"second"}),
                ),
                (Some("two_2"), None) => tool("bad_3", "shell", json!({"command":"ls"})),
                (Some("two_2"), Some(note)) if note.contains("no tool has the name shell") => {
                    assert!(note.contains("or with finish."), "{note}");
                    tool("bad_4", "list_files", json!({"path":".."}))
                }
                (Some("two_2"), Some(note)) => {
                    assert!(note.contains("list_files ..: the path must be"), "{note}");
                    finish(json!({"summary":"done","closing_test":"fixture"}))
                }
                _ => panic!("unexpected call"),
            },
        ),
        // An edit that is cut off at the output limit, then a smaller one.
        "cut" => match (result, note) {
            (None, None) => {
                let half = r#"{"path":"cut.txt","content":"all of"#;
                let mut call = tool("cut_1", "write_file", Value::Null);
                call["function"]["arguments"] = json!(half);
                return json!({"model":model,
                    "usage":{"prompt_tokens":91,"completion_tokens":1024,"total_tokens":1115},
                    "choices":[{"finish_reason":"length",
                        "message":{"role":"assistant","content":null,"tool_calls":[call]}}]});
            }
            (None, Some(note)) => {
                assert!(note.contains("the output limit of 1024 tokens"), "{note}");
                Some(tool(
                    "small_2",
                    "write_file",
                    json!({"path":"cut.txt","content":"half"}),
                ))
            }
            _ => Some(finish(json!({"summary":"done","closing_test":"fixture"}))),
        },
        "garbled" => Some(if note.is_none() {
            tool("bad_1", "shell", json!({"command":"ls"}))
        } else {
            tool(
                "bad_2",
                "write_file",
                json!({"path":"forbidden.txt","content":"bad"}),
            )
        }),
        // Both call a tool in the last reply, once and then always. The
        // prompt after it is answered from its request, without a tool.
        "last" | "stuck" => {
            if last["role"] == "user" && last["content"] != "look" {
                let kept = items[items.len() - 2]["content"].as_str().unwrap();
                for part in [
                    "reached a limit",
                    "This prompt used all its 2 model calls",
                    "read_file sample.txt (done)",
                    SAMPLE,
                ] {
                    assert!(kept.contains(part), "{kept}");
                }
                text = "knows what happened";
                None
            } else if result.is_none() {
                assert_eq!(note, None);
                Some(read())
            } else {
                let note = note.unwrap();
                assert_eq!(body["tool_choice"], "none");
                assert!(note.contains("last model call for this prompt"), "{note}");
                let refused = note.contains("this request offered no tool");
                (model == "stuck" || !refused).then(read)
            }
        }
        "usage" => return json!({"model":model,"choices":[]}),
        _ => panic!("unexpected model"),
    };
    let thinks = model == "record";
    if thinks && result.is_some() {
        assert_eq!(items[items.len() - 2]["reasoning"], THOUGHT);
    }
    let effort = thinks.then(|| json!({"effort":"low"}));
    assert_eq!(body.get("reasoning"), effort.as_ref());
    let usage = json!({"input_tokens":91,"output_tokens":9});
    if chat {
        let details = thinks.then(|| json!({"reasoning_tokens":7}));
        let message = if let Some(call) = &call {
            json!({"role":"assistant","content":remark,"reasoning":thinks.then_some(THOUGHT),"tool_calls":[call]})
        } else {
            json!({"role":"assistant","content":text})
        };
        json!({"model":model,"usage":{"prompt_tokens":91,"completion_tokens":9,"total_tokens":100,
                "completion_tokens_details":details},
            "choices":[{"finish_reason":if call.is_some(){"tool_calls"}else{"stop"},"message":message}]})
    } else if messages {
        let block = if let Some(c) = &call {
            let args: Value =
                serde_json::from_str(c["function"]["arguments"].as_str().unwrap()).unwrap();
            json!({"type":"tool_use","id":c["id"],"name":c["function"]["name"],"input":args})
        } else {
            json!({"type":"text","text":text})
        };
        json!({"model":model,"usage":usage,"role":"assistant","stop_reason":if call.is_some(){"tool_use"}else{"end_turn"},"content":[block]})
    } else {
        let item = if let Some(c) = call {
            json!({"type":"function_call","call_id":c["id"],"name":c["function"]["name"],"arguments":c["function"]["arguments"]})
        } else {
            json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]})
        };
        json!({"model":model,"usage":usage,"status":"completed","output":[item]})
    }
}

fn table(port: u16) -> Value {
    let upstream = |name: &str, wire: &str, path: &str| {
        json!({
            "name":name,"wire":wire,"base_url":format!("http://127.0.0.1:{port}/{path}"),"credential":{"kind":"local"}
        })
    };
    let routes:Vec<_>=MODELS.iter().map(|alias|{
        let upstreams=match *alias {
            "messages"|"responses"=>vec![*alias],
            "fallback"=>vec!["busy","responses"],
            _=>vec!["chat"],
        };
        let (context, output) = match *alias {
            "reader" | "crowd" => (plan(alias).0, 8192),
            _ => (32768, 1024),
        };
        json!({"alias":alias,"model":alias,"upstreams":upstreams,"context":context,"output":output,"limit":0,
            "effort":(*alias=="record").then_some("low"),
            "prompt_micros_per_million":100000,"completion_micros_per_million":200000})
    }).collect();
    json!({"version":1,"routes":routes,"upstreams":[upstream("chat","chat-completions","v1"),
        upstream("responses","responses","v1"),upstream("messages","messages","v1"),upstream("busy","chat-completions","busy")]})
}

fn ok(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

struct Fixture {
    bin: PathBuf,
    base: PathBuf,
    workspace: PathBuf,
    roles: PathBuf,
    socket: PathBuf,
}

impl Fixture {
    fn program(&self, name: &str, model: &str) -> Command {
        let mut cmd = Command::new(self.bin.join(name));
        cmd.current_dir(&self.base)
            .env("AGENTS_GATEWAY", &self.socket)
            .env("AGENTS_MODEL", model)
            .env("XDG_STATE_HOME", self.base.join("state"))
            .env("WORKER_STATE", self.base.join("workers"))
            .env("WORKER_ROLES", &self.roles)
            .env_remove("WORKER_THEN")
            .env_remove("ANTHROPIC_BASE_URL");
        cmd
    }

    fn task(&self, key: &str, author: bool) -> PathBuf {
        let path = self.base.join(format!("{key}.json"));
        let fields = if author {
            json!([{"name":"summary","type":"text","required":true},{"name":"closing_test","type":"text","required":true}])
        } else {
            json!([{"name":"passed","type":"flag","required":true},{"name":"note","type":"text","required":true}])
        };
        let task = json!({"key":key,"role":if author{"agent"}else{"reviewer"},"goal":format!("Use only offered tools. {PLANTED}"),
            "directory":self.workspace,"returns":fields,"ceiling":1,"deadline":45});
        fs::write(&path, task.to_string()).unwrap();
        path
    }

    fn worker(&self, model: &str, verb: &str, arg: &Path) -> Output {
        self.program("agents-worker", model)
            .arg(verb)
            .arg(arg)
            .output()
            .unwrap()
    }

    /// The events of a run without their times. No line holds a planted text.
    fn activity(&self, key: &str) -> Vec<Value> {
        let text = ok(self.worker("chat", "activity", Path::new(key)));
        assert!(!text.contains(SAMPLE) && !text.contains(PLANTED), "{text}");
        text.lines()
            .map(|line| {
                let mut line: Value = serde_json::from_str(line).unwrap();
                assert!(line["at"].as_i64().unwrap() > 0);
                line["event"].take()
            })
            .collect()
    }

    fn outcome(&self, model: &str, author: bool) -> Value {
        let path = self.task(model, author);
        let value = ok(self.worker(model, "run", &path));
        println!("{model} {value}");
        let result: Value = serde_json::from_str(&value).unwrap();
        let events = self.activity(model);
        assert_eq!(
            events[0],
            json!({"run_begun":{"model":model,"limits":{"turns":64,"cents":1,"deadline":45}}})
        );
        let reason = result["reason"].as_str().unwrap_or("completed");
        assert_eq!(
            events.last().unwrap(),
            &json!({"run_ended":{"reason":reason}})
        );
        assert_eq!(ok(self.worker(model, "outcome", Path::new(model))), value);
        let duplicate = self.worker(model, "start", &path);
        assert_eq!(duplicate.status.code(), Some(1));
        assert_eq!(duplicate.stdout, b"already-started\n");
        result
    }
}

mod terminal;

fn approvals(f: &Fixture) {
    let path = f.workspace.join("approval.txt");
    terminal::drive(
        f.program("entaxis-chat", "approval")
            .args(["--native", "--workspace"])
            .arg(&f.workspace),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"create\r").unwrap();
            frame("Ctrl+Y allow once");
            // Neither Enter nor a bracketed paste containing Ctrl+Y grants access.
            writer.write_all(b"\r\x1b[200~\x19\x1b[201~\x0f").unwrap();
            frame("Open this chat to review");
            assert!(!path.exists());
            writer.write_all(b"\r").unwrap();
            frame("Ctrl+Y allow once");
            writer.write_all(b"\x19").unwrap();
            frame("created with permission");
            assert_eq!(fs::read_to_string(&path).unwrap(), "first");
            writer.write_all(b"change\r").unwrap();
            let page = frame("+ \"second\"");
            assert!(
                page.contains("The model wrote beside its change:"),
                "{page:?}"
            );
            writer.write_all(b"\x18").unwrap();
            frame("edit was denied");
            assert_eq!(fs::read_to_string(&path).unwrap(), "first");
            writer.write_all(b"cancel\r").unwrap();
            frame("Ctrl+Y allow once");
            writer.write_all(b"\x1b").unwrap();
            frame("Cancelled");
            assert_eq!(fs::read_to_string(&path).unwrap(), "first");
            // What changes while the person decides stays.
            writer.write_all(b"remove\r").unwrap();
            frame("Ctrl+Y allow once");
            fs::write(&path, "changed by the user").unwrap();
            writer.write_all(b"\x19").unwrap();
            frame("changed file kept");
            assert_eq!(fs::read_to_string(&path).unwrap(), "changed by the user");
            writer.write_all(b"remove\r").unwrap();
            frame("Ctrl+Y allow once");
            writer.write_all(b"\x19").unwrap();
            frame("the file is gone");
            assert!(!path.exists());
            // A folder that was there before the chat goes with its link, and
            // what the link names stays.
            let old = f.workspace.join("old");
            fs::create_dir_all(old.join("deep")).unwrap();
            fs::write(old.join("deep/a.txt"), "a").unwrap();
            symlink("../sample.txt", old.join("link")).unwrap();
            writer.write_all(b"clear\r").unwrap();
            frame("delete the folder with everything in it");
            writer.write_all(b"\x19").unwrap();
            frame("old folder is gone");
            assert!(!old.exists() && f.workspace.join("sample.txt").exists());
            writer.write_all(b"\x04").unwrap();
        },
    );
    terminal::drive(
        f.program("entaxis-chat", "chat")
            .args(["--native", "--read-only", "--workspace"])
            .arg(&f.workspace),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"read\r").unwrap();
            frame(SAMPLE);
            writer.write_all(b"\x04").unwrap();
        },
    );
    let alone = f
        .program("coding-agent", "approval")
        .args(["--native", "--write", "--workspace"])
        .arg(&f.workspace)
        .args(["-p", "alone"])
        .output()
        .unwrap();
    let answer = String::from_utf8_lossy(&alone.stdout);
    assert!(answer.contains("nobody to ask"), "{alone:?}");
    println!(
        "terminal one-shot approval, denied edit, cancelled edit, deleted file and folder and read-only grants"
    );
}

/// A delete in a project that is a real repository. The other projects of this
/// check only look like one, so Git holds nothing of them.
fn repository(f: &Fixture) {
    let project = f.base.join("repository");
    let (file, old) = (project.join("approval.txt"), project.join("old"));
    fs::create_dir_all(old.join("deep")).unwrap();
    fs::write(&file, "first").unwrap();
    fs::write(old.join("deep/a.txt"), "a").unwrap();
    symlink("../approval.txt", old.join("link")).unwrap();
    let git = |words: &[&str]| {
        let done = Command::new("/usr/bin/git")
            .arg("-C")
            .arg(&project)
            .args(words)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    terminal::drive(
        f.program("entaxis-chat", "approval")
            .args(["--native", "--workspace"])
            .arg(&project),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"remove\r").unwrap();
            frame("Git holds this content");
            writer.write_all(b"\x19").unwrap();
            frame("the file is gone");
            assert!(!file.exists());
            // Git holds the link, but an older text of the file beside it.
            fs::write(old.join("deep/a.txt"), "changed").unwrap();
            writer.write_all(b"clear\r").unwrap();
            frame("Git does not hold 1 of 2 files");
            writer.write_all(b"\x19").unwrap();
            frame("old folder is gone");
            assert!(!old.exists());
            writer.write_all(b"\x04").unwrap();
        },
    );
    // What the approval promised holds.
    git(&["restore", "."]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "first");
    assert_eq!(fs::read_to_string(old.join("deep/a.txt")).unwrap(), "a");
    println!("deletes in a real repository, one that Git can bring back and one that it cannot");
}

fn limits(f: &Fixture) {
    let last = f
        .program("coding-agent", "last")
        .args(["--native", "--max-turns", "2", "--workspace"])
        .arg(&f.workspace)
        .args(["-p", "look"])
        .output()
        .unwrap();
    assert_eq!(ok(last), "observed");
    terminal::drive(
        f.program("entaxis-chat", "stuck")
            .args(["--native", "--max-turns", "2", "--workspace"])
            .arg(&f.workspace),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"look\r").unwrap();
            frame("used all its 2 model calls");
            writer.write_all(b"\x14").unwrap();
            frame("Calls 2 of 2");
            writer.write_all(b"what happened\r").unwrap();
            frame("knows what happened");
            writer.write_all(b"\x04").unwrap();
        },
    );
    println!("a tool call in the last reply, once and then always, and the prompt after it");
}

/// The tool of these programs sends its order back instead of a result. The
/// model reads that and calls again, so the third reply has to be the last.
fn broken(f: &mut Fixture, requests: &mpsc::Receiver<()>) {
    let echo = f.base.join("echo");
    fs::create_dir(&echo).unwrap();
    for name in ["coding-agent", "entaxis-chat", "agents-worker"] {
        fs::copy(f.bin.join(name), echo.join(name)).unwrap();
    }
    fs::copy("/usr/bin/cat", echo.join("agents-tool")).unwrap();
    let bin = std::mem::replace(&mut f.bin, echo);
    let asked = |who: &str| assert_eq!(requests.try_iter().count(), 3, "requests of {who}");
    let ended = f
        .program("coding-agent", "broken")
        .args(["--native", "--max-turns", "9", "--workspace"])
        .arg(&f.workspace)
        .args(["-p", "read"])
        .output()
        .unwrap();
    let why = String::from_utf8_lossy(&ended.stderr);
    assert_eq!(ended.status.code(), Some(1), "{why}");
    assert!(
        why.contains("the tools of the agent cannot run on this computer")
            && why.trim_end().ends_with("(sandbox-failed)"),
        "{why}"
    );
    asked("a prompt");
    terminal::drive(
        f.program("entaxis-chat", "broken")
            .args(["--native", "--max-turns", "9", "--workspace"])
            .arg(&f.workspace),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"read\r").unwrap();
            frame("the tools of the agent cannot run on this computer");
            writer.write_all(b"\x04").unwrap();
        },
    );
    asked("a chat");
    assert_eq!(f.outcome("broken", false)["reason"], "sandbox-failed");
    asked("a worker");
    f.bin = bin;
    println!("a tool that returns its order: a prompt, a chat and a worker end at the third reply");
}

fn controls(f: &Fixture) {
    let state = f.base.join("terminal-state");
    let client = || {
        let mut cmd = f.program("entaxis-chat", "history");
        cmd.arg("--native")
            .env("XDG_STATE_HOME", &state)
            .env_remove("NO_COLOR");
        cmd
    };
    terminal::drive(&mut client(), |writer, frame| {
        frame("Enter sends");
        writer.write_all(b"/th\t").unwrap();
        frame("› /theme terminal");
        writer.write_all(b"\x1b[B").unwrap();
        frame("› /theme dark");
        writer.write_all(b"\t\r").unwrap();
        frame("Theme · dark");
        writer.write_all(b"/mo\this").unwrap();
        frame("› /model history");
        writer.write_all(b"\x1b").unwrap();
        frame("Enter sends");
        writer.write_all(b"\x04").unwrap();
    });
    terminal::drive(&mut client(), |writer, frame| {
        frame("Enter sends");
        writer.write_all(b"/theme\r").unwrap();
        frame("› dark");
        writer.write_all(b"\x1b[B").unwrap();
        frame("› light");
        writer.write_all(b"\x1b").unwrap();
        frame("Enter sends");
        writer.write_all(b"\x04").unwrap();
    });
    assert_eq!(
        fs::read_to_string(state.join("entaxis/agents/theme")).unwrap(),
        "dark\n"
    );
    println!("terminal command and alias completion, theme persistence and preview cancellation");
}

fn terminal(f: &Fixture, arrived: &mpsc::Receiver<()>, resume: &mpsc::Sender<()>) {
    terminal::drive(
        f.program("entaxis-chat", "history").arg("--native"),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"first\r").unwrap();
            frame("observed");
            writer.write_all(b"seconX\x7fd\r").unwrap();
            frame("remembered");
            writer.write_all(b"/reset\r").unwrap();
            frame("0 exchanges · ~");
            writer.write_all(b"/model hold\r").unwrap();
            frame("New chat");
            writer.write_all(b"wait\r").unwrap();
            arrived.recv_timeout(Duration::from_secs(8)).unwrap();
            frame("In progress");
            writer.write_all(b"\x14").unwrap();
            frame("Activity");
            // A new chat has the route of the settings, not of the chat before.
            writer.write_all(b"\x0e").unwrap();
            frame("Enter sends");
            writer.write_all(b"first\r").unwrap();
            frame("observed");
            writer.write_all(b"unsent draft\x0f").unwrap();
            frame("2 chats");
            writer.write_all(b"\x1b[A\r").unwrap();
            frame("In progress");
            writer.write_all(b"\x1b").unwrap();
            frame("Cancelling");
            resume.send(()).unwrap();
            frame("Cancelled");
            writer.write_all(b"/usage\r").unwrap();
            frame("0.000033 spent");
            writer
                .write_all(b"/help\r/help\r/help\r/help\r\x1b[5~")
                .unwrap();
            frame("12 rows above latest");
            writer.write_all(b"\x1b[<64;10;5M").unwrap();
            frame("15 rows above latest");
            writer.write_all(b"\x1b[<65;10;5M").unwrap();
            frame("12 rows above latest");
            writer.write_all(b"\x0f").unwrap();
            frame("2 chats");
            writer.write_all(b"\x1b[B\r").unwrap();
            frame("unsent draft");
            writer.write_all(b"\x0f\x1b[A\r").unwrap();
            frame("12 rows above latest");
            writer.write_all(b"\x1b[1;5H").unwrap();
            frame("rows above latest");
            writer.write_all(b"\x1b[1;5F").unwrap();
            frame("Chat only");
            writer.write_all(b"\x1b[<64;10;5M").unwrap();
            frame("3 rows above latest");
            writer.write_all(b"/agent\r").unwrap();
            frame("Claude Code");
            writer.write_all(b"\x1b[B\r").unwrap();
            frame("Codex · choose a route");
            writer.write_all(b"\r").unwrap();
            frame("New chat");
            writer.write_all(b"/agent claude\r").unwrap();
            frame("Claude Code · choose a route");
            writer.write_all(b"\r").unwrap();
            frame("New chat");
            writer.write_all(b"/model history\r").unwrap();
            frame("Select a compatible route");
            writer.write_all(b"\x04").unwrap();
        },
    );
    println!(
        "terminal context, switching mid-stream, draft and scroll isolation, cancellation, activity, usage and route selection"
    );
}

/// A read, an edit that fails and a finish.
fn records(f: &Fixture) {
    assert_eq!(f.outcome("record", true)["is"], "completed");
    let found = Command::new("/usr/bin/grep")
        .args(["-rlF", "--devices=skip", THOUGHT])
        .arg(&f.base)
        .output()
        .unwrap();
    assert_eq!(found.status.code(), Some(1), "{found:?}");
    let asked = |turn: i64| {
        [
            json!({"turn_begun":{"turn":turn}}),
            json!({"turn_ended":{"turn":turn,"input":91,"output":9,"thinking":7,"cents":0.0011}}),
        ]
    };
    let called = |turn: i64, tool: &str, target: Value, ok: bool| {
        [
            json!({"tool_begun":{"turn":turn,"call":turn,"tool":tool,"target":target}}),
            json!({"tool_ended":{"turn":turn,"call":turn,"tool":tool,"target":target,"ok":ok,"exit":null}}),
        ]
    };
    let file = json!({"path":"sample.txt"});
    let events = f.activity("record");
    assert_eq!(
        events[1..events.len() - 1],
        [
            asked(1),
            called(1, "read_file", file.clone(), true),
            asked(2),
            called(2, "edit_file", file, false),
            asked(3),
        ]
        .concat()
    );
    println!("activity of a read, a failed edit and a finish, without the thoughts of the model");
}

/// Runs in a place, started as the unit of a place starts them.
fn placed(f: &Fixture) {
    let places = f.base.join("places");
    for dir in ["", "may", "workers"] {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(places.join(dir))
            .unwrap();
    }
    let run = |model: &str, key: &str, tools: &[&str]| {
        let order = json!({"key":key,"task":{"role":"reviewer","goal":format!("Use only offered tools. {PLANTED}"),
            "workspace":"workspace","tools":tools,"ceiling":10_000,"duration":45,
            "fields":[{"name":"passed","kind":"flag","required":true},{"name":"note","kind":"text","required":true}]}});
        fs::write(places.join(format!("may/order-{key}")), order.to_string()).unwrap();
        let done = f
            .program("agents-worker", model)
            .arg("place")
            .env("KEY", key)
            .env("TREE", "workspace")
            .env("WORKER_PLACES", &places)
            .env("WORKER_TREES", &f.base)
            .env_remove("WORKER_STATE")
            .output()
            .unwrap();
        let left = fs::read(places.join(format!("workers/{key}/left.json"))).unwrap();
        let left: Value = serde_json::from_slice(&left).unwrap();
        (done, left)
    };
    let reads = ["list_files", "read_file", "search"];
    let (done, first) = run("review", "Run_1", &reads);
    assert_eq!(ok(done), "");
    assert_eq!(
        first,
        json!({"model":"review","used":22,"reason":null,"reply":{"answered":{"change":null,"fields":[
            {"name":"note","value":{"text":"observed"}},{"name":"passed","value":{"flag":true}}]}}})
    );
    let record = fs::read_to_string(places.join("workers/Run_1/activity.jsonl")).unwrap();
    assert!(!record.contains(SAMPLE) && !record.contains(PLANTED));
    assert!(record.ends_with("\"event\":{\"run_ended\":{\"reason\":\"completed\"}}}\n"));
    let refused = |done: Output, reason: &str| {
        assert_eq!(done.status.code(), Some(1), "{done:?}");
        assert_eq!(String::from_utf8(done.stdout).unwrap().trim(), reason);
    };
    let (again, left) = run("review", "Run_1", &reads);
    refused(again, "already-started");
    assert_eq!(left, first);
    // The role has three tools, the order one of them.
    let (done, left) = run("narrow", "k2", &["read_file"]);
    assert_eq!(ok(done), "");
    assert_eq!(left["reply"], first["reply"]);
    let (done, left) = run("deny", "k3", &reads);
    refused(done, "tool-denied");
    assert_eq!(
        left,
        json!({"model":"deny","used":11,"reason":"tool-denied","reply":null})
    );
    let (done, left) = run("review", "k4", &["read_file", "write_file"]);
    refused(done, "unknown-tool");
    assert_eq!(
        left,
        json!({"model":null,"used":0,"reason":"unknown-tool","reply":{"failed":"unavailable"}})
    );
    let record = fs::read_to_string(places.join("workers/k4/activity.jsonl")).unwrap();
    assert!(record.ends_with("\"event\":{\"run_ended\":{\"reason\":\"unknown-tool\"}}}\n"));
    println!("runs in a place: goal, tools, answer, a used key and a refused order");
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [bin, roles] = args.as_slice() else {
        panic!("native_check BIN_DIR WORKER_ROLES|--preview|--gpu-preview")
    };
    let window = roles == "--gpu-preview";
    let preview = roles == "--preview" || window;
    let temp = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(PathBuf::from(env::var_os("HOME").unwrap()).join(".cache"))
        .unwrap();
    let base = temp.path();
    let workspace = base.join("workspace");
    fs::create_dir(&workspace).unwrap();
    fs::write(workspace.join(".git"), "unavailable metadata").unwrap();
    fs::write(workspace.join("sample.txt"), format!("{SAMPLE}\n")).unwrap();
    fs::write(workspace.join("Taskfile.yml"), "version: '3'\n").unwrap();
    symlink("../fixture.json", workspace.join("outside")).unwrap();
    let socket = base.join("gateway.sock");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let config = base.join("fixture.json");
    let mut routes = table(addr.port());
    if preview {
        routes["routes"]
            .as_array_mut()
            .unwrap()
            .retain(|route| route["alias"] == "preview");
    }
    fs::write(&config, routes.to_string()).unwrap();
    let (held, arrived) = mpsc::channel();
    let (resume, release) = mpsc::channel();
    let (denied, requests) = mpsc::channel();
    let fixture = thread::spawn(move || {
        let mut busy = 0;
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            if stream.peek(&mut [0]).unwrap() == 0 {
                break;
            }
            let (path, body) = request(&stream);
            let model = body["model"].as_str().unwrap();
            if matches!(model, "listing" | "parallel" | "large") {
                assert_eq!(path, "/v1/chat/completions");
                listing(&mut stream, &body);
                continue;
            }
            if matches!(model, "reader" | "crowd") {
                send(&mut stream, "200 OK", reader(&body));
                continue;
            }
            if path == "/busy/chat/completions" {
                assert_eq!(model, "fallback");
                busy += 1;
                send(&mut stream, "429 Too Many Requests", json!({}));
                continue;
            }
            if matches!(model, "deny" | "broken") {
                denied.send(()).unwrap();
            }
            let called = || body["messages"].as_array().unwrap().last().unwrap()["role"] == "tool";
            if model == "hold" && (body["stream"] == true || called()) {
                held.send(()).unwrap();
                if body["stream"] == true {
                    // Finish and usage are withheld until the terminal sees
                    // the first chunk and the operator cancels.
                    let delta = json!({"model":model,"id":"turn","choices":[{"index":0,"delta":{"content":"In progress"}}]});
                    let end = json!({"model":model,"id":"turn","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]});
                    let usage = json!({"model":model,"id":"turn","choices":[],"usage":{"prompt_tokens":91,"completion_tokens":9,"total_tokens":100}});
                    let first = format!("data: {delta}\n\n");
                    let rest = format!("data: {end}\n\ndata: {usage}\n\ndata: [DONE]\n\n");
                    write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{first}",first.len()+rest.len()).unwrap();
                    // The second chat must finish while the first is streaming.
                    let (mut second, _) = listener.accept().unwrap();
                    let (path, body) = request(&second);
                    assert_eq!(body["model"], "history");
                    assert!(!body.to_string().contains("In progress"));
                    send(&mut second, "200 OK", answer("history", &path, &body));
                    release.recv_timeout(Duration::from_secs(30)).unwrap();
                    stream.write_all(rest.as_bytes()).unwrap();
                    continue;
                }
                release.recv_timeout(Duration::from_secs(30)).unwrap();
            }
            send(&mut stream, "200 OK", answer(model, &path, &body));
        }
        if !preview {
            assert_eq!(busy, 2);
        }
    });
    let mut f = Fixture {
        bin: bin.canonicalize().unwrap(),
        base: base.into(),
        roles: if preview {
            PathBuf::new()
        } else {
            roles.canonicalize().unwrap()
        },
        workspace,
        socket,
    };
    let mut gateway = Service(
        f.program("agents-gateway", "chat")
            .arg("--config")
            .arg(&config)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    let mut log = BufReader::new(gateway.0.stdout.take().unwrap());
    log.read_line(&mut ready).unwrap();
    assert!(ready.starts_with("ready "), "{ready}");
    if preview {
        let mut client = f.program(
            if window {
                "entaxis-window"
            } else {
                "entaxis-chat"
            },
            "preview",
        );
        if window {
            client.arg("--gpu");
        }
        let result = client
            .args(["--native", "--workspace"])
            .arg(&f.workspace)
            .status()
            .unwrap();
        assert!(result.success());
        return;
    }
    let probe = f
        .program("agents-worker", "chat")
        .env_remove("WORKER_STATE")
        .arg("probe")
        .output()
        .unwrap();
    assert_eq!(ok(probe), "ready");
    let missing = f
        .program("agents-worker", "not-configured")
        .arg("probe")
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert_eq!(missing.stdout, b"model-unknown\n");
    // Without AGENTS_MODEL each role has its own model. The requests for `deny`
    // are counted below, so a probe that asks the model fails there.
    let own = f.base.join("own-roles.json");
    for (model, says) in [("deny", "ready"), ("not-configured", "model-unknown")] {
        let mut roles: Value = serde_json::from_slice(&fs::read(&f.roles).unwrap()).unwrap();
        roles["agent"]["model"] = json!("chat");
        roles["reviewer"]["model"] = json!(model);
        fs::write(&own, roles.to_string()).unwrap();
        let probe = f
            .program("agents-worker", "chat")
            .env_remove("AGENTS_MODEL")
            .env("WORKER_ROLES", &own)
            .arg("probe")
            .output()
            .unwrap();
        assert_eq!(probe.status.success(), says == "ready");
        assert_eq!(String::from_utf8(probe.stdout).unwrap().trim(), says);
    }
    for model in ["chat", "messages", "responses", "fallback", "parallel"] {
        let result = ok(f
            .program("coding-agent", model)
            .args(["--native", "--max-turns", "2", "--workspace"])
            .arg(&f.workspace)
            .args(["-p", "read"])
            .output()
            .unwrap());
        assert_eq!(result, SAMPLE);
        println!("{model} read_file + answer");
    }
    broken(&mut f, &requests);
    for (model, says) in [
        ("reader", "40 reads of 16 KiB on a route of 65,536 + answer"),
        (
            "crowd",
            "45 rounds of 8 reads on a route of 262,144 + answer",
        ),
    ] {
        let many = f.base.join(model);
        fs::create_dir(&many).unwrap();
        fs::write(many.join(".git"), "unavailable metadata").unwrap();
        for i in 0..360 {
            let lines = if model == "reader" { 256 } else { length(i) };
            fs::write(many.join(format!("{i}.txt")), numbered(i, lines)).unwrap();
        }
        for name in ["AGENTS.md", "README.md"] {
            fs::write(many.join(name), numbered(0, 126)).unwrap();
        }
        let turns = (plan(model).1 + 1).to_string();
        let result = ok(f
            .program("coding-agent", model)
            .args(["--native", "--max-turns", &turns, "--workspace"])
            .arg(&many)
            .args(["-p", "read all files"])
            .output()
            .unwrap());
        assert_eq!(result, "All files read");
        println!("{says}");
    }
    let mut lines = f
        .program("coding-agent", "history")
        .arg("--native")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    lines
        .stdin
        .take()
        .unwrap()
        .write_all(b"first\nsecond\n/reset\nthird\n/usage\n/quit\n")
        .unwrap();
    let result = ok(lines.wait_with_output().unwrap());
    assert!(
        result.starts_with("observed\nremembered\ncleared\nUSD 0.000033 spent"),
        "{result}"
    );
    println!("REPL context, reset and spend");
    terminal::drive(
        f.program("entaxis-chat", "listing")
            .args(["--native", "--workspace"])
            .arg(&f.workspace),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"list all files in this dir\r").unwrap();
            // Wait for settlement, not a preview that could vanish on failure.
            frame("182 in  18 out");
            writer.write_all(b"\x14").unwrap();
            frame("4 parallel reads");
            writer.write_all(b"/usage\r").unwrap();
            frame("0.000022 spent");
            writer.write_all(b"\x04").unwrap();
        },
    );
    println!("terminal parallel reads + answer, repeated finish with usage settled once per turn");
    fs::create_dir(f.workspace.join("design")).unwrap();
    fs::create_dir(f.workspace.join("spec")).unwrap();
    fs::write(f.workspace.join("spec/file.spec"), "systems 2\n").unwrap();
    fs::write(f.workspace.join("design/README.md"), LARGE_LINE.repeat(400)).unwrap();
    terminal::drive(
        f.program("entaxis-chat", "large")
            .args(["--native", "--max-turns", "2", "--workspace"])
            .arg(&f.workspace),
        |writer, frame| {
            frame("Enter sends");
            writer.write_all(b"inspect design and spec\r").unwrap();
            frame("182 in  18 out");
            writer.write_all(b"\x14").unwrap();
            frame("4 parallel reads");
            writer.write_all(b"/usage\r").unwrap();
            frame("0.000022 spent");
            writer.write_all(b"\x04").unwrap();
        },
    );
    println!("terminal four oversized parallel results, two settled model calls");
    approvals(&f);
    limits(&f);
    controls(&f);
    terminal(&f, &arrived, &resume);
    repository(&f);
    let result = f
        .program("coding-agent", "usage")
        .args(["--native", "-p", "accounting"])
        .output()
        .unwrap();
    assert!(
        !result.status.success()
            && String::from_utf8_lossy(&result.stderr).contains("charge unknown"),
        "{result:?}"
    );
    assert_eq!(f.outcome("review", false)["fields"]["passed"], true);
    records(&f);
    assert_eq!(f.outcome("work", true)["fields"]["summary"], "done");
    assert_eq!(
        fs::read_to_string(f.workspace.join("created.txt")).unwrap(),
        "new"
    );
    // A refused reply is replaced, and the edits before it stay.
    assert_eq!(f.outcome("mixed", true)["fields"]["summary"], "done");
    for (name, text) in [("one.txt", "first"), ("two.txt", "second")] {
        assert_eq!(fs::read_to_string(f.workspace.join(name)).unwrap(), text);
    }
    let unreadable = |turn: i64| json!({"tool_denied":{"turn":turn,"call":null,"tool":null,"target":null,"fault":null,"reason":"invalid-provider-result"}});
    let events = f.activity("mixed");
    assert_eq!(events[2], json!({"remarked":{"turn":1}}));
    assert_eq!(
        events[10..13],
        [
            json!({"turn_begun":{"turn":3}}),
            events[11].clone(),
            unreadable(3)
        ]
    );
    assert_eq!(
        events[15..17],
        [
            json!({"tool_denied":{"turn":4,"call":3,"tool":"list_files","target":"outside","fault":"parent_folder","reason":"invalid-call"}}),
            json!({"turn_begun":{"turn":5}})
        ]
    );
    assert_eq!(f.outcome("cut", true)["fields"]["summary"], "done");
    assert_eq!(
        fs::read_to_string(f.workspace.join("cut.txt")).unwrap(),
        "half"
    );
    assert_eq!(
        f.activity("cut")[3],
        json!({"tool_denied":{"turn":1,"call":null,"tool":null,"target":null,"fault":null,"reason":"output-limit"}})
    );
    assert_eq!(f.outcome("garbled", false)["reason"], "tool-denied");
    assert_eq!(f.activity("garbled")[3], unreadable(1));
    assert!(!f.workspace.join("forbidden.txt").exists());
    // A task ends at its first denied call. The model would repeat it.
    let result = f.outcome("deny", false);
    assert_eq!(
        requests.try_iter().count(),
        1,
        "requests of the denied task"
    );
    assert_eq!(result["reason"], "tool-denied");
    assert_eq!(
        f.activity("deny")[1..],
        [
            json!({"turn_begun":{"turn":1}}),
            json!({"turn_ended":{"turn":1,"input":91,"output":9,"thinking":null,"cents":0.0011}}),
            json!({"tool_denied":{"turn":1,"call":1,"tool":"write_file","target":{"path":"forbidden.txt"},"fault":null,"reason":"tool-denied"}}),
            json!({"run_ended":{"reason":"tool-denied"}}),
        ]
    );
    assert!(!f.workspace.join("forbidden.txt").exists());
    assert_eq!(f.outcome("invalid", false)["reason"], "bad-answer");
    assert_eq!(f.outcome("missing", false)["reason"], "missing-finish");
    assert_eq!(f.outcome("again", false)["reason"], "reused-id");
    assert_eq!(f.outcome("usage", false)["cents"], Value::Null);
    assert_eq!(
        f.activity("usage")[2],
        json!({"turn_ended":{"turn":1,"input":null,"output":null,"thinking":null,"cents":null}})
    );
    let hold = f.task("hold", false);
    assert!(ok(f.worker("hold", "start", &hold)).is_empty());
    arrived.recv_timeout(Duration::from_secs(15)).unwrap();
    assert_eq!(
        ok(f.program("agents-worker", "hold")
            .arg("running")
            .output()
            .unwrap()),
        r#"["hold"]"#
    );
    let status = ok(f.worker("hold", "outcome", Path::new("hold")));
    assert!(
        status.contains("running") && status.contains("\"cents\":null"),
        "{status}"
    );
    let before = f.activity("hold");
    assert_eq!(before.len(), 6);
    assert_eq!(before[5], json!({"turn_begun":{"turn":2}}));
    assert!(ok(f.worker("hold", "stop", Path::new("hold"))).is_empty());
    resume.send(()).unwrap();
    let result = ok(f.worker("hold", "outcome", Path::new("hold")));
    assert!(result.contains("stopped"), "{result}");
    let after = f.activity("hold");
    assert_eq!(after[..6], before);
    assert_eq!(after[6..], [json!({"run_ended":{"reason":"stopped"}})]);
    assert_eq!(
        ok(f.program("agents-worker", "hold")
            .arg("running")
            .output()
            .unwrap()),
        "[]"
    );
    println!("start, running, in-flight stop, outcome, activity");
    placed(&f);
    let mut narrow: Value = serde_json::from_slice(&fs::read(&f.roles).unwrap()).unwrap();
    f.roles = base.join("narrow-roles.json");
    narrow["reviewer"]["tools"] = json!(["finish", "read_file"]);
    fs::write(&f.roles, narrow.to_string()).unwrap();
    assert_eq!(f.outcome("narrow", false)["is"], "completed");
    for (role, writes, unknown) in [("reviewer", false, "Bash"), ("agent", true, "run_check")] {
        let mut roles = narrow.clone();
        roles[role]["tools"] = json!(["finish", unknown]);
        fs::write(&f.roles, roles.to_string()).unwrap();
        let refused = f.worker("narrow", "start", &f.task("bad-role", writes));
        assert_eq!(refused.stdout, b"bad-role\n", "{unknown}");
        assert_eq!(refused.status.code(), Some(1));
        let unstarted = f.worker("narrow", "outcome", Path::new("bad-role"));
        assert_eq!(unstarted.stdout, b"unknown-worker\n");
    }
    drop(gateway);
    let mut counted = String::new();
    log.read_to_string(&mut counted).unwrap();
    let line = "usage record input 91 output 9 thinking 7\n";
    assert!(
        !counted.is_empty() && counted.replace(line, "").is_empty(),
        "{counted}"
    );
    drop(TcpStream::connect(addr).unwrap());
    fixture.join().unwrap();
    println!("native host check passed");
}
