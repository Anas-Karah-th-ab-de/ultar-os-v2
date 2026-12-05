# The picker of files and folders (stage D1 of `docs/DATEIEN-EXPLORER-PLAN.md`)

Rule of the owner (03.12.2026): **nowhere does a person type a path.** A setting or an app that
needs a file or a folder opens the Files window; the person walks to the place and chooses it.

## What is built

| Part | Where | What it does |
|---|---|---|
| Contract | `system/core/ultar-bus/src/messages/filepick.rs` | The request in the URI (`files://<place>?pick=file|folder&ticket=<16–32 hex>`, `request_uri`/`split_request`) and the answer, the topic `files.picked` (`Picked { ticket, choice }`; `choice`: `uri`, `path`, `name`; `None` = cancelled). |
| Files as the picker | `apps/ultar-files/src/pick.rs`, `view/window.rs` (`pick_bar`), `update.rs`, `app_effects.rs`, the binary | Started with a request, the window is titled "Choose a file/folder", has no trash, and a bar with Cancel and Choose. A folder request hands over the folder shown (a whole area or a drive too); a file request exactly one plain file (button or double click). A picker never opens a file with its app and never offers to install a package. It answers **once** – choosing, Cancel or closing the window – and ends. |
| Settings | `apps/ultar-settings`: `service/picker.rs`, `view/panel.rs` (`Control::Place`, `Control::Places`, `place_text`), `update/panel.rs` | A setting of format `path` (folder) or `file` is a row with what is chosen (by name: "Documents › Contracts", never a path), "Remove", and "Choose…"; a list of format `path` has "Add…". No text field. The row starts Files with a fresh ticket and stores the answer with **that** ticket; "cancelled" and other tickets change nothing. |
| Settings service | `system/core/ultar-settingsd` `TextFormat::File` (name `file`) beside `TextFormat::Path` (a folder) | Seven settings are places: `assistant.model_place`, `backup.target_path`, `backup.folders`, `sharing.files.folders`, `search.file_places`, `appearance.wallpaper.slideshow_folder` (folders) and `appearance.wallpaper.custom_path` (a file). What is stored is unchanged: the path the device's services see. |
| Bus policy | `rootfs/etc/ultar/bus-policy.toml` | `app.settings`: `launcher.start`, subscribe `files.picked`. `app.files`: publish `files.picked`. Nobody else may publish or hear the topic. |

## Why it is safe

* The answer comes from Files alone (bus policy), so a path in it is a place below the person's areas
  (`/data/ultar/areas/<area>/…`) or on a mounted drive that the person walked to in Files. Files walks
  its areas one name at a time and never follows a link; a link is never handed over.
* The requester makes up the ticket (32 hex digits) and takes only the answer that carries it, once.
* Settings still cannot read the place: it stores the path, and the service that follows the setting
  checks it as before (the model service, for instance, takes only a folder it can read).
* `launcher.start` for Settings is new: Settings can start an installed app with a URI the app
  declares. It cannot install, grant or stop anything.

## Limits (honest)

* The picker is an ordinary Files window, not a dialog tied to the asking window, and not yet drawn in
  the compositor's trusted frame. Apps without file areas (Store apps, apps from other systems) get
  nothing from a path: for them the answer must carry the open file itself (a descriptor over the bus,
  `docs/OFFEN-PLAN.md` 6.1) – stage D1b. The bus can do that since 04.12. (rule `pass_fd`,
  `docs/integration/ultar-bus.md`), and since then an app can get the chosen file open through
  `launcher.pick` (last section); the window itself is still not in the trusted frame.
* "Save as" (a new name) is not part of this stage; the office apps still open what they are started
  with.
* Every subscriber of `files.picked` hears every answer (today: Settings alone).
* Of the seven settings only `assistant.model_place` is followed by a service today; the rows of the
  others say "not yet available" and are disabled as before.

## Tests

| What | Command | Result (03.12.2026, Rust 1.97, x86-64 Linux) |
|---|---|---|
| contract | `cargo test -p ultar-bus filepick` | ok |
| Files: logic, clicks, pictures ar/en | `cargo test -p ultar-files` (`tests/pick.rs`: 6, `pick::tests`: 3) | ok |
| Settings: rows, tickets, cancel, remove, names | `cargo test -p ultar-settings --test place` (5) | ok |
| policy | `cargo test -p ultar-busd` | ok |

**Not run:** the two apps together on a device or in QEMU on the Ultar kernel (launcher starts Files
with the request, the answer crosses the real broker), and the phone layout of the bar.

## Opening a file with the office app of its type (03.12.2026)

