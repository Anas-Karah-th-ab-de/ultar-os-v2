# ui-e2e – Stufe 4 der Prüfregelung am echten Gerät

Führt die Pflicht-Szenarien aus `UI-UMBAU-PLAN §6` (S01–S16, S21–S25, S31–S34) am Testrechner aus.
Jeder Schritt ist ein Befehl der Entwickler-Fernsteuerung (`ultar-sshd`). Danach kommen ein Foto
und die Erwartungen: der Zustand über den Bus, der Text auf dem Bildschirm (eigene
Texterkennung), die Helligkeit eines Bereichs oder ein Ausschnitt im Vergleich mit einem
Referenzbild. Am Ende steht ein Bericht als Markdown mit allen Bildern.

Python 3.11 oder neuer (`tomllib`) und Pillow. Andere Pakete braucht es nicht. Läuft auf dem
Bauserver .8, der den Schlüssel für den Testrechner hat.

## Aufruf

```sh
cd tools/ui-e2e
python3 ui_e2e.py pruefe                     # alle Szenario-Dateien prüfen (ohne Gerät)
python3 ui_e2e.py liste                      # welche Szenarien dieses Abbild heute kann, und warum nicht
python3 ui_e2e.py lauf S07 S08 --aus /root/ui/e2e/lauf1
python3 ui_e2e.py lauf --alle                # alle ausführbaren (Gefahren bleiben aus)
python3 -m unittest discover -s tests        # Tests des Werkzeugs (ohne Gerät)
```

| Schalter | Bedeutung |
|---|---|
| `--ziel root@192.168.100.70` `--port 2222` `--schluessel /root/s3ssh/vmkey` | Gerät (Standard: .70 von .8 aus, siehe P0-Bericht §3.1) |
| `--sprung root@192.168.100.8` | über einen Sprungrechner (`ssh -J`), wenn das Werkzeug nicht auf .8 läuft |
| `--erlaube wlan` (mehrfach) | Gefahr freigeben: `wlan`, `neustart`, `sperre`, `sprache`, `abbild`, `konto`, `anzeige`, `ton` |
| `--wert WLAN_NAME=…` | Wert für `${WLAN_NAME}` in Szenarien (Netzname, Kennwort, Testgerät …) |
| `--referenzen-aufnehmen` | Bildausschnitte als neue Referenzen speichern, **nur nach Freigabe der Bilder** |
| `--pause 1.0` | Pause nach jedem Befehl (s), wenn der Schritt keine eigene `warte` hat |

Rückgabe: 0 = kein Szenario rot, 1 = mindestens eines rot, 2 = Aufruf oder Szenario fehlerhaft.
Ausgabe: `bericht.md` plus `<Szenario>-<Schritt>-<Name>.png` (Vollbild) und `_k.jpg` (900 px).

**Was der Bericht heißt:** `grün` = jede Erwartung erfüllt. `grün (Teile übersprungen)` = was
geprüft wurde, ist erfüllt, aber manches ging auf diesem Abbild nicht (etwa Text ohne `lesen`)
→ das ist noch **keine** bestandene Stufe 4. `rot` = ein Schritt oder eine Erwartung ging schief;
das Szenario hört dort auf. Aufräumen und Zurückstellen laufen trotzdem.

## Szenario-Format (`szenarien/SNN.toml`)

```toml
id = "S07"                          # = Dateiname
titel = "Thema dunkel → hell → auto → dunkel"
gegeben = "…"                       # Gegeben/Wenn/Dann wie im Plan
wenn = "…"
dann = "…"
quelle = "UI-UMBAU-PLAN §6 S07"
gefahr = ["wlan"]                   # läuft nur mit --erlaube wlan
nur_anlegen = true                  # angelegt, wird nicht ausgeführt …
grund = "…"                         # … und warum (steht in `liste` und im Bericht)

[[schritt]]
notiz = "Einstellungen › Aussehen"  # steht im Bericht
oeffne = "appearance"               # höchstens eine Aktion je Schritt (siehe unten)
warte = 2.5                         # Pause nach der Aktion (s)
mal = 1                             # Aktion wiederholen (z. B. 16× taste runter)
foto = "start"                      # Foto nach der Aktion (Name im Bericht)
oder = [                            # Ersatzweg, wenn das Abbild die Aktion nicht kann
  { tippen = [0.4856, 0.961], warte = 5.0 },
]
erwarte = [
  { zustand = "appearance.theme", ist = "dark" },          # Einstellung über den Bus
  { dienst = "netd", ist = "running" },                    # Zustand eines Dienstes
  { text = "المظهر", bereich = [0.5, 0.06, 0.85, 0.16] },   # Text im Bild (lesen)
  { text = "org.ultar", fehlt = true },                    # … darf nicht vorkommen
  { hell = [0.10, 0.002, 0.40, 0.02], max = 90 },          # mittlere Helligkeit 0–255
  { gleich = [[…], […]], toleranz = 60 },                  # zwei Bereiche gleich hell (B3)
  { bild = "S09-leiste.png", bereich = [0, 0, 1, 0.03], toleranz = 0.03 },  # Referenzbild
]

[[aufraeumen]]                      # läuft immer, auch nach einem roten Schritt
taste = "alt+f4"
oder = [{ tippen = [0.0047, 0.0463] }]

[[sicherstellen]]                   # am Ende: Zustand prüfen und sonst herstellen
zustand = "appearance.theme"
ist = "dark"
versuche = 3                        # Runden (für Schalter mit drei Stellungen)
sonst = [{ tippen = [0.013, 0.013] }, { tippen = [0.0677, 0.194] }, { tippen = [0.013, 0.013] }]
```

