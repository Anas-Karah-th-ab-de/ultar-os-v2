# ultar-pdf – der PDF-Leser

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Verlassen ohne Verlust, Speichern im Hintergrund; Zweig `offen/w3-datei`, Linux) · 23.12.2026 (Optionsfelder, Listen, Entfernen, 11.3; Zweig `offen/prod-apps2`, Linux) · 23.12.2026 (OFFEN-PLAN 5.3c: Suche in allen Dokumenten; 5.11: Dienst in der Zelle unter dem echten Starter, QEMU; Zweig `offen/prod-hlf2` auf `main`-Schnitt 5b958fc7d) / 23.12.2026 (OFFEN-PLAN 5.11: Dienst `--helper` für den Helfer, Zweig `offen/prod-helfer` auf `main` e344c63c, Linux) / 10.12.2026 · geprüft gegen `main` e65fb01f mit Zweig `claude/project-thread-6cyy4s` (Bearbeiten, Nachtmodus, digitale Signatur, Drucken) · Beleg: Linux (Unit-, Ablauf-, Klick-, Bearbeitungs-, Druck-, Fenster- und Zeittests, gelaufen am 10.12.2026 im Container)

## Zweck

`apps/ultar-pdf` zeigt PDF-Dateien des Nutzers: fortlaufende Seiten, Zoom, Suche mit Arabisch-
Normalisierung, Text markieren und kopieren, Vorschaubilder und Gliederung. Seit 10.12.2026 ändert er
das Dokument auch: Text farbig markieren, Notizen, eine Unterschrift von Hand, Textfelder und
Kontrollkästchen ausfüllen, digital signieren (PAdES, mit dem Schlüssel der Person im Dienst
`ultar-docsignd`, `ultar-docsign.md`); dazu ein Nachtmodus und Drucken (Dienst `ultar-printd`,
`ultar-print.md`). Der Leser läuft als
Compositor-Client (`UiWindow`) in einer Zelle, liest nur Dateien aus den Orten des Nutzers
(`files://<ort>/<pfad>[#page=N]`) und hat kein Netz. Das PDF wird mit hayro (reines Rust) über
`ultar-office` (`pdf.rs`) gelesen und gezeichnet.

## Aufbau

| Modul | Aufgabe |
|---|---|
| `state`, `layout` | reine Logik: Zoom (50 bis 400 %), Einpassen, Drehen, Seitengeometrie, Lesestelle |
| `text`, `search` | Wörter einer Seite mit Rahmen, Suche seitenweise, Treffer „n von m“ |
| `doc`, `worker`, `cache` | das Dokument, sein Render-Thread und der Bildspeicher mit Byte-Grenze |
| `app`, `app_open`, `app_search`, `app_wants` | Zustand des Fensters: Ansicht, Öffnen, Suche, Wünsche an den Worker |
| `build`, `paint`, `raster` | Widget-Baum, Seitenbild (BGRX in `PixelArea`), Hervorhebungen |
| `input`, `keys`, `touch` | Tasten, Zeiger, Wischen und Zwei-Finger-Zoom |
| `action` | die Handlungen des Helfers (APP-RULES §9) |
| `place`, `service`, `probe` | Orte und Zuletzt-Liste, Mesh-Meldung, Zugriffe für Tests |
| `edit`, `edit_build`, `edit_save` | Bearbeiten: Werkzeuge (Auswahl, Notiz, Unterschreiben), Änderung auf eigenem Thread, Rückgängig, Bearbeiten-Leiste und Fragen, Speichern |
| `edit_sign` | digitale Signatur: Update vorbereiten, Hash an `docsign.sign_pdf`, Signatur einsetzen |
| `print` | Drucken: Knopf und Strg+P, das Dokument wie gezeigt für den gemeinsamen Druckdialog (`apps/ultar-printing`, `ultar-print.md`) |
| `look` | Erscheinungsbild eines Feldwerts: der Text mit `TextEngine` gesetzt und als Glyphen-Umrisse (`m l c h f`) geschrieben; die Umrisse liefert `TextEngine::glyph_outline` (`ultar-ui`), der Leser hängt nicht selbst an einem Schrift-Parser |
| `ultar-office` `pdfedit` (`raw`, `annot`, `form`) | schreibt jede Änderung als inkrementelles Update (PDF 32000-1 §7.5.6); liest Felder und Notizen einer Datei (`PdfDoc::marks`) |

Das Fenster wartet nie auf den Worker. Es schickt einen Wunsch (`Want`: sichtbare Seiten zuerst,
die mittlere zuerst, dann die Nachbarn, Texte, Vorschaubilder); ein neuer Wunsch ersetzt den alten,
sodass beim schnellen Blättern nur gezeichnet wird, was noch jemand sieht. Antworten holt
`App::poll` jede Runde ab. Solange etwas aussteht, fragt die Schleife alle 30 ms, sonst jede
Sekunde. Ein beschädigtes Dokument, das im Parser in Panik gerät, wird als „beschädigt“ gemeldet,
nicht als Absturz.

