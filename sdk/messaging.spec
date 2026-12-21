systems 2

package messaging;

use agents;
use team;

type MessageId = String;
type ChannelId = String;
type Cursor = Int;

struct Route {
    sender: team::MemberId;
    recipient: team::MemberId;
}

struct Channel {
    name: ChannelId;
    publishers: List<team::MemberId>;
    members: List<team::MemberId>;
}

struct Network {
    plan: team::Plan;
    routes: List<Route>;
    channels: List<Channel>;
    capacity: Int;
    limit: Int;
}

struct Response {
    question: MessageId;
    verdict: team::Verdict;
}

enum Destination { direct(team::MemberId), channel(ChannelId) }
enum Content { patch, ask(team::Job), answer(Response) }

struct Note {
    id: MessageId;
    target: agents::CheckTarget;
    destination: Destination;
    content: Content;
    expires: team::Tick;
}

struct Message {
    sender: team::MemberId;
    note: Note;
}

struct Delivery {
    run: agents::RunId;
    cursor: Cursor;
    message: Message;
}

struct Entry {
    recipient: team::MemberId;
    item: Delivery;
    seen: Bool;
    acknowledged: Bool;
}

struct Counts {
    posted: Int;
    pending: Int;
    delivered: Int;
    acknowledged: Int;
    expired: Int;
    withdrawn: Int;
}

fn distinct(names: List<team::MemberId>, members: List<team::MemberId>) -> Bool {
    len(names) > 0 && len(set(names)) == len(names) && all(names, |m| contains(members, m))
}

fn valid(network: Network) -> Bool {
    let ids = map(network.plan.members, |m| m.id);
    team::admitted(network.plan) && network.capacity > 0 && network.limit >= network.capacity
        && len(set(network.routes)) == len(network.routes)
        && all(network.routes, |r| r.sender != r.recipient && contains(ids, r.sender) && contains(ids, r.recipient))
        && len(set(map(network.channels, |c| c.name))) == len(network.channels)
        && all(network.channels, |c| team::memberName(c.name) && distinct(c.publishers, ids) && distinct(c.members, ids)
            && all(c.publishers, |sender| !contains(c.members, sender)))
}

fn audience(network: Network, message: Message) -> List<team::MemberId> {
    let sender = message.sender;
    match message.note.destination {
        Destination.direct(to) => if contains(network.routes, Route {sender: sender, recipient: to}) { [to] } else { [] },
        Destination.channel(name) => {
            let grants = filter(network.channels, |c| c.name == name && contains(c.publishers, sender));
            if len(grants) == 1 && message.note.content == Content.patch { grants[0].members } else { [] }
        },
    }
}

fn addresses(message: Message, to: team::MemberId, id: MessageId) -> Bool {
    message.note.destination == Destination.direct(to) && match message.note.content {
        Content.answer(r) => r.question == id,
        _ => false,
    }
}

/// Each admitted, unexpired question holds room for exactly one answer in history.
fn unanswered(history: List<Message>, clock: team::Tick) -> Int {
    count(history, |m| m.note.expires > clock && match m.note.content {
        Content.ask(job) => match m.note.destination {
            Destination.direct(to) => !any(history, |a| a.sender == to && addresses(a, m.sender, m.note.id)),
            _ => false,
        },
        _ => false,
    })
}

fn needed(content: Content) -> Int {
    match content { Content.ask(job) => 2, Content.answer(response) => 0, Content.patch => 1 }
}

fn allowed(network: Network, entries: List<Entry>, history: List<Message>, message: Message, to: team::MemberId, clock: team::Tick) -> Bool {
    let sender = message.sender;
    let note = message.note;
    match note.content {
        Content.patch => true,
        Content.ask(job) => job != team::Job.candidate && team::authorized(network.plan, to, job)
            && contains(network.routes, Route {sender: to, recipient: sender}),
        Content.answer(r) => any(entries, |e| e.recipient == sender && e.seen && e.item.message.sender == to
            && e.item.message.note.expires > clock && note.expires <= e.item.message.note.expires && e.item.message.note.id == r.question
            && match e.item.message.note.content { Content.ask(job) => team::authorized(network.plan, sender, job), _ => false })
            && !any(history, |m| m.sender == sender && addresses(m, to, r.question)),
    }
}

fn queue(entries: List<Entry>, member: team::MemberId, clock: team::Tick) -> List<Entry> {
    filter(entries, |e| e.recipient == member && !e.acknowledged && e.item.message.note.expires > clock)
}

