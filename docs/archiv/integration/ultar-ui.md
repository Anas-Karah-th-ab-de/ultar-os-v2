# ultar-ui – the UI toolkit

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 (line breaking, font packs per script, slant, touch; branch `offen/prod-apps2`, Linux) / 2026-12-05 · checked against `main` 4eee87dd · Evidence: device (every surface of the desktop session on the Beelink is drawn with it, `docs/STAND.md`); Linux (crate tests, snapshots, design conformance)

## Purpose

The one UI toolkit of Ultar OS: design tokens, a software canvas, Arabic-first text, logical (start/end) layout,
widgets, events, accessibility nodes and snapshot tests. Shell, system dialogs, lock screen, installer and every
native app build their surfaces from it; apps name colour roles and tokens, never pixel values. Rules for the look:
`docs/DESKTOP-SPEC.md` §3; boards: `design/boards`.

## Structure

Crate `platform/ultar-ui` (version 0.9.0, `#![forbid(unsafe_code)]`, pure Rust):

```
platform/ultar-ui/
  build.rs            tokens.toml -> OUT_DIR/tokens_gen.rs
  tokens.toml         copy of design/tokens.toml (byte-identical; drift test tests/tokens.rs)
  locales/{ar,en,de}.ftl   ui.role.*, ui.state.*, ui.a11y.joiner
  src/                tokens, color, geom, canvas/, text/, icon/, paint, layout/, widgets/, ui/, event/, snapshot,
                      pack (theme packs, docs/integration/themen.md), session
  tests/              test targets, tests/locales (demo.* keys), tests/snapshots (649 PNG)
```
Dependencies: `ultar-i18n`, `ultar-brand` (path), `rustybuzz 0.20`, `unicode-bidi 0.3`, `ab_glyph_rasterizer 0.1`,
`qrcode 0.14`, `libm`, `png 0.17` (optional, feature `snapshot`, default on); build only: `toml 0.8`. No `-sys`
crate, no C. Fonts are read with `include_bytes!` from the repository's `assets/fonts`
(`src/text/fonts.rs`); `assets/fonts/SOURCES.md` records repository, commit, version, SHA-256 and licence per file.

- Tokens: run tests with `ULTAR_TOKENS=<repo>/design/tokens.toml`; `tests/tokens.rs` fails if the crate's
  `tokens.toml` differs. To update tokens: copy the file, rebuild, re-create snapshots.
- Snapshots: `ULTAR_UPDATE_SNAPSHOTS=1 cargo test --test widget_snapshots --test screen`.
   A mismatch writes `tests/snapshots/failed/<name>.diff.png` and `.actual.png`.
- Without PNG support (production): `default-features = false`.
- `[profile.release.package.ultar-ui] opt-level = 3` in the workspace `Cargo.toml`.

### Public API (summary)

