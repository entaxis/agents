spec 0.1

version = 2

entaxisUi : Dependency {
    name = "entaxis-ui"
    digest = "sha256:05b05c5c0ac7bfc037d3bb784ae61e4d0571a4de8bf3e65b0b9c6bdf4f06a06d"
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