fn enqueue(run: agents::RunId, entries: List<Entry>, member: team::MemberId, message: Message) -> Entry {
    let cursor = 1 + count(entries, |e| e.recipient == member);
    Entry {recipient: member, item: Delivery {run: run, cursor: cursor, message: message}, seen: false, acknowledged: false}
}

fn mark(entry: Entry, ack: Bool) -> Entry {
    Entry {recipient: entry.recipient, item: entry.item, seen: true, acknowledged: ack}
}

fn totals(entries: List<Entry>, size: Int, clock: team::Tick, revoked: Bool) -> Counts {
    let pending = filter(entries, |e| !e.acknowledged && e.item.message.note.expires > clock);
    Counts {
        posted: size,
        pending: if revoked { 0 } else { count(pending, |e| !e.seen) },
        delivered: if revoked { 0 } else { count(pending, |e| e.seen) },
        acknowledged: count(entries, |e| e.acknowledged),
        expired: count(entries, |e| !e.acknowledged && e.item.message.note.expires <= clock),
        withdrawn: if revoked { len(pending) } else { 0 },
    }
}

#[operations([post, take, read, acknowledge])]
#[signatures({
    post: {input: {run: agents::RunId, sender: team::MemberId, note: Note}, refuses: [denied, conflict, invalid, expired, limit, full]},
    take: {input: {run: agents::RunId, member: team::MemberId}, refuses: [denied, empty]},
    read: {kind: query, input: {run: agents::RunId, member: team::MemberId}, returns: Delivery, refuses: [denied, empty]},
    acknowledge: {input: {run: agents::RunId, member: team::MemberId, cursor: Cursor}, refuses: [denied, stale]},
})]
contract Exchange {
    guarantee all(state.entries, |e| !e.acknowledged || e.seen);
}

#[operations([receive, clear, advance, revoke])]
#[signatures({
    receive: {input: {member: team::MemberId, delivery: Delivery}, refuses: [denied, conflict]},
    clear: {input: {member: team::MemberId, cursor: Cursor}, refuses: [denied]},
    advance: {input: {at: team::Tick}},
    revoke: {input: {}},
})]
contract Deliveries {
    guarantee state.item == null || !state.revoked && state.item.run == params.run && state.item.message.note.expires > state.clock;
}

/// One conversation per run and exact patch. The host supplies identities, the clock and revocation.
/// Messages cannot carry grants, leases, approvals or executable content.
system Mailbox {
    port messages: offers Exchange;
    port clients: requires Deliveries;

    event Received { member: team::MemberId; delivery: Delivery; }
    event Cleared { member: team::MemberId; cursor: Cursor; }
    event Advanced { at: team::Tick; }
    event Revoked {}

    state {
        target: agents::CheckInvocation? = null;
        network: Network? = null;
        clock: team::Tick = 0;
        revoked: Bool = false;
        history: List<Message> = [];
        entries: List<Entry> = [];
    }

    let target: agents::CheckInvocation? = state.target;
    let network: Network? = state.network;
    let open: Bool = network != null && !state.revoked && state.clock < network.plan.duration;
    let committed: Int = len(state.history) + unanswered(state.history, state.clock);
    let metrics: Counts = totals(state.entries, len(state.history), state.clock, state.revoked);

    invariant (target == null) == (network == null);
    invariant network == null || committed <= network.limit;
    invariant all(state.entries, |e| e.item.run == target.run && contains(state.history, e.item.message));
    invariant metrics.pending + metrics.delivered + metrics.acknowledged + metrics.expired + metrics.withdrawn == len(state.entries);

    operation configure(target: agents::CheckInvocation, network: Network) {
        require state.network == null else closed;
        require valid(network) && team::memberName(target.run) && target.turn > 0 && team::memberName(target.target.patch.id)
            && target == agents::retryInvocation(target.run, target.turn, target.target.patch, target.target.rule) else invalid;
        update { target: target, network: network };
    }

    operation advance(at: team::Tick) {
        require open else closed;
        require at > state.clock else stale;
        emit Advanced {at: at};
        update { clock: at };
    }

    operation revoke() {
        require open else closed;
        emit Revoked;
        update { revoked: true };
    }

    operation post(run: agents::RunId, sender: team::MemberId, note: Note) {
        require open && run == target.run else denied;
        let message = Message {sender: sender, note: note};
        let recipients = audience(network, message);
        require len(recipients) > 0 else denied;
        let repeat = contains(state.history, message);
        require repeat || all(state.history, |m| m.sender != sender || m.note.id != note.id) else conflict;
        require note.target == target.target && team::memberName(note.id) else invalid;
        require repeat || note.expires > state.clock && note.expires <= network.plan.duration else expired;
        require repeat || all(recipients, |to| allowed(network, state.entries, state.history, message, to, state.clock)) else denied;
        require repeat || committed + needed(note.content) <= network.limit else limit;
        require repeat || all(recipients, |to| len(queue(state.entries, to, state.clock)) < network.capacity) else full;
        update {
            history: if repeat { state.history } else { append(state.history, message) },
            entries: if repeat { state.entries } else {
                state.entries + map(recipients, |to| enqueue(run, state.entries, to, message))
            },
        };
    }

    operation take(run: agents::RunId, member: team::MemberId) {
        require open && run == target.run else denied;
        let next = queue(state.entries, member, state.clock);
        require len(next) > 0 else empty;
        emit Received {member: member, delivery: next[0].item};
        update { entries: map(state.entries, |e| if e == next[0] { mark(e, false) } else { e }) };
    }

    query read(run: agents::RunId, member: team::MemberId) -> Delivery {
        require open && run == target.run else denied;
        let next = queue(state.entries, member, state.clock);
        require len(next) > 0 && next[0].seen else empty;
        next[0].item
    }

    operation acknowledge(run: agents::RunId, member: team::MemberId, cursor: Cursor) {
        require open && run == target.run else denied;
        let matches = filter(state.entries, |e| e.recipient == member && e.item.cursor == cursor);
        require len(matches) == 1 && matches[0].seen && (matches[0].acknowledged || matches[0].item.message.note.expires > state.clock) else stale;
        emit Cleared {member: member, cursor: cursor};
        update { entries: map(state.entries, |e| if e == matches[0] { mark(e, true) } else { e }) };
    }

    query counts() -> Counts { metrics }
}

