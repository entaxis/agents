systems 2

package preview;

use agentic-sdk;

enum RouteId { primary, alternate }
enum RouteFeature { tools, structuredOutput, privateInput }
enum Settlement { rejectedBeforeSend, charged(UsageUnits), unresolved }
type Tokens = Int;
type UsageUnits = Int;

struct Requirements {
    alias: agentic-sdk::ModelName;
    tokens: Tokens;
    features: List<RouteFeature>;
}

struct Offer {
    route: RouteId;
    alias: agentic-sdk::ModelName;
    capacity: Tokens;
    features: List<RouteFeature>;
    ceiling: UsageUnits;
}

struct Reservation {
    attempt: Int;
    offer: Offer;
}

/// Runtime side of one model turn. Only the trusted gateway supplies offers and settlements.
/// Usage units below are invented. The provider and the private binding stay outside this contract.
system ModelTurn {
    params {
        needs: Requirements = Requirements {
            alias: "code", tokens: 2000, features: [RouteFeature.tools, RouteFeature.privateInput],
        };
        allowed: List<RouteId> = [RouteId.primary, RouteId.alternate];
        budget: UsageUnits = 10;
    }

    state {
        attempted: List<RouteId> = [];
        active: Reservation? = null;
        spent: UsageUnits = 0;
        uncertain: Bool = false;
        completed: Bool = false;
    }

    let reserved = if state.active == null { 0 } else { state.active.offer.ceiling };
    invariant !state.uncertain || state.active != null;
    invariant state.active == null || !state.completed;
    invariant state.spent >= 0 && state.spent + reserved <= params.budget;
    invariant len(set(state.attempted)) == len(state.attempted);

    operation admit(offer: Offer) {
        require !state.completed else settled;
        require state.active == null else outstanding;
        require trim(params.needs.alias) != "", trim(params.needs.alias) == params.needs.alias else invalid-alias;
        require contains(params.allowed, offer.route), offer.alias == params.needs.alias else wrong-route;
        require !contains(state.attempted, offer.route) else already-tried;
        require params.needs.tokens > 0, offer.capacity >= params.needs.tokens else insufficient-context;
        require all(params.needs.features, |f| contains(offer.features, f)) else missing-feature;
        require offer.ceiling >= 0, offer.ceiling <= params.budget - state.spent else over-budget;
        update {
            active: Reservation {attempt: len(state.attempted) + 1, offer: offer},
            attempted: append(state.attempted, offer.route),
        };
    }

    operation settle(attempt: Int, result: Settlement) {
        require state.active != null, state.active.attempt == attempt else wrong-attempt;
        let units = match result { Settlement.charged(cost) => cost, _ => 0 };
        let final = match result { Settlement.charged(cost) => true, _ => false };
        require units >= 0, units <= reserved else invalid-charge;
        require !state.uncertain || final else reconcile;
        update {
            active: if result == Settlement.unresolved { state.active } else { null },
            uncertain: result == Settlement.unresolved,
            completed: final,
            spent: state.spent + units,
        };
    }

    query usage() -> String {
        "Model  /  " + params.needs.alias + "  /  attempts " + str(len(state.attempted)) + "\n"
            + "  Reserved  " + str(reserved) + "    Charged  " + str(state.spent)
            + (if state.uncertain { "    reconcile" } else if state.completed { "    settled" } else { "" }) + "\n"
    }

    scenario fallback {
        step admit(Offer {route: RouteId.primary, alias: "code", capacity: 4000, features: params.needs.features, ceiling: 8});
        step usage();
        step settle(1, Settlement.rejectedBeforeSend);
        step admit(Offer {route: RouteId.alternate, alias: "code", capacity: 4000, features: [RouteFeature.tools], ceiling: 2}) refused(missing-feature);
        step admit(Offer {route: RouteId.alternate, alias: "code", capacity: 4000, features: params.needs.features, ceiling: 11}) refused(over-budget);
        step admit(Offer {route: RouteId.alternate, alias: "code", capacity: 4000, features: params.needs.features, ceiling: 9});
        step settle(1, Settlement.charged(3)) refused(wrong-attempt);
        step settle(2, Settlement.unresolved);
        step usage();
        step admit(Offer {route: RouteId.primary, alias: "code", capacity: 4000, features: params.needs.features, ceiling: 1}) refused(outstanding);
        step settle(2, Settlement.rejectedBeforeSend) refused(reconcile);
        step settle(2, Settlement.charged(5));
        step settle(2, Settlement.charged(5)) refused(wrong-attempt);
        step usage();
        expect { reserved == 0; state.spent == 5; state.completed; !state.uncertain; }
    }

    scenario invalid-alias {
        given { params: {needs: {alias: " ", tokens: 2000, features: []}} }
        step admit(Offer {route: RouteId.primary, alias: " ", capacity: 4000, features: [], ceiling: 1}) refused(invalid-alias);
        expect { reserved == 0; len(state.attempted) == 0; }
    }

    scenario pinned {
        given { params: {allowed: [RouteId.primary]} }
        step admit(Offer {route: RouteId.alternate, alias: "code", capacity: 4000, features: params.needs.features, ceiling: 2}) refused(wrong-route);
        step admit(Offer {route: RouteId.primary, alias: "code", capacity: 1000, features: params.needs.features, ceiling: 2}) refused(insufficient-context);
        step admit(Offer {route: RouteId.primary, alias: "code", capacity: 4000, features: params.needs.features, ceiling: 2});
        step settle(1, Settlement.charged(3)) refused(invalid-charge);
        expect { state.spent == 0; reserved == 2; !state.completed; }
    }
}
