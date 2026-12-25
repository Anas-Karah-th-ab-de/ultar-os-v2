# Settings app and graphical installer

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-21 (FN-11, branch `offen/fn11-apps`, base `main` 93c369e; evidence of the new parts: Linux) / 2026-12-17 · checked against `main` 5d2efbb (password strength with zxcvbn, branch `claude/project-thread-4a93zy`, Linux 2026-12-17: `ultar-installer-ui` tests green); before `main` 1b79a82d (the Settings app; the installer as of 2026-12-05, `main` ddef2a80) · Evidence: Linux (Settings app crate tests, 2026-12-10); QEMU (`installer-disk.sh`, `installer-e2e.sh` in `tools/kern-test/ci.sh`; not run again after 3.7 S4)

## Purpose

`ultar-settings` is the settings app; `ultar-installer-ui` is the graphical installer, the only installer of the
system since the kernel's text installer was deleted (2026-12-05, `docs/architecture/kern-altlast-3.7.md` S4). Both
are built with `ultar-ui` only and follow the boards in `design/boards`. How the installer starts from the medium
and what the first start does: `docs/integration/installer-boot.md`; how each setting reaches its service:
`docs/integration/settings-wiring.md`.

## Structure

| Part | Where |
|---|---|
| Settings app (lib + bin `ultar-settings`) | `apps/ultar-settings/` – `action.rs` (CLICKS ids, registry), `areas.rs` (33 areas incl. compact `cellular`), `state/`, `update*.rs` (what each click does), `view/` (ultar-ui only), `service/` (ports, bus impl, in-memory fake), `locales/` ar/en/de (259 keys), `ultar-app.toml` |
| Installer (lib + bin `ultar-installer-ui`) | `platform/ultar-installer-ui/` – `wizard.rs` (16 steps, pure), `components.rs`, `engine/` (inspect read-only, plan, write, answers record), `view/`, `app.rs`, `ports.rs`, `locales/` (220 keys) |
| Shared install layout | `system/core/ultar-slots/src/install.rs` (plan, needed, bootctl image, GPT into caller buffers; no_std) |
| Bus contracts | `ultar-bus/src/messages/display_service.rs`, `account_service.rs` |
| settingsd | key `display.auto_brightness` (needs `sensors`) + ar/en/de labels; 112 settings, display panel 23 |
| ultar-surface | `UiWindow::offer_text` + answers `SendRequest` (clipboard copy for `account.copy`) |
| Conformance | `tools/design-conformance/make_board_manifest.py` → `design/conformance/boards/*.tsv` (11 boards); tests `apps/ultar-settings/tests/design_conformance.rs`, `platform/ultar-installer-ui/tests/design_conformance.rs`; ratchet `design/conformance/known-boards.txt`; `coverage.toml` updated for all my actions + the boards patch's new actions |

`platform/ultar-installer-ui` also holds `headless.rs` (installation without a screen, bin
`ultar-install-headless`), `firstboot.rs`, `firstboot_settings.rs`, `firstboot_ssh.rs` (bin `ultar-firstboot`: reads
the answers record at the first start) and `engine/grow.rs`.

