//! A reply that ends at the output limit of its route.
use super::{
    thoughts::{project, provider},
    *,
};
use agents_runtime::native::{Progress, Run, delegate::PART};
use std::sync::atomic::{AtomicBool, Ordering};

const HALF: &str = "The first half of it";

/// A reply of this text alone. `cut` says whether it reached the output limit.
fn text(wire: Wire, streaming: bool, text: &str, cut: bool) -> String {
    let end = |all, part| if cut { part } else { all };
    if streaming {
        return chat_chunks(&[json!({"content":text})], end("stop", "length"));
    }
    whole(match wire {
        Wire::ChatCompletions => json!({"choices":[{"finish_reason":end("stop", "length"),
            "message":{"role":"assistant","content":text}}]}),
        Wire::Responses => json!({"status":end("completed", "incomplete"),
            "incomplete_details":cut.then(|| json!({"reason":"max_output_tokens"})),
            "output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]}]}),
        Wire::Messages => json!({"role":"assistant","stop_reason":end("end_turn", "max_tokens"),
            "content":[{"type":"text","text":text}]}),
    })
}

/// A chat without a project.
fn chat() -> Run {
    Run {
        gateway: "".into(),
        model: "a".into(),
        instructions: "Answer.".into(),
        workspace: None,
        allowed: None,
        #[cfg(feature = "worker")]
        task: None,
        reviewer: false,
        delegates: false,
        max_turns: 20,
        budget: 50000,
        timeout: Duration::from_secs(60),
    }
}

/// Hold a chat of these prompts with a real gateway, whose provider answers each
/// request with `reply`. Returns the end of each prompt, each request that the
/// provider got, and all that the app was told.
fn hold(
    (http, cfg): (TcpListener, Config),
    streaming: bool,
    run: impl FnOnce(&Path) -> Run,
    prompts: &[&str],
    reply: impl Fn(&Value) -> String + Sync,
) -> (Vec<Result<String>>, Vec<Value>, String) {
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let path = dir.path().join("model.sock");
    let socket = listen(&path).unwrap();
    let run = Run {
        gateway: path.clone(),
        ..run(dir.path())
    };
    let gateway = Gateway::new(cfg);
    let ended = AtomicBool::new(false);
    let over = || ended.load(Ordering::SeqCst);
    let mut told = String::new();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while let Ok((client, _)) = socket.listener.accept() {
                if over() {
                    break;
                }
                scope.spawn(|| gateway.serve(client));
            }
        });
        let provider = scope.spawn(|| {
            let mut sent = Vec::new();
            loop {
                let (upstream, _, body) = receive(&http);
                if over() {
                    return sent;
                }
                let body = serde_json::from_str(&body).unwrap();
                answer(upstream, "200 OK", &reply(&body));
                sent.push(body);
            }
        });
        let still = AtomicBool::new(false);
        let mut prior = Vec::new();
        let mut ends = Vec::new();
        for prompt in prompts {
            let emit = |event: Progress| {
                told.push_str(&format!("{event:?}\n"));
                Ok(())
            };
            let end = if streaming {
                run.perform_stream(prompt, &prior, &still, emit)
            } else {
                run.perform(prompt, &prior, &still, emit)
            };
            prior.push(Round {
                prompt: prompt.to_string(),
                answer: end.clone().unwrap_or_else(|why| why),
            });
            ends.push(end);
        }
        // One more request ends the provider, one more connection the gateway.
        ended.store(true, Ordering::SeqCst);
        drop(std::os::unix::net::UnixStream::connect(&path));
        let mut last = std::net::TcpStream::connect(http.local_addr().unwrap()).unwrap();
        last.write_all(b"POST / HTTP/1.1\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
        (ends, provider.join().unwrap(), told)
    })
}

/// The person pays the text once, keeps it and gets the rest with the next
/// prompt. The case was met with a chat without a project.
#[test]
fn a_text_that_was_cut_off_is_the_answer() {
    for (wire, streaming) in [
        (Wire::ChatCompletions, true),
        (Wire::ChatCompletions, false),
        (Wire::Responses, false),
        (Wire::Messages, false),
    ] {
        let reply = |body: &Value| {
            let more = body.to_string().contains("Give me the rest");
            let part = if more { "and the rest." } else { HALF };
            text(wire, streaming, part, !more)
        };
        let prompts = ["Explain it", "Give me the rest"];
        let (ends, sent, told) = hold(provider(wire), streaming, |_| chat(), &prompts, reply);
        assert_eq!(sent.len(), 2, "{wire:?}: {ends:?}");
        assert_eq!(ends, [Ok(HALF.into()), Ok("and the rest.".into())]);
        assert!(sent[1].to_string().contains(HALF), "{}", sent[1]);
        assert_eq!(told.matches("Cut(3)").count(), 1, "{told}");
    }
}

