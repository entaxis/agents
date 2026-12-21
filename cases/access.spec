systems 2

use native;
use agents;

struct EvidenceOfRelease {
    denials: Int;
    released: Bool;
}

/// A private caller supplies invented paths. The endpoint and status values here are recordings.
system AccessCase {
    params { orders: Bool = false; }
    part guard: native::GuardedLoop {
        needs: native::testPolicy(), instructions: if params.orders { "Check the order, then answer." } else { "Check the issue, then answer." },
        destination: native::endpoint(native::primary(11)), read: if params.orders { native::orderGrant() } else { native::issueGrant(7) },
    };
    query clean(text: String, modelPath: Secret, toolPath: Secret) -> Bool {
        native::cleanReply(native::answer(native::attempt(2, 2), text), modelPath, toolPath)
    }

    query outcomeOfRun() -> EvidenceOfRelease {
        EvidenceOfRelease {denials: parts.guard.denials, released: parts.guard.let.released}
    }
}
