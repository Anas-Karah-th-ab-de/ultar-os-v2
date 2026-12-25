# IOMMU (Intel VT-d, AMD-Vi) – DMA-Schutz im Ultar-Kern

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 17.12.2026 (AMD-Vi: Abschnitt „AMD-Vi“, Zweig `claude/project-thread-mnz37q`; ohne VT-d, Fehlersturm je Zeit, Quarantäne-Grenze: Zweig `offen/phase4-dma`; Warteschlange, Unterbrechungs-Umleitung, verirrte Vektoren: Zweig `offen/phase4-qi`; übrige Abschnitte 06.12.2026, `main` 8faa4d00) · Beleg: Gerät für V1 (05.12.2026: `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB); QEMU für V1c und V2 (05.12.2026), V2b und V3 (06.12.2026, `tools/kern-test/iommu-fehler.sh`); V2b und V3 am Gerät nicht belegt

## Zweck

Ohne IOMMU darf jedes Gerät per Bus-Master in **jeden** physischen Speicher schreiben – der klassische Angriff
eines bösartigen oder fehlerhaften Geräts, auch über Modem-/Chip-Firmware (Sicherheitsziel des Projekts: kein
Datenverkehr am System vorbei). VT-d übersetzt jede Geräte-Adresse über Seitentabellen; was dort nicht abgebildet
ist, löst einen Fehler aus statt eines Zugriffs. Der Kern schaltet VT-d in `main.rs` nach `pci::scan` und vor
`bind_all` ein, also bevor ein Treiber mit DMA beginnt.

## Aufbau

Code: `kernel/ultar-kern/src/iommu.rs` (Hardware, Einschalten, Zustand), `iommu/dmar.rs` (DMAR-Tabelle lesen:
Einheiten, Geräte-Scopes, RMRR mit ihren Geräte-Scopes, zuständige Einheit), `iommu/domains.rs` (Tabellen und Domänen
bauen und prüfen), `iommu/tables.rs` (zweite Ebene, Wurzel- und Kontexttabellen im Speicher), `iommu/dma.rs`
(`dma_alloc`/`dma_free`, `dma_map`/`dma_unmap`, Invalidierung, Quarantäne, Bus-Master-Stopp, `/proc/ultar/iommu`), `iommu/fault.rs`
(Fehler-Unterbrechung, Fehlerspeicher, Fehlersturm); ACPI-Tabellen findet
`kernel/ultar-kern/src/acpi.rs`. Die Rechnung als reine, host-getestete Funktionen in `drivers/kernel/iommu` (Crate
`ultar-iommu`: `normalize`, `Pages`, `context_entry`, `domains_supported`, `device_domain`, `outcome`; `table`:
Seiten ein- und austragen und die Tabelle ablaufen über den Trait `Memory`; `space`: Seiten einer Domäne mit Zahl
ihrer Nutzer, `runs_of` fasst Seitenlisten zu Läufen zusammen; `inval`: Befehlswörter der Invalidierung, Auswertung
von Abschluss und tatsächlicher Granularität, Quarantäne unbestätigt ausgetragener Puffer; `fault`: Fehlerdatensätze
lesen, Ring für den Handler, Zähler je Gerät mit Fehlersturm-Grenze).

- **DMAR** (ACPI): nennt die Remapping-Einheiten (DRHD) mit Registerbasis (`units`, ohne feste Obergrenze – die
  Länge der Tabelle begrenzt sie). Die erste CAP bestimmt die Adressbreite (SAGAW: Bit 9 = 39 Bit/3 Ebenen, Bit 10 =
  48 Bit/4 Ebenen), die kleinste CAP.ND aller Einheiten die Zahl der Domain-IDs. Eingeschaltet werden höchstens
  64 Einheiten (`MAX_UNITS`); nennt die DMAR mehr, bleiben die übrigen aus, ihre Geräte ohne Treiber, und der
  Zustand ist `Partial`, nie `Complete` (`ultar_iommu::outcome`: „vollständig“ nur, wenn jede genannte Einheit
  übersetzt; keine eingeschaltet → `Failed`).
- **Geschützter Speicher** (`dma_ranges`; bis 06.12.2026 zusätzlich als Tabelle mit dem ganzen RAM `FULL` gebaut –
  entfernt, kein Gerät bekommt sie mehr): die Arbeitsspeicher-Bereiche der Firmware-Karte (`ram_regions`: Typen 1–7, 9, 10;
  keine Löcher, kein reservierter Speicher, kein MMIO) und die reservierten Bereiche, die die Firmware für ihre
  Geräte nennt (RMRR der DMAR-Tabelle, `reserved_regions`, ohne feste Obergrenze) – sie bleiben 1:1 erreichbar, wie
  es die VT-d-Spezifikation verlangt. Beide zusammen werden auf ganze 4-KiB-Seiten gebracht, sortiert,
  zusammengelegt und an der Grenze der Tabelle abgeschnitten (`normalize`); danach deckt `Pages` jeden Bereich
  **genau** ab: 2-MiB-Großseiten (Ebene 2, PS-Bit) nur für 2-MiB-Blöcke, die ganz im Bereich liegen, sonst
  4-KiB-Seiten (Ebene 1). Ein Loch, MMIO oder reservierter Speicher im selben 2-MiB-Block wie RAM bleibt
  unabgebildet (bis 05.12.2026 rundete `build_slpt` jeden Bereich auf 2-MiB-Grenzen aus und bildete solche Stellen
  mit ab – Befund eines externen Audits).
- **Selbstprüfung der Tabellen** (`check_edges`, `translates`): vor dem Einschalten läuft der Kern jede gebaute
  Tabelle ab – erstes und letztes Byte jedes Bereichs müssen übersetzt werden, das Byte davor und danach nicht;
  sonst bleibt alles gesperrt (`[iommu] table check …`).
- **Geräte-Scopes** (`scopes`, `owner`): je DRHD die PCI-Endpunkte (Typ 1) und Brücken-Hierarchien (Typ 2,
  Busbereich aus der Brücke gelesen) sowie das Flag INCLUDE_PCI_ALL; ein Gerät gehört zur Einheit, die es nennt,
  sonst zur INCLUDE_PCI_ALL-Einheit.
- **Domäne je Gerät** (`Domain`, `DOMAINS`, `build_root`, `domains::build`): jedes Gerät des PCI-Scans
  (`init(…, devs)`) bekommt eine eigene Domain-ID (2, 3, … in Scan-Reihenfolge, `device_domain`; reicht CAP.ND
  nicht, bleibt das Gerät in der gemeinsamen Domäne) und eine eigene zweite Ebene; sein Kontexteintrag (TT=00, nur
  zweite Ebene) trägt beides. Busse mit solchen Geräten haben eine eigene Kontexttabelle. Beim Start bildet die
  Tabelle eines Geräts **nur die RMRR-Bereiche ab, deren Geräte-Scope dieses Gerät nennt** (Endpunkt oder Brücke
  davor) – keinen RAM. **Jede andere** Bus/Gerät/Funktion (später eingesteckte Geräte, DMA-Aliasse, leere
  Steckplätze) zeigt auf die gemeinsame Domäne 1, die nur alle RMRR-Bereiche abbildet. `domain_of` nennt die Domäne
  eines Geräts; `report` schreibt sie zu jedem aufgezeichneten DMA-Fehler.
- **DMA-Puffer je Gerät** (`iommu/dma.rs`): `dma_alloc(DmaDev::of(d), n)` teilt `n` genullte Seiten zu
  (`mem::alloc_pages`) und trägt sie 1:1 (IOVA = phys) als 4-KiB-Seiten in die Tabelle der Gerätedomäne ein
  (`ultar_iommu::table::map_run`; fehlt Tabellenspeicher, wird zurückgenommen und `None` geliefert); bei CAP.CM
  (Caching-Mode, z. B. QEMU) folgt eine IOTLB-Leerung der Domäne. `dma_free(addr, n)` sucht den Puffer in der
  Liste der Zuteilungen (falscher Zeiger oder Länge: Zeile im Protokoll, Speicher bleibt belegt), trägt seine
  Seiten aus, leert die IOTLB der Domäne auf jeder eingeschalteten Einheit (domänenselektiv, IIRG=10, mit
  Drain-Bits, wo CAP.DRD/DWD es anbieten; vorher Write-Buffer-Flush bei CAP.RWBF) und gibt den Speicher **nur
  frei, wenn jede Einheit die Leerung bestätigt** (siehe „Invalidierung fail-closed“). Eine Seite mit mehreren Nutzern (RMRR, Puffer in derselben Seite) bleibt, bis der letzte geht
  (`ultar_iommu::space::Space`). Tabellenwrites gehen bei Einheiten ohne kohärenten Tabellenzugriff (ECAP.C=0)
  mit `clflush` in den Speicher. Änderungen laufen mit gesperrten Unterbrechungen unter der Sperre `DOMAINS`.
  Ohne VT-d ist `dma_alloc` gleich `mem::alloc_pages`.
- **Fremder Speicher** (`dma_map`/`dma_unmap`): Speicher, den nicht der Treiber zuteilt (Programmpuffer, die die
  GPU über ihre PPGTT oder die NPU über `/dev/accel` erreichen soll), trägt der Treiber vor dem Binden als Läufe
  (`runs_of`) in die Domäne seines Geräts ein und nach dem Lösen wieder aus – ein Lauf, eine Leerung. Bestätigt
  eine Einheit das Austragen nicht, schaltet `stop_device` den Bus-Master des Geräts ab (PCI-Befehlsregister Bit 2):
  der Speicher gehört dem Programm und kann nicht zurückgehalten werden, also darf das Gerät ihn nicht mehr
  erreichen. Nutzer: intel-display (`vm_map`/`vm_unmap`/`vm_free` der GPU), `svcdev/accel.rs` (NPU-Puffer je
  Programm, beim Schließen ausgetragen).
- **Invalidierung fail-closed** (`inval`, `dma::invalidate_iotlb`, beim Einschalten `iommu::enable_unit`): jede Leerung
  (Write-Buffer, Kontext-Zwischenspeicher, IOTLB) wartet auf das Ende (ICC/IVT = 0) **und** prüft die tatsächlich
  ausgeführte Granularität (CCMD.CAIG, IOTLB.IAIG; 00 = Auftrag nicht ausgeführt). Zeitüberschreitung oder 00
  gilt als unbestätigt: `dma_free` legt den Puffer in die Quarantäne (`QUARANTINE`) statt ihn freizugeben; erst
  eine spätere **bestätigte** Leerung derselben Domäne gibt ihn frei. Zähler in `/proc/ultar/iommu`
  („invalidierung unbestaetigt“, „zurueckgehalten (nicht freigegeben)“, „dma gestoppt (bus-master aus)“).
  `enable_unit` schaltet eine Einheit nicht ein, deren globale Leerung oder Write-Buffer-Flush unbestätigt bleibt.
  Selbsttest in der Konsole: `iommu quarantaene` (erzwingt eine unbestätigte Leerung für einen Puffer und prüft,
  dass er gehalten und nach einer bestätigten Leerung freigegeben wird). Grund: Befund der externen Prüfung vom
  06.12.2026 (`wait_clear` meldete eine Zeitüberschreitung nur, `dma_free` gab trotzdem frei – Gerät hätte über
  einen alten IOTLB-Eintrag in neu vergebenen Speicher schreiben können).
- **Kein ganzer RAM für ein Gerät** (06.12.2026): die Übergangsliste (`dma::UEBERGANG`) und die Tabelle `FULL` sind
  entfernt – gen-iwl, intel-display (mit GT, PPGTT, userptr), nvidia-display, intel-npu und usb4 nutzen
  `dma_alloc`/`dma_free` bzw. `dma_map`/`dma_unmap` mit ihrem Gerät. `iommu::attach` (vor jedem `probe`,
  `devices::probe_with_slots`) merkt nur noch den Treiber der Domäne. Startprotokoll: `device domains map only their
  DMA buffers (dma_alloc, dma_map) and their RMRR; no device gets the whole RAM`; `/proc/ultar/iommu` und Konsole
  `iommu`: `ganzer ram fuer ein geraet: nie (…)`, je Domäne `eigene puffer + rmrr, N seiten`. Ein `dma_unmap` von
  Seiten, die nicht eingetragen sind (Buchführung des Treibers stimmt nicht), schaltet den Bus-Master des Geräts ab.
  Die Regel `dma` in `ultar-check` lässt keinen Aufruf des Seitenallokators in Treibern zu
  (`integration/treiber-sicherheit.md`).
- **Geschützte Bereiche der Firmware** (`pmr_off`, Register PMEN): werden abgeschaltet, wenn die Firmware sie
  eingeschaltet hinterlassen hat; bestätigt die Einheit das Abschalten nicht (Zeitüberschreitung), gilt sie als
  nicht eingeschaltet.
- **Fail-closed** (`State`, `dma_blocked`): „Schutz an“ (`active`) nur, wenn **jede** Einheit übersetzt. Hat die
  Maschine VT-d, bekommt ein Gerät in `driver::bind_all` keinen Treiber, wenn seine Einheit nicht eingeschaltet
  ist, keine Einheit es abdeckt oder die Tabellen nicht gebaut werden konnten (`[treiber] … GESPERRT`). Ein
  gesperrtes Gerät verliert zusätzlich das Bus-Mastering, das die Firmware eingeschaltet gelassen hat
  (`quiet_locked`; ausgenommen Host-Brücken und Anzeige-Controller, deren Firmware-Bildausgabe das Startbild zeigt).
  Ein Binden über `/sys/bus/pci/drivers/<treiber>/bind` prüft dieselbe Sperre (`-EPERM`).
- **Ohne VT-d** (seit 10.12.2026, Plan 4.1, Befund K-01; Entscheidung in `ultar_iommu::policy`): ohne DMAR/Einheit
  bindet auf **echter Hardware** kein PCI-Treiber (fail-closed, `[treiber] … GESPERRT: no VT-d on this machine`);
  in einer **virtuellen Maschine** (CPUID 1, ECX Bit 31) binden die Treiber – dort sieht der Hypervisor ohnehin den
  ganzen Speicher. Der Inhaber entscheidet bewusst über die Datei `\ultar\dma-schutz` auf der Startpartition
  (gelesen in der Firmware-Phase, vor jedem Treiber): `ohne-vtd-erlauben` → auch echte Hardware ohne VT-d bindet
  (ungeschützt); `streng` → auch eine VM ohne VT-d bleibt gesperrt; fehlt die Datei oder steht etwas anderes darin,
  gilt die Vorgabe. Mit VT-d hat die Datei keine Wirkung. `sicherheit`: `keine (kein vt-d) - dma-geraete gesperrt`,
  `keine (virtuelle maschine ohne vt-d) - treiber erlaubt` oder `keine (kein vt-d) - vom inhaber erlaubt, geraete
  ungeschuetzt`. **AMD** (Plan 4.3, seit 17.12.2026): ohne DMAR, aber mit ACPI IVRS treibt der Kern die AMD-IOMMU
  (Abschnitt „AMD-Vi“) mit denselben Regeln; nur eine IVRS ohne Einheit des Segments 0 zählt als „ohne VT-d“
  (`keine (ivrs ohne einheit) …`). Vorher (10.12.–17.12.) war jeder AMD-Rechner gesperrt.
- **Einschalten** (`enable_unit`): RTADDR setzen → GCMD.SRTP (warten auf GSTS.RTPS), Kontext- und
  IOTLB-Zwischenspeicher global leeren, GCMD.TE (warten auf GSTS.TES). GCMD wird immer mit den dauerhaften Bits
  aus GSTS geschrieben (`ultar_iommu::gcmd`; vorher hätte das Leeren des Schreibpuffers TE gelöscht).
- **Invalidierung über die Warteschlange** (seit 10.12.2026, `iommu/qi.rs`, `ultar_iommu::qi`): bietet die
  Einheit ECAP.QI, bekommt sie eine Seite mit 256 Deskriptoren (IQA, IQT, GCMD.QIE) und eine Statusseite; jede
  Leerung (Kontext global, IOTLB global/je Domäne, Unterbrechungseinträge) endet mit einem Warte-Deskriptor,
  dessen Status-Schreiben sie bestätigt (sonst Zeitüberschreitung oder FSTS.IQE/ICE/ITE → unbestätigt,
  fail-closed wie bisher). Ohne QI bleiben CCMD/IOTLB-Register. **Ab VT-d-Version 6 gibt es keine
  registerbasierte Invalidierung** (VT-d-Spezifikation 3.3, Abschnitt 6.5); der Beelink meldet 7.0 – deshalb
  bestätigte CCMD dort nie (Hardware-Prüfung 10.12.2026, PR #68). Eine Einheit ab Version 6 ohne QI bleibt aus.
- **Unterbrechungs-Umleitung** (seit 10.12.2026, Plan 4.2, Befund K-02; `iommu/ir.rs`, `ultar_iommu::irte`):
  wenn jede eingeschaltete Einheit ECAP.IR hat und über die Warteschlange leert, bekommen alle dieselbe Tabelle
  (256 Einträge, IRTA, GCMD.SIRTP, Leerung der Eintrags-Zwischenspeicher), dann GCMD.IRE mit **CFI aus**:
  Nachrichten im alten Format werden blockiert. `msi::message` schreibt je vergebenem Vektor einen Eintrag
  (Griff = Vektor, Ziel-Kern, Quelle = Requester-ID des Geräts, SVT 01) und programmiert die umleitbare
  Adresse (Daten 0); `msi::free` nimmt ihn zurück. Ein Gerät kann damit nur die eigenen Einträge auslösen;
  fremde Griffe, leere Einträge und das alte Format zeichnet die Einheit als Fehler auf (Gründe 0x20–0x26,
  im Protokoll „interrupt message blocked: …“). Der Kern treibt keine IOAPIC-Leitung (INTx wird abgefragt).
  Kann eine Einheit es nicht, bleibt die Umleitung überall aus; `sicherheit` und `iommu` zeigen
  `unterbrechungs-umleitung an (fremde vektoren und altes format gesperrt)` oder `aus`.
- **Verirrte Vektoren** (seit 10.12.2026): jeder Vektor 32–255 hat ein IDT-Tor; ein Vektor ohne Aufgabe (auch 0x80
  als Unterbrechung) wird quittiert und gezählt (`iommu`: `verirrte unterbrechungen: N`) statt den Kern mit einer
  Schutzverletzung anzuhalten – vorher hielt eine einzige erzwungene Nachricht ohne Umleitung den Kern an.
- **Fehler** (`iommu/fault.rs`, V3): nach dem Einschalten bekommt jede Einheit einen eigenen MSI-Vektor
  (FEDATA/FEADDR, FECTL.IM = 0; Protokoll `[iommu] fault events: vector 0x90 on N unit(s)`). Der Handler liest nur
  die Fehlerdatensätze (FRCD: Quelle, Adresse, Grund, Schreiben/Lesen), löscht sie und FSTS und legt sie in einen
  festen Ring (32; nichts wird im Handler zugeteilt, kein PCI-Zugriff); ausgewertet wird im Leerlauf von Kern 0
  (`iommu::idle`), bei `report` und bei jeder Ausgabe. Je Gerät stehen die ersten 8 Fehler im Protokoll
  (`[iommu] fault N: device bb:dd.f (domain d) address … reason … write - blocked`); 32 Fehler eines Geräts
  **innerhalb einer Sekunde** („Fehlersturm“, seit 10.12.2026 je Zeitfenster statt insgesamt, Plan 4.5) schalten
  über `stop_device` seinen Bus-Master ab. Einzeln gezählt werden höchstens 256 Requester-IDs, weitere teilen sich
  einen Eintrag (gefälschte IDs lassen die Tabelle nicht wachsen). Mehr als 256 Fehlerereignisse aller Einheiten
  in einer Sekunde maskieren das Ereignis (FECTL.IM) bis zum Ende des Fensters; die Einheiten zeichnen weiter auf,
  der Leerlauf fragt ab (`fault event flood …`). Ohne freien Vektor wird abgefragt. `/proc/ultar/iommu` und
  `iommu`: `dma-fehler: N (verloren L, ohne eigene zaehlung U, fluten F); meldung: unterbrechung 0x90, K mal`;
  `sicherheit` zeigt
  „DMA-Fehler gemeldet“, sobald einer gezählt wurde.

Quelle: Intel® Virtualization Technology for Directed I/O, Architecture Specification (öffentlich): Kapitel
Root/Context-Entry, Second-Level Translation, Register (CAP/ECAP/GCMD/GSTS/RTADDR/CCMD/IOTLB).

### AMD-Vi

Seit 17.12.2026 (Plan 4.3, Befund K-01). Code: `kernel/ultar-kern/src/iommu/amd.rs` (Einschalten, Zustand,
`/proc/ultar/iommu`), `iommu/amd/build.rs` (Domänen, Gerätetabelle), `iommu/amd/unit.rs` (Register, Befehlspuffer,
Ereignisprotokoll), `iommu/amd/irq.rs` (Unterbrechungstabellen); host-getestete Formate in `ultar_iommu::amd`
(IVRS, Gerätetabelleneintrag, Befehle, IRTE, Ereignisse). Die Seitentabellen teilen sich VT-d und AMD-Vi
(`ultar_iommu::table`, `Format::AmdVi`: Ebene im Eintrag, leerer Eintrag `1 << 9` statt 0, damit die Einheit einen
Zugriff als Fehler meldet).

- **Erkennung**: ohne DMAR, mit IVRS. Je Basisadresse gilt der IVHD mit dem höchsten Typ (0x10/0x11/0x40);
  Geräteeinträge samt Bereichen und Aliasen, IOAPIC-Sondereinträge, IVMD (Unity/Ausschluss). Nur Segment 0.
- **Domänen** wie bei VT-d: jedes Gerät des PCI-Scans eine eigene Domäne mit eigener Tabelle (4 Ebenen, keine
  ganze RAM-Abbildung); alle übrigen Anforderer-IDs (Brücken, IOAPIC, HPET, Aliase ohne Scan-Gerät) die gemeinsame
  Domäne 1 nur mit den Unity-Bereichen der IVRS – nie ein Eintrag mit V=0 (Durchreichen). Teilen sich zwei
  Scan-Geräte eine Alias-ID, bleiben sie gesperrt. Der Ausschlussbereich der Firmware wird gelöscht.
- **Einschalten** (`unit::take_over`): Einheit aus, Gerätetabelle (2 MiB), Befehlspuffer (256 Einträge),
  Ereignisprotokoll (4096 Einträge), dann IommuEn mit Befehls- und Ereignispuffer in einem Schreibvorgang,
  sofort INVALIDATE_ALL (oder je Gerät DTE+IRT und je Domäne), jede Befehlsfolge mit COMPLETION_WAIT bestätigt.
  `dma_free`/`dma_unmap` invalidieren je Domäne über den Befehlspuffer; unbestätigt → Quarantäne wie bei VT-d.
- **Unterbrechungen**: Umleitung nur, wenn jede IVHD einen IOAPIC nennt. Jedes Scan-Gerät bekommt eine Tabelle
  mit 256 Einträgen (Index = Vektor), Einträge nur für zugeteilte Vektoren; alle anderen Anforderer: IntCtl
  „abort“. `sicherheit`: `unterbrechungs-umleitung an (amd-vi: tabelle je geraet, fremde vektoren gesperrt)`.
- **Fehler**: MSI der Einheit selbst → Ereignisprotokoll → `[iommu] fault …` wie bei VT-d. Fail-closed: kann eine
  Einheit nicht einschalten, bleiben ihre Geräte gesperrt (`teilweise`/`fehlgeschlagen`).
- **Treiberprozesse**: `iommu::isolates` + `ir::active` gelten unverändert – die Regel „Prozess nur wenn
  abgeschottet“ greift damit auch auf AMD.
- **Beleg** (17.12.2026, QEMU 8.2.2 TCG, `-device amd-iommu,intremap=on`): `tools/kern-test/amd-vi.sh` →
  `AMD-VI: ALLES OK` (18 Prüfungen: `AMD-Vi: 1/1 unit(s) on`, Umleitung an, kerntest, geraetetest mit Abbau über die
  IOMMU, quarantaene, probe „fremde seite unberuehrt“, grenze, fehlertest, `sicherheit` `an (amd-vi)`, CPU ohne
  Hypervisor-Bit nichts gesperrt); `IOMMU=amd bash tools/kern-test/pci-griff.sh` → `PCI-GRIFF: ALLES OK`
  (ultar-zufallsquelle als Prozess, geweckt durch die MSI-X des Geräts über seine eigene Tabelle). Host-Tests 84.
  VT-d unverändert: `iommu-fehler.sh`, `pci-griff.sh` am selben Tag grün. CI/KVM und Gerät: nicht belegt.
- **Grenzen von QEMU 8.2** (Ubuntu 24.04, auch CI), am Quelltext geprüft: das Ereignisprotokoll wird nie
  beschrieben (`amdvi_test_mask` liefert `reg | val`; behoben nach QEMU 10.0), daher erscheint bei `iommu probe`
  keine Fehlerzeile; Schreibzugriffe eines Geräts per DMA in das Unterbrechungsfenster ordnet QEMU der ID 0xa0
  (IOAPIC) zu – `iommu umleitung eigen/fremd` ist auf AMD in QEMU nicht aussagekräftig; nur echte MSI/MSI-X
  tragen die richtige Anforderer-ID (pci-griff.sh). QEMU behandelt Bit 8 der Domänen-ID als reserviert.

## Verhalten und Grenzen

| Stufe | Inhalt | Stand |
|---|---|---|
| V1 | DMAR lesen, jede Remapping-Einheit einschalten; eine gemeinsame zweite Übersetzungsebene bildet nur den RAM der Firmware-Karte (und die RMRR-Bereiche) 1:1 ab, sonst nichts; Standard-Domäne für alle Bus/Gerät/Funktion | gebaut; QEMU und Gerät |
| V1b | Fail-closed (Audit 05.12.2026): Geräte-Scopes, Zuordnung Gerät → Einheit, Treiber nur hinter eingeschalteter Einheit, „an“ nur bei allen Einheiten, PMR-Zeitüberschreitung als Fehler, RAM-Bereiche statt `[0, RAM-Spitze)` | gebaut; QEMU (05.12.2026: 8 Scopes, alle Geräte gebunden, DHCP); am Gerät noch zu bestätigen |
| V1c | Audit 05.12.2026: 4-KiB-Seiten an unausgerichteten Rändern statt aufgerundeter 2-MiB-Seiten; eigene Domain-ID und eigene zweite Ebene je Gerät des Scans (gemeinsame Domäne 1 für den Rest); keine Obergrenze von 8 Einheiten mehr (höchstens 64 eingeschaltet, darüber `Partial`); RMRR ohne Obergrenze; Selbstprüfung der Tabellenränder | gebaut; Linux (15 Tests `ultar-iommu`); QEMU (05.12.2026, s. Prüfung); am Gerät noch zu bestätigen |
| V2 | eine eigene Domäne je Gerät mit **nur seinen** DMA-Puffern (statt des ganzen RAM) | gebaut 05.12.2026 (`dma_alloc`/`dma_free`); umgestellt: virtio (blk, net, rng, gpu), nvme, gen-ahci, gen-intel-eth, gen-ixgbe, vmxnet3, gen-hda, gen-xhci mit allen USB-Klassentreibern; QEMU (s. Prüfung); Übergangsliste (ganzer RAM) noch gen-iwl, intel-display, nvidia-display, intel-npu, usb4 (OFFEN-PLAN 7.12) |
| V2b | Übergangsliste leer (gen-iwl, intel-display, nvidia-display, intel-npu, usb4 umgestellt; fremder Speicher über `dma_map`/`dma_unmap`); Invalidierung fail-closed mit Quarantäne und Bus-Master-Stopp | gebaut 06.12.2026; Linux (40 Tests `ultar-iommu`, 142 `intel-gt`); QEMU (06.12.2026, s. Prüfung; die fünf Treiber haben dort kein Modell); am Gerät nicht belegt (Testplan `docs/TREIBER-STAND.md` B14) |
| V3 | Fehler-Unterbrechung (FECTL/Fault-Event) statt Abfrage; Fehlersturm → Bus-Master aus; `dma_unmap` nicht eingetragener Seiten → Bus-Master aus; Tabelle `FULL` entfernt | gebaut 06.12.2026; Linux (45 Tests `ultar-iommu`); QEMU (06.12.2026, `iommu-fehler.sh` in `ci.sh`); am Gerät nicht belegt |
| V4 | Prüfung auf echter Hardware (Beelink, 2 Einheiten) | am Gerät belegt (05.12.2026) |

* Seit V2b erreicht jedes Gerät mit Treiber nur seine eigenen DMA-Puffer, den ihm ausdrücklich eingetragenen
  fremden Speicher und seine RMRR-Bereiche: nicht den Kernspeicher, nicht die Puffer anderer Geräte.
* Grafik: Bildspeicher im Stolen Memory (GGTT-Einträge mit Bit 1 „Gerätespeicher“) enthalten Versätze, keine
  RAM-Adressen; `gt_userptr` deutet sie nicht mehr als RAM-Seiten (sonst wäre unbeteiligter RAM eingetragen
  worden).
* Quarantäne: unbestätigt ausgetragene Puffer bleiben belegt, bis eine bestätigte Leerung ihrer Domäne kommt.
  Höchstens 4096 Seiten (16 MiB, `inval::HELD_LIMIT_PAGES`, seit 10.12.2026): wer darüber kommt, verliert den
  Bus-Master (zurückgelesen), danach gehen die Puffer seiner Domäne an die Speicherverwaltung zurück
  (`quarantine over its limit …`); Puffer der gemeinsamen Domäne 1 bleiben gehalten, weil andere Geräte sie
  erreichen. Ein Gerät mit abgeschaltetem Bus-Master bleibt bis zum Neustart ohne DMA – mit einer Ausnahme seit
  HW-11 (19.12.2026, `iommu/stopp.rs`, `ultar_iommu::stop`): jeder Stopp hat einen Grund (Fehlersturm, unbestätigte
  Invalidierung, hängendes Gerät); nur ein **Fehlersturm** eines Geräts am Gerätegriff wird aufgehoben, wenn der
  Abbau des Griffs das Gerät vollständig zurückgesetzt hat (FLR oder PM-Reset, Gerät antwortet wieder) und von
  seiner Domäne nichts in der Quarantäne liegt. Bis dahin bekommt sein Treiberprozess `EIO`
  (`integration/pci-griff.md`); ein hängendes Gerät behält seine Puffer für immer in seiner Domäne.
* Der xHCI ist **ein** Gerät: alle USB-Geräte dahinter (Tastatur, Platte, Netz, Ton, Kamera, Bluetooth, Dock)
  teilen seine Domäne; USB-Geräte sind untereinander nicht getrennt (das geht nur über den Controller).
* Domäne 1 (Requester-IDs ohne eigene Domäne) bildet keinen RAM mehr ab. Ein Gerät, das DMA unter einer
  Alias-Kennung schickt (hinter einer PCIe-PCI-Brücke, Geräte mit DMA-Alias-Eigenheit), fällt damit auf; auf dem
  Beelink und in QEMU kommt das nicht vor, auf anderer Hardware ist es zu prüfen. Ein Gerät ohne eigene
  Domain-ID (CAP.ND erschöpft) bekommt seine Puffer in Domäne 1 eingetragen.
* Freigegebene Puffer hinterlassen leere Zwischentabellen (werden vom nächsten Puffer daneben wiederverwendet).
* virtio: der Treiber nimmt VIRTIO_F_ACCESS_PLATFORM an, wenn das Gerät es anbietet; ohne dieses Merkmal umgehen
  virtio-Geräte in QEMU die emulierte IOMMU (dort sagt ein QEMU-Lauf ohne `iommu_platform=on` über virtio nichts).
* virtio-gpu behält seinen Bildspeicher über Neustarts des Treibers (`KEPT`); er ist in der Domäne des ersten
  virtio-gpu-Geräts eingetragen (ein zweites virtio-gpu-Gerät bekäme ihn nicht).
* Speicher: je Gerät wenige Seiten für seine Puffer (in QEMU 4–130 Seiten Puffer je Gerät); keine Tabelle mit dem
  ganzen RAM mehr (seit 06.12.2026).
* Unterbrechungs-Umleitung: an, wenn jede Einheit IR und QI hat (s. oben). QEMU prüft weder die Quelle (virtio
  schreibt ohne Requester-ID) noch CFI (Nachrichten im alten Format kommen durch); belegt sind dort nur „eigener
  Eintrag kommt an“ und „leerer Eintrag blockiert“. Quellprüfung und Sperre des alten Formats sind am Gerät zu
  belegen. Geräte hinter einer PCIe-PCI-Brücke senden unter der Kennung der Brücke – ihre Nachrichten würden
  blockiert (wie bei DMA-Aliassen; auf dem Beelink und in QEMU nicht vorhanden).
* Der Fehlerspeicher fasst 32 Einträge zwischen zwei Auswertungen; was darüber hinaus kommt, zählt „verloren“
  (die Einheit selbst setzt dann FSTS.PFO). Ein Fehlersturm zählt je Gerät und je Sekunde (s. Fehler).
* Der Beelink nennt keine RMRR-Bereiche; die Behandlung ist dort ohne Wirkung.
* Über VFIO lässt sich die Stufe nicht prüfen (die Gast-VT-d lässt sich nicht über die echte DMAR schachteln).

## Prüfung

```bash
# QEMU mit emulierter IOMMU: Geräte müssen durch VT-d weiter funktionieren
qemu-system-x86_64 -machine q35 -device intel-iommu,intremap=off,caching-mode=on ... \
  -device virtio-blk-pci,... -device virtio-net-pci,... -serial file:log
grep iommu log   # [iommu] VT-d 1.0: 1/1 unit(s) on, DMA protection for RAM up to … MiB (…-level table)
grep DHCP  log   # Adresse geholt -> RX/TX-DMA läuft durch die IOMMU
```

* QEMU (28.11.2026, von Hand; kein Schritt in `tools/kern-test/ci.sh`): alle Geräte (virtio-blk, virtio-net)
  arbeiten durch die eingeschaltete IOMMU, DHCP holt eine Adresse, keine vIOMMU-Fehler.
* Host-Tests der Rechnung (05.12.2026, 15 bestanden; auch Schritt in `tools/kern-test/ci.sh`):
  `cargo test --manifest-path drivers/kernel/iommu/Cargo.toml` – ausgerichtete und unausgerichtete Ränder, Bereiche
  innerhalb eines 2-MiB-Blocks, ein Byte, leere Bereiche, angrenzende/überlappende/eine Seite getrennte Bereiche,
  Ende des Adressraums ohne Überlauf, Schnitt an der Tabellengrenze, Kontexteintrag mit Domain-ID, CAP.ND,
  Zustand bei mehr Einheiten als eingeschaltet.
* QEMU (05.12.2026, V1c, von Hand, TCG): `PREARGS="-device intel-iommu,intremap=off,caching-mode=on"
  QARGS="-device qemu-xhci -device usb-kbd -netdev user,id=n2 -device e1000,netdev=n2"
  python3 tools/kern-test/qtest.py out/ultar-kern-esp.img sicherheit /bin/kerntest` →
  `9 device domain(s), the rest in domain 1: 00:00.0=2 … 00:1f.3=10`, `table check: 110 range edges exact … 0x0..=0x9ffff
  0x100000..=0x3faecfff 0x3fb6d000..=0x3fffffff`, `1/1 unit(s) on`, alle 9 Geräte gebunden (virtio-blk, virtio-net,
  xHCI, e1000, AHCI …), DHCP, `fault status 0x0`, `dma-schutz (vt-d) an`, `kerntest` „ALLES OK“. Belegt damit: die
  Geräte arbeiten mit eigener Domain-ID und 4-KiB-Rändern; nicht belegt: ein Gerät, das außerhalb abgebildeten
  Speichers zugreift, und mehr als 8 bzw. 64 Einheiten (beides nur in der Rechnung getestet).
* Host-Tests (05.12.2026, V2, 29 bestanden): zusätzlich `table` (Puffer übersetzt, Nachbarn nicht; Austragen nimmt
  genau den Puffer; 2-MiB-Seite eines RMRR bleibt; fehlender Tabellenspeicher nimmt den Lauf zurück; Tabellen
  werden wiederverwendet) und `space` (erster Nutzer trägt ein, letzter aus; geteilte Seite; Puffer im RMRR;
  Lücken; doppelte Freigabe und falsche Länge ändern nichts; Ende des Adressraums; 50 Puffer in beliebiger
  Reihenfolge).
* QEMU (05.12.2026, V2, TCG, `PREARGS="-device intel-iommu,intremap=off,caching-mode=on"`):
  - Befehl wie V1c (`QARGS="-device qemu-xhci -device usb-kbd -netdev user,id=n2 -device e1000,netdev=n2"`,
    `sicherheit /bin/kerntest iommu`): alle Geräte gebunden, DHCP, `fault status 0x0`, `kerntest` „ALLES OK“,
    `iommu`: virtio-blk 20, virtio-net 15, gen-xhci 13, gen-intel-eth 130, gen-ahci 18 Seiten, Domäne 1 0 Seiten.
  - virtio durch die IOMMU (`DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on"`, ebenso `NIC=virtio-net-pci,…`
    und `-device virtio-rng-pci,…`): Platte, DHCP, `kerntest` ALLES OK, `fault status 0x0`; danach `iommu probe`
    (virtio-rng bekommt eine Kernseite außerhalb seiner Domäne): QEMU `vtd_iommu_translate: detected translation
    failure (dev=00:04:00, iova=0x3f1e0000)`, Kern `fault 0: device 00:04.0 (domain 6) address 0x3f1e0000 reason
    0x5 write`, Seite unberührt (`fremde seite unberuehrt (getrennt)`). Damit belegt: ein Gerät erreicht Speicher
    außerhalb seiner Puffer nicht.
  - NVMe als Startplatte (`DEV="nvme,serial=ultar1"`), AHCI-Platte (`ide-hd,bus=ide.0`, Lesen von Sektor 0),
    `NIC=vmxnet3`, `intel-hda` + `hda-duplex`, xHCI mit `usb-tablet` und `usb-net` (RNDIS): alle gebunden,
    DHCP über vmxnet3, `fault status 0x0`, `kerntest` ALLES OK. Ebenso `usb-hub` mit Tastatur dahinter
    und `usb-audio`, sowie `virtio-gpu-pci` (`iommu_platform=on`, Bildspeicher 2030 Seiten in seiner Domäne).
  - Freigabe: `usb-net` über den QEMU-Monitor abgezogen (`device_del`) → gen-xhci 28 → 19 Seiten, danach
    `device_add usb-kbd` → Tastatur angemeldet (25 Seiten), kein DMA-Fehler (`dma_free` mit Austragen und
    IOTLB-Leerung).
  - Übergangsweg: mit `gen-intel-eth` probeweise in der Liste (nur für den Lauf gebaut, nicht eingecheckt)
    `whole RAM - transition list`, `ganzer ram (uebergang)`, DHCP über e1000, `fault status 0x0` – Kontexteintrag
    umgeschrieben und invalidiert. (Ein erster Lauf mit e1000 als einziger Netzkarte bekam keine DHCP-Antwort –
    ebenso ein Vergleichslauf ohne IOMMU unter derselben Last; der Wiederholungslauf holte die Adresse.)
  - Ohne IOMMU (ohne `PREARGS`): unverändert, alle Geräte gebunden, DHCP, `kerntest` ALLES OK.
  - Nicht in QEMU prüfbar (kein Modell): gen-ixgbe (umgestellt, nur gebaut), USB-Kamera, Bluetooth, Dock
    (umgestellt über den xHCI, nur gebaut); die Treiber der Übergangsliste.
