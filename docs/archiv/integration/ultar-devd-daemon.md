# ultar-devd – the device daemon as a running service

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 (health re-check: Linux, `cargo test -p ultar-devd`) / 2026-12-05 · checked against `main` 4eee87dd · Evidence: device (`ultar-devd-seat` as uid 848 with only the kernel right `device_nodes`, Beelink, 2026-12-05; the daemon runs in the booted image); QEMU (`tools/kern-test/devd-qemu.sh`, a step of `ci.sh`)

## Purpose

`ultar-devd` reads the hardware from the kernel's sysfs tree, finds the signed driver package for each device,
confirms (or makes) the binding of the kernel's built-in driver, remembers choices and failures, and publishes
which capabilities the device has. It serves the Settings page for drivers (list, switch, roll back, rescan). A
second program, `ultar-devd-seat`, gives the seat's device nodes to the compositor's group. The logic and the
package format: `docs/integration/ultar-driverpkg-devd.md`; the kernel side:
`docs/integration/kernel-device-interfaces.md`; state per driver: `docs/TREIBER-STAND.md`.

## Structure

| Crate | Content |
|---|---|
| `system/hal/ultar-hal-system` | modules `hardware` (`sysfs.rs`, `device_info.rs`, `ids.rs`), `kernel_drivers`, `seat_nodes` |
| `system/core/ultar-devd` | pure logic (`manager.rs`, `fsm.rs`, `probe.rs`, `ops.rs`) plus `store/` (file store), `builtin.rs`, `caps.rs`, `bus/`, `daemon.rs`, `service.rs`, `depot.rs`, `msg.rs`, `cli.rs`, `runner.rs`, `seat/`; bins `ultar-devd`, `udevctl`, `ultar-devd-seat` |
| `system/core/ultar-bus` | `src/messages/device_service.rs` (contracts of the bus service `devices`) |
| `system/core/ultar-driverpkg` | package format and matching |

Service file `rootfs/etc/ultar/services/devd.toml`: user 804, no kernel right, `--depot /usr/lib/ultar/drivers
--keys /etc/ultar/trusted-keys --state /data/ultar/devd --bus /run/ultar/bus/devd.sock --policy
/etc/ultar/bus-policy.toml`.

The HAL reads only the kernel's sysfs device tree (`/sys/bus/{pci,usb,platform}`, driver register,
`bind`/`unbind`/`enable`/`ultar_enabled`, `/sys/kernel/ultar/driver_abi`, uevents with `SEQNUM`,
`ultar_probe`/`ultar_health`).

### Public API

### `ultar_hal_system::hardware`
- `HardwareReader::{running(), at(root), root(), device_info(), inventory()}`.
- `Inventory { devices: Vec<DeviceDescriptor>, machine, sources: Sources{sysfs_pci,sysfs_usb} }`.
  Addresses: `pci:bb:dd.f` (sysfs domain ≠ 0 kept: `pci:0001:02:00.0`), `usb:<sysfs name>` (`usb:1-2`). Devices sorted by address.
- `HardwareError::{NoSource, Io{path,kind}, TooManyDevices}` with `key()`. Files are read capped at 1 MiB, directories at 4096 entries.
- `device_info::KernelDeviceInfo::parse(text)` → `vendor`, `model`, `display`, `graphics`, `graphics_driver(v,d)`.
- `sysfs::{read_pci, read_usb, machine, pci_address}`.

### `ultar_hal_system::kernel_drivers`
- `KernelDrivers::read(&reader)` → `drivers()`, `driver(name)`, `exists(name) -> Option<bool>` (`None` = register not
  readable, absence proves nothing), `binding(address) -> BindState::{Bound{driver}, Failed{driver,error}, Unbound, Unknown}`,
  `register_complete`, `control: ControlInterface::{None, SysfsBind}`, `device_count()`, `health(address)`
  (`ultar_health` lines), `candidates(address)` (`ultar_drivers`), `bind_device(driver, address)`, `unbind_device(address)`;
  `KernelDriver{name, origin, bound, failed, unbind: Option<bool>, enabled: Option<bool>}`; `sysfs_pci_name(address)`.