### Speicher

- Seitenbilder: höchstens 40 MB (`PAGE_BUDGET`), Vorschaubilder höchstens 8 MB; Verdrängung nach
  zuletzt benutzt. Das Manifest erlaubt 120 MB für die ganze App.
- Ein Seitenbild hat höchstens 4 Megapixel (`MAX_PAGE_PIXELS`); bei stärkerem Zoom wird das Bild
  gedehnt gezeichnet (unschärfer), bis ein neuer Ausschnitt gerendert wäre. Es gibt keine Kacheln.
- Der Leser verlangt nie mehr Bilder, als der Speicher zusammen hält (`App::update_wants`):
  sonst würden Seiten gerendert, die sofort wieder verdrängt werden. Diesen Fehler (Dauerschleife
  bei 400 % Zoom, der Worker rendert endlos) hat der Test `perf.rs` gefunden und behoben.
- Seitentexte: bis 96 im Fenster, 128 im Worker.
- Dateien über 512 MB werden nicht geöffnet.

### Manifest und Bus

- `apps/ultar-pdf/ultar-app.toml`: App-Kennung `pdf`, `[open] schemes = ["files"]`, `multi_window = true`; Orte `home`,
  `documents`, `downloads`, `desktop`, `removable`; kein Netz; 120 MB; `[agent] actions = ["open", "go_to_page",
  "search", "copy_text"]`, `confirm = []`.
- Bus-Regel `app.pdf` (`rootfs/etc/ultar/bus-policy.toml`): `launcher.pick`, `launcher.file_offer`, seit 10.12.
  `launcher.save_begin`, `launcher.save_end`, `launcher.file_discard` („Speichern unter“ in eine neue Datei; `pass_fd`
  für `file_offer`, `file_discard`, `save_begin`); seit App-Welle 4 `docsign.sign_pdf` (nur der Hash geht hinaus) und
  `print.printers`, `print.add`, `print.remove`, `print.print` (`pass_fd` für `print.print`: die Auftragsdaten als
  Lese-Ende einer Pipe); dazu wie jede App `mesh.set_activity`. Die Regel erweitert keine
  Rechte an Dateien: das Manifest bindet die Orte ohnehin mit `rw`.
- In `tools/release/apps.list` (`ultar-pdf`, Profil `system`).

### Was die App außerhalb ihres Crates nutzt

`platform/ultar-surface/src/ui_app_input.rs`: Warteschlange `take_touch_events()`. Das
Fenster legt jede Berührung (unten, bewegt, oben, abgebrochen) zusätzlich zur Behandlung durch den
Widget-Baum ab; der Leser braucht sie für Wischen und Zwei-Finger-Zoom auf seinem eigenen Bild.
Die Warteschlange ist begrenzt (`MAX_UNHANDLED`), bestehende Apps sind nicht betroffen.
In `apps/ultar-office/src/pdf.rs`: `OpenError::Unsupported`, `outline()`, `render_limited()`, `marks()`;
`apps/ultar-office/src/pdfedit.rs` mit `raw.rs`, `annot.rs`, `form.rs` (das Schreiben der Änderungen).

## Verhalten und Grenzen

### Öffnen

| Weg | Verhalten |
|---|---|
| Pfad-Argument | `ultar-pdf files://documents/a.pdf#page=3` (auch `$ULTAR_OPEN_URI`, vom Launcher gesetzt) |
| Strg+O und die beiden „Öffnen“-Knöpfe | mit Bus: die Systemauswahl (`launcher.pick` über `platform/ultar-pick`), das Dokument kommt nur lesbar als offene Datei; ohne Bus (Tests, Fenster ohne Bus): das Pfadfeld – Pfad oder URI tippen, darunter die zuletzt geöffneten Dateien (`app:data`, höchstens 12). Ein Dokument aus einer übergebenen Datei kommt nicht in die Zuletzt-Liste |
| Dateien-App | Das Manifest `[open]` nennt das Schema `files`; Dateien öffnet `.pdf` damit |

Standard-App: `Kind::Documents` hat im Starter den Standard `documents`, der keine installierte App ist; dann
antwortet der Starter mit der System-App des Dateityps (`system_app_of_uri`: `.pdf` → `pdf`). Eine von der Person
gewählte, installierte Standard-App gewinnt.

Läuft der PDF-Leser schon, öffnet ein weiteres Dokument ein zweites Fenster, einen eigenen Prozess in derselben Zelle (OFFEN-PLAN
2.7, seit 24.12.2026, `[open] extra_process`). Die Liste der zuletzt geöffneten Dateien liest jeder Prozess vor dem Schreiben neu.

