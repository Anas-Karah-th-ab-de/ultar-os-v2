# USB4 / Thunderbolt driver (Ultar kernel)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 · checked against `main` 2fa720c9 (branch `offen/w4-treiber`) · Evidence: device through VFIO (host router read and configured, 2026-11-30); device routers and tunnels only in the simulation; consent and hot plug behind a port to the outside in QEMU (TCG, 2026-12-24)

## Purpose

Area: drivers (kernel part), plan package **P5** (`claude/HARDWARE-REST-PLAN.md`). Target: **T2** Beelink GTi15
Ultra with the two integrated USB4 host interfaces `8086:7ec2` (NHI0) and `8086:7ec3` (NHI1) of the Core Ultra 9
285H; host router device id `0x7eb2` ("Gen14", USB4 2.0 router). Goal: USB4 docks, hubs and USB-C/Thunderbolt
monitors: find the routers behind the USB-C ports and build USB3, PCIe and DisplayPort tunnels. Own code from the
USB4 specification and register read-outs of the real router; Linux served only as a description.

## Structure

### Code

* `drivers/kernel/usb4` (no_std, no `unsafe`, 33 host tests): `crc` (CRC32C), `ctl`/`ctl_codec` (packets),
  `regs` (configuration spaces), `nhi` (rings and descriptors), `chan` (requests, answers, notices), `router`
  (read a router), `hopid`, `path`, `tunnel`, `ops` (router operations), `cm`/`cm_events` (connection manager),
  `consent` (who may have PCIe), `drom` (what a device calls itself), `leftover` (tunnels the firmware left), `report`; `sim` (fabric, Beelink host router, dock, simulated NHI). The tests run the whole stack, including
  ring wrap-around through the simulated host interface, lost frames, daisy chains and unplug.
* Kernel: `kernel/ultar-kern/src/drivers/usb4.rs` (PCI driver, MMIO, DMA pages, polling from `devices::poll` at most
  every 20 ms), `usb4_cmd.rs` (console, `/proc/ultar/usb4`, USB4TEST), `usb4_consent.rs` (level, allowed devices,
  `/sys/kernel/ultar/usb4`), `pcie/aussen.rs` (the root ports where tunnels end), `efi/startweg.rs` (the port the
  system was started through).
* `ultar-devd` (`external.rs`, `asking.rs`): asks the person, keeps the answer, tells the kernel.

#### Use

* Probing only reads. Start: console `usb4 start` (alias `thunderbolt`), the self test, or the file `ultar/usb4`
  with `on` on the start partition (looked for during the first 60 s).
* `usb4` / `cat /proc/ultar/usb4`: domains, routers, adapters, port states, tunnels, recent events.
* `usb4 pcie aus|fragen|an`: who gets PCIe: nobody, devices a person allowed (default), everybody (the bench).
* `usb4 ja <id>` / `usb4 nein <id>`: allows a device or takes that back; ids as `usb4` lists them.
* `udevctl external`, `udevctl allow|forbid <id>`: the same through the device service, which remembers it.
* `usb4 lesen <domain> <route> <r|a|p> <adapter> <offset> [n]`: raw configuration read (hex).
* `usb4 stop`: all tunnels down, rings off.

### Hardware of the host router (server3, read 2026-11-30)

Two domains, each one host router; nothing plugged in. Adapters of each host router:

| Adapter | Type | Notes |
|---|---|---|
| 1, 2 | lane (USB4 port 1) | 1 has the USB4 port capability; lane state `unplugged`, locked |
| 3, 4 | lane (USB4 port 2) | as 1, 2 |
| 5, 6 | DP IN | 16 buffers, hop ids up to 9 |
| 7 | host interface (upstream) | |
| 8, 9 | PCIe down | for USB4 port 1, 2 |
| 10, 11 | inactive | |
| 12, 13 | USB3 down | for USB4 port 1, 2 |

Router CS 1 `0x1003471b` (upstream 7, highest adapter 13), CS 4 `0x200010ff` (router USB4 2.0, the manager wrote
1.0), CS 6 router ready. Control path entry on lane 1, hop 1: `0x80040001 0x21000001`. PCI config `0xc8` =
`0x80000d01` (firmware ready), `0xdc` = 0. IOMMU: `00:0d.0` (Type-C xHCI), `00:0d.2`, `00:0d.3` form one group.
These values are the simulation's host router (`drivers/kernel/usb4/src/sim/build.rs`).

#### Learned on the hardware (.8, NHI group through VFIO, 30.11.2026)

1. The ring index dword (+8: consumer 15:0, producer 31:16) takes only **32-bit writes**; 16-bit writes were
   ignored (transmit frames never left).
