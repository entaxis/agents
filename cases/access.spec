systems 2

use native;
use agents;

/// A private caller supplies invented paths. The endpoint and status values here are recordings.
system AccessCase {
    part guard: native::GuardedLoop {
        needs: native::testPolicy(), instructions: "Check the issue, then answer.",
        destination: native::endpoint(native::primary(11)), read: native::issueGrant(7),
    };
    query clean(text: String, modelPath: Secret, toolPath: Secret) -> Bool {
        native::cleanReply(native::answer(native::attempt(2, 2), text), modelPath, toolPath)
    }

    query denials() -> Int {
        parts.guard.denials
    }
}
