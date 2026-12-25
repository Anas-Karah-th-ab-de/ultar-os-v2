# ultar-files – the Files app (and the desktop icons)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (`--select`, large RAR dictionaries; branch `offen/w4-dateien`, Linux) · 2026-12-24 (RAR frames in pieces, "Show in folder"; branch `offen/w3-datei`, Linux) · 2026-12-23 ("Send to…" from a desktop icon, 6.1d; branch `offen/prod-hlf2`, Linux tests) · 2026-12-23 (RAR on the Ultar kernel, damaged archives, branch `offen/prod-datei`, QEMU/KVM and Linux) · 2026-12-22 (UI-10, separated areas, shares, paired devices as places, branch `offen/ui10-bereiche`, Linux tests in the cloud container) · 2026-12-21 (UI-9, approved boards, branch `offen/ui9-dateien-tafeln`, Linux tests on the builder) · 2026-12-21 (FN-9, branch `offen/fn9-dateien` from `main` 93c369e, Linux tests) · 2026-12-17 (content search through `grep-searcher`, GH-1, branch `claude/project-thread-4a93zy`) · 2026-12-16 · checked against `main` 9b106c4a · Evidence: Linux (2026-12-16: whole crate green, RAR through `ultar-unrar` with part sets included, tabs, two sides and the look by Space driven by keys and clicks; window pictures headless, no device; `ultar-unrar` not run under the Ultar kernel)

## Purpose

The file manager of the system (app id `files`): a window on the person's places and drives, the
desktop icons, the system's picker of files and folders, archives, formatting a removable drive, and
the entry for packages of other systems. Boards *Main* and *DesktopTop*, CLICKS `files.*` and
`desk.icon`.

## Structure

- Crate `apps/ultar-files` (lib `ultar_files` + bins `ultar-files` and `ultar-unrar`, the RAR unpacker
  in a process of its own, see "RAR" below): `model.rs`, `action.rs`, `update.rs`, `panes.rs` (tabs, two
  sides), `glance.rs` (the look by Space),
  `update_jobs.rs`, `jobs.rs`, `app.rs`, `app_effects.rs`, `view/`, `uri.rs`, `pick.rs` (the picker),
  `foreign.rs` (packages of other systems: `foreign.inspect`, `foreign.install`, see
  `docs/integration/ultar-foreign.md`), `service.rs`, `service/bus.rs`, `fs/` (`area.rs`, `safe.rs`,
  `name.rs`, `copy.rs`, `archive.rs`, `archive_more.rs`, `rar.rs`), `unrar_wire.rs` (frames between Files
  and `ultar-unrar`).
- Manifest `apps/ultar-files/ultar-app.toml`: `[open] schemes = ["trash", "file", "files"]`,
  `multi_window = true`; files `home`, `documents`, `downloads`, `media:pictures`, `media:music`,
  `media:videos`, `desktop`, `trash`, `removable` (all `rw`); no network; 384 MB for the cell (the app
  about 60, the rest for `ultar-unrar`; 60 MB before 2026-12-16).
- Package: `prepare-payload.sh` puts `ultar-unrar` beside `ultar-files` and the MIT licence of its decoder
  (`licenses/rarchive-MIT.txt`) under `assets/licenses/`.
- Bus rule `app.files` (`rootfs/etc/ultar/bus-policy.toml`): call `launcher.start`, `launcher.list`,
  `launcher.resolve`, `volumes.eject`, `volumes.format`, `foreign.inspect`, `foreign.install`; subscribe
  `volumes.state`, `foreign.progress`; publish `files.picked`; a second rule for "Send to device"
  (the paired devices, `launcher.file_ticket`, `mesh.send_file`).
- The default app of a file is the launcher's answer (`launcher.resolve`; `Kind::default_app` and
  `system_app_of_uri` in `system/core/ultar-bus/src/messages/launcher.rs`).
- The launcher binds each granted area at `/areas/<name>` in the cell and sets `ULTAR_AREAS`.
- **Desktop surface**: `--desktop` uses `Role::Background`, which needs `Rights::SHELL`. Least
  privilege would be a right for the background only; the session starts `ultar-files --desktop`
  with `ui.shell`. The shell (`ultar-desktop`) must not open its own background on the desktop shape.
  (How the session starts it today: unchecked at 4eee87dd.)

