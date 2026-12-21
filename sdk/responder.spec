systems 2

package inbound;

use agents;
use native;

/// This port carries only the typed return of a worker holding the same claim.
#[operations([finish])]
#[signatures({
    finish: {input: {event: EventId, worker: Worker, generation: Epoch, revision: Revision, at: Instant, status: agents::IssueStatus},
        refuses: [disabled, stale, expired]},
})]
contract Completion {
    guarantee len(set(map(state.results, |r| r.claim.event))) == len(state.results);
}

extend system MentionInbox {
    port settlements: offers Completion;
}

/// A stable inbox task can move between workers. Keep gateway receipts
/// specific to the claim without sending the task or the claimant to the model.
fn sessionFor(run: agents::RunId, generation: Epoch) -> agents::RunId {
    replace(sha256("inbox-session\n" + run + "\n" + str(generation)), "sha256:", "")
}

struct ResponseStatus {
    phase: agents::Phase;
    generation: Epoch?;
    withdrawn: Bool;
    closed: Bool;
    attempts: Int;
    toolReplies: Int;
    reserved: native::Units;
    spent: native::Units;
}

#[operations([dispatch, close, progress])]
#[signatures({
    dispatch: {input: {snapshot: Snapshot, event: EventId, worker: Worker, at: Instant},
        refuses: [used, disabled, unclaimed, denied, already-started, no-policy, invalid-limit, invalid-grant,
            duplicate-grant, invalid-start, invalid-profile, invalid-model, invalid-tools]},
    close: {input: {snapshot: Snapshot, at: Instant}, refuses: [stale, pending, missing-evidence, disabled, expired]},
    progress: {kind: query, input: {}, returns: ResponseStatus},
})]
contract Response {
    guarantee !state.closed || state.job != null;
}

/// One native loop per mention. The host supplies current observations, never a worker.
/// The caller may narrow a policy to the lease deadline. It must not extend it.
system Responder {
    params {
        subscription: Subscription? = null;
        policy: native::Requirements = native::disabled();
        grants: List<native::Grant> = [];
    }
    port responses: offers Response;
    port changes: offers LeaseChanges;
    port completion: requires Completion;
    part bot: native::NativeLoop {
        needs: params.policy, maxTurns: 2, grants: params.grants,
        instructions: "Check the issue, then answer.",
    };

    state {
        job: Work? = null;
        source: Entry? = null;
        claim: Lease? = null;
        closed: Bool = false;
        withdrawn: Bool = false;
        clock: Instant = 0;
    }

    let route: Subscription? = params.subscription;
    let claim: Lease? = state.claim;
    let job: Work? = state.job;
    let phase: agents::Phase = parts.bot.let.phase;
    let active: Bool = parts.bot.let.active;
    let usage: native::Accounting = parts.bot.let.charges;
    let result: agents::IssueStatus? = if parts.bot.let.result == null { null } else {
        match parts.bot.let.result { native::Result.issue(status) => status, _ => null }
    };

    invariant !active || job != null;
    invariant (claim == null) == (job == null);
    invariant (state.source == null) == (job == null);
    invariant job == null || state.source.run == job.run && sessionFor(job.run, job.generation) == parts.bot.let.identity && job.generation == claim.generation
        && job.expires == claim.expires && params.policy.expires <= claim.expires;
    invariant !state.closed || phase == agents::Phase.completed && result != null;
    invariant !state.withdrawn || !active;

    event Launch { run: agents::RunId; prompt: agents::Prompt; at: native::Instant; }
    event Halt { run: agents::RunId; }
    event Completed {
        event: EventId; worker: Worker; generation: Epoch; revision: Revision;
        at: Instant; status: agents::IssueStatus;
    }

    deliver { Launch: [bot.launch]; Halt: [bot.cancelRun]; }

    operation dispatch(snapshot: Snapshot, event: EventId, worker: Worker, at: Instant) {
        require job == null else used;
        require !state.withdrawn && route != null && snapshot.subscription == route && valid(route)
            && !snapshot.revoked && at >= state.clock else disabled;
        let work = assignment(snapshot, event, worker, route.revision, at);
        let entry = saved(snapshot.entries, event);
        let grant = held(snapshot.claims, event);
        require work != null && entry != null && grant != null && identity(worker)
            && work.generation > 0 && work.generation <= route.attempts
            && matchesRoute(route, entry.message) && allowed(route, entry.message)
            && work.run == runId(route, entry.message) && !any(snapshot.results, |r| r.claim.event == event) else unclaimed;
        require params.policy.actor.tenant == route.tenant && params.policy.actor.role == native::Role.support
            && native::configured(params.policy, at) && params.policy.expires <= grant.expires
            && len(params.grants) == 1 && params.policy.expires <= params.grants[0].expires
            && native::authorized(params.grants, params.policy, native::Read.issue(work.issue), at) != null else denied;
        emit Launch {run: sessionFor(work.run, work.generation), prompt: "Is issue " + str(work.issue) + " open?", at: at};
        update { job: work, source: entry, claim: grant, clock: at };
    }

    /// The source and owner revoke access in the same transition. A sent bill stays collectible.
    operation invalidate(change: Change) {
        let lost = change.disabled || claim != null && (change.released == claim.event || change.at >= params.policy.expires);
        emit Halt {run: sessionFor(job.run, job.generation)} when lost && active;
        update {
            withdrawn: state.withdrawn || lost,
            clock: if change.at > state.clock { change.at } else { state.clock },
        };
    }

    operation close(snapshot: Snapshot, at: Instant) {
        require !state.withdrawn && !state.closed && claim != null && route != null
            && snapshot.subscription == route && at >= state.clock && at >= parts.bot.let.observedAt && at < params.policy.expires
            && saved(snapshot.entries, claim.event) == state.source && held(snapshot.claims, claim.event) == claim
            && !any(snapshot.results, |r| r.claim.event == claim.event)
            && assignment(snapshot, claim.event, claim.worker, route.revision, at) == job else stale;
        require !active else pending;
        require phase == agents::Phase.completed && result != null else missing-evidence;
        emit Completed {
            event: claim.event, worker: claim.worker, generation: claim.generation,
            revision: route.revision, at: at, status: result,
        };
        update { closed: true, clock: at };
    }

    query progress() -> ResponseStatus {
        ResponseStatus {
            phase: phase, generation: if claim == null { null } else { claim.generation },
            withdrawn: state.withdrawn, closed: state.closed, attempts: usage.attempts,
            reserved: usage.reserved, spent: usage.spent, toolReplies: parts.bot.let.toolReplies,
        }
    }
}