| Module | Items |
|---|---|
| `tokens` | generated: `Space::{S4..S48}`, `TypeSize::{S12..S32}`, `Radius::{Control,Card,Round}` (each `.points()`, `ALL`), `ColorRole` (16 roles, `ALL`, `name()`), `DARK`/`LIGHT: Palette` (`get(role)`), modules `size`, `motion`, `layout`, `shadow`, `typography`; hand-written: `Theme { dark, light }`, `THEME`, `ThemeKind`, `SizeClass::for_width`, `InputMode::min_target()`, `SOURCE` |
| `color`, `geom` | `Color` (`with_alpha`, `mix`, `relative_luminance`, `contrast_ratio`), `Point`, `Size`, `Rect`, `PixelRect` |
| `canvas` | `Canvas::new(w, h, PixelFormat::{Rgba8,Bgrx8})`, `clear`, `fill_rrect`, `stroke_rrect`, `shadow`, `line`, `stroke_polyline`, `fill_mask`, `blit`, `set_clip/clip/reset_clip`, `damage/take_damage`, `pixel`, `to_rgba`, `data`; `Damage` (≤ 16 rects, merges touching ones), `CanvasError` |
| `text` | `TextEngine::{new, with_limits, layout, draw, nominal_glyph, glyph_outline, glyph_cache_stats, layout_cache_stats, clear_caches}` (`glyph_outline` into a `GlyphPath`, since 2026-12-10: the PDF reader writes form values as shapes; the font parser stays inside `ultar-ui`), `TextStyle`, `Overflow::{Clip,Wrap,Ellipsis}`, `TextAlign::{Start,Center,End}`, `TextLayout` (`lines`, `glyphs`, `width`, `height`, `truncated`, `caret_x`, `index_at_x`, `line_offset`, `visual_clusters`), `FontId`, `FontRole`, `Weight`, `isolate()`, `is_bidi_control()`, `missing_families()`, `TextError` |
| `icon` | `IconId` (47 icons, `ALL`, `name`, `path_data`, `mirrored`, `outline`), `path::parse` (M L H V C A Z, absolute/relative, implicit repeats) with `PathError`, `IconCache`, `QuarterTurns` |
| `paint` | `Painter` (logical points + roles → pixels: `fill`, `stroke`, `shadow`, `line`, `spinner`, `layout`, `text`, `icon`, `clip`, `set_opacity`, `hairline`), `PaintEnv { lang, direction, theme, scale }`, `TextSpec`, `Resources` |
| `layout` | `Flex::row()/column()` + `.gap(Space)`, `.padding(Padding)`, `.main(MainAlign)`, `.cross(CrossAlign)`; `Padding { start, end, top, bottom: Option<Space> }`; `Sizing::{AUTO, grow(n), width(pt).with_height(pt)}`; `LogicalRect { start, top, width, height }.resolve(direction, surface_width)`; `distribute()` |
| `widgets` | `Button` (+`ButtonVariant::{Primary,Plain,Quiet,Danger}`, `.icon()`), `IconButton`, `Switch`, `Select`, `Slider`, `TextField`, `Row`, `Card`, `Icon`, `Text`, `Label::{key, key_with, key_count, data}`, `Visual`, `Widget` |
| `ui` | `Ui::new(env, mode, size, translator)`, `add/add_sized/clear/set_root_flex`, `layout`, `paint/paint_all/needs_paint`, `handle(Event) -> Response`, `rect/logical_rect/content_size/size_class`, `set_lang/set_direction/set_theme/set_scale/set_input_mode/set_size/set_background/set_reduce_motion`, `advance_to(ms)/animating`, state: `is_on/set_on`, `value/set_value`, `selected/set_selected/is_open`, `text/set_text`, `set_label`, `set_disabled/is_disabled`, `set_loading`, `set_error/error`, `visual`, `focused/hovered/focus_order`, `a11y_node/a11y_tree`, for a reader outside of the app (`docs/COMPOSITOR.md` §2a): `a11y_in_view/a11y_caret`, `a11y_focus/a11y_press/a11y_show`, `node_from_bits`, `set_picture_text` (lines a picture shows, role `Document`); `NodeId`, `UiError`, `A11yNode { role, name, value, error, state, rect, focusable }.describe(&Translator)`, `Role::name_key()` |
| `event` | `Event::{PointerMove, PointerDown, PointerUp, PointerLeave, TouchDown, TouchMove, TouchUp, TouchCancel, Key, Scroll}`, `Key`, `Modifiers`, `PointerButton`, `Action { node, kind }`, `ActionKind::{Activated, Toggled, Selected, ValueChanged, TextChanged, Submitted, Opened, Closed}`, `Response { consumed, actions }` |
| `snapshot` | `Snapshots::new(dir).catalog(lang, src).input_mode(m).update(b)`, `.assert_snapshot(name, tree, size, lang, theme)`, `.assert_ui(name, &mut ui)`, `.ui(...)`, `render(&mut ui)`, `Image::{from_canvas, encode_png, decode_png, diff}`, `write_atomic`, `SnapshotError` |

#### How an app uses it

```rust
let mut tr = Translator::new(lang);                       // + app catalogs
let mut ui = Ui::new(PaintEnv::new(lang, ThemeKind::Dark), InputMode::Pointer, size, tr)?;
let card = ui.add(ui.root(), Card::new())?;
let row  = ui.add(card, Row::new(Label::key("settings.display.night")).sublabel(Label::key("…")))?;
let night = ui.add(row, Switch::new(Label::key("settings.display.night"), false))?;
// per input event:  for a in ui.handle(event).actions { match (a.node, a.kind) { … } }
// per frame:        ui.advance_to(now_ms); if ui.needs_paint() { ui.paint(&mut canvas); present(canvas.take_damage()) }
```
The `tree` argument of `assert_snapshot` is a closure `FnOnce(&mut Ui) -> Result<(), UiError>` that
builds the tree; the spec signature `assert_snapshot(name, tree, size, lang, theme)` is a method
of `Snapshots` (which holds the directory and catalogs) and returns `Result` instead of panicking.

### Widgets

