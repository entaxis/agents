systems 2

package preview;

use agentic-sdk;

struct PeerId {
    tenant: String;
    subject: String;
}

struct ReviewRequest {
    messageId: String;
    contextId: String;
    patch: agentic-sdk::PatchRef;
}

struct ReviewArtifact {
    task: ReviewTask;
    patch: agentic-sdk::PatchRef;
    verdict: Verdict;
}

enum ReviewState { running, cancelled, completed(ReviewArtifact) }
enum Export { issueStatus, patchReview }

/// A single authenticated peer, task and issue. Transport handlers must inject peer identity.
/// These two offers are independent. Neither one exposes host-only observations.
system PublishedDesk {
    params {
        peer: PeerId = PeerId {tenant: "lab", subject: "review-client"};
        exports: List<Export> = [];
        issue: agentic-sdk::IssueNumber = 42;
        permitted: agentic-sdk::PatchRef = agentic-sdk::PatchRef {id: "p7"};
    }

    state {
        revoked: Bool = false;
        issueStatus: agentic-sdk::IssueStatus? = null;
        request: ReviewRequest? = null;
        task: ReviewTask? = null;
        result: ReviewState? = null;
    }

    invariant (state.request == null) == (state.task == null);
    invariant (state.task == null) == (state.result == null);
    invariant state.request == null || state.request.patch == params.permitted;

    // The host chooses the task ID and records the request before dispatching the reviewer.
    operation submit(caller: PeerId, request: ReviewRequest, task: ReviewTask) {
        require caller == params.peer, !state.revoked, contains(params.exports, Export.patchReview) else denied;
        require trim(request.messageId) != "", trim(request.contextId) != "", trim(task.id) != "" else invalid-id;
        require state.request == null || state.request.messageId != request.messageId || state.request == request else conflict;
        require request.patch == params.permitted else denied;
        require state.request == null else already-submitted;
        update { request: request, task: task, result: ReviewState.running };
    }

    query receipt(caller: PeerId, request: ReviewRequest) -> ReviewTask {
        require caller == params.peer, !state.revoked, contains(params.exports, Export.patchReview) else denied;
        require request == state.request else missing;
        state.task
    }

    query status(caller: PeerId, contextId: String, task: ReviewTask) -> ReviewState {
        require caller == params.peer, !state.revoked, contains(params.exports, Export.patchReview) else denied;
        require state.task != null, task == state.task, contextId == state.request.contextId else missing;
        state.result
    }

    operation cancel(caller: PeerId, contextId: String, task: ReviewTask) {
        require caller == params.peer, !state.revoked, contains(params.exports, Export.patchReview) else denied;
        require state.task != null, task == state.task, contextId == state.request.contextId else missing;
        require state.result == ReviewState.running else terminal;
        update { result: ReviewState.cancelled };
    }

    // Only the admitted local reviewer can publish evidence.
    operation completed(artifact: ReviewArtifact) {
        require state.result == ReviewState.running else terminal;
        require artifact.task == state.task, artifact.patch == state.request.patch else wrong-artifact;
        update { result: ReviewState.completed(artifact) };
    }

    query listed(caller: PeerId) -> List<Export> {
        if caller == params.peer && !state.revoked { params.exports } else { [] }
    }

    // The connector may only fill in the authorized issue's projected result.
    operation observed(issue: agentic-sdk::IssueNumber, status: agentic-sdk::IssueStatus) {
        require contains(params.exports, Export.issueStatus), !state.revoked else denied;
        require issue > 0, issue == params.issue else denied;
        update { issueStatus: status };
    }

    query issue_status(caller: PeerId, issue: agentic-sdk::IssueNumber) -> agentic-sdk::IssueStatus {
        require caller == params.peer, !state.revoked, contains(params.exports, Export.issueStatus) else denied;
        require issue > 0, issue == params.issue else denied;
        require state.issueStatus != null else unavailable;
        state.issueStatus
    }

    operation revoke() {
        update { revoked: true };
    }

    scenario private-default {
        step listed(params.peer) expect { result == []; };
        step issue_status(params.peer, 42) refused(denied);
        step submit(params.peer, ReviewRequest {messageId: "m", contextId: "c", patch: params.permitted},
            ReviewTask {id: "t"}) refused(denied);
        expect { state.task == null; state.issueStatus == null; }
    }

    scenario tool-only {
        given { params: {exports: [Export.issueStatus]} }
        step listed(params.peer) expect { result == [Export.issueStatus]; };
        step issue_status(params.peer, 42) refused(unavailable);
        step observed(42, agentic-sdk::IssueStatus.open);
        step issue_status(params.peer, 42) expect { result == agentic-sdk::IssueStatus.open; };
        step issue_status(PeerId {tenant: "other", subject: "review-client"}, 42) refused(denied);
        step issue_status(params.peer, 43) refused(denied);
        step submit(params.peer, ReviewRequest {messageId: "m", contextId: "c", patch: params.permitted},
            ReviewTask {id: "t"}) refused(denied);
        step revoke();
        step listed(params.peer) expect { result == []; };
        step issue_status(params.peer, 42) refused(denied);
        expect { state.task == null; state.revoked; }
    }

    scenario skill-only {
        given { params: {exports: [Export.patchReview]} }
        step issue_status(params.peer, 42) refused(denied);
        step submit(params.peer, ReviewRequest {messageId: "m", contextId: "c", patch: params.permitted},
            ReviewTask {id: "t"});
        step submit(params.peer, state.request, ReviewTask {id: "new"}) refused(already-submitted);
        step receipt(params.peer, state.request) expect { result == ReviewTask {id: "t"}; };
        step submit(params.peer, ReviewRequest {messageId: "m", contextId: "another", patch: params.permitted},
            ReviewTask {id: "new"}) refused(conflict);
        step status(params.peer, "another", state.task) refused(missing);
        step completed(ReviewArtifact {task: state.task, patch: agentic-sdk::PatchRef {id: "p6"}, verdict: Verdict.pass}) refused(wrong-artifact);
        step completed(ReviewArtifact {task: state.task, patch: params.permitted, verdict: Verdict.changes});
        step status(params.peer, "c", state.task) expect { result == state.result; };
        step cancel(params.peer, "c", state.task) refused(terminal);
        step revoke();
        step receipt(params.peer, state.request) refused(denied);
        step status(params.peer, "c", state.task) refused(denied);
        expect {
            state.task.id == "t";
            state.result == ReviewState.completed(ReviewArtifact {task: state.task, patch: params.permitted, verdict: Verdict.changes});
        }
    }

    scenario cancel-first {
        given { params: {exports: [Export.patchReview]} }
        step submit(params.peer, ReviewRequest {messageId: "m", contextId: "c", patch: params.permitted},
            ReviewTask {id: "t"});
        step cancel(params.peer, "c", state.task);
        step completed(ReviewArtifact {task: state.task, patch: params.permitted, verdict: Verdict.pass}) refused(terminal);
        expect { state.result == ReviewState.cancelled; }
    }
}
