# The picker of files and folders (stage D1 of `docs/DATEIEN-EXPLORER-PLAN.md`)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (several files at once 9.6d, branch `offen/w4-fremd`, Linux tests) · 2026-12-24 (every app with a window 9.2d, the phone 9.2b, `launcher.show_file`, Ultar Office; branch `offen/w4-dateien`, Linux tests) · 2026-12-24 (apps from other systems 9.6d, a picker while Files is open; branch `offen/w3-fremd`, Linux tests) · 2026-12-24 (saving on a thread of its own, 9.15, branch `offen/w3-datei`, Linux) · 2026-12-24 (6.1a: the kernel, QEMU; branch `offen/w3-verbund`) · 2026-12-23 (trusted frame 9.2b, `launcher.pick_place`, read-only hand-over, "Open" in `doc`, branch `offen/prod-datei`; "Replace?" 9.2e, branch `offen/prod-apps`; evidence in Verification) · 2026-12-21 (FN-9, branch `offen/fn9-dateien` from `main` 93c369e, Linux tests) · 2026-12-10 · checked against `main` 66d11fd0 · Evidence: device (2026-12-05, image `634cfaa4`: `handover` 10 of 16, see Verification); QEMU (`handover` 7 of 7, 2026-12-04); the Files window as the picker for an app and `ultar-pick`: Linux only (2026-12-10)

## Purpose

Rule of the owner (2026-12-03): **nowhere does a person type a path.** A setting or an app that
needs a file or a folder opens the Files window; the person walks to the place and chooses it.
Settings gets the path of the chosen place; an app gets the chosen file **open** (a descriptor from
the launcher) and never a path.

## Structure

| Part | Where | What it does |
|---|---|---|
| Contract | `system/core/ultar-bus/src/messages/filepick.rs` | The request in the URI (`files://<place>?pick=file|folder&ticket=<16–32 hex>`, `request_uri`/`split_request`) and the answer, the topic `files.picked` (`Picked { ticket, choice }`; `choice`: `uri`, `path`, `name`; `None` = cancelled). |
| Files as the picker | `apps/ultar-files/src/pick.rs`, `view/window.rs` (`pick_bar`), `update.rs`, `app_effects.rs`, the binary | Started with a request, the window is titled "Choose a file/folder", has no trash, and a bar with Cancel and Choose. A folder request hands over the folder shown (a whole area or a drive too); a file request exactly one plain file (button or double click). A picker never opens a file with its app and never offers to install a package. It answers **once** – choosing, Cancel or closing the window – and ends. |
| Trusted frame | `ultar-launcher/src/picker_frame.rs`, `ultar-compositor/src/app_pickers.rs`, `state/picker.rs` | See "The trusted frame". |
| Settings | `apps/ultar-settings`: `service/picker.rs`, `view/panel.rs` (`Control::Place`, `Control::Places`, `place_text`), `update/panel.rs` | A setting of format `path` (folder) or `file` is a row with what is chosen (by name: "Documents › Contracts", never a path), "Remove", and "Choose…"; a list of format `path` has "Add…". No text field. The row asks `launcher.pick_place` (a call of its own thread) and stores the place it answers; "cancelled" changes nothing, and Files that could not be opened is said. |
| Settings service | `system/core/ultar-settingsd` `TextFormat::File` (name `file`) beside `TextFormat::Path` (a folder) | Seven settings are places: `assistant.model_place`, `backup.target_path`, `backup.folders`, `sharing.files.folders`, `search.file_places`, `appearance.wallpaper.slideshow_folder` (folders) and `appearance.wallpaper.custom_path` (a file). What is stored is unchanged: the path the device's services see. |
| Bus policy | `rootfs/etc/ultar/bus-policy.toml` | `app.settings`: `launcher.pick_place`. `app.files`: publish `files.picked`. Only the launcher hears the topic (since 2026-12-23; before, Settings heard every answer too). |

### The trusted frame (OFFEN-PLAN 9.2b)

A window that lets the person choose a file must be recognisable as the system's, and belong to the
window that asked. No client can say that about itself:

