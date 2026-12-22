spec 0.1

version = 2

entaxisUi : Dependency {
    name = "entaxis-ui"
    digest = "sha256:93543e0d7deb5997b9c29734fdded67b6416ff64b87fa2c9dbfd86b3728801b3"
    install = "task screen:ui"
}

project : Project {
    name = "coding-screen"
    sources = [".", "../../build/screen/kit", "../../build/screen/units", "../../build/screen/states"]
    deps = [entaxisUi]
}

screen : Build {
    sources = [".", "../../build/screen/kit", "../../build/screen/units", "../../build/screen/states"]
    deps = [entaxisUi]
    out = "../../build/screen/site"
}

jsx : Plugin {
    name = "jsx"
    version = "0.1.0"
    protocol = 3
    contributes = [Reader]
    program = "spec-ui"
}

uiWeb : Plugin {
    name = "ui-web"
    version = "0.1.0"
    protocol = 3
    contributes = [Writer]
    program = "spec-ui"
    options = [["overlay", "screen::brand"]]
}
