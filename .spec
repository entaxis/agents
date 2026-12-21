systems 2

version = 2;

Project project {
    name: "agents";
    sources: ["spec", "evals", "examples", "design/preview"];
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
