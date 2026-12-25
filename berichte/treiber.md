# Bericht treiber (Welle 4) – laufend gepflegt, Zwischenstand 25.12.2026 01:30 UTC

Zweig `offen/w4-treiber` (Basis d4c4d61d8), gepusht bis 5468351e8; darin der Sammelzweig `offen/w4-zug` bis e4026edb4. **Am Gerät ist nichts gelaufen.**
`cargo fmt`, `ultar-check`, volle `ci.sh`: nicht gelaufen. L = Linux im Container, K = Kistentests (reine Logik), Q = QEMU (TCG im Container), V = QEMU/KVM auf server1. Prüfungen am gemischten Stand laufen gerade auf G1.

## 1. Punkte
| Nr | Stand | Satz |
|---|---|---|
| 7.27 falsche Domäne | fertig (V) | Eintrag eines Geräts wird vor jedem Binden, bei jedem DMA-Fehler und je Sekunde mit dem Geschriebenen verglichen und berichtigt; 12 Treiberklassen |
| 7.18 | fertig (Q, V teils), Läufe der letzten Fassung ausstehend | HDA und Netzkarten starten nach abgelaufener Frist neu; PCIe-Fehler (AER) führen zu Neustart oder Loslassen; Treiber ohne QEMU-Modell gegen Registerattrappen |
| 3.20 | fertig in Software; Rest: Gerät | Abmelden zur Laufzeit für Intel-Grafik, NPU, ixgbe/E610, WLAN, USB4; PCI-Hotplug mit Bussen, Fenstern, IOMMU; ACPI-Geräteliste. Gerät: `geraet-abmelden.sh` |
| 4.10 | fertig in Software; Rest: Gerät | PCIe hinter USB4 nur nach Ja zu genau diesem Gerät; Rückfrage im Systemdialog. Gerät: `geraet-usb4.sh` |
| 4.6 | fertig (Q), Wiederholung ausstehend | virtio-gpu: Unterbrechungen statt Warten, zweiter Schirm `/dev/fb1`, Neustart eines verstummten Geräts |
| 4.19 | gebaut (K, L), QEMU-Lauf ausstehend | YUY2 und NV12 im Kern, im Treiberprozess und in `camerad` |
| 8.4 | gebaut (L), QEMU-Lauf ausstehend | Lage der Karte (`PCM_POSITION`), Echo-Unterdrückung danach ausgerichtet; Filter vergaß bisher bei jeder Sprechpause alles |
| 4.15 | in Arbeit | Helligkeit über DDC/CI, Farben je Schirm im Compositor fertig (K, L); Anzeigedienst mit ICC, Nachtlicht und Bus-Aufrufen geschrieben, Prüfung läuft |
| 7.24/7.31 | gebaut (K, L), QEMU-Lauf ausstehend | Klassenschalter, Rückfall auf den Kerntreiber, init gibt Treiber nicht mehr für immer auf; Umstellweg und Intel-Grafik-Begründung folgen |
| 4.12 | offen (als Nächstes) | Ton/ELD, eDP, Cursor-Ebene, DMC/DC, Suspend/Resume, Display 9 |
| 4.13 | offen (danach) | Golden Context, GGTT-Rücklese-Messcode |

