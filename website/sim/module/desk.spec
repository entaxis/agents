systems 2

use agents;
use inbound;
use native;
use support;

/// The stories a visitor can watch. The word of a story opens it on a fresh desk.
enum Story { crash, tools, evidence, budget, duplicate, access }

/// What happens in one beat of a story. Each act is an observation that a live
/// deployment gets from its connector, its provider or its issue tracker.
/// `wait` moves the time of the leases. `crash` and `end` are for the page: it
/// stops the process or opens the next story.
enum Act {
    open, install, deliver, deliverAgain, deliverChanged, claim, claimTwo, claimAgain, finishOne, finishTwo, wait, revoke,
    assign, reserve, reserveHigh, reserveLow, prepare, send, bill, billHigh, billAll,
    ask, askOrder, askOther, read, readAgain, crash, result, answer, complete, end
}

/// An act and the time until the next one.
struct Beat {
    act: Act,
    hold: Duration,
}

/// The story a word opens.
fn chosen(word: String) -> Story? {
    if word == "crash" { Story.crash }
    else if word == "tools" { Story.tools }
    else if word == "evidence" { Story.evidence }
    else if word == "budget" { Story.budget }
    else if word == "duplicate" { Story.duplicate }
    else if word == "access" { Story.access }
    else { null }
}

/// From the chat message to a started agent. Only the first story takes its time, the others share one caption for some beats.
fn opening(brief: Bool) -> List<Beat> {
    [
        Beat {act: Act.install, hold: if brief { 0.2 } else { 0.4 }},
        Beat {act: Act.deliver, hold: if brief { 2.4 } else { 3 }},
        Beat {act: Act.claim, hold: if brief { 1.6 } else { 3.2 }},
        Beat {act: Act.assign, hold: if brief { 2 } else { 2.2 }},
    ]
}

/// One call to the model, from the reserved price to the reported one.
fn question(brief: Bool) -> List<Beat> {
    [
        Beat {act: Act.reserve, hold: if brief { 1.4 } else { 3.2 }},
        Beat {act: Act.prepare, hold: if brief { 0.9 } else { 1 }},
        Beat {act: Act.send, hold: if brief { 1.6 } else { 2.6 }},
        Beat {act: Act.bill, hold: if brief { 1.6 } else { 2.8 }},
    ]
}

/// The model asks for the granted issue and the tool answers.
fn lookup() -> List<Beat> {
    [
        Beat {act: Act.ask, hold: 2.4},
        Beat {act: Act.read, hold: 2.8},
        Beat {act: Act.result, hold: 2.4},
    ]
}

/// The model answers and the task closes.
fn closing() -> List<Beat> {
    [Beat {act: Act.answer, hold: 2.4}, Beat {act: Act.complete, hold: 3}]
}

/// The lease of the first worker runs out.
fn expiry() -> List<Beat> {
    map(range(5), |i| Beat {act: Act.wait, hold: 0.6})
}

/// The agent calls a tool and its process ends before the result arrives.
fn crashStory() -> List<Beat> {
    opening(false) + question(false)
        + [
            Beat {act: Act.ask, hold: 2.6},
            Beat {act: Act.read, hold: 3},
            Beat {act: Act.crash, hold: 6},
            Beat {act: Act.readAgain, hold: 4.4},
            Beat {act: Act.result, hold: 2.8},
        ]
        + question(true) + closing()
}

/// The model asks for a tool and an issue that this agent was not granted.
fn toolsStory() -> List<Beat> {
    opening(true) + question(true)
        + [Beat {act: Act.askOrder, hold: 3.6}, Beat {act: Act.askOther, hold: 3.6}]
        + lookup() + question(true) + closing()
}

/// The model answers without a look at the issue.
fn evidenceStory() -> List<Beat> {
    opening(true) + question(true)
        + [Beat {act: Act.answer, hold: 2.6}, Beat {act: Act.complete, hold: 3.8}]
        + expiry()
        + [Beat {act: Act.claimAgain, hold: 3}]
}