2. Ring 0 must run in **raw mode** (options `0xc0000000`, as Linux programs it on the same machine); in frame mode
   the router never answered.
3. A host router fresh from reset answers **only its router space** until it is configured (topology id valid,
   router CS 3 bit 31); adapter and path requests are dropped without an answer. So: read the header, configure,
   then read the adapters (Linux does the same).
4. After Linux let go, router CS 4 reads `0x2000000a` (manager version 0) - the router starts unconfigured.
   CAPS `0x0000000c` (12 rings, version 0: no host router reset needed). PCI `0xc8` firmware ready stays set.
5. Linux on .8 (for comparison, read through `resource0`): ring 0 size 10, receive buffers 256 bytes, interrupts
   for transmit/receive ring 0 (`0x38200` = `0x1001`), DMA misc `0xff000816`.

## Behaviour and limits

### As a driver process (18.12.2026)

Where the owner names a host interface in `\ultar\treiberprozess` and the kernel can isolate it, the kernel
binds no driver and hands it over through `/dev/ultar/pci`; `ultar-usb4treiber` (service `usb4treiber.toml`,
uid 873, window `8086:fffe`) drives it with the same connection manager (`drivers/kernel/usb4` as a path
dependency): BAR 0 mapped, ring 0 in DMA buffers of the host interface's own IOMMU domain, polled every 20 ms.
The firmware handshake of the integrated host interfaces needs one write to PCI `0xdc`; the device handle
allows exactly that register of an Intel USB4 host interface and there only force power and the DMA delay
(`svcdev/pci/cfg.rs`). The process sets up USB3 and DisplayPort tunnels and **never PCIe tunnels**: those give
a device behind the cable DMA into the machine and need the kernel's PCI scan, so they stay with the kernel
driver. The console command `usb4` and `/proc/ultar/usb4` show only the kernel's domains; the
process writes its connection manager's log to its standard output. Proven by host tests only (QEMU has no
USB4 host interface).

### PCIe only after a yes (OFFEN-PLAN 4.10, decision of the session of 2026-12-24, open to the owner)

A PCIe tunnel gives a device a way into memory – as far as its IOMMU domain goes – and lets it name itself whatever it
likes, so that the kernel starts the driver for that name. USB3 and DisplayPort are given to everybody; PCIe only after a
person said yes to this very device.

**The device and its yes.** A device is known by the unique id of its router (ROUTER_CS_7/8). The kernel keeps up to 64 allowed
ids; a router whose id is not among them gets USB3 and DisplayPort, and its PCIe waits. Behind a device without a PCIe tunnel
there is none either. The id is what the device says about itself: a copy of a trusted dock would be let in as well. The
yes is a decision about plugs; the protection behind it stays the IOMMU.

**The ports.** The tunnels end at the processor's own root ports (`8086:7ec4`–`7ec7`: ports 0 and 1 of the first host
interface, 2 and 3 of the second; the ids of Alder Lake and Tiger Lake are listed too), and firmware may name more
(`_DSD`, `ExternalFacingPort`, read as data). Nothing behind such a port is used before the yes:

* at the start, what the firmware had already connected there is taken out of the device list before the IOMMU and the
  drivers see it, and decoding and bus mastering of the port go off;
* something plugged in is found by the slot (`kernel-device-interfaces.md`, "PCI hot plug") and left alone;
* the manager, when it starts, first takes down every tunnel the firmware left in the routers (`leftover.rs`): one of
  them would be a PCIe tunnel nobody said yes to.

Where the firmware built the tunnel and this manager does not run (it does not by default), nobody knows the device: the
yes is then one for the port (`00:07.0`) and ends when it is empty. One port is open from the start: the one the
system itself was started through (UEFI device path) – its disk brought the kernel and holds the system.

