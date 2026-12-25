# ultar-driverpkg and ultar-devd – driver packages and the device logic

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-05 · checked against `main` 4eee87dd · Evidence: Linux (crate tests); the packages are used by the running daemon (`docs/integration/ultar-devd-daemon.md`)

## Purpose

`ultar-driverpkg` defines the signed driver package (`.utr`), its manifest, the signed index of a depot and the
deterministic matching of devices to drivers; `udrv` is its command line. `ultar-devd` (library part) is the
runtime logic on top: probe candidates, remember what worked, quarantine what failed, switch and roll back. The
daemon around it: `docs/integration/ultar-devd-daemon.md`. Machines the matching is tested against:
`docs/DRIVER-TARGETS.md`.

## Structure

Crates `system/core/ultar-driverpkg` (library + bin `udrv`) and `system/core/ultar-devd`. Dependencies of
`ultar-driverpkg`: `ed25519-dalek 2`, `sha2 0.10`, `rand 0.8`, `base64`, `hex`, `tar` without default features,
`flate2` rust backend, `serde`, `toml 0.8`.
No own cryptography, no `unsafe` (`#![forbid(unsafe_code)]`), no `-sys` crates in the tree.

### Package format `.utr`

Outer tar (uncompressed) with exactly three entries – anything else is rejected:

```
ultar-driver.toml   manifest
payload.tar.gz      module / firmware / HAL configuration
sig.ed25519         "<key id>\n<base64 signature>\n"
```
Signed message: `"ultar-driver-v1\n<sha256(manifest)>\n<sha256(payload)>\n"`.
Key id = first 16 hex digits of SHA-256 of the public key (same as `.uap`).

### Manifest (English keys)

```toml
id = "gen-intel-eth"            # [a-z0-9][a-z0-9_-]{0,63}
version = "1.2.0"               # semver, own parser/ordering (pre-release supported)
class = "net"                   # display input audio net wifi bluetooth storage modem camera sensor platform bus security other
kernel_abi = ["ultar-kern-abi-1", "linux-6.8.0-*"]   # trailing * allowed
origin = "workshop"             # hand | workshop | vendor
rank = 50                       # -1000..=1000, default 0
name_key = "driver.gen-intel-eth.name"        # i18n KEY, literal text is rejected
description_key = "driver.gen-intel-eth.description"   # optional
[match]
pci = ["8086:0d4c", "8086:*"]   # vendor:device, device may be *
pci_class = ["0c0330"]          # 2/4/6 hex digits, prefix match
usb = ["8087:0026"]
usb_class = ["e00101"]
dt = ["samsung,decon"]
acpi = ["PNP0C0A"]              # compared upper-case
dmi = ["ThinkPad P1*"]          # machine model globs; restricts AND prefers the driver
platform = ["ps2"]              # named devices without bus id
[content]
module = "drivers/gen_intel_eth.uko"
firmware = []
hal_config = ""
```
Unknown keys, duplicates, bad patterns, absolute/`..` content paths, missing match rule or content are
typed `ManifestError`s. Content paths must exist in the payload (checked at pack **and** verify).

### Public API of `ultar-driverpkg` (re-exported from the crate root unless a module is named)

- `keys`: `PrivateKey::{generate, from_hex, to_hex, public, sign}`, `PublicKey::{from_hex, to_hex, key_id, verify}`,
  `TrustedKeys::{new, parse, insert, find, len, is_empty}`, `sha256_hex`.
- `sign`: `package_message`, `index_message`, `SignatureBlob::{create, parse, encode, check}`,
  `SignatureError::{Malformed, NoTrustedKeys, UntrustedKey{key_id}, Invalid}`.
- `package`: `pack(manifest, payload, &key, &limits) -> Vec<u8>`, `read_package`, `verify(bytes, &trusted, &limits)
  -> VerifiedPackage` (`.manifest`, `.key_id`, `.entries`, `.payload()`, `.unpack(dest)`), `info`, `assemble`,
  `Limits` (manifest 64 KiB, payload 256 MiB, signature 1 KiB, unpacked file 256 MiB / total 1 GiB, 4096 entries),
  `PackageError` – distinct variants: `Unsigned`, `Signature(UntrustedKey)` (foreign key),
  `Signature(Invalid)` (tampered), `AbsolutePath`, `PathTraversal`, `UnsafeEntryType` (links, devices),
  `TooLarge{part, limit}`, `TooManyEntries`, `DuplicateEntry`, `UnexpectedEntry`, `MissingContent`, …
