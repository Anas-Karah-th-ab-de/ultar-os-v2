# Ultar kernel – device interfaces for ultar-devd

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-05 · checked against `integration/produktionsreife-1` d2e2224c · Evidence: QEMU (`geraetetest`, `geraete-hotplug.py`, `devd-qemu.sh` in `ci.sh`); Linux (`ultar-devd` serve loop without a time limit, 2026-12-05); teardown of block, sound and display drivers: QEMU (`treiber-abbau.sh`, 2026-12-23); teardown and recovery of the xHCI driver, SMBus: QEMU/KVM (`treiber-abbau.sh`, `xhci-kern.sh`, 2026-12-24); PCI hot plug, PCIe errors, silent devices, ACPI list: QEMU/TCG (`pci-hotplug.sh`, 2026-12-24, branch `offen/w4-treiber`); teardown of ixgbe, WLAN, USB4, NPU, Intel graphics: host tests against cards made of registers only, not on a device

## Purpose

The kernel interfaces `ultar-devd` needs to see and manage devices (`ultar-devd-daemon.md`): device list, driver
register, bind/unbind/enable/disable, driver ABI number, device events, probe and health results. They are
Linux-compatible where Linux has one (sysfs, uevents over netlink); `ultar-devd` and the HAL read them instead of
parsing the kernel log.

## Structure

### Files

| File | Change |
|---|---|
| `kernel/ultar-kern/src/devices/` (`mod`, `sysfs`, `events`, `usb`, `platform`) | device model for user space: control (bind, unbind, enable), sysfs tree, uevents, USB registry, platform devices |
| `src/drivers/gen_xhci/hotplug.rs`, `src/drivers/gen_xhci.rs` | USB hot-plug at root ports; every attached device registered (`ports` field, one call in `attach`) |
| `src/driver.rs` | `Driver::can_remove`/`remove` (teardown, default: none), `NetDev::link`; `Bound` gets `tried`, `disabled`, `slots` |
| `src/drivers/gen_intel_eth.rs`, `virtio_net.rs`, `virtio.rs` | teardown paths (e1000: RX/TX off, interrupts masked, device reset; DMA buffers freed after the reset; virtio-net: device reset), e1000 `link` |
| `src/devices/hotplug.rs`, `src/pcie/` (`mod`, `steck`, `fehler`, `zustand`), `src/iommu/neu.rs` | PCI functions that come and go while the system runs; the hot-plug slots and errors of the PCIe ports; an IOMMU domain for a function that was not there at the start |
| `drivers/kernel/pcie` | what a slot's state words mean and what to do, bus numbers, bridge windows and registers for what was plugged in, error messages (pure, 31 host tests against a simulated tree) |
| `src/devices/acpi.rs`, `src/acpi.rs`, `drivers/kernel/acpi` | the devices the firmware's tables describe (pure reader, 14 host tests) |
| `src/pipe.rs` | packet mode (one message per read) for event sockets |
| `src/syscall.rs`, `src/fs.rs`, `src/groups/files.rs`, `src/isolation/path.rs`, `src/socket.rs`, `src/main.rs` | small hooks: route `/sys/bus`, `/sys/kernel`; control writes; `socket(AF_NETLINK, …)`; `bind` on an event socket; `driver` links; hot-plug poll |
| `src/selftest.rs`, `user/geraetetest.c`, `user/Makefile`, `scripts/build-kern.sh` | self test `GERAETETEST: ALLES OK` (50 checks with an e1000) and `--hotplug` mode (`GERAETETEST-USB: ALLES OK`) |
| `tools/kern-test/geraete-hotplug.py`, `devd-qemu.sh`, `ci.sh`, `target-stage1.sh` | USB hot-plug through the QEMU monitor; ultar-devd end to end; gate and stage-1 verdicts |
| `system/hal/ultar-hal-system` | reads only the sysfs tree; kernel-log parser, class-name table and `InventoryNote` removed; bind/unbind/health/candidates/ABI/seqnum |
| `system/core/ultar-devd` | loader binds through sysfs, health uses the kernel's result, rescan on kernel events; tests and locales follow |
| `tools/treiber-werkstatt/werkstatt.py` | the generator's brief asks for the teardown path |

