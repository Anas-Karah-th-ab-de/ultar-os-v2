# ultar-images – the picture viewer (03.12.2026)

Crate `apps/ultar-images` (lib `ultar_images` + bin `ultar-images`), app id `images`: the default app
of the kind "photos" (`apps.default.photos`, `Kind::default_app`). Before it, a picture opened from
Files ended at "no app can open it".

## What it does
- Opens the picture Files hands over (`files://<area>/<path>`, `ULTAR_OPEN_URI`): PNG, JPEG, GIF (the
  first picture of an animation), WebP, BMP, ICO.
- Steps through the other pictures of the same folder (sorted without regard to case; hidden files
  and links are not offered): buttons, Left/Right, Page Up/Down.
- Zoom: fitted (never larger than its own pixels), steps from 5 % to 800 %, 100 %; `+`, `-`, `0`, `1`,
  the wheel over the picture. A picture larger than the window is moved by dragging.
- A quarter turn clockwise (`R`). Nothing is written: turning changes the view, not the file.
- Wide: one bar (previous, next, name, "2 of 3", the zoom, turn). Phone (compact): name and count on
  top, the commands in two bars below the picture.
- Reading and decoding run on their own thread; the window shows "Opening the picture…" meanwhile.

## Reused, not rewritten
The decoders are the `image` crate (0.25, MIT/Apache-2.0, pure Rust; already in the lock through the
shell) with `png`, `jpeg`, `gif`, `bmp`, `webp`, `ico`. The window is built from `ultar-ui`
(`PixelArea`, as the camera and the browser do).

## Security
- The app only reads: its manifest asks for the places read-only, without network; on the bus it may
  only call `ocr.read` (policy rule `app.images`, asserted in `ultar-busd/src/policy_tests.rs`).
- The picture and its folder are opened below `$ULTAR_AREAS` one name at a time with
  `openat(O_NOFOLLOW)`; a link (to a file, a folder, or as an area) is never followed, a pipe or device
  is not opened. Every URI is hostile input (`..`, encoded `/`, control characters, other schemes).
- A picture file is hostile input: at most 96 MiB, 16 384 pixels on an edge, 64 megapixels; the size is
  read before anything is decoded; the decoder's memory is bounded; a damaged file gives an error
  (fixed-seed test with 300 damaged PNGs), never a panic.

## Text in the picture (OCR)
"Text" hands the picture shown to the system's text recognition (`ocr.read`, service `ultar-ocrd`,
woken by the call) and marks the lines found on the picture. A click on a line copies it; the text
bar copies everything, or everything as a table (`ReadOutcome::plain()` / `table()`).
- `src/text.rs`: the picture is scaled to at most `MAX_SIDE` on its longer edge and coded as JPEG
  below `MAX_PICTURE`; the factor is kept so that the lines land on the picture as it is shown.
- `src/app_text.rs`: the state (`Off`, `Reading`, `Lines`, `Failed`), the text bar, the outlines
  (they follow zoom, turn and moving), what is copied. The call runs on its own thread (55 s).
- The picture leaves the app only towards `ultar-ocrd`; nothing is stored. Without the service or
  its models the bar says so; without a bus (`--bus` missing) the button is off.
- **Not run:** against the real `ultar-ocrd` and its models; the tests answer with a stand-in.

## Bars (design review 2026-12-03)
`src/app_bar.rs`. The picture is the content, so the bars stay quiet: stepping is a normal button,
zoom and turn have no border, "Text" shows that it is on, and gold is left to "Copy all", the one
main action of the text bar (DESKTOP-SPEC §3/§4). Groups: 4 inside, 12 between. Phone (< 820
points): name, turn and text above the picture; below it the zoom as signs and two large stepping
buttons in thumb reach (before: four buttons in one bar, the German words were cut off).

## Tests (`cargo test -p ultar-images`)
25 (14 + 4 text + 7 window): URIs and names, decoding and hostile files, the view (fit, steps, moving within the picture,
turning, mixing when shown smaller, transparency), the window on a real temporary folder (stepping,
zoom, turn, drag, wheel, keys, what cannot be shown and why, links never followed, the phone layout in
ar/de and the wide one painted with every button inside the window, reading in the background).
Pictures: `ULTAR_IMAGES_SHOTS=<dir>`.

## In the image and the Store
`tools/vm/make-vmware.sh` (programs, app list `images:ultar-images`), `tools/release/build-a30.sh`,
`tools/release/apps.list`. **Not run:** the image build with it, the app on the Ultar kernel or a
device, the start from Files through the real launcher.

## Not there
Animations, SVG, TIFF, HEIC/AVIF, EXIF orientation, printing, "set as background", editing (crop,
turn the file), a slide show, pinch zoom on touch.