`launcher.resolve` took the default app of the URI's kind from `apps.default.*`. All office
formats are one kind ("documents") whose default `documents` is no installed app, so a PDF, a
`.docx` or a `.xlsx` opened from Files ended at "no app can open it". Now, when the person's
default for the kind is not an installed app that opens files, the launcher answers the system's
own app for the file type (`ultar_bus::messages::launcher::system_app_of_uri`): `.pdf` → `pdf`,
`.docx` → `doc`, `.xlsx`/`.csv` → `sheet`, text and code → `editor` (these have no kind at all).
A default the person chose and that is installed still wins. Pictures, videos and archives have no
app in the system yet (`docs/OFFEN-PLAN.md` 9.7, 9.8). Test: `cargo test -p ultar-launcher --test
defaults` (`files_open_in_the_office_app_of_their_type`). Not run on a device.

## "Save as" (03.12.2026)
`Purpose::Save` (`?pick=save&ticket=…`): the request's URI names the folder to start in and, as its
last part, the name to suggest (`files://documents/Bericht.docx`). The picker's bar shows a name
field and "Save"; the person walks to a folder and may change the name. The answer (`Picked`) names
a file that **does not exist yet**: a name Files would make itself, in the folder shown. A name that
is taken, empty or has a `/` does nothing (no replacing through the picker). Files writes nothing –
the requester saves at the place it was given. Test: `apps/ultar-files/tests/pick.rs`.
Not there yet: an app that uses it (the office apps still save where they opened), "replace?" for a
taken name, and – as before – handing over the open file itself instead of a path (D1b: built 04.12., next section), which is what apps without file areas need.

## The chosen file as an open descriptor (D1b, 04.12.2026, branch `offen/fd-nutzen`)

An app that has no file area cannot open a path. It now asks the launcher, and gets the file **open**:

1. The app calls `launcher.pick { purpose, start }` (`ultar_bus::messages::launcher`, file
   `launcher_files.rs`). `purpose` is `File` or `Save` – `Folder` is refused, no folder is ever handed
   over. `start` is a `files://` place (for `Save` its last part is the suggested name); empty: the documents.