No new `unsafe` without `SAFETY` comment, no new string literal with umlauts in kernel Rust, no `unwrap`.

## Behaviour and limits

### Device list

| Path | Content |
|---|---|
| `/sys/bus/pci/devices/<0000:bb:dd.f>/` | `vendor`, `device`, `class` (`0x020000`), `subsystem_vendor`, `subsystem_device`, `revision`, `uevent` (`DRIVER`, `PCI_CLASS`, `PCI_ID`, `PCI_SUBSYS_ID`, `PCI_SLOT_NAME`, `MODALIAS` as Linux), `enable`, `driver` (link `../../drivers/<name>` when bound); Ultar: `ultar_state` (`bound`, `unbound`, `failed`, `disabled`), `ultar_probe`, `ultar_health`, `ultar_drivers` (every built-in driver whose `matches` takes the device), `ultar_unbind` |
| `/sys/bus/usb/devices/<bus>-<port>[.<port>…]/` | `idVendor`, `idProduct`, `bcdDevice`, `bDeviceClass`/`SubClass`/`Protocol`, `busnum`, `devnum`, `uevent` (`DEVTYPE=usb_device`, `PRODUCT`, `TYPE`, `BUSNUM`, `DEVNUM`) |
| `/sys/bus/usb/devices/<dev>:1.<n>/` | `bInterfaceNumber`/`Class`/`SubClass`/`Protocol`, `uevent`, `driver` (`hub`, `usbhid`, `usb-storage`) |
| `/sys/bus/platform/devices/` | `efi-framebuffer.0` (if the firmware framebuffer is used), `i8042` (if the controller answers), `serial8250` (COM1); `uevent`, `modalias`, `driver`, `ultar_state` |
| `/sys/bus/acpi/devices/<id>:<nn>/` | devices the firmware's ACPI tables describe (names as in Linux, without an id `device:<nn>`): `path`, `hid`, `modalias`, `uid`, `adr`, `status`, `uevent`; Ultar: `ultar_code` (the values only the firmware's code knows, see „ACPI“). Not in `/sys/kernel/ultar/devices`: the kernel has no driver interface for them |
| `/sys/kernel/ultar/devices` | one line per device: `bus name vendor:device class subsystem driver state probe` (`-` for none) |

Bus number = xHCI controller index + 1; device number = the controller's slot. Names and file formats are those of
Linux, so the HAL's Linux reader serves both kernels. Deviations: the device directories are real directories under
`/sys/bus/*/devices` (Linux: links into `/sys/devices`); `DEVPATH` of events is `/bus/<bus>/devices/<name>`.
Platform devices are the three above.

### Driver register

`/sys/bus/pci/drivers/<name>/`: `bind`, `unbind`, `uevent` (`DRIVER=`), one link per bound device (Linux);
Ultar: `ultar_origin` (`hand`, `werkstatt`), `ultar_enabled` (`1`/`0`), `ultar_unbind` (`supported` or
`unsupported: <reason>`). `/sys/bus/usb/drivers/{hub,usb-storage,usbhid}` and `/sys/bus/platform/drivers/{efi-framebuffer,i8042,serial8250}`
are listed with `ultar_origin = builtin` and `ultar_unbind = unsupported: part of the xhci driver` / `… kernel core`
(no `bind`/`unbind` files). `/sys/kernel/ultar/drivers`: `name bus origin enabled unbind devices` per line.

### Bind, unbind, enable, disable

All writes need the right **`LOAD_DRIVER`** (bit 2, already used for loading drivers; `ultar-service`'s
`Right::LoadDriver`). Without it `open(…, O_WRONLY)` of a control file gives `EACCES`; every other file of the tree
is read-only for everybody (`EACCES`). Reading needs no right. Cells see `/sys` only if it is mounted into them.