1. Whoever starts Files with a request (`launcher.pick`, `pick_ticket`, `pick_place`, or `launcher.start`
   with a request in the URI) – the launcher writes `<ticket> = "<uid of Files> <uid of the asking app>"`
   into `app-pickers.toml` beside the compositor's rights file (at most 16; asking uid 0: a system service)
   and completes the URI with `&for=<app id>`; an id the caller wrote itself is dropped.
2. Files names the ticket to the compositor (`Request::PickerFrame`, opcode 69) before its first picture
   and shows the asking app's id in its title.
3. The compositor reads the launcher's file (same trust as the rights file: the launcher's, writable by
   nobody else, every line valid) and takes the window as the picker only when the client's uid is the one
   written there, once per ticket. Anything else changes nothing: an ordinary window, no error.

A picker wears the security frame of system dialogs ("Ultar asks" with the shield, the ring in the protected
colour, close button only), takes the focus when it appears while the person works with the asking app, and
stands in front of that app's windows. Until it is gone they get neither keys nor pointer – a press on them
raises both; other apps are not affected, nothing is dimmed, and it cannot be minimised.

**On the phone** (2026-12-24) every window fills the work area and has no title bar. A picker keeps both marks: the bar
of the frame ("Ultar asks", close button) stays above it and it is drawn in by the width of the ring, so that the ring
is seen on all four sides (`maximized_area`, `state/picker.rs`); it can be neither moved nor resized. The bar at the
bottom stands in rows of its own: what is asked, which app asks and what it gets, the name field, the two buttons
(`view/window.rs` `pick_bar`).

**A visible window** (2026-12-24, decision of the session of 24.12.2026, the owner can change it): the compositor closes
the picker of an app that shows no window – on the phone: that is not the app in front (`shows_a_window`). The bar of
the picker names the asking app in the person's language, or by its id when it is no app of the system, and says that it
gets this one file (`files.pick.for`, `files.pick.for_save`).

The launcher answers `launcher.pick` only for an app whose signed manifest declares the call and that has a
window running: no app in the background puts a choice on the screen.

**While Files is open.** Until 2026-12-24 a choice was refused when a Files window already ran: the launcher had one
instance of an app and no way to give it a URI. Now the picker starts as a further process in the cell of Files
(`[open] extra_process`, `docs/integration/ultar-launcher.md`).

### Request for "Save as" (`Purpose::Save`)

`Purpose::Save` (`?pick=save&ticket=…`): the request's URI names the folder to start in and, as its
last part, the name to suggest (`files://documents/Bericht.docx`). The picker's bar shows a name
field and "Save"; the person walks to a folder and may change the name. The answer (`Picked`) names
a name Files would make itself, in the folder shown. A name that is empty, has a `/` or belongs to a folder or
a link keeps "Save" off, and the field says why. A name a **file** has (OFFEN-PLAN 9.2e, 2026-12-23): "Save"
asks "“…” already exists" with "Cancel" and "Replace"; only "Replace" answers, with `Picked { replace: true }`
(version 2 of the message). Files writes nothing – the requester saves at the place it was given.

### `launcher.pick`: the chosen file as an open descriptor

An app that has no file area cannot open a path. It asks the launcher, and gets the file **open**:

1. The app calls `launcher.pick { purpose, start }` (`ultar_bus::messages::launcher`, file
   `launcher_files.rs`). `purpose` is `File`, `Edit` or `Save` – `Folder` is refused, no folder is ever handed
   over. `start` is a `files://` place (for `Save` its last part is the suggested name); empty: the documents.
