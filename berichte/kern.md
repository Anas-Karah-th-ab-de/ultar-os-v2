# Bericht kern (Welle 4) – Stand 25.12.2026 02:10 UTC

Zweig `offen/w4-kern`, gepusht bis **2769eda46**; Zug bis cb7cd2915 eingemischt. Bis 86aecbbfd von der Hauptsitzung in `offen/w4-zug` übernommen (2e8e76e5f); **2769eda46 noch zu übernehmen** (nur `spawntest.c`
und Fachdokument, kein Kerncode: der Test sah das Fehlen von `ENDING_MAX` nicht mehr, siehe 3). Benutzerbereich im Container (L),
Kern in QEMU/KVM auf server1 und zuletzt auf dem G1 unter Ubuntu (Q). **Unter Ultar am Gerät ist bis 02:10 UTC nichts gelaufen** (Lauf am G1 hat die Hauptsitzung ab 02:20 UTC angekündigt). `cargo fmt`, `ultar-check`, volle `ci.sh`: nicht gelaufen. `doku-check.py`: 0 Befunde.

## 1. Punkte
| Nr | Stand | Satz |
|---|---|---|
| 3.16 (1) `fork` | fertig (Q), Rest: Gerät | Seiten werden geteilt und beim ersten Schreiben kopiert; `fork` mit 500 MiB 1,1 ms statt 327 ms |
| 3.16 (2) Platz unter 4 GiB | fertig (Q), Rest: Inhaber | 1276 statt 1024 MiB am Stück, schnelle Suche; mit KPTI alle Fenster offen; Direktabbildung nach oben: Umbauplan in `kern-wine.md`, Schalter siehe 7 |
| 7.7 | fertig (Q), Rest: Gerät | `cpu.weight`, `cpu.max`, `memory.high`, Zurückholen, Listen ablehnbar; Schlüssel in `[cgroup]` |
| 3.2 (c)(d)(e) | fertig (L) | Zustand als Aufruf am Bus, „Öffnen“ weckt, Meldungen enden mit ihrem Sender |
| 3.2 (f) | Rest: Gerät | `geraet-schlaf.sh`; danach entscheidet die Hauptsitzung über `[sleep] enabled` |
| 3.22 | fertig (L), echte App: Rest Gerät | Rückfragen und Meldung nennen den fehlenden Speicher, unter 4 GiB bleibt der kleine Heap |
| 3.8 | Rest: Gerät | `geraet-faeden.sh` misst Token/s je Fadenzahl |

## 2. Je Punkt
**3.16 (1) `fork`** · 9f0187af0, 3ddae544e, f5cce7b92. `paging/cow.rs`: das Kind bekommt eigene Tabellen über denselben Seiten; Zählung je Seite (`mem::share_page`); Kopie im Seitenfehler und auf jedem Weg, auf dem der Kern
in Benutzerspeicher schreibt (`writable_page`); `mprotect`, `munmap`, `mremap`, `madvise`, Stapel, `brk`; Geräte-, Speicherobjekt- und `MAP_SHARED`-Seiten nie. Entwertung auf allen Kernen, bevor das Kind läuft. Bezahlt wird die
Seite von der Gruppe, die sie angelegt hat, die Kopie vom Schreiber; Speichermangel beendet das Programm oder gibt `ENOMEM`.
- Test: `tools/kern-test/fork-kopie.sh` (`forktest`, 4 Kerne, mit und ohne KPTI): FORK-KOPIE: ALLES OK. Messung: 500 MiB 1083 µs, mit KPTI 9199 µs, alter Kern 327499 µs.
- Gegenprobe: alter Kern: 5 FEHLER; je Schutzstelle siehe 3.
- OFFEN-PLAN: „`fork` teilt die Seiten (QEMU/KVM 25.12.: 500 MiB 1,1 ms statt 327 ms; Tor FORK-KOPIE)“.
**3.16 (2) Platz** · 33f48a63e, 962bc8a47, 405dbc32c. Erstes und drittes Fenster sind ein Stück; Suche einmal über das Belegte (`gap_at`) statt je 64 KiB über alle Bereiche. Direktabbildung nach oben: geprüft, in dieser Welle nicht
sicher (430 Umwandlungen in 95 Dateien, Treiber geben Zeiger als Geräteadresse weiter). Dafür gebaut: mit KPTI hängen die Seiten eines Programms unter 16 TiB allein in seiner Sicht, die Schattentabellen entfallen.
- Test: `fremd-kern.sh` (1 GiB, 6 GiB, 2 GiB mit KPTI: 252, 1276, 1276 MiB am Stück; 3000 Abbildungen in 41 bis 49 ms), `wine-kern.sh` (dazu 4 GiB mit KPTI, dort war 0x7c000000 bisher zu): ALLES OK. Die Tore prüfen das jetzt mit.
- OFFEN-PLAN: „unter 2 GiB 1276 MiB am Stück ab 4 GiB Speicher, mit KPTI ab 1,25 GiB; **Fehlt noch:** Direktabbildung oben für 32-Bit-Programme über 1,2 GiB (Umbauplan `kern-wine.md`), `wineboot -i` Code 1 (fremd), Gerät“.
**7.7** · 6f3c79c8f, f87f34ae9, 7f61a4487, 5533da3d1, 86aecbbfd. `groups/share.rs`, `high.rs`, `reclaim.rs`, `proc/list.rs`; Init und Starter nehmen `cpu.max`, `cpu.weight`, `memory.high` in `[cgroup]`; der Hintergrunddienst einer App
hat Gewicht 30, ein Rechenauftrag 50.
- Test: `grenztest` ganz mit 512 MiB, 2 GiB und mit einem Prozessor: ALLES OK (neu: Tor mit einem Prozessor); `grossdatei knapp` in `ext4-gross.sh`: 178 MiB zurückgeholt, niemand beendet oder gebremst. Wirt: `cargo test -p ultar-fuzz-kern`
  in `tools/fuzz` (68 ok, darunter `share_tests.rs`: die unveränderte Kerndatei unter einem Modell des Planers mit 1, 2, 4 Prozessoren; vier Gegenproben rot). `cargo test -p ultar-init groups` ok.