| Write | Effect | Errors |
|---|---|---|
| `<dev>` → `/sys/bus/pci/drivers/<d>/bind` | probe `<d>` on the device (the device's earlier network slots are reused, so `NET` indices stay stable) | `ENODEV` unknown device/driver or `<d>` does not match it (Linux); `EBUSY` already bound; `EPERM` device or driver turned off; `EIO` probe failed (`ultar_probe` = `failed: <d> <text>`) |
| `<dev>` → `/sys/bus/pci/drivers/<d>/unbind` | teardown (below) | `ENODEV` not bound to `<d>`; `EOPNOTSUPP` the driver has no teardown path (device untouched); `EBUSY` it is in use: a disk with a mounted file system, a mapping (LUKS, LVM, verity) or the running system on it, an open sound card, a screen a program draws on, a USB controller with such a disk, camera, sound card or Bluetooth node behind it; `EIO` teardown reported an error (device stays off, `ultar_probe` = `failed: <d> teardown: …`) |
| `<dev>` → `/sys/bus/pci/drivers_probe` | bind the first turned-on driver that matches (order of `drivers::ALL`) | `ENODEV` none matches |
| `0`/`1` → `/sys/bus/pci/devices/<dev>/enable` | `0`: unbind (as above), turn decoding and bus mastering off, nothing may bind; `1`: allow binding again (no automatic bind) | as unbind; `EINVAL` other values |
| `0`/`1` → `/sys/bus/pci/drivers/<d>/ultar_enabled` | `0`: unbind it from every device, then refuse binds; nothing changes if one device cannot be unbound (`EOPNOTSUPP`); `1`: turn on (no automatic bind) | `EINVAL` |

**Teardown** (unbind): under one lock for all control operations (`devices::CONTROL`), the device's network entries
are replaced by placeholders under the `NET` lock (no CPU is inside the driver afterwards), then `Driver::remove`
quiesces the hardware, then the old driver object is dropped (e1000: rings and buffers go back to the allocator), then
bus mastering, memory and I/O decoding are turned off in the PCI command register. IRQ: the drivers use no interrupts
(polling), so there is none to release; NVMe and the other block drivers give their completion interrupt back
(`irqwait::unbind`, `msi::off`). Bus mastering is off before any buffer is freed; a device that does not confirm its reset
keeps its buffers for good (`EIO`). Drivers with a teardown path (OFFEN-PLAN 3.20, 2026-12-23):

| Driver | Quiesced by |
|---|---|
| gen-intel-eth | RX/TX off, interrupts masked, `CTRL.RST`, wait ≤ 500 ms |
| virtio-net, virtio-blk | device status 0, confirmed |
| virtio-gpu | picture no longer sent, console and `/dev/fb0` go to the picture in memory (`grafik::abmelden`), device status 0 |
| gen-rtl8139, gen-rtl8168, vmxnet3 | controller reset |
| nvme | `CC.EN` 0, `CSTS.RDY` 0 confirmed |
| gen-ahci | port engines stopped, HBA reset |
| gen-sdhci | controller reset, card power off (no DMA) |
| gen-ide | nothing runs between two calls (no DMA) |
| gen-hda | streams stopped, `CRST` |
| gen-ac97 | bus master stopped and reset (`PO_CR`) |
| gen-bochs-vga | as virtio-gpu, display mode off (no DMA) |
| gen-smbus | controller switched off (no DMA; it only runs while a caller waits) |
| gen-ixgbe (82599, X540, X550, E610) | interrupts masked, rings off, no new requests on PCIe and the old ones ended (else the way to PCIe emptied and two resets), `CTRL.RST`, the card's firmware has it back; MSI-X vector returned (`ultar_ixgbe::halt`) |
| gen-iwl (BE200) | `wlan0` goes, a connection ends as disconnected, causes masked, bus master disable confirmed by the card, device reset, all DMA memory back (`ultar_iwl_pcie::halt`) |
| usb4 | every tunnel down, both rings off and read back as off (`Cm::shut_down`) |
| intel-npu | refused while a program holds a job context; sources off, firmware stopped, IP reset and clock off confirmed, memory and MSI vector back |
| intel-display (with the GT) | refused while a program draws on a screen, has it mapped or holds the render node; console and `/dev/fb0` to the picture in memory, GT: programs' memory out of the domain, GuC and engines reset (`GDRST` full), MSI off; every pipe back to the firmware's surface (its mode still runs) or off, latched; buffers back (`intel_display/leave.rs`) |
| gen-xhci | interrupt off, controller halted and reset; every device behind it leaves as if it had been pulled out (`remove` events, input nodes, network cards, disks), then all rings, contexts and buffers go back |

A disk is refused while anything holds it (`driver::block_holder`: mounted file system, mapping, start disk, disk offered to
the installer). Its `BLOCK` index stays as a placeholder that fails every access, and binding the same device again takes
the same index and the same name (`driver::disk_name`). A device that does not confirm to its driver that it stopped is reset by
force (`svcdev/pci/reset.rs` `by_force`: function-level reset, else power management); only without that its buffers are
kept for good. Every other driver (bridges, virtio-rng, NVIDIA recognition) answers `unsupported: no teardown path in this driver` and is never unbound. Boot binding is unchanged (first match in `drivers::ALL`); stage-A activation is now devd's job.

**A controller that gave up** (`devices/recover.rs`, `Driver::failed`, OFFEN-PLAN 7.18): about once a second the kernel asks
the bound drivers whether their device reports that it stopped for good. Today the xHCI driver answers (USBSTS host system error or
host controller error, or a register that reads all ones). The kernel then takes the driver off **whatever uses the device** and
binds it again: keyboard, mouse and network adapters come back by themselves, a mounted stick is taken out of the tree like a
pulled one and mounted anew – never continued, it could be another one. Three times within ten minutes
(`ultar_ringe::neustart`), then the driver is taken off and the device stays quiet. Before, such a controller was dead until the
next start.

**A device that forgets or stands still** (OFFEN-PLAN 7.18, 2026-12-24): once a second the kernel also asks every network card whether
it still finishes frames (`NetDev::stuck`; `ultar_ringe::wache`: frames handed over, link up, not one finished in 10 s, or a
register that reads all ones). The card is then reset and bound again and keeps its number, its name (`eth0`) and with them its address and
routes; the limit of three restarts in ten minutes is the same. Today: e1000 family, RTL8139, RTL8168, vmxnet3, virtio-net, ixgbe/E610.
HDA sound that stands still for one second while it plays is set up again in place (`gen_hda/neustart.rs`): the program keeps its open
device and goes on after a gap. virtio-blk resets its device after 10 s without an answer, sets the queue up again and repeats the request.

**USB devices that leave** give everything back since 2026-12-24 (contexts, rings, buffers; a stick its 68 KiB with the next look
of the file systems); before, each pull left about five to eight pages behind, and a device that failed on the way in kept its slot too. The
controller lets go first (Disable Slot), then the memory goes back; without its confirmation contexts and rings are kept for good.

### Driver ABI number

`/sys/kernel/ultar/driver_abi` = `1` (`devices::DRIVER_ABI`: the interface between the kernel and its built-in drivers,
`driver.rs`). The HAL turns it into `ultar-kern-abi-1`; `/proc/version` is no longer used for that.

### Device events

`socket(AF_NETLINK, SOCK_RAW|SOCK_DGRAM, NETLINK_KOBJECT_UEVENT)` (+ `bind` with any `sockaddr_nl`, which is
accepted and ignored) gives a descriptor that delivers every event from then on; `read`/`recv`/`recvmsg`, `poll`,
`epoll` work. One read = one message, Linux uevent format: `ACTION@DEVPATH\0ACTION=…\0DEVPATH=…\0SUBSYSTEM=…\0SEQNUM=n\0`
+ `KEY=VALUE\0` pairs (PCI: `PCI_SLOT_NAME`, `PCI_ID`, `PCI_CLASS`, `ULTAR_STATE`, `DRIVER`; USB: `DEVTYPE`,
`PRODUCT`, `TYPE`, `BUSNUM`, `DEVNUM`). A buffer smaller than the message cuts it (rest dropped, like a datagram).
Actions: `add`/`remove` (USB hot-plug), `bind`/`unbind`, `change` (enable, failed probe).
**Resync:** `SEQNUM` counts every event of the machine from 1 without gaps; each socket queues 64 KiB (a few hundred
events) – when it is full, messages for that socket are dropped and counted (`lost` in `/sys/kernel/ultar/uevents`); a
reader that sees a gap reads the tree again. `/sys/kernel/uevent_seqnum` is the last number; `/sys/kernel/ultar/uevents`
keeps the last 128 events as text lines. Only processes in the machine's own pid namespace may open the socket
(cells: `EACCES`); at most 64 sockets (`ENOBUFS`). Other netlink protocols: `EPROTONOSUPPORT`.

Hot-plug sources: **USB** – the xHCI driver looks at the connect-change bit of every root port at most every 200 ms
(from the kernel's polling path, `socket::poll`, never while a bind/unbind runs); a new device is reset, addressed,
configured and registered (`add`), a leaving one and everything behind it (hubs) loses its slots (`remove`).
**PCI** – see „PCI hot plug“: `add` and `remove` for every function behind a slot.

### PCI hot plug

The kernel drives the hot-plug slots of PCI Express ports itself („native“ hot plug, PCIe Base 6.x §6.7): root ports and lower
switch ports whose slot says that it is hot-plug capable. A port reports a change by MSI or MSI-X (at most 12 ports, the vectors are
the devices'); without a message, and in any case, the kernel looks once a second. The handler only sets a flag, the work runs in
`devices::poll`.

* **Put in:** slot power on, link up (at most 3 s), 100 ms rest, then `ultar_pcie::baum::bring_up`: every function behind the port,
  switches and bridges included, gets bus numbers, its registers placed in the port's windows (32-bit, prefetchable, I/O) and the payload
  size the way there allows; what the firmware reserved for the port is used, the rest is spread over empty hot-plug ports below. A function whose
  registers find no room is named and stays without a driver. Each function gets its own IOMMU domain before its driver sees it
  (`iommu/neu.rs`, VT-d and AMD-Vi), then `driver::bind_one` as at the start, `add` with `ULTAR_STATE`. Disks are called
  `ext<n>` and count as removable: their file systems are mounted under `/media` and can be ejected.
* **Taken out in order:** the attention button; five seconds later (pressed again: it stays) mounted file systems are written out and leave, the
  drivers let go, slot power and light go off, `[steckplatz] n: ausgeschaltet, kann entnommen werden`. A device that holds the running
  system stays.
* **Pulled without a word:** presence or link goes; mounts leave like those of a pulled stick, drivers are told that their device is gone (they do not
  wait for it: a register that reads all ones counts as stopped), a driver process that holds the device ends. The slot is ready again.
* **A port that never says that its device is there** (25.12.2026): its silence counts for nothing until it has reported the device once
  (`ultar_pcie::slot` `told`). Where the firmware keeps the hot-plug for itself the presence bit may stay 0 although the device answers; the kernel
  took every device behind a root port off a second after the start (QEMU 11 with its ACPI hot-plug, found by `treiber-prozess.sh`,
  `init-schleife.sh` and `pci-griff.sh`). A device pulled out of such a port is noticed by its driver, not by the slot.
* **State:** `/proc/ultar/pcie` (ports, slots, messages, errors per function).

Status and control half of a register are written one by one (`Cfg::write16`): in one write QEMU takes the enable bits for status
bits and never clears the button.

**Who owns the slots.** A firmware may want hot plug for itself and says so only in answer to `_OSC`, a method of its AML
code, which this kernel does not run. It takes the slots over all the same: with ACPI hot plug the firmware does not raise the slot's
own capability bit (QEMU: `acpi-pci-hotplug-with-bridge-support=on` hides it). A firmware that does both would see the kernel react first.

### PCI Express errors (AER)

Every function reports corrected, uncorrected and fatal errors to its root port (`pcie/fehler.rs`; unsupported requests are left out:
looking for devices makes them), the port sends a message or is read once a second. Each error is written down with its name (the
first five of a function, then every power of two) and counted in `/proc/ultar/pcie`.

| Error | What the kernel does |
|---|---|
| corrected | counts |
| uncorrected, link intact | the driver starts its device again; a disk's driver does that itself when a request stays unanswered |
| fatal | secondary bus reset of the port, 100 ms, configuration space and MSI-X table of everything behind it written back (`zustand.rs`), drivers start again |
| the third time help was needed in ten minutes, or it does not come back | let go of like a pulled device |

Where the table HEST says „firmware first“ for PCIe, the errors stay the firmware's (`ultar_acpi::hest`), and the kernel turns nothing on.

### ACPI

The kernel reads the firmware's tables as data and runs none of their code. `ultar_acpi::aml` follows scopes, devices and names with a
constant value in DSDT and SSDTs; a method is passed over by its length. That gives which devices exist, their ids (`_HID`, `_CID`), numbers
(`_UID`), addresses (`_ADR`) and, where they are constants, presence (`_STA`) and resources (`_CRS`). `/proc/ultar/acpi` lists the tables with
their checksum, a summary with the number of bytes that could not be read, and one line per device.

What stays unknown without an AML interpreter, and why it stays out: whether a device with a `_STA` method is present, resources a
`_CRS` method computes (touchpads and sensors behind I²C, GPIO), interrupt routing (`_PRT`; not needed with MSI), battery and lid (`_BST`, `_LID`, embedded controller), power
states (`_PS0`/`_PS3`), `_OSC`. An interpreter in the kernel would run byte code of the board's maker in ring 0 with access to
every port and all memory, against the design of the driver processes; the way for it is a process of its own with rights for single operation
regions, which is not built (no target device needs it: keyboard, touch and power of the supported machines work without).

### Probe and health results

`ultar_probe`: `ok`, `none`, or `failed: <driver> <kernel text>`. `ultar_health` (`key=value` lines): `probe`,
`error`, `link=up|down|unknown` per network interface the device has (e1000 reads `STATUS.LU`; virtio-net cannot tell),
`media=ok|failed|missing` per block device (sector 0 is read when the file is read), `bus_master=on|off`.

### ultar-devd and the HAL

- `ultar_hal_system`: inventory and bindings only from sysfs (Ultar and Linux); `KernelDrivers` reads `ultar_*`,
  `bind_device`/`unbind_device` write the control files; `kernel_abi` reads `driver_abi`; `uevent_seqnum`.
  The kernel-log parser is removed: with the device tree it is not needed (no fallback kept – every image is built from
  this repository).
- `ultar-devd`: the stage-A loader binds the package's kernel driver (unbinding the current one only when
  `ultar_unbind = supported`) and confirms from the new state; `unload` unbinds when safe; health also needs the
  kernel's `probe=ok` and no failed medium; `kernel_switch_supported` follows the control files; the serve loop
  waits for the bus endpoint (its bell, `ServiceEndpoint::bell`) and the kernel's event socket (`ultar_sys::uevent`)
  in one `poll` (time limit: the next health check, `ultar-devd-daemon.md`) and rescans when events came (`kernel-process-wakeups.md`). Without the event
  socket it reads `/sys/kernel/uevent_seqnum` once a second between requests.

### Interrupt of the xHCI driver (off)

The shipped kernel polls the USB controllers. With the controller's interrupt the Beelink froze on 2026-12-04 as soon as the
pointer moved. **Cause, found in the code on 2026-12-24:** that first handler took the input reports itself
(`pump_input`). System calls run with interrupts off, but core 0 also runs kernel code with interrupts **on**: the drivers' probes
at the start, and the main loop between two programs (`proc::run_all`: `run_one` ends with `sti`, then `syscall::poll_input`,
`socket::poll` … until `idle` closes them). That code allocates all the time (received frames), and the heap's lock does not close
interrupts; the handler needs it, too, as soon as a program reads the pointer (each report is queued in memory). An interrupt that met
core 0 inside the heap waited, with interrupts off, for a lock its own core held – for good. That fits what was seen: only in a
session, only while the pointer moved. This also explains the stop while the ports
were attached. Checked in QEMU/KVM on 2026-12-24: with the old
handler the system ran 60 to 90 s without a freeze (three runs); with the heap's lock held longer on purpose wherever interrupts are
on (4000 pauses) it stopped within 60 s in two of two runs, and the second design with the same change did not in two of two. That the
Beelink froze for this reason is therefore likely, not proven on the device.

The second design (`gen_xhci/irq.rs`, 2026-12-21) takes no lock but `REGS`, and that only by trying; the reports are read by the
timer. One place of the same kind remained and is closed: `msi::dispatch` takes the handler table's lock in the interrupt, so
whoever takes it elsewhere now closes interrupts first (`msi.rs` `table`). Kernel feature `xhci-irq` switches the interrupt on
for the run on the device (OFFEN-PLAN 4.7b); `/proc/ultar/geraet`
`xhci-irq=<interrupts> <delivered> <missed> <found shortly before theirs>`.

First run on the device (G1, 2026-12-25, 40 minutes, 1.13 million interrupts, about 700 reports of a USB keyboard and mouse): no
freeze. Of the reports the tick found, 78 had been announced and 110 counted as missed. Read from the code, not measured: a report can be found
before its interrupt could come in two ways. The controller holds an interrupt back for up to 250 µs after the one before
(moderation) – and the USB microphone, which ran all the time, raised one every millisecond; and an interrupt that arrives while a
system call runs with interrupts off waits in the processor's APIC together with the timer, whose tick then runs first and
finds the report. A third way was the count itself: a tick that met a controller in use elsewhere (sound) took the announcement
and read nothing; the next one found the report unannounced. None of them loses anything: the reports are read at the tick, with an
interrupt or without. The tick now looks at the moderation counter and the request bit of the vector, counts such reports apart, and leaves
the announcement when it could not read. So the third number is what it says: a report nobody announced. The second run decides whether the switch goes on in the shipped kernel: the third number should stay at 0.

### Limits

- PCI hot plug: no ACPI hot plug (slots of old machines without the PCIe capability, docks that announce themselves by `_EJ0`), no
  resources beyond the windows the firmware gave the port, no resizable registers. A slot's latch and power fault are read, not tested (QEMU has neither).
- Teardown of ixgbe, WLAN, USB4, NPU and Intel graphics is checked against cards made of registers, which also hang or vanish at every single
  access; QEMU has no model of them. On a device: `tools/kern-test/geraet-abmelden.sh`.
- USB function drivers cannot be bound or unbound individually; a USB disk that leaves keeps its block entry, which
  then fails every access.
- Hot-plug attach runs in the kernel's polling path (CPU 0) and can take about a second there per new device.
- ultar-devd wakes once a second only when the kernel refuses its event socket (counter file fallback).

## Verification

| Test | What |
|---|---|
| `geraetetest` (in `ci.sh` with a second NIC `e1000`, and in the hardware self test) | ABI, list (table = PCI + USB + platform entries), register (origin, unbind support, bind files), event socket, rights (`EACCES` without `LOAD_DRIVER`, read without it, cell refused, wrong protocol), refusals (`EOPNOTSUPP` for virtio-blk and a bridge), full cycle on the e1000: unbind (state, link gone, `bus_master=off`, event), second unbind `ENODEV`, wrong driver `ENODEV`, driver off (`EPERM`, `drivers_probe` `ENODEV`), device off/on (`change` events), bind (event with `DRIVER`, `link=up`), `EBUSY`, unbind + `drivers_probe`, `SEQNUM` gap-free and equal to `uevent_seqnum`, history. Without an e1000 (e.g. stage 1 on real hardware) the cycle is skipped and said so. |
| `geraete-hotplug.py` (in `ci.sh`) | QEMU with `qemu-xhci`: `device_add usb-kbd` → `add` event with `PRODUCT=627/1/…`, device and `usbhid` interface link in sysfs, table line; `device_del` → `remove` event, entry gone, no `SEQNUM` gap |
| `devd-qemu.sh` (in `ci.sh`) | static `ultar-devd --once` on the kernel: e1000 unbound first, signed test package `qemu-e1000` (activation `gen-intel-eth`) → bound through sysfs, listed `[working]`, kernel reports `bound` |
| `treiber-abbau.sh` (`geraetetest --abbau <driver> <rounds>`) | virtio-blk, NVMe, AHCI, SDHCI, IDE, HDA, AC'97, virtio-net, e1000, RTL8139, vmxnet3, virtio-gpu, bochs-vga, SMBus and xHCI (keyboard, hub with mouse, stick, sound card, network adapter) behind VT-d: 40 times unbound, quiet (`bus_master=off`), bound again, healthy (a disk: sector 0 read), no memory left behind, no DMA fault; the start disk, a disk with a mounted file system and the USB controller of a mounted stick answer `EBUSY` |
| `pci-hotplug.sh` (test kernel; parts `stecken prozess fehler stumm ton`) | behind VT-d, QEMU `pcie-root-port` with native hot plug: a drive put in, read, taken out after the button and pulled eight times, nothing left behind; a drive with a file system written out in order and pulled while mounted; e1000e and virtio-net put in (`eth0`, network reached) and pulled; a USB controller with a keyboard; a PCIe bridge with a card behind it; a card whose driver is a process; AER errors injected by QEMU (corrected, uncorrected, fatal, too many); five network cards, virtio-blk and HDA that forget everything they were told and work again by themselves (the tone of a playing program returns). Verdict `PCI-HOTPLUG: ALLES OK` |
| host tests in `drivers/kernel/{pcie,acpi,ixgbe,iwl-pcie,usb4,intel-npu,intel-display,intel-gt}` (in `ci.sh`) | the logic above; for each device without a QEMU model a card made of registers that works, refuses, hangs, or vanishes after every single access: the teardown always ends, in bounded time, and says whether the device confirmed it. The BE200's card plays its firmware (start, commands, crash, start again) and counts its memory |
| `xhci-kern.sh` (test kernel with `xhci-irq` and `ULTAR_TEST_FEHLER=1`) | the controller's interrupt under a pointer that never stops moving, then a controller that gives up (`testfehler xhci`: a command whose context lies outside its domain) four times: three times back with keyboard, mouse and stick, the fourth time taken off |
| `ultar-hal-system`, `ultar-devd` unit/integration tests | sysfs fixtures in the kernel's format; loader writes `bind`/`unbind`, refuses switching away from a driver without teardown, health from `ultar_health`, event counter triggers a new reading; `tests/service.rs`: the serving thread wakes at most once in 4 s of quiet (4 times with the one-second tick) and a netlink device event leads to a new reading at once (Linux 2026-12-05) |

## Open

* OFFEN-PLAN 9.10d – mounting at run time (a USB disk that comes or goes).
* OFFEN-PLAN 1.2a – hang in device detection on the Beelink, cause unknown.
* see OFFEN-PLAN 3.20.