Pages: Displays (wide: arrangement, mode with mirror/single rows, night light/remember/bar/lid, card of the selected
display with main-display badge or "Make this the main display" button – never "off" (§13 #64) –, resolution, scale,
refresh, orientation, HDR disabled with reason, colour profile, brightness; compact: one card, note), Night light
sub-page, Drivers (missing-driver alert, table, switch with confirmation, rollback, hardware plan, firmware check /
update from USB dialog, self-test = rescan), Ultar account (§12.1 states: signed out/in, offline, failed with attempts,
locked; services; devices; change password, sign out, delete with password, QR dialog, create-account page), all
settingsd panels as generic rows, areas without a service as empty state with reason, sidebar search (areas and row
labels; Enter opens the first result), compact list ↔ page with `settings.back`.

### Wiring

```
ultar-settings --compositor $ULTAR_COMPOSITOR --bus $ULTAR_BUS_SOCKET [--lang ar|en|de] [--light]
               [--area displays] [--catalogs /usr/share/ultar/locales] [--documents ~/Documents]
ultar-installer-ui --source <medium> --disk <dev>=<name> [...] [--plans <dir on medium>] --compositor … --bus …
   exit 0 = installed (restart), 3 = cancelled (nothing written), 1 failure, 2 usage
```
Bus policy for `app.settings`: `settings.*`, `devices.list|switch|rollback|rescan`, `display.*`, `update.check|offline`,
subscribe `settings.*`, `display.outputs`, `update.progress`; `account.*`. Installer (`system.installer`):
`devices.list|switch|rescan`. Service catalogs (settingsd/devd/updater keys) are read from `--catalogs DIR/<svc>/<lang>.ftl`.

Safety of the installer: only `engine::write::execute` opens a device writable; it needs an `EraseConfirmation`, which
only `Wizard::confirm_install` creates on step 14 with the erase line ticked, bound to the target path and size;
target = medium, changed size or another target → refused before any write; old GPT zeroed first, every chunk read
back, GPT written last, flushed and re-read.

## Behaviour and limits

### Installer

- Installer: "beside an existing system" (largest free region, share slider, never shrinks or
  moves anything; errors: no GPT, free space too small with needed/available sizes), manual
  partitioning (create in free space, delete existing, assign EFI / slot A / slot B / data;
  validated by `ultar_slots::install::plan_in`: each role once, minimum sizes, MiB alignment, no
  overlap, inside the usable area), GPT written keeping the other partitions bit for bit and the
  disk GUID; the table on the disk must be unchanged since the summary (`TargetChanged`).
  Nothing is written before the summary's Install; cancel writes nothing (tests).
- Components step: of the 12 components of `Component::ALL` only the seven with a Store entry are shown and
  preselected (`Component::offered`, `is_offered` = `catalog_ids` not empty: office, developer, media, Linux,
  Windows and Android programs, remote access). Communication, mesh, helper, Firefox and containers have no
  package and are neither shown nor chosen by a scope; preselection is office, developer and Linux programs. The
  board still shows all 12: the design conformance lists the five as `WITHHELD` (`design/conformance/known-boards.txt`).
  Tests: `components::tests::only_components_with_a_store_entry_are_offered_or_preselected`,
  `tests/clicks.rs` `steps_prev_next_scope_and_components` (Linux 05.12.2026).
- Account step: the installer collects full name, user, device
   name and the password (twice); the first start gets an Argon2id PHC hash (`password_hash`
   in the `UIAN` record), never the password. Limits come from the account contract
   (`MAX_PASSWORD`); the contract itself is unchanged. Since 2026-12-17 a password (and the
   encryption passphrase) that is easy to guess blocks "Next" (`installer.reason.password_weak`,
   `pass_weak`): zxcvbn (MIT, github.com/shssoichiro/zxcvbn-rs, pinned `=3.1.2`, `src/strength.rs`)
   must give a score of at least 2 (more than about 10^6 guesses); full name, user and device name
   count as the person's own words; only the first 64 characters are judged; the last score is
   kept by a process-local hash, because the wizard asks on every frame. The TPM PIN is not judged. Signing in to an Ultar account stays in
   Settings › Accounts (no network during installation; nothing is sent before confirmation).
   The first start reads `UIAN` (`ultar-firstboot`). Optional on the same step: the PC's public
   SSH key (`ssh_key`, Ed25519/ECDSA P-256, checked in `src/ssh_key.rs`); the first start adds it
   to `/data/ultar/entwickler/authorized_keys` (`src/firstboot_ssh.rs`, `docs/integration/ssh.md`).
- Encryption with a passphrase writes a LUKS2 data partition: passphrase pair (12+ characters, constant-time
  comparison, wiped, shown by the button beside
   the field) and validation as before; the engine formats the data partition with `ultar-luks`
   and writes the data encrypted, the kernel unlocks it at start (details and tests:
   `docs/integration/installer-boot.md`, item 2). TPM is shown as not available (no TPM driver).
- Installer as a boot mode: on an installation medium the kernel gives whole-disk nodes to the installer's identity
  only, never the boot disk as a target; the service file `rootfs/etc/ultar/services/installer.toml` (right
  `raw_device`) starts the installer there.
- "Fetch newer drivers" is disabled (no network during installation).
- The user's choices go into an `UIAN` record in `ULTAR-BOOTCTL` at 128 KiB (`engine/answers.rs`).

### Settings

- Branding: Settings › About (mark 96, product, version and build from `/etc/os-release`,
  company, developer, website, contact, licences); installer welcome (mark 96, greeting,
  `brand.by`) and summary line (product, version of the medium, company).
- The display contract (`display.outputs`, `display.identify`, `display.detect`) is served by
  `platform/ultar-displayd`, the account contract by `system/services/ultar-accountd`. Without the service the page
  shows the stored values with a warning bar or an error bar with the reason.
- The keep-or-revert dialog (`display.keep`, `.revert`) is asked by `ultar-sysdialog`, which follows
  `settings.pending`; the app only sets the risky key and follows `settings.pending_resolved` / `settings.changed`.
- Updater contract: since 2026-12-21 (OFFEN-PLAN 1.4) the contract itself lives in `ultar_bus::messages::update`
  (calls, `update.progress`, `ERROR_KEYS`); `ultar_update::contract` re-exports it, the app reaches it as
  `service::update_contract` (apps may not depend on `ultar-update`). The former field-by-field copy
  `src/service/update_contract.rs` is gone. A refusal of the updater (`ErrorCode::Service(code)`) is said with the
  updater's own text: `UpdateError::KEYS` is `ERROR_KEYS` (the code is the position; a test of the updater checks
  that every key it can give is in the list); the updater's catalog is built into the app. Before 2026-12-10 the code was read as a code of
  the settings service (code 2 read "type of value does not fit", codes from 12 on showed the raw key).