- `payload`: `build_payload(dir)` / `build_payload_from(files)` (reproducible), `list_payload`, `unpack_payload`
  (validates everything first, writes nothing on error, never writes through symlinks), `normalize_path`.
- `manifest`: `Manifest::{parse, from_bytes, supports_kernel}`, `MatchRules`, `Content`; `DriverClass`, `Origin`.
- `hardware`: `HardwareId::{Pci{vendor,device,class,subsys}, Usb{vendor,product,class}, Dt, Acpi, Platform}`,
  `DeviceDescriptor{address, primary, aliases, label, machine}` + `identity()`.
- `matching`: `candidates(&device, &index, kernel_abi) -> Vec<Candidate>`. Order: exact id > vendor wildcard >
  class (longer prefix first) → machine-tuned (`dmi`) → rank → version → id → file. Fully deterministic.
- `index`: `DriverIndex::{new, parse, parse_verified, to_toml, sign, entries, get, find, hits, retain_files}`,
  `IndexEntry::{from_package, check_file}` (file name, sha256, size, key id, manifest). Hash-map lookup per
  bus (exact id / vendor / class prefix) and per name space.
- `depot`: `scan_directory`, `write_signed_index`, `load_signed_index` (files `index.toml` + `index.toml.sig`,
  message `"ultar-driver-index-v1\n<sha256(index)>\n"`), `resolve(devices, index, abi) -> Plan`
  (`devices[].{chosen, alternatives}`, `driverless()`, `blueprint_requests()`),
  `select_for_install(&plan, all) -> InstallSelection{packages, index_files}`.
- `hwlist::parse_hardware_list` – text format for `udrv match` (documented in the module).
- `cli::run` / `msg` – `udrv` and its ar/en/de tables (Arabic first, `ULTAR_LANG`).
- Every error implements `Coded::code()` (stable key such as `driverpkg.package.unsigned`); `Display` prints
  code + technical detail, user text comes from `msg::text(lang, code)`.

### CLI

```
udrv keygen
udrv pack <manifest> <payload-dir> <out.utr> <privkey>      # privkey: file with hex, or hex
udrv verify <file.utr> <trusted-keys-file>
udrv info <file.utr>                                         # display only, no trust
udrv index <dir> <privkey> [--trusted <keys-file>]
udrv match <index.toml> <hardware-list> [--abi <abi>] [--trusted <keys-file>]
```
`match` without `--trusted` prints a warning that the index signature was not checked.

### How other crates use it

- **Installer:** HAL inventory → `Vec<DeviceDescriptor>` → `load_signed_index(depot, trusted)` → `resolve` →
  show `Plan` (device · driver · alternatives; `blueprint_requests()` for "create workshop blueprint") →
  `select_for_install(plan, all)` → copy files, checking each with `IndexEntry::check_file`.
- **Installed system / loader:** `load_signed_index` → `index.retain_files(&present_packages)` → hand to
  `ultar-devd`; before loading a module: `package::verify(bytes, trusted, limits)?.unpack(dir)`.
- **Workshop:** writes the manifest next to the generated driver; `udrv pack`.

### `ultar-devd` – the logic

Pure runtime logic; everything external is a trait the daemon binary / HAL implements:

```rust
trait DriverLoader   { fn load(&mut self, &DeviceDescriptor, &Candidate) -> Result<(), LoadError>; fn unload(..); }
trait HealthCheck    { fn check(&mut self, &DeviceDescriptor, &Candidate) -> HealthVerdict; }  // Healthy(caps) | Unhealthy(f) | DeviceGone
trait ChoiceStore    { fn load(&mut self) -> Result<StoredState, StoreError>; fn save(&mut self, &StoredState) -> ..; }
trait CapabilitySink { fn emit(&mut self, CapabilityChange); }                                  // → ultar-bus
```
`DeviceManager::new(Config::new(kernel_abi), index, loader, health, store, sink)`, then:

- `handle_event(DeviceEvent::Added(desc) | Removed(address)) -> Result<ProbeReport, DevdError>`
- settings panel: `devices() -> Vec<DeviceView>` (device, phase, active driver, capabilities, alternatives with
  quarantine reason, roll-back target), `switch_driver(address, &DriverKey)`, `roll_back(address)`,
  `clear_quarantine(&QuarantineFilter::{All, Device, Driver})`, `rescan(address)`, `replace_index(index)`,
  `quarantine()`, `state()`, `phase(address)`, `store_error()`.
- `ProbeReport`: phases entered, every attempt with outcome, active driver, `used_remembered`,
  `remembered_failed`, `restored`, `store_error`.
