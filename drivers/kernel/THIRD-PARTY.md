# Fremde Vorlagen der Kern-Treiber

Kern-Treiber, deren Ablauf (Registerfolge, Ringaufbau) einem fremden Treiber folgt. Der Code ist für den
Ultar-Kern neu geschrieben (eigene Schnittstellen `Driver`/`NetDev`/`BlockDev`, Ring-Prüfung `ultar-ringe`,
IOMMU-Puffer); die Lizenz der Vorlage verlangt den Hinweis unten in jeder Weitergabe.

| Treiber (Kern) | Vorlage | Lizenz |
|---|---|---|
| `gen-rtl8168` (`kernel/ultar-kern/src/drivers/gen_rtl8168.rs`) | Redox `net/rtl8168d` | MIT |
| `gen-rtl8139` (`gen_rtl8139.rs`) | Redox `net/rtl8139d` | MIT |
| `gen-ide` (`gen_ide.rs`) | Redox `storage/ided` | MIT |
| `gen-ac97` (`gen_ac97.rs`) | Redox `audio/ac97d` | MIT |

| `ultar-intel-display` (`drivers/kernel/intel-display`), Kernteil `drivers/intel_display/` | Linux `i915`, nur Dateien unter MIT (`intel_cx0_phy.c`, `intel_cx0_phy_regs.h`, `intel_ddi_buf_trans.c`, `intel_vbt_defs.h`, `intel_hdmi.c`, `intel_audio.c`, `intel_audio_regs.h`, `intel_pps.c`, `intel_backlight.c`, `intel_display_power.c`, `intel_cdclk.c`): Tabellen, Registerwerte, Reihenfolge | MIT, Intel |
| `ultar-intel-gt` (`drivers/kernel/intel-gt`) | Linux `xe`, nur Dateien unter MIT (`xe_guc*.c`, `xe_lrc.c`, `xe_wa.c`, `abi/*.h`, `regs/*.h`, `xe_drm.h`), Linux `i915` unter MIT (`gt/intel_workarounds.c`, `gt/intel_gt_regs.h`, `gt/intel_engine_regs.h`, `gt/intel_mocs.c`: Registerliste in `prime.rs`), Mesa `genxml/gen125.xml` | MIT, Intel |
| `gen-ixgbe` (`gen_ixgbe.rs`) | FreeBSD ix(4), `ixgbe_type_e610.h`: Konstanten der ACI | BSD-3-Clause, Intel |

Nur als Beschreibung der Hardware gelesen, kein Code übernommen: Intels Anleitungen zu AES-NI und den SHA-Befehlen (`krypto-ni`), Linux `ivpu` (GPL-2.0; NPU), `iwlwifi`/`iwlmld`
(GPL-2.0 oder BSD-3-Clause; WLAN), `btintel` und die Treiber der USB-Netzkarten (GPL-2.0), der USB4-Treiber (GPL-2.0).
Die Kopfzeilen der Crates sagen das je Datei. `drivers/kernel/dl3` (GPL-2.0-only) ist nicht im ausgelieferten Kern.
Diese Datei geht mit den Lizenztexten ins Abbild (`/usr/share/ultar/lizenzen/teile/`).

Redox-Vorlage: https://gitlab.redox-os.org/redox-os/drivers (Spiegel github.com/redox-os/drivers), Stand Commit
20ffe4d7f4a85b7cc1f59495d7e6e355fed4cb06 (29.11.2025).

## Lizenz der Redox-Treiber

```
MIT License

Copyright (c) 2017 Redox OS

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Lizenz der Intel-Dateien aus Linux und Mesa (MIT)

```
Copyright © Intel Corporation

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice (including the next
paragraph) shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS
IN THE SOFTWARE.
```

## Lizenz der Intel-Datei aus FreeBSD (BSD-3-Clause)

```
Copyright (c) Intel Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
   this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

3. Neither the name of the Intel Corporation nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.
```