- Refusals of every service: a code of a service's own (`ErrorCode::Service(code)`) is read with the table of the
  service that answered (`src/service/errors.rs`, used by `call` in `src/service/bus.rs`, through which every call
  goes): settings service `app.settings.error.code.*`, display service `display_service::code` (5: "The window
  manager is not connected to the display service"), launcher `launcher::ERROR_*`, updater its own texts. A code
  without a text, or a service whose contract has no codes (account, network, Bluetooth, sound: they answer with an
  outcome), reads "The service refused the request". The outcomes of the Bluetooth service have their own texts
  (hardware switch, busy, unknown device, audio device). Tests compare the tables with the bus contract's source.
  Before 2026-12-10 every code was read as a settings code (display code 5 showed "The device does not support
  this").
- Layer rule: `tools/check-layers.toml` allows apps to depend on `platform/ultar-surface`.
- Areas without a service are shown as an empty state with the reason; compact list summaries of services that are
  not running read "not available: the service is not running".

### Board conformance

Ratchet: `design/conformance/known-boards.txt`. Recorded in November 2026 (unchecked on 4eee87dd): the installer
boards and the six settings boards match except
   `InstallerDrivers#7 installer.drivers.fetch` (disabled, no network service);
   `CompactDisplay#9 display.orientation` – "automatic" needs the sensors service (auto-rotate);
   `Account#39 account.username` – the field sits 17 points lower than on the board, so the colour
   sample hits the card instead of the field.

Colour sample (`make_board_manifest.py` `sample_x`, column `sx` of the manifest; the four
tests sample at the same place): the vertical middle of the box, x = centre for boxes narrower than 16, else 6 points in from the left edge;
for text fields 6 points in from the end of their text direction (left-to-right field: right edge), so the point
lies on the field's surface and not on the placeholder or the typed value. Before (until 2026-12-05) the point of
`SettingsDisplayLight` `settings.search` lay on the edge of the "S" of "Search settings": Chrome for Testing 158
gave 241, the runner's Chrome 255 – more than `RGB_TOLERANCE` 12, so the CI job "Design conformance" failed.

### Toolkit gaps recorded when the app was written (unchecked on 4eee87dd)

G1 selectable **tile/card radio** (arrangement tiles, mode cards, installer scope/disk/encryption cards) – RadioGroup
draws a vertical list; G2 **absolutely positioned arrangement canvas** with dragging and snapping (display.select drag);
G3 container with the **bar/sidebar background** and end border; G4 **accessible name different from the visible
label** (boards: "بطاقة الرسوميات: استرجاع التعريف السابق" on "استرجاع السابق", "الخطوة 1: اللغة" on "اللغة");
G5 **programmatic focus** (`Ui::focus(id)`) – after a content rebuild focus is lost; G6 grid / basis-0 flex columns and
**wrapping rows** (driver table widths computed by hand; account buttons wrap on the board); G7 disabling **one option**
of a RadioGroup/Select with a reason (TPM, beside, manual); G8 **QR code** widget; G9 danger-toned **card**; G10 slider
value label shows the fraction of the range, not the value; G11 list item with sublabel is 32 high (T1);
G12 `ui.password.show` is a held reveal, boards show a toggle button outside the field; G13 removing a node that holds
an open dialog leaves the modal layer active (worked around by closing first: `view/mod.rs`).

## Verification

- `apps/ultar-settings/tests/`, `platform/ultar-installer-ui/tests/` (`access.rs`, `clicks.rs`,
  `design_conformance.rs`, `engine.rs` with image file and loop device, `grow.rs`, `headless.rs`, `safety.rs`,
  `shots.rs`). Not run again on 2026-12-05.
- QEMU: `tools/kern-test/installer-disk.sh` (`INSTALLER-DISK: ALLES OK`) and `tools/kern-test/installer-e2e.sh`
  (`INSTALLER: ALLES OK`) are steps of `tools/kern-test/ci.sh`. After the deletion of the kernel installer the whole
  `ci.sh` and INSTALLER-DISK have not run again (`docs/OFFEN-PLAN.md` 3.7d).
- Frame budget measured when written (release build, full repaint): settings 2 ms at 1440×860, installer ≤ 1 ms at
  1280×800 (budget 8 ms).
- 2026-12-10, Linux, Settings app only (`main` 66d11fd0 and the fixes of that day): `cargo test -p ultar-settings`
  196 tests green (189 before). New: `service::update_contract::tests` (refusals of an updater on a real in-process
  bus said with the updater's text; red before the fix), `tests/changes.rs` (the language chosen on Region & language
  – German, a language pack – switches the window at once and is shown again after a new start; without settingsd a
  page says why and a change is reported, the row keeps the value last read; Download and Install go to the
  updater), `tests/account_clicks.rs` (Sign out). `tools/kern-test/settings-e2e.sh` was not run (no QEMU in the
  checking container); that the stored values survive a restart of the service is settingsd's own test
  (`system/core/ultar-settingsd/tests/service.rs`, 10 green on 2026-12-10).
- 2026-12-10, Linux, `main` 1b79a82d with the fixes of that day: 202 green (196 before). New:
  `service::errors::tests` – the refusals of stand-in display, launcher, settings and network services on a real
  in-process bus, each said with its own text (red with the former mapping), the tables against the contract's
  source, every text in ar/en/de; the Bluetooth switch (`settings-wiring.md`).

## Open

- see OFFEN-PLAN 3.7d – `ci.sh`, INSTALLER-DISK not run after S4; B3 – installation test in VMware by the owner.
- see OFFEN-PLAN 7.3d and section C – TPM (shown as not available in the encryption step).
- see OFFEN-PLAN 1.4.

## History

- 2026-12-17: password strength (zxcvbn) on the account step and for the passphrase – GH-1.
- Round 1 (w5): settings app and installer written; installer only onto the whole disk.
- Round 2 (w7, 2026-11-28): "beside an existing system", manual partitioning, LUKS2, account step with password
  hash, branding.
- 2026-12-05: the kernel's text installer (`install_ab.rs`, command `installieren`) was deleted; the shared pure
  layout source is `ultar_slots::install`.
- 2026-12-21 (FN-11, branch `offen/fn11-apps`): the update contract moved into `ultar-bus` (1.4); the copy in the app
  was deleted. Linux: `ultar-update` tests, `ultar-settings` `service::update_contract_tests` (3).

