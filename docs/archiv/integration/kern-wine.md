# What Wine, ART and other Linux programs need from the Ultar kernel (stage K2)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (scripts keep the name they were called by, `wineboot -i` ends with 0; branch `offen/w4-fremd`, QEMU/KVM) / 2026-12-24 (shared mappings by file, branch `offen/w4-kernb`; Wine on the kernel, runs in QEMU) / 2026-12-21 (HTree entries: branch `offen/fn3-kern`, Linux) / 2026-12-05 · checked against `main` 93c369e (HTree paragraph) / 4eee87dd · Evidence: QEMU (`wine-kern.sh` in `ci.sh`; Wine through `foreign-e2e.sh` on 2026-11-28; ART check `android-art`)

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
| Second low window | `0x7c000000–0x80000000` belongs to processes (Wine's preloader at `0x7d400000`, Windows' shared user data at `0x7ffe0000`) when the firmware map holds only free memory there, the framebuffer, the firmware stack and no device memory (PCI BARs, ECAM) lie there; then the kernel never allocates from it. The boot lines say whether it is open (`[speicher] Fenster …`). With KPTI it is always open: a program's pages there hang in its own view ("Room below 4 GiB"). A lazy page in a low window replaces the kernel's 2 MiB page of that window (the user access meets a present page without the user bit: handled like an absent one, its TLB entry flushed) | winetest, boot line |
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
| Scripts (`#!`, `script.rs`, since 2026-12-24) | the first line as Linux reads it: the interpreter, the rest of the line as **one** argument, then the script's name **as it was called** and the caller's arguments; a line without a whole name is `ENOEXEC`, more than five interpreters that are scripts themselves `ELOOP`. Before, the script got its resolved path as `$0` | host tests of `script.rs` (`tools/fuzz/kern`), spawntest |
| Small calls | `creat` (85, the Wine server), `getrusage` (98; filled since 2026-12-03, checked by `mehrkern`), `get_mempolicy` (239, one node, default policy) | Wine on the kernel |

### Files

| Part | Behaviour | Check |
|---|---|---|
| `MAP_SHARED` of files | one memory object per file while it is mapped: two mappings, `read`/`pread` and `write`/`pwrite` of that file and a forked child see each other's bytes; `msync` (and `munmap`, the last unmap) writes the file back – to the name it has by then, nowhere when it was removed or replaced; `fsync` stores what a mapping changed and `msync` reports `EIO` (since 2026-12-24, `kernel-ext4.md` "Ein Deskriptor steht für die Datei"); `EACCES` for a writable mapping of a read-only descriptor, `EPERM` for executable on `noexec`. apt's cache is no longer rebuilt on every run | winetest (`/tmp`, `/data` when writable). Stored from that object alone, by one processor at a time, before the parent of an ended writer hears of its end (`filemap.rs` `turn`, `proc/grave.rs`; 2026-12-25). Before, the last close stored the descriptor's older bytes beside it, and now and then those stayed: `ftruncate`, `mmap`, write, exit left zeros or the file of the run before (`abbildtest`) |
| `statfs` on an ext4 | the file system's own block size, blocks, free and available blocks, inodes and free inodes (it showed the machine's memory: a program checking for room before it writes saw the wrong numbers) | ext4test |
| `ENOSPC` on a half-empty disk | the ext4 writer stores a file as a whole and copies it (new blocks, then the old ones are freed) – a file larger than the free space could never be changed again. Without room for the copy it now writes into the file's own blocks (more only for growth, the rest freed; the inode changes last – a stop while it writes leaves a mix of old and new bytes, the file system stays consistent). A failed allocation no longer counts its blocks free twice in the superblock | ext4test (64 MiB file changed with less free space), e2fsck clean |

### Finding what a program misses

