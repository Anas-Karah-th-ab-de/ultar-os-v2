# Intel display driver (Ultar kernel)

Status: 2026-12-25 (built-in panel over the C10 PHY, sound, rest of the engine, functions behind words: host tests) / 2026-12-24 (AVI infoframe for HDMI, host tests) / 2026-12-13 · checked against `main` 5ba7aa657 · Evidence: device (G1 2026-12-13: INTELTEST ALLES OK incl. pipe CRC A≠B; Beelink 2026-11-29/30: takeover, refresh switch 60–144 Hz; 2026-12-05: Type-C without dock `tc=…6:legacy`); HDMI, Thunderbolt mode and the second monitor: see Verification

## Purpose

Area: drivers (kernel part). Targets: **T2** Beelink GTi15 Ultra, Arc 140T `8086:7d51`, display version 14
(Meteor Lake display, "Xe_LPD+"); **T1** ThinkPad P1 Gen 3, UHD 630 `8086:9bc4`, display version 9 (takeover only).

## Structure

### 1. Layout

| Part | Where | What |
|---|---|---|
| Pure logic | `drivers/kernel/intel-display/` (crate `ultar-intel-display`, `no_std` + `alloc`, no `unsafe`) | register layout, firmware state readout, timings, GGTT entries + window allocator, vblank counter/time stamps, pipe CRC, hot-plug decoding, VBT child devices, AUX/DPCD/I2C-over-AUX, GMBUS, EDID, link config + M/N, link-training state machine, C10 and C20 PHY message bus + PLL tables + PLL enable/disable + drive levels, power wells/DC states/DBUF, CDCLK check, DDB + level-0 watermarks, DP mode set and disable sequence. Every sequence is generic over `Hw` (read/write/delay/now) and tested against a simulated register file (`sim.rs`, `phy/sim_phy.rs`, `dp/sink.rs`). |
| Kernel module | `kernel/ultar-kern/src/drivers/intel_display/` | `unsafe` in three files, each with `// SAFETY:`: `mmio.rs` (BAR0 volatile access; `write` refuses the GGTT half of BAR0, only `write_gtt` – called from `ggtt.rs` alone – reaches the table), `buffer.rs` (contiguous kernel pages → GGTT, clflush, drawing), `opregion.rs` (VBT from ASLS/OpRegion; RVDA/RVDS bounded by `vbt::raw_vbt_range`, checked arithmetic). `device.rs` (takeover, flips, vblank), `connector.rs` (hot-plug, probe, EDID), `stage_b.rs` (mode set with rollback, pipe off, buffer lifetime), `anzeige.rs` (`grafik::Anzeige`: EDID modes + resolution switch), `selftest.rs` (INTELTEST), `mod.rs` (PCI driver `intel-display`, opt-in, read-only probe). |
| Test on the machine | `tools/kern-test/igpu-passthrough.sh`, `igpu-run.sh` | iGPU → vfio-pci → Ultar kernel under KVM, verdict, i915 always rebound (trap). |
| Package | `drivers/manifests/intel-display.toml` + `payload/intel-display/builtin/` | built-in activation record (stage A of plan §5.5); planned `intel-display-xe` manifest removed (it is this one), `intel-display-gen9` stays planned (mode set for display 9). |

Wiring: `drivers::ALL` has `intel_display::DRV` after `bruecke` (matches only vendor 8086, class 03 and a device id
of `platform.rs` – it never binds in QEMU; on an Intel machine it binds only with the opt-in, §0.0).
`selftest::run()` calls `intel_display::selftest::run()`. `grafik::text()` adds an `intel-display=` line.
`main.rs` takes the opt-in word out of the load options and reads the opt-in file (`efi::datei_lesen`, the old
`sprache_lesen` body made generic). `grafik::Anzeige` got `umgeschaltet()` (default empty), called by `grafik::modus`
after the console moved to the new framebuffer. Kernel `Cargo.toml` depends on the crate by path (allowed by the layer table:
kernel → `drivers/kernel`). `ci.sh` runs the crate's unit tests.

### 2. Stage A – takeover

Probe: enable memory/bus master; read every pipe (`TRANSCONF`, `TRANS_DDI_FUNC_CTL` → port, DP/HDMI, bpc, lanes;
timing registers; link M/N; `DDI_CLK_VALFREQ` → port clock → pixel clock; plane 1 → surface, stride, size,
format). Nothing on the screen changes. DC5/DC6 are turned off (no DMC handling); if the takeover fails after that,
`DC_STATE_EN` is written back. A running pipe that does not decode (e.g. no port) is left alone and listed
(`BootFacts::skipped`) instead of failing the others. The firmware plane must be linear, unrotated, uncompressed RGB
(else it is left alone and reported). GGTT: table size from `GGC`; kernel buffers go into a window of the aperture
range above the firmware buffer (or the upper half of the GGTT when the aperture is small; all window arithmetic in
`u64` with checked rounding, a 4 GiB aperture is not truncated); entries copy the firmware entry's attribute bits –
on display 14 only its PAT index (bits 53:52): the firmware's surface lies in stolen memory, and its further bits
made the display read our system-memory buffers wrongly (patterns A and B gave the same pipe CRC, device 13.12.);
without firmware entry PAT index 2 = uncached.
The flip-back check compares the firmware surface's CRC before and after the flips; while it runs the console
writes to the serial line and the log only (`console::bild_halten`), since a line another core prints meanwhile
changes the picture (device 13.12.: `[dl3] mirror …` in the window, CRC 6fa756fe → 88d7da57). **Scratch page:** one zeroed page; every entry of the
window points at it at takeover and again when a buffer is released (as i915: the display prefetches past a
surface, older parts ignore the valid bit) – no entry is 0 or a stale address.

