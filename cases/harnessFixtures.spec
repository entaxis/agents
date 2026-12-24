systems 2

package harness;

use agentic-sdk;

fn candidate(kind: agentic-sdk::HarnessKind, mode: agentic-sdk::HarnessMode, controls: List<agentic-sdk::Control>) -> agentic-sdk::Admission {
    agentic-sdk::Admission {mode: mode, adapter: agentic-sdk::Adapter {kind: kind, revision: 1, controls: controls}, model: "code", ceiling: 5, deadline: 9}
}

fn check(run: agentic-sdk::RunId) -> agentic-sdk::CheckInvocation {
    agentic-sdk::retry_invocation(run, 1, agentic-sdk::PatchRef {id: "p7"}, agentic-sdk::RetryRule.first503)
}

fn fixture(kind: agentic-sdk::HarnessKind) -> agentic-sdk::Admission {
    candidate(kind, agentic-sdk::HarnessMode.recorded, agentic-sdk::required_controls())
}

fn key(handle: String) -> agentic-sdk::HarnessLease {
    agentic-sdk::HarnessLease {run: "r1", handle: handle, revision: 1}
}

fn signal(sequence: Int, used: Int, value: agentic-sdk::Signal) -> agentic-sdk::HarnessReport {
    agentic-sdk::HarnessReport {lease: key("session"), sequence: sequence, used: used, signal: value}
}

fn task() -> agentic-sdk::HarnessWork {
    agentic-sdk::HarnessWork {goal: "Review the retry rule.", target: check("r1").target}
}
