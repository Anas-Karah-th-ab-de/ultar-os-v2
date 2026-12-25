# Ultar kernel – AVX state (XSAVE), Unix listener teardown, socket timeouts

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 (timeouts; the rest 2026-12-05, `main` 4eee87dd) · Evidence: QEMU (`kerntest`, `avxtest`, `weckertest` in `ci.sh`; a run of `avxtest` on a device is not recorded)

## Purpose

Three parts of the kernel that programs built for Linux rely on: the processor's AVX state is saved and restored
per thread (XSAVE), so programs may use AVX/AVX2; a listening Unix socket that goes away ends the connections
still queued at it; and `SO_RCVTIMEO`/`SO_SNDTIMEO` limit blocking calls on Unix sockets.

## Structure

Kernel (`kernel/ultar-kern/src`): `arch::xsave_an` (called from `haerten` on every core), `trap.rs` (`TrapFrame`,
`FX_SIZE` = 1024), `signal::sanitize_fx`, `impl Drop for UnixState`, `Pipe::read_timeout_ms`. Bus client:
`ultar-bus` `establish`. Tests: `kernel/ultar-kern/user/avxtest.c` (`AVXTEST: ALLES OK`), `user/weckertest.c`;
the restart at the end of `tools/kern-test/installer-e2e.sh` depends on the socket parts.

## Behaviour and limits

### AVX state

* `arch::xsave_an` (from `haerten`, every core): if CPUID has XSAVE, set CR4.OSXSAVE and XCR0 = x87|SSE|AVX
  (as far as CPUID 0xD reports them). The first core decides; others follow. If the standard-format size for
  those bits exceeds `trap::FX_SIZE`, XSAVE stays off (fxsave as before).
* `trap.rs`: `TrapFrame.fx` is 1024 bytes + 16 bytes padding, the frame is `align(64)` and 1216 bytes
  (19 × 64). Kernel stacks end on 64 bytes (`proc::kstack_top`), so the frame of a trap from ring 3 (fixed
  layout below the stack top) starts 64-aligned. Frames from ring 3 are saved with `xsave64`/`xrstor64`
  (mask all ones, XCR0 limits it), frames from the kernel itself with `fxsave64` (the kernel uses no vector
  instructions; any 16-byte alignment is enough). The CS of the frame decides which, on entry and exit.
