# Bericht kernb (Welle 4) – Zwischenstand 25.12.2026 02:05 UTC (Arbeit läuft weiter)

Zweig `offen/w4-kernb`, gepusht bis eef0202f3; `offen/w4-zug` bis 13be36e93 eingemischt. Benutzerbereich im Container (L), Kern in QEMU/KVM auf dem G1 unter Ubuntu (Q).
**Unter Ultar am Gerät ist nichts gelaufen.** `cargo fmt`, `ultar-check`, volle `ci.sh`: nicht gelaufen. `doku-check.py`: 0 Befunde.

## 1. Punkte
| Nr | Stand | Satz |
|---|---|---|
| Befund 1 (flock, Abbildungen, statfs nach der Datei) | fertig (Q) | gehen nach der Datei; `fdtest datei`, `grossdatei names`, `zelltest` grün |
| Befund 2 (`/proc/self/fd/N/name`, `d_type`) | fertig (Q) | wie Linux, Zellen dicht |
| 3.9 | fertig (Q) | ext2/ext3 mit Blockkarten schreiben, vergrößern, kürzen; Inhalt im Inode lesen und auslagern; `e2fsck` nach jedem Schritt |
| 3.6 | fertig (L), Tore mit echten Diensten unter dem Kern laufen | updated, screend, mediad, mesh, btd, volumed, sysdialog ruhen |
| 11.22 (c)(d) | fertig (c: Q, d: L), Tafel: Freigabe | Last je Kern, Platten je Gerät/Prozess/Gruppe, Grafikspeicher; Verlauf als Linien |
| 9.9d | gebaut (L), QEMU-Lauf steht aus | Weg vom Fenster bis zum Stick als Prüfung; `discard` bis zum Stick (UNMAP) und zur Karte |
| 7.35 | in Arbeit | (g), (r); Rest Gerät |
| 3.25, 9.10d | Rest: Gerät | Skripte folgen |
| 7 (`.gitignore`) | fertig | `kernel/ultar-kern/user/` nimmt nur Quellen auf |

## 2. Gelaufen (Q, G1, Stand d9db39110)
`fdtest` ganz, `fdtest datei /tmp` und `/data`, `grossdatei names`, `kerntest`, `zelltest`, `rechtetest`, `spawntest`, `weckertest`, `schutztest`, `fenstertest`, `filtertest`, `aslrtest`, `eigentmp`, `stapeltest`,
`ext4-gross.sh` (mit ext3, `messtest`), `zell-ext4.sh`, `rechte-ext4.sh`, `ext4-durable.sh`, `ext4-grow.sh`, `stick-wechsel.sh`, `stromausfall.sh` (60 Zustände ohne Befund): ALLES OK. `ab-test.sh` läuft (bis D grün).

Ausführliche Fassung mit Gegenproben, Befunden, Geräteskripten und Textvorschlägen folgt am Ende.