### What it uses outside the crate

- `platform/ultar-ui`: `ListItem::tile()` / `ListItem::thumbnail()` (new public fields
  `tile`, `thumbnail` – struct literals need them), `widgets::Thumbnail`, `TILE_WIDTH`,
  `Canvas::draw_rgba`, `Painter::image`. Tile = board file tile (104 wide, 48 box, 12 caption,
  selected = hover + control_border), selection/keyboard/menus/drag of the list items.
- `platform/ultar-surface` `UiWindow`: `take_unhandled_keys()` (keys the tree did not use:
  app shortcuts), `last_input_was_key()` (Enter vs click on an item), `set_shortcuts(filter)`
  (Alt+arrows reach the app before the tree moves focus with them).
- `design/conformance/coverage.toml` entries of `files.*`/`desk.icon`;
  `tools/design-conformance/run.sh` runs the app's conformance and click tests.

## Behaviour and limits

- **Window** (`ultar-files [URI]`): sidebar (Home, Documents, Downloads, Pictures, Music, Videos;
  mounted drives with eject; Trash), folder toolbar (back, forward, title, item count, search,
  new folder / empty trash, grid–list), items as tiles (board) or as a sortable table, job bar
  with progress and Stop, dialogs (rename, empty trash, delete permanently, properties,
  name conflict, drive busy, failure with a plain hint), toast with Undo.
- **Desktop** (`ultar-files --desktop`): `Role::Background` surface with the desktop icons
  (home, each mounted drive, then the items of the `desktop` area). Double click / Enter opens
  them in a Files window via `launcher.start`; menu Open, Rename, Move to trash, Properties
  (+ Eject on a drive).
- **Content search** (`src/fs/search.rs`, since 2026-12-17): the search also looks inside files through
  `grep-searcher` =0.1.18 / `grep-matcher` =0.1.10 from ripgrep (MIT/Unlicense), line by line with the same
  Arabic normalisation as the name search (vowel marks, letter forms); files up to 16 MiB (before: 1 MiB), lines
  up to 4 MiB, a byte-order mark is read, a file with a NUL byte counts as binary and is skipped.
- **Compact** (logical width ≤ `layout.compact_max`): no sidebar; a places button opens a menu.

### Files as the picker

Started with a request in its URI (`files://…?pick=file|folder&ticket=…`) the window is the
system's picker of a file or folder: bar with Cancel and Choose, no trash, nothing is opened or
installed, one answer on `files.picked`. See `docs/integration/file-picker.md`.

### Archives

Opening a `.zip`, `.tar`, `.tar.gz` or `.tgz` (double click, Enter, menu "Extract here") unpacks it
into a new folder beside it, named like the archive (a taken name gets a number); the folder is
selected and the toast offers Undo (the folder goes to the trash, the archive stays). "Compress to
zip" in the item menu packs the selection into `<item>.zip` or `<folder>.zip` (part file, fsync,
rename). Both are jobs with progress and Stop.

The readers are the crates the office apps and `ultar-foreign` already use (`zip` 2, `tar` 0.4,
`flate2` with the Rust backend); **what is written is written by Files' own checked walk**, never by
the crates' unpackers. An archive is hostile input: every entry path is split and walked one checked
name at a time below the new folder (`..`, control characters, names Files would not make and paths
deeper than 32 refuse the entry; a leading `/` only roots it in the new folder); symbolic and hard
links, devices and pipes are never created; files are made `0644`, never executable; at most 200 000
entries and 64 GiB unpacked; a file that fails or a cancel leaves no half file; an archive that cannot
be read at all leaves no folder. Entries left out are counted in the failure dialog. Packing leaves
links out (they could point anywhere).

