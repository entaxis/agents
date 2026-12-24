systems 2

part preview;

/// The same coding team, two handoff policies and two snapshots visible to the tester.
extend system CodingDesk {
    let correctReview = if ready && testedPatch == patch { 1 } else { 0 };
    let wrongReview = if ready && testedPatch != patch { 1 } else { 0 };
    let checks = len(parts.tester.history);

    query score(visible: agentic-sdk::PatchRef) -> String {
        require testedPatch != null, patch != null else no-comparison;
        (if params.handoff == Handoff.pinned { "Pinned" } else { "Latest" })
            + " / board " + visible.id + " / tested " + testedPatch.id + " for " + patch.id + "\n"
            + "  Verified " + str(measures.verified)
            + "    False accepts " + str(measures.falseAccepts) + "\n"
            + "  Checks   " + str(measures.toolResults)
            + "    Peer replies  " + str(measures.peerReplies) + "\n"
    }

    #[cases([
        {name: "latest-current", params: {handoff: Handoff.latest}, visible: "p7", tested: "p7", expected: 1},
        {name: "latest-lagging", params: {handoff: Handoff.latest}, visible: "p6", tested: "p6", expected: 0},
        {name: "pinned-current", params: {handoff: Handoff.pinned}, visible: "p7", tested: "p7", expected: 1},
        {name: "pinned-lagging", params: {handoff: Handoff.pinned}, visible: "p6", tested: "p7", expected: 1},
    ])]
    scenario handoffs {
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.requestPatch(run: "r42", turn: 1, change: agentic-sdk::Patch {
            file: "retry.go", before: "return n == 0 && status >= 400", after: "return n == 0 && status == 503",
        });
        step coder.reportPatch(run: "r42", turn: 1, patch: agentic-sdk::PatchRef {id: "p7"});
        step coder.finish(run: "r42", turn: 2, text: "Patch proposed.");
        step assigned(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"});
        step reviewed(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"}, Verdict.pass);
        step tester.start(run: "r43", prompt: "Check retry behavior.");
        step checkPatch("r43", params.check.name, agentic-sdk::PatchRef {id: case.visible});
        step tester.reportChecks(receipt: agentic-sdk::run_checks(agentic-sdk::retry_invocation("r43", 1, agentic-sdk::PatchRef {id: case.tested}, agentic-sdk::RetryRule.first503)));
        step tester.finish(run: "r43", turn: 2, text: "Checked.");
        step score(agentic-sdk::PatchRef {id: case.visible});
        expect {
            testedPatch == agentic-sdk::PatchRef {id: case.tested};
            measures.verified == case.expected;
            measures.falseAccepts == 0;
            measures.toolResults == 1;
            measures.peerReplies == 1;
        }
    }
}

Measure verified {
    of: CodingDesk.let.correctReview;
    unit: "verified patches";
    better: Better.Higher;
}

Measure falseAccepts {
    of: CodingDesk.let.wrongReview;
    unit: "wrong patches accepted";
    better: Better.Lower;
}

Measure toolResults {
    of: CodingDesk.let.checks;
    unit: "test results";
    better: Better.Lower;
}

Measure peerReplies {
    of: CodingDesk.counts.reviewed.accepted;
    unit: "accepted peer verdicts";
}
