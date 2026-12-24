# ultar-profile and ultar-hal – device profile and hardware traits

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-21 (which crates implement the traits, OFFEN-PLAN 4.14) / 2026-12-20 · checked against `main` 93c369e resp. f27261d · Evidence: Linux (crate tests with the mock backend)

## Purpose

`ultar-profile` answers what kind of device this is: edition, form factor, capabilities, the mode of the surface
and which settings panels are visible – pure logic without hardware paths. `ultar-hal` defines the traits behind
which hardware classes are reached, the choice among backends and a mock backend for tests.

## Structure

Crates `system/core/ultar-profile` (dependencies: `serde`, `toml`) and `system/hal/ultar-hal` (traits only,
`#![forbid(unsafe_code)]`, feature `mock`, off by default). Beside them in `system/hal/`: `ultar-hal-linux`,
`ultar-hal-gfx`, `ultar-hal-netlink`, `ultar-hal-system`, `ultar-sys`.

### `ultar-profile` – public API

| Item | Purpose |
|---|---|
| `Edition { Phone, Desktop, Server }` | Build/service preset only. `parse` (old aliases `handy`, `mobile`, `tablet`, `laptop`, `pc` kept), `as_str`, `key`, `label(Lang)`, `has_ui`, `matches(&[S])` |
| `resolve_edition(cmdline, env, file, detected)` | Order: `ultar.edition=` (last valid wins) > env > file (first non-comment line) > detected > `Phone` |
| `FormFactor { Phone, Tablet, Laptop, Desktop, Server, Board }` | `parse`, `as_str`, `key`, `label`, `edition_hint`, `from_edition`, `is_handheld` |
| `form_factor_from_chassis(u8)` | SMBIOS type 3 table (lock bit ignored) |
| `detect_form_factor(&DetectInputs)` | Kernel info > chassis > device tree + battery (tablet from 178 mm diagonal) > device tree alone (`Board`) |
| `edition_from_kernel_info(&str)` | Reads `edition=` / old `ausgabe=` of the Ultar kernel description |
| `Capability` (19 values), `CapabilitySet` (u32 bit set) | `of`, `all`, `with`, `insert`, `remove`, `set`, `contains`, `contains_all`, `intersects`, `union`, `missing_in`, `iter`; serialized as a list of names |
| `Capabilities { flags, display_count, memory_mb, cpu, primary_display }` | 5 fields; `CpuTopology { performance_cores, efficiency_cores, simd: SimdLevel }`, `DisplayGeometry { width_px, height_px, width_mm, height_mm, dpi }` |
| `DeviceProfile { device_id, form_factor, edition, capabilities }` | `to_toml`, `from_toml`, `from_toml_for_device` (rejects another device/kernel) |
| `device_id(model, kernel_id)` | `"<model> \| <kernel>"`, same format as the old `hw.rs` |
| `Mode { Mobile, Desktop, Headless }`, `ModePreference { forced, auto_switch }` | `choose_mode(&profile, &pref)` |
| `requirements_met(&CapabilitySet, &Capabilities)` | For app/panel/service manifests |
| `PanelId` (25 panels), `panel_rule`, `visible_panels(&Capabilities)` | Dynamic settings; keys `settings.panel.*` |
| `ProfileSource` trait, `MemorySource`, `detect(&dyn ProfileSource)` | Real source belongs to the HAL backend |
| `ProfileError`, `msg::{Lang, text, keys}` | Typed errors; ar/en/de table, Arabic first |

### `ultar-hal` – traits (all object-safe, `Send + Sync`, methods take `&self`)

`Display`, `Renderer`, `Input`, `Audio` (+ `AudioStream: Send`), `Power`, `Network`, `Wifi`,
`Bluetooth`, `Radio`, `Camera` (+ `CameraStream: Send`), `Sensors`, `Gnss`, `Haptics`, `Leds`,
`Storage`, `Tpm`.

Common types: `HalError` (9 variants, `Copy`, `key()`, `is_transient()`), `HalResult<T>`,
`Rect`, `Size`, `PixelFormat`, `Rotation` (incl. the old `phys_to_logical` mapping), `Level`
(permille, for brightness/volume/strength), ids (`DisplayId`, `InputDeviceId`, `EndpointId`,
`CameraId`, `SensorId`, `LedId`, `BlockDeviceId`), events (`DisplayEvent`, `InputEvent`).

### Backend selection

- `Backend`: `name()`, `probe()`, `system() -> SystemSummary`, one `Option<&dyn Trait>` per
  class (default `None`), `provides(DeviceClass)`. Implemented for `Arc<T>` as well.
- `ChoiceStore` trait (`recall`, `remember`, `forget`) + `MemoryChoiceStore`
  (`from_pairs`, `pairs`, `writes`).
- `BackendSet::select(candidates, &mut store)`: per class the remembered backend first and
  alone; otherwise the candidates in order; result written back. Each candidate is probed at
  most once, unneeded candidates are not probed. `reselect(class, &mut store)` probes afresh
  for one class. `chosen`, `selection`, `selections`, `candidate_names`, `store_error`.
  `BackendSet` itself implements `Backend`.
- `capabilities_of(&dyn Backend) -> ultar_profile::Capabilities`. A class counts only if
  usable (no touch screen → no touch, no battery → no battery, modem absent → no modem);
  a class that answers with an error counts as absent. NPU and fingerprint come from
  `SystemSummary::extra` because they have no trait.

### Mock backend (`ultar_hal::mock`)