### Bedienung

| Aktion | Tasten / Geste |
|---|---|
| Zoom | Strg+Plus, Strg+Minus, Strg+0 (100 %), Strg+1 (Seitenbreite), Strg+2 (ganze Seite), Kneifen |
| Drehen | Strg+R |
| Blättern | Bild auf/ab, Leertaste (mit Umschalt zurück), Pfeile, Mausrad, Wischen; Strg+Pos1/Ende |
| Seitenfeld | Zahl tippen, Enter (auch arabisch-indische Ziffern) |
| Suche | Strg+F, Enter / F3 weiter, Umschalt+Enter zurück, Esc schließt; „n von m“ im Suchfeld |
| Markieren | Ziehen über den Text; Strg+A alles auf der Seite; Strg+C kopiert, Esc hebt auf |
| Öffnen | Strg+O |
| Bearbeiten | Knopf „Bearbeiten“ in der Leiste blendet die Bearbeiten-Leiste ein: Markieren, Notiz, Unterschreiben, Nächstes Element, Rückgängig, Speichern |
| Greifen und verschieben | mit eingeblendeter Bearbeiten-Leiste: Klick greift, Ziehen verschiebt, Ecken ändern die Größe; Pfeiltasten 8 Punkte (mit Umschalt 1), + und −, Entf löscht, Esc lässt los |
| Speichern, Rückgängig | Strg+S, Strg+Z |
| Nachtmodus | Knopf „Nachtmodus“ in der Leiste, Strg+Umschalt+N |
| Drucken | Knopf „Drucken“ in der Leiste (nur mit Bus), Strg+P |

Die Seite bleibt weiß, auch im dunklen Thema – außer im Nachtmodus, den die Person selbst einschaltet
(Seiten und Vorschaubilder: jeder Farbkanal umgekehrt und in einen Bereich ohne Blendung gedrückt –
weißes Papier wird dunkelgrau, schwarzer Text hellgrau, Bilder behalten ihre Formen, ihre Farben kehren
sich mit um; die Wahl bleibt in `app:data/night` für den nächsten Start). Nur die Oberfläche spiegelt sich in RTL
(das Panel mit Seiten und Gliederung liegt auf der Startseite, im Arabischen rechts). Das Panel
gibt es nur in der Klasse Wide (ab 1024 px), Compact und Medium haben die ganze Breite für die Seite.

- **Bildschirmleser und Helfer** (seit 24.12.2026): das Fenster sagt die sichtbaren Zeilen mit Text der Seite;
  ein Scan ohne Text bleibt ein Bild, das die Texterkennung liest (`Ui::set_picture_text`, `docs/COMPOSITOR.md` §2a); Test
  `tests/said.rs`.

### Zustände

Kein Datei, Laden, beschädigt, Passwort nötig, nicht unterstützt (Verschlüsselung, die hayro nicht
liest), leere Suche („keine Treffer“) – jeder mit Satz und nächstem Schritt in `ar`, `en`, `de`
(`locales/*.ftl`). Das Passwortfenster öffnet dieselbe Datei erneut mit dem Passwort; ein falsches
Passwort fragt noch einmal.

### Handlungen des Helfers (`[agent]`)

`open`, `go_to_page`, `search`, `copy_text`, `find_documents`, `find_files` – alle frei (sie zeigen oder lesen nur, was der Nutzer
von Hand auch kann), `confirm = []`. Jede zeigt eine Meldung („Der Helfer …“). Umgesetzt in
`App::agent(AgentAction)` mit den Antworten `Done`, `NotOpen`, `OutOfRange { pages }`, `Invalid`.
**Über den Bus (seit 23.12.2026, OFFEN-PLAN 5.11, `src/helper.rs`):** dasselbe Programm mit `--helper` öffnet kein Fenster,
sondern bietet dem Helfer den Dienst `pdf` an: `pdf.look` (`search`, `copy_text`). Vertrag `ultar_bus::messages::doc_actions`,
Dienstschleife `ultar_bus::doc_service`. Der Starter startet es nur auf Anfrage in der Zelle der App (`[service]`,
`start = "on-call"`), nach 120 s Ruhe endet es. Jede Anfrage nennt das Dokument als `files://<bereich>/<pfad>`; das
Programm öffnet es selbst und folgt keinem Verweis. `open` und `go_to_page` laufen über den Starter (Fenster mit der Adresse, `#page=N`).
**Suche in allen Dokumenten (seit 23.12.2026, OFFEN-PLAN 5.3c, `src/library.rs`):** `pdf.find` (`find_documents`) sucht Wörter
in PDF, docx, xlsx, csv, txt und md unter Dokumente, Downloads, Schreibtisch und Persönlicher Ordner. Der Index liegt im
eigenen Ordner der App (`library.json`, 0600) und verlässt das Gerät nicht; er wird nur bei einer Frage nachgeführt
(höchstens 25 s je Frage, der Rest beim nächsten Mal), folgt keinem Verweis und lässt versteckte Dateien aus. Seltene
Wörter zählen mehr; zurück kommen Ort, Stelle und ein Ausschnitt.
**Dateien nach dem Namen (seit 25.12.2026, `src/names.rs`):** `pdf.files` (`find_files`) sucht jede Datei, nicht nur
Dokumente, in denselben Orten und auf jedem angesteckten Speicher (`removable/<Speicher>`), auch nach einem Teil des Namens
und mit einem Ordner davor. Gelesen werden nur Namen; Verweise und Verstecktes bleiben außen vor. Höchstens 10 s, 100 000
Einträge und 20 Treffer; was nicht durchgesehen wurde, sagt die Antwort. Tests in `src/names.rs`.
Ein PDF mit Kennwort bleibt für den Helfer zu; ändern kann er keines (`pdf.change` gibt es nicht).