/// The chat reads what the sub-agent has, with a note, and nobody pays twice.
#[test]
fn a_report_that_was_cut_off_goes_to_the_chat() {
    let reply = |body: &Value| {
        let messages = body["messages"].as_array().unwrap();
        let prompt = messages.iter().find(|m| m["role"] == "user").unwrap();
        if prompt["content"].as_str().unwrap().starts_with(PART) {
            return text(Wire::ChatCompletions, true, HALF, true);
        }
        if messages.last().unwrap()["role"] == "tool" {
            return text(Wire::ChatCompletions, true, "Done", false);
        }
        let tasks = json!({"tasks":[{"title":"Start","instruction":"Explain the start."}]});
        let call = json!({"index":0,"id":"c1","type":"function",
            "function":{"name":"delegate","arguments":tasks.to_string()}});
        chat_chunks(&[json!({"tool_calls":[call]})], "tool_calls")
    };
    let run = |dir: &Path| Run {
        workspace: Some(project(dir)),
        delegates: true,
        ..chat()
    };
    let place = provider(Wire::ChatCompletions);
    let (ends, sent, _) = hold(place, true, run, &["Explain the project"], reply);
    let last = sent.last().unwrap()["messages"].as_array().unwrap().last();
    let result = last.unwrap()["content"].as_str().unwrap();
    assert_eq!(sent.len(), 3, "{result}");
    let result: Value = serde_json::from_str(result).unwrap();
    assert_eq!(
        result["output"],
        format!("[1] Start: done\n[This report was cut off at the limit of 3 tokens.]\n{HALF}")
    );
    assert_eq!(ends, [Ok("Done".into())]);
}

/// A part of a call never runs, and without a text there is nothing to keep.
#[test]
fn a_cut_call_and_a_cut_thought_are_asked_again() {
    let args = r#"{"path":"a.txt","content":"The fir"#;
    let call = json!({"tool_calls":[{"index":0,"id":"c1","type":"function",
        "function":{"name":"write_file","arguments":args}}]});
    let half = json!({"content":HALF});
    let thought = json!({"reasoning":HALF});
    for deltas in [vec![half, call], vec![thought], vec![]] {
        let reply = |body: &Value| {
            if body.to_string().contains("Your last reply was refused") {
                return text(Wire::ChatCompletions, true, "Done", false);
            }
            chat_chunks(&deltas, "length")
        };
        let place = provider(Wire::ChatCompletions);
        let (ends, sent, told) = hold(place, true, |_| chat(), &["Explain it"], reply);
        assert_eq!(ends, [Ok("Done".into())]);
        assert_eq!(sent.len(), 2, "{deltas:?}");
        assert!(!told.contains("Cut("), "{told}");
    }
}

/// A client from before this gets `invalid`, refuses the reply and asks again as
/// it did. It cannot read the new content.
#[test]
fn only_a_client_that_asks_gets_a_text_that_was_cut_off() {
    for wire in [Wire::ChatCompletions, Wire::Responses, Wire::Messages] {
        let (http, cfg) = provider(wire);
        let quote = cfg.quote("a").unwrap();
        let gateway = Gateway::new(cfg);
        for cut in [false, true] {
            let mut request = plain(quote.clone());
            request.cut = cut;
            let sent = serde_json::to_value(&request).unwrap();
            assert_eq!(sent.get("cut").is_some(), cut);
            let response = std::thread::scope(|scope| {
                scope.spawn(|| provide(&http, "200 OK", &text(wire, false, HALF, true)));
                gateway.exchange(Inquiry::Native(request), None).unwrap()
            });
            let Response::Billed { bill, content, .. } = response else {
                panic!("{response:?}")
            };
            assert_eq!(bill.output, 3);
            let content = serde_json::to_value(content).unwrap();
            let kept = json!({"cut":HALF});
            assert_eq!(content, if cut { kept } else { json!("invalid") });
        }
    }
}

/// The limit can come in the middle of the credential.
#[test]
fn a_text_that_was_cut_off_ends_before_a_part_of_the_key() {
    let mut cfg = routes();
    let route = &cfg.routes[0];
    let upstream = &mut cfg.upstreams[0];
    upstream.secret = Some(Zeroizing::new("hidden-key".into()));
    let kept = |response: Response| {
        let Response::Billed { content, .. } = response else {
            panic!("{response:?}")
        };
        serde_json::to_value(content).unwrap()
    };
    let half = "Use the hidden-k";
    for wire in [Wire::ChatCompletions, Wire::Responses, Wire::Messages] {
        upstream.wire = wire;
        let reply = text(wire, false, half, true);
        let (response, _) = wire::decode(route, upstream, reply.as_bytes(), false);
        assert_eq!(kept(response), json!({"cut":"Use the "}), "{wire:?}");
    }
    upstream.wire = Wire::ChatCompletions;
    let reply = text(upstream.wire, true, half, true);
    let mut shown = String::new();
    let response = stream::chat(route, upstream, reply.as_bytes(), false, |part| {
        shown.push_str(&part);
        Ok(())
    });
    assert_eq!(kept(response), json!({"cut":"Use the "}));
    assert_eq!(shown, "Use the ");
}