* `spur fehler <word>` in the kernel shell logs the failing calls (not `ENOENT`, `EAGAIN`, `EINTR`, nor the
  expected ones by the thousand: mmap's `EEXIST` probes, `readlink`'s `EINVAL`, `ioctl`'s `ENOTTY`, the xattr
  calls' `EOPNOTSUPP`) of processes whose name holds the word or ends in `.exe`, at most 4000 lines
  (`[spur-fehler pid name] nr(args) = errno path`); `spur aus` ends it. Unknown calls are logged once each
  (`[syscall] noch nicht umgesetzt: N`). While it runs, core 0 writes every 10 s `[spur-mmap]` (mmap's
  `EEXIST` answers so far and the last address asked – a program searching for a gap) and one
  `[spur-zustand pid name]` line per traced thread: state (what it waits for), thread group, the code selector,
  instruction pointer and `rax` of its last saved frame, the command line (`wine C:\windows\…\x.exe`).
* `tools/kern-test/foreign-e2e.sh` takes `FOREIGN_PRE="spur fehler wine"` (a shell command before foreigntest).

### 32-bit Windows programs (WoW64): stage 1 built (branch `offen/3.16-wow64`, 2026-12-15)

Wine 10 runs 32-bit Windows code inside its 64-bit process (new WoW64) and needs from the kernel what Linux gives
(`dlls/ntdll/unix/signal_x86_64.c`): the code selector `0x23` (hard-coded), `set_thread_area` through `int $0x80`
for the `%fs` of the 32-bit TEB (`alloc_fs_sel`), `%ds/%es/%fs` that stay the thread's, and a signal context whose
`csgsfs` names the code selector (Wine resumes 32-bit code through `rt_sigreturn`). Even a 64-bit program needs
this when its installer is 32 bit (all Inno Setup and most NSIS installers), and `wineboot -i` starts 32-bit
helpers while it makes a prefix.

Built (`arch.rs`, `trap.rs`, `trap/tore.rs`, `proc.rs`, `syscall.rs` `int80`, `signal.rs`):

* one GDT per core, laid out as Linux's: 0x08 kernel code, 0x10 kernel data, **0x23 user code 32 bit**, 0x2b
  user data, 0x33 user code 64 bit (STAR base 0x20), 0x40 the core's TSS, 0x63/0x6b/0x73 the running thread's
  three TLS entries;
* `int 0x80` (gate DPL 3, vector 0x80 – a delivered interrupt there sets the ISR bit and stays stray):
  `set_thread_area` (243, entry -1 picks a free one; 16-bit, conforming code and the 64-bit flag are refused as
  Linux refuses them, every entry is DPL 3) and `get_thread_area` (244), any other number `ENOSYS`;
* per thread: TLS entries and `%ds/%es/%fs` saved when it stops and loaded when it runs (a selector it may not
  have becomes 0, so no load can fault in the kernel); inherited by `clone`/`fork`, cleared by `execve`;
* signals: `csgsfs` carries the code selector, `%fs` and `%ss`; the handler always runs in 64-bit mode;
  `rt_sigreturn` returns to `0x23` when the context says so (instruction pointer above 4 GiB: `SIGSEGV`);
* `syscall` in compatibility mode (AMD) becomes the program's `#UD`, `sysenter` faults (`SYSENTER_CS` 0).

Check: `winetest` (in `wine-kern.sh`) runs 32-bit code in a child: `int 0x80` entry 12..14, refusals, 32-bit code
reads its TLS through `%fs`, `ud2` in 32-bit code gives a signal with cs `0x23` and `rt_sigreturn` goes back into
it, 200 million `%fs` reads while a thread on the same core loads null `%ds/%es`. Linux 6.18 (reference):
all 13 checks ok.

Address search (2026-12-15): `MAP_FIXED_NOREPLACE` into the kernel's range above 4 GiB answers `ENOMEM` (as Linux
beyond the end of the address space), below 4 GiB still `EEXIST`. Wine steps through a gap 64 KiB at a time while
it gets `EEXIST` and gives the gap up on any other error (`try_map_free_area`); a 64-bit image with base
0x140000000 that does not fit there made it search from 4 GiB upwards – through the identity map up to 16 TiB,
hundreds of millions of steps (`services.exe` hung in `wineboot`, also with Wine's 32-bit part removed).

Server requests (2026-12-15): Wine sends each request to its server with one `writev` on a blocking pipe and ends
the thread on a short write ("wine client error: partial write 65536"). The kernel delivered what fitted into the
pipe and returned; now a blocking `writev` waits for room and goes on with the rest (`Res::PartialSame`, as
`write` did). Before, a service process died that way while `services.exe` waited for it – `msiexec` and every
later step hung. Since then on the kernel (QEMU/KVM, G2): `cmd`, `msiexec` 7-Zip x64, `7z.exe`, the 32-bit NSIS
installer of Notepad++ x64 (`foreign-e2e.sh WIN_EXE=`). `wineboot -i` ended with code 1 until 2026-12-24 (next section but one).

### Room below 4 GiB (OFFEN-PLAN 3.16, 2026-12-24)

**What there is.** The kernel maps physical memory 1:1 at its physical addresses, so below 4 GiB only the windows are free
for processes: `0x400000–0x10000000` always, `0x10000000–0x50000000` on machines with 4 GiB of usable memory or more,
`0x7c000000–0x80000000` where the firmware left it free. The first two lie side by side and are one piece since
2026-12-24: **1276 MiB in one piece** with 4 GiB or more, 252 MiB with less (`fremdtest` measures it in both sizes,
`fremd-kern.sh`; before, 1024 MiB). Installers and ordinary 32-bit programs fit; one that wants most of the 2 GiB a
32-bit Windows gives does not. `/proc/ultar_low_mb` is what a program should plan with: this piece, but with less than
4 GiB of memory never more than 252, also where KPTI (below) leaves a program all of it – Android asks for 4 GiB.

**The search** for a place (`MAP_32BIT`) goes once over what is mapped (`AddrSpace::gap_at`) instead of trying every
64 KiB against every mapping: 3000 mappings in a few hundred ms instead of many seconds (`fremdtest`). Wine's own
search still tries 64 KiB at a time from outside; each try is one short call.

**How the rest is won.** Two ways were looked at. The first is not safe as one step of a release wave: it changes what every
access of the kernel to memory rests on. The second is built.

1. *The direct map in the upper half* (as Linux). Every place where a physical address is used as a pointer has to go
   through `phys_to_virt` and back: 430 casts in 95 files, and in the drivers the pointer to a buffer **is** the address the
   device gets. Order: (a) two functions `virt(pa)`/`phys(ptr)`, identity at first, and a check in `ultar-check` that forbids
   other casts, file by file; (b) DMA buffers as a type that carries both addresses; (c) the map additionally at the
   new place, `virt` points there; (d) the kernel image, its stacks and the entry code to the upper half (linker,
   KASLR range, `wx.rs`); (e) the 1:1 map stays only for the start of the other cores and firmware calls. Until (d) nothing
   is won for programs; after it all of the lower half is free and the windows cost no memory.
2. *Only the program's view* – **built with KPTI, 2026-12-24.** With KPTI a process has two tables; the program's one holds
   nothing of the kernel but the entry pages, and the kernel never touches memory at a program's own address (there is no
   `stac` in it, every access goes through `translate`/`writable_page`). So below the upper user area the pages of a
   program hang in **its** view alone (`paging/sicht.rs`, `AddrSpace::top`) while the kernel's view keeps the 1:1 map. The shadow
   tables that mixed both are gone. All windows are open, from 64 KiB on, whatever the firmware keeps there and however little
   memory there is (only with less than 1.25 GiB the kernel's image itself lies in the big one, and it stays closed) – Wine gets `0x7c000000–0x80000000` where it could not start before, Android its heap
   of 256 MiB –, and they cost no memory: with 4 GiB or more 1 GiB returns to the machine (`mem.rs`).
   Where a processor has no Meltdown, KPTI is off as before; `an` in the file `\ultar\kpti` on the start partition switches it on, at
   the price measured for `fork` in `kernel-memory-groups.md`, Design 12.
   *What stays closed:* `0x50000000–0x7c000000` and everything from 2 GiB on. The entry pages lie inside the kernel's image, and a
   program that got everything else would find them by trying: the whole range the image can lie in stays closed, or KASLR
   is lost. One piece of nearly 2 GiB would be possible with the image always between 2 and 4 GiB in this mode; its place
   then has 19.0 bits instead of 19.4 – the owner's decision, not made here.

Way 1 is what frees the rest on every processor; it waits for the DMA type in the drivers.

### Limits (as of 2026-11-28; WoW64 re-checked 2026-12-15 against `main` 3fe4984c7)

* 2026-12-15 (G2, QEMU/KVM, `foreign-e2e.sh` with `MEM=1900`, area of Ubuntu 26.04 with Wine): window
  `0x7c000000–0x80000000` free, `wineboot` stops at the same place – `#GP` code `0x402` at `cd 80` (`int $0x80`).
  With `MEM=2048` and `4096` the window is closed and Wine stops earlier with `c0000018` (shared user data).

* WoW64 (above): `int $0x80` with `set_thread_area`, selector `0x23`, room below 4 GiB.
* `wine cmd` on the kernel: find the exception of the 64-bit `cmd.exe` (`WINEDEBUG=+seh` in the cell).
* `libc.so.6: file too short` once after several Wine processes (MEM 1536): a file read short under memory
  pressure? To reproduce with `spur fehler` and more memory.
* Indexed (HTree) directories of an ext4 (mke2fs `-d` and e2fsck `-D` index large directories – the Linux area
  has many): since 2026-12-21 the writer adds entries to them through the index (leaf split, new index level),
  or takes the index away where it cannot (`docs/integration/kernel-ext4.md`, OFFEN-PLAN 3.15, done; evidence
  Linux, QEMU with Wine not run). Before, `mkdir`, new files, links and symbolic links there failed with `EIO`.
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
  Expected and harmless in the trace: `EEXIST` of Wine's `MAP_FIXED_NOREPLACE` probes below 4 GiB (above,
  the kernel's range answers `ENOMEM` since 2026-12-15 – see the WoW64 section),
  `ENOTTY` of FAT/ext2 ioctls, `EOPNOTSUPP` of `fgetxattr`, `ENOSYS` of `rseq`.

* ART: the Android runtime runs on the Ultar kernel with its JIT code area (QEMU, `foreign-e2e.sh`, check
  `android-art`; `docs/STAND.md`). A test with a real app on the Ultar kernel is missing.

### `WINE-KERN` without KVM (2026-12-18)

* Under QEMU 8.2 with TCG the wow64 check died with `SIGSEGV`: QEMU reads the stack of the far return
  (`lretq` into the 32-bit code selector `0x23`) as a kernel access, so with SMAP the guest gets a page fault with
  error code `0x1` (present, read, supervisor) on the user page it has just written. The same `winetest` passes
  natively on Linux 6.18, and under TCG with SMAP off (`CPU=max,+smep,-smap`): `WINE-KERN: ALLES OK` (local TCG,
  18.12.2026). `wine-kern.sh` therefore turns SMAP off for its guest when it has no usable `/dev/kvm`;
  `schutztest` and the kernel gate keep checking SMAP.
* In the CI the runner lost its `/dev/kvm` ACL during the job (main `da17f2ad`: `WINE-KERN` ran with TCG,
  `FOREIGN-APP-KERN` failed with „Could not access KVM kernel module: Permission denied“). The KVM wrapper
  (`tools/kern-test/kvm-shim`) sets the ACL again before each VM (`sudo -n setfacl`) and says so; `ci.sh` ends with
  a line when that happened; the QEMU scripts of foreign-app/foreign-gtk/office ask for KVM only when they may open
  it. The lasting fix is on the runner: `sudo usermod -aG kvm ak`, then restart the runner service.
  Unproven: why the ACL disappears (assumption: udev applies the node's rule again on KVM's change events).

### `wineboot -i` ends with 0 (OFFEN-PLAN 3.16, 2026-12-24, QEMU/KVM on server1, branch `offen/w4-fremd`)

* **The cause was no Windows matter.** Ubuntu's `wineboot`, `winecfg`, `regedit` … are links to one shell script, `apploader`, which
  learns from `$0` which program it is to start. The kernel handed a script its resolved path as `$0`: `wineboot -i` asked Wine for
  `apploader.exe`, which does not exist, and ended with 1. The prefix was whole all the same, because Wine makes it by itself at the
  start of any program – that is why the code looked like a harmless oddity. The kernel now gives a script the name it was called by
  (`script.rs`), as Linux does; every script that goes by its name was wrong before.
* **Runs** (`foreign-e2e.sh`, area with Wine, `DEB= MEM=2700`): four of four `FOREIGN: ALLES OK` with `windows-programs ok`, each about
  nine minutes on a machine with other work on it. Counter-check: the kernel without the change says `wineboot -i` `FEHLT` with code 1.
  An earlier row of four had one run that hung: `Winedevice1` had not started within Wine's own time, `could not load kernel32.dll`
  (`c0000135`); it did not come again, and `spur zustand` (below) is there to catch it.
* `spur zustand <word>` in the kernel shell writes every ten seconds what each thread of these programs waits for, without the lines
  about failing calls of `spur fehler`.
* The gate runs in the CI (`ci.sh`: `FOREIGN (Windows)`, only with KVM; the component's area comes from `vorbau.sh fremdwindows`;
  `WINE_E2E=0` leaves it out). Its counter-check in `gegenproben.toml` is the kernel's change above, taken back.

### Wine on the kernel, 2026-12-24 (QEMU on server1, branch `offen/w3-fremd`)

`foreign-e2e.sh`, `MEM=2700`, area of that day (Ubuntu's Wine 10.0~repack-12ubuntu1) with the prefix template:

* **With KVM, kernel of 82bb533e7:** `wine cmd /c echo`, 7-Zip's MSI, `7z.exe i` and the 32-bit NSIS installer of Notepad++ (its
  64-bit program is in place afterwards) are ok. `wineboot -i` ended with code 1 there (closed the same day, above). Since then
  Wine's part counts for the script's verdict.
* **The fault behind it.** A tmpfs did not list its symbolic links (`readdir`), and `rmdir` there took a directory with entries. Wine
  looks a name up exactly first and then, whatever its case, through the listing: `USER32.dll` was not found where `user32.dll` is a
  link, as in a prefix from the template. On the kernel before (same area, same test) `7z.exe` and the installer failed with
  `c0000135`. `isolation/tmpfs.rs` `links_in`, `syscall.rs` `sys_unlink`; checks in `zelltest` ("Verknüpfungen im Verzeichnis gelistet").
  Not found by this run: how a prefix on `/data` (ext4) behaves, where an app's prefix lies; the ext4 listing is other code.
* **Without KVM (TCG)** every Windows program dies at its first `iretq` with an access violation at `rsp`: QEMU reads that stack as a
  kernel access and SMAP refuses it, the effect described below for `lretq`. This is the emulator, not the kernel. The script now uses
  KVM where it can, else a guest without SMAP (that second way has not been run), and says which.
* `getdents64` still gives a symbolic link the type of a regular file (`DT_REG` instead of `DT_LNK`).
* With `MEM=4096` the window `0x7c000000` is closed in QEMU and Wine ends at once (`c0000018`), as before.

## Open

* OFFEN-PLAN 3.1 – Android: a test with a real app on the Ultar kernel.
* see OFFEN-PLAN 3.16.
