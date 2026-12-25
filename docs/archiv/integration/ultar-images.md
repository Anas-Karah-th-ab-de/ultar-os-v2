# ultar-images – the picture viewer (app id `images`)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (printing; branch `offen/w4-medien`, Linux) / 2026-12-24 (SVG, TIFF; branch `offen/w3-datei`, Linux) / 2026-12-23 (animations, pinch; branch `offen/prod-apps2`, Linux) / 2026-12-21 (FN-9, branch `offen/fn9-dateien` from `main` 93c369e, Linux tests) · 2026-12-10 · checked against `main` 66d11fd0 · Evidence: Linux (2026-12-10: 24 unit and window tests green, text recognition with a stand-in)

## Purpose

Crate `apps/ultar-images` (lib `ultar_images` + bin `ultar-images`), app id `images`: the default app
of the kind "photos" (`apps.default.photos`, `Kind::default_app`). It shows the picture "Files" hands
over, steps through the pictures of the same folder and can have the text in a picture read by the
system's text recognition.

## Structure

- Decoders: the `image` crate (0.25, MIT/Apache-2.0, pure Rust; already in the lock through the
  shell) with `png`, `jpeg`, `gif`, `bmp`, `webp`, `ico`, `tiff`; drawings with `resvg` 0.50 (MIT/Apache-2.0, pure Rust). The window is built from `ultar-ui`
  (`PixelArea`, as the camera and the browser do).
- `src/svg.rs`: drawings, painted once with 2048 pixels on the longer edge (sharp when a small one is made larger).
- `src/decode.rs`, `src/view.rs`, `src/place.rs`, `src/app.rs`: decoding, the view (fit, zoom, turn),
  the way to the file, the window. `src/app_input.rs`: its fingers, keys and pointer.
- `src/text.rs`: the picture is scaled to at most `MAX_SIDE` on its longer edge and coded as JPEG
  below `MAX_PICTURE`; the factor is kept so that the lines land on the picture as it is shown.
- `src/app_text.rs`: the state (`Off`, `Reading`, `Lines`, `Failed`), the text bar, the outlines
  (they follow zoom, turn and moving), what is copied. The call runs on its own thread (55 s).
- The picture leaves the app only towards `ultar-ocrd`; nothing is stored. Without the service or
  its models the bar says so; without a bus (`--bus` missing) the button is off.
- `src/app_bar.rs`: the bars. The picture is the content, so the bars stay quiet: stepping is a normal button,
zoom and turn have no border, "Text" shows that it is on, and gold is left to "Copy all", the one
main action of the text bar (DESKTOP-SPEC §3/§4). Groups: 4 inside, 12 between. Phone (< 820
points): name, turn and text above the picture; below it the zoom as signs and two large stepping
buttons in thumb reach (before: four buttons in one bar, the German words were cut off).
- In the image and the Store: `tools/vm/make-vmware.sh` (programs, app list `images:ultar-images`),
  `tools/release/apps.list`.

## Behaviour and limits

- Opens the picture Files hands over (`files://<area>/<path>`, `ULTAR_OPEN_URI`): PNG, JPEG, GIF, WebP, BMP, ICO,
  TIFF (its first page) and SVG (UTF-8; not `.svgz`). While it runs another picture opens in a second window, a process of
  its own in the same cell (`[open] extra_process`, OFFEN-PLAN 2.7, since 2026-12-24); the app stores nothing the two could spoil.
- Animations (GIF, WebP, APNG) play as often as the file says (`decode::film`; at most 128 MiB of pictures and 2000 of
  them, else the first picture stands); with "less motion" (`accessibility.reduce_motion`) they stand still.
- Touch: one finger moves the picture, two pinch it; the point between the fingers stays between them.
- Steps through the other pictures of the same folder (sorted without regard to case; hidden files
  and links are not offered): buttons, Left/Right, Page Up/Down.
- Zoom: fitted (never larger than its own pixels), steps from 5 % to 800 %, 100 %; `+`, `-`, `0`, `1`,
  the wheel over the picture. A picture larger than the window is moved by dragging.
