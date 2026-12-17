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

Vorlage: https://gitlab.redox-os.org/redox-os/drivers (Spiegel github.com/redox-os/drivers), Stand Commit
20ffe4d7f4a85b7cc1f59495d7e6e355fed4cb06 (29.11.2025). Kein Code aus Linux (GPL).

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