`MockBackend` with presets `phone()`, `laptop()`, `server()` and `km_one()` (the planned KM One phone with every
part, its part list `KM_ONE_PARTS` and assumed values `KM_ONE_ASSUMED`; `devices/km-one/hardware.md`), plus `empty`, `full`,
`with_classes`, `named`, `set_probe_result`, `probe_count`, `set_class`, `set_system`.
Devices are public fields: `ui.{display, renderer, input, audio, camera, haptics, leds}`,
`links.{network, wifi, bluetooth, radio, gnss}`, `base.{power, sensors, storage, tpm}`.
Every device has `fail_next(HalError)` (one-shot) and scripting calls (plug and unplug a display, inject input,
add a network, set the modem state, set the battery).
Clocks and "random" numbers are fixed, so runs are reproducible.

### How other crates use it

- **devd**: builds the candidate list (device backend first, generic last), implements
  `ChoiceStore` on the stored device file (bound to `DeviceProfile::device_id`), calls
  `BackendSet::select`, then `capabilities_of(&set)` and `ultar_profile::detect` with a
  `ProfileSource` from the backend; publishes the `DeviceProfile` on the bus and repeats
  `capabilities_of` on hotplug events.
- **Services** (net, audio, power, radio …): take `&dyn Backend` and use `backend.wifi()` etc.
- **Platform**: `choose_mode(&profile, &pref)` after every profile change.
- **settingsd / app installer**: `visible_panels`, `requirements_met`.
- **Tests of any crate**: `ultar-hal = { ..., features = ["mock"] }` as dev-dependency.
- **init / service files**: `Edition::matches` for `editions = [...]`.

### Who implements what (code search 2026-12-21, `main` 93c369e)

- `ProfileSource` (`ultar-profile`): `MemorySource` (tests, development) and **`SystemSource`** in `ultar-hal-system`
  (reads `/proc/ultar/geraet` and the files of the running system; `SystemSource::running()` is used e.g. in
  `ultar-powerd`'s `examples/dienstetest`). The earlier note "no `ProfileSource` besides `MemorySource`" was wrong.
- `Backend` (`ultar-hal`): only `BackendSet` (the choice among backends), `MockBackend` and a test type. No real
  device backend implements the whole trait; services use the single traits directly.
- `ultar-hal-linux` implements `ultar_hal::Power` (`LinuxPower`, used by `ultar-powerd`) and its own sound trait
  `CardControls`; its other modules (block, rfkill, Bluetooth, uinput, V4L2, network interfaces, PTY) are wrappers with
  their own types, not `ultar-hal` traits.
- `ultar-hal-gfx` implements `ultar_hal::Display` (`fbdev`, `decon`) and `ultar_hal::Input` (`Evdev`).
- `ultar-hal-netlink` implements no `ultar-hal` trait (rtnetlink/nl80211 for `ultar-netd`).
- `ultar-hal-system` implements `ProfileSource` and parses the kernel's device files (`hardware::device_info`, since
  2026-12-21 also the HDA interrupt line `ton-irq`).

## Behaviour and limits

### `choose_mode` rules (first match wins)

1. `forced` mode of the user. 2. Server form factor or edition → `Headless`.
3. Phone/tablet with external display or keyboard + pointer → `Desktop` if `auto_switch`, else `Mobile`.
4. Laptop with touch and no keyboard → `Mobile` if `auto_switch`, else `Desktop`.
5. Desktop → `Desktop`. 6. Board: no display → `Headless`; touch without keyboard → `Mobile`; else `Desktop`.

### Detection details

- No global cache and no file reading: the caller owns the source and the profile.
- Chassis 8/9/10/14/31/32 are `Laptop`, 30 is `Tablet`.
- Device tree without battery is `Board` with **no** edition hint, so the default stays `Phone`.
- A forced user mode overrides even "server → headless"; the tablet threshold is 178 mm diagonal;
  `WifiCredentials::validate` accepts 8–63 bytes without control characters (so Arabic passphrases work).

### Limits

- `impl Backend for` is found in the tree only for `BackendSet` and a test type (search on 4eee87dd); how the
  crates `ultar-hal-linux`, `ultar-hal-gfx`, `ultar-hal-netlink` and `ultar-hal-system` relate to the traits is
  unchecked.
- A file-backed `ChoiceStore` exists in `system/core/ultar-devd/src/store/file.rs`; a `ProfileSource` other than
  `MemorySource` was not found.
- Both crates carry their own ar/en/de `msg` table; panel titles (`settings.panel.*`) are keys only.
- **Capabilities without trait**: fingerprint and NPU have no HAL trait.
- **Traits are synchronous.** `Input::poll` has a timeout; an fd or async interface for the
  compositor event loop is not designed. `Radio` covers state only (no calls, SMS, data,
  USSD); `Bluetooth` covers power and scan only (no pairing); `Wifi` has no saved-network
  list. These were outside the requested scope.
- **`Display::present`** takes a borrowed CPU frame; buffer sharing with a GPU renderer
  (dmabuf) is not modelled. `Renderer` is a capability query only.
- **Mock TPM is not cryptographic** (documented in the type); sealing only binds a blob to
  register values so that callers can be tested.

## Verification

`system/core/ultar-profile/tests/profile_flow.rs`; `system/hal/ultar-hal/tests/` (`backend_set.rs`,
`capabilities.rs`, `mock_base.rs`, `mock_links.rs`, `mock_ui.rs`); unit tests in both crates. Not run again on
2026-12-05. Nothing of the mock proves hardware.

## Open

- see OFFEN-PLAN KM-1.

## History

- `ultar-profile` replaced `ultar-edition`: `resolve`/`resolve_auto` → `resolve_edition`, `from_chassis` →
  `form_factor_from_chassis` + `edition_hint`, `erkennen` → `detect_form_factor`.