- `kernel_abi(root)` (`ultar-kern-abi-<n>` from `/sys/kernel/ultar/driver_abi`, or `linux-<release>`), `ULTAR_KERNEL_ABI`;
  `uevent_seqnum(root)` (`/sys/kernel/uevent_seqnum`).

### `ultar_devd` (new parts)
- `store::file::FileStore::new(dir)` implements `ChoiceStore`; `take_events()`, `events()`, `saves()`, `path()`;
  `encode`/`decode`; `StoreEvent::Recovered{problem,kept}`, `StoreProblem::{Header,Length,Checksum,Body,UnsupportedVersion(n),TooLarge}`.
  File `state.toml`: header `# ultar-devd state v1 sha256=<hex> bytes=<n>` + `StoredState::to_toml()`. Write = temp
  file + `sync_all` + rename + directory sync. A damaged or newer file is moved to `state.toml.corrupt`, the daemon
  starts empty and reports it. Limits: file 4 MiB, 16 events, quarantine 4096 entries.
- `builtin::Builtin::new(reader, depot_dir, trusted)` implements `DriverLoader` **and** `HealthCheck` (clone it);
  `refresh()`, `set_trusted()`, `binding()`, `control_interface()`, `detail(address,&DriverKey) -> Option<LoadDetail>`, `forget()`.
  `LoadDetail::{PackageMissing, PackageRejected(code), WrongPackage, NoActivationRecord, BadActivationRecord,
  ProbeFailed(text), NotBound{kernel_driver,bound_to}, DeviceGone, Loaded{kernel_driver}}`.
- `bus::{BusSink, Publisher, MemoryPublisher, Published, UnservedDevice}`; `Publisher` is implemented for `ultar_bus::Client`.
- `daemon::{Daemon, DaemonConfig{root,depot,keys,state,kernel_abi}, StartError::{UnknownKernel,Hardware}, ScanResult}`:
  `Daemon::start(config, Box<dyn Publisher>)`, `list()`, `switch()`, `rollback()`, `clear_quarantine()`, `rescan(Option<&str>)`,
  `scan()`, `state()`, `state_saves()`, `capabilities()`, `kernel_control()`; `Daemon::register(&Client)`, `handle(request) -> Flow`, `serve(&endpoint)`.
- `depot::{load(depot,keys) -> DepotState{trusted,index,notices}, load_trusted_keys(dir)}`; `caps::{class_capability, hardware_hint}`;
  `msg::Messages`; `cli::{run, parse, execute, print_list, …}`; `runner::{run, parse}`.

### Bus contracts (`ultar_bus::messages::device_service`, service `devices`, all `VERSION = 1`)

`List → ListReply{devices: Vec<DeviceInfo>, notices: Vec<Text>, kernel_switch_supported}`, `Switch{address,driver,version}` /
`Rollback{address}` → `OperationReply{outcome: Outcome::{Done(Box<DeviceInfo>), Refused(Refusal)}, restored}`,
`ClearQuarantine{address,driver}` → `{released: Result<u32,Refusal>}`, `Rescan{address}` → `{devices: Result<Vec<DeviceInfo>,Refusal>, added, removed}`,
`Shutdown`. `Refusal{kind: RefusalKind, reason: Text}`; kinds `Unsupported, UnknownDevice, NotACandidate, Quarantined,
AlreadyActive, NothingToRollBack, WrongPhase, BadRequest, SystemUnreadable, Internal`.
Published topics (existing contracts): `devices.capabilities` (retained, complete set, one message per operation) and
`devices.driver_state` (`Active`, `Removed`, `Failed`, `Missing`; only changes).
Capability ids: profile names where they exist (`gpu`, `audio_out`, `wifi`, `bluetooth`, `modem`, `camera`, `sensors`, `npu`),
else the driver class (`net`, `storage`, `bus`, …). `Unavailable` + note `devd.capability.no-driver` = hardware present
(judged by class code) without working driver.

### Wiring

