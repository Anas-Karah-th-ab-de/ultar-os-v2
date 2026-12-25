# Handy-Oberfläche (`platform/ultar-mobile`)

Stand: 25.12.2026 (Helfer, Karten über der Navigationsleiste, Tastatur in den Blättern: Zweig `offen/w4-ayo`, Linux) / 05.12.2026 · geprüft gegen `main` 4eee87dd · Art: Regel · Gilt: ja (Fassung vom 25.11.2026; Pfade wie `src/model/` meinen `platform/ultar-mobile/`)

Das Handy hat eine **eigene Oberfläche**, getrennt von der des Desktops
(`platform/ultar-desktop`). Kein Oberflächen-Code der einen steckt in der anderen. Gemeinsam sind nur
Bausteine ohne eigene Ansicht:

| Paket | Bereich | Inhalt |
|---|---|---|
| `platform/ultar-ui` | gemeinsam | Werkzeugkasten: Tokens, Widgets, Text, Ereignisse |
| `platform/ultar-shell-host` | gemeinsam | Compositor-Anbindung: Flächen, Eingabe, Wischen, Zeichnen – ohne eigene Ansicht |
| `platform/ultar-lock-core` | gemeinsam | Zustand der Sperre: Stufen, wer entsperren darf, Wartezeit nach Fehlversuchen |
| `platform/ultar-dialog-core` | gemeinsam | Zustand der Systemdialoge: Warteschlange, Fristen, sichere Antworten |
| `system/hal/ultar-hal-system` (`load`) | gemeinsam | Prozessorlast und belegter Speicher |
| `platform/ultar-mobile` | **nur Handy** | Handy-Oberfläche, Handy-Sperrbildschirm, Handy-Systemdialoge |
| `platform/ultar-desktop` | **nur Desktop** | Leiste, Übersicht, Desktop-Sperrbildschirm, Systemdialoge |

Das Layout folgt dem Handy des ersten Ultar OS („Ultar Noir“, Repo `ultar-os`, `crates/ultar-shell`).

## Programme

| Programm | Rolle / Benutzer | Dienstdatei | Aufgabe |
|---|---|---|---|
| `ultar-mobile` | `ui.shell`, 816 | `mobile.toml` | Statusleiste und Navigationsleiste als Panels, Startbildschirm als Hintergrund, Schnelleinstellungen / Zuletzt verwendet / Suche als Blatt zwischen den Leisten; Apps öffnen dazwischen |
| `ultar-mobile-lock` | `ui.lock-screen`, 814 | `mobile-lock.toml` | Sperrbildschirm: Abdeckung und Anmeldung (Kennwort oder PIN); bietet `lock.lock`; entsperrt nur nach `auth.verify` und wenn der gemeinsame Sperrzustand zustimmt; ein Handy ohne Konto öffnet sich nur auf die leere Liste des Anmelde-Dienstes hin – bis er antwortet, fragt die Sperre alle 2 s |
| `ultar-mobile-dialog` | `ui.system-dialog`, 815 | `mobile-dialog.toml` | Systemdialoge als Blatt vom unteren Rand: Berechtigung, Verwalter-Kennwort, Bluetooth-Kopplung, Angebot eines anderen Geräts, „Anzeige behalten?“; bietet `sysdialog` wie `ultar-sysdialog` |

Alle drei gehören zur Ausgabe `phone` (`editions = ["phone"]`); `desktop.toml`, `lock.toml` und
`sysdialog.toml` nur noch zur Ausgabe `desktop`. `tools/vm/make-vmware.sh` legt je Ausgabe (`EDITION`) nur deren Programme ins Abbild.

## Bildschirme