2. The launcher makes the ticket itself (32 hex digits from the kernel's random bytes), starts the Files
   window as the picker with it and parks the call. The app never sees the ticket.
3. Files answers as before on `files.picked` (only Files may publish it). The launcher – now a subscriber –
   takes the answer with its ticket, once, and checks the path again: a place below the person's areas
   (not the trash), every folder opened one name at a time with `O_NOFOLLOW`, the last name a regular file.
4. The call is answered with the file's name and **one descriptor**: `O_RDONLY` for `File`; for `Save` a
   file the launcher makes at that moment (`O_CREAT | O_EXCL | O_NOFOLLOW`, mode 0660, the person's files
   group), `O_WRONLY`. A name that exists is refused unless Files said `replace`: then the
   regular file there is handed over `O_WRONLY`, its contents whole until the app has saved whole (`save_begin`,
   `save_end`); it does not count as made for the app, so `file_discard` never removes it. Cancelled or closed: the answer
   has no name and no descriptor. No path and no URI goes to the app.

**`Purpose::Edit`** (`filepick.rs`, `launcher_files.rs`): `launcher.pick { purpose: Edit }` hands over exactly
the chosen, existing regular file `O_RDWR` – every folder on the way opened one name at a time with
`O_NOFOLLOW`, the last name with `O_NOFOLLOW` too, nothing is made, no folder, not the trash, not outside the
areas. The Files window shows and answers an edit request like a file request. An app asks this way when its
"save" goes into the file it opened.

**`Purpose::Several`** (`?pick=several`, since 2026-12-24, OFFEN-PLAN 9.6d) is asked only on the files channel of an app
from another system (`docs/integration/ultar-foreign.md`, "Files of the person"); `launcher.pick` refuses it. Files titles the
window "Choose files", marks more than one file as everywhere (Ctrl, Shift, the marquee) and enables "Choose" as soon as only
files are marked, at most 64. It answers with one `Picked` a file and one without a file at the end; the launcher hands
each one over as soon as it hears of it, as for `Edit`, and the end closes the question. Whoever closes the window
before chooses nothing.

A file that can only be read (a drive, a file without the right) is handed over `O_RDONLY` for `Edit` too;
the descriptor says so (`ultar_pick::Kept::read_only`), and `editor`, `doc` and `sheet` save it through "save as".

**`launcher.pick_place`** (Settings alone): the same window for a file or a folder; the answer is the place
(`Choice`), nothing is opened. The service that follows the setting checks the place.

Bounds: one waiting choice per app (a second call ends the first as cancelled), 8 in all, 10 minutes
(`PICK_SECONDS`), then the call ends as cancelled. The broker remembers such calls for 15 minutes
(`BrokerConfig::asking_ttl`); with the 60 seconds of other calls a busy broker lost the answer.

**Who may ask** (OFFEN-PLAN 9.2d, decision of the session of 24.12.2026, the owner can change it): every app, also one of
the Store, whose signed manifest declares `launcher.pick` and that has a visible window. The bus policy opens the call to
`app.*` (with `save_begin`, `save_end` and `file_discard`, so that a chosen file is saved whole or not at all; each needs
the descriptor of a file the person chose for this very app); the launcher refuses an app whose manifest does not declare
it or that has no window running; the compositor closes the choice of an app that shows none. The app gets the chosen
file as a descriptor, nothing else. Tests: `ultar-launcher` `tests/from_window.rs` (an app of the Store, the shipped
policy, a real broker), `ultar-busd` `policy_launcher_tests.rs`, `ultar-compositor` `tests/picker_frame.rs`.

### An app that works with paths: Ultar Office

ibisOffice opens and saves by path. `launcher.pick { by_path: true }` (version 2 of the call and its reply) is the bridge:
a choice that lies in an area of the caller's **own manifest** is answered with the path its cell shows
(`PickReply::path`, `/areas/documents/…`; `callerpath.rs`) and no descriptor – the app reaches that file anyway. Any other
file comes as a descriptor for reading, without a path. For "save as" the window offers only the caller's writable areas
(`&in=documents,…` in the address, written by the launcher alone; `Pick::offers`), and the launcher makes no file: the app
writes it itself.

`ultar-office-pick` (`external/ibis-office/pick`, `src/bridge.rs`) asks this way for one file to open and for "save as" and
prints the path as before. A file from elsewhere (a picture to insert from Pictures) becomes a working copy for reading
only in the app's own data (`picked/<n>/<name>`, `0400`, the newest 20 are kept); saving over it fails and leads to "save
as". The format of "save as" is the one of the name's ending; a name without one gets the ending of the suggested format,
and when that name is taken the person is asked again with it. Several files, folders, or a system without the choice: the
program's own window, as before. Tests: `external/ibis-office/pick/tests/bridge.rs` (also the program itself against a
real broker).

