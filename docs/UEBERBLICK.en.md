# Ultar OS – Overview

Status: 2026-12-26 · Based on: `main` bca20d3b8 and PR #238 · For: investors, partners, customers, new staff

Also in [German](UEBERBLICK.md) (reference version) and [Arabic](UEBERBLICK.ar.md). No prior knowledge needed.

## In three sentences

Ultar OS is an independent operating system by KM Code Craft with its own kernel written in Rust. It is not Linux with a new
interface. It is made for operators who want to control keys, updates and data themselves, and it treats Arabic as its first language.

## The problem it solves

| Problem today | How Ultar OS answers it |
|---|---|
| The system vendor decides about trust and updates | Boot chain, Secure Boot and updates depend on the operator's own keys |
| Programs see more than they need | Every app runs in its own cell and gets only individually granted permissions |
| One faulty driver endangers the whole system | Drivers are moving out of the kernel into their own processes; devices reach only their own memory |
| AI assistants send data to the cloud | The helper runs a model on the device and acts only through a fixed list of tools |
| Arabic is often an afterthought | Text, direction, search and calendar are built for Arabic first |

## Who it is for

Authorities and companies that need a high degree of control, operators of local AI, developers and technical decision makers. The
target platform is the x86-64 PC: desktop, server and workstation for local AI. Phones and ARM are not part of today's product.

![Settings in the running Ultar OS, Arabic interface](../tools/release/site/img/shots/qemu-settings-ar.webp)

*The running system in the emulator, version 0.9.9, captured on 2026-12-20. The interface is Arabic and laid out from right to left.*

## What works today

"Device" means it ran on the reference computer, a Beelink GTi15 Ultra. "QEMU" means it is checked automatically in the emulator.

| Capability | Strongest evidence |
|---|---|
| Installation, update, automatic fallback, rescue, and repair that keeps the data | Device, 2026-12-24 (laboratory image) |
| Start with Secure Boot and own keys, data key in the TPM | Device, 2026-12-25 (test keys) |
| Desktop with 17 system apps | Device: 15 started on 2026-12-11, calendar and backup ran on 2026-12-25; only some functions have been used there, the rest in QEMU or on Linux |
| Several people on one device, each with their own files | Device, 2026-12-25; a fault when switching has been fixed since, but not repeated there |
| Wired network, Wi-Fi, USB, sound, camera, Bluetooth keyboard, NVMe | Device, in part with a self-built test device as the counterpart |
| Opening, changing and saving Word, Excel and PowerPoint files in Ultar Office | Device, 2026-12-25, with our own test files |
| Helper with a local language model | Device, 2026-12-25 (it reads the person's documents and changes a table after asking); protection against injected instructions tested on Linux |
| Linux and Windows programs in cells, with their windows | QEMU, individual programs, 2026-12-25; on the device only the Linux component has been installed |
| Android programs | QEMU, 2026-12-25: our own test app on the real runtime; third-party apps and the reference device are still to be tested |
| Several devices working together (mesh) | QEMU with two installations, 2026-12-25; not proven between two real devices |
| Encrypted backup to a drive | Device, 2026-12-25 |

The full list is in [STAND.md](STAND.md) (German).

## How mature it is

**Suitable** for demonstrations, technical evaluation and supervised pilots on the reference device. **Not suitable** for
irreplaceable data, unattended continuous operation or environments that require certification.

Release 1 shipped as version 0.9.9 on 2026-12-20. The project rates its own production readiness at 5 out of 10. Still missing are:

1. a signed release candidate and its acceptance on the device,
2. 20 clean test runs and 14 clean nights in a row,
3. an endurance run of 72 hours,
4. a second person for approvals,
5. a review by an independent party.

## What makes it different

- **Its own kernel.** About 107,000 lines of Rust in the kernel, plus its own drivers. The whole code base has about 1.3 million lines of Rust.
- **Checkable claims.** Every statement names its level of evidence. About 11,800 test functions and automatic emulator runs back it up.
- **Small.** The compressed installation image of 0.9.9 is 221 MB.
- **Open about limits.** What does not work is written in the same documents as what does.

## Risks, stated openly

| Risk | Situation |
|---|---|
| Dependence on one person | The owner is solely responsible; there is no deputy |
| One device type proven | Other PCs may start but are not approved |
| No external review | All security audits so far are internal. Our own reviews on 24 and 25 December 2026 still found 145 defects, 37 of them rated high; the fixes ship with the next release |
| Young project | This repository exists since 2026-11-22 and builds on a predecessor |
| Licence of Ultar Office | The component is based on ibisOffice (AGPL-3.0); only this component is affected |

Details for due diligence: [UEBERGABE.md](UEBERGABE.md) (German).

## Next steps

Stability and a release candidate come first, then pilot operation, then further hardware and features. The order is kept in
[OFFEN-PLAN.md](OFFEN-PLAN.md) (German).

## Contact

KM Code Craft · <https://code-craft.tech> · <info@code-craft.tech> · developed by Mohamad Anas Kara Mohamad (محمد أنس قرة محمد)
