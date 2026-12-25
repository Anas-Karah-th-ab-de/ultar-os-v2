# ultar-settingsd – the settings service

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-21 (FN-11, branch `offen/fn11-apps`, base `main` 93c369e; evidence of the new parts: Linux) / 2026-12-10 · checked against `main` 4eee87dd (the helper's closed settings: branch `claude/project-thread-xyrk2o`, remediation plan 5.2, Linux tests 2026-12-10) · Evidence: device (runs in the booted image as user 803; settings of the desktop session); QEMU (`init-e2e.sh`, `dienste-e2e.sh`); Linux (crate tests)

## Purpose

The one place where settings live. Principle: *surface = app, state and rules = service* – the Settings app, quick
settings and the CLI only show what this service offers. The service declares every setting in a schema (type,
range, default, risk, scope, needed capabilities), validates and stores values, announces changes and takes risky
changes back unless they are confirmed. Which service follows which setting: `docs/integration/settings-wiring.md`.

## Structure

Crate `system/core/ultar-settingsd` (version 0.9.0, `#![forbid(unsafe_code)]`): library `ultar_settingsd` +
binaries `ultar-settingsd` (daemon) and `usettings` (CLI). Service file `rootfs/etc/ultar/services/settingsd.toml`:
user 803, no kernel right, `--store /data/ultar/settings --socket /run/ultar/bus/settingsd.sock --policy
/etc/ultar/bus-policy.toml`.

| Part | Files |
|---|---|
| Values (`Value`: bool, int, float, string, list) and conversions bus/TOML/text | `src/value.rs` |
| Schema registry: keys and `<id>` templates, types + validation, defaults, risk, scope, panels, migrations | `src/schema/` (`key.rs`, `types.rs`, `def.rs`, `registry.rs`, `migrate.rs`, `area.rs`) |
| Seed schema, 287 settings (`src/seed/tests.rs`) | `src/seed/` (`display.rs`, `desktop.rs`, `system.rs`, `device.rs`, `services.rs`) |
| Store: file format with CRC line, atomic writes, quarantine, load + schema check, coalescing | `src/store/` (`format.rs`, `disk.rs`, `load.rs`) |
| Clock trait, system clock, manual clock | `src/clock.rs` |
| Display combinations (pure): stable ids, combination id, first-time defaults | `src/displays.rs` |
| Appliers: trait, set per domain, `MockApplier`, `LogApplier` | `src/apply.rs` |
| Core state machine (no threads, no sockets, no real time) | `src/core/` (`write.rs`, `pending.rs`, `displays.rs`, `list.rs`) |
| Permissions (`Access`, `PolicyAccess`, `Caller`) | `src/access.rs` |
| Bus service | `src/server/` (`convert.rs`, `stats.rs`, `accessibility.rs`) |
| Daemon start-up / command line | `src/daemon.rs`, `src/bin/ultar-settingsd.rs` |
| CLI | `src/cli.rs`, `src/bin/usettings.rs` |
| Catalogs ar/en/de | `locales/`, `src/i18n.rs` |
| Typed errors | `src/error.rs` (+ `SchemaError`, `ValueError`, `StoreError`, `ApplyError`, `DecodeError`, `DisplayError`, `CliError`, `DaemonError`) |

### Public API (summary)

```rust
// Schema
SettingDef::{flag,int,float,choice,text,list}(key, panel, ..).needs(&[Capability]).risk(Risk).scope(Scope).domain(Domain).computed()
Registry::builder().version(n).setting(def).settings(defs).migration(Migration{to_version, steps}).build() -> Result<Registry, SchemaError>
registry.resolve("display.edp-1.scale") -> Result<Resolved{def, key, instance}, LookupError>
ValueType::{Bool, Int{min,max,step}, Float{min,max,step}, Enum(&[..]), Text(TextFormat), List{item,max_len}}  .validate/.accept/.parse_text
TextFormat::{Free{max_chars}, Time, Resolution, DisplayId, Name, Currency, TimeZone, Host, Path}
Risk::{Safe, ConfirmRevert{seconds}, AdminOnly}   Scope::{System, User, DisplayCombination}
trait DefaultProvider { fn computed_default(&self, def, instance) -> Option<Value> }   // "computed from device"
seed::registry() / seed::definitions() / seed::SCHEMA_VERSION / seed::CONFIRM_SECONDS (15)

// Store
Store::open(StoreConfig{dir, user, write_delay}, &registry, Arc<dyn Clock>) -> Result<(Store, Vec<Notice>), StoreError>
store.get/set/remove(Slot::{System, User, Combo(id)}, key)  use_combo  latest_combo  journal_add/journal_remove
store.tick() / flush() / next_deadline() / stats()

// Core (what tests and the server drive)
Core::open(CoreConfig{store, registry, clock, appliers, defaults, capabilities}) -> Result<(Core, Vec<Notice>), SettingsError>
core.get(key)  core.set(&Caller, key, Value) -> Result<bool,_>  core.reset(&Caller, key)
core.list(&Caller, Option<panel>) -> Result<Vec<PanelInfo>,_>
core.confirm(Option<key>) / core.revert(Option<key>) -> Result<u32,_>
core.set_displays(&Caller, &[DisplayDescriptor]) -> Result<SetDisplaysReply,_>
core.set_capabilities(Capabilities)  core.tick()  core.next_deadline()  core.take_events() -> Vec<Event>  core.flush()

// Appliers
trait Applier: Send { fn apply(&mut self, change: &Change{key, template, instance, value, provisional}) -> Result<(), ApplyError> }
Appliers::new().with(Domain::Display, Box::new(applier)).with_all(&cloneable)

// Server
Server::start(ServerParts{bus, core, access, clock, notices, on_error, register_wait}) -> Result<Server, BusError>
server.tick() (manual clocks)  server.stats()  server.wait()  server.stop()
```

### Bus contract (service `settings`, `ultar_bus::messages::settings`, `settings_ext.rs`, `settings_access.rs`)

`settings.get` (`Get`→`GetReply`), `settings.set` (`Set`→`SetReply`), topic `settings.changed` (`Changed`).
Note: `GetReply.value` is always `Some(value in effect)`; an undeclared key is the error `UNKNOWN_KEY`, not `None`.
`SettingValue` has the variant `List(Vec<String>)`. Further (`settings_ext.rs`):
   calls `Reset`→`ResetReply{changed}`, `ListRequest{panel}`→`ListReply{panels: Vec<PanelInfo>}`,
   `Confirm{key: Option}`/`Revert{key: Option}`→`PendingReply{resolved}`, `SetDisplays{displays: Vec<DisplayDescriptor>}`→
   `SetDisplaysReply{combination, ids, first_time}`, `Shutdown`→`()`;
   topics `settings.pending` (`PendingConfirmation{key,value,previous,seconds}`), `settings.pending_resolved`
   (`PendingResolved{key,outcome,value}`, outcomes `Kept, Reverted, TimedOut, RevertedAtStart, DisplaysChanged`),
   `settings.store_report` (`StoreReport{notices}`, **retained**),
   `settings.write_state` (`WriteState{failed, code, text}`, **retained**, since 2026-12-21: a write that failed
   after the call was answered – disk full, folder not writable – is `failed: true` with `code::STORE_FAILED` and
   the text `settingsd.error.store_failed`; the values stay in effect and queued, retried with growing pauses; the
   next write that works publishes `WriteState::default()` once);
   data types `PanelInfo`, `ItemInfo`, `ItemKind`, `ChoiceInfo`, `RiskInfo`, `ScopeInfo`, `StoreNotice`, `StoreNoticeKind`;
   module `code` with the service error codes 1–11 carried as `ErrorCode::Service(n)`:
   `UNKNOWN_KEY, TYPE_MISMATCH, OUT_OF_RANGE, INVALID_VALUE, UNAVAILABLE, UNKNOWN_INSTANCE, NOT_PENDING, LIMIT,
   APPLY_FAILED, STORE_FAILED, BAD_REQUEST`. "Not permitted" is the existing `ErrorCode::PermissionDenied`.

`StoreNotice.text` is a `Text` with key `settingsd.store.<kind>` and the arguments in the order *file, detail*
(the catalog entries name them `{file}` and `{detail}`).

#### Narrow right for the sign-in screen

`settings.set_accessibility {key, value}` → `SetReply` and `settings.accessibility {}` →
`AccessibilityReply {values: [(key, value)]}` (messages in `ultar_bus::messages::settings`,
`settings_access.rs`). Only keys under `accessibility.` (lower-case words, ≤ 128 bytes) are
accepted; any other key answers `PermissionDenied` before the schema is asked. Types, ranges and
risk classes are the schema's (a wrong type answers `Service(TYPE_MISMATCH)`). The bus policy
gives these two methods – and nothing else of `settings` – to `system.lock`
(`server/accessibility.rs`, test `tests/accessibility.rs`).

### Wiring

Policy rules (same file for `ultar-busd` and `ultar-settingsd --policy`; the shipped rules are in
`rootfs/etc/ultar/bus-policy.toml` – the following shows the pattern):

```toml
[[rule]]
identity  = "system.settingsd"
register  = ["settings"]
publish   = ["settings.*"]
subscribe = ["devices.*"]

[[rule]]                       # display service / compositor
identity  = "system.displayd"
call      = ["settings.set_displays", "settings.admin"]

[[rule]]                       # every app: read and follow
identity  = "app.*"
call      = ["settings.get", "settings.list"]
subscribe = ["settings.*"]

[[rule]]                       # the Settings app: everything, administrator
identity  = "app.settings"
call      = ["settings.*"]
```

Real appliers: construct `Appliers` with one `Applier` per `Domain` (`Display, Appearance, Shell, Windows,
Notifications, Power, Locale, Time, Privacy, Account`) in the daemon (`daemon::open_core`); today the daemon registers
none (consumers follow `settings.changed`) or the logging applier with `--log-apply`.
Device-computed defaults beyond the display ones: implement `DefaultProvider` and pass it as `CoreConfig::defaults`.
New settings: add a `SettingDef` in `src/seed/*` **and** label/description (and choices) in all three catalogs – the
seed tests fail otherwise. Renaming/removing a stored key: raise `SCHEMA_VERSION` and add a `Migration`.

CLI: `usettings [--socket PATH] [--lang ar|en|de] [--token T] get KEY | set KEY VALUE | reset KEY | list [PANEL] |
watch [--count N] | confirm [KEY] | revert [KEY]`; exit 0 / 1 (service) / 2 (usage).

### Seed schema

The table lists the panels of the first seed (270 settings). The schema has 287 settings today
(`src/seed/tests.rs`); the assistant panel, for one, has 21. The authoritative list is `seed::definitions()`.

| Panel | Count | Keys |
|---|---|---|
| display | 23 | `display.mode`, `.mirror_displays`, `.single_display`, `.primary`; per display `position_x/y`, `resolution`, `scale`, `refresh_rate`, `variable_refresh`, `orientation`, `hdr`, `color_profile`, `brightness`, `overscan`; `display.night_light.{enabled,schedule,start,end,temperature}`, `display.remember_window_positions`, `display.auto_brightness` (needs `sensors`), `display.lid_close_with_external` |
| appearance | 9 | `appearance.theme` (dark), `.accent_color` (gold), `.wallpaper.{mode,picture,custom_path,slideshow_folder,slideshow_minutes}`, `.font_size`, `.icon_size` |
| desktop_bar | 15 | `bar.layout` (`bottom_bar` standard, `top_bar_dock`), `bar.icon_alignment` (center/start), `bar.displays`, `bar.autohide`, `bar.show_trash`, `bar.show_volumes`, `dock.position`, `dock.size`, `desktop.icons.{enabled,size,start_corner}`, `bar.clock.show_{seconds,weekday,date,hijri}` |
| windows | 8 | `windows.edge_snap`, `.snap_suggest`, `.switch_current_workspace_only`, `.hot_corner`, `.focus_mode`, `workspaces.{mode,count,primary_display_only}` |
| notifications | 11 | `notifications.do_not_disturb`, `.dnd_schedule.{enabled,start,end}`, `.lock_screen.{show,show_content}`, per app `enabled, banner, sound, lock_screen, important` |
| power | 12 | `power.mode`, `.charge_limit.{enabled,percent}`*, `.screen_dim_after`, `.screen_off_after`, `.suspend_after_ac`, `.suspend_after_battery`*, `.button_action`, `.lid_action`, `.auto_saver.{enabled,percent}`*, `.show_battery_percent`* (*battery) |
| region | 9 | `region.language`, `.format.{date,numbers,currency,measurement,paper}`, `.first_weekday`, `.calendar`, `.month_names` |
| date_time | 5 | `datetime.automatic`†, `.timezone.automatic`†, `.timezone.name`†, `.clock_format`, `.hardware_clock`† († admin) |
| privacy | 14 | master switches `privacy.camera`, `.microphone`, `.location`, `.sensors`, `.network` (confirm 15 s); `.tracker_blocking`, `.diagnostics`, `.allow_unsigned_packages`†, `.lock.{after,on_suspend}`, `.file_history`, `.auto_clean.{trash,temp,after_days}` |
| account | 6 | `account.calls` (off), `.vpn`, `.store_purchases`, `.backup`, `.mesh_over_internet`, `.server`† |
| mobile | 9 | `mobile.data`, `.roaming`, `.network_type`, `.network_selection`, `.apn`, `.data_sim`, `.data_limit.{enabled,megabytes}`, `.sim_pin`† (panel needs `modem`) |
| search | 10 | `search.source.{apps,settings,files,calculator,characters,store,commands}`, `.file_places`, `.arabic_variants`, `.history` |
| apps | 15 | `apps.default.{web,mail,calendar,music,video,photos,documents}`, `.removable_media`, `.autostart`; per app `apps.right.<id>.{camera,microphone,location,files,network,background}` |
| pointer | 10 | `pointer.primary_button`, `.speed`, `.acceleration`, `.natural_scroll`, `.size`, `.touchpad.{tap_to_click,two_finger_scroll,natural_scroll,disable_while_typing,gestures}` |
| keyboard | 10 | `keyboard.input_languages`, `.switch_shortcut`, `.per_window`, `.compose_key`, `.repeat.{enabled,delay_ms,per_second}`, `.on_screen`, `.suggestions`, `.autocorrect` |
| printers | 7 | `printers.discover`, `.default`, `.paper`, `.duplex`, `.quality`, `.greyscale`, `.scan_resolution` |
| colour | 4 | `colour.management`, `.profile`, `.intent`, `.calibration_reminder_days` (needs a display) |
| accessibility | 20 | the four sign-in switches `accessibility.{large_text,high_contrast,screen_reader,on_screen_keyboard}` (moved here from appearance, keys unchanged), `.zoom`, `.zoom_percent`, `.reader_rate`, `.large_pointer`, `.reduce_motion`, `.colour_filter`, `.visual_alert`, `.mono_audio`, `.captions`, `.sticky_keys`, `.slow_keys`, `.bounce_keys`, `.mouse_keys`, `.dwell_click`, `.double_click_ms`, `.show_in_bar` |
| sharing | 10 | `sharing.device_name` (host name), `.visible`, `.networks` (private/all), `.files`, `.files.folders`, `.files.read_only`, `.files.password`, `.media`, `.screen` (switch only), `.ssh`† |
| users | 7 | `users.list_on_login`, `.guest`†, `.auto_login`†, `.new_kind`†, `.parental`†, `.parental.{from,until}`† |
| storage | 6 | `storage.clean_old_updates`, `.clean_downloads`, `.clean_downloads_days`, `.low_space_percent`, `.automount`, `.trim` |
| updates | 8 | `updates.auto_system`, `.auto_apps`, `.window.{from,until}`, `.channel`†, `.metered`, `.offline_usb`, `.notify` |
| backup | 8 | `backup.enabled`, `.target`, `.target_path`, `.folders`, `.schedule`, `.time`, `.encrypted`, `.keep_versions` |
| mesh | 10 | `mesh.enabled`, `.visible`, `.share_compute`, `.share_compute.{on_power_only,percent}`; per paired device `mesh.device.<id>.{view,control,files,compute,sound}` |
| assistant | 10 | `assistant.enabled`, `.wake_word`, `.wake_phrase`, `.voice`, `.model`, `.model_place`, `.see_screen`, `.act`, `.check_links`, `.history_days` |
| cells | 6 | `cells.enabled`, `.network`, `.gpu`, `.upload_log`, `.storage_gb`, `.containers`† |
| emergency | 8 | `emergency.number`, `.contact_name`, `.contact_phone`, `.on_lock_screen`, `.medical`, `.sos_light`, `.key_escape`, `.power_presses` |

The domains of the panels modem, search, apps, input, printing, sharing, users, storage, update, backup,
mesh, assistant, cells, emergency, accessibility have no applier in settingsd: their services follow
`settings.changed`.

Confirm-or-revert (15 s): mode, mirror set, single display, primary, position, resolution, scale, refresh rate,
orientation, network master switch (11 declarations). Computed from device: primary, single display, position,
resolution, scale, refresh rate.

## Behaviour and limits

- **Keys** are bus-style names (`a-z 0-9 _ -`, dot separated, ≤128 bytes). `<id>` in a declaration stands for one
  display (`display.<id>.scale`, only for connected displays) or one app (`notifications.app.<id>.sound`, any id).
  i18n keys follow from the key without `<id>`: `settings.<key>.label`, `.desc`, `.choice.<choice>`; panel titles
  `settings.panel.<panel>`.
- **Rejections are typed**: unknown key, unknown display, type mismatch, out of range / off step, invalid choice or
  format, missing capability, not permitted, nothing pending, limit, applier refused, store failed.
  A whole number is accepted for a fractional setting; nothing else is converted.
- **Order of a set**: validate → applier of the setting's domain → store in memory → events published (confirmed) →
  reply. A caller holding its reply can rely on `settings.changed` being routed already. If the applier fails, nothing
  is stored or announced and the caller gets `APPLY_FAILED`.
- **Store**: directory given at start with `system.toml`, `user-<name>.toml`, `displays.toml` (one table per display
  combination), `pending.toml` (journal) and `quarantine/`. First line `#ultar-settings crc32=<8 hex>` over the TOML
  body. Writes: temp file + fsync + rename + directory fsync. A file that is cut, altered, not UTF-8, larger than
  4 MiB or from a newer schema → copy in `quarantine/<file>.0` (5 kept per file), defaults, notice; older schema →
  migrations, notice; undeclared key / invalid value / wrong scope → dropped, notice. Notices go to stderr (daemon)
  and to the retained topic `settings.store_report`. **The files cannot be edited by hand** (checksum) – use `usettings`.
- **Coalescing**: the first change starts the delay (daemon default 250 ms, `--write-delay-ms`, max 60 s); later
  changes do not extend it; one write per touched file. Failed writes are retried after 50 ms doubling to 30 s.
  `settings.shutdown` and `Server::stop` write everything first.
- **Confirm or revert**: the journal entry is written durably *before* the applier is called; the provisional value
  lives in memory only and is stored on `confirm`. Timeout, `revert`, or setting the previous value again restore
  the stored value through the applier and publish `settings.changed` + `settings.pending_resolved`. A second change
  while pending keeps the original "previous" and restarts the 15 s. At most 32 changes pend at once.
  **Restart while pending**: on start every journal key gets its stored value applied again and announced
  (`RevertedAtStart`), then the journal is cleared.
- **Display combinations**: display id = manufacturer-product-serial from the display's own data (connector only when
  it reports nothing; identical displays are told apart by connector), combination id = FNV-1a of the sorted ids
  (`c-<16 hex>`, part of the file format). `settings.set_displays` (administrator, i.e. the display service) switches
  to the combination: all its values are applied, differing ones announced. First time: extend, primary = built-in
  display (else first by id), side by side from the primary, element size from DPI (25 % steps), preferred
  resolution and refresh rate. 64 combinations are remembered (least recently used goes), 16 displays per combination.
  Pending display changes are dropped (`DisplaysChanged`) when the set of displays changes; the same set reported
  again keeps them. After a restart the combination used last is assumed until the display service reports.
