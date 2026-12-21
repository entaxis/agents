systems 2

package a2a;

use agents;

/// One bounded review per delegation. Identifiers are opaque and issued by the host.
enum Version { v1, unsupported }
enum Protocol { httpJson, unsupported }
enum Skill { codeReview, unknown }
enum Content { review, other }
enum Security { verified, unknown }
enum Origin { local, remote }
enum Verdict { accept, changes }
enum Prompt { review, question, clarification }
enum Clarification { checkRegression, checkBaseline }
enum Phase { working, inputRequired, authRequired, completed, failed, canceled, rejected }
enum Waiting { idle, sent, followUp, subscribing, polling, canceling, uncertain }

struct Peer {
    tenant: Int;
    subject: String;
    revision: Int;
}

struct Card {
    agent: Peer;
    version: Version;
    protocol: Protocol;
    skill: Skill;
    input: Content;
    output: Content;
    security: Security;
    streaming: Bool;
    push: Bool;
    requiredExtensions: Bool;
}

struct Target {
    patch: agents::PatchRef;
    revision: Int;
    digest: agents::PatchDigest;
}

struct Grant {
    caller: Peer;
    reviewer: Peer;
    target: Target;
    depth: Int;
    limit: Int;
    origin: Origin;
}

struct Handle {
    taskId: String;
    contextId: String;
}

struct Message {
    messageId: String;
    handle: Handle?;
    target: Target;
    prompt: Prompt;
    input: Clarification?;
}

struct Direct {
    messageId: String;
    contextId: String;
    target: Target;
    skill: Skill;
}

struct Artifact {
    issuer: Peer;
    handle: Handle;
    target: Target;
    verdict: Verdict;
    digest: String;
}

struct Task {
    handle: Handle;
    phase: Phase;
    artifact: Artifact?;
}

enum Command { sendMessage(Message), getTask(Handle), subscribe(Handle), cancelTask(Handle) }
enum Update { message(Direct), task(Task) }

fn identifier(value: String) -> Bool {
    matches_regex(value, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,95}$")
}

fn admitted(card: Card, grant: Grant) -> Bool {
    card.agent == grant.reviewer && grant.caller.tenant == grant.reviewer.tenant && grant.caller.tenant > 0
        && identifier(grant.caller.subject) && identifier(grant.reviewer.subject) && grant.caller.subject != grant.reviewer.subject
        && grant.caller.revision > 0 && grant.reviewer.revision > 0
        && grant.depth >= 0 && grant.depth < grant.limit && grant.limit <= 8
        && identifier(grant.target.patch.id) && grant.target.revision > 0 && matches_regex(grant.target.digest.sha256, "^sha256:[a-f0-9]{64}$")
        && card.version == Version.v1 && card.protocol == Protocol.httpJson && card.skill == Skill.codeReview
        && card.input == Content.review && card.output == Content.review && card.security == Security.verified
        && !card.requiredExtensions && !card.push
}

fn valid(handle: Handle) -> Bool {
    identifier(handle.taskId) && identifier(handle.contextId)
}

fn terminal(phase: Phase) -> Bool {
    phase == Phase.completed || phase == Phase.canceled || phase == Phase.failed || phase == Phase.rejected
}

fn artifact(issuer: Peer, handle: Handle, target: Target, verdict: Verdict) -> Artifact {
    let identity = str(issuer.tenant) + "\n" + issuer.subject + "\n" + str(issuer.revision);
    let revision = target.patch.id + "\n" + str(target.revision) + "\n" + target.digest.sha256;
    let digest = sha256(identity + "\n" + handle.taskId + "\n" + handle.contextId + "\n" + revision + "\n" + str(verdict));
    Artifact {issuer: issuer, handle: handle, target: target, verdict: verdict, digest: digest}
}

fn verified(task: Task, grant: Grant) -> Bool {
    valid(task.handle) && if task.phase == Phase.completed {
        task.artifact != null && task.artifact == artifact(grant.reviewer, task.handle, grant.target, task.artifact.verdict)
    } else { task.artifact == null }
}

fn running(handle: Handle, phase: Phase) -> Task {
    Task {handle: handle, phase: phase, artifact: null}
}

fn initial(id: String, prompt: Prompt, target: Target) -> Message {
    Message {messageId: id, handle: null, target: target, prompt: prompt, input: null}
}

fn followUp(id: String, handle: Handle, target: Target, value: Clarification) -> Message {
    Message {messageId: id, handle: handle, target: target, prompt: Prompt.clarification, input: value}
}

