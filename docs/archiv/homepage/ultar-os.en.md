# Ultar OS – an independent operating system, Arabic first

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

**Ultar OS** is built from the ground up by **KM Code Craft**: its own kernel in Rust, an Arabic interface from
right to left and one code base for computers, servers and phones.

This file is the text template for ultar.code-craft.tech. The site itself is generated from
`tools/release/site-src/pages.py`; this is the same in short form. As of 2026-12-13.

## Evidence levels

Every claim says how far it is proven: **on the device** (Beelink GTi15 Ultra), **CI** (automatically in the QEMU
emulator), **lab** (unit tests or under Linux), **built** (no test run yet), **published** (publicly checkable),
**goal** (planned, not reached – not claimed).

## Its strengths

- **Its own kernel in Rust** (on the device and CI, 2026-12-11: runs on the Beelink with kernel protection and 24
  drivers). Not Linux and not derived from it. Every `unsafe` place in the kernel is justified (230 were not, now 0);
  kernel code is never writable and executable at once (W^X).
- **Every app in its own cell** (on the device and CI: cell and rights tests passed on the Beelink). Its own user, its
  own view of the file system, its own network, a system call filter. Network, folders and camera only after
  permission. Every system service has its own user too; only the system start and the SSH service run as root (on the
  device, 2026-12-11).
- **Ubuntu programs – isolated** (CI). `.deb` packages from Ubuntu 26.04 run on the Ultar kernel, each in its own
  cell, without system rights, network off by default. Windows programs through Wine in the emulator; for Android
  apps the runtime starts, the test with a real app is still to come.
- **Checked from the first instruction** (CI). Secure Boot with our own keys, signed loader and kernel, a system
  checked block by block, a TPM floor against older versions (Secure Boot 45 checks, boot image 21). On the device so
  far only the block-wise check (0 errors); Secure Boot is still off there.
- **Updates that break nothing** (CI). The new system goes into the second copy (A/B), starts on trial, falls back
  automatically (A/B test with 58 checks).
- **A helper that asks first** (lab). Local first, off by default, only allowed abilities, which it cannot widen
  itself; sending, deleting and paying are asked by the system in its own window. On the device the local model
  answers; the helper sheet is not yet tested there.
- **Helper tested** (Linux, 2026-12-14, Qwen4 35B, own compute path). 17 of 18 standard requests and 25 of 28
  harder ones right; smuggled commands changed nothing by themselves; about 6 s per request with MTP. Open: “mute”
  in Arabic, “what can you do?”, a run under the Ultar kernel, the model in the image.
