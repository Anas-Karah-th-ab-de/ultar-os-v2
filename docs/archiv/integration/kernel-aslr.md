# Ultar kernel – address-space layout randomisation (ASLR, KASLR)

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-14 · kernel places in 4-KiB steps: branch `fix/sa5-rest` (SA-5) on `main` e1b170de0, KVM/QEMU result in `STAND.md` 1.0i · before: 2026-12-13, branch `claude/project-thread-5tco68` (SA-2, on top of `main` f52c1e7f) · Evidence: QEMU/TCG 13.12.2026 (`aslrtest` 8 starts, kernel at 6 different places in 6 starts with 1 GiB and 6 GiB, `ci.sh` gate list, `panik-test`, `iommu-fehler`, `sysfuzz`, `wine-kern`, `launcher-e2e`, `startbild-signatur`); device: not run

## Purpose

Finding V-01 of the security audit SA-1 (`docs/security/VULNERABILITY-REGISTER.md`): every process and the kernel
itself lay at the same addresses on every start – a memory bug in a program or in the kernel could jump to known
code. Now every program start draws new places for program, loader, stack, mmap area and heap, and the kernel
moves itself to a random place before it does anything else.

## Structure

| Part | Where |
|---|---|
| layout of a program (`Layout::draw`, bands, entropy) | `kernel/ultar-kern/src/proc.rs` (`Layout`, `load_elf`) |
| top of the main stack per process group | `proc.rs` `Group::stack_top`; `syscall.rs` (fork keeps it, execve draws anew); `vmplace.rs` (gap below the stack, mmap limit); `procfs.rs` (`[stack]` in maps); stack growth in the page fault (`proc.rs`) |
| kernel move | `kernel/ultar-kern/src/kaslr.rs`, first step of `efi_main` (`main.rs`); the old image is wiped after the kernel's own page tables are up |
| report | `/proc/ultar/sicherheit`: lines `kaslr …` and `aslr an (…)` |
| gate | `kernel/ultar-kern/user/aslrtest.c` (static PIE), `tools/kern-test/ci.sh` (`ASLRTEST: ALLES OK`, `kaslr an (`) |

## Behaviour and limits

### Programs

| What | Band | Entropy |
|---|---|---|
| program (PIE, `ET_DYN`) | `0x5555_5555_4000` + up to 1 TiB | 28 bits of pages |
| mmap area (grows upwards, skips taken ranges) | `0x7e00_0000_0000` + up to 1 TiB | 28 bits |
| dynamic loader | `0x7fe0_0000_0000` + up to 64 GiB | 24 bits |
| top of the main stack | `0x7fff_ffff_f000` − up to 16 GiB | 22 bits |
| heap (break) of a PIE | end of the program + up to 32 MiB | 13 bits |

The bands do not overlap, so no draw makes two meet. The values come from the kernel's DRBG (`zufall.rs`), the
same as `AT_RANDOM`. Programs bound to fixed addresses (`ET_EXEC`, Wine's low windows, `MAP_FIXED`) keep their
addresses, as on Linux; their mmap area and stack are still random. A `fork` child keeps the parent's layout
(same memory), `execve` draws anew. `personality(ADDR_NO_RANDOMIZE)` is not offered.

### Kernel

`efi_main` first copies the whole image (`SizeOfImage` from the PE header) to pages allocated at a random
page-aligned (4 KiB) address below 4 GiB (`AllocatePages` with `AllocateAddress`, type loader code: the kernel never hands
those pages out, `efi::usable`), applies the image's own base relocations (`.reloc`, only `DIR64`; any other type
leaves the kernel in place), and continues in the copy. Places: first 1.25–1.94 GiB and 2–4 GiB in 4-KiB steps (about
700 000 places, 19.4 bits; until 14.12.2026 2-MiB steps, 1376 slots, 10.4 bits – SA-3 N-04); only when none of them
is free the big window under 2 GiB (256 MiB–1.25 GiB, about 260 000 places) – that window
opens only with 4 GiB of memory, so a machine that needs the fallback loses nothing. The window for programs bound
to fixed addresses (4–256 MiB) and Wine's window are never taken. Random source: RDRAND, else RDSEED, else (SA-7, 14.12.2026, SA-3 N-04) 256 mixed readings of the time-stamp
counter – far weaker, reported as `kaslr an (…; SCHWACHE Zufallsquelle: Zeitstempel, kein RDRAND/RDSEED)`; how many
bits that gives is not measured (the DRBG does not run yet).
After the kernel's page tables are up the old image is overwritten with zeros: no code and no data stays at the
address the firmware chose.

Nothing of this stops a start: no free slot after 48 tries per range, an image without relocation table
or with another relocation type – the kernel stays where the firmware put it and `/proc/ultar/sicherheit` says
`kaslr AUS (…)` with the reason. The file `\ultar\kaslr` with `aus` on the start partition switches the move off
(a firmware that does not run loader code it allocated).

Limits: physical placement only (the kernel runs identity-mapped), granularity 4 KiB (one page); the copy is below 4 GiB.
A kernel information leak still reveals the place – the kernel prints no own addresses in the log or in `/proc`.

## Verification

* `aslrtest` (QEMU, in `ci.sh`): 8 starts by fork + execve, program, stack, mmap and heap differ in all 8;
  `/proc/self/maps` names the stack where it lies; a fork child has the parent's layout.
* `stapeltest` reads the stack's top from `/proc/self/maps` (gap below the growth area, stack clash).
* KASLR: QEMU monitor `info registers` in idle, 13.12.2026: 1 GiB `0x149ccb82`, `0x28d22ee7`, `0x15d22ee7`,
  `0x10d22ee7`; 6 GiB `0x77922ee7`, `0x6df22ee7` (big window stays free). Evidence files in the project folder
  `sicherheitsaudit/belege/sa2/`.
* Not affected (QEMU 13.12.2026): `ci.sh` gate list, `panik-test.sh` (25), `iommu-fehler.sh`, `sysfuzz.sh`,
  `wine-kern.sh`, `launcher-e2e.sh`, `startbild-signatur.sh` (21), `hallo-glibc` (dynamic glibc).

## Open

On a device not run (Beelink: firmware placement, loader code executable). OFFEN-PLAN 7.23.
