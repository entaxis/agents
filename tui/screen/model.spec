spec 0.1

# What the coding screen shows. It names no browser, cell or pixel, so the web
# page, the terminal and the window can read the same records. The model in
# tui/recording computes the values of each example.

package screen

# The members of coding::Key and coding::Intent in tui/coding-agent/view.spec.
type Key = enter | step | inspect | cancel | confirm | escape | chat | quit | clear | home | end | left | right | backspace | delete | suggest

type Intent = idle | start | pauseAtStart | resume | step | cancel | interrupt | detach

type Tone = heading | plain | quiet | good | bad | pending

# An action the person can take now: its key, how the key is written, its
# label and the intent the model answers with.
type Offer {
    key : Key
    stroke : Text
    label : Text
    intent : Intent

    check stroke != ""
    check label != ""
    # Open: a key names one offer of a screen.
    check identity(key)
}

type Participant {
    name : Text
    doing : Text
    tone : Tone

    check name != ""
    check doing != ""
    check identity(name)
}

type Check {
    name : Text
    base : Text
    patch : Text
    result : Text
    tone : Tone

    check identity(name)
}

# A saved receipt and the revision it is evidence for.
type Receipt {
    revision : Text
    digest : Text
    result : Text
    tone : Tone

    check revision != ""
    check digest != ""
    check identity(revision)
}

type Message {
    from : Text
    text : Text
}

type Screen {
    name : Text
    run : Text
    revision : Natural
    task : Text
    status : Text
    detail : Text
    tone : Tone
    question : Text
    refusal : Text
    participants : List<Participant>
    file : Text
    before : Text
    after : Text
    note : Text
    checks : List<Check>
    receipts : List<Receipt>
    messages : List<Message>
    editing : Bool
    draft : Text
    offers : List<Offer>

    check name != ""
    check identity(name)
    check unique(participants.name)
    check unique(checks.name)
    check unique(receipts.revision)
    check unique(offers.key)
}
