# What Wine, ART and other Linux programs need from the Ultar kernel (stage K2)

Status: 2026-12-05 · checked against `main` 4eee87dd · Evidence: QEMU (`wine-kern.sh` in `ci.sh`; Wine through `foreign-e2e.sh` on 2026-11-28; ART check `android-art`)

## Purpose

Programs of other systems run on the Ultar kernel through the Linux ABI (`docs/integration/ultar-foreign.md`).
Wine (Windows programs, stage P4) and ART (Android apps, stage P5) need parts of that ABI that plain Linux
programs rarely use: address wishes, partial unmapping, a second low address window, exact fault information,
`waitid`, the GS base, alternate signal stacks, shared file mappings. This document lists what the kernel offers
for them, what is delimited (32-bit Windows programs) and how far Wine and ART get.

## Structure

Each part has a check in `kernel/ultar-kern/user/winetest.c` (`tools/kern-test/wine-kern.sh`, verdict
`WINE-KERN: ALLES OK`, a step of `tools/kern-test/ci.sh`) or in the kernel tests named in the tables
(`fenstertest`, `ext4test`). Whole programs: `tools/kern-test/foreign-e2e.sh` (`foreigntest`).

## Behaviour and limits

### Address space

| Part | Behaviour | Check |
|---|---|---|
| Address wishes | `mmap` takes a free hint; `MAP_FIXED_NOREPLACE` gives that address or `EEXIST` (never another one); `MAP_FIXED` replaces what lies there (pages, reservations, shared mappings); `MAP_32BIT` places below 2 GiB; 64 GiB `MAP_NORESERVE` reservations | winetest placement |
| Partial `munmap`/`mremap` | a page out of the middle, the rest stays; `mremap` grows in place when the space behind is free (also without `MREMAP_MAYMOVE`, as Linux), else `ENOMEM`/moves; `munmap` and `MAP_FIXED` skip page-table levels without own tables (a 64 GiB range is gone in a few steps) | winetest, fenstertest K13 |
| Second low window | `0x7c000000–0x80000000` belongs to processes (Wine's preloader at `0x7d400000`, Windows' shared user data at `0x7ffe0000`) when the firmware map holds only free memory there, the framebuffer, the firmware stack and no device memory (PCI BARs, ECAM) lie there; then the kernel never allocates from it. The boot lines say whether it is open (`[speicher] Fenster …`). A lazy page in a low window replaces the kernel's 2 MiB page of that window (the user access meets a present page without the user bit: handled like an absent one, its TLB entry flushed) | winetest, boot line |
| Fault information | `si_addr`, `si_code` (`SEGV_MAPERR`/`SEGV_ACCERR`) and `REG_CR2` in the signal frame; a fatal exception other than a page fault logs its error code and the instruction's bytes | winetest |
| `/proc/<pid>/maps` | the own group's ranges in the Linux layout: reservations, shared mappings, mapped pages outside them, `[stack]`, `[heap]`; glibc's `pthread_getattr_np` (ART's thread stack) finds the main stack | winetest |

### Processes, signals, threads

| Part | Behaviour | Check |
|---|---|---|
| `waitid` (247) | `P_PID`, `P_ALL`, `P_PGID`; `WEXITED`, `WNOHANG`, `WNOWAIT` (child stays to wait for); `siginfo_t` with `CLD_EXITED`/`CLD_KILLED`/`CLD_DUMPED`; `ECHILD`, `EINVAL`. `WSTOPPED`/`WCONTINUED` are accepted; the kernel has no stopped children | winetest |
| `arch_prctl` | `ARCH_SET_GS`/`ARCH_GET_GS` next to FS; the user GS base is saved and restored on every switch, kept by `fork`, reset by `execve`; `EPERM` outside the user half | winetest |
| `sigaltstack` | `SA_ONSTACK` handlers run on the alternate stack (not when already on it), `SS_ONSTACK` while there, `SS_AUTODISARM`, `ENOMEM` below 2 KiB, `EPERM` while on it, `uc_stack` in the frame, restored by `rt_sigreturn` | winetest |
| Fatal signals | a signal for one thread waits at that thread (glibc's `raise`/`abort` block every signal around `tgkill`: the signal used to go to the group's first thread, which might sleep for ever – ART did not end after `abort()`); `abort()` in a second thread, with `SIGABRT` blocked or with a returning handler, a fault with `SIGSEGV` blocked or ignored, a fault in a second thread, `SIGTERM` blocked in the main thread only: the whole process ends | winetest |
| `/proc/self/…` | `readlink` of `exe`, `cwd`, `root`, `fd/N` (files as the reader's view sees them, `pipe:[N]`, `socket:[N]`, `anon_inode:[…]`), `/proc/self` (the own pid); `/proc/self/fd` lists the descriptors; opening `fd/N` opens a file anew with the bytes its descriptor holds now, any other descriptor is the same object. The same in a cell's own proc mount (mount and pid namespace, `pivot_root`) and after `chroot` + `mount -t proc` in the initial namespace (ART in the Android area): there proc shows the kernel's /proc on that directory for every process, the initial table itself never changes | winetest proc, cell, chroot |
| Unix sockets through `SCM_RIGHTS` | a connected Unix socket travels (Wine hands its server one end of a socket pair for every new process) unless it would land in its own receiving direction or a Unix socket already travels there; listening sockets never travel (`EOPNOTSUPP`). The last socket sent into a ring would already carry the next one, so no ring of sockets that only hold each other can form – no garbage collector needed. The process lock is held across check and send | winetest, fenstertest K4 |
| Small calls | `creat` (85, the Wine server), `getrusage` (98; filled since 2026-12-03, checked by `mehrkern`), `get_mempolicy` (239, one node, default policy) | Wine on the kernel |

### Files

| Part | Behaviour | Check |
|---|---|---|
| `MAP_SHARED` of files | one memory object per file while it is mapped: two mappings, `read`/`pread` and `write`/`pwrite` of that file and a forked child see each other's bytes; `msync` (and `munmap`, the last unmap) writes the file back; `EACCES` for a writable mapping of a read-only descriptor, `EPERM` for executable on `noexec`. apt's cache is no longer rebuilt on every run | winetest (`/tmp`, `/data` when writable) |
| `statfs` on an ext4 | the file system's own block size, blocks, free and available blocks, inodes and free inodes (it showed the machine's memory: a program checking for room before it writes saw the wrong numbers) | ext4test |
| `ENOSPC` on a half-empty disk | the ext4 writer stores a file as a whole and copies it (new blocks, then the old ones are freed) – a file larger than the free space could never be changed again. Without room for the copy it now writes into the file's own blocks (more only for growth, the rest freed; the inode changes last – a stop while it writes leaves a mix of old and new bytes, the file system stays consistent). A failed allocation no longer counts its blocks free twice in the superblock | ext4test (64 MiB file changed with less free space), e2fsck clean |

### Finding what a program misses

* `spur fehler <word>` in the kernel shell logs the failing calls (not `ENOENT`, `EAGAIN`, `EINTR`, nor mmap's
  `EEXIST` probes) of processes whose name holds the word or ends in `.exe`, at most 4000 lines
  (`[spur-fehler pid name] nr(args) = errno path`); `spur aus` ends it. Unknown calls are logged once each
  (`[syscall] noch nicht umgesetzt: N`).
* `tools/kern-test/foreign-e2e.sh` takes `FOREIGN_PRE="spur fehler wine"` (a shell command before foreigntest).

### 32-bit Windows programs (WoW64): not built

Not built in this stage. A 32-bit program needs a code selector `0x23` for compatibility mode, `modify_ldt`
(154) for its `%fs`, and above all most of the address space below 4 GiB for its stack, heap and DLLs. On the
Ultar kernel `0x23` is the user data selector (layout kcode 0x08, kdata 0x10, user32 0x18, udata 0x20, ucode
0x28), and the kernel maps physical memory 1:1 at its physical addresses: below 4 GiB only the two windows
(about 250 MiB at `0x400000` and 64 MiB at `0x7c000000`) are free for processes. Changing the selector layout
and adding a per-process LDT (saved and loaded on every switch, user segment registers saved too) would give
32-bit code a selector but no room to run. The prerequisite is a kernel direct map in the upper half (no
1:1 map in the low half) – a larger change of every physical access in the kernel. Until then 32-bit Windows
programs run on the Linux kernel; 64-bit ones are the target here. The same limit holds for ART's heap below
4 GiB (`MAP_32BIT`: the two windows) and for machines whose firmware puts tables into `0x7c000000–0x80000000`
(the window stays closed; the boot line says so).

### Limits (as of 2026-11-28; WoW64 re-checked 2026-12-15 against `main` 3fe4984c7)

* 2026-12-15 (G2, QEMU/KVM, `foreign-e2e.sh` with `MEM=1900`, area of Ubuntu 26.04 with Wine): window
  `0x7c000000–0x80000000` free, `wineboot` stops at the same place – `#GP` code `0x402` at `cd 80` (`int $0x80`).
  With `MEM=2048` and `4096` the window is closed and Wine stops earlier with `c0000018` (shared user data).

* WoW64 (above): `int $0x80` with `set_thread_area`, selector `0x23`, room below 4 GiB.
* `wine cmd` on the kernel: find the exception of the 64-bit `cmd.exe` (`WINEDEBUG=+seh` in the cell).
* `libc.so.6: file too short` once after several Wine processes (MEM 1536): a file read short under memory
  pressure? To reproduce with `spur fehler` and more memory.
* Indexed (HTree) directories of an ext4: the writer adds no entry to them (mke2fs `-d` and e2fsck `-D`
  index large directories – the Linux area has many). `mkdir`, new files and symbolic links there now fail
  with `EIO` before anything is allocated (before, `mkdir` silently made the directory in memory and files in it
  failed later with `ENOSPC` – the `COMPONENT` check). Inserting into the HTree is open (OFFEN-PLAN 3.15).
* QEMU with 2 GiB or more keeps the second window closed (firmware tables lie there); tests that need it
  use `MEM=1536`.

## Verification

### Runs on the Ultar kernel (2026-11-28, QEMU/KVM on server .8, `foreign-e2e.sh`)

* Wine: `wine --version` runs; `wineboot -i` creates the 64-bit prefix (`system.reg`,
  `drive_c/windows/system32`, the wineserver runs) and stops at the first 32-bit process: it executes
  `int $0x80` (`set_thread_area` for the 32-bit `%fs`, Wine's `alloc_fs_sel`) – `#GP`, error code `0x402` –
  the delimited WoW64 part above. Before this stage Wine stopped at `c0000018` (no address wishes).
* With the prefix half made, every further step runs on its own (foreigntest prints each): `wine cmd /c echo`
  ends in an unhandled exception (Wine wants `winedbg`), `msiexec` of 7-Zip (`foreign-e2e.sh WIN_MSI=…`) stops
  at „The explorer process failed to start“ (no display server in this test), and one later start of the
  loader failed with `libc.so.6: file too short` – see Limits.
* What was found on the way and is built: `creat`, `getrusage`, `get_mempolicy`, passing Unix sockets.
  Expected and harmless in the trace: `EEXIST` of Wine's `MAP_FIXED_NOREPLACE` probes below 2 GiB,
  `ENOTTY` of FAT/ext2 ioctls, `EOPNOTSUPP` of `fgetxattr`, `ENOSYS` of `rseq`.

* ART: the Android runtime runs on the Ultar kernel with its JIT code area (QEMU, `foreign-e2e.sh`, check
  `android-art`; `docs/STAND.md`). A test with a real app on the Ultar kernel is missing.

## Open

* OFFEN-PLAN 3.1 – Android: a test with a real app on the Ultar kernel.
* see OFFEN-PLAN 3.15.
* see OFFEN-PLAN 3.16.