* **Flip**: `PLANE_SURF` write (arms all plane registers at the next blank); done when `PLANE_SURFLIVE` shows it.
* **Vblank**: 64-bit extension of `PIPE_FRMCOUNT`; time = `uptime_ns` minus the age of `PIPE_FRMTMSTMP` against
  `TIMESTAMP_CTR`. The rate of that display time base is **measured against the CPU clock at takeover** (20 ms):
  on the Arc 140T it is not the 1 MHz of older generations (first hardware run: assuming 1 MHz gave 23 Hz for a
  60 Hz pipe). **No interrupts**: the kernel has no MSI routing for PCI devices; the
  pipe sources (vblank, flip done, CRC done, underrun) are unmasked in `IMR` so they latch in `IIR`, and are polled.
  The KMS core polls too (contract §2.3), so nothing is lost; a vblank IRQ would only save wake-ups.
* **Pipe CRC**: `PIPE_CRC_CTL` source DMUX (pipe output), results from `PIPE_CRC_RES` on CRC-done.
* **Hot-plug** (display 14): legacy Type-C connectors via `SDEISR` (+ `SHOTPLUG_CTL_TC`), DP-alt/TBT via the PICA live
  status (+ `XELPDP_PORT_HOTPLUG_CTL`), ports A/B via `SDEISR`. Changes are found by comparing live masks.