`src/widgets/`: `Button`, `IconButton`, `Switch`, `Select`, `Slider`, `TextField`, `Row`, `Card`, `Icon`,
`Checkbox`, `RadioGroup`, `Tabs`, `List` / `ListItem`, `SearchField` (a `TextField` in the
tree), `Badge`, `Progress`, `Graph`, `InfoBar`, `EmptyState`, `Scroll`, `Dialog` (`Dialog::new`,
`Dialog::sheet`), `Menu` / `MenuItem` (not nodes: `Ui::open_menu`, `open_context_menu`,
`set_context_menu`), tooltips (`Ui::set_tooltip`), `Tone`, `TextDirection`,
`Card::raised()`.
`TextField::password` (masked, value never in the accessibility tree, shown while its eye
button is held), `TextField::labelled` (label above), `Dialog::panel` + `Ui::open_panel(panel,
anchor)` (anchored, no scrim, a press beside closes it), `Dialog::alert`, `Table` (rows are
data; headers sort: `Sorted(column, ascending)`, `RowActivated`), `Tree` / `TreeItem`
(`Expanded(index, open)`, arrows in reading direction), `HeaderBar`, `List::navigation()`
(sidebar), `Toast` with `Ui::show_toast / hide_toast / toasts` (status, at most 3, without an
action it goes after `motion.toast`, Ctrl+Enter runs the action, Esc closes the newest;
`ToastAction(id)`, `ToastClosed(id)`).
Check box: mixed state, loading and error; list item and slider: loading and error. Radio
groups and tabs have neither (exception written into DESKTOP-SPEC §3).
Further: `Widget::QrCode`, `Widget::Arrangement`, `Widget::Brick` (the shell's and the phone's bricks),
`Widget::DayGrid`, `Thumbnail`.
`Graph` (since 2026-12-25, `widgets/graph.rs`): the last readings of a value, the newest at the end of the line (in
Arabic at the left); `None` is a gap, never a zero. One row rises from the ground line; with `lower` the ground line lies
in the middle and the second row goes down from it, so that the side tells the two apart and not only the colour
(`accent_text`, `info`). `top` writes the end of the scale over the lines where it is not 100 %. For a screen reader it is
an image with a name and a sentence (`value`). A new reading: `Ui::set_history(node, graph)`, nothing is laid out anew.

New `Ui` API: `is_checked/set_checked`, `radio_selected`, `selected/set_selected` (also tabs
and radio), `progress/set_progress`, `history/set_history`, `is_item_selected/set_item_selected/selected_item`,
`scroll_offset/set_scroll_offset/scroll_into_view`, `open_dialog/close_dialog/is_dialog_open/
open_dialog_node/set_default_action/set_cancel_action`, `open_menu/open_context_menu/
set_context_menu/close_menu/menu_owner/menu_position/menu_rect`, `set_tooltip/tooltip/
tooltip_shown`, `next_wake`, `parent`.
New events and actions: `Key::{PageUp, PageDown, Menu}`, secondary button opens context
menus, `ActionKind::{MenuChosen(u32), Scrolled(f32)}`; `Toggled` also from checkboxes,
`Selected` also from tabs, radio groups and selectable lists, `Opened`/`Closed` also from
menus, `Closed` from a dialog the user dismissed.
Accessibility: 14 new `Role`s (`Role::ALL`), `A11yState::selected`,
`A11yNode::description` (tooltip or tone); the open menu contributes `Menu`/`MenuItem` nodes.

The platform must call `Ui::advance_to` at `Ui::next_wake()` (tooltip delay) even when
`animating()` is false, and map Page Up/Down and the menu key (or Shift+F10) to the new keys.

### Input primitives

- `Event::Modifiers`, `Response::modifiers` (Ctrl/Shift with clicks).
- `ActionKind::DoubleActivated` (second click within `motion.double_click`, same node and
  place; rows of tables and trees count too).
- `Button::hold()`: `Pressed`, `Repeated` (after `motion.long_press`, every `motion.repeat`,
  at most 8 per clock step) and `Released` instead of `Activated`.
- `Ui::set_draggable`: `DragStarted`, `Dragged(delta)`, `DragEnded(delta)` beyond
  `size.touch_slop`; the node is then not activated.
- Long press by touch (`motion.long_press`) opens the context menu; the release activates
  nothing.
- **Clock actions:** after `Ui::advance_to`, call `Ui::take_actions()` (repeats, long press,
  toast timeouts); what is not taken comes first in the next `Response`. `Ui::next_wake()`
  includes gestures and toasts.
- `ActionKind::MiddleClicked` (middle press and release over the same node).
- Multi-selection: `List::multi()`, `Table::multi()`; Ctrl+click / Ctrl+Space toggles,
  Shift+click / Shift+arrow selects the range from the anchor; `ActionKind::SelectionChanged`,
  `Ui::selected_rows(id)` (list or table), `Ui::set_selected_rows(table, rows)`; every marked
  row is announced as selected.
- Drops: `Ui::set_drop_target(id, bool)`, `Ui::node_at(pos)` (public now),
  `ActionKind::DragEnded { delta, target }`.
- Changing data in place: `Ui::set_table_rows`, `Ui::set_tree_items`, `Ui::set_select_options`
  (selection, focus and scroll offset kept where they still exist), `Ui::move_child(parent,
  from, to)`, `Ui::remove(id)` (focus moves on, menus, lists, dialogs and gestures inside end;
  removed identifiers answer `UnknownNode` and are never reused, so `MAX_NODES` counts every
  node ever added).
- `List` stays one node per item (for up to a few hundred rows); long data belongs in a
  `Table` (one node, only visible rows painted) – w-m7, written in the `list` module docs.

### Bricks for settings and installer surfaces (tests `tests/w7_gaps.rs`)

