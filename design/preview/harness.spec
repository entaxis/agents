systems 2

package preview;

use agentic-sdk;

enum Feature { scopedTools, gateway, interrupt, reconnect, typedOutput }
enum Signal { progress, completed, failed, cancelled }

struct Adapter {
    name: String;
    revision: String;
    features: List<Feature>;
}

struct Report {
    run: agentic-sdk::RunId;
    handle: String;
    sequence: Int;
    signal: Signal;
}

#[operations([record])]
#[signatures({
    record: {input: {report: Report}, refuses: [closed, wrong-run, wrong-handle, out-of-order]},
})]
contract HarnessEvents {
    guarantee state.cursor >= 0;
    guarantee state.outcome == null || state.cursor > 0;
    guarantee state.outcome != Signal.progress;
}

/// The runtime side of a harness adapter. Only normalized observations cross this boundary.
system HarnessInbox {
    params {
        needs: List<Feature> = [Feature.scopedTools, Feature.gateway, Feature.interrupt];
    }

    state {
        run: agentic-sdk::RunId? = null;
        adapter: Adapter? = null;
        handle: String? = null;
        cursor: Int = 0;
        stopping: Bool = false;
        outcome: Signal? = null;
    }

    port inbound: offers HarnessEvents;
    let open = state.handle != null && state.outcome == null;

    invariant (state.adapter == null) == (state.run == null);
    invariant state.handle == null || state.adapter != null;
    invariant !state.stopping || open;

    operation select(run: agentic-sdk::RunId, adapter: Adapter) {
        require state.run == null else already-selected;
        require trim(run) != "", trim(adapter.name) != "", trim(adapter.revision) != "" else invalid-binding;
        require all(params.needs, |f| contains(adapter.features, f)) else missing-feature;
        update { run: run, adapter: adapter };
    }

    operation attached(run: agentic-sdk::RunId, handle: String) {
        require state.run != null, run == state.run else wrong-run;
        require state.handle == null else already-attached;
        require trim(handle) != "" else invalid-handle;
        update { handle: handle };
    }

    operation interrupt(run: agentic-sdk::RunId) {
        require open else closed;
        require run == state.run else wrong-run;
        require contains(state.adapter.features, Feature.interrupt) else missing-feature;
        require !state.stopping else already-stopping;
        update { stopping: true };
    }

    operation record(report: Report) {
        require open else closed;
        require report.run == state.run else wrong-run;
        require report.handle == state.handle else wrong-handle;
        require report.sequence == state.cursor + 1 else out-of-order;
        update {
            cursor: report.sequence,
            stopping: state.stopping && report.signal == Signal.progress,
            outcome: if report.signal == Signal.progress { null } else { report.signal },
        };
    }

    // Synthetic capability reports. A real binding must verify its claims before selection.
    scenario constrained {
        step select("r", Adapter {name: "opaque", revision: "a", features: [Feature.interrupt]}) refused(missing-feature);
        step attached("r", "h") refused(wrong-run);
        step select("r", Adapter {name: "bounded", revision: "b", features: [
            Feature.scopedTools, Feature.gateway, Feature.interrupt,
        ]});
        step attached("r", "h");
        step record(Report {run: "s", handle: "h", sequence: 1, signal: Signal.completed}) refused(wrong-run);
        step record(Report {run: "r", handle: "other", sequence: 1, signal: Signal.progress}) refused(wrong-handle);
        step record(Report {run: "r", handle: "h", sequence: 2, signal: Signal.failed}) refused(out-of-order);
        step record(Report {run: "r", handle: "h", sequence: 1, signal: Signal.progress});
        step record(Report {run: "r", handle: "h", sequence: 1, signal: Signal.progress}) refused(out-of-order);
        step interrupt("r");
        step expect { open; state.stopping; state.outcome == null; };
        step record(Report {run: "r", handle: "h", sequence: 2, signal: Signal.cancelled});
        step record(Report {run: "r", handle: "h", sequence: 3, signal: Signal.completed}) refused(closed);
        expect { !open; !state.stopping; state.cursor == 2; state.outcome == Signal.cancelled; }
    }

    scenario finish-races-stop {
        given { params: {needs: [Feature.interrupt]} }
        step select("r", Adapter {name: "other", revision: "c", features: [Feature.interrupt]});
        step attached("r", "h");
        step interrupt("r");
        step record(Report {run: "r", handle: "h", sequence: 1, signal: Signal.completed});
        expect { !open; state.outcome == Signal.completed; }
    }
}