```
ultar-devd --depot <dir> --keys <dir> --state <dir> --bus <socket> [--root <dir>] [--kernel-abi <name>] [--once] [--lang ar|en|de]
udevctl [--bus <socket>] [--lang ar|en|de] list | switch <address> <driver> <version> | rollback <address>
        | rescan [address] | clear-quarantine [address [driver version]] | shutdown
```
- `--keys`: directory with `*.keys` files (one hex public key per line). `--depot`: `*.utr` + `index.toml` + `index.toml.sig`
  (index must be signed by a trusted key; it is limited to the packages present).
- Start order: connect to the bus (waits up to 30 s for the broker) → register service `devices` → enumerate → resolve →
  manage → publish → serve. Exit codes: 0 clean stop, 1 start/bus failure or refused operation, 2 usage.
- `--once`: no bus; prints the device list and exits (first check on a real machine).
- **Stop:** `udevctl shutdown` (bus method `devices.shutdown`) or a stop signal (`SIGTERM`/`SIGINT`, `src/runner.rs`).
  Every change is on disk by atomic replace before the reply.
- Bus policy needed: daemon identity `register = ["devices"]`, `publish = ["devices.capabilities", "devices.driver_state"]`;
  panel `call = ["devices.*"]`, `subscribe = ["devices.*"]`.
- Settings panel: subscribe to both topics, call `devices.list`; show `reason`/`notices`/refusals through their keys
  (catalogue: `system/core/ultar-devd/locales/*.ftl`, positional arguments are `{a}`, `{b}`; an argument of kind `Key`
  may be a `driverpkg.*` code from `ultar_driverpkg::msg`).
- Default bus socket of `udevctl`: `/run/ultar/bus/system.sock`.

## Behaviour and limits

Logic additions of the daemon: `LoadFailure::Unsupported` (`"unsupported"`), `AttemptOutcome::Unsupported` (passed
over, **no quarantine**),
`DriverLoader::can_switch(&mut self, device, target) -> bool` (default `true`), `DevdError::Unsupported{device,driver}`
(`devd.error.unsupported`) returned by `switch_driver`/`roll_back` before anything is unloaded,
`DeviceManager::store_mut()`, `store::MAX_QUARANTINE = 4096` (oldest dropped), `store.rs` → `store/mod.rs`.

### Stage A (drivers built into the kernel)

"Load" = read the package from the depot, verify its signature against the trusted keys, check that it is the
indexed driver/version, read `builtin/<id>.toml` (`kernel_driver = "..."`, unknown keys rejected), and confirm
through the HAL that this kernel driver is bound to the device. If it is not, and the kernel offers
`bind`/`unbind` (`ControlInterface::SysfsBind`), the loader binds it – after unbinding the current driver, which is only
done when the kernel reports a teardown path (`ultar_unbind = supported`) – and reads the kernel's state again.

| Situation | Result |
|---|---|
| kernel driver bound to the device | active; capability of the driver class published |
| kernel printed `FEHLER` for this driver on this device | `load.init-failed`, quarantined, reason carries the kernel text |
| signature/structure/record invalid, other package under the file name | `load.package-rejected`, quarantined, reason carries the exact code |
| package file not on the system | skipped, no quarantine |
| package without activation record (loadable `.uko`, stage B) | `Unsupported` outcome, no quarantine, reason `devd.reason.not-loadable` |
| package's kernel driver not bound, kernel can bind it (driver exists, matches, current driver unbindable) | bound through sysfs, then confirmed from the kernel's new state |
| package's kernel driver not bound and the kernel cannot bind it (or the bind did not take) | `Unsupported` outcome, no quarantine, reason `devd.reason.not-bound` |
| kernel health of the device (`ultar_health`): `probe` not `ok` or `media=failed` | health check fails (`SelfTestFailed`) |
| kernel runs the device with a driver that has no package (`bruecke`, `gen-smbus`, virtio) | `NoDriver`, reason `devd.reason.kernel-only` |
| **switch / rollback** to a package for the **same** bound kernel driver (other version, machine-tuned variant) | **works** (no kernel call needed) |
| **switch** to a package for another kernel driver | works when the current driver can be unbound (`ultar_unbind = supported`; list: `kernel-device-interfaces.md`); otherwise **`Unsupported`**, refused before anything is touched |