- **G1** `RadioGroup::layout(RadioLayout::{List, Cards, CardRow, Tiles})`, `RadioGroup::detail(i, Label)`:
  cards (padding 12, radius 12, 12 apart; chosen: `hover` fill + two-border `accent_text`
  edge, dot 24 with ring 2 + dot 8; others: `surface` + `control_border`), side by side with
  equal widths (`CardRow`, `Tiles`: centred semibold title with a 16-point check when chosen).
  Card heights are measured (second lines wrap). Illustrations of the display-mode tiles
  (`data-illus`) are not part of the icon set: not drawn.
- **G2** `Widget::Arrangement` (`Arrangement::new(name, Vec<ArrangedItem>)`, `.selected(i)`,
  `ArrangedItem::new(name, title, rect).tag(..).caption(..)`, at most 16 items): canvas 144
  high, `ground` with a `line` border, physical left-to-right; click/arrows choose
  (`Selected(i)`), dragging moves the item inside the canvas, snapping within 12 points edge
  to edge, start to start, end to end or centre to centre, and reports the new
  `ActionKind::Arranged(i)` on release; `Ui::arranged_rect(id, i)`.
- **G3** `Card::bar(BarEdge::{Start, End, Top, Bottom})`: `bar` fill, one `line` border on the
  edge (mirrored); **G9** `Card::danger()`: raised fill, two-border `danger` edge, padding 16,
  gap 12, announced as an alert. New `Card::tone: CardTone` field (struct literals need it).
- **G4** `Ui::set_accessible_name(id, Option<Label>)`, `Ui::accessible_name(id)`.
- **G5** `Ui::focus(id)`: focus a shown, enabled, focusable node (after a rebuild); the ring
  shows when the user was on the keyboard.
- **G6** `Flex::wrap()` (new field `Flex::wrap`): a row continues on new lines, the gap between
  children and lines; grow children of a plain row already have basis 0 (equal columns with
  `Sizing::grow(1)`).
- **G7** `RadioGroup::unavailable(i, reason)`, `Select::unavailable(i, reason)`: shown greyed
  with the reason (card: second line; open select: at the row end), announced disabled with
  the reason as description, skipped by the arrow keys, never chosen; `Ui::set_selected` answers
  the new `UiError::OptionUnavailable`.
- **G8** `Widget::QrCode` (`QrCode::new(name, data) -> Result<_, QrCodeError>`, at most 512 bytes,
  error correction M): 96 × 96, dark modules on the light palette's `raised` with a quiet zone
  of four modules in both themes, whole device pixels per module; encoding by the `qrcode`
  crate 0.14 (`default-features = false`, pure Rust, no further dependencies).
- **G10** `Slider::unit(Label)`: the value slot writes the value with the unit ("125%",
  decimals from the step) instead of the share of the range (kept without a unit).
- **G11** = T1 above.
- **G12** `TextField::reveal_outside()` + `Ui::set_password_shown(id, bool)`: no show button in
  the field; the application's icon button beside it toggles (stays shown when the focus moves).
- **G13** a dialog remembers the node it was added to; `Ui::remove` of that node (or an
  ancestor) closes the dialog, ends its modal layer and removes it.

### Bricks of the desktop shell and the phone boards

- `BrickKind::Mark { points }` (brand mark at any size ≥ 16, `IconId::Mark`, docs/BRAND.md),
  `BrickKind::WindowPreview { icon, picture: Option<Rc<Thumbnail>>, card_h }`,
  `BrickKind::WorkspaceCard { minis, chosen, new }` (board Overview); `Picture::Mark` now draws
  `IconId::Mark` (the hand-drawn arcs are gone).
- `Thumbnail::new(width, height, xrgb)` (bytes as the compositor's `WindowThumbnail`),
  `Painter::image(rect, w, h, xrgb)`, `Canvas::draw_scaled(target, w, h, xrgb)` (nearest, opaque).
- `CardTone::Dock` (`Card::dock()`), `CardTone::TopSheet` (`Card::top_sheet()`).
- `DayGrid::choose(part)`.

Phone boards (tests `tests/w8_phone_bricks.rs`, snapshots in `tests/snapshots/phone-bricks/`):
- `RadioLayout::Choices` – compact choices side by side: padding 4 / 12, control radius, check
  mark (16) before the title when chosen, no dot; chosen `hover` fill + two-border `accent_text`
  edge, not chosen transparent + `control_border`; height = lines + padding + two-border edge
  (min 48); widths are equal shares less the edges plus each choice's own edge (CSS border-box
  `flex: 1`, board 170.5 / 168.5). Exhaustive matches over `RadioLayout` need an arm.
- `TextField::end_action(icon, name)` – a 32-point action button inside the field at its end
  edge (12 in); a click reports `ActionKind::Activated` for the field, announced as a button part
  (part 2) with `name`; `Ui::end_action_rect(id)`. `TextField::fill_height()`: the box fills the
  height its node is given (board: 48).
