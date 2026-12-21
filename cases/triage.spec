systems 2

package support;

use native;
use inbound;
use agents;

/// One receive-only consumer. The queue retains thread identity. Only the issue number goes to the model.
system SupportConsumer {
    part inbox: inbound::MentionInbox {};
    part worker: native::NativeSession {
        needs: native::testPolicy(), maxTurns: 2, grants: [native::issueGrant(7)],
    };

    state {
        event: inbound::EventId? = null;
        work: inbound::Work? = null;
    }

    let phase: agents::Phase = parts.worker.let.phase;
    let result: agents::IssueStatus? = if len(parts.worker.messages) == 1 {
        match parts.worker.messages[0].value { native::Result.issue(status) => status, _ => null }
    } else { null };

    event Begin { run: agents::RunId; prompt: agents::Prompt; at: native::Instant; }
    event Finish { event: inbound::EventId; worker: inbound::Worker; generation: inbound::Epoch; revision: inbound::Revision; at: inbound::Instant; status: agents::IssueStatus; }
    deliver {
        Begin: [worker.start];
        Finish: [inbox.finish];
    }

    operation dispatch(event: inbound::EventId, worker: inbound::Worker, revision: inbound::Revision, at: inbound::Instant) {
        require state.work == null else dispatched;
        let work = inbound::assignment(parts.inbox.let.snapshot, event, worker, revision, at);
        require work != null else unclaimed;
        require parts.inbox.subscription.tenant == parts.worker.params.needs.actor.tenant else wrong-tenant;
        require parts.worker.params.needs.actor.role == native::Role.support, work.role == inbound::Role.support else wrong-role;
        require native::authorized(parts.worker.params.grants, parts.worker.params.needs, native::Read.issue(work.issue), at) != null else outside-grant;
        emit Begin {run: work.run, prompt: "Is issue " + str(work.issue) + " open?", at: at};
        update { event: event, work: work };
    }

    operation close(worker: inbound::Worker, revision: inbound::Revision, at: inbound::Instant) {
        require state.work != null, state.event != null else undispatched;
        require inbound::assignment(parts.inbox.let.snapshot, state.event, worker, revision, at) == state.work else stale;
        require parts.worker.run == state.work.run, phase == agents::Phase.completed, result != null else unverified;
        emit Finish {event: state.event, worker: worker, generation: state.work.generation, revision: revision, at: at, status: result};
        update {};
    }

    scenario exhausted {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", inbound::Origin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "two", at: 6);
        step inbox.exhaust(event: "E1", worker: "two", generation: 2, revision: 7, at: 11) as owner;
        step dispatch("E1", "two", 7, 11) refused(unclaimed);
        expect { state.work == null; parts.inbox.let.progress.exhausted == 1; len(parts.inbox.results) == 0; }
    }

    scenario receive-only {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", inbound::Origin.member, "10.200", null));
        step inbox.decision(event: "E1");
        step dispatch("E1", "one", 7, 1) refused(unclaimed);
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1);
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", inbound::Origin.member, "10.200", null));
        step dispatch("E1", "one", 7, 1) refused(dispatched);
        step close("one", 7, 1) refused(unverified);
        step worker.reserve(run: state.work.run, forTurn: 1, offers: native::routes(), at: 1);
        step worker.sendModel(id: parts.worker.reservation.id, revision: 7, at: 2);
        step worker.settle(charge: native::charge(parts.worker.reservation.id, native::Route.primary, 3));
        step worker.receive(reply: native::proposal(parts.worker.reservation.id, "c1", native::Read.issue(42)), revision: 7, at: 2);
        step worker.sendRead(id: parts.worker.pending.id, call: "c1", current: native::issueGrant(7), at: 3);
        step worker.observe(receipt: native::observed(parts.worker.pending.id, "c1", native::issueGrant(7), native::Projection.accepted, native::Result.issue(agents::IssueStatus.open)), at: 3);
        step worker.reserve(run: state.work.run, forTurn: 2, offers: native::routes(), at: 4);
        step worker.sendModel(id: parts.worker.reservation.id, revision: 7, at: 4);
        step worker.settle(charge: native::charge(parts.worker.reservation.id, native::Route.primary, 2));
        step worker.receive(reply: native::answer(parts.worker.reservation.id, "Issue 42 is open."), revision: 7, at: 4);
        step close("two", 7, 5) refused(stale);
        step close("one", 7, 5);
        step close("one", 7, 5) refused(stale);
        step inbox.counts();
        step worker.measurements();
        expect { parts.inbox.let.progress.completed == 1; len(parts.inbox.entries) == 1; parts.inbox.results[0].status == agents::IssueStatus.open; }
    }
}
