# Bericht fremd (Welle 4) – ZWISCHENSTAND 25.12.2026 03:43 MEZ

**Commit zum Übernehmen: `ca015dbfd`** (enthält `offen/w4-zug` 46cee14fe). Kern mit der neuen Regel für Verknüpfungen (d6c4216e2) übersetzt; `foreign-e2e.sh` ohne Windows darauf `FOREIGN: ALLES OK` (Q, server1, 03:40 MEZ).

Zweig `offen/w4-fremd`, gepusht. Bau und QEMU/KVM auf server1 (`/root/wk-prod/w3/fremd`) und G1 unter Ubuntu (`/root/wk-prod/w4a/fremd`), Teile im Container. **Am Gerät unter Ultar ist von mir nichts gelaufen.** `cargo fmt`, `ultar-check`, volle `ci.sh`: nicht gelaufen.
Belegstufen: L = Linux (Container, server1, G1), B = Linux mit dem echten Linux-/Wine-Bereich hinter der echten Brücke (root), Q = QEMU/KVM. „wartet“ heißt: noch kein Ergebnis.

## 1. Punkte
| Nr | Stand | Satz |
|---|---|---|
| 3.16 (Wine) | fertig, letzter Lauf in der App-Zelle wartet | `$0` bei Skripten (wineboot); **neu gefunden:** in der echten App-Zelle durfte keine Verknüpfung auf der Platte entstehen, Wine fand sein Laufwerk C: nicht – Regel in `isolation/links.rs` |
| 2.7 | fertig (Q) | `PARTS=zweites`: `APPS-FUNKTION: ALLES OK (5)` (PDF, Bilder, Browser, Dokument, Tabelle) |
| 9.6d | fertig (B); Android: siehe 3.1 | Windows-Dialoge, mehrere Dateien, jede Größe, GTK 4, Qt 6; Android-Kanal mit Stellvertreter |
| 3.21 | fertig (B) | `X11-WINDOW`, `X11-CLIPBOARD`, Ziehen, Formate: ALLES OK |
| 2.19, 2.20 | X11-Editor und mousepad mit Fenster auf dem Kern gesehen; volle Läufe warten | siehe 3.16 |
| 3.1 | vorbereitet | `bash tools/kern-test/android-kern.sh` / `gh workflow run android-kern.yml`; Stellvertreter-Lauf wartet |
| 7.22a | fertig (Q) | `FOREIGN-ANGRIFF: ALLES OK (17 attacks, pids.max 256)` |
| 2.21a | Rest: Gerät | `sh tools/foreign/geraet-bausteine.sh` |
| Auftrag G1 | fertig | Rückfragen nennen den App-Namen zuerst, Kennung in Klammern (4d3a47074) |

Gegenproben: 19 von 19 rot, wie es sein muss (`gp.py`, server1).

(Einzelheiten und Textvorschläge folgen mit dem Endstand.)
