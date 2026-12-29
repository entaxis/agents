spec 0.3

version = 2;

Dependency entaxisUi {
    name: "entaxis-ui";
    digest: "sha256:99c9bcd9458b0c00b37c431bde2e5fe2bc733f497d37077f980aca49f379c238";
    install: "task website:ui";
}

Project project {
    name: "agents-website";
    sources: ["."];
    deps: [entaxisUi];
}

Build site {
    sources: ["."];
    deps: [entaxisUi];
    out: "../build/website";
}

Plugin uiWeb {
    name: "ui-web";
    version: "0.1.0";
    protocol: 3;
    contributes: [Contribution.Writer];
    program: "../target/ui-tool/bin/spec-ui";
    options: {overlay: "agents_site::brand"};
}
