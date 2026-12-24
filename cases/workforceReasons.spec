systems 2

package workforce;

use agentic-sdk;
use worker-orders;

/// The reason of a run without an answer, as the record of the native worker names it, and what the caller reads.
system Reasons {
    query read(reason: String) -> worker-orders::End { agentic-sdk::judge(small(false), false, 2, null, endFor(input.reason), 1, 1) }

    scenario reasons {
        step read("output-limit") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.outputLimit); };
        step read("deadline") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.timeout); };
        step read("tool-denied") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.toolDenied); };
        step read("stopped") expect { result == worker-orders::End.stopped; };
        step read("invalid-reply") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
        step read("missing-finish") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
        step read("a name that nobody knows") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
    }
}
