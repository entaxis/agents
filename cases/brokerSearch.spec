systems 2

package native;

use agentic-sdk;

enum SmallReceipt { right, otherCall, otherGrant, unsafe, otherType }

/// The first generation of a read binding expires at 2, the second at 4. The grant itself expires at 3.
fn smallBinding(number: agentic-sdk::CheckAttempt, generation: Int) -> agentic-sdk::EndpointBinding {
    agentic-sdk::EndpointBinding {
        id: smallAttempt(number, number), generation: generation, usable: true,
        expires: if generation == 1 { 2 } else { 4 }, purpose: agentic-sdk::BindingPurpose.read(smallGrant(7)),
    }
}

/// Counts what reaches the tool and what comes back to the controller. It refuses nothing.
system SmallTool {
    port issues: offers agentic-sdk::issue-lookup-channel;
    port orders: offers agentic-sdk::order-lookup-channel;
    port results: offers agentic-sdk::read-results-channel;

    state {
        read: List<agentic-sdk::IssueNumber> = [];
        orderReads: Int = 0;
        returned: Int = 0;
        unsafe: Bool = false;
        messages: List<agentic-sdk::ToolMessage> = [];
    }

    operation issue_status(issue: agentic-sdk::IssueNumber) {
        update { read: append(state.read, issue) };
    }

    operation lookup(order: agentic-sdk::OrderNumber) {
        update { orderReads: state.orderReads + 1 };
    }

    operation observe(receipt: agentic-sdk::ToolReceipt, at: agentic-sdk::TimePoint) {
        update {
            returned: state.returned + 1,
            unsafe: state.unsafe || receipt.projection != agentic-sdk::Projection.accepted || !agentic-sdk::matches_lookup_result(smallGrant(7), receipt.value)
                || receipt.call == "c9" || receipt.grant != smallGrant(7),
        };
    }

    operation missingRead(id: agentic-sdk::AttemptId, call: agentic-sdk::FunctionId) {
        update {};
    }
}