| Bildschirm | Inhalt |
|---|---|
| Sperrbildschirm | Datum, Punktmatrix-Uhr, Hijri-Datum; wartende Mitteilungen nur mit App-Name (nie Kennung) und Anzahl (Inhalt verborgen); Entsperren; Notruf (`call.emergency`, ohne Nummer) wenn das Funknetz ihn tragen kann (`call.state`); Zeile „Verschlüsselt · Startkette geprüft“ nur wenn `security.state` beides belegt; nach oben wischen = Anmeldung |
| Anmeldung | Bild und Name, Feld für Kennwort oder PIN mit Fehler und Wartezeit, Entsperren, Kennwort ↔ PIN, Zurück. Ist niemand angemeldet, stehen die anderen Konten zur Wahl darunter; an einer gesperrten Sitzung sagt eine Zeile, dass andere sich erst nach dem Abmelden anmelden (25.12.2026, OFFEN-PLAN 1.6, `architecture/adr-personen.md`) |
| Statusleiste | Uhr; Schild (Warnfarbe) nur wenn `security.state` Aufmerksamkeit braucht; Netz/Mobilfunk (`modem.summary`)/WLAN/Akku; am Ende bleibt der Platz der Aufnahme-Punkte frei – die Punkte zeichnet der Compositor (`Request::SensorMarks`, Kamera grün, Mikrofon orange, Bildschirm blau) |
| Startbildschirm | Suche oben; Ultar-Zeichen, Punktmatrix-Uhr mit Datum und Hijri-Datum; Karten „Als Nächstes“ und „Gerät“; App-Raster mit 4 Spalten in **Seiten** mit Punkten, in der Reihenfolge der Person, mit **Ordnern** (Name, bis 16 Apps, höchstens 6); Favoritenzeile (Dock, 4 Apps, Telefon am Ende); Knopf „Alle Apps“ neben den Punkten; **Langdruck** auf eine App = Menü: Öffnen, zu den Favoriten / aus den Favoriten, nach vorn / nach hinten, neuer Ordner, in einen Ordner, aus dem Ordner; **Ziehen** einer App (Raster, Favoritenzeile, offener Ordner) verschiebt sie an den Ort, auf den sie fällt; Wisch von der Unterkante = Zuletzt verwendet |
| Schnelleinstellungen | Uhrzeit und Datum, Einstellungen, Ein/Aus-Menü; „Wer nimmt auf“ (App-Name, nie Kennung, mit „Beenden“) und Sicherheitszeile nur bei belegtem Zustand; große Kacheln WLAN (Pfeil → **WLAN-Liste im selben Blatt**, Modell `ultar-netui`: Liste, Verbinden, Kennwort mit Fehlergrund, Trennen, Zustände laden/leer/aus/kein Adapter), mobile Daten, Verbund; runde Schalter (Bluetooth, Flugmodus, Nicht stören, **Dunkel/Hell** über `ultar-look`, Nachtlicht, Energiesparen, Standort, VPN, Taschenlampe) – nur Kacheln mit Fähigkeit; Helligkeit und Lautstärke mit Wert, nur wenn einstellbar; Mitteilungen |
| Zuletzt verwendet | neueste zuerst, öffnen oder schließen, „Alle schließen“ |
| Suche | Zurück, Suchfeld, passende Apps im Raster |
| Alle Apps | jede App nach Namen (auch die in Favoriten und Ordnern), Tipp startet sie, Zurück |
| Helfer (seit 25.12.2026, Entwurf Welle 4, Freigabe des Inhabers steht aus) | Seite mit dem Gespräch dieser Sitzung (Frage, Schritte, wachsende Antwort, Quellen), Feld mit „Senden“/„Stopp“, drei Beispiele, die Zeile zu den Einstellungen; ohne Modell steht dort, wie man eins bekommt. Erreichbar über die Figur, den Knopf neben der Suche und die App „Assistent“ |

Gesten: von der Statusleiste nach unten = Schnelleinstellungen, auf dem Startbildschirm nach oben = Suche,
seitlich = Seiten (Arabisch in Leserichtung). Kacheln richten sich nach der Hardware: ohne Modem keine
mobilen Daten, ohne Bluetooth kein Bluetooth, ohne Akku kein Energiesparen.