Seit dem 23.12.2026 nennt das Manifest unter `bus`, was die App ruft. Vorher stand dort nichts, und der Starter bindet
den App-Bus nur, wenn etwas genannt ist (`declares_bus`): Systemauswahl, Drucken und Signieren hatten in der
ausgelieferten Zelle keinen Bus (am Code gelesen, nicht am Gerät nachgestellt).

### Bearbeiten (seit 10.12.2026, OFFEN-PLAN 11.3)

| Werkzeug | Bedienung | Was in die Datei kommt |
|---|---|---|
| Markieren | Text auswählen (Ziehen, Strg+A), dann „Markieren“ | Anmerkung `/Highlight` je Zeile mit `QuadPoints` und eigenem Erscheinungsbild (Gelb, Mischmodus `Multiply`, der Text darunter bleibt dunkel) |
| Notiz | „Notiz“, dann auf die Stelle klicken, Text eingeben (bis 2000 Zeichen) | Anmerkung `/Text` mit `Contents`; ein Klick auf eine Notiz zeigt ihren Text |
| Unterschreiben | „Unterschreiben“, mit Zeiger oder Finger zeichnen (bis 64 Striche, 4096 Punkte), „Fertig“ | Anmerkung `/Ink` je Seite, runde Strichenden; „Verwerfen“ nimmt die Striche zurück |
| Textfeld | Klick oder Tippen auf das Feld, Wert eingeben (`/MaxLen` oder 500 Zeichen) | `/V` am Feld (oder an seinem Elternfeld) und ein neues Erscheinungsbild |
| Kontrollkästchen | Klick oder Tippen | `/V` und `/AS` (An-Zustand aus `/AP /N`) |
| Optionsfeld | Klick oder Tippen | `/AS` an jedem Knopf der Gruppe, `/V` an der Gruppe |
| Auswahlliste, Kombinationsfeld | Klick oder Tippen, im Fenster wählen, „Übernehmen“ | `/V` mit dem Wert der Option (nicht ihrer Beschriftung), neues Erscheinungsbild, alter Index `/I` entfällt |
| Anmerkung verschieben, Größe ändern | Zeichnung, Notiz, Stempel, Form oder Textfeld-Anmerkung greifen (siehe unten) | `/Rect` neu, die Punkte der Anmerkung (`InkList`, `QuadPoints`, `Vertices`, `L`, `CL`, `RD`) mit ihr, ihr Aufklappfenster um denselben Weg; das Erscheinungsbild bleibt (jedes Programm passt es in `/Rect` ein) |
| Notiz löschen | Notiz anklicken, „Löschen“ | der Eintrag und sein Aufklappfenster verschwinden aus `/Annots`; gesperrte Notizen bleiben |
| Markierung entfernen | markierten Text auswählen, wieder „Markieren“ | der Eintrag verschwindet aus `/Annots` |
| Unterschriftsfeld des Dokuments | leeres Feld anklicken, Namen eingeben (darf leer bleiben), „Digital signieren“, dann Ja im Systemdialog | dieselbe Signatur, aber `/V` in diesem Feld, mit Erscheinungsbild (Name, Datum, Uhrzeit), `/F 132`; bei `/Lock` ein Verweis `/FieldMDP` und die genannten Felder sind danach gesperrt |
| Digital signieren | „Digital signieren“ (nur mit Bus), dann Ja im Systemdialog | unsichtbares Signaturfeld auf der gezeigten Seite, `/Sig` mit `/SubFilter /ETSI.CAdES.detached`, `/ByteRange` über die ganze Datei, CMS-Signatur (ECDSA P-256) in `/Contents` |

Entscheidungen (selbst getroffen nach Sicherheit und Leistung, Auftrag des Inhabers vom 10.12.2026):

