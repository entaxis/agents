systems 2

package workforce;

use worker-orders;

/// What a caller without a shell does with one place. It asks each question again after a restart, because the program may have been killed before its answer.
/// `patient`: the answer changes while the worker runs, so it asks every second until this one comes.
struct Chore { request: String; answer: String; patient: Bool; }

fn standing(key: String, model: String, used: String, measured: String, end: String) -> String {
    "{\"status\":{\"key\":\"" + key + "\",\"goal\":\"7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d\",\"model\":" + model + ",\"used\":" + used
        + ",\"measured\":" + measured + ",\"stopping\":false,\"end\":" + end + ",\"late\":null}}"
}

/// The first worker is stopped while it runs, the second one gives an answer in the same place.
fn errand() -> List<Chore> {
    [
        Chore {request: starting("k1", 3000), answer: "\"done\"", patient: false},
        Chore {request: starting("k1", 60), answer: "{\"refused\":\"conflict\"}", patient: false},
        Chore {request: startingWith("k3", "\"edit_file\"", 3000), answer: "{\"refused\":\"tool-not-allowed\"}", patient: false},
        Chore {request: "{\"result\":{\"key\":\"k1\"}}", answer: standing("k1", "\"code\"", "200", "false", "null"), patient: true},
        Chore {
            request: "{\"record\":{\"key\":\"k1\",\"from\":1}}",
            answer: "{\"record\":{\"lines\":[\"{\\\"at\\\":1766480000100,\\\"event\\\":{\\\"turn_begun\\\":{\\\"turn\\\":1}}}\"],\"next\":2,\"ended\":false}}",
            patient: true,
        },
        Chore {request: "{\"stop\":{\"key\":\"k1\"}}", answer: "\"done\"", patient: false},
        Chore {request: "{\"result\":{\"key\":\"k1\"}}", answer: standing("k1", "\"code\"", "200", "false", "\"stopped\""), patient: true},
        Chore {request: "{\"release\":{\"key\":\"k1\"}}", answer: "\"done\"", patient: false},
        Chore {request: starting("k2", 3000), answer: "\"done\"", patient: false},
        Chore {
            request: "{\"result\":{\"key\":\"k2\"}}",
            answer: standing("k2", "\"code\"", "300", "true", "{\"completed\":{\"fields\":[{\"name\":\"summary\",\"value\":{\"text\":\"Zwei Dateien geändert.\"}}],\"change\":null}}"),
            patient: true,
        },
        Chore {request: "{\"release\":{\"key\":\"k2\"}}", answer: "\"done\"", patient: false},
        Chore {request: "{\"broken\":{}}", answer: "{\"broken\":[]}", patient: false},
    ]
}

#[extends(Wire)]
system ErrandWire {
    #[on([{system: Errand, event: Ready}])]
    operation dial() answers { stream: StreamHandle?, failure: String }
        via boundary::tcp_open { address: "127.0.0.1:7541", secure: true, timeout_ms: 2000 }
    {
        require answer.failure == "" else disconnected;
        update { stream: answer.stream, input: "", output: "" };
    }

    #[on([{system: Errand, event: Ask, with: {text: event.text}}])]
    operation say(text: String) {
        update { output: octets(text + "\n", "utf8") };
    }
}

/// The program with one place, and its caller in the same process. Whoever kills one kills both.
/// Nobody reports at an entry: what the program knows of a worker comes from files.
system Errand {
    part service: Service { total: 5000000, places: 1, limits: [worker-orders::Limit {role: "implementer", tools: [], ceiling: 1000000, duration: 9000, writes: true}] };
    part caller: ErrandWire {};

    event Ready {}
    event Ask { text: String; }

    params { questions: List<Chore> = errand(); }

    state { heard: Int = 0; asking: Bool = false; next: Time = 0; closed: Bool = false; }

    #[auto(true)]
    operation visit() {
        require parts.service.parts.caller.listener != null && parts.caller.stream == null && !state.closed;
        emit Ready {};
        update { asking: false };
    }

    #[at(if parts.caller.stream == null || state.asking || state.heard == len(params.questions) { null } else { state.next })]
    operation ask() {
        emit Ask {text: params.questions[state.heard].request};
        update { asking: true };
    }

    #[on([{system: ErrandWire, event: Heard, with: {text: event.text}}])]
    operation hear(text: String) {
        require state.asking else unasked;
        let right = sameJson(text, params.questions[state.heard].answer);
        require right || params.questions[state.heard].patient else wrong-answer;
        update { asking: false, heard: if right { state.heard + 1 } else { state.heard }, next: if right { now } else { now + 1 } };
    }

    #[auto(true)]
    operation complete() {
        require !state.closed && state.heard == len(params.questions);
        update { closed: true };
    }
}

instance errand { system: Errand; }
