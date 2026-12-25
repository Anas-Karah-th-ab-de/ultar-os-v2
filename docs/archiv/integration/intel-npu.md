# Intel NPU driver – "AI Boost" (Ultar kernel)

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-13 · checked against `main` 023af35f (branch `offen/4.5c-npu-modelle`: N4b on Linux) · Evidence: device through VFIO only for the Ultar kernel (NPU of server .8, 2026-12-03: NPUTEST, ACCELTEST); directly on the Beelink only detection (2026-12-05); inference with real models on Linux (server1 .17, Intel driver 1.39.1, 2026-12-13: OCR, face, Whisper in Rust)

## Purpose

Area: drivers (kernel part). Target: **T2** Beelink GTi15 Ultra, NPU 3720 `8086:7d1d` (Meteor Lake / Arrow Lake-H;
`8086:ad1d` Arrow Lake-S is the same generation). Goal: inference on the NPU for local models, through the Ultar
kernel, without Linux.

## Structure

### Layout

| Part | Where | What |
|---|---|---|
| Pure logic | `drivers/kernel/intel-npu/` (crate `ultar-intel-npu`, `no_std` + `alloc`, no `unsafe`) | `hw` (two register blocks, bounded polls), `regs`, `ident` (ids, generation, address ranges), `optin`, `pll` (fuses, work point), `power` (D0i3, up, IP reset, down, hardware version), `fw`, `state` (read-only facts); for N1–N3: `mmu`, `ctx`, `mem`, `space`, `layout`, `bootparams`, `ipc`, `job`, `irq`, `device`, `uapi`. Tested against `sim.rs`. |
| Kernel module | `kernel/ultar-kern/src/drivers/intel_npu/` (`mod.rs`, `hw.rs`, `guard.rs`, `run.rs`, `irq.rs`, `test.rs`), `svcdev/accel.rs` | PCI driver `intel-npu`, MMIO over BAR0 (IP) and BAR4 (buttress) with bounds checks, opt-in, `intel-npu=` report line, NPUTEST; bring-up, job queue, interrupt, the node `/dev/accel/accel0`. |
| Test on the machine | `tools/kern-test/npu-passthrough.sh` | NPU → vfio-pci → Ultar kernel under KVM, verdict, always given back. |
| Level Zero test | `tools/kern-test/npu-laufzeit/zetest.c`, `zetest-medium.sh` | ZETEST: Intel's user-space driver and the Level Zero loader on the test medium (`EXTRA=<dir> BINS=<dir> npu-passthrough.sh`). |

### Sequences (as implemented, NPU 3720)

* **Work point** (clock): wait until the request channel is free → min/max ratio, target ratio + preference `0x80`,
  configuration (`0x0202`: two tiles, divider 4/3; `0` for off) → send → wait for the channel, the PLL lock and the
  ready bit (1.5 s each). Ratio × 50 MHz × 2/3 = frequency.
* **Power-up:** work point 0 (clears a stale request; failure only noted) → leave D0i3 (failure only noted) → work
  point on → IP block answers (always-on reset bit reads 0, 100 µs) → host subsystem resets cleared, interconnect
  quiescent (request/accept/deny all 0) → idle generator off → power island of the processor: trickle, ≥ 500 ns,
  main switch, status within 5 ms → clocks on, isolation off, resets released, "active" set → host interconnect and
  top interconnect requested and accepted, not denied.
* **Power-down:** IP reset through the buttress, then work point 0; both steps run, the first error is reported.
* **Polls** never accept a register that reads all ones (an unpowered block reads so); at the time limit that
  counts as "device gone".

### Sources

Linux `drivers/accel/ivpu` (GPL – description only): `ivpu_hw.c`, `ivpu_hw_btrs.c`, `ivpu_hw_btrs_reg.h`,
`ivpu_hw_ip.c`, `ivpu_hw_ip_reg.h`, `ivpu_fw.c`, `vpu_boot_api.h` (read at commit `8d7fe98`). For N1–N3:
`ivpu_mmu.c`, `ivpu_mmu_context.c`, `ivpu_ipc.c`, `ivpu_jsm_msg.c`, `ivpu_job.c`, `include/uapi/drm/ivpu_accel.h`.

## Behaviour and limits

### Stages and findings