- **Nur anhängen.** Jede Änderung ist ein inkrementelles Update: die alten Bytes bleiben unverändert,
  neue Objekte und ein neuer Querverweis (Tabelle oder unkomprimierter Strom, wie der letzte Abschnitt
  der Datei; `/Prev`, `/Root`, `/Info`, `/ID` übernommen) kommen dahinter. Rückgängig schneidet die
  Bytes auf ihre Länge vor der Änderung – kein Neuschreiben der Datei, keine Gefahr für Inhalte, die
  der Leser nicht versteht. Verschlüsselte Dateien werden nicht geändert (Meldung statt Schaden).
- **Keine eingebettete Schrift.** Der Wert eines Textfelds wird als Glyphen-Umrisse ins
  Erscheinungsbild geschrieben (`look.rs`, Schriften des Systems, auch Arabisch und RTL); andere
  Programme zeigen ihn genauso, ohne dass eine Schriftdatei in das PDF kopiert wird.
- **Ganz oder gar nicht speichern.** Strg+S schreibt die Bytes in eine neue Datei neben der alten,
  synchronisiert und verschiebt sie dann auf die Datei. Hat ein anderes Programm die Datei
  inzwischen geändert (`ultar_office::stamp`), bleibt sie stehen und die Änderungen gehen in eine
  Kopie daneben (Meldung). Ein Dokument, das die Systemauswahl nur zum Lesen übergeben hat, wird
  über „Speichern unter“ in eine neue Datei gespeichert; spätere Strg+S gehen in diese Datei.
- **Nachfrage beim Schließen.** Mit ungespeicherten Änderungen steht „• “ vor dem Titel, und Schließen
  fragt: Speichern, Verwerfen, Abbrechen. Seit 24.12.2026 fragt auch das Öffnen eines anderen Dokuments (Auswahl, Liste,
  Helfer) – vorher gingen die Änderungen dabei still verloren –, und Schließen wartet auf eine Änderung oder ein Speichern,
  das noch läuft (`App::leave_doc`). Ob etwas ungespeichert ist, sagt die Nummer des Zustands (`edit::Steps`), nicht mehr
  die Länge der Datei: eine zurückgenommene und eine neue Notiz gleicher Länge sahen gleich aus.
- **Unterschrift = Tinte, Signatur = Nachweis.** „Unterschreiben“ ist eine gezeichnete Anmerkung und
  beweist nichts. „Digital signieren“ ist eine PAdES-Signatur (B-B): der Leser schickt nur den
  SHA-256 der abgedeckten Bytes, der Dienst `ultar-docsignd` fragt die Person und signiert mit ihrem
  Schlüssel, den der Leser nie sieht (`ultar-docsign.md`). Ist ein Anbieter für Zeitstempel eingetragen
  (ausgeliefert: keiner), sagt der Leser, ob die Signatur einen trägt (B-T). Die Signatur ist die letzte Änderung;
  jede spätere Änderung hängt hinter ihr an, Prüfprogramme melden dann „nach der Signatur geändert“.
  Rückgängig nimmt sie vor dem Speichern zurück.

**Greifen (`src/hold.rs`, `src/hold_build.rs`, seit 24.12.2026; Tafeln `PdfHeld`, `PdfHeldPhone`: Entwurf Welle 4,
Freigabe des Inhabers steht aus).** Nur bei eingeblendeter Bearbeiten-Leiste, damit beim Lesen nichts verrutscht. Die
Leiste zeigt dann den Namen des Gegriffenen und Kleiner, Größer, Löschen, Fertig. Zeichnungen und Stempel behalten ihr
Seitenverhältnis; eine Notiz hat eine feste Größe, ein Klick ohne Ziehen zeigt weiter ihren Text. Am Rand der Ansicht
rollt die Seite mit; auf eine andere Seite geht eine Anmerkung nicht. Am Handy greift das Tippen, erst das nächste Ziehen
verschiebt (vorher blättert der Finger); jede Ecke hat 44 Punkte Griffweite. „Nächstes Element“ geht Felder und
Anmerkungen in Lesereihenfolge durch – so lassen sich auch Formularfelder ohne Zeiger erreichen. Alle Bewegungen
derselben Anmerkung hintereinander sind ein Schritt für „Rückgängig“ und ein Update in der Datei; während ein Update
geschrieben wird, geht die Bewegung weiter und wird danach geschrieben. Nicht angeboten werden Markierungen (sie gehören
zum Text), Felder, Verweise, gesperrte Anmerkungen und solche ohne Erscheinungsbild (der Leser zeigt sie nicht).

**Unterschriftsfelder** (`ultar-office` `pdfedit/sigfield.rs`, Tafel `PdfSignField`: Entwurf Welle 4, Freigabe des
Inhabers steht aus): verlangt das Feld in `/SV` zwingend etwas, das diese Signatur nicht leistet (anderes Verfahren,
Begründung, Zeitstempel, bestimmter Aussteller, Autorensignatur), wird nicht signiert und der Grund gesagt. Der Name im
Feld ist, was die Person eintippt; der Leser fragt den Dienst nicht nach ihrem Namen.

