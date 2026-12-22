spec 0.1

# The pages of the example states.

package screen

use ui::{Argument, Page}

statesPage : Page {
    file = "index.html"
    title = "Entaxis coding agent"
    language = "en"
    entry = states
    arguments = [statesPage_screens]
}

statesPage_screens : Argument {
    parameter = "screens"
    form = Instances
}

compactPage : Page {
    file = "compact.html"
    title = "Entaxis coding agent, compact"
    language = "en"
    entry = compactStates
    arguments = [compactPage_screens]
}

compactPage_screens : Argument {
    parameter = "screens"
    form = Instances
}
