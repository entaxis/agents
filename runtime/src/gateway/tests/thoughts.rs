//! What a model thought before a call goes back to it beside that call, and to
//! nobody else.
use super::*;
use agents_runtime::native::{
    Progress, Run,
    sandbox::{Approval, Asker, Look, Workspace},
};
use std::sync::{Arc, atomic::AtomicBool};

/// Stands in each thought and in no other text.
const MARK: &str = "mulled-over";

/// What a model wrote before and beside a call, in each form that a provider
/// has for it, and whether the provider streams it.
fn forms(n: usize) -> Vec<(Wire, bool, Value)> {
    let plan = format!("{MARK} {n}: \"first\" a.rs,\n then \\ b.rs");
    let text = format!("Step {n} comes first.");
    let sign = format!("{MARK}/{n}+=");
    let details = json!([
        {"type":"reasoning.text","text":plan,"signature":sign,"id":null,"format":"anthropic-claude-v1","index":0},
        {"type":"reasoning.encrypted","data":sign,"id":"rs_1","format":"openai-responses-v1","index":1}]);
    let chat = [
        json!({"content":text,"reasoning_details":details}),
        json!({"content":text,"reasoning":plan}),
        json!({"content":text,"reasoning_content":plan}),
    ];
    let responses = json!([
        {"type":"reasoning","id":"rs_1","summary":[{"type":"summary_text","text":plan}],"encrypted_content":sign},
        {"type":"message","id":"msg_1","role":"assistant","status":"completed","content":[{"type":"output_text","text":text,"annotations":[]}]}]);
    let messages = json!([
        {"type":"thinking","thinking":plan,"signature":sign},
        {"type":"redacted_thinking","data":sign},
        {"type":"text","text":text}]);
    let mut forms = Vec::new();
    for said in chat {
        forms.push((Wire::ChatCompletions, false, said.clone()));
        forms.push((Wire::ChatCompletions, true, said));
    }
    forms.push((Wire::Responses, false, responses));
    forms.push((Wire::Messages, false, messages));
    forms
}

/// The same words as a provider streams them: in pieces, the signature last.
fn pieces(said: &Value) -> Vec<Value> {
    let mut deltas = Vec::new();
    for (name, value) in said.as_object().unwrap().iter().rev() {
        if let Some(text) = value.as_str() {
            let (start, end) = text.split_at(5);
            deltas.extend([start, end].map(|part| json!({name:part})));
        }
        for item in value.as_array().into_iter().flatten() {
            let mut last = item.clone();
            if let Some(text) = item["text"].as_str() {
                let (start, end) = text.split_at(5);
                for part in [start, end] {
                    deltas.push(json!({name:[{"type":item["type"],"index":item["index"],"text":part,"signature":null}]}));
                }
                last["text"] = json!("");
            }
            deltas.push(json!({name:[last]}));
        }
    }
    deltas
}

/// A reply with these words and the call of one tool.
fn replied(wire: Wire, streaming: bool, said: &Value, id: &str) -> String {
    let args = json!({"path":"file","content":"value"});
    let call = json!([{"index":0,"id":id,"type":"function",
        "function":{"name":"write_file","arguments":args.to_string()}}]);
    if streaming {
        let mut deltas = pieces(said);
        deltas.push(json!({"tool_calls":call}));
        return chat_chunks(&deltas, "tool_calls");
    }
    let list = |call: Value| -> Value {
        let said = said.as_array().unwrap().iter().cloned();
        said.chain([call]).collect()
    };
    whole(match wire {
        Wire::ChatCompletions => {
            let mut message = said.clone();
            message["role"] = json!("assistant");
            message["tool_calls"] = call;
            json!({"choices":[{"finish_reason":"tool_calls","message":message}]})
        }
        Wire::Responses => json!({"status":"completed","output":list(json!(
            {"type":"function_call","id":"fc_1","call_id":id,"name":"write_file","arguments":args.to_string()}))}),
        Wire::Messages => {
            json!({"role":"assistant","stop_reason":"tool_use","content":list(json!(
            {"type":"tool_use","id":id,"name":"write_file","input":args}))})
        }
    })
}