- A quarter turn clockwise (`R`). Nothing is written: turning changes the view, not the file.
- Wide: one bar (previous, next, name, "2 of 3", the zoom, turn). Phone (compact): name and count on
  top, the commands in two bars below the picture.
- Reading and decoding run on their own thread; the window shows "Opening the picture…" meanwhile.

### Text in the picture (OCR)

"Text" hands the picture shown to the system's text recognition (`ocr.read`, service `ultar-ocrd`,
woken by the call) and marks the lines found on the picture. A click on a line copies it; the text
bar copies everything, or everything as a table (`ReadOutcome::plain()` / `table()`).

### Printing (2026-12-24, OFFEN-PLAN 11.20)

"More" › "Print" and Ctrl+P (`app_print.rs`, `paper.rs`) print the picture as it is turned in the window, an
animation with the picture shown: one A4 page, upright or lying as the picture is, as large as the page allows and
never larger than 96 pixels per inch; what shines through is white. The dialog is the shared one
(`apps/ultar-printing`, `ultar-print.md`).

### Security

- The app only reads: its manifest asks for the places read-only, without network; on the bus it may
  only call `ocr.read` and `print.*` (policy rule `app.images`, asserted in `ultar-busd/src/policy_tests.rs` and
  `policy_documents_tests.rs`).
- The picture and its folder are opened below `$ULTAR_AREAS` one name at a time with
  `openat(O_NOFOLLOW)`; a link (to a file, a folder, or as an area) is never followed, a pipe or device
  is not opened. Every URI is hostile input (`..`, encoded `/`, control characters, other schemes).
- A picture file is hostile input: at most 96 MiB, 16 384 pixels on an edge, 64 megapixels; the size is
  read before anything is decoded; the decoder's memory is bounded; a damaged file gives an error
  (fixed-seed test with 300 damaged PNGs), never a panic.

- A drawing reaches nothing outside itself: no address and no other file is opened, whatever it names (test); pictures
  inside it only up to 16 megapixels, no drawing inside a drawing. At most 16 MiB and 256 levels deep, read on a thread
  with a stack of its own; a reference that multiplies itself ends with an error. Its text is set in the system's fonts.

### Not there

HEIC/AVIF, "set as background", editing (crop, turn the file), a slide show.

## Verification

- 2026-12-21 (OFFEN 9.12): the EXIF orientation (JPEG, PNG `eXIf`, WebP) turns the picture when it is decoded (`decode.rs`); the file is not changed. Test `a_camera_picture_is_turned_by_its_exif_orientation` (orientations 0, 1, 3, 6, 8 and an invalid 99 on a JPEG made in the test); crate green.

- `cargo test --locked -p ultar-images`: 24 tests, green on 2026-12-10 at 66d11fd0 (13 unit, 4 in `tests/text.rs`,
  7 in `tests/window.rs`): URIs and names, decoding and hostile files, the view (fit, steps, moving within the picture,
turning, mixing when shown smaller, transparency), the window on a real temporary folder (stepping,
zoom, turn, drag, wheel, keys, what cannot be shown and why, links never followed, the phone layout in
ar/de and the wide one painted with every button inside the window, reading in the background).
Pictures: `ULTAR_IMAGES_SHOTS=<dir>`.
- Not run: against the real `ultar-ocrd` and its models (the tests answer with a stand-in); the image
  build with the app; the app on the Ultar kernel or a device; the start from Files through the real
  launcher.

- 2026-12-23 (branch `offen/prod-apps2`, Linux, server1): `tests/window.rs`
  `an_animation_plays_and_stands_still_when_asked_to`, `two_fingers_zoom_around_the_point_between_them_and_one_moves`,
  `decode.rs` (limits, damaged files). Not on a touch screen.

## Open

- see OFFEN-PLAN 9.7a – start `images` on the device (open a picture, read its text).
- see OFFEN-PLAN 5.2b – "Text scannen": what exists in the viewer and what is missing elsewhere.
- see OFFEN-PLAN 9.12.
