systems 2

version = 2;

Project project {
    name: "agents";
    sources: ["spec", "evals", "examples", "design/preview", "runtime/model", "runtime/control", "runtime/authority", "tui/coding-agent", "sdk", "cases"];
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