/// Publish only this port to the authenticated participant.
#[operations([post, next, read, acknowledge])]
#[signatures({
    post: {input: {note: Note}, refuses: [denied]},
    next: {input: {}, refuses: [denied]},
    read: {kind: query, input: {}, returns: Delivery, refuses: [denied, empty]},
    acknowledge: {input: {cursor: Cursor}, refuses: [denied]},
})]
contract Correspondence {
    guarantee state.item == null || state.item.run == params.run && state.item.cursor == state.cursor;
}

/// Bind each endpoint to one authenticated member on its link. A caller never supplies
/// the sender, recipient identity for a read, or conversation ID.
system Participant {
    params {
        member: team::MemberId = "";
        run: agents::RunId = "";
    }

    port messages: offers Correspondence;
    port incoming: offers Deliveries;
    port remote: requires Exchange;

    state {
        item: Delivery? = null;
        cursor: Cursor = 0;
        clock: team::Tick = 0;
        revoked: Bool = false;
    }

    let authorized: Bool = !state.revoked && team::memberName(params.run) && team::memberName(params.member);

    operation receive(member: team::MemberId, delivery: Delivery) {
        require !state.revoked && member == params.member && delivery.run == params.run
            && team::memberName(member) && team::memberName(delivery.run) && delivery.message.note.expires > state.clock else denied;
        require state.item == delivery || state.item == null && delivery.cursor > state.cursor else conflict;
        update { item: delivery, cursor: delivery.cursor };
    }

    operation clear(member: team::MemberId, cursor: Cursor) {
        require member == params.member else denied;
        update { item: if state.item != null && state.item.cursor == cursor { null } else { state.item } };
    }

    operation advance(at: team::Tick) {
        update {
            clock: if at > state.clock { at } else { state.clock },
            item: if state.item != null && state.item.message.note.expires <= at { null } else { state.item },
        };
    }

    operation revoke() {
        update { revoked: true, item: null };
    }

    query read() -> Delivery {
        require authorized else denied;
        require state.item != null else empty;
        state.item
    }

    event Sent { note: Note; }
    event Requested {}
    event Accepted { cursor: Cursor; }

    operation post(note: Note) {
        require authorized else denied;
        emit Sent {note: note};
        update {};
    }

    operation next() {
        require authorized else denied;
        emit Requested {};
        update {};
    }

    operation acknowledge(cursor: Cursor) {
        require authorized else denied;
        emit Accepted {cursor: cursor};
        update {};
    }
}
