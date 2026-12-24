systems 2

/// Interim case. It gives the generated sessions the steps of
/// workspace-repair and workspace-no-repair. The steps are in repairs.json.
system RepairCase {
    params {
        workspace: agentic-sdk::WorkspaceAccess = agentic-sdk::WorkspaceAccess.read;
        repairs: Int = 0;
    }

    part host: agentic-sdk::NativeSession {
        needs: native::workspacePolicy(agentic-sdk::ActorRole.coder), workspace: params.workspace, max_turns: 2, repairs: params.repairs,
    };

    event Offers { run: agentic-sdk::RunId; forTurn: agentic-sdk::Turn; offers: List<agentic-sdk::Offer>; at: agentic-sdk::TimePoint; }
    event Send { id: agentic-sdk::AttemptId; revision: agentic-sdk::PolicyRevision; at: agentic-sdk::TimePoint; }
    event Billed { charge: agentic-sdk::Charge; }
    event Change { reply: agentic-sdk::WorkspaceCompletion; revision: agentic-sdk::PolicyRevision; at: agentic-sdk::TimePoint; }
    event Discard { id: agentic-sdk::AttemptId; revision: agentic-sdk::PolicyRevision; at: agentic-sdk::TimePoint; }
    event Reply { reply: agentic-sdk::ModelCompletion; revision: agentic-sdk::PolicyRevision; at: agentic-sdk::TimePoint; }

    deliver {
        Offers: [host.reserve];
        Send: [host.sendModel];
        Billed: [host.settle];
        Change: [host.receiveWorkspace];
        Discard: [host.discard];
        Reply: [host.receive];
    }

    operation offer(at: agentic-sdk::TimePoint) {
        emit Offers {run: "r", forTurn: 1, offers: native::workspaceOffers(agentic-sdk::ActorRole.coder), at: at};
        update {};
    }

    operation send(number: agentic-sdk::CheckAttempt, at: agentic-sdk::TimePoint) {
        emit Send {id: native::attempt(1, number), revision: 7, at: at};
        update {};
    }

    operation billed(number: agentic-sdk::CheckAttempt, units: agentic-sdk::CostUnits) {
        emit Billed {charge: native::charge(native::attempt(1, number), agentic-sdk::RouteTier.primary, units)};
        update {};
    }

    /// An edit that changes nothing is an invalid call.
    operation change(at: agentic-sdk::TimePoint) {
        emit Change {
            reply: native::workspaceReply(1, "c1", agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "file", before: "a", after: "a"})),
            revision: 7, at: at,
        };
        update {};
    }

    operation read(at: agentic-sdk::TimePoint) {
        emit Change {reply: native::workspaceReply(1, "c1", native::listRoot()), revision: 7, at: at};
        update {};
    }

    operation discard(number: agentic-sdk::CheckAttempt, revision: agentic-sdk::PolicyRevision, at: agentic-sdk::TimePoint) {
        emit Discard {id: native::attempt(1, number), revision: revision, at: at};
        update {};
    }

    operation answer(number: agentic-sdk::CheckAttempt, at: agentic-sdk::TimePoint) {
        emit Reply {reply: native::answer(native::attempt(1, number), "Nothing to shorten."), revision: 7, at: at};
        update {};
    }

    query request() -> agentic-sdk::ModelRequest? {
        parts.host.let.modelRequest
    }
}

instance repaired {
    system: RepairCase;
    params: {workspace: agentic-sdk::WorkspaceAccess.write, repairs: 1};
}

instance unrepaired {
    system: RepairCase;
}
