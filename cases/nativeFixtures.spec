systems 2

package native;

use agentic-sdk;

fn answer(id: agentic-sdk::AttemptId, text: agentic-sdk::ModelAnswer) -> agentic-sdk::ModelCompletion {
    agentic-sdk::ModelCompletion {id: id, complete: true, projection: agentic-sdk::Projection.accepted, calls: [], answer: text}
}

fn attempt(turn: agentic-sdk::Turn, number: agentic-sdk::CheckAttempt) -> agentic-sdk::AttemptId {
    agentic-sdk::AttemptId {run: "r", turn: turn, number: number}
}

fn charge(id: agentic-sdk::AttemptId, route: agentic-sdk::RouteTier, units: agentic-sdk::CostUnits) -> agentic-sdk::Charge {
    agentic-sdk::Charge {id: id, route: route, input: 700, output: 100, units: units}
}

fn issueGrant(revision: agentic-sdk::PolicyRevision) -> agentic-sdk::AccessGrant {
    agentic-sdk::AccessGrant {actor: testActor(), revision: revision, resource: agentic-sdk::Read.issue(42), destination: agentic-sdk::LookupDestination.issues, expires: 49}
}

fn observed(id: agentic-sdk::AttemptId, call: agentic-sdk::FunctionId, grant: agentic-sdk::AccessGrant, projection: agentic-sdk::Projection, value: agentic-sdk::LookupResult) -> agentic-sdk::ToolReceipt {
    agentic-sdk::ToolReceipt {id: id, call: call, grant: grant, projection: projection, value: value}
}

fn offer(route: agentic-sdk::RouteTier, ceiling: agentic-sdk::Ceiling, restricted: Bool) -> agentic-sdk::Offer {
    agentic-sdk::Offer {
        actor: testActor(), revision: 7, alias: "assist", route: route, region: agentic-sdk::ServiceRegion.eu,
        restricted: restricted, tools: true, structured: true, pinned: true, context: 4096,
        output: 512, ceiling: ceiling, expires: 40,
    }
}

fn orderGrant() -> agentic-sdk::AccessGrant {
    agentic-sdk::AccessGrant {actor: testActor(), revision: 7, resource: agentic-sdk::Read.order(9), destination: agentic-sdk::LookupDestination.orders, expires: 49}
}

fn proposal(id: agentic-sdk::AttemptId, call: agentic-sdk::FunctionId, read: agentic-sdk::Read) -> agentic-sdk::ModelCompletion {
    agentic-sdk::ModelCompletion {
        id: id, complete: true, projection: agentic-sdk::Projection.accepted,
        calls: [agentic-sdk::FunctionCall {id: call, read: read}], answer: null,
    }
}

fn routes() -> List<agentic-sdk::Offer> {
    [offer(agentic-sdk::RouteTier.secondary, agentic-sdk::Ceiling.guaranteed(4), true), offer(agentic-sdk::RouteTier.primary, agentic-sdk::Ceiling.guaranteed(6), true)]
}

fn testActor() -> agentic-sdk::Actor {
    agentic-sdk::Actor {tenant: 8, role: agentic-sdk::ActorRole.support}
}

fn testPolicy() -> agentic-sdk::Requirements {
    agentic-sdk::Requirements {
        actor: testActor(), revision: 7, alias: "assist", region: agentic-sdk::ServiceRegion.eu,
        classification: agentic-sdk::Classification.restricted, context: 2400, maxOutput: 400,
        structured: true, routes: [agentic-sdk::RouteTier.primary, agentic-sdk::RouteTier.secondary], budget: 10, expires: 60,
    }
}

fn listRoot() -> agentic-sdk::WorkspaceAction {
    agentic-sdk::WorkspaceAction.list_files(agentic-sdk::ListFiles {path: "."})
}

fn resultOf(output: String) -> agentic-sdk::WorkspaceResult {
    agentic-sdk::WorkspaceResult {ok: true, output: output}
}

fn workspaceOffers(role: agentic-sdk::ActorRole) -> List<agentic-sdk::Offer> {
    [agentic-sdk::Offer {
        actor: agentic-sdk::Actor {tenant: 8, role: role}, revision: 7, alias: "assist", route: agentic-sdk::RouteTier.primary,
        region: agentic-sdk::ServiceRegion.eu, restricted: false, tools: true, structured: false, pinned: true,
        context: 4096, output: 512, ceiling: agentic-sdk::Ceiling.guaranteed(4), expires: 50,
    }]
}

fn workspacePolicy(role: agentic-sdk::ActorRole) -> agentic-sdk::Requirements {
    agentic-sdk::Requirements {
        actor: agentic-sdk::Actor {tenant: 8, role: role}, revision: 7, alias: "assist", region: agentic-sdk::ServiceRegion.eu,
        classification: agentic-sdk::Classification.standard, context: 2400, maxOutput: 400,
        structured: false, routes: [agentic-sdk::RouteTier.primary], budget: 10, expires: 60,
    }
}

fn workspaceReply(turn: Int, id: String, action: agentic-sdk::WorkspaceAction) -> agentic-sdk::WorkspaceCompletion {
    agentic-sdk::WorkspaceCompletion {
        id: attempt(turn, turn), complete: true, projection: agentic-sdk::Projection.accepted,
        calls: [agentic-sdk::WorkspaceCall {id: id, action: action}],
    }
}