Anordnung (seit 10.12.2026, `src/model/home.rs`): die Reihenfolge, Favoriten und Ordner bleiben je Person in
der Datei `home` im eigenen Ordner der Hülle (`--state /data/ultar/mobile`, `mobile.toml` `dirs`); einfache
Zeilen, beim Lesen geprüft (Kennungen nicht installierter Apps werden nicht gezeigt, eine beschädigte Datei gibt die Standard-Anordnung),
geschrieben neben die Datei und umbenannt. Verschieben geht über das Menü (ein Tipp, auch mit Bedienungshilfen) und
seit App-Welle 4 durch Ziehen (`src/model/drag.rs`, `src/app_home.rs` `drop`): auf eine andere App = ihr Platz (die
anderen rücken nach), auf einen Ordner = hinein (ans Ende, höchstens 16), auf eine App der Favoritenzeile = ihr
Platz dort (aus dem Raster nur, solange die Zeile Platz hat), auf den freien Teil der Zeile = letzter Favorit, im
offenen Ordner auf eine andere App = ihr Platz im Ordner; alles andere ändert nichts, und ein seitliches Ziehen ohne
Ziel blättert wie ein Wisch. Entscheidung (selbst getroffen nach Sicherheit und Leistung): kein neuer Gestenweg im
Compositor – das Ziehen nutzt die Zieh-Ziele des Toolkits (`Ui::set_drop_target`, `ActionKind::DragEnded`), eine
App startet beim Ziehen nicht. „Details“ (Store) und „Entfernen“ im Menü fehlen (OFFEN-PLAN 11.15).
Die Schnellkachel „Mobile Daten“ schaltet über `modem.set_data` (belegt in `tests/e2e.rs`).

Reihen einer Seite (seit 25.12.2026, `src/view/fit.rs`, OFFEN-PLAN 7.35 g): so viele, wie zwischen den Karten und der
Favoritenzeile stehen, höchstens vier. Das wird am gebauten Bild gemessen, nicht aus der Bildschirmhöhe angenommen:
Datum in zwei Zeilen, Akku-Karte und große Schrift brauchen Platz. Passt eine Reihe mehr hinein, wenn die Zellen
80 statt 96 Punkte hoch sind und die Abstände 8 statt 12, steht der Bildschirm enger (Tafel `CompactHomeLow`,
Entwurf Welle 4, Freigabe des Inhabers steht aus). Bis dahin lag die Favoritenzeile mit einer vollen Seite unter der
Navigationsleiste (360 × 760) oder unter dem Bildschirmrand (360 × 820); Prüfung `tests/home_heights.rs`: elf
Größen von 360 × 640 bis 430 × 932, drei Sprachen, mit und ohne Akku, ein Favorit wird getroffen.

### Helfer (seit 25.12.2026, OFFEN-PLAN 5.4, 5.3b)

- **Figur** (`program/figure.rs`): ein eigenes Popup der Statusleiste über Startbildschirm und Apps, nur solange der
  Assistent an ist und `assistant.figure` es sagt; ziehen verschiebt sie, der Platz bleibt je Person (`<state>/<konto>/figure`),
  ein Tipp öffnet die Seite, auf der Seite selbst steht sie nicht.
- **Randleuchten**: `Request::HelperSign`, solange er zuhört oder arbeitet (`assistant.glow`, `docs/COMPOSITOR.md` §2c).
- **Vorschlag**: eine Karte über der Navigationsleiste jeder Seite („Machen“ / „Nicht jetzt“), bei „Nicht stören“ nur auf der
  Seite des Helfers. Auf dem Startbildschirm machen ihr die zwei Karten „Als Nächstes“ und „Gerät“ Platz, nie die Apps
  (`src/view/fit.rs`); dasselbe gilt für ein Angebot des Verbunds. Vorher stand jede solche Karte bei voller Seite unter dem
  Bildschirmrand und war nicht zu treffen (`tests/home_heights.rs`, `a_notice_stands_above_the_navigation_bar…`).
- **Tastatur**: Suche, Seite des Helfers und das WLAN-Kennwort bitten den Compositor um die Tasten, sobald ein Feld den Fokus
  hat (`program/sheet.rs`, `Request::ShellFocus`); ein Druck auf die Bildschirmtastatur nimmt sie dem Blatt nicht. Beides
  belegt `tests/helper_e2e.rs` mit echtem Compositor und Bus, Finger und Tasten.

## Woher die Daten kommen (Bus)