| Stage | What | State |
|---|---|---|
| N0 | Identification, buttress read-out (clock fuses, state), work point request, power-up to a running IP block, hardware version, power-down, firmware container checks | **done, run on the Beelink** (NPU through VFIO, 24.11.2026): fuses 333–1600 MHz, nominal 700 MHz; power-up in 241–333 µs, hardware version `0x3630`, clock locked and ready, power-down; `NPUTEST: ALLES OK`, read-only boot `READ-ONLY OK`, `intel_vpu` rebound with its firmware |
| N1 | The NPU's MMU (stream table, context descriptors, 4-level page tables), firmware image and boot parameters in NPU memory, start of the NPU's processor, IPC channel, boot message, heartbeat | **done, run on hardware** (03.12.2026, NPU of server .8 through VFIO): firmware `20260630*MTL_CLIENT_SILICON-NVR+NN-deployment` boots in 0.66 s, boot message, heartbeat; twice in a row |
| N2 | Job interface (OS scheduling): job queue, doorbell, JOB_DONE; command buffers (fill, copy, fence, inference) | **done, run on hardware** (03.12.2026): job 1 (fill 1 KiB, copy 1 KiB, fence) finished in 97 ms, memory checked; `NPUTEST: ALLES OK` |
| N3 | User interface: the Linux `ivpu` uAPI on `/dev/accel/accel0` (version, parameters, buffer create/info/close, mmap, submit, wait), one job context per open file, power-down when idle with contexts kept | **done, run on hardware** (03.12.2026, NPU of server .8 through VFIO): the program `acceltest` runs jobs through its own mappings - `ACCELTEST: ALLES OK` (see point 8) |
| N4 | Intel's user-space NPU driver (Level Zero, MIT) and OpenVINO unchanged; NPU backend in `ultar-llm` for small models | **Level Zero only:** ZETEST ran six steps ok through VFIO (03.12.2026), without a closing verdict line. OpenVINO inference with a model: **not run**. NPU backend in `ultar-llm`: **not built** – the NPU is not connected to the model service |

1. **Hardware run** (`tools/kern-test/npu-passthrough.sh <ultar-kern.efi>` on the Beelink: NPU → vfio-pci → Ultar
   kernel under KVM, always given back to `intel_vpu`; logs `/root/ultar-test/npu-run1.log`, `gt-run1.log`): two
   runs with opt-in, one without (`OPTIN=0` → `READ-ONLY OK`). The first run showed that the IP block reports
   `0x36`/`0x30` in the generation/SoC fields of its hardware version (the two-tile SKU `0x3630`), not the IP
   generation 37 – the self test compares with that now. Under VFIO only (no bare-metal start).
2. **No inference.** The NPU's processor runs its firmware and executes command buffers (N1, N2), also from
   programs (N3); a network has not run on it: that needs Intel's user-space driver and OpenVINO (N4).
   What the first hardware run of N1/N2 taught (03.12.2026):
   * The context descriptor table must be the full 16 KiB (256 descriptors). With one page the MMU reported
     `C_BAD_CD` (event 0x0a) for stream 3 whatever the descriptor held, and the processor never started.
   * Substream ids are valid for the translation units at bits 0, 1, 4 and 5 of `TBU_MMUSSIDV` (0x33); with
     bits 0–3 the MMU reports `F_STREAM_DISABLED` (0x06) for stream 3.
   * The job queue lies in the **global** context (the firmware reads it there, `F_TRANSLATION` otherwise);
     the context named in `REGISTER_DB` is the one the jobs run in.
   * Under VFIO only so far (server .8); not started directly on a machine.
3. **No public specification.** Register offsets and the order of steps come from reading the Linux `ivpu` driver
   (GPL) as a description; the code is written for the Ultar kernel and copies none of it.
4. **Firmware.** `vpu_37xx_v1.bin` (linux-firmware `intel/vpu/`, redistributable). The kernel looks for it at
   `/boot/efi/firmware/vpu_37xx_v1.bin`, then `/firmware/vpu_37xx_v1.bin` (`intel_npu/run.rs`). There is no signed
   firmware package `intel-npu-fw` in the tree.
