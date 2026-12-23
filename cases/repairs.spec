systems 2

use agents;
use native;

/// Interim case. It gives the generated sessions the steps of
/// workspace-repair and workspace-no-repair. The steps are in repairs.json.
system RepairCase {
    params {
        workspace: native::WorkspaceAccess = native::WorkspaceAccess.read;
        repairs: Int = 0;
    }

    part host: native::NativeSession {
        needs: native::workspacePolicy(native::Role.coder), workspace: params.workspace, maxTurns: 2, repairs: params.repairs,
    };

    event Offers { run: agents::RunId; forTurn: agents::Turn; offers: List<native::Offer>; at: native::Instant; }
    event Send { id: native::AttemptId; revision: native::Revision; at: native::Instant; }
    event Billed { charge: native::Charge; }
    event Change { reply: native::WorkspaceCompletion; revision: native::Revision; at: native::Instant; }
    event Discard { id: native::AttemptId; revision: native::Revision; at: native::Instant; }
    event Reply { reply: native::Completion; revision: native::Revision; at: native::Instant; }

    deliver {
        Offers: [host.reserve];
        Send: [host.sendModel];
        Billed: [host.settle];
        Change: [host.receiveWorkspace];
        Discard: [host.discard];
        Reply: [host.receive];
    }

    operation offer(at: native::Instant) {
        emit Offers {run: "r", forTurn: 1, offers: native::workspaceOffers(native::Role.coder), at: at};
        update {};
    }

    operation send(number: agents::Attempt, at: native::Instant) {
        emit Send {id: native::attempt(1, number), revision: 7, at: at};
        update {};
    }

    operation billed(number: agents::Attempt, units: native::Units) {
        emit Billed {charge: native::charge(native::attempt(1, number), native::Route.primary, units)};
        update {};
    }

    /// An edit that changes nothing is an invalid call.
    operation change(at: native::Instant) {
        emit Change {
            reply: native::workspaceReply(1, "c1", agents::WorkspaceAction.edit_file(agents::EditFile {path: "file", before: "a", after: "a"})),
            revision: 7, at: at,
        };
        update {};
    }

    operation read(at: native::Instant) {
        emit Change {reply: native::workspaceReply(1, "c1", native::listRoot()), revision: 7, at: at};
        update {};
    }

    operation discard(number: agents::Attempt, revision: native::Revision, at: native::Instant) {
        emit Discard {id: native::attempt(1, number), revision: revision, at: at};
        update {};
    }

    operation answer(number: agents::Attempt, at: native::Instant) {
        emit Reply {reply: native::answer(native::attempt(1, number), "Nothing to shorten."), revision: 7, at: at};
        update {};
    }

    query request() -> agents::ModelRequest? {
        parts.host.let.modelRequest
    }
}

instance repaired {
    system: RepairCase;
    params: {workspace: native::WorkspaceAccess.write, repairs: 1};
}

instance unrepaired {
    system: RepairCase;
}