### "Show in folder": `launcher.show_file`

An app that keeps files in the person's areas itself (the browser's downloads) asks `launcher.show_file { place }`: Files
opens in the folder of the file with the file selected. The launcher takes only a plain, existing file below an area of
the caller's own manifest, and only from an app with a window (`handover/show.rs`); it makes the address
(`files://<area>/…?action=show`) itself. Bus policy: `app.browser` alone. Until 2026-12-24 the browser started
`ultar-files --select`, a program its cell does not have, with an option Files did not know.

### What an app may do with the file it was handed: offer, save whole, discard

An app that was handed a file has a descriptor and no path. Three things it could not do safely: have the
file travel when the person hands the activity over, save without risking a short file, and get rid of a new
file it does not write. All three now go through the launcher, and all three use the same proof.

**The proof is the descriptor.** The launcher remembers which files the person chose **for an app** (at most
80 each: 64 of one question and 16 more; the oldest go first): what `launcher.pick` handed it, and what it was started to open (`launcher.start` with a `files://`
URI – Files, the shell or the mesh asked for it). With `launcher.file_offer`, `save_begin` or `file_discard`
the app passes its open descriptor (`pass_fd` in its bus rule for exactly these three calls). The launcher
takes it only if it is a regular file whose device and inode are those of the file the launcher reaches
**itself** at one of the remembered places (its own walk, one name at a time, `O_NOFOLLOW`). A descriptor of a
file nobody chose for this app, of a file outside the areas, a folder, a device or a pipe is refused. Saving and
discarding know no place an app names, and the launcher never uses the app's descriptor for anything but `fstat`.

**Offering takes two more cases** (OFFEN-PLAN 6.4, 2026-12-25; `src/handover/offer.rs`):

- `place` – the file's address, for an app whose signed manifest gives it the area (`[permissions] files`; drives as
  `files://removable/…`): the next song of an album, the next film on a stick, a document Ultar Office opens by path.
  The descriptor stays the proof: the offer counts only when the launcher reaches the very same file there. Without
  a descriptor only a place the person chose for this app to save at (`Pick::by_path`), where the app makes the file
  itself; what lies there when the person hands over is what goes.
- `draft` – the name for a **draft**: what the app changed and has not saved, as a sealed copy in memory (`memfd` with
  the seals `SEAL`, `SHRINK`, `GROW`, `WRITE`: nobody can change it any more, the app neither), at most 32 MiB. It lies
  nowhere on the disk; an app has one, all apps together hold no more than 64 MiB (the oldest goes first), and it is
  gone with the app or the next draft.

Why this and not "the app names a place from a list": an app that got its file from the picker has no place to
name; the descriptor is the one thing every app has, and comparing it with the launcher's own walk means the
app cannot widen what it was given.

