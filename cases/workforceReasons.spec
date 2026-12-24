systems 2

package workforce;

use harness;

/// The reason of a run without an answer, as the record of the native worker names it, and what the caller reads.
system Reasons {
    query read(reason: String) -> End { judge(small(false), false, 2, null, endFor(input.reason), 1, 1) }

    scenario reasons {
        step read("output-limit") expect { result == End.failed(harness::Failure.outputLimit); };
        step read("deadline") expect { result == End.failed(harness::Failure.timeout); };
        step read("tool-denied") expect { result == End.failed(harness::Failure.toolDenied); };
        step read("stopped") expect { result == End.stopped; };
        step read("invalid-reply") expect { result == End.failed(harness::Failure.invalidOutput); };
        step read("missing-finish") expect { result == End.failed(harness::Failure.invalidOutput); };
        step read("a name that nobody knows") expect { result == End.failed(harness::Failure.invalidOutput); };
    }
}