- `Tabs::pills()` – filled pills: label + 2 × 12, 4 apart, chosen on `hover`, no rule, no
  underline.
- `Button::tile()` – icon (24) above the label (12, centred, wrapping), padding 8 / 4; every tile
  reserves the two-border edge so a row stays even (board 104 × 67). `Button::toggled(on)` –
  toggle: on = `hover` + two-border `accent_text` edge, announced `pressed`. New public fields
  `Button::{tile, toggled}` (struct literals need them).

### Further API

- `ListItem::chevron()` and the public field `ListItem::chevron` (struct literals need it).
- `Ui::toast_focus() -> Option<(u32, bool)>` (toast id, `true` = action button).
- `Painter::begin_group(rect, opacity) -> Option<Group>`, `Painter::end_group(Group)`;
  `Canvas::save_backdrop(PixelRect) -> Option<Backdrop>`, `Canvas::fade_to_backdrop(&Backdrop, f32)`.
- `Widget::dims_when_disabled()`; `Widget::can_load()` includes `TextField`;
  `Widget::can_fail()` includes `Button`, `IconButton`, `Switch` (behaviour change: these no
  longer answer `UiError::NotApplicable`).
- Token `motion.toast_action = 10000` (design/tokens.toml and the crate copy).
- `IconId::Mark` (exhaustive matches over `IconId` need an arm).
- Compositor `decor`: `BUTTON` is 32, `BUTTON_GAP` (4) and `BUTTON_ROW`;
  `buttons()` returns 32 × 32 rectangles at y 4, 4 apart and 4 from the end edge; hover fill
  rounded (radius 8).

### Fonts

| Role | Arabic letters | Everything else (Latin, 0–9, symbols) |
|---|---|---|
| `FontRole::Text` | Noto Naskh Arabic 400 / 500 / 700 | Noto Sans 400 / 700 |
| `FontRole::Title` (`TextSpec::title`) | Noto Kufi Arabic 400 / 700 | Noto Sans 400 / 700 |
| `FontRole::Mono` | Noto Sans Arabic 400 / 700 | Noto Sans Mono 400 / 700 |

Weights without a file use the nearest one (500 → 400 except Arabic text, 600 → 700).
Digits 0–9 and Latin punctuation always come from the Latin face, also inside Arabic.
One baseline per style: with Arabic line metrics (`TextStyle::arabic_metrics`, set for
`Lang::Ar`) the line box is centred on the union of the role's Arabic and Latin faces; a
Latin style is unchanged (English snapshots did not move).

All four weights of the text and title roles are real faces (Latin and Arabic 400 / 500 /
600 / 700; mono 400 / 700), unhinted releases. Marks that reach
beyond the line box grow the line (`Line::height`), so vocalised Arabic and Kufi titles are
never clipped. 12-point Arabic is drawn at 500 (`type.small_weight_arabic`).

### Tokens (both the toolkit and `design/boards` read them)

`[type] family_mono_arabic`; `[state] disabled_opacity, hover_overlay, pressed_overlay,
scrim_dark, scrim_light, focus_ring` (generated as `tokens::state::*`). The shadow now reaches
`blur` beside and `offset_y + blur` below, like the CSS `0 12px 32px` of the artboards.
`size.border, row_min, box, scroll_line, touch_slop`; `motion.tooltip_delay, long_press,
repeat, double_click, spinner_period, toast`; `state.focus_ring = "info"` (reason in
DESKTOP-SPEC §3 "Fokusrahmen"), `state.spinner_sweep, busy_segment`;
`type.small_weight_arabic`.
`size.toast_width` (400), `motion.toast_action` (10000).

## Behaviour and limits

### Design decisions

- **Tokens.** `build.rs` parses `tokens.toml` and writes enums/constants; scales are enums
  (`Space::S16`), so a padding, gap or radius outside the scale cannot be written. Light and
  dark must list the same roles or the build fails. `src/color.rs` holds only the type plus
  `TRANSPARENT` and `BLACK` (shadow base; opacity from the shadow tokens).
  Sizes the artboards use but the tokens do not have (36 high controls, 44×24 switch, 13 px
  text) were **not** copied; widgets derive from tokens: control height = target minimum
  (32 / 44), switch 48×24 with a 16 knob, row minimum 48+8, body text 14.
  Hover/pressed of filled colours (primary button, switch track, slider thumb) mix 10 % / 20 %
  of the foreground into the token colour; neutral controls go raised → hover → line.
- **Rasteriser: `ab_glyph_rasterizer` on ttf-parser outlines** (not fontdue, not swash).
  rustybuzz already parses the font with ttf-parser and returns glyph ids; drawing those ids
  from the same `Face` avoids a second font parser with its own glyph numbering (fontdue) and a
  much larger dependency (swash/skrifa/read-fonts). The rasteriser is one small crate with no
  dependencies, exact area coverage, quadratic and cubic outlines. No hinting – fine at 12 px
  and above with 4 horizontal sub-pixel positions.