- **Listing**: panels by `ultar_profile::visible_panels` (my panels map to `Display, Appearance, Power, Language,
  DateTime, Security, Accounts`); the three panels the profile crate does not know (desktop bar, windows,
  notifications) follow "needs a display" for the first two. Items need their own capabilities (no battery → none of
  the 6 battery keys). Each item carries label/description keys, kind with limits and choices, value, default, risk,
  scope, `writable` for this caller, `pending`. Per-app families are listed as one template item (`<id>` in the key)
  plus at most 128 apps with stored values.
- **Capabilities**: from `--profile FILE` (TOML of `DeviceProfile`) at start, then from the retained topic
  `devices.capabilities` (ids parsed with `ultar_profile::Capability::parse`; `display` / `external_display` set the
  display count). Displays reported through `set_displays` count as well.
- **Permissions**: the broker decides who may call `settings.set` etc. An identity that the bus policy lets call the
  pseudo method **`settings.admin`** is an administrator (the method itself does not exist): only administrators may
  change `AdminOnly` settings, call `set_displays` and `shutdown`. `--allow-all` makes everyone an administrator.
  Before the risk class, `Caller::may_write` closes settings to one identity (since 2026-12-10, remediation plan 5.2,
  SECURITY-AUDIT S-04): the helper `system.agentd` never changes the panel `assistant`, keys `assistant.*` or any
  setting kept per app or device (`InstanceKind::App`: `apps.right.<id>.*`, `mesh.device.<id>.*`,
  `notifications.app.<id>.*`) – not even as an administrator – and sees them as not writable in `settings.list`
  (`core/tests/helper.rs`; the busd test `the_helper_is_no_settings_administrator`).

