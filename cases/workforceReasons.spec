systems 2

package workforce;

use agentic-sdk;
use worker-orders;

fn refusedLeft() -> Left { Left {model: null, used: 0, reply: worker-orders::Reply.failed(worker-orders::WorkerFailure.unavailable)} }

/// The reason of a run without an answer, as the record of the native worker names it, and what the caller reads.
system Reasons {
    query read(reason: String) -> worker-orders::End { agentic-sdk::judge(small(false), false, 2, null, endFor(input.reason), 1, 1) }
    query left(text: String) -> Left? { leftIn(input.text) }
    query nothingLeft(result: String, code: String) -> Left { neverBegun(endedIn("KEY=k1\nRESULT=" + input.result + "\nCODE=" + input.code + "\n")) }

    /// Without a file no model was asked. The unit that could not make the folder of the run, or found no worker, says no more than its end.
    scenario theWorkerNeverBegan {
        step nothingLeft("exit-code", "") expect { result == refusedLeft(); };
        step nothingLeft("resources", "") expect { result == refusedLeft(); };
        step nothingLeft("success", "killed") expect { result == Left {model: null, used: 0, reply: null}; };
        step nothingLeft("oom-kill", "killed") expect { result == Left {model: null, used: 0, reply: null}; };
        step nothingLeft("timeout", "killed") expect { result == Left {model: null, used: 0, reply: null}; };
    }

    scenario reasons {
        step read("output-limit") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.outputLimit); };
        step read("deadline") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.timeout); };
        step read("tool-denied") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.toolDenied); };
        step read("over-budget") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.overBudget); };
        step read("stopped") expect { result == worker-orders::End.stopped; };
        step read("invalid-reply") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
        step read("missing-finish") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
    }

    /// These orders never began. The worker writes `unavailable` for them by itself, and the list says the same.
    scenario theOrderCouldNotBegin {
        step read("limits-not-held") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("over-ceiling") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("over-deadline") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
    }

    /// What the worker leaves for an order that never began: its own reply counts, and the cost is 0.
    scenario theWorkerSaysItByItself {
        step left("{\"model\":null,\"used\":0,\"reply\":{\"failed\":\"unavailable\"},\"reason\":\"limits-not-held\"}") expect { result == refusedLeft(); };
        step left("{\"model\":null,\"used\":0,\"reply\":{\"failed\":\"unavailable\"},\"reason\":\"over-ceiling\"}") expect { result == refusedLeft(); };
        step left("{\"model\":null,\"used\":0,\"reply\":{\"failed\":\"unavailable\"},\"reason\":\"over-deadline\"}") expect { result == refusedLeft(); };
    }

    /// Two calls were paid and the third did not fit. The cost of a call that nobody measured stays unknown.
    scenario theLimitIsUsedUp {
        step left("{\"model\":\"code\",\"used\":2004,\"reply\":null,\"reason\":\"over-budget\"}") expect { result == Left {model: "code", used: 2004, reply: worker-orders::Reply.failed(worker-orders::WorkerFailure.overBudget)}; };
        step left("{\"model\":\"code\",\"used\":null,\"reply\":null,\"reason\":\"charge-unknown\"}") expect { result == Left {model: "code", used: null, reply: worker-orders::Reply.failed(worker-orders::WorkerFailure.unavailable)}; };
    }

    /// The caller may give the same task out again. The cost says whether a model was asked.
    scenario noAnswerCameFromTheGateway {
        step read("gateway-not-running") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("provider-offline-local") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("provider-http-500") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("provider-busy-local") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.rateLimited); };
        step read("charge-unknown") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("silent-stream") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("missing-usage") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
        step read("sandbox-failed") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); };
    }

    /// The next try would meet the same.
    scenario theRequestIsTooLarge {
        step read("gateway-frame-too-large") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
        step read("provider-http-413") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
        step read("context-full") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
    }

    /// A new reason counts as a try, so it can never lead to runs without an end.
    scenario aNameThatNobodyKnows {
        step read("a name that nobody knows") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
        step read("") expect { result == worker-orders::End.failed(worker-orders::WorkerFailure.invalidOutput); };
    }
}