Die Änderung läuft auf einem eigenen Thread („pdf-edit“); das Fenster bleibt bedienbar und zeigt das
Dokument danach aus den neuen Bytes, Seitenbilder anderer Seiten bleiben im Speicher.

### Drucken (seit 10.12.2026, OFFEN-PLAN 11.20)

Strg+P oder „Drucken“ öffnet den Druckdialog mit den Druckern, die die Person hinzugefügt hat. Ohne
Drucker steht gleich das Adressfeld offen („Adresse des Druckers im Heimnetz“). Kopien 1 bis 99. Der
Leser schickt das Dokument, wie es gerade gezeigt wird (Änderungen eingeschlossen): an einen Drucker,
der PDF nimmt, die Datei selbst; sonst zeichnet er jede Seite als PWG-Raster mit 300 dpi (Grau bei
Schwarzweiß-Druckern) auf einem eigenen Thread und schreibt sie in eine Pipe, deren Lese-Ende der
Druckdienst bekommt – nichts wird ganz in den Speicher gelegt. Ein mit Kennwort geöffnetes Dokument geht
nur als Raster hinaus. Hinzufügen und jeder Auftrag fragen die Person im Systemdialog; die Meldung
(gesendet, abgelehnt, Drucker antwortet nicht, Drucker lehnt ab) steht im Dialog und nach dem Senden in
der Bearbeiten-Leiste. Einzelheiten und Grenzen: `ultar-print.md`.

### Verbund

`service.rs` meldet über `ultar_pick::Continued` das offene Dokument und die Seite
(`files://<ort>/<pfad>#page=N`, für eine Datei aus der Systemauswahl `files:///#page=N`), damit „auf dem anderen
Gerät weitermachen“ dieselbe Seite öffnet. Markierungen, Notizen und Formularwerte, die noch nicht gespeichert sind,
gehen nach 1,5 s Ruhe als **Entwurf** mit (`ultar-mesh.md`, „Unsaved changes travel as a draft“).
Ohne offenes Dokument (keine Datei, beschädigt, Passwort) wird nichts gemeldet.

### Grenzen

- Starker Zoom: ein Seitenbild hat höchstens 4 Megapixel und wird darüber gedehnt; der sichtbare Teil kommt danach
  scharf in Kacheln von 1024 Pixeln (`tiles.rs`, höchstens 9 zugleich = 36 MB, die Mitte zuerst; seit 23.12.2026). Auf
  einem 4K-Bildschirm reichen 9 Kacheln nicht für das ganze Fenster: der Rand bleibt gedehnt.
- Auswahl nur innerhalb einer Seite, wortweise.
- Bearbeiten: keine Kennwort- und Dateifelder, keine Listen mit Mehrfachauswahl (sie werden gezählt, aber
  nicht angeboten). Eine Anmerkung bleibt auf ihrer Seite; Markierungen lassen sich entfernen, nicht verschieben. Eine
  Zertifizierung des Dokuments (`/DocMDP`) prüft der Leser nicht: eine Änderung kann sie ungültig machen. Entferntes ist nicht mehr zu sehen, steht aber weiter in der früheren Fassung in der Datei
  (nur Anhängen, siehe oben) – das Entfernen ist kein Schwärzen. Höchstens 2000 Felder, Notizen und Markierungen je
  Dokument werden gelesen.
- Drucken: keine Papierwahl; die Seiten gehen in ihrer eigenen Größe an den Drucker (`ultar-print.md`).
- Der Zustand „nicht unterstützt“ ist als Fall der Fehlerkennung im Code und in der Oberfläche
  umgesetzt, aber ohne eigenes Fixture getestet (hayro öffnet RC4 und AES; ein nicht lesbares
  Verfahren ließ sich ohne Fremdwerkzeug nicht in unter 50 kB erzeugen).
- Pixel-genaue Referenzbilder (Snapshots) sind nicht eingecheckt; die Fenster-Tests prüfen
  Eigenschaften (weiße Seite, Spiegelung, Grenzen), keine Bilddiffs.

## Prüfung