- OFFEN-PLAN: „Gewicht, Grenze, `memory.high`, Zurückholen, ablehnbare Listen gebaut (`grenztest`, QEMU/KVM 25.12.); **Fehlt noch:** Gerät“.
**3.2** · c9dfa1fcb, 42ab7b6f8. (c) Aufruf `launcher.rests` (nur `app.settings`): je Programm wach/schläft/gedrosselt und wie oft Daten oder sein Wecker es weckten – für „ober“. (d) Android-Benachrichtigungen tragen „Öffnen“; der Starter
weckt beim Öffnen. (e) `Topic::WITH_SENDER`: der Bus streicht den behaltenen Wert mit der Verbindung und sagt es den Empfängern (`SenderGone`). (f) Skript, siehe 5.
- Test (L): `ultar-bus`, `ultar-launcher`, `ultar-desktop` (52 Läufe), `ultar-mobile`, `ultar-service`, `ultar-audiod`: ok. Gegenproben, je eine Zeile zurückgebaut, alle rot: Ende mit dem Sender, Ende der Meldung im Starter, Öffnen in
  Schreibtisch und Telefon.
- OFFEN-PLAN: „(c) Zustand am Bus, (d), (e) gebaut (Linux 24.12.); **Fehlt noch:** Anzeige in den Einstellungen (ober), (f) Messung mit `geraet-schlaf.sh`, Einschalten“.
**3.22** · 42ab7b6f8, 405dbc32c. `ultar-foreign/src/memory.rs`: Rückfrage beim Einrichten und Installieren nennt den kleinen Heap; endet eine App nach `OutOfMemoryError`, bekommt die Person den Grund. Der Kern nennt unter 4 GiB immer den
kleinen Platz (`/proc/ultar_low_mb`), auch wenn mit KPTI mehr frei ist (Entscheidung der Sitzung vom 24.12.2026).
- Test (L): `cargo test -p ultar-foreign` (mit `android_memory`, echter Dienst am echten Bus): ok; Gegenproben in Starter und Dienst rot.
- OFFEN-PLAN: „unter 4 GiB kleiner Heap, vorher und nach einem Speicherende gesagt (Linux 24.12.); **Fehlt noch:** echte App am Gerät“.
**3.8** · 42ab7b6f8: `geraet-faeden.sh`. OFFEN-PLAN: „(b) bestätigt: Fäden eines Programms laufen im Kern nacheinander, im Programm zugleich (MEHRKERN x2,71 mit 4 Kernen); **Fehlt noch:** Messung mit `geraet-faeden.sh`“.