- `StoredState::{to_toml, from_toml}` is the on-disk form (choices, previous, quarantine); `MemoryStore` included.

State machine (`fsm::transition`, total over 6 phases × 7 signals, table-tested):
`Detected →(CandidatesFound) Probing →(ProbeSucceeded) Active`; `Detected →(NoCandidates) NoDriver`;
`Probing →(CandidatesExhausted) Failed`; `Active →(SwitchRequested) Probing`; `NoDriver|Failed →(Rescan) Detected`;
any → `Removed` on `Unplugged` (terminal).

## Behaviour and limits

- Remembered driver is tried first and alone if it works (store is then not rewritten); if it fails it is
  quarantined, the search continues and the store is corrected (same principle as the old `hw.rs`).
- Quarantine is per device identity (`address=primary id`) **and** driver version; reason is typed
  (`load.init-failed`, `health.no-response`, …). A new driver version is tried again.
- `LoadFailure::PackageMissing` (package not copied to this system) skips without quarantine.
- Hot-unplug during load or health check: device → `Removed`, the driver is unloaded, failures recorded during
  that probe are discarded (they say nothing about the driver), the remembered choice is kept.
- `Config::last_resort_retry` (default on): when every regular candidate failed, quarantined drivers get one
  retry; one that works leaves quarantine. Prevents a transient fault from leaving a boot device driverless.
- Failed manual switch: requested driver is quarantined, previous driver restored (`restored = true`);
  if that fails too the remaining candidates are tried.
- Store errors never stop the daemon: decisions hold in memory, `store_error` reports it, the next
  successful save writes everything.

### Limits

- Class codes in the machine fixtures are assumptions: the two `hardware.md` files list vendor:device ids only
  (except NVMe 01:08:02); the audio controllers are 8086:06c8 = `040100` and 8086:7728 = `040300` by assumption,
  which is why `gen-hda` also matches both by id.
- Not in the fixtures: ThinkPad externals (DisplayLink dock, hubs, peripherals), Beelink Thunderbolt DMA
   functions (inventory gives no ids) and the ASMedia hubs (served by the xHCI bus driver).
- Neither test machine has AHCI; the `ahci` manifest is tested with a synthetic device.
- Manifest keys are English and the file is `ultar-driver.toml`; `origin` is `hand | workshop | vendor`; the index
  signature is a separate file `index.toml.sig` (`docs/PLAN.md` §5.1 shows an older form).
- The driver display-name keys (`driver.<id>.name`) are keys; whether their texts exist: unchecked.
- Subsystem ids (`subsys`) are carried in `HardwareId::Pci` but no manifest rule matches on them yet.
- Calls are synchronous; a slow load blocks the manager. No periodic health re-check of active drivers.

## Verification

- `system/core/ultar-driverpkg/tests/`: `cli.rs`, `depot.rs`, `machines.rs`, `manifest.rs`, `matching.rs`,
  `messages.rs`, `package.rs`, `payload.rs`; `system/core/ultar-devd/tests/`: `events.rs`, `manual.rs`, `probe.rs`,
  `store_faults.rs` (logic) and the daemon's tests. Not run again on 2026-12-05.
- `tests/machines.rs` asserts for the two inventories (`tests/fixtures/*.hw`):
- ThinkPad P1 Gen 3: 10 devices with driver (nvme, 3× gen-xhci, gen-intel-eth, intel-display-gen9, intel-wifi,
  intel-bt-usb, 2× gen-hda), 16 driverless (host bridge, LPC, NVIDIA GPU, UCSI, Thunderbolt controller + switch,
  2× I2C, SMBus, Genesys reader, thermal, MEI, SPI, AMT-SOL, camera, fingerprint).
- Beelink GTi15 Ultra: 10 with driver (2× gen-ixgbe, 2× nvme, 2× gen-xhci, intel-display-xe, gen-hda, intel-wifi,
  intel-bt-usb), 4 driverless (O2 Micro reader, NPU, fingerprint, USB audio).
- Not covered by tests: write-failure paths of `write_signed_index`, `CliError::Output`,
    `IndexError::Encode`, `PackageError::Archive` while assembling, `DevdError::Transition` and
    `DevdError::WrongPhase` from `switch_driver` (both unreachable through the public API today;
    `WrongPhase` is covered via `rescan`). `Lang::from_env` is covered only through `from_tag` and a manual run
    of the binary.

## Open

- see OFFEN-PLAN 1.2a – the hang in device detection on the Beelink.
- see `docs/TREIBER-STAND.md` (list B1–B12) for the state per driver; OFFEN-PLAN section 4 for the open driver work.
