systems 2

version = 2;

Project project {
    name: "agents";
    sources: ["spec", "evals", "examples", "design/preview", "runtime/model", "tui/coding-agent"];
}

Build agents {
    sources: ["spec"];
    languages: [Language.Rust, Language.Go];
    platforms: [Platform.Host];
    opt: OptLevel.O0;
    out: "build/sdk";
}

#[context(build, demo)]
amend agents {
    sources: ["spec", "examples"];
    opt: OptLevel.O1;
    out: "build/demo";
}

#[context(build, local)]
amend agents {
    sources: ["spec", "runtime/model", "tui/coding-agent"];
    languages: [Language.Rust];
    out: "build/local";
}