| Was | Quelle |
|---|---|
| Apps | `launcher.list`; starten/schließen `launcher.start` / `launcher.stop` |
| WLAN, Flugmodus | `net.state`, `net.wifi`; schalten `net.set_wifi`, `net.set_airplane`; Liste/Verbinden/Trennen `net.networks`, `net.known`, `net.join`, `net.disconnect` (Modell `ultar-netui`, Anfragen im eigenen Faden) |
| Aufnahme-Punkte, Schild | `sensor.camera`, `audio.mic_state`, `mesh.view_state`, `security.state` → `Request::SensorMarks` an den Compositor |
| Aussehen | `ultar-look` (`appearance.theme.effective` …); die Thema-Kachel setzt `appearance.theme` |
| VPN-Kachel | `vpn.state` (nur wenn nutzbar) |
| Bluetooth | `bluetooth.state`; `bluetooth.set` |
| Lautstärke | `audio.state`; `audio.set_volume` |
| Akku | `power.state` |
| Modem vorhanden, Signal | `modem.summary` (die Shell darf `modem.state` nicht lesen) |
| Nicht stören, Nachtlicht, Standort, Energiesparen | `settings.get` / `settings.set` / `settings.changed` |
| Helligkeit | `display.<id>.brightness` (das Panel meldet sich per `settings.set_displays` an) |
| Mitteilungen | `notify.list`, `notify.posted`, `notify.dismissed`; löschen `notify.dismiss` |
| Nächster Termin | `calendar.day`, neu bei `calendar.changed` |
| CPU, RAM | `ultar-hal-system::load` |
| Ein/Aus | `power.restart`, `power.off`, `lock.lock`; „Abmelden“ (`session.sign_out`), wenn noch jemand ein Konto hat – es nennt vorher die offenen Apps. Danach beginnt für die nächste Person eine eigene Hülle (`program/person.rs`) |

## Geräteverbund (Weitergeben)

Wie am Desktop, gleicher Bus-Vertrag (`mesh.send`, Themen Zustand und Fortschritt):
- Schnelleinstellungen: Kachel **Geräteverbund** schaltet den Verbund (`mesh.set_enabled`); ihr Pfeil gibt die
  App im Vordergrund (sonst die zuletzt benutzte) weiter.
- Zuletzt benutzt: jede App hat einen Weitergeben-Knopf; App festhalten und nach oben ziehen tut dasselbe.
- Mehr als ein mögliches Gerät: Auswahlblatt (`CompactMeshSend`), Gerät wählen, Senden oder Abbrechen.
- Antworten (wartet, geöffnet, abgelehnt, keine Antwort, kein Gerät) erscheinen kurz in der Statusleiste.
- Eingehend: Systemdialog `CompactMeshIncoming` (unten).
- Ohne Verbund-Dienst gibt es weder Kachel noch Knopf.

Fenster: die Shell folgt `WindowsChanged`; Home legt Fenster weg, „Zuletzt benutzt“ zeigt sie, ein
App-Symbol holt das vorhandene Fenster nach vorn statt die App neu zu starten.

## Systemdialoge (`ultar-mobile-dialog`)

Gleicher Bus-Vertrag und gleiches Verhalten wie `ultar-sysdialog` des Desktops: meldet `sysdialog` an
(`permission`, `authenticate` mit Verwalter-Kennwort über `auth.verify`, `bt_pair`, `handoff`), fragt
„Anzeige behalten?“ zu jeder offenen Anzeige-Änderung von `settings`, eine Frage nach der anderen; wer
nicht rechtzeitig antwortet, bekommt die sichere Antwort (ablehnen, abbrechen, zurücknehmen). Die
Entscheidungen trifft der gemeinsame Zustand `ultar-dialog-core` (der Desktop nutzt ihn ebenso).

Thema: Sperrbildschirm, Systemdialoge und Hülle folgen `ultar-look` (`program/look.rs`), `--light` gilt nur, bis
der Einstellungsdienst das wirksame Thema genannt hat.