5. **No driver package.** The driver is built into the kernel; `drivers/manifests/` has no manifest for the NPU.
6. **Interrupts.** The NPU's MSI is wired (03.12.2026, `drivers/intel_npu/irq.rs`, logic `irq.rs` of the crate):
   sources are the IPC queue and the MMU's three lines; the buttress' own sources (ATS/UFI errors) stay masked.
   The handler acknowledges and masks what fired and wakes the waiters; the next look at the queues lets the
   sources through again (an unread queue cannot storm). On hardware: one interrupt per job (58 for 57 jobs).
   Two things were needed for the gain: the interrupt, and that the scheduler's wake pass runs at once after a
   device wake-up - it was paced to one pass per millisecond, which alone held every waiter (also the GPU's)
   for up to 1 ms. Without MSI the waiters are woken by the fast timer (250 us) as before. Requests inside the
   kernel (boot, doorbell registration, heartbeat) still poll.
7. **Opt-in** (the file `\ultar\intel-npu` takes `auto|on|off`; what `auto` allows was not re-read for this
   document – unchecked). Without `ultar.intel_npu=on` (boot option) or `\ultar\intel-npu` (`on`) the probe only reads the
   buttress and reports `not driven, read only (…)`. With it the probe enables the device and reads; the power
   cycle runs only in the self test.

8. **The user interface (N3), first hardware run 03.12.2026** (`BINS=<dir with acceltest> npu-passthrough.sh`):
   * `/dev/accel/accel0` (character device 261:0, `/sys/dev/char/261:0`), opened with the right `compute` or
     raw device access. Requests as in `ivpu_accel.h`: `GET_PARAM`/`SET_PARAM`, `BO_CREATE`, `BO_INFO`, `SUBMIT`,
     `BO_WAIT`, and DRM's `VERSION` (`intel_vpu` 1.0), `GET_CAP`, `GEM_CLOSE`. Logic and host tests:
     `drivers/kernel/intel-npu/src/uapi.rs`, `uapi/file.rs` (9 tests against a fake NPU); file: `svcdev/accel.rs`.
   * Every open file gets a job context of its own (substream ids 2-63: page table, address ranges user
     `0xa000_0000`, SHAVE, DMA `0x2_0000_0000`, job queue with doorbell `ssid - 1`). Two opens ran side by side.
   * Buffers of programs are mapped with the entry bit "LLC coherent" (bit 2): the NPU then sees what the program
     wrote without any cache flush - measured, the job results were read back through the program's own mapping.
     Write-combining buffers get the bit too: without it the first run under KVM failed (copy mismatch, the NPU
     read stale data). Assumed cause, not verified: the hypervisor maps "write-combining" guest memory cached.
     Whether the bit costs speed on bare metal is to be measured.
   * Measured: first job after a boot 70-73 ms; then, submit to woken waiter (fill 1 KiB, copy 1 KiB, fence):
     **116 us mean, 158 us worst over 50 jobs** with the NPU's interrupt (point 6). Before the interrupt was
     wired the same loop took 1.0 ms per job.
   * A job that writes to an unmapped address: the MMU reports `F_TRANSLATION` (0x10) for the context, **the
     firmware still reports the job as done with status 0**. The driver therefore looks at the MMU's events before
     it believes a completion; on a fault it stops the firmware, every unfinished job ends as `ABORTED` (256), and
     the next job boots the firmware again with all contexts and buffers kept (0.43-0.46 s). This is coarser than
     Linux (which aborts one context); a faulting program costs the other NPU users one restart.
   * Power: 30 s without a request powers the NPU down. With open files the prepared memory (tables, buffers)
     stays and the next job boots the firmware (the same path as after a fault, proven by it); without open files
     everything is given back.
   * Not there: command queues managed by the program (`CMDQ_*`), buffers from user pointers, PRIME (dma-buf),
     the metric streamer, preemption buffers; priorities are accepted and not used (one queue per context).
     Whether Intel's current user-space driver needs one of them shows in N4.

9. **N4, what is prepared and what ran** (three downloads with the owner's yes, 03.12.2026):
   * Downloaded to the test server (`/root/npu-n4`, size in bytes, SHA-256):
     `npu-driver.tar.gz` (linux-npu-driver v1.38.0; 55645588; `1efcd4b6…fdc1d2`), in it
     `intel-level-zero-npu` (489390; `e53f2563…b98955`), `intel-driver-compiler-npu` (46546394;
     `472cdce7…f41a88`), `intel-fw-npu` (1238024; `b40adb70…deefa5`); `libze1.deb` (Level Zero loader 1.32.0;
     631040; `d4001dc4…dfce1`); `openvino.tgz` (OpenVINO 2026.3.1; 110961409; `cb84d1cc…eb21b`).
   * **Level Zero runs on the kernel (ZETEST, NPU of the test server through VFIO, 03.12.):** `zeInit`, the
     loader finds Intel's driver, the driver finds the NPU, device properties (`8086:7d1d`, 62 contexts,
     "Intel(R) AI Boost"), a context, 1 MiB of host memory as a buffer of the NPU - six steps ok. The log ends
     while the driver closes its buffer; a closing "all ok" line is not in it. Not run yet: a network
     (compiler library, OpenVINO) - N4b.
   * Intel's user-space driver asks at start for device id, revision, number of contexts, clock rate, platform
     type, the firmware's interface versions, tile configuration and preemption buffer size; all are answered.
     Capabilities it treats as optional (PRIME buffers, metric streamer, command queues managed by the program,
     buffers from user pointers - which it does not use on NPU 37xx anyway) are reported as absent; the DMA range
     is reported as present (tested). Read from `umd/vpu_driver/source/device/vpu_device.cpp`,
     `os_interface/vpu_driver_api.cpp` of `intel/linux-npu-driver` (MIT); not run yet.
   * Known gap: the user-space driver resolves `/sys/dev/char/261:0` with `readlink`; here it is a directory
     with `device/` below it (as for the render node). To be made a link when the driver runs.
   * Pieces of the package `npu-laufzeit` under `/pkg` (as `grafik-laufzeit`): Intel's release for Ubuntu 24.04
     (`intel-level-zero-npu`, `intel-driver-compiler-npu`; the firmware package only for its licence text - the
     firmware comes from linux-firmware), the Level Zero loader `libze1`, `libtbb12`, and the OpenVINO runtime
     with its NPU plugin. Newest release seen 03.12.2026: v1.38.0 (asset
     `linux-npu-driver-v1.38.0.20260910-34487311128-ubuntu2404.tar.gz`, Level Zero 1.32.0, OpenVINO 2026.3.1,
     validated on Meteor Lake with firmware of 20.08.2026 - the test machine's firmware is of 30.06.2026; whether
     the pair fits shows at the first run). The release page was read in part only.
   * Use in the system once a network runs: a service with the right `compute` (factory list, like `llm`) that
     serves small models with fixed shapes - text embeddings for the helper's memory, wake word and speech
     recognition, text recognition in images - while large language models stay on the GPU.

DMA isolation (since 2026-12-06, `iommu.md` V2b): the NPU's VT-d domain holds only the driver's own memory
(`intel_npu::hw`, `iommu::dma_alloc` with the device recorded by `hw::bind`) and the program buffers of
`/dev/accel/accel0` while they are mapped (`svcdev/accel.rs`: entered with `hw::map_foreign` before the NPU's MMU maps
them, removed on unmap and when the file is closed). An unconfirmed IOTLB invalidation turns off bus mastering of
the NPU until the next start. Built and host-tested; not run on hardware yet (`TREIBER-STAND.md` B14).

What the NPU brings for local models (to be measured in N4, no numbers promised here): low power draw for small
and medium models with fixed shapes through OpenVINO; large models belong on the GPU or the processor.

### N4b on Linux: precompiled networks without OpenVINO (2026-12-13)

Goal of the owner (13.12.): speech recognition, text recognition and face recognition run entirely on the NPU; the
large language model stays on the GPU. First on Linux (server1 .17, Core Ultra 9 285H, NPU 3720, Ubuntu 24.04,
kernel 6.8, Intel `linux-npu-driver` 1.39.1 with firmware `20261028`, Level Zero loader 1.34, OpenVINO 2026.4.1 only
on the build side).

* **Way:** the build machine translates each ONNX model with a fixed input shape for the NPU (`tools/npu/blobs.py`,
  OpenVINO `export_model`): an ELF (`compiler=8.5;npu=3720;elf=1.2.0`) with OpenVINO's trailer `OVNPU`. The device
  needs no OpenVINO: `system/hal/ultar-hal-npu` loads the blob through Level Zero and the graph extension
  (`ZE_extension_graph_1_2`, `ZE_GRAPH_FORMAT_NATIVE`, trailer may stay), binds inputs and outputs in host memory,
  records initialise and execute once and runs synchronously. Loading a blob takes 0.3–5 ms (driver cache).
* **Same result as OpenVINO:** YuNet through the HAL is bit-identical to OpenVINO on the NPU (12 outputs, 0 difference);
  against OpenVINO on the processor up to 1e-2 relative (the NPU computes in fp16).
* **Time per call** (median, input shape fixed; processor = OpenVINO with 16 threads / 1 thread; NPU through the HAL):

| Model | NPU | Processor 16 threads | Processor 1 thread |
|---|---|---|---|
| OCR find lines 960×960 | 58.7 ms | 33.0 ms | 185 ms |
| OCR read Arabic 48×160 / 640 / 1280 | 5.5 / 17.6 / 36.7 ms | 3.6 / 8.5 / 15.6 ms | 10.1 / 46.1 / 102 ms |
| YuNet 320×320 | 1.8 ms | 1.0 ms | 2.4 ms |
| SFace 112×112 | 4.1 ms | 2.4 ms | 9.7 ms |
| Whisper base / small (openvino-genai, per spoken request) | 228 / 686 ms | 196 / 719 ms | – |

  The NPU is about as fast as all 16 processor threads together and 2–4× faster than one; what it brings is that the
  processor and the GPU stay free (the processor and the GPU share one memory bus with the NPU: when the processor
  reads 41 GB/s, the GPU drops from 21.5 to 11.7 tokens/s, `integration/ultar-infer.md` Part F).
* **In the services** (Linux, 2026-12-13): `ultar-ocr` (page 1800×600: 0.26 s instead of 0.75–0.77 s with `tract`,
  `tools/ocr-e2e`) and `ultar-face` (lena/messi samples: detection 11–17 ms instead of 22–24 ms, features 7–9 ms
  instead of 22 ms, similarity 0.8583 / 0.1530 instead of 0.8590 / 0.1530). Both fall back to `tract` when there is
  no NPU, no runtime or no blob; switches `ULTAR_OCR_NPU=0`, `ULTAR_FACE_NPU=0`.
* **Precision:** the compiler offers no fp32; `compute-layers-with-higher-precision=Softmax` fails for the reading
  models (`ConvertPrecisionToFP`) and gives NaN for the finding model. Text: the mixed Arabic line with a number loses
  one space more (5 instead of 4 characters wrong; the test allows 5 on the NPU).
* **Whisper (`ultar-voiced`, Rust):** `tools/npu/whisper.py` translates a Whisper IR (`OpenVINO/whisper-{base,small}-fp16-ov`)
  into three networks with fixed shapes, the same computation as openvino-genai's static pipeline: `enc` (log-mel
  1×80×3000 → encoder state 1×1500×d), `kv` (encoder state → cross-attention keys/values per layer, once per 30 s
  window) and `dec` (the stateless decoder for one token: `input_ids`, `pos`, an additive `mask` 1×1×1×448, own keys/values
  1×h×447×64 per layer, the cross ones; out the logits and only the new token's keys/values). Keys, values and the
  encoder state are f16 (as in openvino-genai), mel, mask and logits f32. The blob keeps the node names of the original
  model, so the Rust side counts the arguments in the order the script fixes (and checks the shapes against
  `whisper-<name>.json`). `ultar-voiced` (`logmel.rs`, `npu_whisper.rs`, `npu_tokens.rs`) computes the log-mel
  spectrogram itself (Slaney filters, Hann 400/160, equal to numpy within 1e-5), runs the prompt
  `<|sot|><|lang|><|transcribe|><|notimestamps|>` token by token, decodes greedily with whisper's suppressed tokens,
  writes each new key/value into its slot of the decoder's input buffer and stops a repeating loop. Same text as
  openvino-genai on the processor for the same samples (base: `What? I will it.`, small: `What time is it?`).
  Time per espeak request on server1: **small 0.7–0.8 s, base 0.2–0.3 s** (openvino-genai: small 686 ms NPU / 719 ms
  processor); loading the networks the first time 1.3 s (small). Blobs: small 584 MB, base 206 MB. Without NPU, runtime
  or networks the service starts `whisper-server` as before (`engine::Fallback`); `ULTAR_VOICED_NPU=0` switches off.
* **Runtime package `npu-laufzeit`** (`tools/ultar-paketbau/pakete/npu-laufzeit`): Level Zero loader 1.34.0 and Intel's
  user-space driver 1.39.1 (`libze_intel_npu.so`, without the compiler) from the upstream sources, the driver's
  submodules pinned to the commits it names. The loader looks for drivers only in the system's library folders, so
  `ultar-hal-npu` opens `/pkg/npu-laufzeit/lib/libze_loader.so.1` when it is there and names the package's driver with
  `ZE_ENABLE_ALT_DRIVERS`. Built with `ultar-paketbau` on server1 (on `grafik-laufzeit`): closure 5 programs and
  libraries, nothing outside `/pkg/npu-laufzeit`; the check `ze-probe` in an empty root with only the packages,
  `/dev/accel` and `/sys` finds `Intel(R) AI Boost` (`NPU-LAUFZEIT: ALLES OK`). Whisper through the packaged loader and
  driver gives the same text and times as with Intel's packages.
* **Under the Ultar kernel on the Beelink (14.12.):** the remote-test kernel (`remote-boot.sh`, returns to Ubuntu by
  itself) runs one extra program after its self tests (`ultar/testprogramm` on the boot partition): the package's
  loader `ld-linux` with `--library-path`, `npu_transcribe` (built against `grafik-laufzeit`), the networks on the
  Ubuntu disk (shown read-only at `/media/ubuntu-vg-ubuntu-lv`). Three fixes on the way, each found by a run:
  1. **Tile count.** The kernel reported the raw buttress register 0x2c (reads 1, a valid bit) as the disabled tiles;
     Intel's driver then refused every network translated for two tiles (`Incorrect tile count … '2' exceeds hardware
     tile count '1'`) and the firmware, which got the same value as boot parameter `feature_exclusion`, ended the
     encoder with `VPU_JSM_STATUS_PROCESSING_ERR`. Linux sets 0 for NPU 3720 (`info_init_mtl`); so does
     `Model::disabled_tiles` now, for both places.
  2. **Large files.** One read of 190–365 MB was refused with ENOMEM; `ultar_hal_npu::read_blob` reads in 8 MiB pieces
     (also used by `ultar-ocr` and `ultar-face`). Files of that size on the FAT boot partition are refused even so; on
     ext4 they load.
  3. **NPUTEST after a program.** A program that used `/dev/accel/accel0` left the firmware running; NPUTEST's power
     cycle switched the NPU off under it and its first round read only ones. NPUTEST now stops such firmware first.
  Result: `small` 0.48–0.50 s per request (Ubuntu on the same machine 0.32–0.36 s), same text; 42 NPU interrupts.
* **Why the Ultar kernel is slower (14.12.):** `npu_transcribe` now prints the time per phase and the kernel the
  highest NPU clock it saw while the firmware ran (`[intel-npu] power-down; highest clock while running`, also in
  the device line). Beelink, same networks and bundle: Ubuntu encoder 227 ms, 12 decoder steps 129 ms, NPU at
  1600 MHz (`npu_current_frequency_mhz`); Ultar kernel 323 ms and 183 ms, highest clock **1066 MHz**. Both phases are
  1.42 times slower, the clock 1.50 times lower: the gap is the NPU clock, not the job path (interrupts, wake-ups) and
  not the processor's part. The work point request is the same as Linux's (`min`/`max` of the fuses, target the
  nominal ratio, two tiles, divider 4/3); a test kernel that asked for `min = target = max` (1600 MHz) still got at
  most 1100 MHz, so the power unit caps the NPU under the Ultar kernel. **Cause and fix (14.12.):** idle cores slept
  only with `hlt` (C1). The package then drew 52 W at rest (cores 40 W; Ubuntu 10 W) against its limit (MSR 0x64F:
  PL2 limiting), and the power unit gave the NPU what was left. On Ubuntu, allowing only C1 brought the NPU down to
  1366 MHz and half the speed. The scheduler now sleeps with MWAIT in the deepest C-state of CPUID leaf 5 (`nap.rs`,
  `choose_sleep`; only with MWAIT that ends on interrupts and ARAT, else `hlt` as before), each core watching a cache
  line of its own – a first try watched `NAPPING`, which every core writes, so every MWAIT ended at once and nothing
  changed. A core whose thread waits for a device without interrupt stays in C1. Result on the Beelink: package 26 W
  at rest, NPU at 1600 MHz, encoder 228 ms, 12 decoder steps 133 ms, `small` 0.363 s per request (Ubuntu 0.356 s);
  the self tests unchanged (same results as with `hlt`). Ruled out on the way (Ubuntu): energy/performance bias,
  HWP request, scheduling mode of the firmware (OS like Ultar or HW: both 1600 MHz). Also learnt: the extra program needs
  `ZE_ENABLE_ALT_DRIVERS=<driver>` when the loader comes from the bundle and not from `/pkg/npu-laufzeit` (the remote
  test kernel shows no `/pkg`), and the boot partition needs firmware 20261028 (with 20260630 `zeInit` finds no NPU
  through the 1.39.1 driver).
* **On the Beelink (Ubuntu, 13.12.):** the same package and networks run on the device itself, faster than on server1
  (kernel 7.3 instead of 6.8): `small` 0.32–0.36 s per request. The package lies in the Ubuntu disk's `/pkg`, which
  the Ultar kernel shows at `/pkg` with developer access (`fs::packages`).
* **Model pack:** `tools/npu/whisper-modelpack.sh <networks> <model> <out>` cuts the five files of a model into a pack
  `whisper-npu-<model>` of tier `extra` (role `stt-npu`); checked on server1: sign with a test key, `verify`,
  `install` into an empty root puts them in `voice/npu/`, and `npu_transcribe` reads them from there (same text).
* **In the system:** `voiced.toml` and `ocrd.toml` get the right `compute` (factory list `COMPUTE_SERVICES` in
  `ultar-init` now `llm`, `voiced`, `ocrd`; the kernel opens `/dev/accel/accel0` with it), `voiced` reads the networks from
  `/data/ultar/models/voice/npu` (model packs: role `stt-npu`, `ultar-modelpack`), `tools/vm/make-vmware.sh` copies the
  OCR networks into the image when `OCR_NPU=<folder>` is given (they are built where a NPU compiler is and are not in git).
* **NPU builds of the services (14.12.):** the services of the image are static (`crt-static`) and cannot load the
  Level Zero loader; `Npu::open` now says so instead of trying. `scripts/build-npu-dienste.sh` builds `ultar-voiced`
  and `ultar-ocrd` a second time against `grafik-laufzeit` (its `ld-linux`, `libc`, `libm`; `libgcc_s` beside them),
  `make-vmware.sh` puts them to `/usr/lib/ultar/npu` with `NPU_DIR=<folder>`. Where that build and the packages
  `grafik-laufzeit` and `npu-laufzeit` are there, the static service hands over to it at start
  (`ultar_hal_npu::handover`, same arguments, `ULTAR_NPU_BAU=0` turns it off) – the same pattern as `ultar-llm`'s
  GPU build. Checked on server1: `strace -e execve` shows the switch, with the switch at 0 none.

### Driver process (OFFEN-PLAN 7.24 e, 19.12.2026)

Where the switch `\ultar\treiberprozess` names the NPU (`8086:7d1d`) and the kernel can isolate it (own VT-d
domain, interrupt remapping; accelerators of class 12 are handed out only so), the kernel binds no driver and the
process `ultar-npu-treiber` (service `npu-treiber`, uid 876, right `device_handle`) drives the NPU with the same logic
(`ultar_intel_npu`): BAR 0 and BAR 4 over the device handle, firmware, MMU tables and job queue in DMA buffers of the
NPU's own domain (an accelerator gets buffers of up to 8 MiB, 192 MiB in all; every write and read flushes the cache
lines – the NPU does not snoop), firmware from `/lib/firmware/intel/vpu`, power-up on first use, power-down after
30 s without a request. `/dev/accel/accel0` stays in the kernel: `svcdev/accel.rs` with the request logic of
`ultar_intel_npu::uapi`, the programs' buffers and their pages; `svcdev/accel_proc.rs` is the engine that asks the
process over the NPU bridge (`svcdev/pci/npu.rs`, `UPCI_NPU_ATTACH/NEXT/DONE` 0x5550_4329–2b, bit 57 of the
`read` mask, records of `ultar_intel_npu::wire`). A program's pages enter the NPU's IOMMU domain in the kernel
(`iommu::dma_map` on the device the process holds); the process only learns their device addresses and maps them in
the NPU's MMU. Faults of the NPU's MMU end the running jobs (fresh firmware with the next job), a driver that does
not answer in 3 s (15 s for start-up requests) fails the request with `ENODEV`.
Evidence: **Beelink G1 19.12.2026** (NPU through VFIO into the Ultar kernel under KVM behind an emulated VT-d with
interrupt remapping, `tools/kern-test/npu-prozess.sh`): firmware boots in the process in 0.44–0.45 s, `acceltest`
`ACCELTEST: ALLES OK` (contexts, buffers in every range, fill/copy/fence through the program's own mappings, a
faulting job aborted and the next one working, second context, power-down after 32 s and restart); 50 jobs in a
row 994 µs each against 128 µs with the kernel driver (the program waits for the kernel's next timer step, the NPU's
interrupt does not reach it yet). Counter-check with the same kernel and no switch (`npu-passthrough.sh`):
`NPUTEST` and `ACCELTEST: ALLES OK`. Host tests: `ultar-intel-npu` 46 (bridge format both ways, cut and over-long
records, runs to pages).

## Verification

What is proven, by level – each line is a separate claim:

| What | Evidence |
|---|---|
| Pure logic (`ultar-intel-npu`) | host tests against `sim.rs` and a fake NPU (in `tools/kern-test/ci.sh`) |
| Driver N0 (power-up, hardware version, power-down) | device through VFIO, 24.11.2026: `NPUTEST: ALLES OK`, `READ-ONLY OK` |
| Driver N1/N2 (MMU, firmware boot, heartbeat, jobs) | device through VFIO (NPU of server .8), 03.12.2026: `NPUTEST: ALLES OK` |
| Interface N3 (`/dev/accel/accel0`, commit 04a5d663) | device through VFIO, 03.12.2026: `ACCELTEST: ALLES OK`; with the interrupt 116 µs mean per job (1.0 ms before) |
| Level Zero (N4, first part) | ZETEST through VFIO, 03.12.2026: six steps ok (`zeInit` … buffer); the log has **no** `ZETEST: ALLES OK` line. Program and medium script are in the tree (commit dad383cc); 814cdbdd fixed that the run ended before ZETEST. A later complete run is not recorded in the repository |
| Inference with a model | **Ultar kernel on the Beelink, 2026-12-14: Whisper `small` (three networks, encoder, cross KV, decoder) – see the next row.** Linux, server1 .17, 2026-12-13: OCR, YuNet, SFace and Whisper (`ultar-voiced`, `tests/real_speech.rs` with `ULTAR_WHISPER_NPU`) through `ultar-hal-npu` (no OpenVINO on the device), also with loader and driver built from source. Ultar kernel: **none** |
| Connection to the model service | **none** – `ultar-llm` has no NPU branch; outside `tools/kern-test` nothing opens `/dev/accel` |
| Directly on the Beelink (no VFIO) | **Ultar kernel 14.12.2026 (remote-test kernel, `remote-boot.sh`, extra program `ultar/testprogramm`): Whisper `small` through Intel's driver and the Level Zero loader of the package `npu-laufzeit` on `/dev/accel/accel0`** – `Schalte das WLAN aus!` / `Turn the Wi-Fi off.`, 0.48–0.50 s per request after loading (first with loading 3.9 s; Ubuntu 0.32–0.36 s), then `NPUTEST: ALLES OK`. Earlier: 05.12.2026 detected, off (`NPU 3720 … off; powered down until used; 0 interrupt(s)`, MSI vector 0x90). **Ubuntu on the Beelink** (server3 .68, kernel 7.3.0-15, `intel_vpu` firmware 20261028, 13.12.2026): package `npu-laufzeit` in `/pkg` (next to `grafik-laufzeit`), `ze-probe` `NPU-LAUFZEIT: ALLES OK`; Whisper `small` through `npu_transcribe` (example of `ultar-voiced`) 0.32–0.36 s per request after loading (first 1.0–1.2 s), `base` 0.12 s; texts `Turn the Wi-Fi off.`, `What time is it?`, `Schalte das WLAN aus!` (same as server1) |

## Open

* OFFEN-PLAN 7.24 e – NPU as a driver process: on the installed system under `ultar-init` (only through VFIO so
  far), the NPU's interrupt to the process and a completion event to the kernel (jobs then as fast as with the
  kernel driver), the driver's end and restart while a program holds a context, then the default without the switch.
* OFFEN-PLAN 4.5c – NPU inference: the whole service with the hand-over in the laboratory (so far the example
  `npu_transcribe` under the Ultar kernel); delivery of `npu-laufzeit` (in the system image under `/usr/lib/ultar/pkg`, as `grafik-laufzeit` since 24.12.2026) and of the
  signed pack (5.14d, built where a NPU compiler is); OCR networks in the release image (`OCR_NPU`) (built where a NPU compiler is); the HAL on the Ultar kernel (N4
  runtime + blob); a job directly on the device.
