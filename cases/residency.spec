systems 2

use fleet;

fn atDeadline(status: fleet::Status, version: Int, next: Time, started: Int, completed: Int) -> Bool {
    status.deadlineVersion == version && status.next == next && status.started == started
        && status.running == started - completed && status.completed == completed
}

extend system ResidentExample {
    scenario periodicService {
        step schedule.fleet.status() at 0.25 expect { atDeadline(result, 1, 0.5, 0, 0); };
        step schedule.source.counts() expect { result.claimed == 1; result.completed == 0; };
        step schedule.fleet.status() at 0.5 expect {
            atDeadline(result, 2, 0.75, 2, 0);
            parts.schedule.parts.fleet.jobs == [fleet::thread(1, 1), fleet::scheduled(0.5, 1, 1)];
        };
        step schedule.fleet.status() at 0.75 expect { atDeadline(result, 3, 1, 3, 2); };
        step schedule.fleet.status() at 1 expect { atDeadline(result, 4, 1.25, 4, 3); };
        step schedule.fleet.status() at 1.25 expect { atDeadline(result, 5, 1.5, 5, 4); };
        step schedule.source.counts() expect { result.claimed == 0; result.completed == 1; };
        expect {
            parts.schedule.parts.fleet.let.sealed == [
                fleet::thread(1, 1).run, fleet::scheduled(0.5, 1, 1).run,
                fleet::scheduled(0.75, 1, 1).run, fleet::scheduled(1, 1, 1).run,
            ];
            parts.schedule.parts.fleet.jobs == [fleet::scheduled(1.25, 1, 1)];
        }
    }
}
