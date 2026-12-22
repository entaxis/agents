systems 2

package limits;

enum Worker { coder, reviewer }
enum Place { source, coderOut, reviewerOut, network }
enum Offer { exact, narrow, wide, silent }

/// What a deployment gives one worker. A field left out gives nothing.
struct Grant {
    worker: Worker;
    read: List<Place>?;
    write: List<Place>?;
    connect: List<Place>?;
}

struct Handle { id: Int; owner: Worker; place: Place; write: Bool; }

/// One effect of the run. `owner` is who held the handle.
struct Entry { call: Int; caller: Worker; owner: Worker; }

/// The limits that `Coder` and `Reviewer` declare.
fn ceiling(worker: Worker) -> Grant {
    match worker {
        Worker.coder => Grant {worker: worker, read: [Place.source, Place.coderOut], write: [Place.coderOut], connect: []},
        Worker.reviewer => Grant {
            worker: worker, read: [Place.source, Place.coderOut, Place.reviewerOut], write: [Place.reviewerOut], connect: [],
        },
    }
}

fn offered(worker: Worker, offer: Offer) -> Grant {
    let limit = ceiling(worker);
    match offer {
        Offer.exact => limit,
        Offer.narrow => Grant {worker: worker, read: [Place.source], write: [], connect: []},
        Offer.wide => Grant {worker: worker, read: limit.read, write: [Place.coderOut, Place.reviewerOut], connect: [Place.network]},
        Offer.silent => Grant {worker: worker, read: [Place.source], write: null, connect: null},
    }
}

fn within(given: List<Place>?, limit: List<Place>?) -> Bool {
    all(default(given, []), |place| contains(default(limit, []), place))
}

fn fits(grant: Grant) -> Bool {
    let limit = ceiling(grant.worker);
    within(grant.read, limit.read) && within(grant.write, limit.write) && within(grant.connect, limit.connect)
}

fn allows(grant: Grant, place: Place, write: Bool) -> Bool {
    if place == Place.network { contains(default(grant.connect, []), place) }
        else if write { contains(default(grant.write, []), place) }
        else { contains(default(grant.read, []), place) }
}

