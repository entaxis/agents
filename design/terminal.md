# Terminal UI generated from Entaxis UI

[Product map](README.md) · [Coding app](coding.md)

Status: plan of 2026-12-22 for the milestone `agents-m10`, which follows the
stable Spec release. The screen exists and is built as a web page. Neither
program is built. Line counts and paths were read from `origin/main` of each
repository on that day.

## Goal

`spec build`, pointed at the specs of a terminal UI, builds the program. The
owner asked for this on 2026-12-22, with several targets: terminal programs, and
a native window drawn by the GPU without the limits of a terminal.

A screen is written once with Entaxis UI. The build produces the whole program:
the model, the screen, the drawing and the key handling. No drawing code is
written by hand per app or per language.

```text
model (.spec)  +  screen (Entaxis UI)
                |
      resolved elements, state, actions, focus
          /                         \
  ui-terminal                    ui-window
  styled cells                   shapes, text, images and 3D
  key bytes -> actions           scenes in pixels
          |                      keys, pointer -> actions
          |                         |
     Go or Rust                  native, drawn by the GPU
     terminal program            window program
```

The outputs part at the resolved elements, before any cell exists. The window
has real fonts, any size and position, pointer input, smooth motion and 3D. It
is not a picture of the terminal's grid. Both share the model, the screen, the
actions and the focus order.

`ui-terminal` and `ui-window` are written once in Entaxis Spec and lowered to
cir/1 with the app. Both return data: rows of styled cells, or a list of things
to draw. Only a small host part touches the terminal, or the window and the GPU.

## What exists

- **Screens.** `entaxis-ui/.model/ir.spec` holds the resolved elements, and
  `.model/interaction.spec` the actions, focus and menus. Neither has a
  terminal target. `entaxis-ui/.model/plan/roadmap.spec` reserves `2-tui/`.
- **Layout.** The layout of a terminal in cells, with its width rules, is
  to be written in Spec (decided on 2026-12-22) and does not exist yet. The
  layout of graphs stays in `entaxis-ui/writers/layout`, a Rust library that
  cir reads into cir/1 (adr-0040). `ui-terminal` adds no Rust of its own.
- **Go and Rust.** `cir-write-go` and `cir-write-rust` are in use. This
  repository already builds its SDK in both.
- **WebAssembly.** `Cir/WasiWasm32` is written directly, with no compiler.
- **Machine code.** The generated Rust or Go, compiled, is a native program.
  Nothing on the current stack writes machine code without those compilers:
  cir has writers for Go, Rust, Spec and WebAssembly. The only direct writer,
  `entaxis-realize/src/machine`, is Zig. All work on that repository is stopped
  (org `adr-0075`), so this plan does not use it.
- **The screen.** [`tui/screen`](../tui/screen/components/CodingScreen.jsx) is
  the coding client's screen in Entaxis UI. `task screen` builds its example
  states as web pages. The states are generated copies of values from this
  repository's model, not a running model.
- **This client.** `tui/coding-agent/{view,chat,editor}.spec` has 534 lines of
  model. `main.rs` has 521 lines of Rust for drawing, keys, arguments and the
  connection to the host.

## What was built before

Two earlier programs already show one screen in a terminal and in a window.

- **`beyond10x/tuispec`.** One application state and one set of keys
  (`src/app.rs`), two outputs chosen by `--backend ratatui|gpu`. The window
  (`src/gpu.rs`, SDL2 and OpenGL) draws the same cell grid from a texture of
  glyphs, and surfaces with a shader taken from a 3D scene. One screen, the
  case inspector, has its own drawing in the window: a map with pan and zoom.
  Its drawing code is written by hand in Rust.
- **`entaxis/core`, archived.** One component library drawn as a web page, in
  a terminal and in a native window (`src/ui.rs`, `src/uikit.rs`,
  `src/x11.rs`). 3D scenes are drawn over the cells by a compute shader.
  Release 0.3.0 still has the commands `ui tui`, `ui screen` and `ui native`.
  Release 0.5.0 and later do not.

Taken over from them: one state and one key map for all outputs, and components
that draw a richer version in a window. Left behind: a window that repeats the
terminal's cell grid, and renderers written by hand in Rust for each output.

## What is missing

