systems 2

use fleet;

/// The supervisor only observes placement and returns recorded worker results.
/// Periodic owns the due instants. The Entaxis host supplies time and storage.
system ResidentExample {
    params { period: Duration = 0.25; }
    part schedule: fleet::Periodic { period: params.period };
    state {
        #[persistent(true)]
        last: Time? = null;
    }
    event Check { at: Time; }
    deliver { Check: [schedule.supervise]; }

    #[every(params.period)]
    operation verify() {
        emit Check {at: now} when state.last == null || state.last < now;
        update { last: now };
    }
}

instance resident {
    system: ResidentExample;
}