**The way of an answer.** `/sys/kernel/ultar/usb4` lists what waits (`device <id> waits <maker:model> <route> <name>`, `port
<address> waits`) and takes `allow <id>`, `forbid <id>`, `pcie ask`, `pcie off`, `start` (the manager); writing needs the kernel right
`device_consent`, which only `ultar-devd` holds. Every change is an event (`change`, subsystem `usb4`). `ultar-devd` asks with a
notification ("… wants direct access", Allow / Don't allow) – only while somebody is signed in and the screen is
unlocked, a yes pressed otherwise does not count –, keeps the answer in `external.toml` and tells the kernel at every
start. Other programs use `devices.external`, `devices.allow_external`, `devices.forbid_external` and the retained topic
`devices.external_state` (the two changes need `devices.admin`).

**A no** first lets go of what is in use behind the tunnel – file systems written out, drivers off –, then the tunnel
goes. While a file there is open it is refused (`EBUSY`) and nothing changes.

**Limits.** A host interface that is not in the processor (a card) has its tunnels end in a switch of its own; its ports are
guarded by the manager alone, not by `aussen.rs`, unless the firmware names them. A dock's PCIe parts plugged in before
the sign-in wait until somebody signs in. The driver process (below) never builds PCIe tunnels.

### Stages

| Stage | What | State |
|---|---|---|
| U0 | Identification (class `0c0340`, Intel ids), BAR 0, ring count, firmware-ready handshake of integrated host interfaces (PCI config `0xc8`/`0xdc`) | done |
| U1 | Ring 0 (transmit/receive, polled), control packets with CRC32C, read/write of router, adapter and path spaces, retries | done, host tests through simulated rings; hardware: host router through VFIO (see Verification) |
| U2 | Connection manager: host router configuration, lane states, unlock, enumeration of device routers (topology id, tunneling on, configuration valid/ready, USB4 port configured), hot plug and unplug with acknowledgement, daisy chains | done in the simulation; **never run with a USB4 device** (none at server3) |
| U3 | Tunnels: USB3 (n-th USB3 down per USB4 port ↔ USB3 up), PCIe (same, off by default), DisplayPort (DP IN of the host ↔ DP OUT with a monitor: DP resource from the router, capability exchange, hop ids, video + AUX both ways) | done in the simulation; never run on hardware |
| U4 | Display side of DP tunnels: the Intel display driver must drive the Type-C port in Thunderbolt mode (DDI without PHY lanes, AUX through the tunnel) | **built 04.12.2026** (`intel-display.md`, Thunderbolt mode: mode choice, AUX and clock through the Thunderbolt controller, hot-plug, turn-off; host tests) – **never run with a dock** |
| U5 | PCI hot plug below the Type-C root ports (`00:07.0-3`) after a PCIe tunnel: the general path of `pcie/` (buses, windows, registers, IOMMU domain), only after a yes; device approval | built 24.12.2026; in QEMU with a root port the test's ACPI table calls external-facing; **never run with a dock** |
| U6 | Lane bonding (x2), TMU / time sync, low-power link states, bandwidth allocation for USB3 and DP (USB4 v1 handshakes), router buffer allocation instead of fixed credits, MSI-X instead of polling | not built |

## Verification

* Host: `cargo test --manifest-path drivers/kernel/usb4/Cargo.toml` (also in `tools/kern-test/ci.sh`).
* Hardware without touching the boot: `tools/kern-test/usb4-passthrough.sh <ultar-kern.efi>` on a GTi15 (the IOMMU
  group of the host interfaces → vfio-pci → Ultar kernel under KVM, always given back to `thunderbolt`/`xhci_hcd`).
  The self test reads the host router over the driver's own ring 0 and checks its id, the upstream adapter and the
  USB4 ports (`USB4TEST: ALLES OK`).

* Consent and hot plug behind a port to the outside: `tools/kern-test/pci-hotplug.sh`, part `freigabe` (QEMU, a root port that an
  ACPI table of the test calls `ExternalFacingPort`): a card the firmware found stays out, nothing passes the port, yes,
  no, yes again, another device in the same port waits anew, a no under an open file is refused, a system started from a
  disk behind such a port runs. `cargo test -p ultar-devd` (`tests/external.rs`): the question through a real broker,
  a yes only from an unlocked screen.
* At the device with a dock: `tools/kern-test/geraet-usb4.sh` (starts the manager, waits for the dock, says yes,
  looks for its PCIe parts, says no); it ends with `GERAET-USB4: ALLES OK`, without a dock with `GERAET-USB4: KEIN DOCK`.

Last runs: the host tests are part of `ci.sh`. On hardware only the host router was read and configured
(NHI group of server .8 through VFIO, 2026-11-30). No dock, hub or monitor was ever attached: enumeration of a
device router, USB3, PCIe and DisplayPort tunnels are proven in the simulation only.

## Open

* OFFEN-PLAN 4.4 – Thunderbolt mode of the Type-C ports in the Intel display driver, to be proven with a dock.
* OFFEN-PLAN B5 – hardware: a USB4 dock or monitor at the test machine (enumeration, USB3 tunnel, then DP and
  PCIe): `tools/kern-test/geraet-usb4.sh`.
* see OFFEN-PLAN 4.10.
* The driver process at the device: firmware handshake through the handle, a dock with USB3 and DP tunnels.