| Datei | Inhalt |
|---|---|
| `src/*.rs` (Unit) | Zoom, Geometrie, Cache, Suche, Berührung, Orte, Tasten, Raster |
| `tests/logic.rs` | Fixtures: Öffnen, Gliederung (arabisch), lateinische und arabische Suche (mit/ohne Tashkeel), Passwort, beschädigt, fehlend, Zoomgrenzen, Drehen, `#page=N` |
| `tests/flow.rs` | Ereignisschleife: Zoom-Tasten, Seitenfeld, Strg+F tippen/weiter/zurück/„n von m“, Ziehen-Markieren und Strg+C, Kneifen/Wischen, Mausrad, Handlungen des Helfers, Passwortfenster, Öffnen/Zuletzt |
| `tests/window.rs` | kopflos gerendert: ar/en × dunkel/hell × Compact/Medium/Wide, Seite weiß, Spiegelung nur der Oberfläche, nichts ragt heraus, alle Zustände |
| `tests/perf.rs` | 300 Seiten: Öffnen und Blättern; 500 Seiten: Speichergrenze; Mausrad/Zoom; Suche in 300 Seiten |
| `tests/pick.rs` | Öffnen aus der übergebenen Datei, Passwort, beschädigte Datei, Fehler, ohne Auswahl |
| `tests/edit.rs` | Bearbeiten im Fenster: Markieren, Rückgängig und Speichern in die Datei; Notiz per Klick setzen und wieder lesen; Unterschrift mit Zeiger und Finger (die Ansicht rollt dabei nicht); Textfeld ausfüllen und Kästchen ankreuzen (dunkle Pixel im Feld); Nachtmodus (dunkle Seite, bleibt erhalten, Strg+Umschalt+N); Nachfrage beim Schließen (Abbrechen/Verwerfen/Speichern); verschlüsselte Datei; Datei aus der Systemauswahl: „Speichern unter“, die gelesene Datei bleibt, spätere Speichern in die neue Datei; digitale Signatur: ohne Dienst kein Knopf, Nein ändert nichts, Ja deckt jedes Byte außer der Signatur ab und die Signatur des Dienstes steht in der Datei. `ULTAR_PDF_OUT=<dir>` schreibt Bilder zum Ansehen |
| `tests/hold.rs` | Greifen im Fenster: Zeichnung mit dem Zeiger verschieben, mit den Pfeiltasten weiter, ein Schritt Rückgängig, gespeichert am neuen Ort; Rollen am Rand; Ecke und Knöpfe ändern die Größe; Notiz verschieben, Klick liest sie; Finger blättert, bis gegriffen ist; alles mit der Tastatur; ohne Bearbeiten-Leiste ändert sich nichts; Schließen gleich nach dem Verschieben behält den letzten Ort; Unterschriftsfeld mit Namen (Dienst fehlt, Ja, schon signiert, gesperrte Felder); Signieren bleibt nach dem Öffnen eines anderen Dokuments möglich |
| `tests/print.rs` | Drucken gegen einen nachgebauten Druckdienst: ohne Dienst kein Knopf; Strg+P, Drucker über die Adresse hinzufügen, Kopien, die Datei Byte für Byte an einen PDF-Drucker; drei PWG-Rasterseiten an einen Drucker ohne PDF, Nein im Dialog druckt nichts; ein Dokument mit Kennwort geht nur als Raster |
| `ultar-office` `src/pdfedit/tests.rs` | Markierung (auch über Text), Notiz und Tinte mit zweitem Update in Folge, Datei mit Querverweis-Strom, gedrehte Seite (`/Rotate 90`), Formular (Wert am Elternfeld, Kästchen an/aus), verschlüsselt, beschädigt, fehlende Seite – jedes Ergebnis wieder mit hayro geöffnet und gezeichnet; Signatur-Update (`sign.rs`: `/ByteRange` über die ganze Datei, Hash, Einsetzen, Lesen); `pwg.rs`: Kopf und Lauflängen des PWG-Rasters; `place_tests.rs`: Verschieben und Größe (Tinte, Notiz mit Aufklappfenster, gedrehte Seite, Linie eines anderen Programms, Gesperrtes); `sigfield_tests.rs`: Signaturfelder (Wert am Elternfeld, `/Lock`, `/SV`) |
| `tests/clicks.rs` | jeder Knopf mit dem Zeiger über den Widget-Baum: Zoom, Einpassen, Drehen, Suchen/Weiter/Zurück/Schließen, Reiter Seiten/Gliederung, Gliederungseintrag, Vorschaubild, „Öffnen“ (Leiste und leeres Fenster), Abbrechen, Adresse bestätigen, Zuletzt-Liste; ohne Dokument sind die Werkzeuge aus |
| `tests/fixtures/` | `mixed.pdf` (2 Seiten, Noto Naskh + DejaVu, ToUnicode, Presentation Forms, arabische Gliederung), `plain3.pdf`, `locked.pdf` (RC4-40, Passwort `ultar`), `broken.pdf`; alle unter 50 kB, erzeugt von `tests/make_fixtures.py` |