* Host-Tests (06.12.2026, V2b, 40 bestanden): zusätzlich `inval` (Befehlswörter, Abschluss, Granularität 00 als
  unbestätigt, Zeitüberschreitung, Quarantäne: unbestätigt ausgetragene Seiten werden nie erneut ausgegeben, erst
  nach bestätigter Leerung derselben Domäne), `runs_of` und `Space::segments`; `intel-gt` 142 (u. a.
  `PPGTT::mapped`), `intel-npu` 41, `usb4` 22.
* QEMU (06.12.2026, V2b, TCG, `PREARGS="-device intel-iommu,intremap=off,caching-mode=on"`, virtio mit
  `iommu_platform=on`, dazu nvme, AHCI, xHCI): `iommu` meldet Übergangsliste „keiner“, alle Geräte gebunden
  (virtio-blk 20, virtio-net 15, virtio-rng 4, xHCI 13, nvme 22, AHCI 18 Seiten), DHCP, `dma-schutz (vt-d) an`,
  `kerntest` ALLES OK; `iommu quarantaene` → `unbestaetigt -> gehalten, bestaetigt -> freigegeben (ok)`;
  `iommu probe` → `fault 0: device 00:04.0 … write`, fremde Seite unberührt. Ohne IOMMU (06.12.): alle Geräte
  gebunden, DHCP, `kerntest` ALLES OK, `iommu quarantaene` → `keine geraetedomaenen (vt-d aus)`. Nicht in QEMU prüfbar: die fünf
  umgestellten Treiber (kein Modell für Intel-Grafik/GuC, NPU, AX211, USB4, NVIDIA) – nur gebaut und
  host-getestet; eine echte Zeitüberschreitung der Hardware (nur erzwungen).