fn direct(handle: Handle, target: Target) -> Direct {
    Direct {messageId: handle.taskId, contextId: handle.contextId, target: target, skill: Skill.codeReview}
}

#[operations([receive])]
#[signatures({
    receive: {input: {source: Peer, command: Command}, refuses: [denied, conflict, invalid, missing, terminal, unsupported]},
})]
contract Delegation {
    guarantee state.starts <= 1;
    guarantee state.task == null || state.request != null;
    guarantee state.task == null || state.task.phase != Phase.completed || state.task.artifact != null;
}

#[operations([observe])]
#[signatures({
    observe: {input: {source: Peer, change: Update}, refuses: [denied, unexpected, missing, invalid, terminal]},
})]
contract Observations {
    guarantee state.task == null || state.directReply == null;
    guarantee state.task == null || state.task.phase != Phase.completed || state.task.artifact != null;
}

/// Host publication supplies the card and the immutable grant. A peer can never submit an observation.
system Server {
    port messages: offers Delegation;
    port client: requires Observations;
    event Replied { change: Update; }
    event Assigned { handle: Handle; target: Target; }
    event Clarified { handle: Handle; value: Clarification; }
    event Stopped { handle: Handle; }

    state {
        grant: Grant? = null;
        card: Card? = null;
        handle: Handle? = null;
        request: Message? = null;
        additional: Message? = null;
        task: Task? = null;
        starts: Int = 0;
        streaming: Bool = false;
        revoked: Bool = false;
    }

    let route: Grant? = state.grant;
    let handle: Handle? = state.handle;
    let task: Task? = state.task;
    let done: Bool = task != null && terminal(task.phase);
    let active: Bool = task != null && !done && !state.revoked;

    invariant route == null || state.card != null && handle != null && admitted(state.card, route) && route.origin == Origin.local;
    invariant task == null || route != null && task.handle == handle && verified(task, route);
    invariant !state.streaming || active && state.card.streaming;
    invariant (state.starts == 1) == (task != null);

    operation publish(grant: Grant, card: Card, issued: Handle) {
        require route == null && !state.revoked && grant.origin == Origin.local && admitted(card, grant) && valid(issued) else denied;
        update { grant: grant, card: card, handle: issued };
    }

    query discover(source: Peer) -> Card {
        require route != null && state.card != null && !state.revoked && source == route.caller else denied;
        state.card
    }

    operation receive(source: Peer, command: Command) {
        require route != null && handle != null && !state.revoked && source == route.caller else denied;
        let msg = match command { Command.sendMessage(message) => message, _ => null };
        let key = match command {
            Command.getTask(k) => k,
            Command.subscribe(k) => k,
            Command.cancelTask(k) => k,
            _ => null,
        };
        let repeated = msg != null && (msg == state.request || msg == state.additional);
        require msg == null || repeated || (state.request == null || msg.messageId != state.request.messageId)
            && (state.additional == null || msg.messageId != state.additional.messageId) else conflict;
        require msg == null || identifier(msg.messageId) && msg.target == route.target else denied;
        require key == null || task != null && key == handle else missing;
        require msg == null || msg.handle == null || task != null && msg.handle == handle else missing;
        let first = msg != null && state.request == null && msg.handle == null && msg.input == null && msg.prompt != Prompt.clarification;
        let question = first && msg.prompt == Prompt.question;
        let start = first && !question;
        let more = msg != null && !repeated && task != null && task.phase == Phase.inputRequired && state.additional == null
            && msg.handle == handle && msg.prompt == Prompt.clarification && msg.input != null;
        require msg == null || first || more || repeated else invalid;
        let subscribe = command == Command.subscribe(handle);
        let cancel = command == Command.cancelTask(handle);
        require !subscribe || state.card.streaming else unsupported;
        require !done || !subscribe && (!cancel || task.phase == Phase.canceled) else terminal;
        let next = if start || more { running(handle, Phase.working) } else { if cancel { running(handle, Phase.canceled) } else { task } };
        emit Assigned {handle: handle, target: route.target} when start;
        emit Clarified {handle: handle, value: msg.input} when more;
        emit Stopped {handle: handle} when cancel && !done;
        emit Replied {change: Update.message(direct(handle, route.target))} when next == null;
        emit Replied {change: Update.task(next)} when next != null;
        update {
            request: if first { msg } else { state.request }, additional: if more { msg } else { state.additional },
            task: next, starts: state.starts + if start { 1 } else { 0 },
            streaming: !cancel && (subscribe || state.streaming),
        };
    }

    /// The local owner confirms progress. Only cancellation stops a task on the caller's authority.
    operation progress(value: Task) {
        require active && route != null && value.handle == handle else missing;
        require verified(value, route) && value.phase != Phase.canceled else invalid;
        require task.phase == Phase.working || value.phase == Phase.failed || value.phase == Phase.rejected else waiting;
        require value.phase != Phase.inputRequired || state.additional == null else exhausted;
        emit Replied {change: Update.task(value)} when state.streaming;
        update { task: value, streaming: state.streaming && !terminal(value.phase) };
    }

    operation disconnect() {
        update { streaming: false };
    }

    operation revoke() {
        emit Stopped {handle: handle} when active;
        update { streaming: false, revoked: true };
    }
}