Sicherheitsrahmen: nur der Compositor zeichnet ihn, nur um Flächen der Rolle `SystemDialog` (Recht
`ui.system-dialog`). Im Handy-Modus liegt der Dialog um die Rahmenbreite eingerückt im Arbeitsbereich, damit der
Ring an allen vier Seiten sichtbar ist (`tests/phone_mode.rs`).

Darstellung (Board `CompactMeshIncoming`, `docs/ui/mesh.md` §2.4): eine `SystemDialog`-Fläche unter der
vertrauenswürdigen Titelleiste des Compositors, im Handy-Modus über den ganzen Arbeitsbereich. Oben der
abgedunkelte Teil in der Scrim-Farbe (ein Tipp dort beantwortet nichts), unten das Blatt mit Titel, Text
und Knöpfen in Fingergröße über die ganze Breite – die Hauptaktion **über** der sicheren; der Fokus liegt
auf der sicheren Antwort. Texte unter `mobile.dialog.*` (gleicher Wortlaut wie `dialog.*` des Desktops).

## Aufbau von `ultar-mobile`

| Schicht | Ordner | Aufgabe |
|---|---|---|
| Modell | `src/model/` | Zustand ohne Zeichnen: Apps und Seiten, Schnelleinstellungen, Zeit, Mitteilungen |
| Ansicht | `src/view/` | ein Baum je Bildschirm, in Teilen (Statusleiste, Navigationsleiste, Inhalt); nur `ultar-ui`; Punktmatrix-Uhr in `clock.rs` |
| Flächen | `src/program/shown.rs` | Baum und Bedeutung seiner Knoten: ein Tippen, während dessen der Baum neu gebaut wird, geht auf dasselbe Bedienelement über |
| Klicks | `src/click.rs`, `src/app.rs` | was jeder Knoten bedeutet; Eingabe → Modell → Wirkungen (`Effect`) |
| Programme | `src/program/` | Compositor und Bus: `shell.rs`, `lock.rs`, `dialog.rs`, `bus.rs`, `bus_load.rs` (Fragen beim Start; ein Dienst, der noch fehlt, wird erneut gefragt), `bus_map.rs`, `lock_bus.rs`, `dialog_bus.rs` |
| Systemdialoge | `src/dialog/` | Blatt (`sheet.rs`), Angebot eines anderen Geräts (`handoff.rs`), übrige Fragen (`questions.rs`); `choose` = was ein Tipp für den gemeinsamen Dialogzustand bedeutet |

## Prüfung

Stand: 10.12.2026 · geprüft gegen `main` e65fb01f mit Zweig `claude/project-thread-6cyy4s` (App-Welle 4: Ziehen, Druckfrage im Systemdialog) · Beleg: Linux (`cargo test -p ultar-mobile`: 112 bestanden, 0 fehlgeschlagen)

```bash
cargo test -p ultar-mobile                                              # 112 Tests (dazu Tests in ultar-ril, ultar-powerd, ultar-hal-system, ultar-devd)
ULTAR_MOBILE_OUT=/tmp/mobile cargo test -p ultar-mobile --test render   # Bildschirmfotos als PNG
```

- `tests/render.rs`: jeder Bildschirm und die Anmeldung (Fehler, Wartezeit, PIN) in Arabisch, Englisch,
  Deutsch, hell und dunkel – nichts ragt aus dem Bildschirm, kein Schlüssel bleibt unübersetzt, Arabisch
  läuft von rechts.
- `tests/clicks.rs`: jeder Knopf jedes Bildschirms wird angetippt und muss etwas bewirken; Gesten; jede App
  ist über die Seiten erreichbar; Suche beim Tippen; Ein/Aus-Menü.
- `tests/base_apps.rs`: jede der 15 Apps des Abbilds (`tools/vm/make-vmware.sh` `APPS`) trägt im
  Raster ihren Namen (ar/en/de, nie die Kennung) und startet per Tipp über die Seiten mit der Kennung, die
  der Launcher kennt; der Mikrofonknopf der Suche erscheint nur, wenn der Launcher einen Assistenten führt.
