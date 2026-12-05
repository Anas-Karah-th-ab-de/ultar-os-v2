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
  `docs/OFFEN-PLAN.md` 6.1) – stage D1b.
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
taken name, and – as before – handing over the open file itself instead of a path (D1b: needs file
descriptors on the bus), which is what apps without file areas need.

## A user's picture (05.12.2026)
Settings › Users › "Picture" opens Files as a file picker. The answer's `files://` URI is opened by Settings
itself below the areas its cell has (`ULTAR_AREAS`, `ultar-place`: one name at a time, never through a link);
the manifest grants read-only `home`, `downloads`, `media:pictures`, `desktop` besides `documents`. The bytes
(at most 16 MiB) are hostile: only PNG and JPEG are decoded (limits on edge, pixels and decoder memory), cut to
the middle square, shrunk to 192 × 192 and sent as PNG (`apps/ultar-settings/src/portrait.rs`) to
`account.user_picture`, whose own check stays. A file of another place, a damaged or a foreign file: the
reason stands at the user's row, nothing is sent. Tests: `cargo test -p ultar-settings --test users_manage`,
`portrait::tests`. Not run on a device (the cell's area binds and the real picker).