`unload` unbinds the package's kernel driver when it can be unbound safely. `ListReply::kernel_switch_supported` is
`true` when the kernel has the bind/unbind files. Between requests the daemon looks at `/sys/kernel/uevent_seqnum`
once per second and reads the hardware again when it changed (hot-plug, bindings changed by others).

### Devices on a USB4 port (since 24.12.2026)

`ultar-devd` holds the one right `device_consent` (`ultar-init` lets no other service keep it): it asks a person in the system dialog whether
this very device may be reached over PCIe, and passes the answer to the kernel. Contract, rules and evidence: `usb4.md`.

### Seat device nodes (`ultar-devd-seat`)

A second program of this crate, run as the service `seat` (`rootfs/etc/ultar/services/seat.toml`): on the Ultar
kernel its own user (848) with the single right `device_nodes` (on Linux, where rights do not survive the change of
user, still root), no bus; it reads `/sys` and `/etc/ultar/devd-seat.toml`, writes only seat nodes and
`/run/ultar/seat/modes`. It is apart from the daemon so the daemon keeps running as user 804 without rights.

| Node | Owner:group mode |
|---|---|
| `/dev/input/event*` of hardware | `root:seat` (812) `0660` |
| `/dev/input/event*` of a software device (sysfs below `/devices/virtual/`) whose `name` is in `virtual_allowed` | `root:seat` `0660` |
| any other software device, or an event node without a sysfs entry | `root:root` `0600` (fail closed) |
| `/dev/dri/card*`, `/dev/fb*` | `root:seat` `0660` |
| `/dev/uinput` | `root:root` `0600` |

* When: every node at start (after subscribing to device events, so nothing added in between is missed), then
  each `add`/`change`/`bind` event naming a seat node; lost events (`ENOBUFS`) → full scan. After giving an
  input node to the seat it writes `change` into the node's sysfs `uevent`, so the compositor (which rescans on
  that event) tries it again. Event contents only trigger a new evaluation; the decision comes from sysfs.
* Safety: only character devices, never through links, only below `/dev` directories of root that nobody else
  may change; the mode is narrowed first, then owner and group, then the final mode (no step grants more than
  start or end); every change is read back.
* Kernels: on Linux and on the Ultar kernel (device node modes, `kernel-compositor-gaps.md`, "Device nodes: owner, group, mode") owners and modes
  are kept (`modes` = `kept`); the compositor's group check then applies and its `kernel-gated` relaxation is
  unused. Older Ultar kernels refused `chown`/`chmod` below `/dev` (they gated the nodes by `raw_device` only):
  detected from that refusal on the Ultar kernel only (`kernel-gated`); a refusal on Linux, or any other error,
  is `failed` – the compositor then keeps its group check and opens nothing (fail closed). `--once` prints one
  line per node and the verdict.

### Limits

- Switching between kernel drivers works only where the current driver has a teardown path
  (`kernel-device-interfaces.md`); enabling/disabling drivers (`ultar_enabled`) is not used by the daemon.
- Health re-check (`src/recheck.rs`, OFFEN-PLAN 4.17): every active device is checked again every 10 minutes; a failed
  check is repeated after 30 s, and the second failure in a row quarantines the package and starts the next driver, as at the
  first start. The daemon still sleeps in one `poll`: it ends at the next check. A device that hangs without the kernel
  noticing (`ultar_health` stays `ok`) is not found.
- Health check = binding + the kernel's `ultar_health` (`probe`, `media`) + display path; link state is not judged.
- USB on the Ultar kernel: only the xHCI log lines, one controller counter, class mostly unknown; never checked on hardware.
- `DriverPhase::Loading` is never published (loading is synchronous inside one request).
- Capabilities carry presence only (no counts, DPI, link speed). Capabilities without a driver class (battery, touch …)
  are not this daemon's.
- Retained `devices.capabilities` is not re-published after a broker restart (the client reconnects, but the daemon
  gets no reconnect event); a `rescan` that changes the set or a daemon restart repairs it.
- A bus that never appears ends the daemon after 30 s with exit code 1 (not covered by a test).
- Firmware update, workshop blueprint export, loadable modules (stage B): not started.
- Remembered choices are bounded only by the 4 MiB file limit (a save beyond it fails with `devd.store.write-failed`
  and the daemon continues in memory); no pruning of devices that never return.