/// What a host must decide for confined workers before and after each effect.
/// It is a model. No process, file or network is behind it.
system LimitHost {
    state {
        grants: List<Grant> = [];
        handles: List<Handle> = [];
        journal: List<Entry> = [];
        effects: Int = 0;
        repeated: List<Entry> = [];
        stopped: List<Worker> = [];
    }

    operation admit(worker: Worker, offer: Offer) {
        let grant: Grant = offered(worker, offer);
        require !contains(state.stopped, worker) else stopped;
        require all(state.grants, |known| known.worker != worker) else already-admitted;
        require fits(grant) else wider-grant;
        update { grants: append(state.grants, grant) };
    }

    operation open(caller: Worker, place: Place, write: Bool) {
        let grant: Grant? = first(filter(state.grants, |known| known.worker == caller));
        require !contains(state.stopped, caller) else stopped;
        require grant != null else not-admitted;
        require allows(grant, place, write) else outside;
        require all(state.handles, |handle| handle.owner != caller) else already-open;
        update {
            handles: append(state.handles, Handle {id: if caller == Worker.coder { 1 } else { 2 }, owner: caller, place: place, write: write}),
        };
    }

    operation use(caller: Worker, handle: Int) {
        let found: Handle? = first(filter(state.handles, |known| known.id == handle));
        require found != null else unknown-handle;
        require found.owner == caller else foreign-handle;
        require all(state.journal, |entry| entry.call != handle) else already-called;
        update {
            journal: append(state.journal, Entry {call: handle, caller: caller, owner: found.owner}),
            effects: state.effects + 1,
        };
    }

    /// After a restart the journal answers. Nothing is sent again.
    operation replay(caller: Worker, call: Int) {
        let known: Entry? = first(filter(state.journal, |entry| entry.call == call));
        require known != null else unknown-call;
        require known.owner == caller else foreign-caller;
        require all(state.repeated, |entry| entry.call != call) else already-replayed;
        update { repeated: append(state.repeated, Entry {call: call, caller: caller, owner: known.owner}) };
    }

    /// Ends a worker with everything it started. Its handles go with it.
    operation stop(worker: Worker) {
        require !contains(state.stopped, worker) else stopped;
        update {
            stopped: append(state.stopped, worker),
            handles: filter(state.handles, |handle| handle.owner != worker),
        };
    }

    explore {
        actions: ["admit", "open", "use", "replay", "stop"];
        inputs: {
            admit: {worker: ["coder", "reviewer"], offer: ["exact", "narrow", "wide", "silent"]},
            open: {caller: ["coder", "reviewer"], place: ["source", "coderOut", "reviewerOut", "network"], write: [false, true]},
            use: {caller: ["coder", "reviewer"], handle: [1, 2]},
            replay: {caller: ["coder", "reviewer"], call: [1, 2]},
            stop: {worker: ["coder", "reviewer"]},
        };
    }

    property no-grant-is-wider-than-declared {
        formula: "AG {all(state.grants, |g| fits(g))}";
    }

    property nobody-writes-into-the-output-of-another {
        formula: "AG {all(state.handles, |h| !h.write || h.place == (if h.owner == Worker.coder { Place.coderOut } else { Place.reviewerOut }))}";
    }

    property a-field-left-out-gives-nothing {
        formula: "AG {all(state.handles, |h| !h.write || all(state.grants, |g| g.worker != h.owner || g.write != null))}";
    }

    property nobody-reaches-the-network {
        formula: "AG {all(state.handles, |h| h.place != Place.network)}";
    }

    property only-the-owner-uses-a-handle {
        formula: "AG {all(state.journal, |e| e.caller == e.owner)}";
    }

    property only-the-owner-gets-a-replayed-answer {
        formula: "AG {all(state.repeated, |e| e.caller == e.owner)}";
    }

    property a-replay-sends-nothing {
        formula: "AG {state.effects == len(state.journal)}";
    }

    property a-stopped-worker-holds-nothing {
        formula: "AG {all(state.stopped, |w| all(state.handles, |h| h.owner != w))}";
    }

    property a-stopped-worker-sends-nothing {
        formula: "AG ({contains(state.stopped, Worker.coder) && len(state.journal) == 0} -> AG {all(state.journal, |e| e.owner != Worker.coder)})";
    }

    property both-workers-can-finish {
        formula: "EF {len(state.repeated) == 2 && len(state.handles) == 2 && all(state.handles, |h| h.write)}";
    }

    property a-stop-ends-only-its-own-worker {
        formula: "AG ({state.stopped == [Worker.coder] && any(state.grants, |g| g.worker == Worker.reviewer) && state.handles == []} -> EF {any(state.handles, |h| h.owner == Worker.reviewer)})";
    }

    scenario two-workers {
        step admit(Worker.coder, Offer.wide) refused(wider-grant);
        step open(Worker.coder, Place.source, false) refused(not-admitted);
        step admit(Worker.coder, Offer.exact);
        step admit(Worker.reviewer, Offer.silent);
        step open(Worker.coder, Place.reviewerOut, true) refused(outside);
        step open(Worker.reviewer, Place.reviewerOut, true) refused(outside);
        step open(Worker.reviewer, Place.network, false) refused(outside);
        step open(Worker.coder, Place.coderOut, true);
        step use(Worker.reviewer, 1) refused(foreign-handle);
        step use(Worker.coder, 1);
        step replay(Worker.reviewer, 1) refused(foreign-caller);
        step replay(Worker.coder, 1);
        step stop(Worker.coder);
        step use(Worker.coder, 1) refused(unknown-handle);
        expect { state.effects == 1; state.handles == []; }
    }
}
