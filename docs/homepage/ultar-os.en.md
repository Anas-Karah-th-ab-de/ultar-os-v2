# Ultar OS – an independent operating system, Arabic first

**Ultar OS** is built from the ground up by **KM Code Craft**: its own kernel in Rust, an Arabic interface from
right to left and one code base for computers, servers and phones.

This file is the text template for ultar.code-craft.tech. The site itself is generated from
`tools/release/site-src/pages.py`; this is the same in short form. As of 2026-12-10.

## Evidence levels

Every claim says how far it is proven: **on the device** (Beelink GTi15 Ultra), **CI** (automatically in the QEMU
emulator), **lab** (unit tests or under Linux), **built** (no test run yet), **published** (publicly checkable),
**goal** (planned, not reached – not claimed).

## Its strengths

- **Its own kernel in Rust** (CI, 2026-12-09). Not Linux and not derived from it. Every `unsafe` place in the kernel
  is justified (230 were not, now 0); kernel code is never writable and executable at once (W^X).
- **Every app in its own cell** (CI). Its own user, its own view of the file system, its own network, a system call
  filter. Network, folders and camera only after permission.
- **Ubuntu programs – isolated** (CI). `.deb` packages from Ubuntu 26.04 run on the Ultar kernel, each in its own
  cell, without system rights, network off by default. Windows programs through Wine in the emulator; for Android
  apps the runtime starts, the test with a real app is still to come.
- **Checked from the first instruction** (CI). Secure Boot with our own keys, signed loader and kernel, a system
  checked block by block, a TPM floor against older versions (Secure Boot 45 checks, boot image 21).
- **Updates that break nothing** (CI). The new system goes into the second copy (A/B), starts on trial, falls back
  automatically (A/B test with 58 checks).
- **A helper that asks first** (lab). Local first, off by default, only allowed abilities; sending, deleting and
  paying are asked by the system in its own window. Not yet tested on the device.
- **A workshop: the helper builds** (on the device in a test, 2026-12-03). One sentence becomes a flow, an Excel or CSV list
  becomes the plan of an app with screens and documents – from tested building blocks, not from foreign code.
- **Small** (published, 2026-12-10). Installer image 0.8.3: 51 MB compressed; Ubuntu 26.04.1 Desktop: 6.5 GB. Ultar
  brings fewer programs; more come from the store.
- **Calm when idle** (on the device, 2026-12-10). The kernel rests 99.6 % of the time across 16 cores.
- **Arabic as the source language** (CI). Six plural forms, Hijri date, search that skips vowel marks; English and
  German follow.
- **Reproducible builds** (CI). Kernel, loader and 75 programs come out bit for bit the same.

## Measured

| Value | What | Evidence |
|---|---|---|
| 0.6 s | kernel ready in the emulator, median 582 ms over 19 starts | CI on main `00bd4a8a`, 2026-12-09 |
| 2.4–2.8 s | kernel ready on the Beelink GTi15 Ultra, with DMA protection for every device (five starts) | on the device, 2026-12-10 |
| 99.6 % | idle time of the kernel, 16 cores | on the device, 2026-12-10 |
| 0 DMA faults | 31 devices each in its own domain, interrupt remapping on, also under load | on the device, 2026-12-10 |
| 10 Gbit/s | wired network link over the E610 card on the Beelink | on the device, 2026-12-10 |
| 2000 MiB | written to one file; a 1.1 GiB file unchanged across restarts | on the device, 2026-12-10 |
| 14 of 15 | system apps start (the browser failed to start Tor, fix built) | on the device, 2026-12-10 |
| 51 MB | installer image 0.8.3 (Ubuntu 26.04.1 Desktop: 6.5 GB) | list of releases, releases.ubuntu.com, 2026-12-10 |
| ≈ 7 200 | automatic tests, ten CI jobs per change | CI, December 2026 |
| 18.1 tokens/s | own compute path `ultar-infer`, Qwen3.6 35B (llama.cpp: 14.7–16.1; with MTP 22–32); not yet in the system | under Linux, 2026-12-05 |

## Side by side (Ubuntu, Windows, macOS, Android)

The page `/why/` has the table; in short. Where another system is equal to Ultar, it says so there.

- **Kernel:** Ultar its own kernel in Rust; the others mostly C/C++ (Linux, NT, XNU).
- **Apps isolated:** Ultar every app; Android too; Ubuntu (`.deb`) and classic Windows programs with all of the
  user's rights; macOS required only in the App Store.
- **Ubuntu programs:** in cells on Ultar; Windows through WSL, macOS and Android only through a virtual machine.
- **Checked at start:** Ultar all the way to the system blocks; macOS and Android too; Ubuntu does not check system
  files.
- **Update and fallback:** Ultar A/B with fallback; Android too; Ubuntu and Windows without A/B.
- **AI helper:** Ultar local first and off by default; Copilot and Gemini mostly in the cloud.

What sets Ultar apart is the combination: its own kernel in Rust, every app isolated, Ubuntu programs in cells, a
fully signed start chain and A/B updates – in one small system with Arabic first.

## Honestly: where others are ahead today

- Hardware: Ultar runs on two test computers and in virtual machines, the others on millions of devices.
- Wi-Fi: sign-in with WPA2 and DHCP proven on the device, but no data flows over it yet. Bluetooth keyboard and mouse,
  graphics acceleration: built, not yet proven on the device.
- The store is small; Android apps only in the emulator so far.
- Drivers run inside the kernel as in Linux and Windows; so far Ultar isolates only their memory access (IOMMU).

## Where we stand

**Pre-production, 6 of 10** (software, assessment of 2026-12-10 in `docs/PRE-PRODUCTION-READINESS.md`):
security architecture 8.5 · technical maturity 7.5 · proven security 7 · product maturity 5.5 · security ready for
production 5. Path: PRE-PRODUCTION-READY → HARDWARE-VALIDATION → PRODUCTION-READY. Hardware: first check on the
Beelink on 2026-12-10 – start, DMA protection, kernel protection, display, network, Wi-Fi sign-in, files and 14 of 15
apps proven; Secure Boot on, installation, update, input, sound and the mesh still open on the device. Also still
open: an independent security review from outside.

## Goals (not reached yet)

- Faster than Linux-based systems on the same hardware – the measurement series against Ubuntu on the same Beelink
  (start, idle, memory, frame time) is part of the hardware check; until then we do not claim it.
- 100 tokens per second with a 35B language model on the Beelink.
- Voice control “Hey KM”, the phone edition on real phones, the Ultar kernel for ARM64.
- Workshop: apps in their own window, the kit as a tool of the helper, programmed apps and rebuilding a Windows
  app.
- An independent security review, releases with a root key kept offline.

KM Code Craft · Mohamad Anas Kara Mohamad · info@code-craft.tech
