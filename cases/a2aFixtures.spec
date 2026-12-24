systems 2

package a2a;

use agentic-sdk;

fn bindingFor(id: String, revision: Int) -> agentic-sdk::Correlation {
    agentic-sdk::Correlation {delegation: "review-1", caller: principal("caller"), initial: id, target: subject(revision)}
}

fn card(version: agentic-sdk::A2aProtocolVersion, stream: Bool) -> agentic-sdk::Card {
    agentic-sdk::Card {agent: principal("reviewer"), version: version, protocol: agentic-sdk::Protocol.httpJson, skill: agentic-sdk::Skill.codeReview,
        input: agentic-sdk::MessageContentKind.review, output: agentic-sdk::MessageContentKind.review, security: agentic-sdk::Security.verified, streaming: stream, push: false, requiredExtensions: false}
}

fn completed(owner: String, revision: Int, verdict: agentic-sdk::ArtifactVerdict) -> agentic-sdk::DelegatedTask {
    let handle = key("t1", "c1");
    let binding = bindingFor("m1", revision);
    agentic-sdk::DelegatedTask {correlation: binding, handle: handle, phase: agentic-sdk::TaskPhase.completed, artifact: agentic-sdk::artifact(principal(owner), handle, binding, verdict)}
}

fn grant(origin: agentic-sdk::PeerOrigin, depth: Int) -> agentic-sdk::PeerGrant {
    agentic-sdk::PeerGrant {delegation: "review-1", caller: principal("caller"), reviewer: principal("reviewer"), target: subject(7), depth: depth, limit: 2, origin: origin}
}

fn key(taskId: String, context: String) -> agentic-sdk::TaskHandle {
    agentic-sdk::TaskHandle {taskId: taskId, contextId: context}
}

fn principal(subject: String) -> agentic-sdk::Peer {
    agentic-sdk::Peer {tenant: 8, subject: subject, revision: 3}
}

fn review(id: String) -> agentic-sdk::Command {
    agentic-sdk::Command.sendMessage(agentic-sdk::initial(id, agentic-sdk::PromptKind.review, subject(7)))
}

fn subject(revision: Int) -> agentic-sdk::DeliveryTarget {
    let patch = agentic-sdk::PatchRef {id: "p7"};
    agentic-sdk::DeliveryTarget {patch: patch, revision: revision, digest: agentic-sdk::retry_target(patch, agentic-sdk::RetryRule.first503).content}
}