`src/fs/archive_more.rs`: `.tar.xz`/`.txz` (`lzma-rust2`), `.tar.zst`/`.tzst` (`ruzstd`),
`.tar.bz2`/`.tbz2`/`.tbz` (`bzip2` on `libbz2-rs-sys`, pure Rust; 04.12.2026), `.7z`
(`sevenz-rust2`, LZMA/LZMA2; decoder memory bounded at 192 MiB) unpack by the same rules as zip and tar
(checked names, no links, bounds on entries and bytes). **"Show contents"** (menu of one archive,
`Command::Peek` → `Effect::Peek` → `Dialog::Contents`) lists up to 2000 entries without writing
anything: zip and 7z from their table, a packed tar by reading at most 256 MiB of it; control
characters of a name never reach the screen.

"Extract" on a zip (AES or the old ZipCrypto) or 7z (AES) archive that is locked
(`archive_more::locked`) opens a password dialog first (`Dialog::Password`, masked field), then
`JobKind::Unlock`. A wrong password unpacks nothing and leaves no folder behind. The password lives
in the job only; it is not stored.

### RAR (2026-12-16)

`.rar` (RAR 1.5 to 7: LZ, PPMd, the standard filters, AES-128/AES-256, encrypted names) unpacks, shows
its contents and asks for its password like zip and 7z. The decoder is `rarchive` 0.1.2 (MIT, pinned
`=0.1.2`), the archive engine of rustyfiles (github.com/gelenmedya/rustyfiles); by its own notes
(`docs/research.md` of rarchive) it was written without the UnRAR source, from the RARLAB technote, `rars`
(Apache-2.0), libarchive (BSD-2) and compcol (MIT) – so the unrar licence question (B7) does not arise, and
Files uses only decompression anyway. rarchive has `unsafe` in its inner loops (about 30 places: unchecked
indexing, raw copies of matches) and reads hostile input, so **it never runs inside Files**:

- `src/fs/rar.rs` opens the archive itself (below a granted area, `O_NOFOLLOW`), starts
  `ultar-unrar extract|list` beside its own program with that descriptor as standard input, an empty
  environment, `/` as working folder, standard error closed, and one end of a socket pair as standard output.
  It writes the password (if any) on the socket and reads frames (`unrar_wire.rs`: entry, data ≤ 1 MiB,
  end, failure, done; a name ≤ 4096 bytes; anything else ends the run).
- `src/bin/ultar-unrar.rs` limits itself before it reads a byte: `no_new_privs` (else it stops), every
  Ultar right dropped, the system call filter of `ultar_sys::seccomp` (else it stops), `RLIMIT_CORE` 0,
  address space 2 GiB, 4096 descriptors, working folder `/`. It opens nothing but its own standard input again (or the parts of a set, below)
  (`ultar_sys::own_descriptor_path(0)`), reads only archives that start with the RAR signature (zip and 7z
  keep their own readers in Files), refuses an entry whose dictionary is larger than 256 MiB before decoding,
  and writes no file: names and bytes go over the socket.
