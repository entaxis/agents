systems 2

version = 2;

Project project {
    name: "agents";
    sources: ["spec", "evals", "examples", "design/preview", "runtime/model", "runtime/control", "runtime/authority", "runtime/workforce", "runtime/native", "tui/native", "tui/coding-agent", "tui/recording", "sdk", "cases"];
}

Build agents {
    sources: ["spec", "sdk"];
    languages: [Language.Rust, Language.Go];
    platforms: [Platform.Host];
    opt: OptLevel.O0;
    out: "build/sdk";
}

#[context(build, authority)]
amend agents {
    sources: ["spec", "sdk/gateway.spec", "sdk/grants.spec", "sdk/native.spec", "sdk/bindings.spec", "sdk/router.spec", "sdk/broker.spec", "runtime/authority"];
    out: "build/authority";
}

#[context(build, demo)]
amend agents {
    sources: ["spec", "examples"];
    opt: OptLevel.O1;
    out: "build/demo";
}

#[context(build, local)]
amend agents {
    sources: ["spec", "runtime/model", "runtime/control", "tui/coding-agent", "sdk/inbox.spec"];
    languages: [Language.Rust];
    out: "build/local";
}

#[context(build, interactive)]
amend agents {
    sources: ["spec", "sdk/gateway.spec", "sdk/grants.spec", "sdk/native.spec", "sdk/delegation.spec", "runtime/native", "tui/native"];
    languages: [Language.Rust];
    out: "build/native";
}

#[context(build, resident)]
amend agents {
    sources: ["spec", "sdk/inbox.spec", "sdk/fleet.spec", "sdk/timer.spec", "cases/mentions.spec", "cases/lifetimes.spec", "cases/resident.spec", "cases/service.spec"];
    languages: [Language.Cir];
    out: "build/resident";
}

#[context(build, dispatch)]
amend agents {
    sources: ["spec", "sdk/inbox.spec", "sdk/desk.spec", "sdk/outbox.spec", "cases/mentions.spec", "cases/desks.spec", "cases/escalation.spec", "cases/dispatch.spec"];
    languages: [Language.Cir];
    out: "build/dispatch";
}

#[context(build, worker)]
amend agents {
    sources: ["spec", "sdk/gateway.spec", "sdk/grants.spec", "sdk/native.spec", "sdk/bindings.spec", "sdk/router.spec", "sdk/broker.spec", "cases/support.spec", "cases/authorizations.spec", "sdk/inbox.spec", "sdk/responder.spec", "cases/mentions.spec", "cases/responses.spec", "cases/triage.spec", "cases/prior.spec", "cases/worker.spec"];
    languages: [Language.Cir];
    out: "build/worker";
}

#[context(build, rehearsal)]
amend agents {
    sources: ["spec", "sdk/harness.spec", "sdk/workforce.spec", "runtime/workforce/service.spec", "runtime/workforce/supervisor.spec", "runtime/workforce/places.spec", "runtime/workforce/folders.spec", "cases/workforceRestart.spec", "cases/workforceRehearsal.spec"];
    languages: [Language.Cir];
    out: "build/rehearsal";
}

#[context(build, errand)]
amend agents {
    sources: ["spec", "sdk/harness.spec", "sdk/workforce.spec", "runtime/workforce/service.spec", "runtime/workforce/supervisor.spec", "runtime/workforce/places.spec", "runtime/workforce/folders.spec", "cases/workforceRestart.spec", "cases/workforceErrand.spec"];
    languages: [Language.Cir];
    out: "build/errand";
}

#[context(build, workforce)]
amend agents {
    sources: ["spec", "sdk/harness.spec", "sdk/workforce.spec", "runtime/workforce"];
    languages: [Language.Cir];
    out: "build/workforce";
}

// Spec checks the scenarios in cases/ before the separate native comparisons.
#[context(test, native)]
TestCommand compare_sessions {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "lookup", "--case", "refusals", "--case", "checks", "--case", "retry", "--case", "native", "--case", "egress", "--case", "repairs"];
    direct: true;
}

#[context(test, native)]
TestCommand compare_private {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "access-first", "--case", "access-second", "--case", "access-billing", "--case", "access-lifetime"];
    direct: true;
}

#[context(test, native)]
TestCommand compare_inbound {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "mentions", "--case", "respond-intake", "--case", "respond-handoff", "--case", "worker"];
    direct: true;
}

#[context(test, native)]
TestCommand compare_peers {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "mcp", "--case", "a2a", "--case", "harness", "--case", "crew"];
    direct: true;
}

#[context(test, native)]
TestCommand compare_imports {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "imported-delivery", "--case", "imported-expiry", "--case", "imported-shutdown", "--case", "imported-authority"];
    direct: true;
}

#[context(test, native)]
TestCommand compare_teams {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "messages", "--case", "benchmark", "--case", "search"];
    direct: true;
}

/// The full comparison. Its long recorded run makes a Rust program too large to compile in one job.
#[context(test, native)]
TestCommand compare_hidden {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--opt", "both", "--case", "hidden"];
    direct: true;
}

#[context(test, native)]
TestCommand compare_support {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "support", "--case", "durability"];
    direct: true;
}

#[context(test, native)]
TestCommand compare_deployment {
    run: ["{spec}", "conformance", "--dir", "build/cases", "--executor", "go", "--executor", "rust", "--opt", "both",
        "--case", "fleet", "--case", "timer", "--case", "residency"];
    direct: true;
}

#[context(test, linux)]
TestCommand rustStyle {
    run: ["cargo", "fmt", "--manifest-path", "runtime/Cargo.toml", "--check"];
    direct: true;
}

#[context(test, linux)]
TestCommand rustLint {
    run: ["cargo", "clippy", "--locked", "--manifest-path", "runtime/Cargo.toml", "--target-dir", "target", "--all-targets", "--", "-D", "warnings"];
    direct: true;
}

#[context(test, linux)]
TestCommand rustTests {
    run: ["cargo", "test", "--locked", "--manifest-path", "runtime/Cargo.toml", "--target-dir", "target"];
    direct: true;
}