/// A charge above its reservation and a price above the rest of the budget.
fn budgetStory() -> List<Beat> {
    opening(true)
        + [
            Beat {act: Act.reserve, hold: 2.6},
            Beat {act: Act.prepare, hold: 0.9},
            Beat {act: Act.send, hold: 1.8},
            Beat {act: Act.billHigh, hold: 3.6},
            Beat {act: Act.bill, hold: 2.6},
        ]
        + lookup()
        + [
            Beat {act: Act.reserveHigh, hold: 4},
            Beat {act: Act.reserveLow, hold: 2.8},
            Beat {act: Act.prepare, hold: 0.9},
            Beat {act: Act.send, hold: 1.8},
            Beat {act: Act.billAll, hold: 2.6},
        ]
        + closing()
}

/// The same mention arrives three times and two workers want it.
fn duplicateStory() -> List<Beat> {
    [
        Beat {act: Act.install, hold: 0.2},
        Beat {act: Act.deliver, hold: 2.4},
        Beat {act: Act.deliverAgain, hold: 3},
        Beat {act: Act.deliverChanged, hold: 3.6},
        Beat {act: Act.claim, hold: 3.2},
        Beat {act: Act.claimTwo, hold: 3.4},
    ]
        + expiry()
        + [
            Beat {act: Act.claimAgain, hold: 2.8},
            Beat {act: Act.finishOne, hold: 3.6},
            Beat {act: Act.finishTwo, hold: 2.8},
            Beat {act: Act.deliverAgain, hold: 3},
        ]
}

/// Access ends while the tool works.
fn accessStory() -> List<Beat> {
    opening(true) + question(true)
        + [
            Beat {act: Act.ask, hold: 2.2},
            Beat {act: Act.read, hold: 2.6},
            Beat {act: Act.revoke, hold: 3.6},
            Beat {act: Act.result, hold: 3.6},
            Beat {act: Act.complete, hold: 3.6},
        ]
}

fn beats(story: Story?) -> List<Beat> {
    let played = if story == Story.crash { crashStory() }
        else if story == Story.tools { toolsStory() }
        else if story == Story.evidence { evidenceStory() }
        else if story == Story.budget { budgetStory() }
        else if story == Story.duplicate { duplicateStory() }
        else if story == Story.access { accessStory() }
        else { [] };
    append(played, Beat {act: Act.end, hold: 60})
}

