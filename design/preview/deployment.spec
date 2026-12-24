systems 2

package preview;

use agentic-sdk;

enum Capability { confinement, privateBindings, durableState, timer }
enum Role { support, triage }

struct Activation {
    revision: Int;
    role: Role;
    due: Time;
}

/// An installed team has a resident support agent and periodic triage work.
/// This models SDK lifecycle after placement. Spec owns the deployment resource and timer.
system TeamHost {
    params { interval: Duration = 60; }

    let needs = [Capability.confinement, Capability.privateBindings, Capability.durableState, Capability.timer];

    #[end(finish), max(1)]
    part support: agentic-sdk::ConversationSession[run] { model: "support", tools: [agentic-sdk::Tool.issueStatus], max_turns: 2 };

    state {
        online: Bool = false;
        #[persistent(true)]
        finished: List<agentic-sdk::RunId> = [];
        #[persistent(true)]
        revision: Int = 0;
        #[persistent(true)]
        epoch: Int = 0;
        #[persistent(true)]
        paused: Bool = false;
        #[persistent(true)]
        job: Activation? = null;
        #[persistent(true)]
        starts: Int = 0;
        #[persistent(true)]
        skips: Int = 0;
    }

    let accepting = state.online && !state.paused;
    let runs: List<agentic-sdk::RunId> = keys(parts.support.parts);
    let busy = len(runs) == 1;
    invariant len(runs) <= 1;
    invariant all(runs, |id| !contains(state.finished, id));

    invariant !state.online || state.revision > 0 && state.epoch > 0;
    invariant state.job == null || state.job.revision == state.revision && state.job.role == Role.triage;

    // The target provides verified observations. Configuration alone proves no capability.
    operation attach(revision: Int, provides: List<Capability>) {
        require !state.online else already-attached;
        require params.interval > 0 else invalid-interval;
        require revision > 0, revision >= state.revision else old-revision;
        require revision == state.revision || state.job == null && !busy else still-active;
        require all(needs, |need| contains(provides, need)) else missing-capability;
        update { online: true, revision: revision, epoch: state.epoch + 1 };
    }

    #[restart(true)]
    operation restart() {
        update {};
    }

    event Asked { run: agentic-sdk::RunId; prompt: agentic-sdk::UserPrompt; }
    event AnsweredRun { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; text: agentic-sdk::ModelAnswer; }

    deliver {
        Asked: [support.start];
        AnsweredRun: [support.finish];
    }

    operation ask(run: agentic-sdk::RunId, prompt: agentic-sdk::UserPrompt) {
        require accepting else unavailable;
        require !contains(state.finished, run) else already-finished;
        require !busy else busy;
        require trim(run) != "", trim(prompt) != "" else invalid-start;
        emit Asked {run: run, prompt: prompt};
        update {};
    }

    operation answer(epoch: Int, run: agentic-sdk::RunId, text: agentic-sdk::ModelAnswer) {
        require state.online, epoch == state.epoch else stale-owner;
        require contains(runs, run) else wrong-run;
        require trim(text) != "" else invalid-answer;
        emit AnsweredRun {run: run, turn: 1, text: text};
        update { finished: append(state.finished, run) };
    }

    // One background job at a time. Ticks during a running job count as skipped.
    #[every(params.interval)]
    operation wake() {
        require accepting else unavailable;
        if state.job == null {
            update {
                job: Activation {revision: state.revision, role: Role.triage, due: now},
                starts: state.starts + 1,
            };
        } else {
            update { skips: state.skips + 1 };
        }
    }

    operation complete(epoch: Int, activation: Activation) {
        require state.online, epoch == state.epoch else stale-owner;
        require state.job != null, activation == state.job else wrong-job;
        update { job: null };
    }

    operation pause() {
        require state.online else unavailable;
        update { paused: true };
    }

    operation resume() {
        require state.online else unavailable;
        update { paused: false };
    }

    query status() -> String {
        "Team  /  revision " + str(state.revision) + "  /  owner " + str(state.epoch)
            + (if !state.online { " offline" } else if state.paused { " paused" } else { " ready" }) + "\n"
            + "  Support  " + default(first(runs), "idle") + "\n"
            + "  Triage   " + (if state.job == null { "idle" } else { "running" })
            + "    starts " + str(state.starts) + "    skipped " + str(state.skips) + "\n"
    }

    scenario invalid-schedule {
        given { params: {interval: 0} }
        step attach(1, needs) refused(invalid-interval);
        expect { !state.online; !accepting; state.revision == 0; }
    }

    scenario retained {
        step attach(1, needs);
        step ask("s1", "Received?");
        step answer(1, "s1", "Received.");
        step restart();
        step attach(2, needs);
        step ask("s1", "Replayed.") refused(already-finished);
        step ask("s2", "Received?");
        step answer(1, "s2", "Stale.") refused(stale-owner);
        step answer(2, "s2", "Received.");
        expect { state.revision == 2; state.finished == ["s1", "s2"]; !busy; }
    }

    scenario resident-and-scheduled {
        step attach(1, [Capability.durableState, Capability.timer]) refused(missing-capability);
        step ask("s1", "Check issue 42.") refused(unavailable);
        step attach(1, needs);
        step ask("s1", "Check issue 42.");
        step at 59 expect { state.starts == 0; busy; };
        step at 60 expect { state.starts == 1; state.job != null; };
        step status();
        step restart() at 65;
        step expect { !state.online; runs == ["s1"]; state.job != null; };
        step attach(2, needs) refused(still-active);
        step attach(1, needs);
        step at 120 expect { state.starts == 1; state.skips == 1; };
        step complete(1, state.job) refused(stale-owner);
        step status();
        step complete(2, state.job);
        step answer(1, "s1", "Late.") refused(stale-owner);
        step answer(2, "other", "Wrong.") refused(wrong-run);
        step answer(2, "s1", "Received.");
        step ask("s1", "Replayed.") refused(already-finished);
        step ask("s2", "Check the follow-up.");
        step ask("s3", "Another question.") refused(busy);
        step answer(2, "s2", "Received.");
        step at 180 expect { state.starts == 2; state.job != null; };
        step pause();
        step complete(2, state.job);
        step at 240 expect { state.starts == 2; state.job == null; };
        step status();
        step resume();
        step at 300 expect { state.starts == 3; state.job != null; };
        step status();
        expect { state.epoch == 2; state.skips == 1; !busy; state.finished == ["s1", "s2"]; }
    }
}