## 3. Gegenproben am Kern (Q, G1)
Alter Kern (Stand Welle 3) mit den neuen Prüfprogrammen: `forktest` 5 FEHLER; `spawntest` **hält den Kern an** (Befund 1); `stapeltest` 5 FEHLER; `grenztest listen` 4 FEHLER (Gruppe 5,9 MiB über ihrer Grenze, Programm beendet, nur 1 von 12
Aufrufen abgelehnt); `fremdtest` 2 FEHLER (1024 MiB am Stück; 3000 Abbildungen 2644 ms). Ohne Zurückholen: `ext4-gross` rot im Teil knapp.
Je Schutzstelle ein Lauf mit dem heutigen Kern (6ae538d26), in dem genau diese Stelle abgeschaltet ist (Schalter `gegen <n>`, nie eingecheckt):

| Abgeschaltet | Prüfung | Ergebnis |
|---|---|---|
| Entwertung auf den übrigen Kernen vor der Teilung | `forktest` | rot: Fäden verlieren Schreibzugriffe |
| Futex-Schlüssel privater Seiten nach Programm und Adresse (ohne: nach der Seite, die eine Kopie wechselt) | `forktest` | rot: Wecken verloren |
| Kopie, bevor der Kern schreibt | `forktest` | rot: 5 FEHLER, 15 Aufrufe schrieben ins andere Programm |
| Schreibrecht nach `mprotect` erst mit eigener Kopie | `forktest` | rot: 2 |
| Zählung je Seite beim Freigeben | `forktest` | rot: 4 (Speicher doppelt freigegeben) |
| Zielseite prüfen, bevor etwas aus der Schlange genommen wird | `forktest` | rot: Rohr verliert Daten |
| Reihenfolge nach Gewicht / `cpu.max` / Bremse / Bremse gegen Signale | `grenztest anteile` | rot: 3 / 3 / 5 / 3 |
| Einordnen von Rückkehrern (ein Prozessor) | `grenztest anteile` | rot: 1 |
| `poll` über 256 Einträge | `fdtest` | rot: 2 |
| Stapelteil, den noch niemand berührt hat | `stapeltest` | rot: 5 |
| Grenze der verschachtelten Enden (`ENDING_MAX`) | `spawntest` | **mit 400 Prozessen grün**, mit 600, 800 und 1200 KERN-PANIK; der Test nimmt jetzt 1200 (2769eda46): rot |

`spawntest` mit 1200 und unverändertem Kern: ALLES OK mit 1, 2 und 4 Prozessoren (Kette in 44 bis 185 ms beendet), die Kette allein auch ohne KVM (341 ms). Braucht rund 500 MiB: mit 512 MiB Speicher endet sie bei 898 Prozessen (rot).

## 4. Befunde
1. **Hoch, behoben (6f3c79c8f):** jedes Programm ohne Rechte konnte den Kern anhalten: eine Kette von 400 Prozessen mit `PR_SET_PDEATHSIG`, deren erster endet, ließ den Kernstapel überlaufen (KERN-PANIK). Reproduktion: `spawntest` am alten Kern.
   Vorschlag VULNERABILITY-REGISTER: „Kernstopp durch rekursives Beenden (`end_group`, CWE-674), alle Stände bis Welle 3, behoben 6f3c79c8f (`ENDING_MAX`), Nachweis `spawntest` mit 1200 Prozessen (2769eda46)“.
2. **Mittel, behoben:** `poll` sah nur die ersten 256 Einträge an und meldete Einträge mit negativer Nummer sofort als bereit (Drehen ohne Pause); `select` ließ die dritte Menge stehen und kannte kein `EBADF`. `fdtest` Teil 9 (5533da3d1).
3. **Mittel, behoben (9f0187af0):** ein Futex-Wecken zwischen zwei Prozessen konnte verloren gehen (`forktest` am alten Kern).
4. **Mittel, behoben (9f0187af0):** `read`, `recvmsg`, `wait4` nahmen etwas aus der Schlange, bevor die Zielseite zu haben war: bei Speichermangel waren Daten, Deskriptoren oder das Ende eines Kindes verloren.
5. **Mittel, behoben (6f3c79c8f):** Listen für `/proc`, `epoll` und `poll` konnten die Grenze einer Gruppe um Megabytes überschreiten; das traf dann das fragende Programm.
6. **Mittel, behoben (f5cce7b92):** ein Aufruf mit Puffer in einem nie berührten Teil des Hauptstapels gab `EFAULT`.
7. **Mittel, selbst verursacht und behoben (42ab7b6f8 → b6be87087):** `/proc/ultar/energie` lesen (nur root) hielt den Kern in einer VM an; gefunden von `rechtetest`. Jetzt fängt der Kern das Lesen eines fehlenden Prozessorregisters ab (`arch/msr.rs`).
8. Niedrig, behoben: Hintergrundfaden kam unter Last nie dran; Signalrahmen gingen auf die Wurzelgruppe; unausgerichteter Futex las die Nachbarseite (jetzt `EINVAL`).
9. **Offen, einmal gesehen (24.12., 23 Uhr UTC+1, stark belasteter server1, Stand 6f3c79c8f):** drei Schritte von `ext4-gross.sh` standen je 600 s, die Eingabe brach mitten im Befehl ab. Seither fünf volle Läufe ohne; mit
   Registerspur (`qemu`-Hülle) nicht nachgestellt. Verdacht: jede Schreibanfrage des Gasts wartet auf `fdatasync` des Wirts.