**Aktionen** (= Befehle der Fernsteuerung): `tippen = [x, y]`, `wischen = [x1, y1, x2, y2, ms]`,
`rollen = [x, y, schritte, waagerecht]`, `text = "…"`, `taste = "enter" | "alt+links" | "super"`,
`oeffne = "wifi" | "app:editor"`, `befehl = "…"` (beliebige Zeile), dazu `warte` und `foto` allein.

**Lagen:** Bereiche und Koordinaten sind Anteile 0.0–1.0 des Bildschirms (Werte über 1 gelten als
Bildpunkte). Wo es geht, nutzen die Szenarien `oeffne` und Tasten statt Koordinaten. Feste Lagen
stammen aus dem P0-Bericht §3.4 (1920×1080, RTL, Paket Ultar, Einstellungen maximiert) und
stehen im `oder`-Zweig für Abbilder ohne die neuen Befehle.

**Referenzbilder** liegen in `referenzen/`. Neue nimmt man mit `--referenzen-aufnehmen` auf und
legt sie erst nach Ansicht und Freigabe ins Repo (wie bei Stufe 2). Fehlt eine Referenz, wird die
Erwartung übersprungen, nicht bestanden.

## Was das Gerät können muss

- Entwicklerzugang an: `/data/ultar/entwickler/an`, Schlüssel in `/data/ultar/entwickler/authorized_keys`.
- **Fernsteuerung an:** Einstellungen › Freigabe › „Fernsteuerung für Entwickler“
  (`"sharing.remote_control" = true`). Ohne den Schalter antwortet jeder Steuerbefehl mit
  „Fernsteuerung ist aus …“. Das Werkzeug schaltet ihn nie selbst.
- Gerät am Kabel (eth1). WLAN-Szenarien nur mit `--erlaube wlan`, solange das Kabel steckt.
- Nichts entsperrt das Gerät: Die Fernsteuerung umgeht die Bildschirmsperre nicht. Szenarien mit
  Sperre (S14, S25) brauchen ein Testkonto. Darum sind sie nur angelegt.

### Befehle der Fernsteuerung je Abbild

Das Werkzeug liest die Fähigkeiten aus `ultar-hilfe`. Bei einem Abbild ohne die neuen Befehle
nimmt es die `oder`-Wege.

| Befehl | altes Abbild (bis 1e1526d) | ab Zweig `ui-umbau/e2e` |
|---|---|---|
| `bildschirm` | Pfad wechselt (`/tmp/bildschirm.png` oder `/data/ultar/screen.png`) | immer `/tmp/bildschirm.png`, Antwort `PFAD BxH` |
| `tippen`, `wischen` | ja | ja |
| `rollen X Y N [W]` | – | Mausrad: N Schritte nach unten (negativ: oben), W waagerecht |
| `taste` | nur einzelne Tasten | auch Kombinationen: `strg+alt+t`, `alt+links`, `super`, `f1`–`f12`, `entf` … |
| `text` | nur Latein (US/QWERTZ) | jeder Text, den eine Belegung der Oberfläche tippen kann, auch Arabisch und gemischt. Der Weg wechselt mit Super+Leertaste in die nötige Belegung und danach zurück. Zeichen ohne Taste (Emoji) gibt es als Fehler, nie still verschluckt |
| `oeffne SEITE` | geht auf dem PC nicht („Oberfläche läuft nicht“) | Desktop: über den Launcher (`settings://SEITE`, `app:ID`), wie ein Klick in der Hülle |
| `zustand KEY` | – (Ersatz: `usettings --socket /run/ultar/bus/desktop.sock get KEY`, nur lesen) | Einstellung über den Bus |
| `zustand dienst NAME` | – | Zeile der Dienstverwaltung (`/run/ultar/ctl.sock`, wie `ultar-ctl status`) |
| `lesen` | – | Text auf dem Bildschirm über `capture.text` (eigene Texterkennung, `ultar-ocrd`): `x y b h sicher text` je Zeile |

`oeffne`, `zustand` und `lesen` gehen über die Bus-Steckdose der Hülle (`system.shell`) und
nutzen nur Aufrufe, die die Bus-Regeln dieser Identität erlauben (`settings.get`,
`launcher.start`, `capture.text`). Kein neuer Port, keine neue Regel, kein Setzen von
Einstellungen.