| Call | What it does |
|---|---|
| `launcher.file_offer {service, draft, place}` + fd → `{offer, name}` | The file the app shows, or its draft, may be handed over by `service` (`system.mesh`; only a service that holds `launcher.files`, never the caller). The offer is bound to the place, lives as long as the app runs, one per file, 16 per app. It is the string the app reports as its activity's file. **It gives nothing by itself.** |
| `launcher.file_offer_arm` | "The person asked to hand over" – `system.shell` (the gesture) and `system.agentd` (the helper's `continue_on`) only. For 60 seconds **one** offer can be redeemed, once (`launcher.file_send`, the mesh's call as before). What goes is the file as it is saved at that moment, or the draft (the answer says which: `FileSendReply.draft`). |
| `launcher.save_begin` + fd → `{ticket}` + fd | A hidden copy-to-be beside the file (`.ultar-save-<pid>-<n>`, `O_CREAT \| O_EXCL`, the file's rights), write-only. The file is untouched. |
| `launcher.save_end {ticket, keep}` | `keep`: the copy is moved onto the file in one step (`renameat`; onto a regular file or a free name only) and the app's copy descriptor is the file from then on. Otherwise the copy is removed. A save that never ends leaves a hidden copy, which the next save of that file clears away. |
| `launcher.file_discard` + fd | Removes a file "save as" made for this app, as long as it is empty. Never an existing file. |

Bus policy (`rootfs/etc/ultar/bus-policy.toml`): `app.doc` and `app.sheet` may call `launcher.pick`,
`launcher.file_offer`, `launcher.file_discard`, `launcher.save_begin`, `launcher.save_end` (`pass_fd` for
`file_offer`, `file_discard`, `save_begin`); since 2026-12-10 `app.pdf` the same (it saves its changes, see below).

### The shared helper `platform/ultar-pick`

`Picker` (asks on a thread of
its own, the answers wait for the app's loop: the chosen file open, a new file to save into, or "failed"; a
cancelled choice is no answer; `ask_answered` gives "failed" for it, for an app that must answer someone else – the
browser answers the page's file field), `save_start` (where "save as" starts), `read_bounded` and `rewrite` (reading
from and saving into a file that was handed over).
`platform/ultar-pick`: `Kept` (the handed file; `save` = begin, write, sync, end – on any failure the file is
as it was; `discard`), `offer`/`Offering` (ask again only when the app shows another file; a draft once nothing
changed for 1.5 s). `Continued` tells the device mesh what one window shows – title, place, file or draft, only when
it changed, nothing when nothing can go on, and that it is gone when the window closes; `editor`, `doc`, `sheet`,
`pdf` and `media` use it. `opened` does it once for a program from another system (Ultar Office). Without
a launcher (tests, no bus) `Kept::save` still writes in place.
`Saves` (`apart.rs`, since 2026-12-24): one save at a time on a thread of its own. The window gives the bytes as they
are and goes on; `ended` says how it went, with the handle of the new file. The document counts as unsaved until then;
what is typed meanwhile stays unsaved. `covers`: closing, "New" or "Open" while a save holds everything follow it
without a question (asked a second time the question comes); `again`: "Save" pressed while one runs saves the newer
state afterwards; `wait`: a new file chosen meanwhile takes its turn. `editor`, `doc` (also its PDF export), `sheet`
and `pdf` save this way. When the launcher's last answer is lost after it moved the copy, the save counts as failed,
but the handle of the moved copy is kept, so the next save finds its place.

### The apps

| App | What asks the picker | What it gets | Not changed |
|---|---|---|---|
| `editor` | Ctrl+O and the "Open" button (since 2026-12-10), Ctrl+Shift+S | open: `Edit` – Ctrl+S saves into the chosen file; save as: a new file (button since 2026-12-23); with unsaved changes Ctrl+O asks about them first | the name question of a new document's first Ctrl+S |
| `doc` | Ctrl+O and "Open…" (since 2026-12-23), "Save as" and the first save of a new document, "Export as PDF", "Insert picture" | open: `Edit` – Ctrl+S saves into the chosen `.docx`; a file that is no `.docx`, is read-only or holds parts the app cannot keep is saved as a new file; save as: a new `.docx`; a new `.pdf`, the picture read-only | opening by URI from Files as before |
| `sheet` | "Open", "Save as" and the first save of a new workbook | open: `Edit` – Ctrl+S saves into the chosen workbook; save as: a new `.xlsx`/`.csv`/`.txt`/`.tsv` | opening by URI as before |
| `pdf` | Ctrl+O and the two "open" buttons; since 2026-12-10 Ctrl+S with changes (highlights, notes, signature, form values) to a document handed over | open: the document read-only; the worker reads the open file (again for a password); save: a new `.pdf` (`Purpose::Save`, later Ctrl+S goes into it) – the file that was read stays as it was | – |
| `media` | "Add a subtitle file…" | the file read-only | – |
| `browser` | a page's file field; "Save image as…"; "Save link as…" (since 2026-12-23) | the chosen files read-only; a new file | an ordinary download goes to Downloads |
| `images` | – | – | not moved: no "open" and no "save", no bus rule |

In `doc`, `sheet` and `pdf` the picker is used when the window has a bus connection (`set_picker`); without one
(tests, a window without a bus) the old name question in the Documents area stays, so nothing visible was
invented: the same commands, the Files window instead of the text field. A document that lives in a file
handed over has a name and no path: nothing is written into the app's own areas, the mesh is told no address
for it, and the PDF reader keeps it out of its recent list.

The apps: `editor`, `doc`, `sheet` save handed-over files through `Kept`; `doc` and `sheet` discard a new
file under a name they do not write (`.docx`/`.pdf`; `.xlsx`/`.csv`/`.txt`/`.tsv`). All four offer the saved
file they show – also one they opened by its address in their own area – and report the offer with their
activity (see `ultar-mesh.md`, "The open file travels with the activity").

Changed from outside (2026-12-10, `ultar_office::stamp`): `editor`, `doc` and `sheet` note the time, size and
links of a file when they open it (before reading) and after each save of their own, also of a file handed over.
When another program wrote it in between – also by putting a new file under its name – saving asks "Overwrite /
Save as copy / Cancel". The copy is `<name> (2).<ext>` beside a file with a path; for a file handed over (no
folder) the copy goes through the picker as a new file, and the app goes on in the copy. Tests: `tests/outside.rs`
of each app (Linux only). Not checked for it: saving through the launcher with a real bus.

