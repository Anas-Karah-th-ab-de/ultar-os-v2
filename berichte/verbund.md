# Bericht Welle 4 · verbund (Zweig `offen/w4-verbund`, Basis d4c4d61d8) – 24./25.12.2026, wird bis zur Fertigmeldung gepflegt

„Linux“ = WSL ohne root oder Container, „root“ = server1/G1 unter Ubuntu, „QEMU“ = Ultar-Kern, „Gerät“ = G1 unter Ultar (Hauptsitzung).

## 1. Alle Punkte
| Nr | Stand | Was genau noch fehlt |
|---|---|---|
| 2.4 | fertig (Gerät 25.12.) | nichts: Office-Paket 98 MiB am G1, Höchststand 47 von 64 MiB, 0-mal an der Grenze |
| 2.6b | Rest: Gerät | Laden/Abbrechen/Größen am G1 belegt; offen nur „kein Platz“ und „Platz freigeben“ |
| 6.3e / Befund 8 | fertig | v1 ist ganz weg |
| 6.4 | fertig (Linux) | Rest: Gerätepaar |
| 6.5b | Rest: Gerät | Lauf ohne Handgriff: `geraet-verbund.sh` (Phase `geraet`) |
| 6.6 | fertig (QEMU) | ein Kundenabbild ist Sache des Inhabers |
| 6.7 | fertig (Linux) | Rest: Gerätepaar; Freigabe der Tafeln |
| 6.8 | fertig (Linux) | Rest: Echo mit echtem Raum und echten Lautsprechern; SIM-Sprachpfad gehört zur Telefonhardware |
| 6.12 | fertig | Tafeln folgen den gebauten Maßen, keine Ausnahme mehr |
| 7.9 | fertig (Code) | Rest: Inhaber: Ausrollen (`deploy/ausrollen.sh`, ein Befehl), Prüfung von außen |
| 11.16 | siehe 2. | 18 Schritte grün (server1); danach auf 20 erweitert, dieser Lauf steht aus |
| Befund 5 | fertig | zweites Fenster je Programm: Agent fremd (2.7) |
| Befund 6 | fertig | |
| Store-Befunde vom G1 | fertig | |

## 2. Je Punkt
**2.4** · 5c4f7d0ba … 7bc9a558f, 22b8de918, 6be2ff436 · `install_at` entpackt stückweise wie der Starter und legt erst Geprüftes ab. Kern: ein Lauf
neuer Blöcke geht ohne Kopie auf die Platte, eine wachsende Datei leert ihren Puffer, bevor die Gruppe des Schreibers voll ist. Tests: `ultar-pkg --test
memory` (Grenze), `ultar-launcher tests/large_package.rs`; QEMU `launcher-e2e.sh`: 80 und 160 MiB in der Gruppe von 64 MiB, Spitze 50 454 KiB;
Gerät 25.12. `geraet-paket.sh` FERTIG. → *OFFEN-PLAN: „fertig, Gerät 25.12.2026“.*

**6.3e/Befund 8** · 9abbb1357 · Dienst, Dienstdatei, Benutzer 852, Kernteil (47800/47801), Seiten der alten Oberfläche entfernt; Angriffstest prüft den heutigen
Verbund. → *„entfernt 24.12.2026“.*

**6.4** · 1ddad7a96, 62fe33c18, de300c30d, b2ec3dee6 · Ungespeichertes reist als versiegelte Kopie im Speicher mit (nichts liegt auf einer der beiden Platten,
bis drüben Ja gesagt ist) und heißt im Dialog Entwurf; die Stelle geht aus Editor, Dokument, Tabelle, PDF, Medien und Browser mit; das Fenster vorn
entscheidet. Fehlt die App drüben, öffnet die, die solche Dateien öffnet. Ultar Office meldet, was es öffnet und speichert, und bietet die Datei an.
Linux: Reihe über 25 Kisten, eigene Tests grün nach vier Berichtigungen (2016+ ok; fremde rote: unten 3b). → *„Linux 25.12.; offen: zwei echte Geräte“.*

**6.5b** · 26b584de1 · `tools/kern-test/geraet-verbund.sh`: Starter und Verbund **des Abbilds** als zwei Geräte neben dem laufenden System. Noch nicht gelaufen.

**6.6** · 559e80dee, 88abf8471, 315277ac2 · Abbild mit `OHNE_VERBUND=1` auf server1 gebaut, in QEMU gestartet und bedient (25.12.), nächtliches Tor
ABBILD-OHNE-VERBUND mit Gegenprobe in `gegenproben.toml`. → *„fertig, QEMU 25.12.2026; nächtlich“.*

**6.7** · bb555d1ce … 5ffec0712 · Pille „… sieht zu“ mit Beenden, blauer Rahmen, Wahl eines Fensters, Zeichen statt Tasten in jeder Schrift, Finger, Prozess-Test
mit zwei Geräten (`tools/view-e2e`). Linux grün. Gegenproben rot: Text als US-Tasten, Frist von 8 s, Zweitkanal, verdeckte Stelle, deutsche Belegung,
Taste „لا“ ohne Feld. → *„Linux 25.12.; Tafeln Entwurf Welle 4; offen: zwei echte Geräte“.*

