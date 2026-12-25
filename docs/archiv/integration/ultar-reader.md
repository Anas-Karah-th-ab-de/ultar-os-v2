# ultar-reader – der Bildschirmleser

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (OFFEN-PLAN 1.5, 1.9; Zweig `offen/w4-ober`) · Beleg: Linux (Kistentests, Prozesstest mit echtem
Compositor und echtem Bus, Stimme und Tonserver als Stellvertreter). Kein Lauf in QEMU oder am Gerät.

## Zweck

Liest vor, was die Tasten hat: Fenster, Blätter der Hülle, Systemdialoge, Sperrbildschirm. Arabisch, Deutsch, Englisch;
gemischte Zeilen spricht jede Schrift mit ihrer Stimme. Nichts Gelesenes wird gespeichert, protokolliert oder über den Bus
geschickt; ein Kennwortfeld hat im Bedienbaum keinen Wert, der Leser sagt nur, dass es eines ist.

## Aufbau

Kiste `platform/ultar-reader`:

| Teil | Aufgabe |
|---|---|
| `reader.rs` | was wann gesprochen wird (reine Logik): neues Fenster, Fokus, Änderung am Ort, neue Meldung, Tasten |
| `words.rs` | wie ein Knoten klingt: Name, Art, Zustand, Wert, Platz, Fehler, Erklärung (`ui.role.*`, `ui.state.*` des Baukastens) |
| `echo.rs` | Tippen, Löschen, Schreibmarke, Auswahl in Textfeldern |
| `script.rs` | welche Stimme welches Stück einer Zeile spricht |
| `mouth.rs` | eine Zeile nach der anderen; Unterbrechen beendet sofort und verwirft den Rest |
| `voice.rs` | Sprachausgabe `espeak-ng` als eigener Prozess je Stück; der Ton läuft höchstens 80 ms voraus |
| `service.rs` | Einstellungen, Super+Alt+S, Verbindung zum Compositor (eigener Faden), `reader.state` |

- **Quelle:** der Bedienbaum des Compositors (`docs/COMPOSITOR.md` „Operating trees“, `TreeRequest::Watch`). Recht
  `ui.screen-reader`, nur für den Benutzer 878 (`compositor-rights.toml`).
- **Ton:** eigener Strom beim Tonserver (`/run/ultar/audio/system.reader.sock`, Klasse `Prompt`: dämpft Musik um 9 dB).
- **Bus:** Kennung `system.reader`; hört `settings.changed`, ruft `settings.get`, `settings.accessibility`,
  `settings.set_accessibility` (nur `accessibility.*`), `audio.play`; meldet `reader.state { on, voice }` (gehalten).
- **Dienst:** `rootfs/etc/ultar/services/reader.toml`, Benutzer 878, keine Kernrechte, kein Netz. Ausgeschaltet wartet er
  auf seine Taste und tut sonst nichts (kein Zeittakt).

### Ein- und Ausschalten

Super+Alt+S (immer, auch gesperrt), Einstellungen › Bedienhilfen (`accessibility.screen_reader`), Menü „Bedienhilfen“ am
Sperrbildschirm, Schalter im Installer (gilt ab dem ersten Start). Tempo: `accessibility.reader_rate`, 50 bis 300 %.

### Tasten (alle mit Strg+Alt, nach dem Platz der Taste, nicht nach der Belegung)

| Taste | Wirkung |
|---|---|
| Pfeil nach unten / oben | nächstes / vorheriges Element in Lesereihenfolge; der Tastaturfokus geht mit, Verdecktes rollt in Sicht |
| Pos1 / Ende | erstes / letztes Element |
| Pfeil nach rechts / links | Zeichen für Zeichen, wie das Auge die Zeile sieht (arabischer Text: nach links weiter) |
| Eingabe, Leertaste | auslösen; in Systemdialogen und am Sperrbildschirm nur Fokus, das Drücken bleibt der Person |
| A · W · R · B · H | ab hier vorlesen · wo bin ich · wiederholen · buchstabieren · Hilfe |
| Bild auf / ab | schneller / langsamer |
| jede andere Taste | beendet das Vorlesen (der Leser erfährt nur, dass eine gedrückt wurde) |

## Verhalten und Grenzen

- **Ohne Stimme kein Ton.** `espeak-ng` (GPL-3.0-or-later, eigener Prozess, nichts gelinkt) ist nicht im Abbild. Der
  Dienst meldet `voice: false`; die Einstellungen und ein Hinweis der Hülle sagen es. Ins Abbild kommt sie mit
  `SPEECH_DIR=<Paket espeak-ng>` und `SPEECH_LICENSES=<Lizenztexte>` (`tools/vm/make-vmware.sh`, braucht `GPU_RUNTIME`);
  die Lieferkettenprüfung verlangt dann die Lizenztexte. Ob das Paket ausgeliefert wird, entscheidet der Inhaber.
- Fremde Fenster ohne Bedienbaum (Windows-, Linux-Apps): der Leser sagt, dass er den Inhalt nicht lesen kann.
- Während der Installation selbst liest er nicht: dort laufen weder Tonserver noch Bus.
- Am Handy fehlt eine Bedienung ohne Tastatur (Berühren zum Vorlesen); Ein- und Ausschalten, Fokus und Meldungen gehen.
- Kein Braille.

## Prüfung

- `cargo test --locked -p ultar-reader` (Linux, 24.12.2026): 22 Kistentests; `tests/process.rs`: ein Fenster des Baukastens
  wird vorgelesen, Tippen gesprochen, das Kennwort nicht, die Tasten gehen durch und lösen den Knopf aus, Tempo wird
  gespeichert, Super+Alt+S schaltet aus und ein.
- `ultar-settings --test reader`, `ultar-desktop` `model::notes`, `lock::access`.
- Gerät: `espeak-ng` nach `/pkg/espeak-ng` legen, Super+Alt+S drücken: „Bildschirmleser an“ ist zu hören.

## Offen

- siehe OFFEN-PLAN 1.5, 1.9 – Freigabe von `espeak-ng` im Abbild (Inhaber), Lauf in QEMU und am Gerät.
