systems 2

package workforce;

/// One question to an entry of the program, and the line that has to come back.
struct Question { caller: Bool; request: String; answer: String; }

fn starting(key: String, duration: Int) -> String { startingWith(key, "", duration) }

fn startingWith(key: String, tools: String, duration: Int) -> String {
    "{\"start\":{\"key\":\"" + key + "\",\"task\":{\"role\":\"implementer\",\"goal\":\"Fix the retry rule.\",\"workspace\":\"copy-1\","
        + "\"tools\":[" + tools + "],\"fields\":[{\"name\":\"summary\",\"kind\":\"text\",\"required\":true}],\"ceiling\":500,\"duration\":" + str(duration) + "}}}"
}

/// The order of members has no meaning, so two lines are compared by what they say.
fn sameJson(left: String, right: String) -> Bool {
    let one = parse_json_result(left);
    let other = parse_json_result(right);
    one.ok && other.ok && one.value == other.value
}

/// The first five are asked before the restart, the others after it.
/// The sixth reads what the process before it stored: a value with content, one without a change, and a text that is not ASCII.
fn questions() -> List<Question> {
    [
        Question {caller: true, request: starting("k1", 3000), answer: "\"done\""},
        Question {caller: true, request: "{\"running\":{}}", answer: "{\"running\":[\"k1\"]}"},
        Question {caller: false, request: "{\"spent\":{\"key\":\"k1\",\"used\":200}}", answer: "\"done\""},
        Question {
            caller: false,
            request: "{\"finished\":{\"key\":\"k1\",\"reply\":{\"answered\":{\"fields\":[{\"name\":\"summary\",\"value\":{\"text\":\"Zwei Dateien geändert.\"}}]}},\"used\":300}}",
            answer: "\"done\"",
        },
        Question {caller: true, request: starting("k2", 3000), answer: "\"done\""},
        Question {
            caller: true,
            request: "{\"result\":{\"key\":\"k1\"}}",
            answer: "{\"status\":{\"key\":\"k1\",\"goal\":\"7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d\",\"model\":null,\"used\":300,\"measured\":true,\"stopping\":false,\"end\":{\"completed\":{\"fields\":[{\"name\":\"summary\",\"value\":{\"text\":\"Zwei Dateien geändert.\"}}],\"change\":null}},\"late\":null}}",
        },
        Question {caller: true, request: "{\"running\":{}}", answer: "{\"running\":[\"k2\"]}"},
        Question {caller: true, request: starting("k2", 3000), answer: "\"done\""},
        Question {caller: false, request: "{\"finished\":{\"key\":\"k2\",\"reply\":{\"exited\":true},\"used\":10}}", answer: "\"done\""},
        Question {
            caller: true,
            request: "{\"result\":{\"key\":\"k2\"}}",
            answer: "{\"status\":{\"key\":\"k2\",\"goal\":\"7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d\",\"model\":null,\"used\":10,\"measured\":true,\"stopping\":false,\"end\":{\"failed\":\"invalidOutput\"},\"late\":null}}",
        },
        Question {caller: true, request: "{\"open\":{}}", answer: "{\"refused\":\"supervisor-only\"}"},
        Question {caller: false, request: "{\"open\":{}}", answer: "{\"open\":[]}"},
        Question {
            caller: true,
            request: "{\"record\":{\"key\":\"k1\",\"from\":1}}",
            answer: "{\"record\":{\"lines\":[\"{\\\"at\\\":1766480000100,\\\"event\\\":{\\\"turn_begun\\\":{\\\"turn\\\":1}}}\",\"{\\\"at\\\":1766480004300,\\\"event\\\":{\\\"run_ended\\\":{\\\"reason\\\":\\\"completed\\\"}}}\"],\"next\":3,\"ended\":true}}",
        },
        Question {caller: true, request: "{\"record\":{\"key\":\"k2\",\"from\":0}}", answer: "{\"record\":{\"lines\":[],\"next\":0,\"ended\":false}}"},
        Question {caller: true, request: "{\"release\":{\"key\":\"k1\"}}", answer: "\"done\""},
        Question {
            caller: true,
            request: "{\"result\":{\"key\":\"k1\"}}",
            answer: "{\"status\":{\"key\":\"k1\",\"goal\":\"7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d\",\"model\":null,\"used\":300,\"measured\":true,\"stopping\":false,\"end\":{\"released\":\"completed\"},\"late\":null}}",
        },
        Question {caller: true, request: starting("k1", 3000), answer: "\"done\""},
        Question {caller: true, request: starting("k3", 3001), answer: "{\"refused\":\"over-duration\"}"},
        Question {caller: true, request: startingWith("k3", "\"edit_file\"", 3000), answer: "{\"refused\":\"tool-not-allowed\"}"},
        Question {caller: true, request: starting("k2", 60), answer: "{\"refused\":\"conflict\"}"},
    ]
}