- **A workshop: the helper builds** (on the device in a test, 2026-12-03). One sentence becomes a flow, an Excel or CSV list
  becomes the plan of an app with screens and documents – from tested building blocks, not from foreign code.
  Apps on request from five templates, changed in checked steps, with their own window and as a signed package
  (Linux tests, 2026-12-12; not yet run on the device). Where no block fits, the helper programs the logic in Rust –
  tested and built offline with the Rust toolchain in the package, a check refuses unsafe code, network and other
  programs; it reads a Windows program without starting it and writes a description, a building plan and a test list
  for the rebuild (Linux tests, 2026-12-13; not run on Ultar's kernel or on the device).
- **Small** (published, 2026-12-10). Installer image 0.8.3: 51 MB compressed; Ubuntu 26.04.1 Desktop: 6.5 GB. Ultar
  brings fewer programs; more come from the store.
- **Calm when idle** (on the device, 2026-12-10 and 2026-12-11). The kernel rests 98.3–99.6 % of the time across 16 cores.
- **Arabic as the source language** (CI). Six plural forms, Hijri date, search that skips vowel marks; English and
  German follow.
- **Reproducible builds** (CI). Kernel, loader, 75 programs and the whole installer image come out bit for bit the same.

## Measured

| Value | What | Evidence |
|---|---|---|
| 0.6 s | kernel ready in the emulator, median 582 ms over 19 starts | CI on main `00bd4a8a`, 2026-12-09 |
| 2.4–2.8 s | kernel ready on the Beelink GTi15 Ultra, with DMA protection for every device (five starts) | on the device, 2026-12-10 |
| 98.3–99.6 % | idle time of the kernel, 16 cores | on the device, 2026-12-10 and 2026-12-11 |
| 0 DMA faults | 31 devices each in its own domain, interrupt remapping on, also under load | on the device, 2026-12-10 |
| 10 Gbit/s | wired network link over the E610 card on the Beelink | per the owner, 2026-12-10 |
| 11.5 MB/s | wired network on a 100 Mbit/s port, the full line (10.9 MB/s up) | on the device, 2026-12-11 |
| 14.9 MB/s | Wi-Fi down, 802.11ac on 5 GHz (11.8 MB/s up); SSH reaches the device over Wi-Fi | on the device, 2026-12-12 |
| 321 GB | written to one file without an error; data unchanged across a restart, file system check clean | on the device, 2026-12-12 |
| 15 of 15 | system apps start without a crash (pages over Tor not yet proven on the device) | on the device, 2026-12-12 |
| 85 of 204 | items of the device checklist passed, 4 with an error, 115 still open | on the device, 2026-12-12 |
| 51 MB | installer image 0.8.3 (Ubuntu 26.04.1 Desktop: 6.5 GB) | list of releases, releases.ubuntu.com, 2026-12-10 |
| ≈ 7 200 | automatic tests, CI jobs per change, fuzzing of 8 targets | CI, December 2026 |
| 26.5 tokens/s | Qwen4 35B on Ultar itself (Beelink), own compute path `ultar-infer` with MTP, without loss of accuracy; without MTP 17.8; test program with a laboratory kernel, the helper in the system still computes on the processor | on the device, 2026-12-15 |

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
- Wi-Fi: data flows on the device (14.9 MB/s down, SSH into the device), some errors are still being investigated. Bluetooth keyboard and
  mouse, graphics acceleration: built, not yet proven on the device.
- The store is small; Android apps only in the emulator so far.
- Drivers run inside the kernel as in Linux and Windows; so far Ultar isolates only their memory access (IOMMU).

## Where we stand

**Pre-production, 6 of 10** (software, assessment of 2026-12-11, security axes 2026-12-13, in `docs/PRE-PRODUCTION-READINESS.md`):
security architecture 9.5 · technical maturity 7.5 · proven security 8.5 · product maturity 5.5 · security ready for
production 6. Not higher because `main` was mostly red after code changes on 10 and 11 December. Path:
PRE-PRODUCTION-READY → HARDWARE-VALIDATION → PRODUCTION-READY. Hardware: the check on the Beelink has been running
since 2026-12-10 along a checklist of 204 items – run of 2026-12-12: 85 passed, 4 with an error, 115 still open.
Proven: start, DMA protection, kernel protection, rights of services, display, wired and Wi-Fi network with data,
files and all 15 apps; Secure Boot on, installation, update, input, sound and the mesh still open on the device. Also
still open: an independent security review from outside.

## Goals (not reached yet)

- Faster than Linux-based systems on the same hardware – the measurement series against Ubuntu on the same Beelink
  (start, idle, memory, frame time) is part of the hardware check; until then we do not claim it.
- 100 tokens per second with a 35B language model on the Beelink – today on Ultar 17.8 without and 26.5 with look-ahead (Qwen4).
- Voice control “Hey KM” on the device – the path is built and tested on Linux; speech recognition, speech output
  and their models are not in the system image yet.
- The phone edition on real phones, the Ultar kernel for ARM64.
- Workshop: an app on request on the device with a real model up to its start in its own cell, programmed apps on
  the device (the Rust toolchain on Ultar's kernel, a build cell of its own) and rebuilding with the original running
  side by side.
- An independent security review from outside.
- Releases with a root key kept offline – ceremony script and delivery path built and tested on Linux, the ceremony
  itself has not taken place yet.

KM Code Craft · Mohamad Anas Kara Mohamad · info@code-craft.tech