### Opening a file with the office app of its type

`launcher.resolve` takes the default app of the URI's kind from `apps.default.*`. All office
formats are one kind ("documents") whose default `documents` is no installed app. When the person's
default for the kind is not an installed app that opens files, the launcher answers the system's
own app for the file type (`ultar_bus::messages::launcher::system_app_of_uri`): `.pdf` → `pdf`,
`.docx` → `doc`, `.xlsx`/`.csv` → `sheet`, text and code → `editor` (these have no kind at all).
A default the person chose and that is installed still wins. Pictures open in `images`, music and
video in `media` (`Kind::default_app`). Test: `cargo test -p ultar-launcher --test
defaults` (`files_open_in_the_office_app_of_their_type`).

### Kernel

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

## Behaviour and limits

### Why it is safe

* The answer comes from Files alone (bus policy), so a path in it is a place below the person's areas
  (`/data/ultar/areas/<area>/…`) or on a mounted drive that the person walked to in Files. Files walks
  its areas one name at a time and never follows a link; a link is never handed over.
* The launcher makes up the ticket (32 hex digits) and takes only the answer that carries it, once.
* Settings still cannot read the place: it stores the path, and the service that follows the setting
  checks it as before (the model service, for instance, takes only a folder it can read).

### Limits

* Apps from other systems: Linux programs and Android apps (their runtime's dialog is GTK's) reach the picker through the
  file chooser portal of their cell, Windows programs through a file dialog library of the Linux area
  (`docs/integration/ultar-foreign.md`, "Files of the person"). With the real Android runtime it has not run.
* Ultar Office keeps a window of its own for several files at once and for folders.
* A file on a drive is handed over for reading only. A folder is never handed over by `launcher.pick`.
* A file opened with `Purpose::File` is read-only.
* A save waits at most 20 s for each of the launcher's two answers, on its own thread. There is no "is being saved" on
  the screen (no board); the dot of unsaved changes stays until the save has ended.
* A file the app saved under a name in its own Documents area (the old name question) is not "chosen for
  it" and cannot be offered.
* Settings still gets paths, as its services need them.
* Of the settings that name a place only `assistant.model_place` and the desktop's picture are followed today. The rows of
  the others are not shown (`ultar-settings/src/wired.rs`, checked 2026-12-24; `settings-wiring.md`).
* The `doc` app cannot keep `<name>.original.docx` beside
  such a file (it has no folder).
* Crash-recovery copies of a workbook or document without a path are filed under "new document".

## Verification