## 2. Je Punkt (Änderung · Commit · Prüfung · Gegenprobe)
**7.27** · f3ceb3a0c. `drivers/kernel/iommu` (99 Tests, K), `treiber-recovery.sh` Fall „domaene“, `iommu-fehler.sh`, `amd-vi.sh`.
- V (62c7caf97): `ART=domaene` alle 12 Klassen, `treiber-abbau.sh`, `platten-fehler.sh`, `iommu-fehler.sh`, `amd-vi.sh`, `xhci-kern.sh`: ALLES OK; Fall „toetet“ 12/12. Je 6 Neustarts, Speicher 0 bis +32 KiB.
- Gegenprobe (V): Vergleich ausgebaut → rot.
**7.18/3.20** · 67ad1488c, fc18f923b, 612a60de2, 34c0cc160, 11fce8751, 4e019692a, dc566a66e, a4940b5d3. Kisten `pcie` (31 Tests), `ixgbe` (14), `iwl-pcie` (13), `intel-npu` (48), `usb4` (33), `acpi` (15), Intel-Anzeige „leave“ (9), GT „halt“ (2): K, bestanden.
- `tools/kern-test/pci-hotplug.sh` (stecken, prozess, freigabe, fehler, stumm, ton): Q in Teilen ok; V 62c7caf97 drei FAIL (zwei alte Skriptfassung, eine Ping vor der Verbindung unter KVM; beides berichtigt) – Wiederholung läuft.
**4.10** · 83a84f91b, 2d4916255, 37fa3b707, 0810fdc04, e16f2ad8c, 62c7caf97. Q: Prüfteil „freigabe“ ALLES OK; L: `ultar-devd` 63 + 2 (echter Broker).
**4.6** · 32cd8171c, 730a1376d. Q `virtio-gpu.sh`: pci, vga, resize, schaden ok; zweiter Schirm: Bild und Programm ok, die Zustandszeile war ein Prüffehler (berichtigt, Wiederholung läuft).
**4.19** · 9340bf3e8, cf3c10daa. K `ultar-uvc` 9; L `ultar-camerad` 28, `ultar-usbtreiber` 32.
**8.4** · 0aac64cf6, ff6441ded, 2804f75b1, eabb2c03b. L: Zuordnung nach der Lage der Karte 67 dB Dämpfung bei langsamer Uhr (nach der Systemuhr −0,9 dB), 78 dB bei schneller, 79 dB nach 300 ms Stillstand; Sprechpausen 27/41/54 dB.
- Gegenprobe (L): altes Verwerfen in der Sprechpause → 0,0 dB, rot.
**7.24** · d04acfbf7. K `ringe` 31 (davon 5 neu). Skript `treiber-prozess.sh`.
**4.15** · 5d7ba77a5 (DDC/CI als geprüfte Logik, 185 Tests), 4e61f260f, cc546be69, 081cb66e1, 28ed0dafb.
- L: `ultar-surface`, `ultar-compositor`, `ultar-hal-gfx` am 25.12. 01:00 UTC: alle bestanden bis auf eine eigene, falsch angesetzte Prüfung (Umrechnung bei 1023 Stufen; berichtigt, Wiederholung läuft); die neue Datei `tests/picture.rs` lief noch nicht.

## 3. Neue Befunde
| Schwere | Befund | Stand |
|---|---|---|
| hoch (Anrufe) | Echofilter verwarf sein Gelerntes in jeder Sprechpause und lernte 3 s nichts | behoben (8.4) |
| hoch (Anrufe) | Zuordnung des Echos nach der Systemuhr lief bei 100 ppm Taktabweichung nach rund 20 min aus dem Fenster | behoben (8.4) |
| hoch | Firmware-Tunnel an USB4 umgingen die Freigabe | behoben (4.10) |
| mittel | E610/ixgbe schickten hinter kurzen Rahmen Reste älterer Rahmen auf die Leitung | behoben (363c76b11, 612a60de2) |
| mittel | WLAN-Kerntreiber verlor je Wiederanlauf seine DMA-Puffer | behoben (34c0cc160) |
| mittel | Gerät, dessen Treiberprozess fehlt, war weg; init gab Treiber nach zehn Abstürzen für immer auf | behoben (7.24) |
| mittel | virtio-gpu wartete im Zeitgeber bis 250 ms und gab danach für immer auf | behoben (4.6) |
| mittel | Schieber „Helligkeit“ und Nachtlicht (Schnelleinstellungen, Einstellungen) schrieben nur einen Wert, nichts folgte ihm | in Arbeit (4.15) |
| niedrig | Tests von `iwl-pcie` liefen nicht in der CI | behoben |

## 4. Geräteprüfungen
`tools/kern-test/geraet-abmelden.sh`, `tools/kern-test/geraet-usb4.sh`; weitere folgen (Helligkeit, Treiberprozesse, Anzeige).

## 5. Berührte fremde Dateien
ci.sh, qemu_konsole.py, OFFEN-WARNUNGEN.md, medium.rs, pcmtest.rs, netzproz.c, ersatzbild.c, C-Prüfköpfe (R_ALL), ultar-netztreiber, ultar-wlantreiber, ultar-init/-service/-launcher, ultar-bus, ultar-devd, bus-policy.toml, ultar-desktop (Texte, apps.rs), ultar-camerad, ultar-call (Beispiele), ultar-hal-pci/-linux/-gfx, ultar-usbtreiber, ultar-tontreiber, ultar-audiod, ultar-surface, ultar-compositor, ultar-displayd, apps-funktion.py, tools/fuzz, tools/check-layers.toml, Dienstdateien der 17 Treiber.

## 6. Neue Tafeln
Keine.
