# Images in the native window

[Product map](README.md) · [Coding app](coding.md) · [Terminal UI](terminal.md)

Status: proposal, partly built. Step 1 of the steps below (the draw list with
`Kind::Image` and `Piece::Picture`, and the placeholder box) is built. Steps 2
to 4 are not built. Paths and names are read from the current checkout.

## Goal

Show pictures in the coding window: raster images (PNG, JPEG) and SVG, both
when a reply contains `![alt](path)` and when the user asks for a workspace
file with `/image <path>`. The terminal keeps the text alternative, as the
[terminal plan](terminal.md) requires. The model sees no pixels in either
direction: a picture is for the person at the window.

```text
ENTAXIS  /  code  /  r42
Retry a 503 once. Never retry a 404.

  Coder   proposed p7
  ┌─────────────────────────────────────────┐
  │  [ picture: chart.png ]   640 × 400     │
  └─────────────────────────────────────────┘
  chart.png · PNG · from the workspace

Waiting for evidence    [d] Diff    [i] Inspect
```

## What already exists

- **Window and GPU.** `tui/coding-agent/native/screen/window.rs` is an
  eframe/egui app on wgpu. The `gpu` feature in `runtime/Cargo.toml` already
  enables the `image` crate with the `png` feature.
- **Decode to texture.** `window/emoji.rs` decodes a PNG, premultiplies
  alpha, resizes and uploads a `ColorImage` as a `TextureHandle`, cached in
  egui temp data by (glyph, width). An image block needs the same path with a
  better key.
- **Draw list.** The window builds `Section`s of `Piece`s in
  `paint/document.rs` (`Text`, `Fill`, `Task`, `Copy`, `Mark`, `State`,
  `Toggle`, `RawToggle`) and draws them in `paint/transcript.rs`. A
  `Piece::Picture` fits there, including scrolling and clipping.
- **Markdown.** `screen/markdown.rs` already receives `Tag::Image` but handles
  it as a link, so `![alt](path)` is clickable alt text today. Its `Kind` enum
  is read by the terminal (`markdown.rs`) and the window (`document.rs`).
- **Path rules.** `read_mention` in `tui/coding-agent/native.rs` resolves a
  workspace-relative path: `allowed()` check, canonicalize, must stay under
  the workspace root, `O_NOFOLLOW | O_NONBLOCK`, regular file, one link,
  bounded read.
- **Headless rendering.** `window/gallery.rs` draws the pages to pictures on
  wgpu without a display (`task gpu:gallery`), so an image or SVG frame can be
  checked without a window.

## What would be new

- `Kind::Image { src, alt }` in the markdown builder. The terminal prints the
  alt text and path as text and never asks for a picture.
- `Piece::Picture { rect, texture, title, detail }` in the draw list and its
  paint arm. `texture` is `None` until step 2.
- A loader `window/image.rs` that resolves paths with the mention rules and
  returns pixels or a named failure.
- `/image <path>` as a chat intent in `tui/native/repl.spec`, regenerated with
  `task native:generate:interactive`.
- `resvg` (with `usvg` and `tiny-skia`) under the `gpu` feature for SVG. It is
  not in `runtime/Cargo.lock` today. Enabling the `jpeg` feature of `image`
  uses `zune-jpeg`, which already is in the lockfile. `task test` runs
  `cargo clippy --locked`, so the lockfile update belongs to the change and
  the build needs registry access.

## How it works

### Raster

1. `markdown.rs` turns a complete `Tag::Image` into a block; it never starts a
   load while the tag is still streaming.
2. `document.rs` measures it into the column: width bounded by the transcript
   column, height capped, aspect ratio kept, scaled by `pixels_per_point` so
   zoom stays sharp.
3. `window/image.rs` resolves the path, checks the limits, reads the bytes and
   decodes off the UI thread. A placeholder with the alt text and file name
   stands until the pixels arrive; a failure shows its reason in the same box,
   never an empty gap.
4. The image is premultiplied and uploaded once. The cache key is (canonical
   path, mtime, physical width, height, `pixels_per_point`), bounded to a
   small number of textures, the least recently used freed.

PNG and JPEG in the first version. An animated image shows its first frame or
nothing; GIF and WebP can follow if wanted.

### SVG

SVG is rasterised at the exact physical size it is drawn at, not at a fixed
size, then takes the same premultiplied texture path. Parsing is cached per
(path, mtime); the raster per (parsed drawing, physical width, height).

`resvg` runs no script. The loader turns off referenced files and remote
resources and bounds the viewBox, the requested size and the element count
before rasterising, so a small file cannot ask for a giant allocation. Text in
an SVG uses the system fonts through `fontdb`; a missing font falls back and is
not an error.

## Safety and limits

- The workspace root is the fence, as for `@` mentions: canonical path under
  the root, no symlink, single link, regular file, bounded bytes.
- `http(s)` stays a link that opens the browser, as links do today. The client
  fetches nothing. `data:` URIs are refused in the first version.
- Byte cap (for example 16 MiB), dimension cap (for example 8192 px per side
  and 50 megapixels) checked before decode with the `image` crate's limits;
  the SVG bounds above.
- Decoding runs on a bounded worker, never on the frame thread, with only a
  few loads at once.
- A picture shown to the user is not an input to the model. Markdown from a
  model or tool can name a workspace image, but cannot send its pixels
  anywhere and cannot reach outside the workspace.
- Terminal output does not change: alt text stays the terminal's whole answer,
  and colour or a picture is never the only sign of a state.

## Decisions

- Both ways in: a model reply with `![alt](path)` and `/image <path>`. The
  loader is shared.
- PNG and JPEG first, with SVG through `resvg`. GIF and WebP later.
- `data:` and network URLs are refused.

## Steps

1. **Draw list and placeholder.** Add `Kind::Image`, `Piece::Picture` and the
   layout; render a labelled box with alt text and path. Done when the gallery
   shows the box and the terminal markdown output is unchanged.
2. **Raster loader.** Path resolution, limits, worker decode, cache and
   failure boxes for PNG and JPEG. Done when unit tests cover each refusal and
   a generated PNG renders in a gallery frame.
3. **Ask for an image.** `/image <path>` in the REPL spec and the window; the
   terminal shows the same entry as text. Done when one recorded command gives
   the same chat entry in both clients.
4. **SVG.** `resvg` under the `gpu` feature, rasterised at the drawn size with
   the bounds above. Done when a generated SVG is sharp at 1× and 2× zoom and
   an oversized one is refused without a spike.
5. **Later.** GIF and WebP, drag and drop, opening a path from tool output,
   click to enlarge.

## Checks

- Unit tests for resolution and limits beside the existing mention tests.
- A gallery frame with one PNG and one SVG, checked for expected pixels in the
  drawn rectangle, and one refused file checked for its reason text.
- The existing window and terminal tests unchanged; `task gpu:test` and
  `task gpu:gallery` as the window gate, plus the repository `check`, `test`,
  `build`.

## Outside this proposal

PDF and video, animation, image input to a model, terminal graphics protocols
(Sixel, Kitty) and images from the network. When a generated `ui-window`
replaces this client ([terminal plan](terminal.md), step 6), the loader and
its rules carry over; that plan already lists images in its draw list.
