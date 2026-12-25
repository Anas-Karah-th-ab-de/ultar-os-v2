# virtio-gpu – the kernel's display driver for virtual machines

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-24 (damage named by the program: QEMU/KVM, `virtio-gpu.sh` run `schaden`) / 2026-12-23 (unbinding: QEMU, `treiber-abbau.sh`) / 2026-12-05 · checked against `main` 4eee87dd · Evidence: QEMU (`tools/kern-test/virtio-gpu.sh`, 2026-12-04; QEMU is the only host it ran on)

## Purpose

`kernel/ultar-kern/src/drivers/virtio_gpu.rs` drives the virtio GPU device (virtio 1.2, section 5.7;
PCI `1af4:1050`) in its 2D mode: QEMU `-device virtio-gpu-pci` and `-device virtio-vga` (`-vga virtio`).
No 3D (VIRGL), no cursor queue. **QEMU is the only host it ran on.**

## Structure

`kernel/ultar-kern/src/drivers/virtio_gpu.rs` (device and frame) and `drivers/virtio_gpu/commands.rs` (the 2D commands) on top of `drivers/virtio.rs` (modern PCI transport, split queue);
listed in `drivers::ALL`; state in `/proc/ultar/anzeige`. Gate: `tools/kern-test/virtio-gpu.sh` with
`tools/kern-test/vnc-resize.py`.

## Behaviour and limits

### What it does

| Step | How |
|---|---|
| Binding | `Driver::matches`: virtio device type 16. Listed in `drivers::ALL`; no other driver matches the device. Without the device nothing changes (GOP, Bochs, Intel). |
| Transport | `drivers/virtio.rs` (modern PCI transport, split queue), control queue only (16 entries), one request at a time, polled. Feature asked for: `VIRTIO_GPU_F_EDID`. |
| Display | `GET_DISPLAY_INFO`: the first enabled scanout is used; its size is the host's wish (the first mode offered). `GET_EDID` when the device has the feature (`edid=` in `/proc/ultar/anzeige`). |
| Picture memory | One contiguous buffer, allocated once: for the larger of the host's wish and 1920x1080, at most 32 MiB and at most 1/8 of the RAM; smaller sizes are tried when memory is short, and without any the start fails (the firmware picture stays). Every mode uses the first `width*height*4` bytes, format B8G8R8X8. |
| Mode | `RESOURCE_CREATE_2D` → `RESOURCE_ATTACH_BACKING` (one entry) → `SET_SCANOUT` → `RESOURCE_UNREF` of the old resource. A failure leaves the old picture. Through the display layer: console `anzeige 1024x768`, `FBIOPUT_VSCREENINFO` on `/dev/fb0`. |
| Picture | The display layer hands out a linear frame buffer. Lines a program writes through `write` on `/dev/fb0` (the compositor without a GPU) are noted by the kernel (`damage.rs`, `eingabe::fb_schreiben`), and a look compares only those; the whole picture is compared when somebody has it mapped, when no program holds it (console), and once a second in any case. `virtio_gpu::tick` (from the timer interrupt, `apic::tick`) compares the picture in bands of 16 lines (hash per band) about every 16 ms and sends the changed bands: `TRANSFER_TO_HOST_2D` + `RESOURCE_FLUSH` per run of bands (more than 8 runs: one rectangle around all). With several cores the first core only steps in after 75 ms; a look that takes long (emulation) stretches the period so it never uses more than a quarter of a core. |
| Display changed | The config event `VIRTIO_GPU_EVENT_DISPLAY` is polled at every 16th look: cleared, display info and EDID read again, the new wish becomes the first mode, a `change` uevent for `fb0` is sent. The mode itself is not switched by the kernel. |
| State | `/proc/ultar/anzeige`: `anzeige=virtio-gpu WxH`, `modi=`, `edid=`, `virtio-gpu=scanout …, frames …, looks … (… of the whole picture, longest … ms), refused …, ok|stopped`. |

### Untrusted device

Every answer is checked: type (`OK_NODATA`, `OK_DISPLAY_INFO`, `OK_EDID`; anything else, including the
`0x12xx` errors, is a refusal), written length, and the descriptor it belongs to. Scanout count is clamped to
1..16, sizes to 320..4096 x 200..4096 and to the picture memory, the EDID size to 1024 bytes, whole 128-byte
blocks, the EDID header and the block count of its base block. An answer that does not come within 250 ms (or
belongs to another request) stops the driver for good: the picture freezes, the kernel goes on
(`[virtio-gpu] the picture stops here`). The look in the timer interrupt uses no heap and never waits for
the driver's lock.

### Limits

- No interrupts: answers are polled (busy wait, normally well below a millisecond), events every 16th look.
- Without a named damage (mapped picture, console) a look costs one pass over the picture (2–5 ms at 1280x800
  under TCG); the picture follows up to one period late. A change nobody named is seen within a second.
- One scanout, one device; no cursor queue (the compositor draws its pointer itself), no VIRGL/blob resources.
- Unbinding (`remove`) is refused with `EBUSY` while a program draws on the screen or has it mapped. Otherwise console and
  `/dev/fb0` go to the picture in memory (`grafik::abmelden`), never back to the firmware's picture: that may lie in a
  window of the same device.
- The kernel does not switch the mode by itself when the host's window changes; the display service has to
  set the new first mode.
- Not run on anything but QEMU (no cloud host, no crosvm/cloud-hypervisor). VMware has no virtio-gpu.

## Verification

`tools/kern-test/virtio-gpu.sh` (in `ci.sh` after the VMware-like gate, `VIRTIO_GPU=0` skips it), verdict
`VIRTIO-GPU: ALLES OK`:

- `virtio-gpu-pci` and `virtio-vga`: driver bound, console on it, screenshot through the QEMU monitor of the
  mode's size with the console's picture, the same after `anzeige 1024x768`, frames counted, nothing refused;
- `resize`: a VNC viewer asks for 1600x900 (`tools/kern-test/vnc-resize.py`) → display-changed event in the
  kernel log, 1600x900 first in `modi=`, set, screenshot of that size;
- `schaden`: a program writes the picture a few lines at a time for three seconds: at most one look in five compares the
  whole picture, and no pixel of the screenshot is wrong (2026-12-24, QEMU 8.2/KVM: 189 looks, 3 of the whole picture).

Also run on 2026-12-04 (QEMU 11.0.3, KVM and TCG): the first boot of `ci.sh` (kerntest … fenstertest with its
`/dev/fb0` mapping, schutztest) once as it is and once with `-vga none -device virtio-gpu-pci`, all twelve
markers both times; the desktop session `desktop-e2e.sh` with `DESK_VGA=virtio` (compositor, lock screen,
unlock: `DESKTOP: ALLES OK`). The whole `ci.sh` was not run with this change.

## Open

* OFFEN-PLAN 4.6 – interrupts instead of polling, second scanout.