**6.8** · 6be6a10d3, 9343dd9a5, e44b7c40c · Opus 32 kbit/s statt PCM 768 (kodecs-opus, reines Rust, BSD-3, je Anruf ausgehandelt); Videoanruf klingelt als solcher und
wird am Rechner ohne Kamera des Handys angenommen; Kamera im Gespräch schaltbar; Ausgabe in der Anruf-Meldung wechseln; Echo mit Sätzen, zwei Takten,
Doppelsprechen und Verzerrung geprüft (vorher 1 bis 3 dB bei Sprache). Linux: `ultar-audiod` 92 ok. → *„Linux 25.12.; offen: echter Raum“.*

**6.12** · 7114c4294, 4329597c0 · → *„gebaute Maße gelten (Entscheidung 24.12.), Konformanz grün“.*

**7.9** · 31c627b4a … fd4688182, 890957207 · Grenzen je Klient (16 Übertragungen, 256 Verbindungen, 50 MiB/s), Zähler 5xx/429, Platz, Zertifikat, Wache mit Meldung,
Sperre je Konto, einzelne Marke beenden, Sicherung mit Rückspielprobe, `lasttest.sh` (8 × 3000 MiB, ganz, 330 MiB/s), Ausrollen mit einem Befehl und
Rückweg. `deploy/test-betrieb.sh`: BETRIEB: ALLES OK; jetzt nächtlich (`tools/ci/nachts-server.sh`). Gegenproben rot (Grenzen, Takt, beendete Marke).
→ *„Code fertig, Linux; offen: Ausrollen und Prüfung von außen (Inhaber)“.*

**11.16** · 9342ce467 … 07401c93f, 3ca735c0e, 5d97ba5ec · Störprüfung neu geschrieben (fünf Geräte in Netzräumen, echter Kontoserver). root: 17/17 dreimal (G1), mit den
Neustarts von beiden Seiten 18/18 (server1), einmal rot (G1) – die Ursache ist gefunden (3a). Jetzt 20 Schritte: „verlässt das Haus“, „100 s Stille“.

## 3. Neue Befunde
a) Behoben, eigener Bereich
- **hoch** – ein Gerät am Relais, das neu startet, blieb einseitig verbunden, wenn das andere die kleinere Kennung hat (Zufall je Paar): 5d97ba5ec, `tests/ways.rs`.
- **hoch** – ein Kanal, dessen Gegenstelle ohne Abschied ging (WLAN weg), stand ewig; unterwegs wurde sie nie am Relais gesucht: ebenda.
- **hoch** – wer 90 s nichts sagt, wurde vom Relais getrennt; was dort wartete (Datei, Frage), schlug fehl: ebenda.
- **hoch** – Kanalunterschrift im falschen Alphabet gelesen: 14 von 15 galten nicht (0a14817fd). **mittel** – nur einmal gefragt (a52dff2ff).
- **hoch** – Fernansicht endete nach 8 s (3e0221f8e); Taste „لا“ tat nichts (325953332); Fingertippen löste am falschen Ort aus (445b047f4);
  Echo bei Sprache wirkungslos (e44b7c40c); Videoanruf schaltete die Handykamera ein (9343dd9a5); übergebenes Dokument mit Stelle ging nicht auf (1ddad7a96).
- **hoch/mittel** – ein entferntes Gerät behielt seine Konto-Marke bis 30 Tage (31c627b4a, nicht ausgerollt); Verbund nach jedem Start aus (0f86922ed).
- **mittel** – jedes Speichern hängte einem docx einen leeren Absatz an (3f9e8024b, Bereich Office).
b) Offen, fremd
- **hoch** – die Seite im Browser nimmt keine Berührung (`apps/ultar-web/src/app/input.rs page_input`).
- Rot in meiner Reihe, nicht von mir: `ultar-busd` 3 (`system.apptestd`), `ultar-files --test send`, `ultar-desktop` leave/leave_windows/suggestion (fehlende
  Referenzbilder, eine Zeitgrenze), `ultar-mobile --test helper_e2e`, `ultar-settings` `old_panels…`.
c) Umgebung: WSL steht seit 25.12. 03:52 MEZ (Laufwerk D: voll).

## 4. Geräteprüfungen
- 2.4: `sh geraet-paket.sh` → „geraet-paket: FERTIG“ (gelaufen).
- 6.5b: `sh geraet-verbund.sh <proben>` → „geraet-verbund: 4 Prüfungen OK“, „geraet-verbund: FERTIG“. Beide in der Phase `geraet`.
- 6.4, 6.7, 6.8 brauchen zwei echte Geräte.

## 5. Berührte fremde Dateien
Kern (`ext4`, `drivers/kernel/firewall`), Compositor, Shell, Desktop, Mobile, Starter, Bus und Richtlinie, `ultar-ui`-nahe Kisten (`ultar-surface`, `ultar-pick`, `ultar-place`),
Apps (Dateien, Store, Terminal, Kamera, Editor, Dokument, Tabelle, PDF, Medien, Browser, Telefon, Einstellungen), Ultar Office (`external/ibis-office`), `ultar-office` (docx-Schreiber),
`tools/geraet-lebenszyklus`, `tools/ci`, `tools/kern-test/{ci.sh,gegenproben.toml}`, `.github/workflows/ci.yml`.

## 6. Neue Tafeln (Entwurf Welle 4, Freigabe des Inhabers steht aus)
`design/entwuerfe/verbund.py`: ViewWatched, CompactViewWatched, ViewIncoming, ViewIncomingMany, RemoteRunning (6.7), MeshIncomingDraft, CompactMeshIncomingDraft (6.4), CallHereOutput,
CallHereVideo (6.8). Bilder der gebauten Oberfläche: `/home/claude/prod/w4/tafeln/verbund-*.png`.
