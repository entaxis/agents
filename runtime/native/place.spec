systems 2

package live;

/// What the kernel says about the control group of a worker's unit: octets, processes, and microseconds of processor time in a period.
/// Null is a number that nobody could read. `max` is no number either, because then no limit is set.
struct UnitLimits { memory: Int?; swap: Int?; quota: Int?; period: Int?; processes: Int?; }

fn atMost(value: Int?, limit: Int) -> Bool { value != null && value >= 0 && value <= limit }

extend system ModelClient {
    /// Whether the unit holds its worker to 8 GiB of memory, no swap, four processors and 2048 processes. A person may set less.
    /// A limit that nobody can read counts like one that is too high.
    query held(limits: UnitLimits) -> Bool {
        atMost(limits.memory, 8589934592) && atMost(limits.swap, 0) && atMost(limits.processes, 2048)
            && limits.period != null && limits.period > 0 && atMost(limits.quota, 4 * limits.period)
    }

    scenario the-installed-limits-and-lower-ones-hold {
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 400000, period: 100000, processes: 2048}) expect { result; };
        step held(UnitLimits {memory: 67108864, swap: 0, quota: 50000, period: 100000, processes: 40}) expect { result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 40000, period: 10000, processes: 2048}) expect { result; };
    }

    scenario one-limit-too-high-is-enough {
        step held(UnitLimits {memory: 8589938688, swap: 0, quota: 400000, period: 100000, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 4096, quota: 400000, period: 100000, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 400001, period: 100000, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 400000, period: 50000, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 400000, period: 100000, processes: 2049}) expect { !result; };
    }

    scenario a-limit-that-is-not-there-is-too-high {
        step held(UnitLimits {memory: null, swap: 0, quota: 400000, period: 100000, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: null, quota: 400000, period: 100000, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: null, period: 100000, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 400000, period: null, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 400000, period: 0, processes: 2048}) expect { !result; };
        step held(UnitLimits {memory: 8589934592, swap: 0, quota: 400000, period: 100000, processes: null}) expect { !result; };
    }
}