10. Prüfgerüst, behoben: `qtest.py` wartete 60 s auf den Start; auf einem vollen Rechner galt dann die erste Bereitschaft als Ende des Befehls (rot ohne Grund). Jetzt 240 s.
11. **Niedrig, neu, nicht behoben (Härtung):** der Planer des ersten Prozessors läuft auf dem Stapel, den die Firmware beim Start übergab, ohne Schutzseite; die übrigen haben 256 KiB mit Schutzseite (`apic.rs` `SCHED_STACK`). Ein Überlauf
    dort würde Speicher beschädigen statt den Kern geordnet anzuhalten. Heute kein Weg dorthin bekannt. Aufgefallen beim Lauf mit 1600 Prozessen ohne `ENDING_MAX`: Schutzverletzung statt Stapelmeldung (Zusammenhang vermutet, nicht belegt).
    Vorschlag OFFEN-PLAN 3.16: „Rest des Starts ab `apic::start_aps` auf einen eigenen `KStack` umziehen (`main.rs`), mit `sched_stack_deep` überwachen“. Startweg, deshalb nicht am Ende der Welle.

## 5. Geräteprüfungen (als root unter Ultar, nur lesend bzw. eigene Apps)
- 3.2 (f): `sh tools/kern-test/geraet-schlaf.sh 120` → vier Abschnitte wach/schlafend mit Leistung, Weckungen, Rechenzeit; letzte Zeile „GERAET-SCHLAF: FERTIG“.
- 3.8: `sh tools/kern-test/geraet-faeden.sh 64` → Token/s mit 1, 2, 4, 8, 16 Fäden; letzte Zeile „GERAET-FAEDEN: FERTIG“; „??“ kennzeichnet Unerwartetes.
- 3.16, 7.7: `/bin/forktest`, `/bin/grenztest`, `/bin/fremdtest` im Laborkern: je „ALLES OK“; `grenztest` ohne Zusatz füllt den ganzen Speicher, neben einer Sitzung nur `grenztest anteile` und `listen`; `cat /proc/ultar/energie` nennt am G1 Zahlen (dort Arrow Lake).

## 6. Berührte fremde Dateien
`ultar-desktop` (model/notes.rs, shell/mod.rs, shell/sheets.rs, tests/note_open.rs), `ultar-mobile` (app.rs, app_home.rs, tests/note_actions.rs), `ultar-bus` (broker, client, messages, locales/foreign), `ultar-foreign`, `ultar-service/session.rs`,
`ultar-init/groups.rs`, `rootfs/etc/ultar/bus-policy.toml`, `tools/foreign/make-android-runtime.sh`, `tools/ci/betroffen.py` (Kernquellen der Wirtstests), `tools/fuzz/kern`, `tools/kern-test/{ci.sh,qtest.py,fremd-kern.sh,wine-kern.sh,ext4-gross.sh}`.
Neue Tafeln: keine; „Öffnen“ ist ein Knopf der vorhandenen Benachrichtigung, neue Texte in ar/de/en: `foreign.confirm.*.small`, `foreign.android.memory*`.

## 7. Entscheidungen des Inhabers
- **KPTI auch ohne Not einschalten** (`an` in `\ultar\kpti`) auf Geräten, auf denen Windows-Programme oder Android laufen: mehr Platz unter 2 GiB und Wine auch dort, wo die Firmware 0x7c000000 belegt; Preis: teurere Systemaufrufe, `fork` von
  500 MiB 9,2 statt 1,1 ms. Bisher nur, wo der Prozessor es braucht.
- Fast 2 GiB am Stück für 32-Bit-Programme wären mit KPTI möglich, wenn der Kern immer zwischen 2 und 4 GiB liegt (KASLR 19,0 statt 19,4 Bit). Nicht gebaut.
- Android verlangt 4 GiB (Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar).
