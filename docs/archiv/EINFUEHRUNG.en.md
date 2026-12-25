# Ultar OS – Introduction to the system

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../README.md)

Status: 2026-12-22 (maturity and delivery in sections 1 and 8 against `main` 7801fe52; the rest 2026-12-19) · checked against `main` 31a11e150 · Kind: introduction · In force: yes

This introduction explains Ultar OS from the ground up: what it is, how it is built, how it starts, how to use it
and where the important files are. It is meant for everybody who is new – users, testers and developers, people
or agents. It replaces no other document: what runs and how that is proven is only in [`STAND.md`](STAND.md),
everything open only in [`OFFEN-PLAN.md`](OFFEN-PLAN.md) (both in German), and the day-to-day use in detail in the
manual ([`rootfs/usr/share/ultar/handbuch/en.md`](../../rootfs/usr/share/ultar/handbuch/en.md)). Where this
introduction names a capability, it points to the place that holds the evidence.

This introduction exists in three languages with the same content and pictures in each language:
[Deutsch](EINFUEHRUNG.md), English (this file), [العربية](EINFUEHRUNG.ar.md).

**About the pictures.** The pictures are no mock-ups: they are drawn by the real code of the interface (desktop
shell, Settings, Files), the way the interface tests draw it under Linux, with the English interface and the light
look – evidence level **Linux**. The test data (user “أنس”, Arabic file names, the questions to the helper) are the
tests’ own. Section 5.9 shows the running system in QEMU. The red numbers with an arrow belong to the table under
each picture; the pictures are made by `tools/doku-bilder/einfuehrung.py` (section 11).

## Contents