2. The launcher makes the ticket itself (32 hex digits from the kernel's random bytes), starts the Files
   window as the picker with it and parks the call. The app never sees the ticket.
3. Files answers as before on `files.picked` (only Files may publish it). The launcher – now a subscriber –
   takes the answer with its ticket, once, and checks the path again: a place below the person's areas
   (not the trash), every folder opened one name at a time with `O_NOFOLLOW`, the last name a regular file.
4. The call is answered with the file's name and **one descriptor**: `O_RDONLY` for `File`; for `Save` a
   file the launcher makes at that moment (`O_CREAT | O_EXCL | O_NOFOLLOW`, mode 0660, the person's files
   group), `O_WRONLY`. A name that exists is refused – nothing is replaced. Cancelled or closed: the answer
   has no name and no descriptor. No path and no URI goes to the app.

Bounds: one waiting choice per app (a second call ends the first as cancelled), 8 in all, 10 minutes
(`PICK_SECONDS`), then the call ends as cancelled. Bus policy: `launcher.pick` may be called by `app.editor`
(since 05.12. also `app.doc`, `app.sheet`, `app.pdf` – last section) and nobody else; the right to pass the
descriptor (`pass_fd`) is the launcher's alone.

**The text editor uses it** (`apps/ultar-editor`): Ctrl+O opens a file the person chooses, Ctrl+Shift+S saves
under a name and place the person chooses; later Ctrl+S goes into the same open file. With unsaved changes
Ctrl+O asks about them first. There is no button for either yet (no approved board).

Tests (04.12., Linux x86-64, all green): `cargo test -p ultar-launcher --test handover` (7, real broker; the
test plays the Files window): the chosen file is read-only and the only thing reachable, an answer with
another ticket is ignored, "save as" hands over a new write-only file and never an existing one, a link, a
folder, a path outside the areas give nothing, without `pass_fd` or without the call right nothing is handed
over, no picker – told at once. `cargo test -p ultar-editor` (lib 10, `tests/window.rs` 4: the editor opens
from an open file and saves into one). `cargo test -p ultar-busd` (shipped policy).

**Not run / open:**

* Nothing of this ran on the Ultar kernel, in an image or on a device: the launcher starting the real Files
  window for `launcher.pick`, the real Files answering, the editor's two shortcuts in a real window.
* Only the editor asked this way on 04.12.; `doc`, `sheet` and `pdf` followed on 05.12. (last section).
  Still to move: the browser (downloads, uploads), the Store's and other systems' apps (they need a rule
  for `launcher.pick` each – or one for `app.*` once the picker is drawn in the trusted frame).
* The picker is still an ordinary Files window, not tied to the asking window and not in the compositor's
  trusted frame.
* Drives (`/media/…`, the area `removable`) are refused by the launcher: only the person's areas.
* A file opened with `Purpose::File` is read-only. Since 05.12. an app that edits asks with `Purpose::Edit`
  and gets the chosen file for reading and writing (last section). "Save as" still never takes an existing
  name ("replace?" is not built).
* Saving through a kept descriptor is not atomic (truncate, then write): there is no path to rename a
  finished copy over.
* "Save as" leaves the new, empty file behind when the app never writes.
* Settings still gets paths (`files.picked`), as its services need them; every subscriber of the topic
  (Settings, the launcher) hears every answer.

## Kernel (2026-12-04, branch `offen/kern-fd`)

The hand-over relies on what a descriptor allows. On the Ultar kernel (measured on the device) four
answers differed from Linux; all are closed and checked by `/bin/fdtest` (`kernel/ultar-kern/user/fdtest.c`,
the same answers on Linux and on the kernel, part of the first boot of `tools/kern-test/ci.sh`):

* A file opened write-only could be read. Now `read`, `pread`, `readv` and `sendfile` as the source
  answer `EBADF` and `mmap` `EACCES`; `dup`, `fork`, `SCM_RIGHTS` and `F_SETFL` keep the mode
  (`ofile::write_only`). Opening `/proc/self/fd/N` of a file again asks the file's permissions, and a file
  made with `O_RDONLY|O_CREAT` is not writable through that descriptor.
* A relative path against a descriptor that is no directory was resolved against the working directory
  (`openat(file, "..")` opened its parent). Now `ENOTDIR`, and `EBADF` for a number that is not open, for
  every `*at` call (`syscall::locate`).
* `stat` by name showed the size last stored, not what an open descriptor had written; `file_keep` refused
  every received file. Now the open content's size (`ofile::open_size`).
* `O_CREAT|O_EXCL|O_NOFOLLOW` on a symbolic link answered `ELOOP`; now `EEXIST`.

`tests/handover.rs`, built static, on the kernel in QEMU: 7 of 7 with `TMPDIR` in a tmpfs. In `/tmp` (no
tmpfs) 4 of 7: the other three make symbolic links for their own setup, which the kernel allows in a tmpfs
only (`EPERM`). Not run: in an image, on a device, with the real Files window.

## The other apps, editing in place, the shared helper (05.12.2026, branch `offen/apps-auswahl`)

**`Purpose::Edit`** (`filepick.rs`, `launcher_files.rs`): `launcher.pick { purpose: Edit }` hands over exactly
the chosen, existing regular file `O_RDWR` – every folder on the way opened one name at a time with
`O_NOFOLLOW`, the last name with `O_NOFOLLOW` too, nothing is made, no folder, not the trash, not outside the
areas. The Files window shows and answers an edit request like a file request. An app asks this way when its
"save" goes into the file it opened.

**`platform/ultar-pick`** is the one helper all four apps use (no copy per app): `Picker` (asks on a thread of
its own, the answers wait for the app's loop: the chosen file open, a new file to save into, or "failed"; a
cancelled choice is no answer), `save_start` (where "save as" starts), `read_bounded` and `rewrite` (reading
from and saving into a file that was handed over).

| App | What asks the picker | What it gets | Not changed |
|---|---|---|---|
| `editor` | Ctrl+O, Ctrl+Shift+S (as before) | open: `Edit` – Ctrl+S now saves into the chosen file; save as: a new file | the name question of a new document's first Ctrl+S |
| `doc` | "Save as" and the first save of a new document, "Export as PDF", "Insert picture" | a new `.docx` (later Ctrl+S goes into it), a new `.pdf`, the picture read-only | the app has no "open" command – none was added; opening by URI from Files as before |
| `sheet` | "Open", "Save as" and the first save of a new workbook | open: `Edit` – Ctrl+S saves into the chosen workbook; save as: a new `.xlsx`/`.csv`/`.txt`/`.tsv` | opening by URI as before |
| `pdf` | Ctrl+O and the two "open" buttons | the document read-only; the worker reads the open file (again for a password) | – |
| `images`, `media` | – | – | **not moved**: they have no "open" and no "save"; they show what they are started with. Nothing was added, they got no bus rule |

In `doc`, `sheet` and `pdf` the picker is used when the window has a bus connection (`set_picker`); without one
(tests, a window without a bus) the old name question in the Documents area stays, so nothing visible was
invented: the same commands, the Files window instead of the text field. A document that lives in a file
handed over has a name and no path: nothing is written into the app's own areas, the mesh is told no address
for it, and the PDF reader keeps it out of its recent list.

Bus policy (`rootfs/etc/ultar/bus-policy.toml`): one rule each for `app.doc`, `app.sheet`, `app.pdf` with
`call = ["launcher.pick"]` and nothing else, as for `app.editor`. `app.images` and `app.media` cannot call it
(test `ultar-busd` `policy_tests.rs`).

Tests (05.12., Linux x86-64, Rust 1.97, all green):

| What | Command | Result |
|---|---|---|
| `Purpose::Edit` at the launcher, real broker: the fd reads and writes the chosen file, `openat` through it reaches nothing (`..`, `.`, a neighbour), a link, a folder, a missing name, the trash, a path outside give nothing and nothing is made | `cargo test -p ultar-launcher --test handover` | 11 of 11 |
| the helper, real broker (the test is the launcher): read-only / read-write / new write-only file, cancelled, refused, no bus right, never a folder | `cargo test -p ultar-pick` | 4 + 2 |
| editor: opened to edit, Ctrl+S into the same file, save as | `cargo test -p ultar-editor` | lib 11, `tests/window.rs` 4 |
| doc: save as, later saves, close after saving, PDF, picture, wrong ending, stray answer, no picker | `cargo test -p ultar-doc --test pick` | 4 |
| sheet: open and edit in place, unsaved changes first, save as, csv, wrong ending, damaged file, no picker | `cargo test -p ultar-sheet --test pick` | 3 |
| pdf: open from the file handed over, password, broken file, failure, no picker | `cargo test -p ultar-pdf --test pick` | 2 |
| shipped policy | `cargo test -p ultar-busd` | ok |

Counter-checks (the fault was built in, the test went red, the fault was taken back): see the list in
`ultar-mesh.md` ("A file is sent only when the person chose it").

**Not run / open:**

* **Nothing of this ran on the Ultar kernel, in an image or on a device.** The app tests play the window and
  hand ordinary Linux files over; the launcher starting the real Files window for these apps, the real
  answer crossing the real broker and the shortcuts in a real window are not proven.
* The picker is still an ordinary Files window – not tied to the asking window, not in the compositor's
  trusted frame. Until then every app needs its own rule for `launcher.pick`.
* Not moved: the browser (downloads, uploads), the Store's apps, apps from other systems, Ultar Office.
* Drives are still refused by the launcher (only the person's areas).
* Saving into a file that was handed over was not atomic here (truncate, then write) – **closed in the
  next section**: whole or not at all. The `doc` app still cannot keep `<name>.original.docx` beside
  such a file (it has no folder).
* A file to edit that the launcher itself cannot write (a read-only place) is refused, not handed over
  read-only.
* "Save as" with an ending the app does not write (`doc`: not `.docx`/`.pdf`; `sheet`: not
  `.xlsx`/`.csv`/`.txt`/`.tsv`) is refused after the launcher already made the empty file – **closed in
  the next section**: the empty file is removed again.
* `sheet` reads a picked workbook on the window's thread (a URI is still read in the background);
  crash-recovery copies of a workbook or document without a path are filed under "new document".
* `doc`: no "open" in the app; `pdf`: the name question without a bus still takes a typed address.

## What an app may do with the file it was handed: offer, save whole, discard (05.12.2026, second part)

An app that was handed a file has a descriptor and no path. Three things it could not do safely: have the
file travel when the person hands the activity over, save without risking a short file, and get rid of a new
file it does not write. All three now go through the launcher, and all three use the same proof.

**The proof is the descriptor.** The launcher remembers which files the person chose **for an app** (at most
16 each): what `launcher.pick` handed it, and what it was started to open (`launcher.start` with a `files://`
URI – Files, the shell or the mesh asked for it). With `launcher.file_offer`, `save_begin` or `file_discard`
the app passes its open descriptor (`pass_fd` in its bus rule for exactly these three calls). The launcher
takes it only if it is a regular file whose device and inode are those of the file the launcher reaches
**itself** at one of the remembered places (its own walk, one name at a time, `O_NOFOLLOW`). A descriptor of a
file nobody chose for this app, of a file outside the areas, a folder, a device or a pipe is refused. No app
names a place, and the launcher never uses the app's descriptor for anything but `fstat`.

Why this and not "the app names a place from a list": an app that got its file from the picker has no place to
name; the descriptor is the one thing every app has, and comparing it with the launcher's own walk means the
app cannot widen what it was given.

| Call | What it does |
|---|---|
| `launcher.file_offer {service}` + fd → `{offer, name}` | The file the app shows may be handed over by `service` (`system.mesh`; only a service that holds `launcher.files`, never the caller). The offer is bound to the place, lives as long as the launcher runs, one per file, 16 per app. It is the string the app reports as its activity's file. **It gives nothing by itself.** |
| `launcher.file_offer_arm` | "The person asked to hand over" – `system.shell` (the gesture) and `system.agentd` (the helper's `continue_on`) only. For 60 seconds **one** offer can be redeemed, once (`launcher.file_send`, the mesh's call as before). What goes is the file as it is saved at that moment. |
| `launcher.save_begin` + fd → `{ticket}` + fd | A hidden copy-to-be beside the file (`.ultar-save-<pid>-<n>`, `O_CREAT \| O_EXCL`, the file's rights), write-only. The file is untouched. |
| `launcher.save_end {ticket, keep}` | `keep`: the copy is moved onto the file in one step (`renameat`; onto a regular file or a free name only) and the app's copy descriptor is the file from then on. Otherwise the copy is removed. A save that never ends leaves a hidden copy, which the next save of that file clears away. |
| `launcher.file_discard` + fd | Removes a file "save as" made for this app, as long as it is empty. Never an existing file. |

`platform/ultar-pick`: `Kept` (the handed file; `save` = begin, write, sync, end – on any failure the file is
as it was; `discard`), `offer`/`Offering` (ask again only when the app shows another file), `report`. Without
a launcher (tests, no bus) `Kept::save` still writes in place.

The apps: `editor`, `doc`, `sheet` save handed-over files through `Kept`; `doc` and `sheet` discard a new
file under a name they do not write (`.docx`/`.pdf`; `.xlsx`/`.csv`/`.txt`/`.tsv`). All four offer the saved
file they show – also one they opened by its address in their own area – and report the offer with their
activity (see `ultar-mesh.md`, "The open file travels with the activity").

Tests (05.12., Linux x86-64, green): `ultar-launcher/tests/handover.rs` now 16 –
`an_app_offers_only_a_file_the_person_chose_for_it_…` (not before the gesture, once per gesture, the current
content, refused: a file of the areas nobody chose, a file outside, a folder, `/dev/null`, a pipe, no
descriptor, another app showing the same file, another service's offer),
`the_file_an_app_was_started_to_open_can_be_offered_by_that_app`,
`saving_into_a_file_handed_over_replaces_it_whole_or_not_at_all` (**breaks off in the middle of writing**:
given up, and the app gone without ending – the file is whole both times; then written whole: replaced, the
rights kept, the old descriptor no longer a file of the person),
`a_new_file_the_app_does_not_want_is_removed_while_it_is_empty`,
`an_app_saves_through_the_launcher_and_a_refused_save_leaves_the_file_whole` (`ultar_pick::Kept` against the
real code). `ultar-busd` `policy_tests.rs`:
`an_app_proves_its_file_by_descriptor_and_only_the_shell_and_the_helper_let_it_go`,
`open_files_come_from_the_launcher_alone_and_only_with_four_answers`. The app tests of the section above
unchanged and green.

**Not run / open:** nothing on the Ultar kernel, in an image or on a device – there: a descriptor passed
*to* the launcher, `fstat` device and inode across the app's cell, `renameat` over the person's file.
A file the app saved under a name in its own Documents area (the old name question) is not "chosen for it"
and cannot be offered. A hidden copy of a save that never ended stays until the next save of that file.
`Kept::save` waits for the launcher on the window's thread (two calls, 5 s each at most).

## A user's picture (05.12.2026)
Settings › Users › "Picture" opens Files as a file picker. The answer's `files://` URI is opened by Settings
itself below the areas its cell has (`ULTAR_AREAS`, `ultar-place`: one name at a time, never through a link);
the manifest grants read-only `home`, `downloads`, `media:pictures`, `desktop` besides `documents`. The bytes
(at most 16 MiB) are hostile: only PNG and JPEG are decoded (limits on edge, pixels and decoder memory), cut to
the middle square, shrunk to 192 × 192 and sent as PNG (`apps/ultar-settings/src/portrait.rs`) to
`account.user_picture`, whose own check stays. A file of another place, a damaged or a foreign file: the
reason stands at the user's row, nothing is sent. Tests: `cargo test -p ultar-settings --test users_manage`,
`portrait::tests`. Not run on a device (the cell's area binds and the real picker).