- Files treats every frame as hostile: the names go through `archive::parts_of` (no `..`, no root, checked
  names; a `\` is a separator, so `..\x` is refused too), links are reported and never made, the bounds of
  `archive.rs` (200,000 entries, 64 GiB) hold, a file that fails (checksum, a stop of the program) is
  removed, and a program silent for 60 s or a cancel ends it (`kill` + `wait` when the run is dropped).
- A frame may arrive in pieces with any pause between them (`rar::Waiting`, 2026-12-24). Before, a pause of a quarter of a
  second inside a frame – a busy computer – lost what had been read of it, and a sound archive counted as damaged.
- On the Ultar kernel (QEMU/KVM, 2026-12-23, `apps-funktion.sh` part `funktion`, step `rar`): started from Files' cell,
  a PPMd archive unpacked byte for byte (SHA-256), no process left; a cut archive is said to be damaged and leaves no
  piece of a file. An archive that breaks off (any kind) says "The archive is damaged …" and no longer "A trash record
  is damaged" together with "was extracted" (`FsError::BadArchive`, `update_jobs.rs`); what was whole stays, Undo
  takes it away.
- Part sets (`name.part1.rar` …, or `name.rar` with `name.r00` …; `src/fs/rar_set.rs`): the decoder finds
  the parts by name beside the one it opens. Files first checks that every part of the set there is a plain
  file (a link anywhere in the set: the program gets only the one descriptor, the set reads as damaged),
  then sends the folder as an open descriptor with the first byte on the socket (`SCM_RIGHTS`,
  `ultar_sys::fdpass`) and the chosen part's name; the program checks that name (no `/`, ending `.rar` or
  `.rNN`) and opens the parts from that folder, made its working folder (`ultar_sys::enter_folder`; until 2026-12-24
  below `/proc/self/fd/<folder>/`, which the Ultar kernel does not walk: every set was "damaged" there; a set of three unpacked in QEMU/KVM 2026-12-24, step `rar`). Any part can be chosen; the set unpacks
  into one folder named without `.partN` (`Film.part2.rar` → `Film`). 4096 descriptors for the program
  (each part, once per reader thread). A `.r00` itself is not offered as an archive (choose `name.rar`).
- Not yet: the Ultar kernel's own limits for the program (rlimits are ignored there so far; the dictionary
  bound holds).

Not there: taking one file out of an archive, packing as tar, a message that says "wrong password" rather
than "could not be unpacked", locked archives in "Show contents" when the list itself is locked.

### Send to device, `--select`

- "Send to device": the context menu of one selected plain file has "Send to device ▸" with the paired,
  connected devices as its submenu (`view/items.rs` `send_entry`, `update.rs` `send_to_device`,
  `Effect::SendToDevice`); no device, several items, a folder: no entry. The item menus follow the
  selection (`app/selection.rs` `sync_menus`): before 2026-12-10 they kept the selection of the last
  build, so the menu of a file just clicked lacked "Install", "Extract" and "Show contents". Tests:
  `tests/send.rs` (5, one through click, secondary click and the keys of the open menu),
  `tests/foreign.rs` `the_menu_of_a_package_just_clicked_offers_install` (Linux 2026-12-10). The entry follows
  the board ExplorerSendTo (2026-12-21).
- From a desktop icon (2026-12-23, OFFEN-PLAN 6.1d): "Send to…" in the shell's menu (`desk_items.rs`, shown while there
  is a drive or a paired device that takes files) opens `files://desktop/<name>?action=send`. Files selects the item
  and opens the targets as a menu; the address itself sends nothing, the person chooses (`tests/send.rs`).
- `ultar-files --select <file>` (2026-12-24) and the address `files://<area>/…?action=show` open the file's folder with the
  file selected and scrolled into view (`uri.rs` `show`, `app/selection.rs` `reveal_selected`); a file that is gone is said
  (`files.notice.gone`), a path outside the areas is a wrong call. Apps in a cell cannot start another program: they ask
  `launcher.show_file` (`file-picker.md`). Tests: `tests/show.rs`.

### Tabs, two sides, the look by Space (2026-12-16, after rustyfiles)

Layout and handling follow rustyfiles (github.com/gelenmedya/rustyfiles, MIT), built only from `ultar-ui`
parts in the design system (no code or picture of rustyfiles is used):

- **Tabs** (`src/panes.rs`, `view/sides.rs`): the strip appears above the toolbar once there are two tabs (as
  the browser's: chip, close ×, "+"); one tab shows the board's window unchanged. Ctrl+T new tab (same
  folder), Ctrl+W close, Ctrl+Shift+T reopen (16 kept), Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+PageDown/PageUp,
  a middle click on a folder or "Open in new tab" in its menu. At most 32 tabs per side; a tab behind
  keeps folder, selection, view and history, but no items (listed again when it comes to the front).
- **Two sides** (Ctrl+Shift+D or the toolbar button, not on phones, not in a picker, in a narrow window only
  by key): a second folder beside the first, each side with a head and its own tabs. F6 brings the other
  side to the front (the sides keep their places; in Arabic the start edge is right), a click on the other
  side does the same with that item chosen, Shift+F5 copies and Shift+F6 moves the selection into the other
  side's folder (the usual job: conflicts ask, undo works). The other side is listed again with every
  reload of the front.
- **Address bar**: the area, at most two folders above (a deeper path starts with "…") and the folder
  shown; each part above is a button. Narrow windows and phones show only the folder.
- **Look by Space** (`src/glance.rs`, `view/glance.rs`): Space on a tile or row looks at the item instead of
  opening it (Enter and double click still open; the toolkit's `Ui::last_key` tells Space from Enter): a
  picture fitted into the dialog (PNG/JPEG, the thumbnail limits: 16 MiB file, 8192 px edge, 24 MP), the
  first 120 lines of a text (at most 16 KiB read; NUL or bad UTF-8 = no text; control characters shown as
  �), what an archive holds (RAR through `ultar-unrar`), how many folders and files a folder holds, else the
  facts (kind, size, date, place, rights). Arrows go to the next or previous item, Space or Esc closes.
  "Quick look" is also in the item menu.

### Shortcuts

Ctrl+C/X/V copy/cut/paste, Ctrl+Z undo, Ctrl+A select all, Ctrl+Shift+N new folder, Delete
to trash (in the trash: delete permanently, asks), Alt+Left/Right back/forward, Alt+Up and
Backspace parent folder, Ctrl+1/2 grid/list, Esc clears the search, else the selection.
Tabs, sides and the look: see above. Ctrl+1/2 switch the view at once since 2026-12-16 (before,
the tree was built again only at the next click or key that changed something else).
Drag an item onto a folder tile or a sidebar place: move; onto Trash: to the trash.

### Security (cell)

- The app sees only `/areas/<name>` (`ULTAR_AREAS`): `home`, `documents`, `downloads`,
  `media-pictures`, `media-music`, `media-videos`, `desktop`, `trash`, `removable/<drive>`.
  `fs::Fs` opens each area once and walks every path one name at a time with
  `openat(O_NOFOLLOW|O_DIRECTORY)`; a symbolic link is shown as an item but never followed
  (walk, open, copy = copied as link, delete = the link only). An area that is itself a link is
  not granted. Names are checked (`/`, NUL, control characters, `.`/`..`, 255 bytes).
- Every URI (`ULTAR_OPEN_URI`, `files://`, `trash:///`, drive `file://` URIs) is parsed as
  hostile input (`uri.rs`, tests with traversal, encoded `/`, unknown areas, control chars).
- Trash records (`trash/info/*.trashinfo`, area-relative `Path=`) are size-limited and fully
  checked; a fixed-seed fuzz test feeds random records. Thumbnails: PNG (`png` 0.17) and JPEG
  (`zune-jpeg` 0.5), file ≤ 16 MiB, edge ≤ 8192, ≤ 24 MP, decoder limits set, box-filtered to
  96 px, decoded on a worker thread; fuzzed with mutated pictures.
- Copies are written as `.<name>.part` + rename; cancel removes the part file. A file that replaces
  another is flushed (`fsync`) before the rename; under the Ultar kernel every file is (there the flush is
  the store itself and the only way to learn that it failed). Under Linux new files are not flushed one by
  one: the job flushes the file system once at its end (`syncfs`), and a move flushes before it deletes the
  source (2026-12-16; 5,000 files of 2 kB: 1.23 s before, 0.22 s after, Linux, release build). After the
  one walk to the target folder, create, mode (`fchmod`) and rename happen relative to that open folder;
  the copy buffer is made once per job.
- Reading a folder again keeps the pictures of unchanged items by a lookup by name (2026-12-16; before,
  one search of the old list per item: 4.5 s for a folder of 50,000 files, release build; listing it takes
  about 50 ms).

### Known differences from the boards

Taken over from the app's first round (base 7744e78); not checked again one by one at 4eee87dd.

- `files.back`/`files.forward`: in the app's toolbar, not in the title bar (no client header
  protocol in the compositor) → coverage `different`.
- `files.eject`: "Eject anyway" and naming the app that holds files need a force flag and the
  holder in `volumes.eject` → `different`.
- `files.item`: Space looks at the item (since 2026-12-16; the board has no picture of the look). F2
  renames.
- New folder: the name is not *selected* in the field (toolkit text fields have no selection).
- Drag to other windows/the bar's trash: no cross-surface drag protocol in the compositor.
- Desktop icons on DesktopTop start 24 below the screen top, not below the top panel (the
  background surface does not know the panel height).
- Tabs, two sides, the address bar and the look (2026-12-16) have no board yet (9.3); they use the
  browser's tab chips and the toolkit's dialog. Network places, multi-rename, permission editing
  (DESKTOP-SPEC §9) are not there. Trash on
  removable drives: items are copied into the user's trash.
- Snapshot reference images are not committed;
  `screens.rs` checks paint, mirroring and names, and writes pictures on request.

### The Explorer boards (UI-9, 2026-12-21)

Built after the boards `ExplorerStart`, `ExplorerDevice`, `ExplorerTwoSides`, `ExplorerSendTo`,
`CompactExplorer`, `ArchivePeek` and `ArchivePassword` (approved by the owner 2026-12-21,
`design/boards/b12.py`):

- **Pages besides a folder** (`overview.rs`, `view/overview.rs`, `app/pages.rs`): "Start" with pinned
  folders and recently opened files, kept per person in `home/.ultar-files-start` (lines
  `pin\t<place>` / `recent\t<seconds>\t<place>`, places as `Loc::encode`, at most 12 pins and 20
  files, a line that does not read is dropped; `start.rs`); "This device" with one tile per storage
  (the home area's file system and every drive, usage by `fstatvfs`, Eject for removable drives);
  the hits of "search everywhere" (by name through every place and drive, breadth first, links not
  followed, at most 200 hits, 20,000 items looked at, depth 12). Both entries stand in the sidebar
  below the places, drives and trash, so the rows of the boards `Main`/`DesktopTop` stay where they
  are (checked by `tests/design_conformance.rs`); on a phone "Start" is a toolbar button and shows
  the storages first.
- **Toolbar** from 1100 points wide (`TOOLBAR_WIDE`): the search scope "Here/Everywhere" and the
  preview pane at the end side (kind, size, date, place of the one selected item, "Open"). The
  "two sides" button has the icon `split`; the head of the other side has "Activate".
- **"Send to ▸"** (`update_pages.rs`, `view/items.rs` `send_entry`): the removable drives other than
  the one shown (the selection is copied there, a job with Undo) and the paired devices that keep
  files (every selected file is offered, and every file in a selected folder – at most 1000, 16
  levels deep, links never followed, `app_effects.rs` `files_in`; the mesh takes files). A paired
  device that is not connected now (`mesh.state` `reachable` false) is greyed out and gets nothing.
- **Archives:** every file of "Show contents" has "Extract": the window turns into the folder
  choice of the system picker at the archive's folder (Files' own picker mode, `pick.rs` `Local`),
  and the file lands in the folder chosen under a free name (`extract_one_into`);
  "Extract all" unpacks into a new folder; a locked archive asks for its password first, a wrong
  one keeps the question open with "Wrong password" under the field (`Dialog::Password(archive,
  entry, wrong)`).
- **"Show in folder"** in the menu of a recently used file (`files.recent`, 2026-12-24): its folder with the file selected.
- **"Pin to Start"/"Unpin"** in the menu of one folder (`Command::Pin`, `Effect::TogglePin`).

### Separated areas, shares, paired devices (UI-10, 2026-12-22; OFFEN-PLAN 9.5, 9.6c, B34)

Built after the approved boards `ExplorerStart` and `ExplorerDevice` (`files.area`,
`files.area.all`, `files.shared`, `files.peer`); state and clicks in `outer.rs`, the work with the
services in `app/outer.rs`, the trees in `view/outer.rs`, the port in `service/places.rs`
(`PlacesPort`, `BusPlaces`, `FakePlaces`). The safe design of B34 holds: Files reaches nothing of
another app or device itself.

- **Places:** `AreaId::Separate(<app id>)` (the data of a Store app or an app from another system)
  and `AreaId::Peer(<device id>)` (what a paired device shares). Both are read-only places:
  folders open in the window like any other, crumbs and history included; rename, trash, new
  folder, cut, dragging and the folder menu (except "Select all") do nothing there.
- **Sidebar:** below "Start"/"This device" one row per separated area (icon by kind: `package`,
  `windows`, `android`, `cells`), "Shared folders", one row per paired device that keeps files –
  a device not connected now is greyed out. Not in a picker.
- **"This device":** the section "Separated areas" with one tile per area (kind · "Files of the
  app"/"All data") and the switch "Show all data". Switched on, Files asks the launcher
  (`launcher.place_unlock`); the launcher asks an administrator in the system dialog and opens
  all data for this window's app for 600 s – until then the switch is disabled with "Waiting for
  an administrator". Refused or cancelled: it stays off with a notice. Off: `launcher.place_lock`.
- **Reading an area:** each folder is listed by the broker (`launcher.place_list`); without "all"
  no hidden name appears. "Open" copies the file into the downloads (a free name) and opens the
  copy with its default app; Copy here and Paste in a folder of the person copies files and
  folders out (`Want::Import`): every file is opened by the broker (`launcher.place_open`, one
  read-only descriptor each), folders are made here, then the bytes are copied on a thread of
  their own; at most 256 files per paste, links and other items left out, copies `0644`/`0755`.
  The notice says how many files came across.
- **Shares:** "Share with ▸" in the menu of one file or folder of the person's own areas (not the
  trash, a drive, an outer place, a picker) lists the separated areas' apps and the paired
  devices; the choice goes to `launcher.share_add` (in the background: a folder for an app from
  another system waits for an administrator). The page "Shared folders" lists every share
  (`launcher.share_list`) with the target's name; a click shows the shared item in its folder,
  the close button ends the share (`launcher.share_remove`).
- **Paired device:** its folder lists what that device shares with this one (`mesh.peer_list`,
  waits at most 8 s); opening a file asks for it (`mesh.peer_fetch`): it arrives in the folder for
  received files and is opened there (notice "is being fetched").

## Verification

- 2026-12-22 (UI-10, OFFEN 9.5, 9.6c): `tests/outer.rs` (4: `files.area` lists only the files of the app and copies out by Open and by Copy/Paste, the area stays read-only; `files.area.all` only after the administrator, off again, refused with a notice; `files.shared` makes a share for an app and a device, lists, ends one and shows the shared item; `files.peer` lists a paired device's shares, fetches a file, a device not connected does nothing) against `FakePlaces`; the whole crate green, Linux, cloud container. The broker and mesh sides: `ultar-launcher.md`, `ultar-mesh.md`.
- 2026-12-21 (OFFEN 9.8b): `fs::archive::extract_one` (`fs/archive_one.rs`) takes one listed file out of a zip, tar (all packings), 7z or rar archive beside the archive under a free name and writes nothing else; a wrong password is `FsError::WrongPassword` (`files.error.wrong_password`, ar/en/de) instead of a damaged archive. Packing moved to `fs/archive_pack.rs` unchanged. Tests: `tests/archive_more.rs` `a_wrong_password_is_named_as_such`, `one_file_is_taken_out_beside_the_archive_and_nothing_else`, `one_file_of_a_7z_and_of_a_locked_archive_is_taken_out`, `tests/rar.rs` `one_file_of_a_rar_is_taken_out_beside_it` and the wrong-password check in `a_locked_rar_opens_only_with_the_right_password`; whole crate green. The dialog has no button for it yet (no board, OFFEN 9.3).

`cargo test -p ultar-files`: unit tests (names, locations, areas, URIs,
contract round trip), `tests/fsops.rs` (areas, symlink safety, copy policies, into-itself,
partial failures, permission errors, cancel without leftovers, move across mounts, trash
put/restore/purge/empty with Arabic names, damaged records + fuzz, undo of every step kind,
search by name and content, thumbnails + fuzz + size limit), `tests/clicks.rs` (every
`files.*`/`desk.icon` entry plus empty trash, copy/paste/conflict/undo, drag and drop,
permission error), `tests/screens.rs` (window grid/list/properties/trash/permission and desk
and compact in ar/en × dark/light rendered headless, mirroring, accessible names; pictures
with `ULTAR_FILES_SHOTS=<dir>`), `tests/design_conformance.rs` (sizes/gaps/paddings read
from the board HTML of Main and DesktopTop, board labels = accessible names).
`tests/archive.rs` (hostile zip and tar, tar.gz, damaged and cut archives, taken names, pack and
unpack again, cancel, the window and the menu), `tests/archive_more.rs` (more formats, "Show
contents", locked zip and 7z with wrong and right password, the format dialog), `tests/pick.rs` (the
picker), `tests/send.rs`, `tests/foreign.rs`, `tests/desk_actions.rs`, `tests/listview.rs`.

Run on 2026-12-10 (Linux, `cargo test --locked -p ultar-files`): 98 passed, 1 ignored. New that
day: a click on a column header of the list sorts it (by name, size, date or kind; the click was
dead before, the table's `Sorted` action went to a target nobody set), renaming from the menu
with undo and a taken name, "Save as" in the picker says in its field why a name does not go
(taken, not allowed) and keeps "Save here" off (since 2026-12-23 a name a file has asks "Replace?" instead,
`file-picker.md`). Two tests need a special run:
the permission tests return early as root, so they ran as an ordinary user
(`setpriv --reuid=65534 … <test binary> permission`: `clicks` and `fsops`, both green); the
full-drive test mounts a small tmpfs and is `#[ignore]`, it ran as root with
`cargo test --locked -p ultar-files --test clicks -- --ignored` (green: "no space" said plainly,
no half file left on the drive).

Translations: `cargo run --locked -p ultar-i18n --bin ultar-i18n-check -- apps/ultar-files/locales`
finds nothing since 2026-12-10 (Linux; before, five Arabic keys lacked plural forms: the four
notices after copy, move, trash and restore and the title of "Delete permanently"; now each has
zero, one, two, few, many and other). The CI step "i18n check" runs it on every commit. Then
`cargo test --locked -p ultar-files`: 102 passed, 1 ignored (the full-drive test).

Run on 2026-12-16 (Linux, `cargo test -p ultar-files`): every test green, among them `tests/rar.rs` (9: a
WinRAR 7.12 archive and a RAR 4 PPMd archive from rarchive's tests unpack to the known SHA-256, "Show
contents", names pointing outside with `/` and `\`, a link, wrong and right password, cut, flipped, false and
empty archives, the program refuses a wrong call) and `tests/fsops.rs` `many_small_files_*` (2). The limits
of `ultar-unrar` were read from `/proc/<pid>/status` and `limits` while it waited: `NoNewPrivs 1`,
`Seccomp 2`, core 0, 64 files, address space as set then. Fuzzing: target `rar` of `tools/fuzz` (rarchive under
AddressSanitizer and overflow checks), 180 s, 4,670 runs, no finding (Linux, 2026-12-16).

Run on 2026-12-16 later (Linux, `cargo test -p ultar-files -p ultar-ui`): every test green, new
`tests/panes.rs` (9: tabs by keys and clicks, middle click and menu, the address bar, two sides with copy
and move across and F6, where the sides stand in Arabic and English, Space on a tile and on a table row
with a picture, text, folder and the arrows, every new control named in ar/en/de, pictures of both in
ar/en × dark/light) and `tests/rar_parts.rs` (3: a set of parts from any part, an old-style set listed and
unpacked, a part that is a link is not followed); unit tests in `panes.rs`, `glance.rs`, `rar_set.rs`,
`view/glance.rs`. The pictures were looked at (written with `ULTAR_FILES_SHOTS`).

Not run: the app on a device with its window looked at; archives on a device. On the device
(2026-12-05) only the mesh's `files_gate` ran (`docs/integration/ultar-mesh.md`).

## Open

- see OFFEN-PLAN 9.1, 9.2a – the picker together with Settings and with `launcher.pick` in a real run.
- see OFFEN-PLAN 9.3, 9.4 – the rest of the new explorer: check boxes in rows, a board for the page
  "Shared folders".
- see OFFEN-PLAN 9.6b – network places.
- see OFFEN-PLAN 9.8a, 9.8b – limits of `ultar-unrar` under the Ultar kernel, part sets there; packing other than zip.
- see OFFEN-PLAN Abschnitt D.