/// What stands on the message of this call in a request to the provider.
fn beside(wire: Wire, body: &Value, id: &str) -> Value {
    let name = match wire {
        Wire::Responses => "input",
        _ => "messages",
    };
    let items = body[name].as_array().unwrap();
    match wire {
        Wire::ChatCompletions => {
            let of = |item: &&Value| item["tool_calls"][0]["id"] == id;
            let mut message = items.iter().find(of).unwrap().clone();
            let fields = message.as_object_mut().unwrap();
            fields.retain(|name, value| {
                !matches!(name.as_str(), "role" | "tool_calls") && !value.is_null()
            });
            message
        }
        Wire::Responses => {
            let of = |item: &Value| item["type"] == "function_call" && item["call_id"] == id;
            let at = items.iter().position(of).unwrap();
            let said = |item: &&Value| item["type"] == "reasoning" || item["type"] == "message";
            let count = items[..at].iter().rev().take_while(said).count();
            items[at - count..at].iter().cloned().collect()
        }
        Wire::Messages => {
            let mut lists = items.iter().filter_map(|item| item["content"].as_array());
            let blocks = lists.find(|list| list.iter().any(|b| b["id"] == id));
            let others = blocks.unwrap().iter().filter(|b| b["type"] != "tool_use");
            others.cloned().collect()
        }
    }
}

/// A route of 65,536 tokens to one provider of this wire.
pub(super) fn provider(wire: Wire) -> (TcpListener, Config) {
    let http = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut cfg = routes();
    let route = &mut cfg.routes[0];
    (route.context, route.output, route.limit) = (65536, 8192, 1 << 40);
    cfg.upstreams[1].wire = wire;
    cfg.upstreams[1].base_url = format!("http://{}/v1", http.local_addr().unwrap());
    (http, cfg)
}

