systems 2

/// Independent identity from the fixture's original envelope and first lease.
/// A different attempt or generation must reject this loss report.
fn unpaidAttempt() -> agentic-sdk::AttemptId {
    let source = inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null);
    let task = agentic-sdk::route_run_id(inbound::support(), source);
    agentic-sdk::AttemptId {run: agentic-sdk::responder_session_for(task, 1), turn: 1, number: 1}
}

/// The first ten ticks leave the model's first send unpaid. A fresh Host
/// must resume that exact attempt even when the connector redelivers.
system WorkerExample {
    params { period: Duration = 0.125; }
    part desk: support::SupportConsumer {};
    state {
        #[persistent(true)]
        phase: Int = 0;
    }

    invariant state.phase >= 0 && state.phase <= 20;

    event Install {}
    event Deliver {}
    event Claim {
        event: agentic-sdk::EventId; root: agentic-sdk::Timestamp; revision: agentic-sdk::InboundRevision;
        worker: agentic-sdk::InboundWorker; at: agentic-sdk::InboundInstant;
    }
    event Assign { event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; at: agentic-sdk::InboundInstant; }
    event Reserve { turn: agentic-sdk::Turn; at: agentic-sdk::TimePoint; }
    event Prepare { at: agentic-sdk::TimePoint; }
    event Send { at: agentic-sdk::TimePoint; }
    event Missing { id: agentic-sdk::AttemptId; }
    event Bill { turn: agentic-sdk::Turn; units: agentic-sdk::CostUnits; }
    event Ask { at: agentic-sdk::TimePoint; }
    event Inspect { at: agentic-sdk::TimePoint; }
    event Observe { at: agentic-sdk::TimePoint; }
    event Answer { at: agentic-sdk::TimePoint; }
    event Complete { worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; at: agentic-sdk::InboundInstant; }

    deliver {
        Install: [desk.install];
        Deliver: [desk.redeliver];
        Claim: [desk.inbox.claim];
        Assign: [desk.dispatch];
        Reserve: [desk.worker.bot.reserveFor];
        Prepare: [desk.worker.bot.prepareFor];
        Send: [desk.worker.bot.sendAt];
        Missing: [desk.worker.bot.router.missing];
        Bill: [desk.worker.bot.bill];
        Ask: [desk.worker.bot.requestIssue];
        Inspect: [desk.worker.bot.inspectIssue];
        Observe: [desk.worker.bot.statusReceived];
        Answer: [desk.worker.bot.answerAt];
        Complete: [desk.close];
    }

    /// The clock drives the service. Observation times below belong to
    /// the recorded conversation and its original lease. A child has to finish
    /// reserving the attempt before the next tick can prepare its binding.
    #[every(params.period)]
    operation advance() {
        require state.phase < 20 else done;
        emit Install when state.phase == 0;
        emit Deliver when state.phase == 1 || state.phase == 10;
        emit Claim {event: "E1", root: "10.200", revision: 7, worker: "one", at: 1} when state.phase == 2;
        emit Assign {event: "E1", worker: "one", revision: 7, at: 1} when state.phase == 3;
        emit Reserve {turn: 1, at: 1} when state.phase == 4;
        emit Prepare {at: 2} when state.phase == 5;
        emit Send {at: 2} when state.phase == 6;
        emit Missing {id: unpaidAttempt()} when state.phase == 8;
        emit Bill {turn: 1, units: 3} when state.phase == 10;
        emit Ask {at: 2} when state.phase == 11;
        emit Inspect {at: 3} when state.phase == 12;
        emit Observe {at: 3} when state.phase == 13;
        emit Reserve {turn: 2, at: 4} when state.phase == 14;
        emit Prepare {at: 4} when state.phase == 15;
        emit Send {at: 4} when state.phase == 16;
        emit Bill {turn: 2, units: 2} when state.phase == 17;
        emit Answer {at: 4} when state.phase == 18;
        emit Complete {worker: "one", revision: 7, at: 5} when state.phase == 19;
        update { phase: state.phase + 1 };
    }

    scenario resumeUnpaid {
        step desk.inbox.counts() at 0.25 expect { result.queued == 1; result.claimed == 0; };
        step desk.worker.progress() at 0.5 expect { result.generation == 1; result.attempts == 0; };
        step desk.worker.progress() at 0.75 expect { result.reserved == 6; result.spent == 0; };
        step desk.worker.bot.usage() at 1.25 expect {
            result.attempts == 1; result.reserved == 6; result.uncertain; result.charges == [];
        };
        step desk.worker.bot.usage() at 1.5 expect {
            !result.uncertain; result.reserved == 0; result.attempts == 1;
            result.charges == [native::charge(unpaidAttempt(), agentic-sdk::RouteTier.primary, 3)];
        };
        step desk.worker.progress() at 1.75 expect { result.toolReplies == 1; };
        step desk.worker.progress() at 2 expect { result.attempts == 2; result.spent == 3; result.reserved == 6; };
        step desk.worker.progress() at 2.5 expect {
            result.generation == 1; result.closed; result.phase == agentic-sdk::AgentRunPhase.completed;
            result.spent == 5; result.reserved == 0; result.toolReplies == 1;
        };
        step desk.worker.bot.transmitted() expect {
            result.requests == 2; result.issues == 1; result.orders == 0; result.matched;
        };
        step desk.inbox.counts() expect { result.completed == 1; result.queued == 0; result.claimed == 0; };
        expect { state.phase == 20; }
    }
}

instance responder {
    system: WorkerExample;
}