- 2026-12-21 (OFFEN 9.2f, 9.15): a file on a drive below `[paths] drives_root` is handed over for reading only (`Place::parse_drive`, `Handover::with_drives`, `handover/place.rs`); editing, "save as" and `save_begin` on a drive are refused. When an app ends and no instance of it runs any more, the launcher removes its still empty "save as" files and the copies of saves it never ended (`handover/ended.rs` `app_ended`, called from `instances.rs`). `cargo test -p ultar-launcher --test handover --test handover_apps --lib`: green (12 + 8 + 155), `a_file_on_a_drive_is_handed_over_for_reading_only` fails without the two read-only guards (counter-check run); `what_an_app_left_unfinished_is_cleared_when_it_ends`. QEMU and device not run.

Last recorded runs (Linux x86-64, Rust 1.97):

| What | Command | Result |
|---|---|---|
| contract | `cargo test -p ultar-bus filepick` | ok (2026-12-03) |
| Files: logic, clicks, pictures ar/en; "Save" off and the field saying why for a taken or not allowed name | `cargo test --locked -p ultar-files --test pick` (7), `pick::tests` | ok (2026-12-10) |
| Settings: rows, tickets, cancel, remove, names | `cargo test -p ultar-settings --test place` (5) | ok (2026-12-03) |
| `Purpose::Edit` at the launcher, real broker: the fd reads and writes the chosen file, `openat` through it reaches nothing (`..`, `.`, a neighbour), a link, a folder, a missing name, the trash, a path outside give nothing and nothing is made | `cargo test -p ultar-launcher --test handover` | 11 of 11 |
| the helper, real broker (the test is the launcher): read-only / read-write / new write-only file, cancelled, refused, no bus right, never a folder | `cargo test --locked -p ultar-pick` | 4 + 2 (2026-12-10) |
| editor: opened to edit, Ctrl+S into the same file, save as; the "Open" button; a file changed from outside, its copy through the picker | `cargo test -p ultar-editor` | 36 (2026-12-10): lib 15, `clicks` 7, `find` 3, `outside` 7, `window` 4 |
| doc: save as, later saves, close after saving, PDF, picture, wrong ending, stray answer, no picker | `cargo test -p ultar-doc --test pick` | 4 |
| sheet: open and edit in place, unsaved changes first, save as, csv, wrong ending, damaged file, no picker | `cargo test -p ultar-sheet --test pick` | 3 |
| pdf: open from the file handed over, password, broken file, failure, no picker | `cargo test -p ultar-pdf --test pick` | 2 |
| shipped policy | `cargo test -p ultar-busd` | ok |

`ultar-launcher/tests/handover.rs` has 16 tests since the second part of 2026-12-05 –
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
`open_files_come_from_the_launcher_alone_and_only_with_four_answers`.

Counter-checks (the fault was built in, the test went red, the fault was taken back): see the list in
`ultar-mesh.md` ("A file is sent only when the person chose it").

On the Ultar kernel: `/bin/fdtest` is part of the first boot of `tools/kern-test/ci.sh`.
`tests/handover.rs`, built static, on the kernel in QEMU: 7 of 7 with `TMPDIR` in a tmpfs. In `/tmp` (no
tmpfs) 4 of 7: the other three make symbolic links for their own setup, which the kernel allows in a tmpfs
only (`EPERM`). On the device (2026-12-05, image `634cfaa4`, `docs/STAND.md`): `handover` 10 of 16 – two real
findings (a second save refused; another inode after saving), four tests fail only at `symlink()` = `EPERM`
in `/tmp`.

**The real windows together** (QEMU/KVM on the Ultar kernel, 2026-12-23): `PARTS=auswahl bash
tools/kern-test/apps-funktion.sh` (part of the CI step APPS-FUNKTION) with the shipped services, bus policy and
manifests, used with keyboard and pointer:

- `editor`: Ctrl+O opens Files with the security frame; what is typed and a press on the editor reach the picker and
  not the editor; "Cancel"; a chosen file opened and saved with Ctrl+S into the same file; Ctrl+Shift+S makes the new
  file with the text; a name that exists is asked about – Esc changes nothing, "Replace" replaces; no `.ultar-save-*`
  is left, the files stay `0660` with the files group.