/// A new project in this folder. It wants the program of its tools, which
/// nothing starts here.
pub(super) fn project(dir: &Path) -> Workspace {
    let tool = std::env::current_exe().unwrap();
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(tool.with_file_name("agents-tool"))
        .unwrap();
    let project = dir.join("project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    Workspace::open(&project, true).unwrap()
}

/// A person who would deny each call. The tool of these tests is an empty file,
/// so its look fails first and the model reads that. No question comes, and what
/// the app is told has to be free of thoughts.
#[derive(Debug)]
struct Person(Arc<Mutex<String>>);

impl Approval for Person {
    fn confirm(&self, action: &Action, look: &Look, asker: Option<&Asker>) -> Result<bool> {
        let mut asked = self.0.lock().unwrap();
        asked.push_str(&format!("{action:?} {look:?} {asker:?}"));
        Ok(false)
    }
}

/// One prompt of a chat: the client, the gateway and a provider that gives
/// these replies. Returns the end, each request that the provider got with its
/// head, and all that the run told the app and the person.
fn converse(
    (http, cfg): (TcpListener, Config),
    streaming: bool,
    prior: &[Round],
    replies: &[(&str, String)],
) -> (Result<String>, Vec<(String, Value)>, String) {
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let asked = Arc::new(Mutex::new(String::new()));
    let workspace = project(dir.path());
    let path = dir.path().join("model.sock");
    let socket = listen(&path).unwrap();
    use rustix::net::sockopt::{Timeout, set_socket_timeout};
    let limit = Some(Duration::from_secs(30));
    set_socket_timeout(&socket.listener, Timeout::Recv, limit).unwrap();
    let run = Run {
        gateway: path,
        model: "a".into(),
        instructions: "Edit files.".into(),
        workspace: Some(workspace.with_approval(Person(asked.clone())).unwrap()),
        allowed: None,
        #[cfg(feature = "worker")]
        task: None,
        reviewer: false,
        delegates: false,
        max_turns: 20,
        budget: 50000,
        timeout: Duration::from_secs(60),
    };
    let gateway = Gateway::new(cfg);
    let mut told = String::new();
    let (end, sent) = std::thread::scope(|scope| {
        // The client asks for the route, for the tools, and then the model.
        scope.spawn(|| {
            for _ in 0..replies.len() + 2 {
                let Ok((client, _)) = socket.listener.accept() else {
                    break;
                };
                let _ = gateway.serve(client);
            }
        });
        let provider = scope.spawn(|| {
            let replies = replies.iter();
            let sent = replies.map(|(status, reply)| provide(&http, status, reply));
            sent.collect::<Vec<_>>()
        });
        let still = AtomicBool::new(false);
        let mut emit = |event: Progress| {
            told.push_str(&format!("{event:?}\n"));
            Ok(())
        };
        let end = if streaming {
            run.perform_stream("Go on", prior, &still, &mut emit)
        } else {
            run.perform("Go on", prior, &still, &mut emit)
        };
        (end, provider.join().unwrap())
    });
    let read = |(head, body): (String, String)| (head, serde_json::from_str(&body).unwrap());
    told.push_str(&asked.lock().unwrap());
    (end, sent.into_iter().map(read).collect(), told)
}

/// The answer that ends a prompt.
fn done(wire: Wire, streaming: bool) -> String {
    if streaming {
        chat_chunks(&[json!({"content":"Done"})], "stop")
    } else {
        said(wire, "Done")
    }
}

/// The model thinks before two calls and then answers.
#[test]
fn a_model_gets_its_thoughts_and_its_text_back_beside_each_call() {
    let mut lost = Vec::new();
    for ((wire, streaming, first), (_, _, second)) in forms(1).into_iter().zip(forms(2)) {
        let replies = [
            replied(wire, streaming, &first, "c1"),
            replied(wire, streaming, &second, "c2"),
            done(wire, streaming),
        ]
        .map(|reply| ("200 OK", reply));
        let (end, sent, _) = converse(provider(wire), streaming, &[], &replies);
        assert_eq!(end.unwrap(), "Done", "{wire:?}");
        assert_eq!(sent.len(), 3);
        for (i, (_, body)) in sent.iter().enumerate() {
            for (id, words) in [("c1", &first), ("c2", &second)].iter().take(i) {
                if !body.to_string().contains(id) {
                    lost.push(format!("{wire:?}: request {i} has no call {id}"));
                } else if beside(wire, body, id) != **words {
                    let got = beside(wire, body, id);
                    lost.push(format!("{wire:?}: request {i}, call {id}: {got}"));
                }
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// The start of a request with one call, up to its tools, as the gateway sent
/// it before it knew of thoughts.
const BEFORE: [(Wire, &str); 3] = [
    (
        Wire::ChatCompletions,
        r#"{"max_tokens":8192,"messages":[{"content":"Answer","role":"system"},{"content":"Greet","role":"user"},{"content":null,"role":"assistant","tool_calls":[{"function":{"arguments":"{\"content\":\"value\",\"path\":\"file\"}","name":"write_file"},"id":"c1","type":"function"}]},{"content":"{\"ok\":true,\"output\":\"written\"}","role":"tool","tool_call_id":"c1"}],"model":"thing","parallel_tool_calls":false,"stream":false,"tool_choice":"none","#,
    ),
    (
        Wire::Responses,
        r#"{"input":[{"content":"Greet","role":"user"},{"arguments":"{\"content\":\"value\",\"path\":\"file\"}","call_id":"c1","name":"write_file","type":"function_call"},{"call_id":"c1","output":"{\"ok\":true,\"output\":\"written\"}","type":"function_call_output"}],"instructions":"Answer","max_output_tokens":8192,"model":"thing","parallel_tool_calls":false,"store":false,"stream":false,"tool_choice":"none","#,
    ),
    (
        Wire::Messages,
        r#"{"max_tokens":8192,"messages":[{"content":"Greet","role":"user"},{"content":[{"id":"c1","input":{"content":"value","path":"file"},"name":"write_file","type":"tool_use"}],"role":"assistant"},{"content":[{"content":"{\"ok\":true,\"output\":\"written\"}","is_error":false,"tool_use_id":"c1","type":"tool_result"}],"role":"user"}],"model":"thing","stream":false,"system":"Answer","tool_choice":{"type":"none"},"#,
    ),
];

/// The request of a client from before thoughts, with one call behind it.
fn written(cfg: &Config) -> Request {
    let action = Action::WriteFile {
        path: "file".into(),
        content: "value".into(),
    };
    Request {
        history: vec![exchange("c1".into(), action, "written".into())],
        ..plain(cfg.quote("a").unwrap())
    }
}

/// Send one request to this provider. Returns the reply and what it got.
fn one(
    (http, cfg): (TcpListener, Config),
    request: Request,
    reply: &str,
) -> (Response, String, String) {
    let gateway = Gateway::new(cfg);
    std::thread::scope(|scope| {
        let provider = scope.spawn(|| provide(&http, "200 OK", reply));
        let response = gateway.exchange(Inquiry::Native(request), None).unwrap();
        let (head, body) = provider.join().unwrap();
        (response, head, body)
    })
}

/// Text beside a call is no thought. Without one nothing goes back, also when
/// the client asks for thoughts.
#[test]
fn a_reply_without_a_thought_changes_no_byte() {
    for ((wire, before), asks) in BEFORE.into_iter().flat_map(|b| [(b, false), (b, true)]) {
        let place = provider(wire);
        let mut request = written(&place.1);
        let frame = serde_json::to_string(&request).unwrap();
        assert!(frame.ends_with(r#""result":{"ok":true,"output":"written"}}]}"#));
        request.thoughts = asks.then(Vec::new);
        let words = match wire {
            Wire::ChatCompletions => json!({"content":"I look."}),
            Wire::Responses => {
                json!([{"type":"message","role":"assistant","content":[{"type":"output_text","text":"I look."}]}])
            }
            Wire::Messages => json!([{"type":"text","text":"I look."}]),
        };
        let (response, head, body) = one(place, request, &replied(wire, false, &words, "c2"));
        let (start, _) = body.split_once(r#""tools":"#).unwrap();
        assert_eq!(start, before, "{wire:?}");
        assert!(!head.to_lowercase().contains("anthropic-beta"), "{head}");
        assert_eq!(
            serde_json::to_string(&response).unwrap(),
            r#"{"billed":{"bill":{"input":12,"output":3,"units":0},"content":{"call":{"id":"c2","action":{"write_file":{"path":"file","content":"value"}}}}}}"#
        );
    }
}

/// A thought that upstream `x` gave for the model of the route.
fn thought(call: &str, said: Value) -> Thoughts {
    Thoughts {
        call: call.into(),
        upstream: "x".into(),
        model: "thing".into(),
        said,
    }
}

/// Each form once: a stream only changes how the reply comes.
fn whole_forms(n: usize) -> impl Iterator<Item = (Wire, Value)> {
    let forms = forms(n).into_iter().filter(|(_, streaming, _)| !streaming);
    forms.map(|(wire, _, said)| (wire, said))
}

/// Forty calls with a thought before each. Large results become lines, and
/// large calls go with their rounds.
#[test]
fn a_reduced_request_keeps_the_thoughts_of_the_calls_it_keeps() {
    for (form, (wire, _)) in whole_forms(0).enumerate() {
        let said = |i: usize| whole_forms(i).nth(form).unwrap().1;
        for large_calls in [false, true] {
            let (_, cfg) = provider(wire);
            let mut request = plain(cfg.quote("a").unwrap());
            request.tools = vec![Tool::ReadFile, Tool::EditFile];
            let mut thoughts = Vec::new();
            for i in 0..40 {
                let (action, output) = if large_calls {
                    let action = Action::EditFile {
                        path: "a.txt".into(),
                        before: "\"o\"\n".repeat(200),
                        after: "\"n\"\n".repeat(200),
                    };
                    (action, "edited".into())
                } else {
                    let action = Action::ReadFile {
                        path: format!("{i}.txt"),
                        offset: 0,
                        limit: 1000,
                    };
                    let text = "x\n".repeat(2500);
                    (action, format!("[lines 1 to 2500 of 2500]\n{text}"))
                };
                request
                    .history
                    .push(exchange(format!("call{i}"), action, output));
                thoughts.push(thought(&format!("call{i}"), said(i)));
            }
            request.thoughts = Some(thoughts);
            // The client makes room by the same rule before the gateway does.
            let framed = request.clone().framed(false, &Touched::new()).unwrap();
            let mut rounds = framed.history.iter();
            let left = framed.thoughts.as_ref().unwrap();
            assert_eq!(left.len(), framed.history.len());
            assert!(left.iter().all(|t| t.lead(rounds.next().unwrap())));
            for request in [&request, &framed] {
                let packet =
                    wire::encode(&cfg.routes[0], &cfg.upstreams[1], request, false).unwrap();
                assert!(packet.len() <= BUDGET);
                let body: Value = serde_json::from_slice(&packet).unwrap();
                let (calls, _) = dialogue(wire, &body);
                assert_eq!(calls.len() < 40, large_calls, "{}", calls.len());
                assert!(!calls.is_empty());
                for id in &calls {
                    let i = id["call".len()..].parse().unwrap();
                    assert_eq!(beside(wire, &body, id), said(i), "{wire:?} {id}");
                }
                let marks = |value: &Value| value.to_string().matches(MARK).count();
                assert_eq!(marks(&body), calls.len() * marks(&said(0)));
            }
        }
    }
}

/// Without room for its thoughts a request is the one of before them. A task
/// loses the oldest ones first.
#[test]
fn a_request_goes_on_without_thoughts_that_have_no_room() {
    for (wire, _) in BEFORE {
        let (_, cfg) = provider(wire);
        let (route, upstream) = (&cfg.routes[0], &cfg.upstreams[1]);
        let long = |n: usize| {
            let plan = "p".repeat(n);
            match wire {
                Wire::ChatCompletions => json!({"reasoning":plan}),
                Wire::Responses => json!([{"type":"reasoning","encrypted_content":plan}]),
                Wire::Messages => json!([{"type":"thinking","thinking":"","signature":plan}]),
            }
        };
        let chat = written(&cfg);
        let mut asked = chat.clone();
        asked.thoughts = Some(vec![thought("c1", long(BUDGET))]);
        let framed = asked.framed(false, &Touched::new()).unwrap();
        assert_eq!(
            (framed.history.len(), framed.thoughts.unwrap().len()),
            (1, 0)
        );
        let mut task = chat.clone();
        task.fields = vec![Field {
            name: "done".into(),
            kind: Kind::Flag,
            required: true,
        }];
        for bare in [chat, task.clone()] {
            let mut request = bare.clone();
            request.thoughts = Some(vec![thought("c1", long(BUDGET))]);
            assert_eq!(
                wire::encode(route, upstream, &request, false).unwrap(),
                wire::encode(route, upstream, &bare, false).unwrap()
            );
        }
        let round = task.history.remove(0);
        for i in 0..40 {
            let mut entry = round.entries()[0].clone();
            entry.call.id = format!("c{i}");
            task.history.push(ToolRound::Single(entry));
            let thoughts = task.thoughts.get_or_insert_default();
            thoughts.push(thought(&format!("c{i}"), long(2000)));
        }
        let task = task.framed(false, &Touched::new()).unwrap();
        let packet = wire::encode(route, upstream, &task, false).unwrap();
        assert!(packet.len() <= BUDGET && packet.len() + 12_000 > BUDGET);
        let body = serde_json::from_slice(&packet).unwrap();
        let left = task.thoughts.unwrap().len();
        assert!((15..30).contains(&left), "{left}");
        assert_eq!(task.history.len(), 40);
        for i in 0..40 {
            let said = beside(wire, &body, &format!("c{i}"));
            let kept = said == long(2000);
            assert_eq!(kept, i >= 40 - left, "{wire:?} {i}");
        }
    }
}

/// The person can change the model, and the gateway goes to the next upstream
/// when the first one is busy.
#[test]
fn only_the_model_at_the_upstream_that_thought_gets_it_back() {
    for (wire, said) in whole_forms(1) {
        let (first, mut cfg) = provider(wire);
        let second = TcpListener::bind("127.0.0.1:0").unwrap();
        cfg.upstreams[0].wire = wire;
        cfg.upstreams[0].base_url = format!("http://{}/v1", second.local_addr().unwrap());
        let bare = written(&cfg);
        let plain = wire::encode(&cfg.routes[0], &cfg.upstreams[1], &bare, false).unwrap();
        for (upstream, model) in [("y", "thing"), ("x", "other")] {
            let mut request = bare.clone();
            request.thoughts = Some(vec![Thoughts {
                upstream: upstream.into(),
                model: model.into(),
                ..thought("c1", said.clone())
            }]);
            assert_eq!(
                wire::encode(&cfg.routes[0], &cfg.upstreams[1], &request, false).unwrap(),
                plain
            );
        }
        let mut request = bare;
        request.thoughts = Some(vec![thought("c1", said.clone())]);
        let gateway = Gateway::new(cfg);
        let (busy, next, response) = std::thread::scope(|scope| {
            let busy = scope.spawn(|| provide(&first, "429 Too Many Requests", "{}"));
            let next =
                scope.spawn(|| provide(&second, "200 OK", &replied(wire, false, &said, "c2")));
            let response = gateway.exchange(Inquiry::Native(request), None).unwrap();
            (busy.join().unwrap(), next.join().unwrap(), response)
        });
        let body = serde_json::from_str(&busy.1).unwrap();
        assert_eq!(beside(wire, &body, "c1"), said);
        assert_eq!(next.1.as_bytes(), plain, "{wire:?}");
        assert!(!next.0.to_lowercase().contains("anthropic-beta"));
        // The thought of this reply belongs to the second upstream.
        let Response::Billed { thoughts, .. } = response else {
            panic!("{response:?}")
        };
        let thoughts = thoughts.unwrap();
        assert_eq!((&*thoughts.call, &*thoughts.upstream), ("c2", "y"));
        assert_eq!(thoughts.said, said);
    }
}

/// A model can refuse a thought when something before it has changed. That
/// bills nothing.
#[test]
fn a_call_goes_on_without_thoughts_that_its_provider_refuses() {
    for (wire, said) in whole_forms(1) {
        let (http, cfg) = provider(wire);
        let bare = written(&cfg);
        let plain = wire::encode(&cfg.routes[0], &cfg.upstreams[1], &bare, false).unwrap();
        let mut request = bare.clone();
        request.thoughts = Some(vec![thought("c1", said.clone())]);
        let gateway = Gateway::new(cfg);
        let ask = |request: &Request, statuses: &[&str]| {
            std::thread::scope(|scope| {
                let provider = scope.spawn(|| {
                    let reply = |status: &&str| match *status {
                        "200 OK" => replied(wire, false, &said, "c2"),
                        _ => json!({"error":{"message":MARK}}).to_string(),
                    };
                    let sent = statuses.iter().map(|s| provide(&http, s, &reply(s)).1);
                    sent.collect::<Vec<_>>()
                });
                let request = Inquiry::Native(request.clone());
                let response = gateway.exchange(request, None).unwrap();
                (response, provider.join().unwrap())
            })
        };
        for status in ["400 Bad Request", "422 Unprocessable Content"] {
            let (response, sent) = ask(&request, &[status, "200 OK"]);
            assert!(sent[0].contains(MARK));
            assert_eq!(sent[1].as_bytes(), plain, "{wire:?}");
            // The new thought still goes to the client.
            assert!(matches!(
                response,
                Response::Billed {
                    thoughts: Some(_),
                    ..
                }
            ));
            // Without a thought in the request the refusal stands.
            let (response, _) = ask(&bare, &[status]);
            assert!(
                matches!(&response, Response::Refused(s) if s.len() == 17),
                "{response:?}"
            );
        }
        let (response, _) = ask(&request, &["401 Unauthorized"]);
        assert!(matches!(&response, Response::Refused(s) if s == "provider-http-401"));
        assert_eq!(gateway.tokens.lock().unwrap()["a"], 30);
    }
}

/// Only Messages has a switch for a thought that no longer fits. Without it
/// such a request fails.
#[test]
fn a_provider_may_leave_out_a_thought_whose_past_has_changed() {
    for (wire, said) in whole_forms(1) {
        let place = provider(wire);
        let mut request = written(&place.1);
        request.thoughts = Some(vec![thought("c1", said.clone())]);
        let (_, head, body) = one(place, request, &replied(wire, false, &said, "c2"));
        let body: Value = serde_json::from_str(&body).unwrap();
        let head = head.to_lowercase();
        let header = head.contains("anthropic-beta: thinking-binding-controls-2026-08-01\r\n");
        assert_eq!(header, wire == Wire::Messages);
        let switch =
            json!({"type":"adaptive","block_binding":{"prefix_mismatch_behavior":"drop_block"}});
        assert_eq!(body.get("thinking"), header.then_some(&switch));
    }
}

/// The app and the person see the text beside a call, as before. What the app
/// saves of a prompt is its text and its answer, so a chat that is opened
/// again goes on without the thoughts.
#[test]
fn no_view_question_or_later_prompt_holds_a_thought() {
    for (wire, streaming, words) in forms(1) {
        let replies = [
            replied(wire, streaming, &words, "c1"),
            done(wire, streaming),
        ]
        .map(|reply| ("200 OK", reply));
        let (end, sent, told) = converse(provider(wire), streaming, &[], &replies);
        assert!(sent[1].1.to_string().contains(MARK));
        assert!(told.contains("WriteFile") && told.contains("Charged"));
        let shown = told.replace("\")\nDelta(\"", "");
        assert_eq!(shown.contains("Step 1 comes first."), streaming, "{told}");
        assert!(!told.contains(MARK), "{told}");
        let prior = [Round {
            prompt: "Go on".into(),
            answer: end.unwrap(),
        }];
        let (end, again, _) = converse(provider(wire), streaming, &prior, &replies[1..]);
        assert_eq!(end.unwrap(), "Done");
        assert!(!again[0].1.to_string().contains(MARK));
        assert!(again[0].1.get("thinking").is_none());

        let cfg = provider(wire).1;
        let mut request = written(&cfg);
        request.thoughts = Some(vec![thought("c1", words)]);
        assert!(!format!("{:?}", Command::Stream(request)).contains(MARK));
    }
}

/// The history does not hold a refused reply, and its ID can be that of an
/// earlier call.
#[test]
fn a_refused_reply_leaves_no_thought() {
    for ((wire, streaming, first), (_, _, second)) in forms(1).into_iter().zip(forms(2)) {
        let replies = [
            replied(wire, streaming, &first, "c1"),
            replied(wire, streaming, &second, "c1"),
            done(wire, streaming),
        ]
        .map(|reply| ("200 OK", reply));
        let (end, sent, told) = converse(provider(wire), streaming, &[], &replies);
        assert_eq!(end.unwrap(), "Done");
        assert!(told.contains("reused-id") && !told.contains(MARK));
        assert_eq!(beside(wire, &sent[2].1, "c1"), first);
        assert!(!sent[2].1.to_string().contains(&format!("{MARK} 2")));
    }
}

#[test]
fn a_credential_in_a_thought_never_leaves() {
    let key = credential();
    for (wire, streaming, words) in forms(1) {
        let mut cfg = provider(wire).1;
        cfg.upstreams[1].secret = Some(Zeroizing::new(key.clone()));
        let written = serde_json::to_string(&key).unwrap();
        // The stream cuts the start of each text.
        let words = words.to_string().replace(MARK, written.trim_matches('"'));
        let words: Value = serde_json::from_str(&words).unwrap();
        let reply = replied(wire, streaming, &words, "c1");
        for reply in [reply.replace("synthetic", "\\u0073ynthetic"), reply] {
            let (response, told) = if streaming {
                let mut told = String::new();
                let response = stream::chat(
                    &cfg.routes[0],
                    &cfg.upstreams[1],
                    reply.as_bytes(),
                    false,
                    |text| {
                        told.push_str(&text);
                        Ok(())
                    },
                );
                (response, told)
            } else {
                let (http, mut cfg) = provider(wire);
                cfg.upstreams[1].secret = Some(Zeroizing::new(key.clone()));
                let mut request = plain(cfg.quote("a").unwrap());
                request.thoughts = Some(vec![]);
                (one((http, cfg), request, &reply).0, String::new())
            };
            assert!(
                match &response {
                    Response::Billed {
                        content: Content::Invalid,
                        thoughts: None,
                        ..
                    } => streaming,
                    Response::Uncertain(reason) => reason == "private-provider-reply",
                    _ => false,
                },
                "{wire:?} released a reply"
            );
            assert!(!told.contains(&key));
        }
    }
}

/// A client from before thoughts refuses a reply that has them. It goes on as
/// before, also when a model on Messages thinks.
#[test]
fn only_a_client_that_asks_gets_the_thoughts() {
    for (wire, words) in whole_forms(1) {
        let reply = replied(wire, false, &words, "c2");
        for asks in [false, true] {
            let place = provider(wire);
            let mut request = written(&place.1);
            request.thoughts = asks.then(Vec::new);
            let frame = serde_json::to_value(&request).unwrap();
            assert_eq!(frame.get("thoughts").is_some(), asks);
            let response = one(place, request, &reply).0;
            let mut frame = serde_json::to_value(&response).unwrap();
            let thoughts = frame["billed"].as_object_mut().unwrap().remove("thoughts");
            assert_eq!(
                frame["billed"],
                json!({"bill":{"input":12,"output":3,"units":0},"content":{"call":{"id":"c2",
                    "action":{"write_file":{"path":"file","content":"value"}}}}})
            );
            let given = json!({"call":"c2","upstream":"x","model":"thing","said":words});
            assert_eq!(thoughts, asks.then_some(given));
        }
    }
    // A thought before an answer ends with it.
    let answer = whole(
        json!({"role":"assistant","stop_reason":"end_turn","content":[
        {"type":"thinking","thinking":MARK,"signature":"s"},{"type":"text","text":"Hello"}]}),
    );
    let place = provider(Wire::Messages);
    let mut request = written(&place.1);
    request.thoughts = Some(vec![]);
    let response = one(place, request, &answer).0;
    assert!(
        matches!(&response, Response::Billed { content: Content::Answer(text), thoughts: None, .. } if text == "Hello")
    );
}

/// It stands on the message of all the calls. A provider that repeats it as
/// plain text gets one form of it back.
#[test]
fn a_group_of_reads_has_one_thought_before_it() {
    let (wire, words) = whole_forms(1).next().unwrap();
    let cfg = provider(wire).1;
    let call = |id: &str| json!({"id":id,"type":"function","function":{"name":"list_files","arguments":"{\"path\":\".\"}"}});
    let mut message = words.clone();
    message["role"] = json!("assistant");
    message["reasoning"] = json!("The same again.");
    message["tool_calls"] = json!([call("c4"), call("c1")]);
    let reply = whole(json!({"choices":[{"finish_reason":"tool_calls","message":message}]}));
    let (route, upstream) = (&cfg.routes[0], &cfg.upstreams[1]);
    let (response, _) = wire::decode(route, upstream, reply.as_bytes(), true);
    let Response::Billed {
        content: Content::Reads(calls),
        thoughts: Some(thoughts),
        ..
    } = response
    else {
        panic!("{response:?}")
    };
    let entries = calls.into_iter().map(|call| Exchange {
        call,
        result: Observation {
            ok: true,
            output: "a.rs".into(),
        },
    });
    let mut request = plain(cfg.quote("a").unwrap());
    request.version = 2;
    request.tools = vec![Tool::ListFiles];
    request.history = vec![ToolRound::Batch(entries.collect())];
    request.thoughts = Some(vec![*thoughts]);
    let packet = wire::encode(route, upstream, &request, false).unwrap();
    let body = serde_json::from_slice(&packet).unwrap();
    assert_eq!(beside(wire, &body, "c4"), words);
}