* New threads (`fresh_frame`) start with a zero XSAVE header: `xrstor` puts every component in its init state.
* Signals: the frame on the user stack holds `FX_SIZE` bytes; `rt_sigreturn` takes them back and
  `signal::sanitize_fx` clears what would make `xrstor` fault (MXCSR reserved bits, XSTATE_BV bits outside
  XCR0, XCOMP_BV and the header's reserved bytes).
* Effect for programs: CPUID reports OSXSAVE, `xgetbv(0)` = 7; glibc's ifuncs pick the AVX2 string functions,
  `is_x86_feature_detected!("avx2")` is true.

### Listener teardown

`impl Drop for UnixState`: connections still queued at a listening socket that goes away (last descriptor
closed, the process ended, `shutdown`) close their ends, so the connecting side reads end of file and its
writes get `EPIPE`. Before, the queue's pipe ends were dropped without releasing their reader/writer counts and
a client that had connected just before the server ended waited forever. Linux reports `ECONNRESET` there;
both end the wait.

### SO_RCVTIMEO and SO_SNDTIMEO

`setsockopt(SOL_SOCKET, …, timeval)` stores the limit (rounded up to milliseconds; 0 = none) with the direction of
the connection it holds for (`Pipe::read_timeout_ms`, `Pipe::write_timeout_ms`; dup'ed descriptors share it);
`getsockopt` reports it. Set before `connect` it holds for the connection made (`proc::UnixSocket::timeouts`), on a
listener `SO_RCVTIMEO` limits `accept`; both also work on netlink sockets (route, generic, device events). A
blocking `read`, `recvfrom`, `recvmsg` or `accept` that would wait waits at most that long (the deadline is kept
across the repeated call like poll's, `p.poll_dl`) and then fails with `EAGAIN`. A blocking `write`, `writev`,
`send` or `sendmsg` into a full socket waits for room at most that long over the whole call; then it returns what it
delivered, or `EAGAIN` when that is nothing. A call that delivers ends the kept deadline. `send` with `MSG_DONTWAIT`
does not wait on a blocking socket. The bus relies on both: its client (`ultar-bus`, `establish`) sets a read
limit while it greets the broker – without it a greeting to a broker that was going away blocked the reader thread
forever, which kept `ultar-init` from restarting the machine after the installer's Restart –, and its broker a write
limit, so that a client that does not read cannot hold it. Until 23.12.2026 `SO_SNDTIMEO` was accepted without
effect: such a client held the broker's thread for as long as it wanted.

### Limits

1. **Hardware:** checked under QEMU (TCG, `-cpu max`, 2 cores) only. A run of `avxtest` on the Beelink is not recorded
   (the test needs no opt-in). XCR0 is limited to x87|SSE|AVX: **AVX-512** (opmask/ZMM, XCR0 bits 5–7) is not
   switched on – its XSAVE area (2.7 KiB) does not fit `trap::FX_SIZE` (1024) and the target processors (Arc
   140T host: Arrow Lake H; ThinkPad P1 Gen 3) have no AVX-512. AMX is not switched on either.
2. Since 2026-12-24 there is a second build for AVX2 of what computes on the processor, chosen at run time by
   processor and kernel (`is_x86_feature_detected!`: CPUID and XCR0): `ultar-llm`
   (`scripts/build-ultar-llm-avx2.sh`, `/usr/lib/ultar/llm-avx2`, `src/cpubuild.rs`) and `whisper-server`
   (`tools/ultar-paketbau/pakete/whisper`, `bin/avx2/`). The builds for every PC stay (llama.cpp in the image: SSE2,
   whisper: SSE4.2). Not run on the Ultar kernel yet. Graviola TLS (store, updater) can be tried
   on the Ultar kernel again (it refused because AVX was not usable).
3. TCP and UDP timeouts: `kernel-tcp.md`.
4. The signal frame carries the whole XSAVE area, but without Linux' `FP_XSTATE_MAGIC` markers: programs
   that parse `uc_mcontext.fpregs` beyond the 512-byte FXSAVE part see no extended-state header. glibc does not.

## Verification

Socket timeouts, QEMU/KVM 2026-12-23: `kerntest`, line "Unix-Fristen" (partial write, `EAGAIN` from `write` and `sendmsg`,
a slow reader, set before `connect`, `accept`, netlink) OK; the same program passes on Linux.

### Runs of 2026-11-26 (build machine: 2 cores, QEMU TCG)

Green: the `ci.sh` device boot (kerntest, busck, zelltest, rechtetest, geraetetest, weckertest, spawntest,
fenstertest, bttest uinput, avxtest), ausschalten, grenztest (512 MiB), ext4-durable, init-e2e, dienste-e2e,
installer-disk, pcm-e2e, AB-TEST (44 checks), vmware-like's three boots, installer-e2e. Not green, **also with the
kernel before this change** (same failure, checked with the old kernel on the same machine): `desktop-e2e` ("no
desktop bar after the first unlock") and `make-vmware` (services refused with `ready_timeout` – 35 services on
4 virtual cores over 2 host cores under TCG). Cost under TCG: a system call takes about 2.5 µs instead of 1.6 µs
(the emulated `xsave` of the AVX part); on hardware `xsave`/`xrstor` of x87+SSE+AVX cost some 100–200 cycles
more per entry than `fxsave`/`fxrstor` – not measured yet.

`avxtest` and `weckertest` are steps of `tools/kern-test/ci.sh`. Not measured on hardware.

## Open

- see OFFEN-PLAN 3.17.
