systems 2

/// One consumer for all three recorded bindings. No harness process or credential is needed.
system HarnessConsumer {
    params { kind: agentic-sdk::HarnessKind = agentic-sdk::HarnessKind.native; }
    part session: agentic-sdk::Session {};

    event Selected { plan: agentic-sdk::Admission; lease: agentic-sdk::HarnessLease; }
    event Attached { attachment: Int; lease: agentic-sdk::HarnessLease; cursor: Int; }
    event Sent { run: agentic-sdk::RunId; work: agentic-sdk::HarnessWork; at: Int; }
    event Reported { attachment: Int; report: agentic-sdk::HarnessReport; at: Int; }
    event Checked { lease: agentic-sdk::HarnessLease; receipt: agentic-sdk::CheckReceipt; at: Int; }
    event Lost { attachment: Int; lease: agentic-sdk::HarnessLease; }

    deliver {
        Selected: [session.select];
        Attached: [session.attach];
        Sent: [session.send];
        Reported: [session.report];
        Checked: [session.checked];
        Lost: [session.disconnected];
    }

    operation open() {
        emit Selected {plan: harness::fixture(params.kind), lease: harness::key("session")};
        emit Attached {attachment: 1, lease: harness::key("session"), cursor: 0};
        emit Sent {run: "r1", work: harness::task(), at: 1};
        update {};
    }

    operation request() {
        emit Reported {attachment: parts.session.attachment, report: harness::signal(1, 2, agentic-sdk::Signal.check(harness::check("r1"))), at: 2};
        update {};
    }

    operation disconnect() {
        emit Lost {attachment: parts.session.attachment, lease: harness::key("session")};
        update {};
    }

    operation reconnect() {
        emit Attached {attachment: parts.session.attachment + 1, lease: harness::key("session"), cursor: 1};
        update {};
    }

    operation reply() {
        emit Checked {lease: harness::key("session"), receipt: agentic-sdk::run_checks(harness::check("r1")), at: 3};
        update {};
    }

    operation complete() {
        emit Reported {attachment: parts.session.attachment, report: harness::signal(2, 4, agentic-sdk::Signal.completed(agentic-sdk::run_checks(harness::check("r1")))), at: 4};
        update {};
    }

    operation stopped() {
        emit Reported {attachment: parts.session.attachment, report: harness::signal(2, 3, agentic-sdk::Signal.canceled), at: 4};
        update {};
    }

    /// sdk/harness.spec, Observations.attach and SessionControl.interrupt. Reconnect repeats the receipt, never the check.
    #[cases([{name: "native"}, {name: "codex", params: {kind: agentic-sdk::HarnessKind.codex}}, {name: "claude", params: {kind: agentic-sdk::HarnessKind.claudeCode}}])]
    scenario reconnectAndStop {
        step open();
        step request() * 2;
        step disconnect();
        step reconnect();
        step reply() bind { receipt: parts.session.receipt };
        step disconnect();
        step reconnect();
        step request();
        step session.interrupt(run: "r1");
        step complete();
        step stopped() refused(closed);
        step session.inspect(run: "r1") expect {
            result == agentic-sdk::SessionStatus {
                run: "r1", used: 4, cursor: 2, pending: null, receipt: agentic-sdk::run_checks(harness::check("r1")),
                stopping: false, outcome: agentic-sdk::HarnessOutcome.completed,
            };
        };
        expect {
            map(filter(events, |e| e.event == "Requested"), |e| e.data.check) == [harness::check("r1")];
            map(filter(events, |e| e.event == "Returned"), |e| e.data.attachment) == [2, 3];
            all(filter(events, |e| e.event == "Returned"), |e| e.data.receipt == bound.receipt);
            map(filter(events, |e| e.event == "Interrupted"), |e| e.data.attachment) == [3];
        }
    }
}

instance localLoop {
    system: HarnessConsumer;
}

instance codexGate {
    system: HarnessConsumer;
    params: {kind: agentic-sdk::HarnessKind.codex};
}

instance claudeGate {
    system: HarnessConsumer;
    params: {kind: agentic-sdk::HarnessKind.claudeCode};
}