- The package is verified at load time only; nothing watches the depot for later replacement (harmless in stage A,
  must be revisited for stage B).
- Arabic and German texts were written by an agent, not reviewed by a native speaker. Driver display names
  (`driver.<id>.name`) are keys without texts (as recorded when written; unchecked on 4eee87dd).
- Seat: not tested on the Ultar kernel are the service reacting to a hot-plug event, a real DRM card and a real
  uinput device.

## Verification

- `system/core/ultar-devd/tests/`: `builtin.rs`, `e2e_machines.rs`, `e2e_faults.rs`, `e2e_bus.rs`, `e2e_tools.rs`,
  `service.rs`, `file_store.rs`, `store_faults.rs`, `events.rs`, `manual.rs`, `probe.rs`, `runtime.rs`,
  `stop_early.rs`, `seat.rs`, `bench.rs` (ignored measurement). Not run again on 2026-12-05.
- End-to-end cases (fake system root, depot packed and signed in the test with a throwaway key):
- (b) `e2e_faults`: manifest byte changed inside a signed package → `driverpkg.signature.invalid`, both NVMe drives
  driverless with reason, quarantine on disk, `storage` unavailable; repaired package + rescan → active again.
  Also: swapped package, package signed by a foreign key, missing file, tampered index, missing/garbage keys.
- (c) manual choice (`nvme 1.0.0` instead of `1.1.0`) and roll-back target survive restarts; second start writes nothing.
- (d) truncated / garbage / bit-flipped / newer-version state file → daemon works, notice, damaged file kept, valid
  file rewritten, next start clean; state directory unusable → runs in memory with notice.
- (e) `e2e_bus`, `e2e_tools`: real in-process broker; client lists, switches (success within the bound kernel driver,
  `Unsupported` otherwise, typed refusals), subscriber gets states and the retained set; `udevctl` in ar/en/de; the two
  **binaries as real processes** (start, list, switch, refused switch, shutdown with exit code 0).
- `tools/kern-test/devd-qemu.sh` (part of `ci.sh`) runs the static `ultar-devd
--once` on the Ultar kernel in QEMU: it reads the kernel's sysfs tree and driver ABI, finds a signed test package for
the e1000 whose driver was unbound before, binds `gen-intel-eth` through `/sys/bus/pci/drivers/gen-intel-eth/bind` and
lists the device as working; the kernel then reports it bound. The fixtures (`kernel_fmt.rs`, `sysfs_tree.rs`) now write
  the kernel's sysfs format. Seat in the same script: `fb0`, `input/event0`, `input/event1` set to `root:812 0660`,
  verdict `kept`.
- Seat tests: `src/seat/tests.rs` (configuration bounds, classification, real nodes via `mknod` as root, links and
  writable directories refused, verdict, state file, event parsing incl. 20 000 random messages with a fixed
  seed); `tests/seat.rs` (the program: `--once`, and as a service a node added later is set after a device
  event sent over netlink).
- Device (Beelink, image `634cfaa4`, 2026-12-05): `ultar-devd-seat` uid 848, only `device_nodes` (`docs/STAND.md`).
- Measured when written (release build, shared 2-core machine): start with remembered choices incl. signature
  verification of every used package 2.1 ms (14 devices) and 2.7 ms (26 devices).

## Open

- see OFFEN-PLAN 1.2a – the hang in device detection on the Beelink (start picture at 35 %), cause unexplained.
- see OFFEN-PLAN 5.5b – ask `drivers` through the helper on the device.
- see OFFEN-PLAN 7.2 – services that still run as root (the seat service is no longer one of them on the Ultar
  kernel).
- see OFFEN-PLAN 4.17.

## History

- First version read the kernel log (`/proc/ultar/protokoll`), because the kernel had no device list, no driver
  register and no bind/unbind; the kernel then got the sysfs interfaces
  (`docs/integration/kernel-device-interfaces.md`) and the log parser was removed.
- The seat service came with compositor review finding N14; since 2026-12-05 it runs as user 848 with the kernel
  right `device_nodes` instead of root.
