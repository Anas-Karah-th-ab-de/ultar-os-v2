# Bericht ayo – Welle 4 (Helfer: Modelle, Agent, Oberfläche)

Zweig `offen/w4-ayo`, Basis d4c4d61d8. **In Arbeit** (Stand 24.12.2026, laufend).

## 0. Vertrag „Bedienbaum App → Compositor → Leser“ (gebaut, gilt; Fachdokument `docs/COMPOSITOR.md` §2a)
Leser: `Request::Tree(TreeRequest::Watch{on, keys})`, `Act{tree, node, part, act}`; `Event::Tree(TreeEvent::Chunk | Done | Key)`. Zu beachten:
- Knotennummern gelten nur, solange das Bedienelement lebt; viele Apps bauen ihren Baum neu → nach Rolle, Name und Stelle wiederfinden.
- Wechselt die Fläche, kommt sofort ein leerer Teil (`End::More`) mit dem Fenster, dann der Baum. `Press` wird in Systemdialog und Sperre zu `Focus`.
- `keys`: Umschalt darf dazukommen; Super+Alt+S kommt immer; andere Tasten nur als `code 0`.

## 1. Alle Punkte
| Nr | Stand | Was genau noch fehlt |
|---|---|---|
| 5.2a Bedienbaum, `see_part` | fertig | Rest Gerät: Bild-Modell mit echtem Bild |
| W3H-2, 11.24 (a) | fertig | Rest Gerät: erste Frage nach dem Einschalten |
| `modeld.free` | fertig | – |
| 11.24 (c) | läuft (Test) | – |

## 2. Bearbeitet
- **5.2a** (d188fd35b, b9db77406, 7a0964ffd, 1b82c8d9a, 9cbba2cdc, 76bd32263): Protokoll 72–76/50–54, Rechte `ui.sight`, `ui.screen-reader`, Compositor `state/tree.rs`,
  `state/reader.rs`, Apps über `TreeTeller`; selbst gezeichneter Text (Editor, Terminal, Dokumente, Tabellen, PDF) über `set_picture_text`; Bus `capture.tree/at/region`; Helfer
  `see_screen` aus dem Baum, neu `see_part`. WSL: `cargo test` ui, surface, compositor, shell-host, captured, agentd, bus, busd, textview, editor, terminal, doc, sheet, pdf, phone, web
  (t1–t4: zuletzt 0 rot), `ultar-init --test shipped_services`. Gegenproben 16: alle rot wie gewollt (Schwärzung der Antwort, weiter Blick, Unsichtbares, Zeitende, Druck im
  Systemdialog, Tasten des Vorlesers, Namen fremder Tasten, fehlendes Recht, Kennwort auf der Leitung und im Baum, Bilder ungelesen, fünf Apps ohne Zeilen).
  *OFFEN-PLAN:* „24.12.2026 (Welle 4): Bedienbaum App → Compositor → Helfer, `see_part`, Kennwörter nie im Baum (Linux). Fehlt noch: Bild-Modell am Gerät.“
- **W3H-2 / 11.24 (a)** (b16a7e14b): `llm::answer_time` im Vertrag (Denken + Laden + Weg), geliehenes Modell, Helfer eines anderen Geräts und Sprache rechnen damit; ein verschwundenes
  Gerät wird nach 15 s erkannt; Sprache sagt nach 10 s „Einen Moment …“. `modeld.free` nimmt den Platz des Laufwerks, wenn der Ordner fehlt. WSL t5: 837 grün, 0 rot
  (bus, mesh, voiced, modeld, llm-bus, agentd). Gegenproben 5: rot. *OFFEN-PLAN 11.24:* „(a) auch geliehenes Modell und Sprache (Linux); fehlt noch: Gerät.“