1. **`ui-terminal`, owner `entaxis-ui`.** Text measured in cells, elements
   drawn as cells, theme colours reduced to what the terminal supports, key
   bytes turned into events, focus order, scrolling, and output of changed
   cells only.
2. **A screen bound to a running model, owner `entaxis-ui`.** The browser
   simulation needs the same thing. Branch `eui-runhost` has work on running a
   module in a page and is not merged.
3. **Terminal access, owner `entaxis-host`.** Enter and leave raw mode, read
   the size, wait for input or resize, write bytes, restore on exit. The gap
   is recorded as `entaxis-host-interactive-streams`: today standard input is
   read once, to its end. Go needs its own binding of the same four calls.
4. **A direct machine code writer, not planned.** It would take cir/1 and write
   x86-64 without the Go or Rust compiler. The `org` session found no decision,
   gap, milestone or branch for one (2026-12-22). It would be new architecture
   and needs the owner's decision (`adr-0082`).
5. **A screen that reads this model, owners `entaxis-ui` and `spec`.** The
   screen is `spec 0.1` and the model is `systems 2`. The page writer refuses a
   unit that contains a function (`entaxis-ui-web-refuses-a-unit-with-a-function`),
   and the reader for Spec 0.3 screens is not on `main` yet
   (`entaxis-ui-spec-03-line-unmerged`). The first static programs do not need
   this. A screen of a running model does.
6. **`ui-window`, owner `entaxis-ui`.** Elements laid out in pixels with real
   font measures, and a typed list of shapes, text, images and 3D scenes.
7. **A window with a GPU surface, owner proposed `entaxis-host`.** Open a
   window, read keys and pointer, measure text and draw the list of item 6. A
   search of the host's documents found nothing like it.

## Rules

- `ui-terminal` contains no app names and no screen structure (adr-0036).
- An element the terminal cannot show fails the build by name. An image shows
  its text alternative.
- Colour is never the only sign of a state. The output must also read
  correctly without colour.
- Text from a model or tool cannot send control codes to the terminal.
- Raw mode is left on normal exit, on failure and on a termination signal.
- `--print` writes the same screen as plain text.

## Steps

The first version is two Rust programs from one screen: one for the terminal
(steps 1 to 3) and one for a GPU window (step 6). The owner chose this on
2026-12-22. Go follows after that. The work belongs to the owners named above,
and `org` tracks it as `agents-m10`.

1. **Static screen.** Take the screen in `tui/screen`. Generate a Rust program
   that prints it at 80x24 and 40x12.
   Done when its output equals the simulator's and Headless reports the same
   order, roles and labels. Go later prints the same bytes.
2. **Keys and redraw.** Add input, focus, scrolling and resize. Drive it from
   a recorded list of key bytes, with no real terminal.
   Done when one recording gives the same events and frames in the simulator
   and Rust, and later in Go.
3. **Real terminal.** Bind the four terminal calls for Rust, later for Go.
   Decided on 2026-12-22 (`adr-0237`): the generated Rust is linked with
   `entaxis-host`, which gives it the terminal and the window. This is built
   after the stable Spec release.
   Done when the client restores the terminal after exit, failure and SIGTERM.
4. **Replace this client.** Connect the generated program to the local host
   and delete `tui/coding-agent/main.rs`. The host connection is not terminal
   code: it needs a generated client of `runtime/control`, or a small Rust
   binding stays.
   Done when the tests in `runtime/tests/cli/terminal.rs` pass unchanged.
5. **Machine code.** Not planned (missing item 4). Until then the
   native program is the compiled Rust output of step 3.
   Done when a program written without the Go or Rust compiler passes the
   recording of step 2.
6. **Window.** First return the draw list of the screen of step 1 as data. Then
   open a native window that draws it. Then add keys, pointer and one 3D
   component, the swarm board or the event graph.
   Done when the recording of step 2 gives the same actions and model state as
   in the terminal, and the text is drawn with a proportional font.

The draw list and the first window of step 6 depend on step 1 only. No other
step depends on step 5.

## Checks

One screen and one recording run on every target. Compare the event trace,
the final model state and each frame's cells. The web page of the same screen
is compared by order, roles and labels, not by position. The expected results
are `scenario` blocks in Spec.

## Outside this plan

Mouse input, images in the terminal ([the images proposal](images.md)),
Windows, and a terminal version of the website.