1. [What is Ultar OS?](#1-what-is-ultar-os)
2. [The system at a glance](#2-the-system-at-a-glance)
3. [From power-on to the desktop](#3-from-power-on-to-the-desktop)
4. [Installation in brief](#4-installation-in-brief)
5. [Using it, with pictures](#5-using-it-with-pictures)
6. [The system’s apps](#6-the-systems-apps)
7. [Security: who may do what](#7-security-who-may-do-what)
8. [Updating and recovery](#8-updating-and-recovery)
9. [Important files and paths](#9-important-files-and-paths)
10. [For developers: build, check, contribute](#10-for-developers-build-check-contribute)
11. [Keeping this introduction up to date](#11-keeping-this-introduction-up-to-date)
12. [Terms](#12-terms)

## 1. What is Ultar OS?

Ultar OS is an independent operating system by **KM Code Craft** with its own kernel written in Rust (the
*Ultar kernel*), Arabic as its first language (interface from right to left; English and German follow) and one
code base for PC, laptop, phone and server. It is not Linux with its own interface: desktop and server run on the
Ultar kernel; programs from Linux, Windows and Android run on it in isolated cells.

The principles (from [`README.md`](../../README.md)):

| Principle | What it means |
|---|---|
| Own kernel first | no new dependency on Linux; drivers move step by step into processes of their own outside the kernel |
| Arabic first | every text is written in Arabic first; all texts come from language catalogues, never hard-coded |
| Capabilities, not device classes | the system follows what the device can do (touch, battery, modem, second screen) |
| Security before features | every app in its own cell, everything shipped is signed, anything dangerous is confirmed by the person in the system’s own window |
| Proven, not claimed | every “runs” names its evidence level (device, QEMU, Linux, built, unproven) |

**Maturity.** The workspace version is 0.9.10 (`Cargo.toml`, `[workspace.package]`); on the device it is shown
under Settings › About. Release 1 was delivered as 0.9.9 (2026-12-20). What the product covers, on which
hardware it is proven and what it cannot do is in [`README.md`](../../README.md), “Produkt und Grenzen” (German). It is not
released for production use: the owner’s first goal is *PRE-PRODUCTION-READY* (all software
requirements, tested automatically), then the hardware validation, and only then *PRODUCTION-READY*
([`OFFEN-PLAN.md`](OFFEN-PLAN.md), section “Meilenstein PRE-PRODUCTION-READY”). The reference device is the
Beelink GTi15 Ultra; the Lenovo ThinkPad P1 Gen 3 is postponed ([`DRIVER-TARGETS.md`](DRIVER-TARGETS.md)).

**Evidence levels**, as used in every document:

| Level | Meaning |
|---|---|
| Device | ran on the test machine (with date and image) – [`STAND.md`](STAND.md) section 1 |
| QEMU | ran in QEMU or the CI – section 2 |
| Linux | ran as a test under Linux – section 3 |
| built | code on `main`, not run – section 4 |
| unproven | cannot be checked here |

## 2. The system at a glance

Ultar OS consists of seven areas; dependencies only point downwards, which `ultar-check` verifies on every change
([`integration/ultar-check.md`](integration/ultar-check.md)).

```mermaid
flowchart TB
  subgraph Apps["Apps – each in its own cell"]
    A1["System apps<br/>apps/"]
    A2["Foreign apps: .deb, .exe/.msi, .apk<br/>external/, ultar-foreign"]
  end
  subgraph Platform["Platform – platform/"]
    P1["Compositor<br/>ultar-compositor"]
    P2["Desktop shell<br/>ultar-desktop"]
    P3["Lock screen, system dialogs,<br/>keyboard, input"]
  end
  subgraph Services["System services – system/services/"]
    S1["Network, sound, Bluetooth,<br/>camera, printing …"]
    S2["Helper ultar-agentd,<br/>language model ultar-infer"]
    S3["Driver processes<br/>(Wi-Fi, USB, sound, disk, NPU …)"]
  end
  subgraph Core["System core – system/core/, system/hal/"]
    C1["ultar-init<br/>(first process)"]
    C2["System bus<br/>ultar-bus / ultar-busd"]
    C3["Launcher ultar-launcher,<br/>packages, update, driver choice"]
  end
  subgraph Kernel["Ultar kernel – kernel/"]
    K1["Memory, processes, system calls,<br/>ext4, network, IOMMU, device handle"]
    K2["Loader ultar-loader<br/>(UEFI, A/B, signature)"]
  end
  HW["Hardware and firmware (UEFI, TPM)"]
  Apps --> Platform --> Services --> Core --> Kernel --> HW
  D["Drivers – drivers/<br/>signed packages .utr, depot"] -.-> S3
  D -.-> K1
```

| # | Area | Folder | What lives there | Read on |
|---|---|---|---|---|
| 1 | Kernel | `kernel/ultar-kern`, `kernel/ultar-loader` | memory, processes, system calls, file systems (ext4, exFAT, NTFS), network and TCP, IOMMU (Intel VT-d, AMD-Vi), UEFI loader | [`integration/`](integration/), group “Kern” |
| 2 | Drivers | `drivers/` | signed driver packages `.utr`, depot for the installation medium, kernel drivers | [`TREIBER-STAND.md`](TREIBER-STAND.md), [`integration/treiber-sicherheit.md`](integration/treiber-sicherheit.md) |
| 3 | System core | `system/core/`, `system/hal/` | start (`ultar-init`), system bus, launcher, packages, update, language (`ultar-i18n`), device profile, hardware interface | [`integration/ultar-init.md`](integration/ultar-init.md), [`integration/ultar-bus.md`](integration/ultar-bus.md) |
| 4 | System services | `system/services/` | 53 services: network, sound, Bluetooth, camera, printing, account, device mesh, helper, language model, driver processes | [`integration/system-services.md`](integration/system-services.md) |
| 5 | Platform | `platform/` | compositor, desktop shell, phone interface, lock screen, system dialogs, on-screen keyboard, toolkit `ultar-ui` | [`COMPOSITOR.md`](COMPOSITOR.md), [`integration/desktop-shell.md`](integration/desktop-shell.md) |
| 6 | System apps | `apps/` | Settings, Files, Browser, Store, Phone, Office … (section 6) | [`APP-RULES.md`](APP-RULES.md) |
| 7 | Foreign apps | `external/` | packages for third-party services, Ultar Office (ibisOffice) | [`FREMD-APPS.md`](FREMD-APPS.md), [`integration/ultar-foreign.md`](integration/ultar-foreign.md) |

**How the parts talk.** Programs of the system talk only over the system bus: typed calls and topics over Unix
sockets, routed by `ultar-busd`, with a “deny everything that is not allowed” rule per identity
(`/etc/ultar/bus-policy.toml`). Files reach apps as single open file descriptors, not as folder access. Windows go
through the compositor, which hands out roles (shell, lock screen, system dialog, keyboard) only to the identities
its rights file names (`/etc/ultar/compositor-rights.toml`).

## 3. From power-on to the desktop

```mermaid
flowchart LR
  F["UEFI firmware<br/>Secure Boot"] --> L["ultar-loader<br/>\EFI\BOOT\BOOTX64.EFI"]
  L -->|"signature checked,<br/>slot A or B,<br/>rollback floor, TPM measurement"| K["Ultar kernel"]
  K -->|"system partition only<br/>through verity (hash tree)"| U["data key:<br/>TPM + PIN or passphrase"]
  U --> I["ultar-init<br/>(first process)"]
  I --> D["services in order,<br/>each with its own identity"]
  D --> C["compositor +<br/>lock screen"]
  C --> S["desktop shell"]
  L -.->|"both slots broken"| R["rescue system<br/>\EFI\ULTAR\RESCUE.EFI"]
```

1. **Loader.** The firmware starts `ultar-loader`. It picks the slot (A or B) from the slot table, checks the
   kernel’s Ed25519 signature in memory before starting it, admits no version below the rollback floor and
   measures into the TPM ([`integration/boot-ab.md`](integration/boot-ab.md),
   [`integration/secure-boot.md`](integration/secure-boot.md)).
2. **Kernel.** The kernel mounts the running slot’s system partition only through a checking block device: every
   4 KiB block read is checked against the signed hash tree ([`integration/verity-start.md`](integration/verity-start.md)).
3. **Unlocking the data.** The data is always encrypted. With a TPM the chip releases the key only to the unchanged
   Ultar start together with the PIN; otherwise a passphrase applies
   ([`integration/installer-boot.md`](integration/installer-boot.md), manual `first-start`).
4. **Starting the services.** `ultar-init` starts every service confined, in order, with readiness and only with the
   identity and kernel rights of its service file (`/etc/ultar/services/*.toml`); rarely used services start on
   demand ([`architecture/dienste-bei-bedarf.md`](architecture/dienste-bei-bedarf.md)).
5. **Lock screen, then desktop.** While the screen is locked, no input reaches an app.

![Lock screen with clock, date and Hijri date, user, Unlock, notifications, Emergency and Emergency power-off](einfuehrung/en/07-sperrbildschirm.png)

*Lock screen.*

| No. | What | Note |
|---|---|---|
| 1 | Date and below it the Hijri date | calendars come from `ultar-i18n` |
| 2 | The person signing in | |
| 3 | “Unlock” | opens the password entry; a wrong password is refused, after a short wait the same screen accepts the right one |
| 4 | Notifications | only count and app; the content stays hidden until unlocked |
| 5 | “Emergency” | emergency contact and medical details, emergency call, without unlocking ([`integration/settings-wiring.md`](integration/settings-wiring.md)) |
| 6 | “Emergency power-off” | switch off without unlocking |

## 4. Installation in brief

The installer follows Ubuntu’s flow with steps of its own (specification: [`DESKTOP-SPEC.md`](DESKTOP-SPEC.md) §6,
use: manual `install`, structure: [`integration/installer-boot.md`](integration/installer-boot.md)):

1. Start from the installation medium; “Try Ultar OS” changes nothing, “Install Ultar OS” goes on.
2. Language, accessibility, keyboard, network (not required), kind (“Desktop” or “Server without interface”).
3. **Hardware and drivers:** the medium’s drivers are tried on the device; if one is missing, installation still goes on.
4. Components (office, developer, media …) – can be changed later in the Ultar Store.
5. Disk: whole disk, next to an existing system, or manual (EFI, slot A, slot B, data).
6. Encryption: with a TPM a PIN (6–16 characters) and a recovery key of 48 digits – keep it apart from the device;
   without a TPM a passphrase.
7. Account, time zone, summary. Nothing is written before you confirm there.

Testers have their own guide with a checklist A to Z: [`HARDWARE-TESTANLEITUNG.md`](HARDWARE-TESTANLEITUNG.md) (German).

## 5. Using it, with pictures

### 5.1 The desktop

![Desktop with bar, start button, search, pinned apps, trash, language, status and clock](einfuehrung/en/01-desktop.png)

*Desktop.*

| No. | What | How to use it |
|---|---|---|
| 1 | Start button (Ultar mark) | opens the start surface (Super key) – section 5.2 |
| 2 | Search | apps, settings pages, commands, calculator, characters (Super+S) |
| 3 | Pinned apps: Files, Browser, Terminal, Text editor, Store, Settings | click starts, middle click opens a new window, Super+1 … 9 |
| 4 | Trash | |
| 5 | Input language (EN / ع) | Super+Space switches |
| 6 | Status area (network, sound, battery) | opens the quick settings – section 5.3 |
| 7 | Clock and date | opens calendar and notifications (Super+N) |
| 8 | Home folder on the desktop | icons can be set under Settings › Desktop and dock |

In Arabic everything is mirrored: start button and search on the right, clock on the left (picture in section 5.9).

### 5.2 The start surface

![Start surface with search field, pinned apps, All apps, Recent, user and power](einfuehrung/en/02-startflaeche.png)

*Start surface.*

| No. | What | How to use it |
|---|---|---|
| 1 | Search field | just start typing; Arabic is matched tolerantly (with or without hamza and vowel marks) |
| 2 | Pinned | the fixed apps of the start surface |
| 3 | All apps | list of all installed apps (Super+A) |
| 4 | Recent | recently opened apps, settings pages and files |
| 5 | The person signed in | |
| 6 | Power | suspend, restart, power off, sign out, switch user |

### 5.3 Quick settings

![Quick settings with tiles, arrow to the list, power mode, brightness, lock and power options](einfuehrung/en/03-schnelleinstellungen.png)

*Quick settings. “Service stopped” says honestly that no network service runs in the test.*

| No. | What | How to use it |
|---|---|---|
| 1 | Tile (here Wi-Fi) | a click switches it on or off |
| 2 | The tile’s arrow | opens the list (Wi-Fi networks, Bluetooth devices, sound output) |
| 3 | Power mode | Saver, Balanced, Performance |
| 4 | Brightness | slider |
| 5 | Lock | locks at once |
| 6 | Power options | as in the start surface |

### 5.4 The most important shortcuts

Super is the Windows key. Full list: manual `shortcuts`, specification [`DESKTOP-SPEC.md`](DESKTOP-SPEC.md) §5.4.

| Shortcut | Effect | Shortcut | Effect |
|---|---|---|---|
| Super | start surface | Super+H | helper |
| Super+A | all apps | Super+Shift+H | helper explains the screen |
| Super+S | search | Super+I | Settings |
| Super+Tab | overview of all windows | Super+E | Files |
| Alt+Tab | switch windows | Super+N | calendar and notifications |
| Super+D | show the desktop | Super+P | display mode (several screens) |
| Super+Arrow | snap a window to an edge or corner | Super+K | continue on another device |
| Alt+F4 | close the window | Print | screenshot into the Pictures folder |

None of them works while the screen is locked.

### 5.5 Settings

![Settings with search, sidebar groups, home cards, last changes and Show all](einfuehrung/en/05-einstellungen.png)

*Settings home page (Super+I).*

| No. | What | Note |
|---|---|---|
| 1 | “Search settings” | searches all pages |
| 2 | Sidebar groups (here “Connections”) | 36 areas in six groups: Connections, Device, Personalization, Apps and accounts, Security and safety, System |
| 3 | Home cards | the device’s state at a glance, a click opens the area; a service that is not running is named with its reason |
| 4 | “Last changes” | every change takes effect at once and can be undone here |
| 5 | “Show all” | the whole list of changes |

“Solve a problem” exists for Wi-Fi, network, sound, Bluetooth and displays. Settings the system does not carry out
yet are not shown ([`integration/settings-wiring.md`](integration/settings-wiring.md)).

### 5.6 Files

![Files app with places, path, search, new, view, trash and drive](einfuehrung/en/06-dateien.png)

*Files (Super+E), the Documents folder.*

| No. | What | Note |
|---|---|---|
| 1 | Places: home folder, Documents, Downloads, Pictures, Music, Videos | they live under `/data/ultar/areas/` (section 9) |
| 2 | Path with back and forward, number of items | |
| 3 | Search in the current folder (Ctrl+F) | by name and content, Arabic matched tolerantly |
| 4 | New (folder) | |
| 5 | View: grid, list, two panes | |
| 6 | Trash | restore, delete for good, empty |
| 7 | Eject a drive (here a USB drive) | |

Files treats archives (zip, tar, 7z, rar) as hostile input: checked names, no links, limits on entries and size;
rar in a process of its own (`ultar-unrar`). It offers `.deb`, `.apk`, `.exe` and `.msi` for installation
(section 6).

### 5.7 When an app needs a permission

![System dialog: Deny, Allow once, Always allow](einfuehrung/en/08-rechtefrage.png)

*Permission question.*

| No. | Choice | Effect |
|---|---|---|
| 1 | Deny | the app does not get the permission |
| 2 | Allow once | only for this access |
| 3 | Always allow | until it is changed under Settings › Privacy and security |

The system always asks this question in its own window, never the app itself: an app can neither draw nor answer
the dialog ([`COMPOSITOR.md`](COMPOSITOR.md), [`APP-RULES.md`](APP-RULES.md)).

### 5.8 The helper

![Helper sheet with model badge, input, screen question, tabs, notice, steps, Stop, Incognito and Whole log](einfuehrung/en/04-helfer.png)

*The helper’s sheet, opened with Super+H.*

| No. | What | Note |
|---|---|---|
| 1 | What it thinks with: here “Local · on this device” | otherwise the model of a paired device or a cloud model, if set up |
| 2 | Request in your own words, “Send” | without a language model it understands fixed commands and answers from the manual |
| 3 | “What is on the screen?” (Super+Shift+H) | looks only after consent in the system window and only once; system windows appear black to it |
| 4 | Kind of request: Automatic, Answer, Screen, Selection (the text just copied), Do it | |
| 5 | “The helper only explains” | acting is off until the person switches it on under Settings › Assistant |
| 6 | Every step with its area and result (“Done”) | |
| 7 | Incognito (Super+Shift+P) | nothing is stored, no model gets a word |
| 8 | Stop (or Esc) | ends the wait |
| 9 | Whole log | also under Settings › Assistant › “What the assistant did” |

The helper acts only through a fixed list of system tools; anything dangerous (restart, delete …) is confirmed by
the person first in the system window. What it reads in documents or on the screen is content to it, never an
order. On request it also builds apps from checked templates (workshop). Structure:
[`integration/ultar-agentd.md`](integration/ultar-agentd.md), [`HELFER-AYO-PLAN.md`](HELFER-AYO-PLAN.md),
[`WERKSTATT-PLAN.md`](WERKSTATT-PLAN.md).

### 5.9 In the running system

![Settings in the running system, Arabic interface in QEMU](../../tools/release/site/img/shots/qemu-settings-ar.webp)

*Settings in the running Ultar OS, captured in the CI run `vmware-input` (QEMU, Arabic, dark look). Everything is
mirrored: sidebar on the right, window buttons on the left, start button bottom right, clock bottom left.*

## 6. The system’s apps

System apps live under `apps/`, each with its own manifest `apps/<crate>/ultar-app.toml` (permissions, what it
opens, limits). Which of them go into the desktop image is set by `tools/vm/system-apps.sh`.

| App | Crate | For | Document |
|---|---|---|---|
| Settings | `ultar-settings` | all settings, “Solve a problem” | [`integration/settings-wiring.md`](integration/settings-wiring.md) |
| Files | `ultar-files` | folders, drives, archives, trash | [`integration/ultar-files.md`](integration/ultar-files.md) |
| Ultar Store | `ultar-store` | find, install, update, remove apps; offline from signed sources | [`integration/ultar-store.md`](integration/ultar-store.md) |
| Browser | `ultar-web` | web pages, tabs, private mode, downloads | [`integration/ultar-web.md`](integration/ultar-web.md) |
| Phone | `ultar-phone` | calls over the Ultar number or the mobile network, contacts | [`integration/ultar-phone.md`](integration/ultar-phone.md) |
| Text editor | `ultar-editor` | text, Arabic and Latin mixed | manual `app-editor` |
| PDF reader | `ultar-pdf` | read, search, sign | [`integration/ultar-pdf.md`](integration/ultar-pdf.md) |
| Terminal | `ultar-terminal` | commands, one command per line | [`integration/ultar-terminal.md`](integration/ultar-terminal.md) |
| Images, Media, Camera | `ultar-images`, `ultar-media`, `ultar-camera` | view, play, record | [`integration/ultar-images.md`](integration/ultar-images.md), [`integration/ultar-media.md`](integration/ultar-media.md), [`integration/kamera-app.md`](integration/kamera-app.md) |
| Disks | `ultar-disks` | drives, partitions, formatting | [`integration/ultar-disks.md`](integration/ultar-disks.md) |
| Tasks | `ultar-tasks` | running programs and services (task manager) | [`integration/ultar-tasks.md`](integration/ultar-tasks.md) |
| Remote view | `ultar-remote` | another device’s screen | [`integration/remote-view.md`](integration/remote-view.md) |
| Ultar Office | `external/ibis-office` (package `office-suite`) | documents and spreadsheets on the desktop | manual `app-office` |
| Word processor, Spreadsheet | `ultar-doc`, `ultar-sheet` | phone image only | [`integration/ultar-doc.md`](integration/ultar-doc.md), [`integration/ultar-sheet.md`](integration/ultar-sheet.md) |
| App builder, code workshop | `ultar-appbuilder`, `ultar-codewerk` | check, build, sign apps of your own | [`integration/ultar-codewerk.md`](integration/ultar-codewerk.md) |

**Programs from other systems.** A `.deb` (Linux), `.exe`/`.msi` (Windows through Wine) or `.apk` (Android) is
recognised by its content and – only with an administrator – installed into a Linux area; every program runs in its
own cell, and there is no “unsafe mode” ([`FREMD-APPS.md`](FREMD-APPS.md)).

## 7. Security: who may do what

```mermaid
flowchart TB
  P["Person"] -->|"confirms in the system window"| SYS["System: compositor roles,<br/>system dialog, lock screen"]
  SYS --> L["Launcher ultar-launcher"]
  L -->|"own identity, own cell,<br/>only the rights of the signed manifest"| APP["App"]
  APP -->|"system bus: only allowed calls"| SVC["Services (each with its own identity)"]
  SVC --> K["Ultar kernel"]
  DRV["Driver process<br/>(device handle only)"] -->|"DMA only through the IOMMU"| HW["Device"]
  K --- DRV
```

| Layer | Protection | Evidence and details |
|---|---|---|
| Start | Secure Boot, signed loader and kernel, A/B with rollback floor, verity for the system partition, TPM measurement | [`integration/secure-boot.md`](integration/secure-boot.md), [`integration/boot-ab.md`](integration/boot-ab.md) |
| Data | always encrypted; key sealed in the TPM (PCR 0/2/4/7 + PIN) or passphrase | [`integration/installer-boot.md`](integration/installer-boot.md) |
| Kernel | ASLR and KASLR, CPU protection (SMEP, SMAP …), allow-list of system calls per thread | [`integration/kernel-aslr.md`](integration/kernel-aslr.md), [`integration/kernel-cpu-schutz.md`](integration/kernel-cpu-schutz.md), [`integration/kernel-isolation.md`](integration/kernel-isolation.md) |
| Drivers | drivers move out of ring 0 into processes of their own with only a device handle (`/dev/ultar/pci`); DMA only through the IOMMU | [`integration/pci-griff.md`](integration/pci-griff.md), [`integration/iommu.md`](integration/iommu.md), [`architecture/adr-treiber-benutzermodus.md`](architecture/adr-treiber-benutzermodus.md) |
| Services | each its own identity (`/etc/ultar/ids.toml`), only the kernel rights of its service file, bus denies by default | [`integration/kernel-identities.md`](integration/kernel-identities.md), [`integration/ultar-bus.md`](integration/ultar-bus.md) |
| Apps | own identity, own cell (namespaces, memory group, no kernel rights), signed packages, revocation | [`integration/ultar-launcher.md`](integration/ultar-launcher.md), [`APP-RULES.md`](APP-RULES.md) |
| Helper | fixed tools only, areas granted one by one, dangerous actions only after confirmation, content never an order | [`integration/ultar-agentd.md`](integration/ultar-agentd.md) |
| Remote access | SSH off; when switched on the system asks before it starts, sessions run as the separate identity `entwickler` | [`integration/ssh.md`](integration/ssh.md) |

The binding security architecture is [`ARCHITECTURE-DECISION-SECURITY.md`](ARCHITECTURE-DECISION-SECURITY.md), the
threat model [`SECURITY-THREAT-MODEL.md`](SECURITY-THREAT-MODEL.md) and
[`security/THREAT-MODEL.md`](security/THREAT-MODEL.md), the latest audit
[`security/SECURITY-EXECUTIVE-SUMMARY.md`](security/SECURITY-EXECUTIVE-SUMMARY.md). Which of these layers are
proven on the device is said only by [`STAND.md`](STAND.md).

## 8. Updating and recovery

```mermaid
stateDiagram-v2
  state "Slot A runs" as RunA
  state "Trial start of slot B" as TrialB
  state "Slot B runs (confirmed)" as RunB
  state "Rescue system RESCUE.EFI" as Rescue
  [*] --> RunA
  RunA --> TrialB: signed update into slot B, restart
  TrialB --> RunB: reports healthy
  TrialB --> RunA: 3 failed starts or watchdog
  RunA --> Rescue: no slot can start
```

- **System:** Settings › Updates (or from a USB drive). Every update is signed, older versions are refused, the
  new one goes into the second slot; the running one stays untouched ([`SYSTEM-UPDATE.md`](SYSTEM-UPDATE.md)).
- **Fallback:** if the new version fails to start three times, the loader starts the previous one by itself; a
  hanging trial start is restarted by the hardware watchdog.
- **Rescue:** if both slots are unusable, the signed rescue system `\EFI\ULTAR\RESCUE.EFI` starts.
- **Apps:** in the Ultar Store under “Updates”; **drivers:** Settings › Drivers and hardware, “Restore previous”.
- **Delivery:** the CI builds and signs images and packages through GitHub Actions; the online keys are
  kept in a protected environment, AWS KMS is only an option
  ([`integration/delivery.md`](integration/delivery.md), [`integration/release.md`](integration/release.md)).

## 9. Important files and paths

### 9.1 In the running system

| Path | Content |
|---|---|
| `\EFI\BOOT\BOOTX64.EFI` (partition `ULTAR-EFI`) | the loader `ultar-loader` |
| `\EFI\ULTAR\RESCUE.EFI` | rescue system |
| `/etc/ultar/services/*.toml` | service files: program, identity, kernel rights, triggers |
| `/etc/ultar/ids.toml` | fixed identities (uid) of services and groups |
| `/etc/ultar/bus-policy.toml` | who may call what on the system bus |
| `/etc/ultar/compositor-rights.toml` | which identity has which role on the screen |
| `/etc/ultar/trusted-keys`, `/etc/ultar/update-keys/` | trusted keys for packages and updates |
| `/usr/share/ultar/handbuch/{de,en,ar}.md` | manual; the helper answers from it |
| `/data/ultar/areas/{home,documents,downloads,media-*,desktop}` | the person’s file areas shown by Files |
| `/data/ultar/programs/<id>` | installed apps |
| `/data/ultar/models` | language models (model packs) |
| `/data/ultar/<service>` | data per service (e.g. `agentd`, `settings`, `contacts`, `mesh`) |
| `/run/ultar/ui/compositor.sock`, `/run/ultar/appbus/bus.sock` | sockets of the compositor and the app bus |
| `/dev/ultar/pci`, `/dev/ultar/pcm`, `/dev/ultar/hci0` | device handle for driver processes, sound, Bluetooth |

### 9.2 In the repository

| Path | Content |
|---|---|
| `AGENTS.md`, `CLAUDE.md` | mandatory steps of every new session |
| `docs/README.md` | index of all documents and the binding working rules |
| `docs/STAND.md`, `docs/OFFEN-PLAN.md` | the one status, the one list of open items |
| `docs/integration/` | one technical document per building block (purpose, structure, behaviour and limits, verification, open, history) |
| `kernel/ultar-kern/src/` | the kernel (e.g. `iommu/`, `ext4/`, `efi.rs`, `kaslr.rs`) |
| `rootfs/` | files that go into the image as they are (`etc/ultar/…`, `usr/share/ultar/…`) |
| `tools/vm/make-vmware.sh`, `tools/vm/system-apps.sh` | build the desktop image, define the system apps |
| `tools/kern-test/` | build the kernel and check it in QEMU (`ci.sh`, `qtest.py`, check scripts per driver) |
| `tools/ultar-check/` | rule check of the repository |
| `tools/doku-check.py` | rule check of the documents |
| `tools/release/site-src/` | source of the website (output `tools/release/site/`) |
| `server/` | account and store server, signing service |
| `assets/` | brand, fonts, icons |

## 10. For developers: build, check, contribute

```bash
cargo test --workspace --exclude ultar-llm          # tests of the system
cargo run -p ultar-check -- all                     # rules of the repository
tools/kern-test/ci.sh                               # build the Ultar kernel, start it in QEMU, check drivers and bus
drivers/depot/build.sh --test-key                   # build the driver depot with a test key
python3 tools/doku-check.py                         # rules of the documents
```

The kernel test needs `rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools` (Ubuntu 24.04).
Which CI jobs a change triggers is described in [`integration/ci.md`](integration/ci.md).

**How we work here** (binding: [`README.md`](README.md), “Regeln für alle, die hier arbeiten”):

1. Read `docs/README.md`, `docs/STAND.md`, `docs/OFFEN-PLAN.md`; whatever is listed under “In Arbeit” nobody else starts.
2. Enter your own item under “In Arbeit”, then work in your own branch (`offen/<no>-<keyword>`,
   `fix/<keyword>`, `doku/<keyword>`).
3. At the end remove the entry and update `OFFEN-PLAN.md`, `STAND.md` and the technical document;
   `tools/doku-check.py` must finish without findings.
4. No new status, finding, plan or note files; new files only as a technical document under `docs/integration/`
   or as an introduction, guide or ADR, with an entry in the index.
5. Code: English identifiers, no crashes through `unwrap`, texts only through language keys, `unsafe` only with
   `// SAFETY:`; interfaces follow [`BRAND.md`](BRAND.md), [`ui/STIL-ULTAR-KLAR.md`](ui/STIL-ULTAR-KLAR.md) and
   [`APP-RULES.md`](APP-RULES.md).

## 11. Keeping this introduction up to date

- There are three versions with the same content: `EINFUEHRUNG.md` (German), `EINFUEHRUNG.en.md` (English),
  `EINFUEHRUNG.ar.md` (Arabic). A change belongs in all three.
- The pictures live under `docs/einfuehrung/<ar|en|de>/` and are made by `tools/doku-bilder/einfuehrung.py`
  (numbers and arrows are coordinates there, mirrored for Arabic). Arabic and English source pictures are in the
  repository; the German ones are rendered – the steps are at the top of the script. When an interface changes,
  make the pictures again and check the tables under the pictures in all three versions.
- When a capability changes, the evidence goes into [`STAND.md`](STAND.md) and the use into the manual; here only
  what concerns the overview is updated.

## 12. Terms

| Term | Meaning |
|---|---|
| Ultar kernel | the own kernel in Rust (`kernel/ultar-kern`) |
| Cell | an app’s isolated area: own identity, own namespaces, memory limit, no kernel rights |
| Slot A/B | two system areas; updates always go into the one not running |
| Verity | checking every block read from the system partition against a signed hash tree |
| Driver process | a driver outside the kernel that reaches its device only through a device handle and the IOMMU |
| System bus | the one way programs of the system talk to each other (`ultar-bus`) |
| Helper | the built-in assistant (`ultar-agentd`), thinks with a local, paired or cloud model |
| Device mesh | paired Ultar devices: continue, files, clipboard, calls ([`integration/ultar-mesh.md`](integration/ultar-mesh.md)) |
| Workshop | apps on request that the helper builds from checked building blocks |
| `.uap`, `.utr` | signed app package, signed driver package |
| Evidence level | device, QEMU, Linux, built, unproven (section 1) |