### Limits

- The daemon registers no real applier (consumers follow `settings.changed`) or the logging applier with
  `--log-apply`; "revert" therefore means that the old value is announced again.
- Changes younger than the write delay (250 ms) are lost on SIGKILL; a clean stop (stop signal or
  `settings.shutdown`) writes everything first. Provisional changes survive a kill correctly.
- **Values per person (OFFEN-PLAN 1.6, owner's decision 21.12.2026; Linux 21.12.2026).** The scope decides:
  `Scope::User` values are kept per person, `Scope::System` (network, updates, power mode, the device's privacy
  switches, sharing, users, mobile, storage, printers, cells, emergency, date/time zone) and the display
  combinations stay shared (`seed/tests.rs` `personal_values_per_person_device_values_shared`). Whose values are
  in effect follows the person in front: the service subscribes to the retained `session.state` (only
  `system.sessiond` may publish it; busd policy test) and calls `Core::set_person` (`core/person.rs`). Apps carry
  no person in their bus identity; every caller reads and changes the values of the person in front and cannot
  name another person – no bus message changed. Files: `person-<name>.toml` per person; `user-<--user>.toml`
  (`user-default.toml`) holds the values while nobody is signed in and is the **starting point**: a person without
  a file gets a copy of it, written at the next write (migration: nothing from before is lost; it also means a
  person created later starts from these values). What the lock screen changes through `login.access` while a
  person is signed in is stored for that person **and** in the default file (`Core::keep_for_sign_in`), so the
  sign-in screen shows it again after a restart (found 22.12.2026 by `vmware-input` usb-xga). A switch takes back provisional own values of the person
  before (`pending_resolved` `Reverted`), applies and announces (`settings.changed`) every own value that differs,
  the derived theme included, and keeps the file of the person before in memory until its changes are written
  (`MAX_PARKED` = 16). A name that cannot be a file name counts as nobody. The history (`history.bin` format 2,
  format 1 still read) notes whose own value a change was; `settings.history` and `undo` show a person only their
  own and the shared changes. Changes kept before 1.6 count as shared. No app runs behind the
  person in front: one person at a time, and signing out or switching ends the apps
  (`architecture/adr-personen.md`). The retained topic `settings.person` says whose values are in effect
  (`PersonValues`).
  QEMU 21.12.2026:
  `tools/kern-test/settings-e2e.sh` step "values per person" (settingstest publishes `session.state` on the session
  service's socket, Anna/Bert/nobody). Not run on the device.
- **A removed account** (`account.removed`, since 2026-12-25): `person-<name>.toml` is deleted and what the history noted as
  that person's own changes is forgotten; the name is never given again. Test `tests/person.rs`
  `nothing_of_a_removed_account_stays`.
- **Display geometry is not stored**: after a restart, until the display service calls `set_displays`, computed
  defaults (element size, resolution, position) of the assumed combination are the plain fallbacks (100 %, `auto`, 0).
  The values are applied again in full once the display service reports.
- **Applier failures at start and during a combination switch are only counted** (`CoreStats::apply_failures`) and
  reported through the error sink for timed-out reverts; there is no bus event for them.
- **A failed write after the reply** (disk full) is only logged by the daemon and retried; no bus event tells the
  shell. The value stays in effect in memory.
- **Event loss**: if publishing fails (bus down) the event is counted (`ServerStats::lost_events`) and not re-sent.
- **`settings.changed` is not retained** (as in the bus contract): a late subscriber must `get`/`list` first.
- **Cross-setting rules are not enforced** (e.g. `night_light.start` only meaningful with schedule `custom`,
  `account.server` "only while signed out" – the account service must enforce that; here it is `AdminOnly`).
- **Items that are actions or live state, not settings, are not in the schema**: identify/detect displays,
  battery level/history/health, night-light "now", wallpaper file picker, per-file-type defaults.
- Arabic and German texts were written by an agent and not reviewed by a native speaker.
- `ultar_settingsd::testdir` (temporary directories for tests) is a public module of the library because the
  integration tests need it.
- `docs/ui/inventory.toml`, which `docs/DESKTOP-SPEC.md` names, is not in the tree.

## Verification

`system/core/ultar-settingsd/tests/`: `service.rs` (real broker in process, token identities, manual clock),
`concurrency.rs` (50 clients, 50 keys; one ignored measurement), `power_loss.rs`, `e2e.rs` (real `ultar-settingsd`
and `usettings` binaries), `accessibility.rs`, `runtime.rs`, `review3_settingsd.rs`; unit tests in every module.
Not run again on 2026-12-05. Values per person (21.12.2026): `tests/person.rs` (real broker: Bert does not read Anna's
theme, Anna's value survives Bert's change and a restart, the history hides the other person's own changes; counter-
check: an app may not publish `session.state`), `core/tests/person.rs` (own files, migration of the default file,
provisional own value taken back, unusable names), `history_store` format 2 and format 1, `seed/tests.rs` scopes.

Covered as asked: schema validation · every seed key + choice + panel title in ar/en/de via `ultar_i18n::check_dir`
and per-key lookups, no stray `settings.*` text · power loss: a 100-odd byte file cut at **every** length, every byte
garbled with 5 patterns, old/new mixed at every offset, temp file cut at every length · coalescing (100 sets → 1
write, deadline not extended) · permissions (broker policy + risk class, three identities) · confirm/timeout/revert/
second change/limit/applier failure/restart (core **and** over the bus **and** `kill` of the real daemon) ·
combination profiles (home/office/road, order independence, restart) · capability filtering (no battery → no battery
keys, headless → no display panels, live `devices.capabilities`) · 50 concurrent clients · end to end.

Measured when written (`cargo test --release --test concurrency -- --ignored --nocapture`, one run, machine busy):
`get` 34 µs per call, `set` including the confirmed `settings.changed` 36 µs per call, `list` of all panels 371 µs /
15.8 kB. Static build (`RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --target

## Open

- see OFFEN-PLAN, section D – settings without a consumer (`storage.clean_old_updates`, `users.guest`,
  `emergency.power_presses`, `emergency.key_escape`, `users.parental*`), shown as "not yet available".
- see OFFEN-PLAN 8.2a, 8.2b – "metered" per network has no setting; sources of the network choice.
- see OFFEN-PLAN B6 – Arabic texts to be proofread by the owner.
- see OFFEN-PLAN 1.6 (rest: write failure after the reply; QEMU/device run of values per person).

## History

- First version: 270 settings in 27 panels; decisions taken where the specification was open: defaults
  `datetime.clock_format = h24`, `region.first_weekday = saturday`, `region.format.currency = SYP`,
  `datetime.timezone.name = Asia/Damascus`, `privacy.location = off`, `bar.clock.show_hijri = off`; accent colours
  `gold, blue, green, red, purple, teal`; power settings are device-wide but not admin-only; anyone allowed to
  call `settings.confirm` may confirm any pending change.
- 21.12.2026 (ENT-2): values per person (`core/person.rs`, `Store::switch_person`, history format 2).
- Round 3: `settings.set_accessibility` / `settings.accessibility` for the sign-in screen.
- 2026-12-21 (FN-11, branch `offen/fn11-apps`): topic `settings.write_state` (OFFEN-PLAN 1.6); Linux:
  `tests/service.rs` `a_write_that_fails_after_the_answer_is_announced_and_its_end_too` (a folder in the way of the
  file; counter-check: a write that works says nothing).