Zeitbudget (APP-RULES §8, Release-Bau): Klick/Taste in 50 ms, Start warm bis zum ersten Bild
300 ms. Gemessen mit `cargo test --release -p ultar-pdf --test perf` auf dem Entwicklungs-PC
(WSL, geteilt mit anderen Aufgaben): 300 Seiten, Öffnen bis erstes Bild 78 ms; 400 Seitenwechsel
im Mittel 9,5 ms, schlimmster 17,6 ms; Mausrad schlimmster 11,4 ms, Zoomschritt 9,3 ms;
500 Seiten: Öffnen 36 ms (alle vier Tests grün gegen die 50-ms-Grenze). Im Debug-Bau (`cargo test`) gelten wegen der ungeoptimierten Pixel-
schleifen großzügige Grenzen (5 s statt 50 ms, die Maschine ist geteilt), siehe Kopf von `perf.rs`.

Lauf am 10.12.2026 (Linux, Container, Debug-Bau, Zweig `claude/project-thread-6cyy4s` nach Merge von `main`
bccfa3bb): `cargo test -p ultar-pdf` 90 grün (44 Unit, 4 Klick, 8 Bearbeiten, 12 Ablauf, 10 Logik, 4 Zeit,
2 Auswahl, 6 Fenster); `cargo test -p ultar-office --lib` 65 grün (davon 8 `pdfedit`); `clippy -D warnings`
sauber. Die gerenderten Bilder (Markierung, Notiz, Unterschrift, Formular, Nachtmodus) am 10.12. angesehen.
Die Zeitgrenzen des Release-Baus liefen dabei nicht.

Lauf am 10.12.2026 (Linux, Container, Debug-Bau, Zweig `claude/project-thread-6cyy4s` auf `main` e65fb01f, App-Welle 4):
`cargo test -p ultar-pdf` 95 grün (45 Unit, 4 Klick, 9 Bearbeiten, 12 Ablauf, 10 Logik, 4 Zeit, 2 Auswahl, 6 Fenster,
3 Drucken); `cargo test -p ultar-office` 104 grün (Bibliothek 69 mit `pdfedit`, Signatur-Update und `pwg`); `clippy -D warnings`
sauber. Eine im Test signierte Datei prüften `pdfsig` (gültig, ganzes Dokument signiert) und `openssl cms -verify`; das
PWG-Raster lasen `ippevepcl` und `ippeveps` (CUPS 2.4).

Nicht gelaufen: am Gerät oder auf dem Ultar-Kern (kein Beleg in `docs/STAND.md`).

Handlungen des Helfers über den Bus (23.12.2026, Linux, server3, grün): Unit-Tests in `src/helper.rs` (Seitenspanne, Manifest gleich Vertrag);
`ultar-agentd` `tests/doc_apps.rs` mit dem echten Programm, echtem Broker und den ausgelieferten Bus-Regeln. Nicht unter
dem echten Starter in einer Zelle, nicht in QEMU, nicht am Gerät.

23.12.2026 (Zweig `offen/prod-apps2`, Linux, server1): `ultar-office` `pdfedit` (`a_radio_group_keeps_one_button_and_a_list_one_of_its_options`,
`a_note_and_a_highlight_are_taken_off_the_page_again`, `a_signature_joins_a_form_whose_field_list_is_an_object_of_its_own`),
`tests/edit.rs` (dasselbe mit Klicks). Behoben: Dateien, deren `/Annots` oder `/Fields` ein eigenes Objekt ist (so schreiben
es viele Programme), ließen sich nicht ändern oder signieren („Aufbau nicht lesbar“).

24.12.2026 (Zweig `offen/w4-medien`, Linux, Container): `ultar-office` `pdfedit` 23 grün, `ultar-pdf` `--lib` 55, `edit` 11,
`hold` 10, `clicks` 4, `flow` 12, `leave` 4, `logic` 10, `print` 4, `window` 7 grün. Behoben dabei: nach dem Öffnen eines anderen
Dokuments fehlte „Digital signieren“ (der Dienst hing am alten Dokument); nach jeder Änderung verlor der Knopf mit der
Tastatur seinen Fokus. Nicht geprüft: am Gerät, in Adobe Acrobat.

## Offen

- siehe OFFEN-PLAN 9.2g – ohne Bus fragt der Leser noch nach einer getippten Adresse.
- siehe OFFEN-PLAN 9.2a – `launcher.pick` mit echtem „Dateien“-Fenster.
- siehe OFFEN-PLAN 6.4 – „Dort weitermachen“ zwischen zwei Geräten.
- siehe OFFEN-PLAN 5.11, 5.3c – Handlungen des Helfers und die Suche: Lauf am Gerät.
- siehe OFFEN-PLAN 9.14 – Büro-Apps: Reste.
- siehe OFFEN-PLAN 11.3 – Bearbeiten: Reste (Anbieter für den Zeitstempel, Zertifizierungsstelle der Signatur).
- siehe OFFEN-PLAN 11.20 – Drucken: Beleg an einem echten Drucker.
