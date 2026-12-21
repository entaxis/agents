systems 2

package agents;

/// The checker interprets only this closed rule set. Source lines are display data.
enum RetryRule { httpError, first503, every503, never }
enum RetryDecision { retry, stop }
enum CheckResult { pass, fail }

type CallId = String;
type Attempt = Int;
type SuiteRevision = Int;

struct BaseDigest {
    sha256: String;
}

struct PatchDigest {
    sha256: String;
}

struct CheckTarget {
    patch: PatchRef;
    rule: RetryRule;
    base: BaseDigest;
    content: PatchDigest;
    suite: SuiteRevision;
}

struct CheckInvocation {
    run: RunId;
    turn: Turn;
    call: CallId;
    attempt: Attempt;
    target: CheckTarget;
}

/// Each field is mandatory. A caller cannot supply an aggregate verdict.
struct RetryResults {
    first503: RetryDecision;
    second503: RetryDecision;
    first404: RetryDecision;
}

struct CheckReceipt {
    invocation: CheckInvocation;
    results: RetryResults;
}

fn retryLine(rule: RetryRule) -> String {
    match rule {
        RetryRule.httpError => "return n == 0 && status >= 400",
        RetryRule.first503 => "return n == 0 && status == 503",
        RetryRule.every503 => "return status == 503",
        RetryRule.never => "return false",
    }
}

fn retryPatch(rule: RetryRule) -> Patch {
    Patch {file: "retry.go", before: retryLine(RetryRule.httpError), after: retryLine(rule)}
}

fn retryTarget(patch: PatchRef, rule: RetryRule) -> CheckTarget {
    let change = retryPatch(rule);
    CheckTarget {
        patch: patch,
        rule: rule,
        base: BaseDigest {sha256: sha256(change.before)},
        content: PatchDigest {sha256: sha256(change.file + "\n" + change.before + "\n" + change.after)},
        suite: 1,
    }
}

fn retryCall(run: RunId, turn: Turn) -> CallId {
    sha256("retry_matrix\n" + run + "\n" + str(turn))
}

/// One tool invocation per turn. Re-delivery keeps the same call and attempt.
fn retryInvocation(run: RunId, turn: Turn, patch: PatchRef, rule: RetryRule) -> CheckInvocation {
    CheckInvocation {
        run: run,
        turn: turn,
        call: retryCall(run, turn),
        attempt: 1,
        target: retryTarget(patch, rule),
    }
}

fn retryDecision(rule: RetryRule, n: Int, status: Int) -> RetryDecision {
    let again = match rule {
        RetryRule.httpError => n == 0 && status >= 400,
        RetryRule.first503 => n == 0 && status == 503,
        RetryRule.every503 => status == 503,
        RetryRule.never => false,
    };
    if again { RetryDecision.retry } else { RetryDecision.stop }
}

fn retryResults(rule: RetryRule) -> RetryResults {
    RetryResults {
        first503: retryDecision(rule, 0, 503),
        second503: retryDecision(rule, 1, 503),
        first404: retryDecision(rule, 0, 404),
    }
}

fn runChecks(invocation: CheckInvocation) -> CheckReceipt {
    CheckReceipt {invocation: invocation, results: retryResults(invocation.target.rule)}
}

fn grade(results: RetryResults) -> CheckResult {
    if results.first503 == RetryDecision.retry && results.second503 == RetryDecision.stop && results.first404 == RetryDecision.stop {
        CheckResult.pass
    } else {
        CheckResult.fail
    }
}

fn validReceipt(receipt: CheckReceipt) -> Bool {
    let id = receipt.invocation;
    id == retryInvocation(id.run, id.turn, id.target.patch, id.target.rule) && receipt == runChecks(id)
}
