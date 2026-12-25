# Bericht kette – CI, Vergleich, Lieferkette (Welle 4, 24./25.12.2026)

Zweig `offen/w4-kette`, Zwischenstand 25.12.2026 03:55 UTC, wird gepflegt. Letzter übernommener Commit: 4cefb5fb1 (im Zug 8d9eebb8a).
„Gelaufen“ heißt: hier gelaufen, mit Ort: server1 = QEMU 8.2.2, G1 = Beelink unter Ubuntu mit QEMU 11.0.3, CI = GitHub, Lauf A = 51703965456 (Zug #236, 91c1bbad3), Lauf B = 51715535760 (29d53c244).
Unter Ultar am Gerät habe ich nichts selbst gefahren; Schritte dafür in `stand/kette-geraet.md`, Kurzstand je Nummer in `stand/kette.tsv`.

## 1. Alle Punkte
| Nr | Stand | Satz |
|---|---|---|
| 1.11 | gebaut, erster voller Lauf gemessen; Rest: Zeit | Tore nebeneinander, jeder Bau einmal je Rechner, kurze Jobs auf eigenem Platz; ein Zug auf gefüllten Rechnern ist noch nicht gemessen |
| 7.28 | (a)–(d) fertig; Rest: Zeit | 113 eingebaute Fehler für 121 Tore; es fehlen 20 grüne Läufe, 14 Nächte, der erste Wochenlauf |
| 7.22 (c) | fertig gebaut; Rest: Inhaber | ISO von Ubuntu Desktop auf server1 (3–6 GB, nichts geladen) |
| 7.34 (e, f) | fertig; Rest: Inhaber | erste echte Lieferung, Verity-Unterschlüssel, acht genannte Lizenzpflichten |
| 7.29 | Trockenlauf gebaut; Rest: Inhaber, Gerät | Tag `v0.9.10-rc1`; Abnahme am Gerät; Stufe abnahme hier nicht gelaufen |
| 7.17 | fertig; Rest: Gerät, Inhaber | Ablesen am Gerät; echte KM-Wurzel für verkaufte Geräte |
| 7.23 | fertig bis auf die zweite Person | Verzeichnis (1022 Stellen) und Buch der Durchsicht; V-09 kann schließen |
| 7.26 | fertig, am Gerät belegt | Intel PTT hält die Untergrenze 9018 (`tpmnv.py --geraet`, G1) |
| 3.7b, 7.1a | fertig | Vorschlag: beide schließen |
| 9.10e | fertig | Tor FREMD-PLATTEN grün auf GitHub (Lauf A, Teil 3) |
| 3.7d · 7.13 · 7.14 · 7.16 (zugeordnet) | Rest: Inhaber · Gerät · Gerät · Gerät und AMD | VMware Workstation nicht mehr installiert; `geraet-ablesen.sh` |

## 2. Je Punkt
### 1.11 / 7.28 – Dauer, Umgebung, Protokolle
**Woran die Zeit hing** (elf volle Läufe vom 23./24.12., 77 bis 90 min), Median in Sekunden: VMware-Eingabe 2870 + 1460 (Abbild je Job neu), Kern-Tore 2070/2320/1750/2600/1250 (nacheinander), Clippy und Tests
1200–1980, Installer 980, System-Apps 700–900, Abbild b 2100–2900, Fuzzing 930. Der Kern wurde in neun Jobs je zweimal gebaut, die Programme achtmal.
**Geändert:** `ci.sh` ist eine Liste von 121 Toren, `tore.py` fährt sie nebeneinander und verteilt sie auf fünf Teile; `vorbau.sh` baut jedes Stück einmal je Rechner, die Programme in drei Zielordnern zugleich, und prüft Summen;
Installer, Eingabe, Apps über dieselbe Liste; Testprogramme und Fuzz-Ziele nebeneinander; Abbildvergleich nur, wenn nötig, sonst nachts. Kein Tor gestrichen, keine Frist gelockert.
**Umgebung oder Code:** Netzfehler wiederholen sich und enden mit `UMGEBUNG: …`; ein falscher Runner sagt es im ersten Schritt; ein Pflichttor ohne Lauf ist rot; „Frame budgets“ misst neben anderer Arbeit neu
(Lauf 51703965365: dasselbe Bild 5, 9 und 13 ms bei Last 40; Lauf B grün). Protokolle eines roten Tors liegen ganz im Artefakt, seit 7754aef4c auch die aus `mktemp` ohne Endung (IPV6-E2E war leer).
**Ein roter Lauf nennt alles:** Clippy sieht alle Kisten, jeder Schritt läuft weiter, die Tests der übrigen Kisten laufen auch neben einer, die nicht übersetzt. Vorher kostete jede verdeckte Stelle eine Runde.
**Kein Test ohne Lauf:** rund 500 Tests liefen in keinem Job; Job `own-crates` und Wächter `testdeckung.py` (10 763 Tests, jeder in einem Job).
**Lock-Dateien** (Auftrag 03:30): Schritt „Every lock file fits its Cargo.toml“ im Job `gate` (`tools/ci/sperrdateien.sh`, Test mit zwei Kisten); `external/wpe-host` und `server/cloud-e2e` passten nicht.
**Gemessen, Lauf A** (alle Rechner leer, Last 30–50 auf server1, ab Minute 41 ein zweiter Lauf auf denselben Runnern): 79 min bis zum letzten Tor. Je Job: Kern-Tore 47 (35 Bau) / 14 / 31 / 24 / 5, VMware-Eingabe 38
(vorher zwei Jobs, zusammen 72), Installer 25, Apps 18, Abbilder 16 / 46 (GitHub) / 26. Die Zusammenfassung wartete 28 min hinter Fuzzing der ALTEN CI auf `main`; das endet, sobald `main` die neue hat.
**Rechnung** (Modell, trifft den alten Zug): 75 → 44 min, mit eigenem kleinen Runner 34; kurze Jobs eines zweiten Laufs warten im Mittel 2 s statt 129 s. Halbiert ist damit noch nichts belegt, nur gerechnet.
**Gegenproben:** je Selbsttest mindestens eine rot. **OFFEN-PLAN 1.11:** „25.12.2026 (Welle 4): Tore nebeneinander, jeder Bau einmal je Rechner, ein roter Lauf nennt alles. Fehlt: die Dauer eines Zugs auf gefüllten Rechnern.“
**OFFEN-PLAN 7.28:** „(d) je Tor ein eingebauter Fehler (113 für 121), wöchentlich; kein Test ohne Lauf. Fehlt: 20 grüne Läufe, 14 grüne Nächte, erster Wochenlauf.“

### Läufe der Kern-Tore und Behebungen
| Tor | Ursache | Behebung | Beleg danach |
|---|---|---|---|
| START-PLATTE | Kern: Datei beim Speichern ihrer letzten Abbildung geöffnet, siehe 3 | 052308201 | server1 ALLES OK (144 s); ohne die Behebung dort rot |
| AMD-VI | QEMU ab 10.2 braucht jeden Geräteeintrag einzeln | 6ad006981, 85b961460 | server1 ALLES OK; QEMU 11 (G1) läuft |
| DESKTOP (2×), OHNE-BILDSCHIRM | Prüfprogramm ohne Sitzungs- und Kontendienst seit „personen“ | 7a15671d7 | server1 und G1 ALLES OK |
| HELFER | Rückfrage über `sysdialog.consent`, die der Stellvertreter nicht kannte | 1edc82695 | server1 ALLES OK |
| GRENZTEST | Schwelle ohne Rücksicht auf acht Prozessoren | e3dfd4fac | G1 läuft |
| TCP-VERLUST, EAP-PARTNER | als root im Benutzer-Namensraum kein Zugriff auf den Ordner des Runners | 7754aef4c / netz ebe7de6d8 | server1 aus fremdem Ordner: TCP-VERLUST ALLES OK, alte Fassung „Permission denied“; EAP-PARTNER läuft |
| APPS-FUNKTION | Fenster lesen seit a5b436e1b von links; Knopf „Update“ unlesbar; fünf Folgefehler | ac6101596 | an den Bildern des Laufs geprüft; Lauf am G1 läuft |
| FERNTEST-ENDE | dritter Tastendruck zu früh | de4b2a5bc | server1 ALLES OK (22) |
| IDENT-TPM, SECUREBOOT | Kennung nach hartem Aus weg; Firmware stumm bei Last 57 | 69d83b7bc | G1 ALLES OK (21 Prüfungen) |
Ebenfalls grün auf server1 (1edc82695): AB-TEST (99), SSH, PLATTEN, LUKS2-Interop – am G1 unter Last 30–55 vorher rot. PLATTEN-TREIBER ist überall rot: Fall regelbruch-smp1, gemeldet (treiber).

### 7.28 (d) – Gegenprobe je Tor
`gegenproben.toml` nennt je Tor einen eingebauten Fehler, `gegenprobe.py --lauf` baut ihn ein, fährt das Tor und verlangt Rot mit der erwarteten Zeile; `gegenprobe.yml` wöchentlich. Übersetzt: 104 (Container).
Mit echtem Bau rot gesehen: START-PLATTE. **Nicht gelaufen:** der Wochenlauf als Ganzes.

### 7.22 (c)
`ubuntu-desktop.sh` installiert aus einer ISO auf dem Rechner (`ULTAR_UBUNTU_DESKTOP_ISO`), sonst fehlt die Spalte mit Grund; `vergleich.py` wertet drei Seiten und die Fremd-App aus; Selbsttest ok.
**OFFEN-PLAN:** „(c) gebaut, Lauf braucht die ISO (Inhaber).“

### 7.34 (e, f)
Je Store-Paket und Bereich eigene Stückliste, Herkunft, Lizenztexte; `lizenzpflichten.py` nennt vor jeder Lieferung jede offene Pflicht und hält `deliver.yml` an. Ein fehlender Lizenztext bricht jetzt JEDEN Abbildbau ab
(`tools/vm/lizenztexte.sh`; `LICENCE_TEXTS=0` ausdrücklich); vorher nur Release-Bauten (`build-release.sh:66`, `reproduzierbar.sh:243`). Gegenprobe: mit der alten Regel vier von sieben Fällen rot.
**Gelaufen (server1, Wegwerfschlüssel):** `test-deliver.sh` ALLES OK; Stufen lieferung (784 s, 15 Dateien) und pflichten: acht offen – Quellen von espeak-ng und viermal linux-firmware, Quellpaket beim Empfänger, glibc neu
binden (LGPL-2.1 § 6), eigene Kisten in ibisOffice. **Gegenproben rot:** drei. **OFFEN-PLAN:** „(e), (f) gebaut und mit Wegwerfschlüsseln geprüft; fehlt die erste echte Lieferung und die Entscheidung zu acht Pflichten.“

### 7.29
`trockenlauf.py` fährt die Schritte aus `release.yml`, `deliver.yml` und der Signierkette im sauberen Klon bis vor den Tag; `docs/RELEASE-ANLEITUNG.md` ist die eine Seite für den Inhaber.
**Gelaufen (server1, 5f898b68b):** nummer, tag, release (417 s, 8 Dateien, Text 98 876 von 125 000 Zeichen), lieferung, pflichten. **signierkette:** am G1 gescheitert (Signierdienst als `nobody`, `TMPDIR` unter `/root`),
behoben (6daf7dfab), derselbe Job grün in Lauf A. **abnahme, tor:** nicht gelaufen. (f) „Durchlauf ohne Vorwissen“ braucht einen Menschen oder eine neue Sitzung.
**OFFEN-PLAN:** „Trockenlauf mit Beleg je Stufe; fehlt der Tag des Inhabers und die Abnahme am Gerät.“

### 7.17 · 7.26
Geheimnis der Kennung unter einem Schlüssel, den nur das TPM dieses Rechners hält; Herstellerurkunde Wurzel → Linie → Gerät, `ultar-fertigung` mit Buch, Zeremonie `geraete-wurzel`/`geraete-linie`; `disk=` bewusst ohne USB, SD, virtio-blk.
**Gelaufen:** Container `ultar-ident` 36, `ultar-fertigung` 3, Lader gegen swtpm 3, `test-fertigung.sh` 37 Prüfungen; IDENT-TPM am G1 21 Prüfungen über neun Starte. **Gegenproben rot:** neun.
**7.26, Gerät:** `python3 tools/kern-test/tpmnv.py --geraet 9010` am Beelink unter Ubuntu, nur lesend: TPM von INTC, Zähler 9019 (kann nur wachsen), Basis 1 (gesperrt), Untergrenze 9018, ALLES OK. **OFFEN-PLAN:** „Intel PTT belegt. Schließen.“

### 3.7b, 7.1a · 7.23 · 9.10e
`kern-altlast-3.7.md` Abschnitt 8; `/proc/ultar/sicherheit` nennt `konsole nicht im kern`; KONSOLE-ZU am G1 51 Prüfungen ok. `unsafe_liste.py`: jede Stelle nach Risiko, Buch mit Prüfsumme, rot bei Änderung.

## 3. Neue Befunde
| Schwere | Befund | Stand |
|---|---|---|
| hoch | Kern: wer eine Datei öffnet, während ihre letzte `MAP_SHARED`-Abbildung gespeichert wird, behielt die alten Bytes (Nullen); schriebe er, ginge die Abbildung verloren. Seit eb07df563, nur mit mehreren Kernen | behoben, mit Gegenprobe |
| hoch | Gerätekennung nach Stromausfall gleich nach dem ersten Start verloren | behoben, IDENT-TPM grün |
| hoch | Nachweise (SBOM, Herkunft) eines Pakets gingen verloren, sobald eine spätere Lieferung es nur übernahm | behoben |
| mittel | AMD-Vi: QEMU ab 10.2 übersetzt für ein Gerät erst, wenn sein Eintrag einzeln genannt ist; eine fremde Seite war beschreibbar | behoben; Lauf mit QEMU 11 läuft |
| mittel | Block-Brücke: ein Treiberprozess, der nie antwortet, kostet mit einem Prozessor je Auftrag 10 s; beim Einstecken sind es mindestens drei (PLATTEN-TREIBER) | offen, gemeldet (treiber) |
| mittel | rund 500 Tests und die Tore APPS-FUNKTION, STICK-SCHREIBEN, FREMD-PLATTEN, PLATTEN liefen nie in der CI; vier Tore ohne `gate_failed` | behoben |
| mittel | chrono und chrono-tz gelten als unbetreut (RUSTSEC-2026-0543, -0555; keine Lücke bekannt, keine neuere Fassung) | mit Grund in `deny.toml`; Entscheidung der Sitzung vom 25.12.2026, vom Inhaber änderbar; ins Register aufnehmen |
| mittel | Abbilder ohne einen einzigen Lizenztext, wenn eine Lock-Datei nicht passt; Store-Pakete ohne Lizenztexte; LGPL-2.1 § 6 stand nirgends | behoben, Pflicht wird genannt |
| klein | vier gebaute Prüfprogramme lagen im Baum (f3ceb3a0c); ein Tor, das beim Abbruch gerade startete, lief weiter | behoben |
| klein | Store: Fußnoten des Entwurfs („the specification defines no value“) stehen in der App; Überschrift „Discover“ auch auf „Updates“; Zurück-Pfeil in der Seitenmitte. Dateien: bei 768 px Breite ist der letzte Knopf der Leiste abgeschnitten | offen, aus den Bildern von Lauf A (ober, dateien) |
| klein | `tools/design-conformance/__pycache__/board_inventory.cpython-313.pyc` liegt im Repo | offen, nicht mein Bereich |

## 4. Geräteprüfungen
`stand/kette-geraet.md`: `tools/kern-test/geraet-ablesen.sh root@<gerät> -p 2222` nach dem ZWEITEN Start mit offener SSH-Sitzung (oder Phase `geraet` von `tools/geraet-lebenszyklus`, Auswertung mit `--datei`), letzte Zeile
`GERAET-ABLESEN: ALLES OK`; `filtertest` → `FILTERTEST: ALLES OK`; danach unter Ubuntu `tpmnv.py --geraet <Fassung>` → `TPM-ANKER: ALLES OK (INTC, floor <Fassung>)`.

## 5. Berührte fremde Dateien
Kern: `ofile.rs`, `ofile/node.rs`, `filemap.rs`, `syscall.rs` (open), `iommu/amd*`, `main`, `perm`, `procfs`, `driver`, `ident`, `tpm`, `efi*`, `user/{grenztest-anteile,rechtetest}.c`, `drivers/nvidia_display`; Lader `seal`, `lib`.
Programme: `ultar-{devd,launcher}/src/ident.rs`, `ultar-hal-system`, `ultar-desktop/examples/desktoptest.rs`, `ultar-launcher/examples/launchtest/helper.rs`, `ultar-audiod/src/aec/tests.rs` (nur der Pfad).
`rootfs/etc/ultar/{launcher,ids,bus-policy}.toml`, `services/ident.toml`, `tools/geraet-lebenszyklus/{auftrag.sh,gemeinsam.py}`, `tools/kern-test/{amd-vi,pci-griff,luks-laufwerke}.sh`, `tcp-verlust.py`, `apps-funktion.py`; Fachdokumente
`block-bruecke`, `iommu`, `installer-boot`, `ultar-init`, `boot-ab`.

## 6. Neue Tafeln
Keine.