* **Type-C ownership**: before AUX or a mode set on a Type-C port: TCSS power request → `TCSS_DDI_STATUS.READY` →
  TCSS power state → `TC_PHY_OWNERSHIP` (Linux' `xelpdp_tc_phy_connect`); given back on disable. A port in
  Thunderbolt mode takes none of these (§3a).
* **EDID**: DP: I2C-over-AUX at 0x50 (AUX power request + 600 µs on display 14); HDMI: GMBUS pin from the VBT.
  Base block + first extension (blocks 2/3 need the E-DDC segment pointer – the image is rewritten to say one
  extension, checksum kept valid). Every block is checksum-checked.
* **Outputs** come from the VBT (OpRegion mailbox 4 or RVDA); without one (VM) every Type-C port is offered as DP.
  Beelink VBT: TC1 DP, TC2 DP (USB-C), TC3 HDMI, TC4 DP++ (DP-3 / HDMI-A-2, the monitor).

**DMC firmware decision:** not loaded and not shipped. DMC only saves power (DC5/DC6/DC3CO, pipe DMC for PSR/LRR);
basic operation does not need it, and the driver turns DC states off. When power saving is implemented, `mtl_dmc.bin`
(Intel's redistributable licence permits shipping) goes into a separate signed `.utr` package `intel-dmc` with the
licence text in its payload, loaded by the driver from the package store.

### 3. Stage B – mode set (DP on Type-C and on ports A/B, display 14)

`modeset::enable_dp`: timing check → **display core init** (`init.rs`, each step skipped if already up: DC off,
PCH+PICA reset handshake, PW1 with fuse PG0/PG1 handshakes and PG1 latch release, CDCLK = lowest MTL operating
point ≥ need (min 192 MHz): PM-demand voltage/clock request, DE PLL ratio + lock, squash waveform, `CDCLK_CTL`;
DBUF S1; on a cold PW1 also the arbiter BW-buddy page mask from `MTL_MEM_SS_INFO_GLOBAL`; CDCLK is only changed
with no other pipe running) → power wells PW1/PW2/PW_<pipe>, the DBUF slices of the pipe's DDB range (4 slices of
1024 blocks: pipe A/C [0,2048) = S1+S2, B/D = S3+S4), PM-demand activity (pipes/PHYs/PLLs/DDI clock) → Type-C connect → AUX power → link config (lowest rate, then fewest lanes, 0.5 % reserve) → C20 PLL
(clock mux, lane reset, P2, SRAM context + vendor registers + context toggle, transmitters, `DDI_CLK_VALFREQ`,
PCLK PLL request/ack) → `TRANS_CLK_SEL` → `TRANS_DDI_FUNC_CTL` → sink D0 → `DP_TP_CTL` TPS1 → D2D link → drive
level → port width → `DDI_BUF_CTL` enable (PHY not idle) → link training (DP 1.4 CR + EQ with TPS2/3/4, swing/
pre-emphasis from the sink, C20 drive table) → normal → timings (+ context latency 0) → M/N → MSA → DDB (pipe
half of 2048 blocks) + level-0 watermarks (Intel method 1/2) + line time → plane → `CHICKEN_TRANS` FEC jitter WA →
function enable → `TRANSCONF` enable, wait running. **Fallback on training failure (DP 1.4 §3.5.1.2.2, Linux'
order):** retry at the next lower rate with the same lane limit; at the lowest rate halve the lanes and allow the
sink's highest rate again; each retry takes the cheapest config that fits (`link::next_after_failure`); the port is
turned off between attempts. Errors turn port and pipe off again and give the Type-C PHY back (also when the TCSS
handshake times out). **Switch with rollback** (`modeset::switch_dp`): the new mode is checked first (timing, plane,
port, link, CDCLK) – a refusal touches nothing; then the old mode goes off and the new one is set; if that fails, the
old mode is set again with its own surface and the outcome of that is returned too. `anzeige WxH` keeps the old
console buffer mapped and shown until the new mode runs and the console moved (`Anzeige::umgeschaltet`), only then
it is released; on failure the console stays on the restored mode's buffer. `modeset::disable` reverses it. After a mode set the driver writes the pipe
interrupt masks and hot-plug enables again (they live in PW1 and are lost when the core was cold). Per pipe also
the MBUS DBOX credits.

Unit test `lights_the_beelink_monitor_like_linux`: the simulated mode set for 1080p60 on TC4 produces exactly the
register values Linux left (`TRANS_DDI_FUNC_CTL 0xba030006`, `DATA_M1 0x7e580000`, `LINK_M1 0x75555`, timings,
`TRANS_CLK_SEL 0x90000000`, `PIPE_WM_LINETIME 0x77`, C20 RBR context `0xbe88/0x5800/0x50a8`, serdes `0x40`).

**Ports A and B** (C10 PHY; a notebook's built-in panel hangs on A; since 25.12.2026, host tests only): the same
sequence without the Type-C part. `phy/c10.rs` has the PLL words for the four rates of DisplayPort and for 2.16, 2.43,
3.24, 4.32 and 6.75 Gbit/s, which only panels name; lane 0 leads, the lanes sleep in P2PG instead of P4PG, and a panel
gets less boost than a socket at 5.4/8.1 Gbit/s. A panel of eDP 1.4 lists its rates itself (`SUPPORTED_LINK_RATES`) and
may name no highest one: `dpcd::Caps::parse_panel` reads the list, the link is chosen from it, and training writes the
place of the rate (`LINK_RATE_SET`) with `LINK_BW_SET` 0. A panel whose EDID names six bits per colour gets six, with
dithering (`PIPE_MISC`); monitors at a socket get eight as before. `modeset/tests_panel.rs` runs it from the list to the picture
and back. A screen is switched off only if the driver can light it again (`Device::comes_back`): not HDMI on ports A/B,
not HDMI above 340 MHz that the firmware lit, not a mode it could not read.

**Not done in stage B:** HDMI above 340 MHz (scrambling) and on ports A/B, CDCLK change while
another pipe runs (crawl/squash on the fly), MBUS joining, MST, DSC, FEC, UHBR, SSC, watermark levels 1–7 (power only), DP-alt pin assignment D lane count
(read from FIA registers; the fallback to 2 lanes covers it), cursor plane, display 9 mode set (Gen9 DPLL/DDI).
Two monitors (extend/mirror): the sequence is per pipe/port and DDB is split by pipe, so pipe B on TC1/TC2 is the
same call – **not yet run on hardware**.

### 3a. Thunderbolt mode of the Type-C ports

A monitor behind a USB4/Thunderbolt dock is reached through a **DisplayPort tunnel**: the Type-C port's own C20 PHY
belongs to the Thunderbolt controller, the display engine sends its stream and its AUX messages to that controller
and takes the link clock from the Thunderbolt PLL. Before this there was no such path (no picture behind a dock).
The branch is separate from the PHY path; with no Thunderbolt partner the driver writes what it wrote before.

**State: built.** Host tests and the kernel build ran; the QEMU machine has no Intel graphics. **Nothing of this has
run against hardware.** The proof needs a USB4/Thunderbolt dock with a monitor at the Beelink, a kernel with this
change, and the USB4 driver bringing the DP tunnel up on hardware (`usb4.md` U2/U3 – so far simulation only).

| Part | Where | What it does |
|---|---|---|
| Mode of a port | `tc::mode_of`, `tc::live_mode` | legacy (PCH pin in `SDEISR`) before DP-alt before Thunderbolt (PICA live status); on a port the VBT wires as USB-C the PCH pin is ignored |
| Wiring | `vbt::Output::wiring` | child device byte 33: `dp_usb_type_c` (bit 0, BDB 195+), `tbt` (bit 1, BDB 209+); neither = legacy socket; table too old = unknown (the PCH pin counts, as before) |
| Connect | `tc::connect`, `tc::connect_for_probe` | Thunderbolt: no TCSS power request, no `TC_PHY_OWNERSHIP`; AUX routed to the Thunderbolt controller (`DP_AUX_CH_CTL` bit 11, kept by every transfer) and powered. Else: the PHY path as before |
| Clock | `phy::tbt` | `PORT_BUF_CTL1` IO select TBT (bit 11); `PORT_CLOCK_CTL` DDI clock select 0xC/0xD/0xE/0xF for 1.62/2.7/5.4/8.1 GHz + forward clock ungate; TBT clock request (bit 19) → acknowledge (bit 18) within 1 ms; `DDI_CLK_VALFREQ` |
| Link | `modeset::enable_link` with `Route::Tunnel` | transcoder clock select, `TRANS_DDI_FUNC_CTL`, sink D0, `DP_TP_CTL`, D2D link, port width, `DDI_BUF_CTL`, link training over the tunnel's AUX – the same code as on the PHY, without PHY PLL and without drive levels (they only go to the DPCD) |
| Off | `modeset::disable_port`, `tc::release_tunnel` | the route is read from the port (IO select TBT), not from the live status – a pulled dock is still turned off the tunnel's way: DDI buffer, transport, D2D, TBT clock request off → acknowledge off, clock select and IO select cleared, AUX routing and AUX power given back |
| Hot-plug | `tc::PortWatch`, `tc::lit_fate` | the PICA Thunderbolt bits were already unmasked and polled; new: a port going into or out of Thunderbolt mode is a change even when "something attached" stays true, and a lit port is kept, taken down (gone) or taken down and lit on the other route (dock ↔ DP-alt monitor on the same socket) |
| Report | `/proc/ultar/anzeige`, line `intel-display-pipes=` | appended `tc=<port>:<legacy\|dp-alt\|tbt\|none>[/tunnel],…` for every wired Type-C port (`/tunnel`: its main link is routed to the Thunderbolt controller) |

**Failures end dark, with a time limit:** a TBT clock that does not acknowledge (1 ms per link config), a tunnel whose
AUX is silent (AUX time-outs), a link that does not train (training limits, then the DP fallback order) each return an
error; the port is then off – no DDI buffer, no clock request, IO select cleared, AUX given back – and the monitor is
reported as "not lit". No wait is unbounded (`hw::Hw::wait`).

**Unchanged paths:** `modeset/tests_golden.rs` holds fingerprints of every register write of DP on a legacy connector,
its training fallback and HDMI, taken on the commit before this branch; they are equal after it. Reads were added
(live status, AUX control, `PORT_BUF_CTL1`), writes not.

**Where the register flow comes from**

| Item | Source |
|---|---|
| Mode priority (legacy > DP-alt > TBT), PCH pin only on legacy ports, VBT flags and their offset | read in Linux 5.10 on the build server (`intel_tc.c`, `intel_bios.c`, `intel_vbt_defs.h`, MIT) |
| `DP_AUX_CH_CTL` TBT IO bit set for AUX in TBT mode | read in Linux 5.10 (`intel_dp.c`, `intel_display_power.c`); that display 14 keeps this is an **assumption** |
| Display 14: no TCSS power request / PHY ownership in TBT mode; IO select TBT in `PORT_BUF_CTL1`; TBT clock request/ack bits 19/18; DDI clock select 0xC–0xF; order of `intel_mtl_tbt_pll_enable/disable` | **assumption – written from memory of newer Linux** (`intel_tc.c`, `intel_cx0_phy.c`, `intel_cx0_phy_regs.h`, `intel_ddi.c`); no copy was at hand (5.10 has no display 14) |
| TC-cold is held off by the AUX power request (no separate power well on display 14) | **assumption** (memory of Linux' display-14 power wells) |
| D2D state in TBT mode: a missing state does not abort (Linux only logs it in any mode) | **assumption**; own choice to continue |
| IO select TBT cleared on disable | own choice (Linux leaves it for the next enable; the PHY path here never clears it) |
| The Beelink's VBT flags its two USB4 sockets as USB-C/TBT | **not known** – the test image sets them; the machine's VBT was not read for this |

**Limits:** rates up to 8.1 GHz (HBR3) on four lanes, single stream – no UHBR, MST or DSC (docks whose hub needs MST
for a second monitor show the first one only); a tunnel the firmware lit is taken over like any pipe, its turn-off
goes the tunnel's way, both untested; without VBT wiring flags a USB-C socket whose PCH pin reads 1 is never seen as
Thunderbolt (the captured `SDEISR` 0x0b003006 of the Beelink has those bits set for TC1/TC2 – then `tc=` shows
`3:legacy` with nothing attached, and the VBT byte has to be looked at).

**Proof on the machine (steps)**

1. Kernel with this change on the Beelink, no dock: `cat /proc/ultar/anzeige` – picture and lines as before, new
   `tc=3:none,4:none,5:…,6:legacy` at the end of `intel-display-pipes=` (TC4 = the DP socket in use). `3:legacy` /
   `4:legacy` with empty USB4 sockets means the VBT does not flag them (see Limits) – stop and read the VBT.
2. `usb4 start`, dock with a DP monitor into a USB4 socket; `/proc/ultar/usb4` must show the router and a DP tunnel.
   Then `tc=3:tbt` (or `4:tbt`). If the USB4 side has no tunnel, the display side has nothing to do – that is U2/U3.
3. Within a second: protocol line `[intel-display] monitor plugged in: pipe 1 port 3 WxH`, summary
   `second: pipe 1 -> port 3 … DP`, `tc=3:tbt/tunnel`, a picture on the dock's monitor, `pipe1 frm=` counting and
   no bit 31 (underrun) in its `iir=`.
4. Pull the dock: `second monitor on port 3 pulled`, `tc=3:none`; plug it in again: `… back`.
5. Same socket, dock replaced by a USB-C (DP-alt) monitor and back: `tc=3:dp-alt` without `/tunnel`, picture; then
   `3:tbt/tunnel` again.
6. Dock without a monitor, and a dock pulled during the mode set: no picture, a `not lit` line, nothing hangs.
7. If step 3 fails, the protocol line names the error: `timeout … 0x16f260` (`PORT_CLOCK_CTL` of TC1) = the TBT clock
   bits are not as assumed; an AUX time-out = AUX routing or TC-cold; link training = clock select or IO select.

### 6. KMS core interface (design, not on `main`)

**Not on `main`:** the tree has no `intel_display/kms.rs`; programs reach the display through `/dev/fb0` and
`/dev/fb1` (section 0). What follows is the design of the binding as it was compile-checked on 2026-11-24.

`intel_display/kms.rs` implements `gpu::kms::driver::KmsDriver` (contract `kernel-kms.md` §2, as of 2026-11-24):
CRTC = pipe, encoder = output (Tmds), connector per signal (DP++ → DP + HDMI-A), `name "i915"`,
`owns_boot_display` when the firmware runs a pipe, no cursor (`cursor_size 0`), pitch align 64.
`check`: full-screen primary without scaling, supported format, timing valid, and either the running firmware mode on
that output (fast set) or a Type-C DP output (mode set). `commit`: fast set = plane only; else `modeset_dp_plane`.
`flip`: GGTT mapping once per fb (`fb_removed` points the entries back at the scratch page), cache flush, `PLANE_SURF`; `poll` reports `FlipDone` when
`PLANE_SURFLIVE` matches and hot-plug every 100 ms. Compile-checked against the KMS agent's tree.
**Contract notes for the KMS core:** (a) `flip` flushes the whole fb from the CPU caches (~0.5 ms at 1080p) – over
the 50 µs budget; the display engine does not snoop. Better: map dumb buffers write-combining/uncached for user
space, then the flush can go. (b) `probe` of a DP output may take ownership of a Type-C PHY (TCSS handshake ≤ 10 ms).

## Behaviour and limits

### 0. Functions, hardware runs and limits

0. **On by default with a start guard (P2, 30.11.2026; replaces the opt-in of review round 1, I-3).** Rules:
   `drivers/kernel/intel-display/src/optin.rs` (tested), kernel side `intel_display/guard.rs`. The file
   `\ultar\intel-display` on the start partition holds one word: `auto` or nothing (default), `on` (always, no
   guard), `off` (never), `trying`/`failed` (written by the kernel). Firmware phase: with `auto` the kernel writes
   `trying` (UEFI file protocol, `efi::datei_schreiben`) and drives the hardware; after the start partition is
   mounted it writes `auto` back when the pipe it took over still counts frames (`failed` when it stands still).
   A start that did not get there (hang, TCO reset, power cut) leaves `trying`: the next start writes `failed` and
   only reads – console and desktop stay on the GOP framebuffer until the person sets `auto` again (console
   `anzeige treiber=auto|on|off`, or `/sys/bus/pci/drivers/intel-display/ultar_start` with right `load_driver`: read
   gives the word in the file, write takes `auto`, `on`, `off`). A resolution switch is guarded the same way (`trying` around the mode set).
   Boot options `ultar.intel_display=on|off` win for one start (taken out before the A/B chain parses the load
   options). If `trying` cannot be written (read-only medium, no `\ultar` folder) only ids in `optin::ALLOWLIST`
   are driven: `0x7d51` (Beelink, takeover recorded 29./30.11.2026). Report: `/proc/ultar/anzeige`
   `intel-display-start=…`.
0a. **Modes from the settings (P2):** `/proc/ultar/anzeige` lists the EDID modes with refresh rate
   (`modi=1920x1080@60000 …`, preferred first, look-alikes within 0.5 Hz dropped: `modelist.rs`) and the EDID
   (`edid=<hex>`). `FBIOPUT_VSCREENINFO` on `/dev/fb0` switches the mode also while the compositor owns the screen
   (Ultar extension: refresh in mHz in `reserved[0]`, word 36; 0 = preferred of that size); refused while a program
   has the framebuffer mmapped (`memfd::fb_mapped`). HAL `fbdev.rs` lists these modes and the EDID
   (`fbinfo.rs`) and switches with that ioctl, so settings → displayd → compositor → kernel works as on KMS
   (including the 15 s "Keep?" of displayd).
0b. **Second monitor (P2) and hot-plug at run time (P2b):** the first further output whose monitor answers – DP over
   AUX, or a fixed HDMI connector whose monitor gives its EDID over DDC (`hdmi.rs::link_of`) – is lit on a free pipe
   at its preferred EDID mode with its own buffer (`second.rs`) and offered as `/dev/fb1` (`zweiter-modi=`,
   `zweiter-edid=` in the report); the compositor opens all framebuffers (`hal-gfx fbmulti.rs`) and treats it as a
   second output (extend/mirror/main display as with KMS). **Hot-plug:** `second::hotplug_poll` runs from the
   kernel's polling path (`devices::poll`, at most every 500 ms, never waits for a running mode set): a monitor
   plugged in is lit, the second monitor pulled is turned off (`/dev/fb1` gone, pipe off, buffer released); each
   change is a uevent `SUBSYSTEM=graphics` `fb1` (add/remove), on which the compositor looks for displays again
   (`UeventSocket::changes`, `Backend::take_display_change`, `FbMulti::poll_events` reports
   `Connected`/`Disconnected`). Console `anzeige zweiter` looks once by hand. The display clock is not raised
   while a pipe runs: a second mode needing more CDCLK is refused and reported.
0b2. **HDMI/DVI (P2b):** `modeset_hdmi.rs` + `phy/c20_hdmi.rs`: TMDS on the C20 PHY of a Type-C port wired to a
   fixed HDMI connector (Beelink TC3), 8 bits per colour, four lanes, 25.175–340 MHz (no scrambling: 4K60 and
   HDMI 2.0 rates are left out of the mode list). PLL: Intel's tuned tables (27, 74.25, 148.5 MHz) or the
   computed configuration (Linux `intel_c20_compute_hdmi_tmds_pll`, MIT); vendor registers serdes 0 / HDMI rate 0;
   drive level 48/0/0. Order as Linux: PLL, transcoder clock, `TRANS_DDI_FUNC_CTL` HDMI (DVI when the EDID has no
   HDMI vendor block, `edid::has_hdmi_block`) ×4, timings, DDB/watermarks, plane, transcoder on, then D2D link,
   drive level, port width, DDI buffer. An HDMI sink gets the **AVI infoframe** (`infoframe.rs`, 2026-12-24): RGB, underscan,
   television mode code and aspect ratio, and full range where its EDID says that it follows the named range
   (`edid::rgb_range_selectable`). A television without that bit may still take RGB in a television mode for limited range;
   the picture is not converted. No audio yet. Works as first (resolution/refresh switch with
   rollback, `hdmi.rs`) and as second monitor. Tests: `modeset_hdmi_tests.rs` (simulated engine), PLL tables vs.
   computation. **No run on hardware is recorded here** (see Verification).
0b3. **Screens off and on (Super+P, P2c):** `FBIOBLANK` on `/dev/fbN` (level 0 on, any other off) reaches
   `sleep.rs`: off turns pipe and port off (no signal, the monitor goes to standby) and keeps timing, plane and
   buffer; on runs the mode set again with the same plane, so the old picture comes back. `/dev/fbN` stays; the
   last running screen goes off only with the word `sparen` (0b4); mode switches are refused while a screen is off; hot-plug does
   not look at a second monitor that is off (a monitor pulled meanwhile goes when it is switched on: uevent
   remove). `/proc/ultar/anzeige`: `bildschirm-an=0:an,1:aus`. The compositor switches every backend output
   that leaves the arrangement off (`Backend::set_power` → HAL `Display::set_power` → `FBIOBLANK`) and back on
   with a full frame; at its start it switches every output in use on. So the four Super+P modes (this device
   only, mirror, extend, second only; displayd + desktop panel already existed) act on the monitors as in
   Windows. Host tests only (compositor `an_output_left_out_gets_no_signal_and_comes_back_on`); device test open.
0b4. **Functions no device has proven are off until named** (since 25.12.2026, `optin.rs` `More`). The file
   `\ultar\intel-display-mehr` on the start partition holds for every start, `echo +ton > /sys/bus/pci/drivers/intel-display/ultar_start`
   (or `-ton`) for the running system. All four are tested on the host only:

   | Word | Function | Where |
   |---|---|---|
   | `ton` | sound over HDMI and DisplayPort: the monitor's own description (ELD) decides, `/dev/ultar/pcm-bild` appears | `audio.rs`, `ton.rs`; device: `geraet-ton-bild.sh` |
   | `licht` | the built-in panel of a notebook: its power around its picture, its backlight, its mode set with its own link rates (C10 PHY, section 3) | `panel.rs`, `phy/c10.rs`; no such device here |
   | `sparen` | the last screen may go off, then the display engine rests (DC9, without DMC firmware) and comes back with the picture | `rest.rs`, `sleep.rs` |
   | `grafik` | contexts of the graphics unit start with the settings Linux recommends | `ultar-intel-gt` `prime.rs`, `intel-gt.md` 2c |

   The brightness of an external monitor (DDC/CI, `/proc/ultar/anzeige` `helligkeit<n>=<now>/<most>`; `ioctl` `0x5546_4201` reads and
   `0x5546_4202` sets it on `/dev/fbN`) needs no word: it only talks over the monitor's own control line (`geraet-helligkeit.sh`). After 1.0 (decision of the session of 25.12.2026, the owner may change it): the pointer in a
   plane of its own and Intel graphics up to 2020 (display 9).
0c. **Hardware P2 (Beelink bare metal, 30.11.2026, kernel 4bac7e46):** guard `auto` → `trying` written in the
   firmware phase, `auto` back after mount (`intel-display-start=auto, …, guard armed`); `off` → `not driven, read only`,
   desktop on the GOP framebuffer; `fbmode` (hal-gfx example) and settings
   (`usettings set display.vsc-eb3a.refresh_rate 144` → displayd → compositor → `FBIOPUT`): 60 → 144 → 120 → 100 → 60 Hz,
   counted frames per second 60/144/120/100 (`intel-display-pipes=` in the report), no FIFO underrun, picture on
   the monitor (webcam), HBR x4 for 100–144 Hz, RBR x4 for 60 Hz; displayd took the unconfirmed change back after
   15 s. A refresh-only switch keeps the surface on the screen (first try with a new black buffer stayed black
   until the program repainted). The monitor's identity reaches the settings (`vsc-eb3a`, from the EDID).
   Not run: the `trying` → `failed` path on the machine (unit-tested), second monitor (none attached),
   resolution change (the monitor offers only 1920x1080 timings).
1. Hardware (Beelink, VFIO): run 6 (ccf369d) **INTELTEST: ALLES OK from a cold display core** – cold because i915
   turns the display core off when it is unbound (INTELTEST printed wells `0x0`, CDCLK off); there is **no** FLR when
   QEMU opens the device (`reset_method` cleared, §5), the only FLR is in the trap before i915 is bound again – core init, DP mode set TC4 1080p60 RBR x4 on the VX3218, vblank 60.018 Hz (CPU) / 59.999 Hz
   (display base), PLANE_SURFLIVE ok, no FIFO underrun, CRC A≠B, A=A, flip back, hot-plug, EDID. Runs 1–2 (warm core)
   mode set + CRC ok. History of fixes: time base not 1 MHz (run 1), edge-wait limit (2), core init from cold (3–4),
   IRQ masks lost in cold PW1 (4), DBUF S1 address/slices + PM demand (5). Host stays clean (FLR + i915 rebind, no
   wedged GT; named units via STOP_UNITS restarted). Stability runs 7–8 on ccf369d: both ALLES OK with identical CRCs (3/3 green from cold).
   Raw logs of runs 6–8 (serial INTELTEST lines, register snapshots, i915 rebind): on the Beelink in
   `/root/ultar-test/igpu.log` (run 6), `igpu-s1.log` (run 7), `igpu-s2.log` (run 8).
2. Takeover of the pipe the **UEFI GOP** left running: done on the Beelink bare metal 29./30.11.2026 (pipe 0 → TC4
   1920x1080, GGTT window around the GOP surface above the 256 MiB aperture). Never run: T1 (display 9), two monitors at once, HDMI/DP-alt/TBT outputs, resolution switch through `anzeige` (now with
   rollback, simulated: `failed_switch_restores_the_old_mode`, `refused_switch_touches_nothing`), the link-training
   fallback on real hardware (simulated: `failed_first_attempt_comes_up_on_the_fallback_link`).
3. Not implemented: HDMI above 340 MHz (scrambling/SCDC, so 4K at 60 Hz needs DisplayPort; OFFEN-PLAN D), conversion to
   limited range, HDMI on ports A/B, MST/DSC/FEC/UHBR,
   CDCLK change while another pipe runs (crawl), watermark levels 1–7 (power only), DP-alt pin assignment read-out (the
   training fallback reaches 2 lanes). DC5/DC6 stay off: they need Intel's DMC firmware, which is not shipped (2); the
   whole engine rests instead (`sparen`, 0b4). The machine itself has no suspend, so there is nothing to resume from: rest
   and return (`rest.rs`, `sleep.rs`) are what a later suspend needs from the display. After 1.0 (decision of the session
   of 25.12.2026, the owner may change it): cursor plane, display 9 mode set and hot-plug. **Thunderbolt mode** of the
   Type-C ports (DP tunnel through a USB4/Thunderbolt dock): built 04.12.2026, host-tested, **never run on hardware
   or with a dock** – §3a.
4. Interrupts (as of 2026-11-30; the graphics device has an interrupt vector since – whether the display part uses
   it was not re-checked): vblank, flip done, CRC and hot-plug are polled (sources unmasked in
   IMR, read from IIR). The KMS glue is not in the tree (section 6).
5. KMS: the KMS glue (section 6) is not on `main` (`intel_display/kms.rs` does not exist); as designed, `flip` flushes the whole fb from the
   CPU caches (~0.5 ms at 1080p, over the 50 µs budget) until dumb buffers are mapped WC/UC for user space.
6. VBT: read from the OpRegion on bare metal; in the VM there is none (every Type-C port offered as DP).
7. Kernel issue outside the driver: `auto-aus` (UEFI ResetSystem after ExitBootServices) hangs/raises #UD.
8. Kernel issue outside the driver (review I-12): `paging::init` maps `0..max(RAM, 4 GiB)` write-back and
   `map_identity` keeps existing entries, so BAR0 below 4 GiB is uncached only through the firmware's MTRRs
   (PAT WB + MTRR UC = UC). True on every PC firmware seen; a kernel-wide UC remap of device ranges is the fix.
9. A mode set holds the `DEVICE` spin lock for its whole length (up to ~1 s with AUX retries); `text()` does not
   wait for it (`busy`), the KMS glue and `anzeige` do (the kernel has no sleeping mutex for drivers yet).

## Verification

### 4. INTELTEST (self test)

Runs from the kernel self test (`ultar-kern/selbsttest.txt` on the boot medium). Lines `INTELTEST: ok|FAIL …`, end:
`INTELTEST: ALLES OK` or `INTELTEST: FEHLER (<list>)`. Checks: an active pipe (firmware, or stage-B mode set on the
first DP output whose sink answers on AUX), vblank rate within ±1 % of the mode (120 frames between two frame-counter
edges timed with the CPU clock; the rate from the display time base is printed too), pipe CRC of pattern A, B, A (A≠B, A=A, all stable over 4
frames after 2 skipped), flip back to the surface shown before the test **with the same CRC as before**, hot-plug
live status shows the active output (live bit; no plug event is generated), EDID valid. Without the opt-in the
driver does not bind and INTELTEST prints `no Intel display device bound`.

### 5. Hardware test (`tools/kern-test/igpu-run.sh` on the Beelink)

Builds the kernel, prints EDID/reset method/tools, runs `igpu-passthrough.sh` (LIMIT=240): refuses if a process holds
the GPU's DRM nodes or the IOMMU group is shared; register snapshot with i915; `reset_method` cleared (no FLR when
QEMU opens the device – the display state i915 leaves stays: wells, CDCLK, DBUF) and runtime PM off; i915 unbound,
snapshot, vfio-pci bound; QEMU q35 + OVMF, `vfio-pci,addr=02.0,rombar=0,x-igd-legacy-mode=off,x-igd-opregion=on`
(retried without the IGD options if QEMU refuses them), virtio-blk boot medium with the self-test trigger and the
opt-in file `\ultar\intel-display` (`OPTIN=0`: without it; verdict `INTELTEST: READ-ONLY OK` when the probe reported
`not driven` and nothing bound);
QEMU is stopped as soon as the verdict line is in the serial log (the kernel's `auto-aus` power-off is not used: on
the Beelink it ended in an invalid-opcode exception inside the UEFI runtime `ResetSystem` call – a kernel issue
outside this driver, reproduced as a hang in QEMU/OVMF). The trap restores `reset_method` and power control,
**does a function level reset**, binds i915 again in every case and checks the kernel log for a wedged GT. Without
the FLR (first run) i915 came back with its display working but the GT "wedged" (GuC/GSC areas stay locked from
the first firmware load): the FLR gives i915 the device as after power-on. In the VM there is no GOP (OVMF has no Intel GOP driver), so the test exercises
stage B first, then the stage-A paths on the pipe it lit. The display core the VM sees is cold because i915's unbind
turns it off (not because of a reset).

### 7. Tests (numbers)

* `ultar-intel-display`: **123 unit tests** (incl. the reviewer's `review_tests.rs`), all pass (3×); `cargo clippy
  --all-targets -D warnings` clean; fmt clean. Kernel driver files rustfmt-clean. `Sim` answers 0 for unmodelled
  registers (a wait for a bit to clear passes at once); the waits that matter have their own test
  (`disable_reports_a_port_that_does_not_go_idle`). Kernel-side logic moved into the crate where it is pure and tested:
  window choice (`Window::in_aperture/above_firmware`), buffer release (`optin::releasable`), EDID extension rewrite
  (`edid::claim_extensions`), opt-in parsing (`optin`), raw VBT bounds (`vbt::raw_vbt_range`).
* Since 25.12.2026 (sound, panel, rest, C10): **213 unit tests**, all pass; counter-tests on a copy (wrong sleep state,
  no `LINK_RATE_SET`, no boost, one wrong PLL word, a rate no PHY makes, the panel's list not read) each turn red.
* Thunderbolt branch (04.12.2026, §3a): **167 unit tests**, 26 of them new – `tc` (mode from the live status incl. the
  captured Beelink `SDEISR`, connect on both routes, change DP-alt ↔ Thunderbolt, time-out, mode tracker, fate of a lit
  port), `phy::tbt` (clock table, enable/disable, acknowledge time-outs), `modeset/tests_tunnel.rs` (mode set through
  the tunnel, turn-off, three failure paths that must end dark, dock ↔ DP-alt monitor, pulled dock),
  `modeset/tests_golden.rs` (write fingerprints of legacy DP, its fallback and HDMI from before the branch), VBT wiring.
  Kernel builds; first boot of `tools/kern-test/ci.sh` in QEMU green (no Intel graphics there). Not run: any hardware.
* Kernel builds (no new warnings); QEMU boot: driver does not bind (`1234:1111 → gen-bochs-vga`), `anzeige` unchanged.
* `ultar-check all`: ok (no new baseline entries, no warning in driver files). `tools/kern-test/ci.sh` green, and
  `ab-test.sh` (AB-TEST: ALLES OK, 44 checks): its panic-kernel copy now includes `drivers/kernel/intel-display`
  (a kernel path dependency since this driver; without it that build failed silently).
* Hardware: §0.1 (round-1 changes need the re-run of §0.0). Suspend/resume: the machine has none; rest and return of the
  display engine: item 3 above.

### Where it last ran

| What | Evidence |
|---|---|
| Takeover of the firmware's pipe, start guard, refresh switch through the settings | device, Beelink bare metal, 2026-11-29/30 (section 0, items 0c and 2) |
| Mode set from a cold display core (INTELTEST) | device through VFIO, runs 6–8 |
| Type-C port without a dock | device, 2026-12-05: `tc=3:none,4:none,5:none,6:legacy` |
| Thunderbolt mode (section 3a) | built 2026-12-04, host tests; **never run on hardware or with a dock** |
| HDMI/DVI, second monitor, hot-plug at run time, screens off and on | host tests (simulated engine). `docs/STAND.md` lists mode switch, second monitor and hot-plug as proven on the device earlier; `docs/TREIBER-STAND.md` says a proof from the device was not found. This document records no such run – **unresolved** |
| Display 9 (ThinkPad P1 Gen 3) | never run |

## Open

* OFFEN-PLAN 4.4 – Thunderbolt mode of the Type-C ports, to be proven with a dock.
* OFFEN-PLAN B5 – hardware: USB4 dock, second monitor/HDMI.
* see OFFEN-PLAN 4.12.
