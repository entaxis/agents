//! Run both installed clients in their normal sandbox against an offline model.
use agents_runtime::native::{Progress, Run, protocol::Round, sandbox::Workspace, vendor};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

mod terminal;

struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn routes(port: u16) -> Value {
    let upstream = |wire: &str| {
        json!({"name":wire,"wire":wire,
        "base_url":format!("http://127.0.0.1:{port}/v1"), "credential":{"kind":"local"}})
    };
    let route = |agent: &str, wire: &str| {
        json!({"alias":format!("{agent}-test"),
        "upstreams":[wire],"model":format!("engine-{agent}"),"limit":0,"context":524288,"output":8192,
        "prompt_micros_per_million":10000,"completion_micros_per_million":20000})
    };
    json!({"version":1,"routes":[route("codex","responses"),route("claude","messages")],
        "upstreams":[upstream("responses"),upstream("messages")]})
}

const ANSWER: &str = "diagnostic result";

fn responses() -> Vec<Value> {
    let message = json!({"type":"message","role":"assistant","id":"msg_X","status":"completed",
        "content":[{"type":"output_text","text":ANSWER,"annotations":[]}]});
    let response = json!({"id":"resp_X","object":"response","created_at":1,"model":"engine-codex","status":"completed",
        "output":[message],"usage":{"input_tokens":100,"output_tokens":10,"total_tokens":110}});
    vec![
        json!({"type":"response.created","response":{"id":"resp_X","object":"response","model":"engine-codex","status":"in_progress","output":[]}}),
        json!({"type":"response.output_item.added","output_index":0,"item":{"id":"msg_X","type":"message","role":"assistant","status":"in_progress","content":[]}}),
        json!({"type":"response.content_part.added","item_id":"msg_X","output_index":0,"content_index":0,"part":{"type":"output_text","text":"","annotations":[]}}),
        json!({"type":"response.output_text.delta","item_id":"msg_X","output_index":0,"content_index":0,"delta":ANSWER}),
        json!({"type":"response.output_text.done","item_id":"msg_X","output_index":0,"content_index":0,"text":ANSWER}),
        json!({"type":"response.output_item.done","output_index":0,"item":message}),
        json!({"type":"response.completed","response":response}),
    ]
}

fn messages() -> Vec<Value> {
    vec![
        json!({"type":"message_start","message":{"type":"message","id":"msg_Y","role":"assistant","model":"engine-claude",
            "content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":100,"output_tokens":0}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":ANSWER}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":10}}),
        json!({"type":"message_stop"}),
    ]
}

