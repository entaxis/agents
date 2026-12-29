spec 0.1

version = 2

entaxisUi : Dependency {
    name = "entaxis-ui"
    digest = "sha256:99c9bcd9458b0c00b37c431bde2e5fe2bc733f497d37077f980aca49f379c238"
    install = "task screen:ui"
}

project : Project {
    name = "coding-screen"
    sources = [".", "../../build/screen/kit", "../../build/screen/units", "../../build/screen/states", "../../website/fonts"]
    deps = [entaxisUi]
}

screen : Build {
    sources = [".", "../../build/screen/kit", "../../build/screen/units", "../../build/screen/states", "../../website/fonts"]
    deps = [entaxisUi]
    out = "../../build/screen/site"
}

jsx : Plugin {
    name = "jsx"
    version = "0.1.0"
    protocol = 3
    contributes = [Reader]
    program = "../../target/ui-tool/bin/spec-ui"
}

uiWeb : Plugin {
    name = "ui-web"
    version = "0.1.0"
    protocol = 3
    contributes = [Writer]
    program = "../../target/ui-tool/bin/spec-ui"
    options = [["overlay", "screen::brand"]]
}