- **BiDi and data values.** Plain UAX #9 shows `3840 × 2160` inside Arabic as `2160 × 3840`
  and `60 Hz` as `Hz 60` (a test documents this). Therefore `Label::data(..)` and every
  argument of `Label::key_with(..)` are wrapped in first-strong isolates (U+2068/U+2069), as
  the artboards do with `<bdi dir="ltr">`.
- **Direction.** Layout stores `LogicalRect`s (start-relative). `Ui::set_direction` does not
  lay out again; rectangles, icon mirroring, slider/switch direction and arrow keys resolve
  when painting or handling input.
- **Mirrored icons** (spec §4): `chev` (as `ChevronEnd`), `volume`, `spark` (assistant bubble).
  Rotation is applied before mirroring, so the select's downward chevron stays downward.
- **Scale.** All widget geometry is logical points; `PaintEnv::scale` (0.5–8) multiplies at the
  painter, edges are snapped to device pixels.
- **States per widget.** Button ×4, IconButton, Switch: normal, hovered, pressed, focused,
  disabled, loading. Select: those plus error and open. Slider: normal, hovered, pressed,
  focused, disabled. TextField: normal, hovered, pressed (caret placed), focused, disabled,
  error (also filled). Row: normal, disabled. Card: normal, floating. Loading and error are
  refused with `UiError::NotApplicable` where they make no sense.
- **Keyboard.** Tab / Shift+Tab walk the logical order and wrap; arrows move focus (left/right
  mapped by direction, no wrap) unless the widget uses them. Enter/Space activate; select:
  Enter/Space opens, Up/Down/Home/End move, Enter/Space choose, Escape closes; slider: arrows,
  Home/End; text field: characters, Backspace, Delete, arrows, Home/End, Enter = `Submitted`.
  The focus ring shows for keyboard focus only.

### Behaviour and look (boards *States*, *StatesLight*, *Menus*, *Bricks*)

- **Disabled = the whole brick at 0.40** (DESKTOP-SPEC §3): disabled widgets are drawn as one
  group (`Painter::begin_group` / `end_group`), so a border over a fill is no longer dimmed twice.
  `Painter::set_opacity` inside a group is relative to the group.
- **Buttons, selects**: width = label + padding + border on both sides (CSS border-box, as the
  boards); the primary edge is 2 points.
- **Text field**: keyboard focus keeps the `control_border` edge and adds the blue focus ring
  (no gold); pressed / typing after a pointer focus = 2-point `text` edge; error = 2-point
  `danger` edge. New **loading state**: progress ring at the start of the field (typing stays
  possible).
- **Check box loading** keeps the box (and its state) with a `text_muted` ring in it.
- **Focus ring** of switch (48 × target) and slider (whole slide area) surrounds the control.
- **Navigation list items**: two lines (sublabel or error) = `size.row_min` (56) high with the
  hover/press fill and the focus ring (2 points outside) over the whole row; 16-point icons.
  `ListItem::chevron()` shows the forward arrow at the end (pages); with an error the arrow
  becomes the `danger` error icon.