fn serve(mut stream: TcpStream, displayed: &mpsc::Receiver<()>, request: usize) {
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let path = line.split_whitespace().nth(1).unwrap().to_owned();
    let mut length = None;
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
            length = Some(value.trim().parse::<u64>().unwrap());
        }
    }
    let body: Value = serde_json::from_reader(reader.take(length.unwrap())).unwrap();
    let frames = match path.as_str() {
        "/v1/responses" => {
            assert_eq!(body["model"], "engine-codex");
            assert!(
                body["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|tool| tool["type"] != "namespace")
            );
            responses()
        }
        "/v1/messages" => {
            assert_eq!(body["model"], "engine-claude");
            messages()
        }
        _ => panic!("unexpected HTTP path"),
    };
    assert_eq!(body["stream"], true);
    let text = body.to_string();
    if request < 4 {
        assert!(text.contains("context-marker-73") && text.contains("question-marker-24"));
    } else {
        // A new agent must not see the previous agent's answer. Its own
        // follow-up must contain exactly the completed exchange.
        let follow_up = request % 2 == 1;
        assert!(text.contains("first-question-24"));
        assert_eq!(text.contains("follow-up-73"), follow_up);
        assert_eq!(text.contains(ANSWER), follow_up);
        assert_eq!(path == "/v1/responses", request < 6);
    }
    let data: String = frames
        .into_iter()
        .map(|event| {
            format!(
                "event: {}\ndata: {event}\n\n",
                event["type"].as_str().unwrap()
            )
        })
        .collect();
    let split = data.find(ANSWER).unwrap();
    let (preview, final_events) = data.split_at(split + data[split..].find("\n\n").unwrap() + 2);
    write!(stream,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{preview}",data.len()).unwrap();
    // The test provider cannot finish until the terminal gets the first
    // answer delta. A buffered implementation fails this check.
    displayed
        .recv_timeout(Duration::from_secs(8))
        .expect("preview before settlement");
    stream.write_all(final_events.as_bytes()).unwrap();
}

fn main() {
    let temp = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(env::home_dir().unwrap().join(".local/state"))
        .unwrap();
    let socket = temp.path().join("gateway.sock");
    let config = temp.path().join("model.json");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    fs::write(
        &config,
        routes(listener.local_addr().unwrap().port()).to_string(),
    )
    .unwrap();
    let (display, displayed) = mpsc::channel();
    let fixture = thread::spawn(move || {
        for request in 0..8 {
            serve(listener.accept().unwrap().0, &displayed, request);
        }
    });
    let mut gateway = Service(
        Command::new(env::current_exe().unwrap().with_file_name("agents-gateway"))
            .env_clear()
            .arg("--config")
            .arg(config)
            .arg("--socket")
            .arg(&socket)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(gateway.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert!(ready.starts_with("ready "));
    let workspace = temp.path().join("workspace");
    fs::create_dir_all(workspace.join(".git")).unwrap();
    for (agent, interrupt) in [
        ("codex", false),
        ("claude", false),
        ("codex", true),
        ("claude", true),
    ] {
        let run = Run {
            gateway: socket.clone(),
            model: format!("{agent}-test"),
            instructions: "Reply briefly.".into(),
            workspace: Some(Workspace::open(&workspace, false).unwrap()),
            allowed: None,
            #[cfg(feature = "worker")]
            task: None,
            reviewer: true,
            delegates: false,
            max_turns: 2,
            budget: 100000,
            timeout: Duration::from_secs(30),
        };
        let prior = [Round {
            prompt: "What did you observe?".into(),
            answer: "context-marker-73".into(),
        }];
        let mut streamed = String::new();
        let mut used = 0;
        let cancelled = AtomicBool::new(false);
        let answer = vendor::perform(agent, &run, "question-marker-24", &prior, &cancelled, |p| {
            match p {
                Progress::Delta(text) => {
                    streamed.push_str(&text);
                    cancelled.store(interrupt, Ordering::Release);
                    display.send(()).unwrap();
                }
                Progress::Charged(usage) => {
                    assert_eq!((usage.input, usage.output), (100, 10));
                    used = usage.units;
                }
                _ => (),
            }
            Ok(())
        });
        if interrupt {
            assert_eq!(answer.unwrap_err(), "cancelled");
        } else {
            assert_eq!(
                answer.unwrap_or_else(|reason| panic!("{agent} failed {reason}")),
                ANSWER
            );
        }
        assert_eq!(streamed, ANSWER);
        assert!(used > 0);
        println!(
            "{agent} follow-up, preview, charge and {}",
            if interrupt { "cancel" } else { "answer" }
        );
    }
    let mut client = Command::new(env::current_exe().unwrap().with_file_name("entaxis-chat"));
    client
        .env("AGENTS_GATEWAY", socket)
        .env("XDG_STATE_HOME", temp.path().join("state"))
        .args([
            "--native",
            "--agent",
            "codex",
            "--model",
            "codex-test",
            "--workspace",
        ])
        .arg(&workspace);
    terminal::drive(&mut client, |writer, frame| {
        frame("Enter sends");
        for agent in ["codex", "claude"] {
            if agent == "claude" {
                writer.write_all(b"/agent claude\r").unwrap();
                frame("Claude Code · choose a route");
                writer.write_all(b"\r").unwrap();
                frame("New chat");
            }
            for prompt in ["first-question-24", "follow-up-73"] {
                write!(writer, "{prompt}\r").unwrap();
                frame(ANSWER);
                display.send(()).unwrap();
                frame("Enter sends");
            }
            println!("{agent} terminal prompt and follow-up");
        }
        writer.write_all(b"\x04").unwrap();
    });
    fixture.join().unwrap();
}
