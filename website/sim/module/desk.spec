systems 2

use agents;
use inbound;
use native;
use support;

/// One datagram carries one word. A `try-` word opens a feature on a fresh desk.
/// Each other word names an observation that a live deployment gets from its
/// connector, its provider or its issue tracker, or the time of the next one.
/// The replies are the recorded ones in cases/responses.spec.
fn words() -> List<String> {
    ["try-recovery", "try-tools", "try-evidence", "try-budget", "try-duplicate", "try-access",
        "install", "mention", "mention-changed", "claim", "claim-two", "rival", "expire", "finish-first", "finish-second",
        "assign", "reserve", "reserve-6", "reserve-4", "reserve-11", "reserve-unpriced", "prepare", "send",
        "missing", "bill", "bill-6", "bill-7", "ask", "ask-other", "answer", "read", "result", "revoke", "complete"]
}

/// The feature the visitor tries. It selects the steps, never a rule.
enum Feature { recovery, tools, evidence, budget, duplicate, access }

/// Where the visitor stands. The page shows the choices of this step.
enum Step {
    mention, claim, question, priced, charge, uncertain, reply, tool, result, withdrawn,
    followup, followupPriced, followupCharge, answer, finish, done,
    again, compete, held, expired, taken, settled
}

fn opened(word: String) -> Feature? {
    if word == "try-recovery" { Feature.recovery }
    else if word == "try-tools" { Feature.tools }
    else if word == "try-evidence" { Feature.evidence }
    else if word == "try-budget" { Feature.budget }
    else if word == "try-duplicate" { Feature.duplicate }
    else if word == "try-access" { Feature.access }
    else { null }
}

/// The step after an accepted word. Any other accepted word keeps the step.
fn following(feature: Feature, step: Step, word: String) -> Step {
    let billed = contains(["bill", "bill-6", "bill-7"], word);
    let priced = contains(["reserve-6", "reserve-4", "reserve-11", "reserve-unpriced"], word);
    if step == Step.mention && word == "mention" {
        if feature == Feature.duplicate { Step.again } else { Step.claim }
    }
    else if step == Step.claim && word == "assign" { Step.question }
    else if step == Step.question && priced { Step.priced }
    else if (step == Step.question || step == Step.priced) && word == "send" { Step.charge }
    else if step == Step.charge && word == "missing" { Step.uncertain }
    else if (step == Step.charge || step == Step.uncertain) && billed { Step.reply }
    else if step == Step.reply && word == "ask" { Step.tool }
    else if step == Step.reply && word == "answer" { Step.finish }
    else if step == Step.tool && word == "read" { Step.result }
    else if step == Step.result && word == "result" { Step.followup }
    else if word == "revoke" { Step.withdrawn }
    else if step == Step.followup && priced { Step.followupPriced }
    else if (step == Step.followup || step == Step.followupPriced) && word == "send" { Step.followupCharge }
    else if step == Step.followupCharge && billed { Step.answer }
    else if step == Step.answer && word == "answer" { Step.finish }
    else if step == Step.finish && word == "complete" { Step.done }
    else if step == Step.again && word == "mention" { Step.compete }
    else if step == Step.compete && (word == "claim" || word == "claim-two") { Step.held }
    else if step == Step.held && word == "expire" { Step.expired }
    else if step == Step.held && word == "finish-first" { Step.settled }
    else if step == Step.expired && word == "rival" { Step.taken }
    else if step == Step.taken && word == "finish-second" { Step.settled }
    else { step }
}

examples following {
    case(Feature.recovery, Step.mention, "install") => Step.mention;
    case(Feature.recovery, Step.mention, "mention") => Step.claim;
    case(Feature.duplicate, Step.mention, "mention") => Step.again;
    case(Feature.tools, Step.reply, "ask") => Step.tool;
    case(Feature.evidence, Step.reply, "answer") => Step.finish;
    case(Feature.recovery, Step.result, "read") => Step.result;
    case(Feature.budget, Step.charge, "missing") => Step.uncertain;
    case(Feature.budget, Step.uncertain, "bill") => Step.reply;
    case(Feature.duplicate, Step.settled, "mention") => Step.settled;
    case(Feature.access, Step.result, "revoke") => Step.withdrawn;
    case(Feature.recovery, Step.finish, "complete") => Step.done;
}

