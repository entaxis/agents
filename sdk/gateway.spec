systems 2

package native;

use agents;

type Tenant = Int;
type Revision = Int;
type Instant = Int;
type Units = Int;
type Tokens = Int;
type FunctionId = String;
enum Role { support, coder, reviewer }
enum Region { eu, us, unrestricted }
enum Classification { standard, restricted }
enum Route { primary, secondary }
enum Ceiling { guaranteed(Units), estimate(Units), unknown }
enum Projection { accepted, unsafe, missing }
enum ModelStage { idle, reserved, sent, uncertain, settled }
enum ToolStage { prepared, sent, uncertain }

struct Actor {
    tenant: Tenant;
    role: Role;
}

struct Requirements {
    actor: Actor;
    revision: Revision;
    alias: agents::ModelName;
    region: Region;
    classification: Classification;
    context: Tokens;
    maxOutput: Tokens;
    structured: Bool;
    routes: List<Route>;
    budget: Units;
    expires: Instant;
}

fn disabled() -> Requirements {
    Requirements {
        actor: Actor {tenant: 0, role: Role.support}, revision: 0, alias: "offline",
        region: Region.eu, classification: Classification.restricted,
        context: 0, maxOutput: 0, structured: false, routes: [], budget: 0, expires: 0,
    }
}

/// A gateway admission for this scope. Route identifiers are local to the alias and policy revision.
struct Offer {
    actor: Actor;
    revision: Revision;
    alias: agents::ModelName;
    route: Route;
    region: Region;
    restricted: Bool;
    tools: Bool;
    structured: Bool;
    pinned: Bool;
    context: Tokens;
    output: Tokens;
    ceiling: Ceiling;
    expires: Instant;
}

struct AttemptId {
    run: agents::RunId;
    turn: agents::Turn;
    number: agents::Attempt;
}

struct Reservation {
    id: AttemptId;
    route: Route;
    ceiling: Units;
    expires: Instant;
}

struct Charge {
    id: AttemptId;
    route: Route;
    input: Tokens;
    output: Tokens;
    units: Units;
}

struct Accounting {
    spent: Units;
    reserved: Units;
    attempts: Int;
    uncertain: Bool;
    charges: List<Charge>;
}

fn bound(ceiling: Ceiling) -> Units {
    match ceiling {
        Ceiling.guaranteed(units) => units,
        _ => -1,
    }
}

fn configured(needs: Requirements, now: Instant) -> Bool {
    needs.actor.tenant > 0 && needs.revision > 0
        && matches_regex(needs.alias, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
        && needs.maxOutput > 0 && needs.context > needs.maxOutput
        && needs.budget >= 0 && now >= 0 && now < needs.expires
        && len(needs.routes) > 0 && len(set(needs.routes)) == len(needs.routes)
}

fn eligible(needs: Requirements, offer: Offer, tools: Bool, remaining: Units, now: Instant) -> Bool {
    offer.actor == needs.actor && offer.revision == needs.revision
        && offer.alias == needs.alias && offer.region == needs.region
        && (needs.classification != Classification.restricted || offer.restricted)
        && (!tools || offer.tools) && (!needs.structured || offer.structured)
        && offer.pinned && offer.context >= needs.context && offer.output >= needs.maxOutput
        && bound(offer.ceiling) >= 0 && bound(offer.ceiling) <= remaining
        && contains(needs.routes, offer.route) && now < offer.expires && now < needs.expires
}

/// Only a gateway can assert an enforceable ceiling. The policy's order breaks ties.
fn selectRoute(needs: Requirements, offers: List<Offer>, tried: List<Route>, tools: Bool, remaining: Units, now: Instant) -> Offer? {
    let ok = filter(offers, |o| !contains(tried, o.route) && eligible(needs, o, tools, remaining, now));
    let eligibleRoutes = map(ok, |o| o.route);
    let preferred = filter(needs.routes, |r| contains(eligibleRoutes, r));
    if len(preferred) == 0 { null } else { filter(ok, |o| o.route == preferred[0])[0] }
}
