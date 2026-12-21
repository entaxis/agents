systems 2

package fleet;

/// For periodic deployments, Spec owns the clock. First delivery aligns with the interval.
/// A host can also supply resolved instants through the same Lifetimes port.
system Periodic {
    params { period: Duration = 60; }
    part fleet: Fleet { period: params.period, periodic: true };
    event Gap { owner: Owner; window: MissedWindow; }
    event Tick { owner: Owner; instant: Time; }
    deliver { Gap: [fleet.missed]; Tick: [fleet.due]; }

    #[every(params.period)]
    operation wake() {
        emit Gap {owner: parts.fleet.owner, window: MissedWindow {first: parts.fleet.next, resume: now}}
            when parts.fleet.online && parts.fleet.next != null && parts.fleet.next < now;
        emit Tick {owner: parts.fleet.owner, instant: now}
            when parts.fleet.online && parts.fleet.next != null && parts.fleet.next <= now;
        update {};
    }
}