/// The browser simulation drives this system. Every rule belongs to the desk.
/// Times are those of cases/worker.spec, so the lease and the grant stay valid.
/// Only `expire` moves the inbox clock, to the end of the first lease.
system SimulatedDesk {
    effects network;
    part desk: support::SupportConsumer {};
    state {
        sock: SocketHandle? = null;
        feature: Feature = Feature.recovery;
        turn: agents::Turn = 1;
        time: inbound::Instant = 1;
        first: inbound::Worker = "one";
        step: Step = Step.mention;
        last: String = "";
    }

    let now: native::Instant = state.turn * 2;
    let second: inbound::Worker = if state.first == "one" { "two" } else { "one" };

    event Install {}
    event Mention {}
    event Changed { tenant: inbound::Tenant; app: String; installation: String; revision: inbound::Revision; message: inbound::Mention; }
    event Claim {
        event: inbound::EventId; root: inbound::Timestamp; revision: inbound::Revision;
        worker: inbound::Worker; at: inbound::Instant;
    }
    event Finish {
        event: inbound::EventId; worker: inbound::Worker; generation: inbound::Epoch; revision: inbound::Revision;
        at: inbound::Instant; status: agents::IssueStatus;
    }
    event Revoke { revision: inbound::Revision; }
    event Assign { event: inbound::EventId; worker: inbound::Worker; revision: inbound::Revision; at: inbound::Instant; }
    event Reserve { turn: agents::Turn; at: native::Instant; }
    event Offer { turn: agents::Turn; price: native::Units?; at: native::Instant; }
    event Prepare { at: native::Instant; }
    event Send { at: native::Instant; }
    event Missing {}
    event Bill { turn: agents::Turn; units: native::Units; }
    event Ask { at: native::Instant; }
    event AskOther { at: native::Instant; }
    event Answer { at: native::Instant; }
    event Read { at: native::Instant; }
    event Result { at: native::Instant; }
    event Complete { worker: inbound::Worker; revision: inbound::Revision; at: inbound::Instant; }

    deliver {
        Install: [desk.install];
        Mention: [desk.redeliver];
        Changed: [desk.inbox.receive];
        Claim: [desk.inbox.claim];
        Finish: [desk.inbox.finish];
        Revoke: [desk.inbox.revoke];
        Assign: [desk.dispatch];
        Reserve: [desk.worker.bot.reserveFor];
        Offer: [desk.worker.bot.offerPrice];
        Prepare: [desk.worker.bot.prepareFor];
        Send: [desk.worker.bot.sendAt];
        Missing: [desk.worker.bot.chargeMissing];
        Bill: [desk.worker.bot.bill];
        Ask: [desk.worker.bot.requestIssue];
        AskOther: [desk.worker.bot.requestOther];
        Answer: [desk.worker.bot.answerAt];
        Read: [desk.worker.bot.inspectIssue];
        Result: [desk.worker.bot.statusReceived];
        Complete: [desk.close];
    }

    #[auto(true)]
    operation bind() answers { socket: SocketHandle?, bound: String, failure: String }
        via boundary::udp_bind { name: "visitor" }
    {
        require state.sock == null;
        require answer.failure == "";
        update { sock: answer.socket };
    }

    operation observe() answers { data: String, peer: String, failure: String }
        via boundary::udp_try_recv { socket: state.sock, size: 0 }
    {
        require answer.failure == "" else failed;
        require utf8_valid(answer.data) else not-text;
        let word = octets_text(answer.data, "utf8");
        require contains(words(), word) else unknown-word;
        let feature = opened(word);
        require feature == null || state.last == "" else already-open;
        emit Install when word == "install";
        emit Mention when word == "mention";
        emit Changed {
            tenant: 8, app: "A1", installation: "I1", revision: 7,
            message: inbound::mention("E1", "U2", inbound::Origin.member, "10.200", null),
        } when word == "mention-changed";
        emit Claim {event: "E1", root: "10.200", revision: 7, worker: "one", at: state.time} when word == "claim";
        emit Claim {event: "E1", root: "10.200", revision: 7, worker: "two", at: state.time} when word == "claim-two";
        emit Claim {event: "E1", root: "10.200", revision: 7, worker: second, at: state.time} when word == "rival";
        emit Finish {
            event: "E1", worker: state.first, generation: 1, revision: 7, at: state.time, status: agents::IssueStatus.open,
        } when word == "finish-first";
        emit Finish {
            event: "E1", worker: second, generation: 2, revision: 7, at: state.time, status: agents::IssueStatus.open,
        } when word == "finish-second";
        emit Revoke {revision: 7} when word == "revoke";
        emit Assign {event: "E1", worker: "one", revision: 7, at: 1} when word == "assign";
        emit Reserve {turn: state.turn, at: now} when word == "reserve";
        emit Offer {turn: state.turn, price: 6, at: now} when word == "reserve-6";
        emit Offer {turn: state.turn, price: 4, at: now} when word == "reserve-4";
        emit Offer {turn: state.turn, price: 11, at: now} when word == "reserve-11";
        emit Offer {turn: state.turn, price: null, at: now} when word == "reserve-unpriced";
        emit Prepare {at: now} when word == "prepare";
        emit Send {at: now} when word == "send";
        emit Missing when word == "missing";
        emit Bill {turn: state.turn, units: if state.turn == 1 { 3 } else { 2 }} when word == "bill";
        emit Bill {turn: state.turn, units: 6} when word == "bill-6";
        emit Bill {turn: state.turn, units: 7} when word == "bill-7";
        emit Ask {at: now} when word == "ask";
        emit AskOther {at: now} when word == "ask-other";
        emit Answer {at: now} when word == "answer";
        emit Read {at: 3} when word == "read";
        emit Result {at: 3} when word == "result";
        emit Complete {worker: "one", revision: 7, at: 5} when word == "complete";
        update {
            feature: if feature == null { state.feature } else { feature },
            turn: if word == "result" { 2 } else { state.turn },
            time: if word == "expire" { 6 } else { state.time },
            first: if word == "claim-two" { "two" } else { state.first },
            step: following(state.feature, state.step, word),
            last: word,
        };
    }
}

instance simulation {
    system: SimulatedDesk;
}