- Settings › Assistant › "Model location": "Choose…" opens Files, the folder walked to is stored as
  `assistant.model_place` and shown in the row.

Found by this run and closed: the picker appeared without the keyboard when it drew before it named its ticket (what
was typed went into the document of the waiting app); test `a_picker_that_names_its_ticket_late_gets_the_focus_too`.

Counter-checks on 2026-12-23 (fault built in, test red, taken back): the picker holds nothing back; the uid of the
client is not compared; a late ticket gives no focus (`picker_frame.rs`); the broker's ordinary time for a choice
(`request.rs`); a drive's file opened for writing (`handover.rs`); `pick_place` takes "save" (`handover_apps.rs`);
`doc` saves over a file it cannot keep (`pick.rs`).

**2026-12-24** (WSL, Linux; branch `offen/w4-dateien`): `cargo test --locked -p ultar-launcher --test from_window`,
`-p ultar-compositor --test picker_frame`, `-p ultar-files --test pick --test show`, `-p ultar-busd --lib`, `-p
ultar-office-pick`: green. Counter-checks (fault built in, test red, taken back): no window asked for (launcher and
compositor), the manifest's line not asked for, the rule without `launcher.pick`, the picker bare or as large as the work
area on the phone, the bar in one row on the phone, a place outside the app's areas shown in its folder.

**Not run:** the same on a device.

### A user's picture (05.12.2026)

Settings › Users › "Picture" opens Files as a file picker. The answer's `files://` URI is opened by Settings
itself below the areas its cell has (`ULTAR_AREAS`, `ultar-place`: one name at a time, never through a link);
the manifest grants read-only `home`, `downloads`, `media:pictures`, `desktop` besides `documents`. The bytes
(at most 16 MiB) are hostile: only PNG and JPEG are decoded (limits on edge, pixels and decoder memory), cut to
the middle square, shrunk to 192 × 192 and sent as PNG (`apps/ultar-settings/src/portrait.rs`) to
`account.user_picture`, whose own check stays. A file of another place, a damaged or a foreign file: the
reason stands at the user's row, nothing is sent. Tests: `cargo test -p ultar-settings --test users_manage`,
`portrait::tests`. Not run on a device (the cell's area binds and the real picker).

## Open

- see OFFEN-PLAN 6.1a – the two findings of `handover` on the device came from the kernel (a descriptor was judged by the
  name it was opened under, `ultar-launcher.md`); closed on the Ultar kernel in QEMU 2026-12-24, the device run is missing.
- see OFFEN-PLAN 6.1b, 3.13 – link tests on the device (`symlink()` in `/tmp` gives `EPERM`).
- see OFFEN-PLAN 9.1, 9.2a – the same runs on a device.
- see OFFEN-PLAN 9.2b – the owner's approval of the phone's board, a run on a device.
- see OFFEN-PLAN 9.2d – Ultar Office with the real program.
- see OFFEN-PLAN 9.6d – the picker with the real Android runtime (`tools/kern-test/android-kern.sh`).
- see OFFEN-PLAN 9.15.

## History

- 2026-12-03: the picker for Settings (D1), "Save as" as a request, office files open in the app of their type.
- 2026-12-04: `launcher.pick` hands over a descriptor (D1b); the editor uses it; four kernel answers corrected.
- 2026-12-05: `Purpose::Edit`, `platform/ultar-pick`, `doc`/`sheet`/`pdf` moved; offer, save whole, discard.
- 2026-12-10: the PDF reader saves its changes to a document handed over for reading into a new file ("save as", OFFEN-PLAN 11.3).
- 2026-12-23: the trusted frame, `launcher.pick_place` (Settings no longer hears `files.picked`), read-only hand-over to
  edit, "Open" in `doc`, "Save link as" in the browser; first run of the real windows together (QEMU).
- 2026-12-24: every app with a visible window may ask (9.2d); the frame on the phone (9.2b); Ultar Office through
  `by_path`; `launcher.show_file`.