* Gerät (Beelink, 05.12.2026): `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB; das Gerät startet und
  arbeitet damit (`docs/TREIBER-STAND.md`).
* QEMU (06.12.2026, V3, TCG, `tools/kern-test/iommu-fehler.sh`, seither Schritt in `tools/kern-test/ci.sh`;
  `intel-iommu,intremap=off,caching-mode=on`, virtio blk/net/rng mit `iommu_platform=on`, dazu e1000):
  `[iommu] fault events: vector 0x90 on 1 unit(s)`, `no device gets the whole RAM`, `kerntest` ALLES OK;
  `geraetetest` löst und bindet die e1000 zweimal – ihre Domäne bleibt bei 130 Seiten, `dma-puffer: 24 (187 seiten)`
  vorher und nachher, kein `dma_free … kept` (Gegenprobe mit dem alten Abbau über `mem::free_run`: 24 → 32 Puffer,
  die Prüfung schlägt an);
  `iommu quarantaene` ok; `iommu probe` → `[iommu] fault 0: device 00:04.0 (domain 6) address 0x3f87d000 reason
  0x5 write - blocked`, `dma-fehler: 1 (verloren 0); meldung: unterbrechung 0x90, 1 mal`, fremde Seite unberührt;
  `iommu fehlertest` (unbestätigtes `dma_unmap` fremden Speichers) → `bus mastering off (command 0x407 -> 0x403)`,
  Zeile `iommu fehlertest: unbestaetigtes austragen -> fehler, bus-master aus (ok)`. Ergebnis
  `IOMMU-FEHLER: ALLES OK`; Protokoll `out/iommu-fehler.log` (in der CI bei einem Fehlschlag Artefakt des Jobs
  `kernel`). Host-Tests (06.12.2026): 45 (`fault`: Datensatz lesen, Ring mit Verlustzähler, Fehlersturm-Grenze).
  Nicht in QEMU geprüft: ein Fehlersturm (32 Fehler), eine echte (nicht erzwungene) Zeitüberschreitung.
* QEMU (10.12.2026, TCG, `iommu-fehler.sh`, Plan 4.1/4.5): `iommu grenze` → `quarantine over its limit (4096 pages):
  device 00:04.0 stopped, its held buffers released`, `iommu grenze: 4097 seiten unbestaetigt -> gehalten 0 seiten
  (vorher 0), bus-master aus (ok)`. Ohne `intel-iommu`, je ein Start: CPU ohne Hypervisor-Bit (`-cpu
  max,-hypervisor`, steht für echte Hardware) → alle Treiber `GESPERRT: no VT-d on this machine`, Bus-Master der
  Firmware aus (`command 0x7 -> 0x3`), `sicherheit` `keine (kein vt-d) - dma-geraete gesperrt`; dieselbe CPU mit
  `ohne-vtd-erlauben` → virtio-net gebunden, nichts gesperrt; VM ohne Datei → gebunden; VM mit `streng` →
  gesperrt. Ergebnis `IOMMU-FEHLER: ALLES OK`. Host-Tests (10.12.2026): 57 (`policy` 6, `fault` Sturm je Fenster,
  Tabellengrenze, Ereignisgrenze; `inval` Quarantäne-Grenze). Fehlersturm und Ereignisflut nur als Host-Test.
* QEMU (10.12.2026, TCG, `iommu-fehler.sh`, `intel-iommu,intremap=on,eim=off,caching-mode=on`, Maschine
  `q35,kernel-irqchip=split`): `unit … queued-invalidation`, `interrupt remapping on at 1 unit(s): 256 entries,
  compatibility format blocked`; alle bisherigen Prüfungen laufen über Warteschlange und Umleitung. Zwei weitere
  Starts: `iommu umleitung eigen` → `nachrichten 1, fehler 0 (ok)` (virtio-rng schreibt in das
  Unterbrechungsfenster, der Eintrag stellt zu); `iommu umleitung fremd` → `interrupt message blocked: entry not
  present (reason 0x22)`, `nachrichten 0, fehler 1 (grund 0x22) (ok)`; `iommu umleitung alt` → vom Emulator
  durchgelassen, der Kern läuft weiter (vorher: Schutzverletzung bei Vektor 0x5d). Die Daten dieser Nachricht sind
  die Bytes, die virtio-rng schreibt; mit dem Zufall des Wirts kam jede Zustellart heraus – INIT oder ein
  Ausnahmevektor setzt die Maschine zurück (CI unter KVM rot seit #72; unter TCG mit Datei aus
  `0x05`-Bytes nachgestellt: Neustart). Seit 10.12.2026 liest virtio-rng für diesen Start eine Datei aus
  `0x48`-Bytes: die Nachricht ist immer `0x48484848` (feste Zustellung, Vektor 0x48 ohne Besitzer) und muss als
  verirrte Unterbrechung ankommen (`nachrichten 0, fehler 0 (grund 0x0), verirrt 1`, TCG 10.12.2026). `IOMMU-FEHLER: ALLES OK`
  (31 Prüfungen). Host-Tests: 69 (`qi` 6, `gcmd` 1, `irte` 5). `kerntest`, `geraetetest`, `rechtetest` ohne
  IOMMU: ALLES OK. Am Gerät nicht belegt: Warteschlange (Beelink), Quellprüfung, Sperre des alten Formats.
  (Der frühere Start mit `-device amd-iommu` „nicht unterstützt, gesperrt“ ist seit 17.12.2026 durch
  `tools/kern-test/amd-vi.sh` ersetzt.)
* `/proc/ultar/sicherheit` (im Testkern auch der Befehl `sicherheit`) zeigt `dma-schutz (vt-d) an` (und „DMA-Fehler gemeldet“, sobald `iommu/fault.rs`
  einen Fehler gezählt hat),
  sonst `teilweise - geraete abgeschalteter einheiten gesperrt`, `fehlgeschlagen - dma-geraete gesperrt`,
  eine der drei Zeilen „keine (…)“ ohne VT-d (s. oben) oder `aus (ferntest noiommu)`.
* Fehlersuche am Gerät, wenn eine Einheit nicht einschaltet: Ferntest-Kern mit `noiommu` (nie im ausgelieferten Kern).

## Offen

- OFFEN-PLAN 7.12 – V1b, V1c, V2, V2b und V3 am Gerät belegen (Testplan `docs/TREIBER-STAND.md` B14).
- OFFEN-PLAN 7.18 – Fehlersturm in QEMU prüfen; Unterbrechungs-Umleitung (seit 10.12. gebaut) am Gerät belegen.
- Hardware-Prüfung (PR #68) – am Beelink belegen, dass die Einheiten über die Warteschlange einschalten.
- AMD-Vi am Gerät belegen (Ereignisprotokoll, Ausnahmen der IVRS, Interrupt-Tabelle je Gerät mit echter MSI/MSI-X,
  Einheiten mit mehreren IVHD); in QEMU nicht prüfbar (s. „AMD-Vi“). Kein AMD-Gerät im Projekt.
- OFFEN-PLAN 7.18 – Fehlersturm in QEMU prüfen.
- Am Beelink belegt (10.12.2026, Abbild 0.9.5 aus `main` 151e87c2, Normalstart, `STAND.md` 1.0): beide Einheiten
  `queued-invalidation`, `2/2 unit(s) on`, Unterbrechungs-Umleitung an, 0 Geräte gesperrt, `invalidierung unbestaetigt: 0`,
  `dma-puffer` nach Last und App-Starts unverändert (183/807 Seiten), `dma-fehler: 0`; vier Normalstarts hintereinander.
  Damit ist OFFEN-PLAN 7.19 erledigt.
- Plan 4.3 – AMD-Vi gebaut (17.12.2026), Beleg nur QEMU/TCG; Geräteprüfung offen (oben).