- `tests/arrange.rs`: Langdruck macht einen Ordner, der sich öffnet und einen Namen bekommt; das Menü
  verschiebt eine App und öffnet sie; „Alle Apps“ zeigt jede App und startet eine; eine auf eine andere
  gezogene App nimmt deren Platz und startet nichts; Ziehen legt Apps in einen Ordner und aus der
  Favoritenzeile (echte Fingerereignisse über den gebauten Baum). Die Modellregeln (Grenzen,
  Datei lesen und schreiben, beschädigte Datei) in `src/model/home_tests.rs`.
- `tests/e2e.rs`: echter Compositor (Handy-Bildschirm 360 × 760), echter Bus, Launcher und Anmeldedienst
  als Stellvertreter. Ein Finger tippt Statusleiste, Schalter, Navigationsleiste und eine App (Start über den
  Launcher); der Sperrbildschirm bleibt bei falschem Kennwort zu und öffnet nur mit dem richtigen.
- `tests/dialog_render.rs`: jede Systemdialog-Frage auf 360 × 760 in Arabisch und Englisch, hell und dunkel
  (Deutsch baut auch) – nichts außerhalb, nichts unübersetzt, Knöpfe in Fingergröße, Hauptaktion oben,
  Fokus auf der sicheren Antwort; PNGs mit `ULTAR_MOBILE_OUT`.
- `tests/dialog_clicks.rs`: Annehmen / Ablehnen / Fristablauf (= Ablehnen), Berechtigung, „behalten?“ –
  durch Tipps auf das gebaute Blatt.
- `tests/dialog_e2e.rs`: echter Compositor im Handy-Modus, echter Bus, Dialogprogramm im eigenen Thread; ein
  Mesh-Stellvertreter ruft `sysdialog.handoff`, ein Finger tippt Annehmen (Antwort `accept: true`) bzw.
  Ablehnen (`false`).

Seit 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Linux): das Langdruck-Menü einer App hat am Ende „Details im Store“
und „App entfernen…“ (wie `apps.app` der Desktop-Hülle; Wirkung `Effect::Store`, der Starter öffnet `store://app/<id>`
bzw. `?action=remove`; Apps des Systems sind nicht entfernbar), Test `tests/arrange.rs`
`the_menu_opens_the_apps_store_page_and_its_removal`.

## Aus dem ersten Ultar OS übernommen (dort auf dem A30 erprobt)

| Funktion | Alt (`ultar-os`, `quick.rs`) | Neu (v2) |
|---|---|---|
| Taschenlampe | Oberfläche schrieb als root direkt in `sysfs` | `ultar-hal-system::torch` (gleiche Logik: Samsung `rear_flash`, sonst LED `*torch*`/`*flash*`, nie `*s2mu*`); `ultar-powerd` schaltet über `power.torch`; `ultar-devd-seat` gibt nur diese Datei der Gruppe 819 (`torch_group` in `devd-seat.toml`); Kachel und Knopf auf dem Sperrbildschirm |
| Mobile Daten | Oberfläche schrieb `/run/ultar/mobiledata.on` | `modem.set_data` an den Funkdienst (`ultar-ril`), der dieselbe Datei führt und die Datenverbindung wie bisher aufbaut |
| Zeitzone | Minuten-Abstand als Einstellung | `datetime.timezone.name` → Zonendatei (TZif) oder Tabelle der Zonen ohne Sommerzeit; Mitteilungszeiten in Ortszeit |

## Noch offen

- Auf einem echten Handy (A30) noch nicht gestartet; dafür fehlt der ARM64-Abbild-Weg (siehe `PLAN.md` P11).
- Notruf und Kamera vom Sperrbildschirm: im alten System lief alles in einem Prozess als root. In v2 braucht
  das Telefon einen Notruf-Wählbildschirm als `CallScreen` über der Sperre (nur Notrufnummern) und eine
  Kamera-App; beides gibt es noch nicht, darum werden die Knöpfe dort noch nicht angeboten.
- Sperrbildschirm und Zeitzone: er darf keine Einstellungen lesen und zeigt die Standardzone
  (`Asia/Damascus`), bis ihm die Zone auf einem eigenen, engen Weg gemeldet wird.
- Mitteilungstexte aus fremden Katalogen: unbekannte Schlüssel zeigen den App-Namen statt des Titels (wie am Desktop).