- **Error state for every brick** (boards' error column): `Ui::set_error` also accepts
  buttons (2-point `danger` edge + leading error icon), icon buttons (`danger` edge) and switches
  (`danger` edge around the track). The message is the node's accessible error description.
- **Menus**: panel rows inside border + padding (224 × 146 for the board's file menu); minimum
  width 224 (top level) / 160 (submenu); a submenu opens 4 points beside its parent, its first
  row level with the parent row; the owner of an open drop-down shows the pressed fill and is
  `expanded` in the accessibility tree. A **row of buttons** (`MenuItem::row`, at most
  `MAX_ROW_PARTS` = 8 plain commands; board BrowserMenu "Zoom [−] 100 % [+]"): the item's label at
  the start, the buttons at the end edge in reading order (a sign that fits a square is a framed
  square of the row's height, a longer text a plain button; `MenuItem::sign` is what a button shows,
  its label names it). The pointer lights and chooses the button under it, a click on the row's own
  label chooses nothing; the keys reach the row like any item (first enabled button), ←/→ move
  between its buttons, Enter chooses. Accessibility: the row is a `Group`, each button a
  `MenuItem` (`widgets/menu_row.rs`; 2026-12-21, UI-9).
- **Tabs**: every tab is as wide as its label (at the weight it is drawn) + 2 × 16, from the
  start edge; only a strip that does not fit falls back to equal shares and scrolls.
  Choosing a tab re-measures the strip (the chosen label is semibold).
- **Toasts** (decision of round 5, DESKTOP-SPEC §3, CLICKS.md): without action they close
  after `motion.toast` (4 s); with an action after the new token `motion.toast_action` (10 s),
  paused while the pointer is over the toast or one of its buttons has the keyboard focus.
  Tab past the last control enters the newest toast with an action (action → close → back to
  the first control; Shift+Tab the other way); Enter/Space run the focused button, Esc closes.
  Toast buttons act on **release** over the same button (was: on press). Action button padded
  8, parts 8 apart (board *Bricks*).
- **Icon** `IconId::Mark` (brand mark, not mirrored; docs/ui/ICONS.md).

### Painting and speed

- A dialog with a scrim does not repaint the tree when it opens: the frame that shows it
  paints only the regions that changed, then dims the pixels already in the canvas in one
  pass (rows shared among up to four cores from 2 M pixels on; the part under the opaque
  panel is skipped) and draws the dialog. The backdrop buffer is filled only for a full
  repaint under the dialog, stays allocated between dialogs and follows changes behind the
  dialog by damage rectangles: a spinner behind a dialog repaints its own rectangle
  (0.1 ms at full HD instead of 3.6–4.1 ms).
- Shapes are nine-sliced: rows along the straight sides reuse one coverage row; per-pixel
  coverage is blended in 16-bit vector arithmetic (exact, tested against the scalar formula).
- **Contract:** `Ui::paint` assumes the canvas is the one it painted last (as before);
  with another buffer (double buffering) call `Ui::paint_all`.
- Measured sizes are cached per node and width; `invalidate_node` re-measures one branch.
- Opaque spans are written as 64-byte blocks, hot helpers are `#[inline]` (a build with 16 codegen units and no
  LTO does not lose the vectorised fill). Large dims and large copies share their rows among up to four cores
  (`std::thread::scope`, results identical to one thread); the backdrop buffer is allocated with the first frame of
  a large surface (≥ 2 M pixels, about 33 MB at 4K).
- Budgets (`tests/r3_perf.rs`, `tests/w4_backdrop.rs`): 8 ms PC including 4K at scale 2,
  16 ms phone; one measurement of 200 frames. **Which statistic where:**
  the CI job `.github/workflows/ui-budgets.yml` runs
  `cargo test --release -p ultar-ui --test r3_perf --test w4_backdrop -- --include-ignored --test-threads=1`
  with `ULTAR_PERF_STAT=median` (shared runners are too noisy for single frames); the 99th
  percentile – the figure of plan §3.6 – is asserted without the variable on a quiet machine
  before a release.

### Data in place

- `NodeId` holds a 32-bit generation (slot in the low 16 bits, `u64` inside); removed slots are reused, stale
  handles answer `UnknownNode`, a slot whose generation would wrap is retired. `MAX_NODES` counts live nodes.
- **D2:** `set_table_rows` keeps selection, marks, anchor and keyboard place on the row with
  equal cells (sorting keeps the same files selected); `Ui::set_table_rows_keyed(id, rows,
  keys)` follows stable keys and refuses duplicate keys (`UiError::OptionOutOfRange`).
- **D4–D8:** focus after `remove` continues after the removed branch; a held button that is
  disabled or removed stops and reports `Released`; hover returns when a menu closes;
  `open_menu` / `open_context_menu` refuse an owner that is not shown or not reachable
  (`UiError::WrongWidget`); tab strips scroll with the wheel and keep the neighbour of the
  chosen tab visible, so tapping the last visible tab reveals the next one.
- **D9:** a table gets accessibility nodes (row and cells) only for rows within one view
  height of what is shown plus the selected row ("n of m" keeps the full count): 10 000 × 4
  → 340 nodes, under 1 ms.
- **Marks (DESKTOP-SPEC §3 "Markierungen"):** check mark of menus and option lists in a slot
  at the start edge (toolkit select list moved, board `Menus` back to the start); sidebar
  current-item bar at the end edge (toolkit moved back to the approved board).

### Accessibility

35 roles. `A11yNode` gains `part`, `parent`, `position` (n of m), `labelled_by`, `range`
(min, max, step); `A11yState` gains `mixed` and `level`. Radio options, tabs, open select
options, table headers and rows, tree items, the clear / show button of search and password
fields and toast buttons are nodes. Info and success are `Status`, warning and danger `Alert`.
A dialog whose default action is a danger button opens with the focus on its cancel action.
- 36 roles: `Role::Cell`. A table row speaks all its cells (first as name, the others as
  value, in column order); every cell is a node of its own, `labelled_by` the table and
  `labelled_by_part` its column header.
- `(id, part)` is unique in every state (tested over every gallery state): part bases
  `CELL_PARTS`, `MENU_PARTS` + level × `MENU_LEVEL_PARTS` (the menu node itself has a part
  now), `TOAST_PARTS` (+ 3 per toast).

### Password field

The password is masked again when the hold ends or is interrupted (pointer leaves, field
disabled or cleared, dialog opens, focus moves away). The show-password button is a Tab stop
inside the field (Tab from the text, Shift+Tab from the next widget); Space or Enter shows /
hides it (toggle button, `pressed` announced). `Debug` of a password field prints `<hidden>`.

### Limits

- Limits: glyph cache 2 × 1 MiB, layout cache 2 × 1 MiB, icon masks 512 KiB, damage 16 rects,
  4096 nodes, depth 64, text field 4096 bytes (configurable), 6 visible select options.
- Software path only: no renderer trait, no GPU.
- Text: lines break where UAX #14 allows it (`unicode-linebreak`; Chinese, Japanese and Thai text without spaces,
  after a hyphen, not inside a number or before a closing mark); no hyphenation, no kashida justification; ellipsis
  may cut inside a word; no hinting; italic is a slant (`Painter::text_slanted`, the fonts have no italic faces).
- Other scripts: the font pack of every script found in a text is loaded when it is first shown
  (`font_packs::scripts_of`, `TextEngine::ensure_fonts_for`), not only the one of the language. A script without an
  installed pack shows missing glyphs. Shipped packs since 2026-12-24: symbols and older emoticons (`Zsym`), Thai,
  Han and Kana, Hangul, Hebrew (`sprachpakete.md`). The full emoji set is the pack `Zsye`; none is shipped, and
  glyphs have one colour. What no font can draw is not offered in the shell's character search
  (`font_packs::drawable`).
- Events: one gesture helper for pictures (`src/touch.rs`: one finger pans, two pinch), used by the PDF reader and
  the picture viewer; widgets themselves take no multi-touch.
- Whether the accessibility nodes reach a screen reader: unchecked.
- `Ui` is single-threaded (`Rc`, `RefCell` inside). `Ui::paint` assumes the canvas is the one it painted last.
- Illustrations of the display-mode tiles (`data-illus`) are not part of the icon set: not drawn.
- Arabic toolkit texts were written by an agent, not reviewed by a native speaker.
- Tested on x86_64 only.

## Verification

- `platform/ultar-ui/tests/` (52 entries; 649 snapshot PNGs). Not run again on 2026-12-05. The widget snapshot
  test also fails if two states of one widget render identically or if a reference file is missing or left over.
  Snapshots: `ULTAR_UPDATE_SNAPSHOTS=1 cargo test --test widget_snapshots --test screen`.
What the required proofs are: shaping – `text::tests` (glyph ids differ from the isolated
forms, lam-alef = 1 glyph, joined word narrower, mark has zero advance and a GPOS offset);
BiDi – `isolated_numbers_keep_ltr_order_inside_arabic`, `mixed_arabic_and_latin_runs`;
mirroring – `the_same_tree_is_mirrored_in_rtl`; keyboard – `tests/keyboard.rs`;
contrast and target sizes – `tests/tokens.rs`.
- Design conformance: the toolkit matches the boards *States*, *StatesLight* (all 12 bricks × 7 states incl. the
  error column, dark + light), *Menus* and *Bricks* at ±1 point; the ratchet
`design/conformance/known-differences.txt` is empty and the suite `tools/design-conformance/run.sh`
asserts every item (tests `design_conformance`, `design_conformance_clicks`,
`design_conformance_toasts`, compositor `design_conformance`).
- Frame budgets: CI job `.github/workflows/ui-budgets.yml` (`r3_perf`, `w4_backdrop`, and the job `ab`, which runs
  `tools/ui-bench/ab.sh a5eb384` with the workspace profile and with 16 codegen units). Last recorded medians on
  the shared build machine: full HD dialog opens 2.2–2.5 ms, repaint under a dialog 1.1–1.3 ms, 4K dialog opens
  6.5–7.9 ms, 4K sheet opens 7.0–9.0 ms, phone sheet opens 5.8–7.9 ms, spinner behind a dialog 0.08 ms. Whether the
  GitHub jobs run: unchecked.
- Contrast (WCAG formula, `tests/tokens.rs`): all text/background pairs the toolkit paints are ≥ 4.5:1 in both
  themes; control border and focus ring pairs ≥ 3:1.
- Review: `docs/review/ultar-ui-runde-1.md` (its smaller findings are not all re-checked).

- 2026-12-23 (branch `offen/prod-apps2`, Linux, server1, debug build): `cargo test --locked -p ultar-ui`, with
  `text/tests.rs` (UAX #14) and `tests/font_packs.rs` (a script of another language inside a text). Not seen on a device.

## Open

- see OFFEN-PLAN B6 – Arabic texts to be proofread by the owner.
- see OFFEN-PLAN, section D "Themenpakete-Rest" – `density` needs one place in the toolkit for row heights.
- see OFFEN-PLAN 1.5.

## History

- 2026-11-22/23: first version (tokens, canvas, text, base widgets); wave 3: all token font families, base
  widgets (check box … dialog, menu); waves 4–7: six review rounds (painting speed, input primitives, tables and
  trees, accessibility parts, `NodeId` generations).
- 2026-11-24: design conformance at ±1 point; bricks for settings/installer (G1–G13), the desktop shell and the
  phone boards.
- Later: theme packs (`src/pack.rs`), high contrast.
- 2026-12-23 (OFFEN-PLAN 1.5): line breaking by UAX #14, font packs for every script in a text, slanted text.