/// The compiled module tells the story by its own clock. Every rule belongs to
/// the desk. `next` asks for a beat through the module's own endpoint. `observe`
/// opens it and sets the pause that follows, so a late start delays the story and
/// skips nothing. `play` sends the number of the open beat, and `observe` acts on it.
/// A refused act changes nothing and the story still goes on. Times inside the acts
/// are those of cases/worker.spec, so the lease and the grant stay valid until `wait`
/// moves `time` past them.
system SimulatedDesk {
    effects network;
    part desk: support::SupportConsumer {};
    state {
        sock: SocketHandle? = null;
        address: String = "";
        story: Story? = null;
        beat: Int = -1;
        length: Int = 0;
        act: Act = Act.open;
        turn: agents::Turn = 1;
        time: inbound::Instant = 1;
        opened: Bool = false;
        due: Time? = null;
    }

    let story: List<Beat> = beats(state.story);
    let at: native::Instant = state.turn * 2;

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
    event Bill { turn: agents::Turn; units: native::Units; }
    event Ask { at: native::Instant; }
    event AskOther { read: native::Read; at: native::Instant; }
    event Read { at: native::Instant; }
    event Result { at: native::Instant; }
    event Answer { at: native::Instant; }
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
        Bill: [desk.worker.bot.bill];
        Ask: [desk.worker.bot.requestIssue];
        AskOther: [desk.worker.bot.requestOther];
        Read: [desk.worker.bot.inspectIssue];
        Result: [desk.worker.bot.statusReceived];
        Answer: [desk.worker.bot.answerAt];
        Complete: [desk.close];
    }

    #[auto(true)]
    operation bind() answers { socket: SocketHandle?, bound: String, failure: String }
        via boundary::udp_bind { name: "visitor" }
    {
        require state.sock == null;
        require answer.failure == "";
        update { sock: answer.socket, address: answer.bound };
    }

    #[at(state.due)]
    operation next() answers { sent: Int, failure: String }
        via boundary::udp_send { socket: state.sock, peer: state.address, data: "open " + str(state.beat + 1) }
    {
        require answer.failure == "";
        require state.beat + 1 < len(let.story) else over;
        update { due: null };
    }

    #[auto(true)]
    operation play() answers { sent: Int, failure: String }
        via boundary::udp_send { socket: state.sock, peer: state.address, data: str(state.beat) }
    {
        require state.opened;
        require answer.failure == "";
        update { opened: false };
    }

    operation observe() answers { data: String, peer: String, failure: String }
        via boundary::udp_try_recv { socket: state.sock, size: 0 }
    {
        require answer.failure == "" else failed;
        require utf8_valid(answer.data) else not-text;
        let word = octets_text(answer.data, "utf8");
        let chosen = if state.story == null { chosen(word) } else { null };
        let opens = state.story != null && word == "open " + str(state.beat + 1);
        let plays = state.story != null && word == str(state.beat);
        require let.chosen != null || let.opens || let.plays else late;
        let act = if let.plays { state.act } else { Act.open };
        let beat = if let.opens { let.story[state.beat + 1] } else { Beat {act: state.act, hold: 2.6} };
        emit Install when let.act == Act.install;
        emit Mention when let.act == Act.deliver || let.act == Act.deliverAgain;
        emit Changed {
            tenant: 8, app: "A1", installation: "I1", revision: 7,
            message: inbound::mention("E1", "U2", inbound::Origin.member, "10.200", null),
        } when let.act == Act.deliverChanged;
        emit Claim {event: "E1", root: "10.200", revision: 7, worker: "one", at: state.time} when let.act == Act.claim;
        emit Claim {event: "E1", root: "10.200", revision: 7, worker: "two", at: state.time}
            when let.act == Act.claimTwo || let.act == Act.claimAgain;
        emit Finish {
            event: "E1", worker: "one", generation: 1, revision: 7, at: state.time, status: agents::IssueStatus.open,
        } when let.act == Act.finishOne;
        emit Finish {
            event: "E1", worker: "two", generation: 2, revision: 7, at: state.time, status: agents::IssueStatus.open,
        } when let.act == Act.finishTwo;
        emit Revoke {revision: 7} when let.act == Act.revoke;
        emit Assign {event: "E1", worker: "one", revision: 7, at: 1} when let.act == Act.assign;
        emit Reserve {turn: state.turn, at: let.at} when let.act == Act.reserve;
        emit Offer {turn: state.turn, price: 6, at: let.at} when let.act == Act.reserveHigh;
        emit Offer {turn: state.turn, price: 4, at: let.at} when let.act == Act.reserveLow;
        emit Prepare {at: let.at} when let.act == Act.prepare;
        emit Send {at: let.at} when let.act == Act.send;
        emit Bill {
            turn: state.turn,
            units: if state.story == Story.budget { 6 } else if state.turn == 1 { 3 } else { 2 },
        } when let.act == Act.bill;
        emit Bill {turn: state.turn, units: 7} when let.act == Act.billHigh;
        emit Bill {turn: state.turn, units: 4} when let.act == Act.billAll;
        emit Ask {at: let.at} when let.act == Act.ask;
        emit AskOther {read: native::Read.order(9), at: let.at} when let.act == Act.askOrder;
        emit AskOther {read: native::Read.issue(43), at: let.at} when let.act == Act.askOther;
        emit Read {at: 3} when let.act == Act.read || let.act == Act.readAgain;
        emit Result {at: 3} when let.act == Act.result;
        emit Answer {at: let.at} when let.act == Act.answer;
        emit Complete {worker: "one", revision: 7, at: 5} when let.act == Act.complete;
        update {
            story: if let.chosen == null { state.story } else { let.chosen },
            length: if let.chosen == null { state.length } else { len(beats(let.chosen)) },
            beat: if let.opens { state.beat + 1 } else { state.beat },
            act: let.beat.act,
            turn: if let.opens && state.act == Act.result { 2 } else { state.turn },
            time: if let.opens && let.beat.act == Act.wait { state.time + 1 } else { state.time },
            opened: let.opens,
            due: if let.plays { state.due } else { now + let.beat.hold },
        };
    }
}

instance simulation {
    system: SimulatedDesk;
}