/// The other side of one entry. It dials once in each process, because a restart leaves it without a stream.
system Wire {
    effects network;

    event Heard { text: String; }

    state { stream: StreamHandle? = null; input: String = ""; output: String = ""; }

    let end: Int = octets_index_of(state.input, "Cg");

    operation receive() answers { data: String, closed: Bool, failure: String }
        via boundary::tcp_try_recv { stream: state.stream, size: 0 }
    {
        require !answer.closed && answer.failure == "" else disconnected;
        update { input: if octets_len(state.input) == 0 { answer.data } else { bytes_octets(flatten([octets_bytes(state.input), octets_bytes(answer.data)])) } };
    }

    #[auto(true)]
    operation hear() {
        require end >= 0;
        let bytes = octets_bytes(state.input);
        emit Heard {text: octets_text(bytes_octets(slice(bytes, 0, end)), "utf8")};
        update { input: bytes_octets(slice(bytes, end + 1, len(bytes))) };
    }

    operation send() answers { sent: Int, failure: String, pending: Bool }
        via boundary::tcp_try_send { stream: state.stream, data: state.output }
    {
        require answer.failure == "" else disconnected;
        let bytes = octets_bytes(state.output);
        update { output: bytes_octets(slice(bytes, answer.sent, len(bytes))) };
    }
}

#[extends(Wire)]
system CallerWire {
    #[on([{system: Rehearsal, event: Ready}])]
    operation dial() answers { stream: StreamHandle?, failure: String }
        via boundary::tcp_open { address: "127.0.0.1:7541", secure: true, timeout_ms: 2000 }
    {
        require answer.failure == "" else disconnected;
        update { stream: answer.stream, input: "", output: "" };
    }

    #[on([{system: Rehearsal, event: AskCaller, with: {text: event.text}}])]
    operation say(text: String) {
        update { output: octets(text + "\n", "utf8") };
    }
}

#[extends(Wire)]
system SupervisorWire {
    #[on([{system: Rehearsal, event: Ready}])]
    operation dial() answers { stream: StreamHandle?, failure: String }
        via boundary::tcp_open { address: "127.0.0.1:7542", secure: true, timeout_ms: 2000 }
    {
        require answer.failure == "" else disconnected;
        update { stream: answer.stream, input: "", output: "" };
    }

    #[on([{system: Rehearsal, event: AskSupervisor, with: {text: event.text}}])]
    operation say(text: String) {
        update { output: octets(text + "\n", "utf8") };
    }
}

/// The program and its two users in one process, over real connections. It runs twice on one store.
system Rehearsal {
    /// The role allows more than the longest task of the service, so the last question reads which one the store keeps.
    part service: Service { total: 5000000, limits: [Limit {role: "implementer", tools: [], ceiling: 1000000, duration: 9000, writes: true}] };
    part caller: CallerWire {};
    part supervisor: SupervisorWire {};

    event Ready {}
    event AskCaller { text: String; }
    event AskSupervisor { text: String; }

    params { questions: List<Question> = questions(); before: Int = 5; }

    /// `visits` counts the processes. `asked` and `heard` count the questions and the right answers.
    state { visits: Int = 0; asked: Int = 0; heard: Int = 0; closed: Bool = false; }

    #[auto(true)]
    operation visit() {
        require parts.service.parts.caller.listener != null && parts.service.parts.supervisor.listener != null;
        require parts.caller.stream == null && parts.supervisor.stream == null;
        require state.asked == state.heard;
        emit Ready {};
        update { visits: state.visits + 1 };
    }

    #[auto(true)]
    operation ask() {
        require parts.caller.stream != null && parts.supervisor.stream != null && state.asked == state.heard;
        require state.asked < if state.visits == 1 { params.before } else { len(params.questions) };
        let next = params.questions[state.asked];
        emit AskCaller {text: next.request} when next.caller;
        emit AskSupervisor {text: next.request} when !next.caller;
        update { asked: state.asked + 1 };
    }

    #[on([{system: CallerWire, event: Heard, with: {text: event.text}}, {system: SupervisorWire, event: Heard, with: {text: event.text}}])]
    operation hear(text: String) {
        require state.asked == state.heard + 1 else unasked;
        require sameJson(text, params.questions[state.heard].answer) else wrong-answer;
        update { heard: state.heard + 1 };
    }

    /// The second process has every answer.
    #[auto(true)]
    operation complete() {
        require !state.closed && state.visits == 2 && state.heard == len(params.questions);
        update { closed: true };
    }
}

/// The comparison sees a changed value, a missing member and a list in another order.
system Comparison {
    query same(left: String, right: String) -> Bool { sameJson(left, right) }

    scenario comparison {
        step same("{\"a\":1,\"b\":null}", "{\"b\":null,\"a\":1}") expect { result == true; };
        step same("{\"a\":1}", "{\"a\":2}") expect { result == false; };
        step same("{\"a\":1,\"b\":null}", "{\"a\":1}") expect { result == false; };
        step same("[1,2]", "[2,1]") expect { result == false; };
        step same("{", "{") expect { result == false; };
    }
}

instance rehearsal { system: Rehearsal; }