system Client {
    port server: requires Delegation;
    port responses: offers Observations;
    event Sent { command: Command; }

    state {
        grant: Grant? = null;
        card: Card? = null;
        request: Message? = null;
        additional: Message? = null;
        task: Task? = null;
        directReply: Direct? = null;
        waiting: Waiting = Waiting.idle;
        streaming: Bool = false;
        stopping: Bool = false;
        revoked: Bool = false;
    }

    let route: Grant? = state.grant;
    let task: Task? = state.task;
    let done: Bool = state.directReply != null || task != null && terminal(task.phase);
    let active: Bool = !state.revoked && route != null && !done;
    let idle: Bool = state.waiting == Waiting.idle;
    let known: Bool = task != null && active;

    invariant route == null || state.card != null && admitted(state.card, route) && route.origin == Origin.remote;
    invariant task == null || route != null && verified(task, route);
    invariant !state.streaming || known && state.card.streaming;
    invariant !state.stopping || known;

    operation select(grant: Grant, card: Card) {
        require route == null && !state.revoked && grant.origin == Origin.remote && admitted(card, grant) else denied;
        update { grant: grant, card: card };
    }

    operation submit(messageId: String, prompt: Prompt) {
        require active && route != null && state.request == null else denied;
        require identifier(messageId) && prompt != Prompt.clarification else invalid;
        let msg = initial(messageId, prompt, route.target);
        emit Sent {command: Command.sendMessage(msg)};
        update { request: msg, waiting: Waiting.sent };
    }

    operation clarify(messageId: String, value: Clarification) {
        require idle && known && !state.stopping && task.phase == Phase.inputRequired && state.additional == null else denied;
        require identifier(messageId) && messageId != state.request.messageId else invalid;
        let msg = followUp(messageId, task.handle, route.target, value);
        emit Sent {command: Command.sendMessage(msg)};
        update { additional: msg, waiting: Waiting.followUp };
    }

    operation subscribe() {
        require known && idle && !state.streaming && state.card.streaming && !state.stopping else denied;
        emit Sent {command: Command.subscribe(task.handle)};
        update { waiting: Waiting.subscribing };
    }

    operation reconcile() {
        require known && idle else missing;
        emit Sent {command: Command.getTask(task.handle)};
        update { waiting: Waiting.polling };
    }

    operation cancel() {
        require known && idle && !state.stopping else denied;
        emit Sent {command: Command.cancelTask(task.handle)};
        update { stopping: true, waiting: Waiting.canceling };
    }

    operation observe(source: Peer, change: Update) {
        require route != null && !state.revoked && source == route.reviewer else denied;
        require !done else terminal;
        require state.request != null && (!idle || state.streaming) else unexpected;
        let reply = match change { Update.message(msg) => msg, _ => null };
        let value = match change { Update.task(snapshot) => snapshot, _ => null };
        require reply == null || state.request.prompt == Prompt.question && identifier(reply.messageId) && identifier(reply.contextId)
            && reply.target == route.target && reply.skill == Skill.codeReview && task == null else invalid;
        require value == null || state.request.prompt == Prompt.review && verified(value, route) else invalid;
        require value == null || task == null || value.handle == task.handle else missing;
        let finished = value != null && terminal(value.phase);
        update {
            task: value, directReply: reply, waiting: Waiting.idle, stopping: state.stopping && !finished,
            streaming: !finished && (state.streaming || state.waiting == Waiting.subscribing),
        };
    }

    /// Losing the first send is not permission to submit again. With a task ID only read it back.
    operation disconnect() {
        let lost = task == null && state.request != null && !done;
        update { streaming: false, waiting: if lost { Waiting.uncertain } else { Waiting.idle } };
    }

    operation revoke() {
        update { revoked: true, streaming: false, stopping: false };
    }

    query result() -> Update {
        require !state.revoked && (state.directReply != null || task != null) else missing;
        if state.directReply != null { Update.message(state.directReply) } else { Update.task(task) }
    }
}