/// Two reads of one run. The host may repeat, lose, delay or falsify every step.
system BrokerSearch {
    part broker: agentic-sdk::ReadBroker { policy: smallPolicy([agentic-sdk::RouteTier.primary], 4) };
    part tool: SmallTool {};

    link issueReads: broker.issues -> tool.issues {
        deliver broker.IssueLookup => tool.issue_status;
    };

    link orderReads: broker.orders -> tool.orders {
        deliver broker.OrderLookup => tool.lookup;
    };

    link results: broker.client -> tool.results {
        deliver broker.Observed => tool.observe;
        deliver broker.Missing => tool.missingRead;
    };

    state {
        ended: Bool = false;
    }

    let binding: agentic-sdk::EndpointBinding? = parts.broker.binding;
    let pending: agentic-sdk::ToolIntent? = parts.broker.pending;
    let stopped: Bool = parts.broker.stopped;
    let now: agentic-sdk::TimePoint = parts.broker.clock;
    let reads: Int = len(parts.tool.read);
    let returned: Int = parts.tool.returned;

    event Bound { binding: agentic-sdk::EndpointBinding; at: agentic-sdk::TimePoint; }
    event Called { id: agentic-sdk::AttemptId; call: agentic-sdk::FunctionCall; grant: agentic-sdk::AccessGrant; at: agentic-sdk::TimePoint; }
    event Lost { id: agentic-sdk::AttemptId; call: agentic-sdk::FunctionId; }
    event Returned { binding: agentic-sdk::EndpointBinding; at: agentic-sdk::TimePoint; receipt: agentic-sdk::ToolReceipt; }
    event Revoked {}
    event Stopped { run: agentic-sdk::RunId; }

    deliver {
        Bound: [broker.prepare];
        Called: [broker.invoke];
        Lost: [broker.missing];
        Returned: [broker.complete];
        Revoked: [broker.revoke];
        Stopped: [broker.stop];
    }

    operation prepare(number: agentic-sdk::CheckAttempt, generation: Int, at: agentic-sdk::TimePoint) {
        emit Bound {binding: smallBinding(number, generation), at: at};
        update {};
    }

    operation invoke(number: agentic-sdk::CheckAttempt, call: agentic-sdk::FunctionId, issue: agentic-sdk::IssueNumber, at: agentic-sdk::TimePoint) {
        emit Called {
            id: smallAttempt(number, number), call: agentic-sdk::FunctionCall {id: call, read: agentic-sdk::Read.issue(issue)}, grant: smallGrant(7), at: at,
        };
        update {};
    }

    operation lose(number: agentic-sdk::CheckAttempt) {
        emit Lost {id: smallAttempt(number, number), call: if pending == null { "c1" } else { pending.call.id }};
        update {};
    }

    operation complete(generation: Int, receipt: SmallReceipt, at: agentic-sdk::TimePoint) {
        let number = if pending == null { 1 } else { pending.id.number };
        let call = if pending == null { "c1" } else { pending.call.id };
        emit Returned {
            binding: smallBinding(number, generation), at: at,
            receipt: agentic-sdk::ToolReceipt {
                id: smallAttempt(number, number), call: if receipt == SmallReceipt.otherCall { "c9" } else { call },
                grant: smallGrant(if receipt == SmallReceipt.otherGrant { 8 } else { 7 }),
                projection: if receipt == SmallReceipt.unsafe { agentic-sdk::Projection.unsafe } else { agentic-sdk::Projection.accepted },
                value: if receipt == SmallReceipt.otherType { agentic-sdk::LookupResult.order(agentic-sdk::OrderStatus.shipped) } else { agentic-sdk::LookupResult.issue(agentic-sdk::IssueStatus.open) },
            },
        };
        update {};
    }

    operation revoke() {
        emit Revoked {};
        update { ended: true };
    }

    operation stop(run: agentic-sdk::RunId) {
        emit Stopped {run: run};
        update { ended: state.ended || run == "r" };
    }

    explore {
        actions: ["prepare", "invoke", "lose", "complete", "revoke", "stop"];
        inputs: {
            prepare: {number: [1, 2], generation: [1, 2], at: [1, 2, 3]},
            invoke: {number: [1, 2], call: ["c1", "c2"], issue: [42, 43], at: [1, 2, 3]},
            lose: {number: [1, 2]},
            complete: {generation: [1, 2], receipt: ["right", "otherCall", "otherGrant", "unsafe", "otherType"], at: [1, 2, 3]},
            stop: {run: ["r", "other"]},
        };
    }

    property broker-stays-valid {
        formula: "AG invariants";
    }

    property two-reads-can-return {
        formula: "EF {let.returned == 2}";
    }

    property a-read-can-be-lost {
        formula: "EF {let.pending != null && let.pending.stage == \"uncertain\"}";
    }

    property only-the-granted-issue-is-read {
        formula: "AG {all(parts.tool.read, |issue| issue == 42) && parts.tool.orderReads == 0}";
    }

    property a-call-id-is-read-once {
        formula: "AG {len(set(parts.broker.calls)) == let.reads}";
    }

    property a-read-returns-once {
        formula: "AG {let.returned <= let.reads}";
    }

    property no-read-without-a-valid-binding-and-grant {
        formula: "AG ({let.pending != null} -> {let.now < 3 && let.now < let.binding.expires})";
    }

    property no-read-after-the-end {
        formula: "AG ({state.ended && let.reads == 0} -> AG {let.reads == 0}) && AG ({state.ended && let.reads == 1} -> AG {let.reads == 1})";
    }

    property no-result-after-the-end {
        formula: "AG ({state.ended && let.returned == 0} -> AG {let.returned == 0}) && AG ({state.ended && let.returned == 1} -> AG {let.returned == 1})";
    }

    property no-result-after-expiry {
        formula: "AG ({let.returned == 0} -> AX {let.returned == 0 || let.now < 3}) && AG ({let.returned == 0 && let.binding != null && let.binding.generation == 1} -> AX {let.returned == 0 || let.now < 2})";
    }

    property only-a-safe-result-returns {
        formula: "AG {!parts.tool.unsafe}";
    }

    property a-lost-read-can-still-return {
        formula: "AG ({let.pending != null && let.pending.stage == \"uncertain\" && let.now == 1 && !let.stopped && let.returned == 0} -> EF {let.returned == 1})";
    }

    property a-stopped-broker-takes-no-binding {
        formula: "AG ({let.stopped && let.binding == null} -> AG {let.binding == null})";
    }

    property time-never-runs-back {
        formula: "AG ({let.now == 2} -> AG {let.now >= 2})";
    }

    property an-open-read-can-be-ended {
        formula: "AG ({let.pending != null && !let.stopped} -> EX {let.stopped})";
    }

    property another-run-cannot-stop-a-bound-read {
        formula: "AG ({let.binding != null && !let.stopped} -> AX {!let.stopped || state.ended})";
    }
}
