systems 2

use harness;
use agents;

/// One consumer for all three recorded bindings. No harness process or credential is needed.
system HarnessConsumer {
    params { kind: harness::Kind = harness::Kind.native; }
    part session: harness::Session {};

    event Selected { plan: harness::Admission; lease: harness::Lease; }
    event Attached { attachment: Int; lease: harness::Lease; cursor: Int; }
    event Sent { run: agents::RunId; work: harness::Work; at: Int; }
    event Reported { attachment: Int; report: harness::Report; at: Int; }
    event Checked { lease: harness::Lease; receipt: agents::CheckReceipt; at: Int; }
    event Lost { attachment: Int; lease: harness::Lease; }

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
        emit Reported {attachment: parts.session.attachment, report: harness::signal(1, 2, harness::Signal.check(harness::check("r1"))), at: 2};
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
        emit Checked {lease: harness::key("session"), receipt: agents::runChecks(harness::check("r1")), at: 3};
        update {};
    }

    operation complete() {
        emit Reported {attachment: parts.session.attachment, report: harness::signal(2, 4, harness::Signal.completed(agents::runChecks(harness::check("r1")))), at: 4};
        update {};
    }

    operation stopped() {
        emit Reported {attachment: parts.session.attachment, report: harness::signal(2, 3, harness::Signal.canceled), at: 4};
        update {};
    }
}

instance localLoop {
    system: HarnessConsumer;
}

instance codexGate {
    system: HarnessConsumer;
    params: {kind: harness::Kind.codex};
}

instance claudeGate {
    system: HarnessConsumer;
    params: {kind: harness::Kind.claudeCode};
}
