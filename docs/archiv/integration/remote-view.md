# Fernansicht (Verbund-Punkt C1)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 · geprüft gegen den Zweig `offen/w4-verbund` (Basis `main` mit Welle 3; `ultar-screend` läuft nur bei Bedarf, Zweig `offen/w4-kernb`) · Beleg: Linux (Prozess-Test mit zwei Geräten auf einem Rechner, `tools/view-e2e`); auf zwei echten Geräten nicht gelaufen

## Zweck

Den Bildschirm oder ein Fenster eines anderen eigenen Geräts sehen und bedienen. Das angesehene
Gerät (die **Quelle**) entscheidet: Nur ein gekoppeltes Gerät mit dem Recht „Dieses Gerät
steuern“ (`Right::Control`, nach dem Koppeln aus) darf fragen, und die Person an der Quelle
sagt vorher im Systemdialog Ja und wählt, **was** gezeigt wird: den ganzen Bildschirm oder eines
ihrer Fenster. Ohne dieses Ja wird nichts aufgenommen und nichts übertragen.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Bildschirmdienst | `system/services/ultar-screend` | liest den Bildschirm oder das eine Fenster vom Compositor, schickt nur geänderte Rechtecke, gibt Zeiger, Tasten und Text des Betrachters an den Compositor |
| Compositor | `platform/ultar-compositor` (`state/capture.rs`, `state/viewer.rs`, `viewed_frame.rs`) | Bild eines Fensters (`CaptureWindow`), Eingabe des Betrachters (`ViewerInput`), blauer Rahmen um das, was jemand sieht |
| Verbund | `system/services/ultar-mesh` (`view.rs`, `viewbus.rs`, `codec.rs`) | Sitzung, Rahmen, Flusssteuerung, Rechte, Journal |
| Vertrag | `system/core/ultar-bus/src/messages/mesh_view.rs` | Aufrufe, Themen, Eingabewörter |
| Dialog | `platform/ultar-dialog-core/src/offer.rs`, `platform/ultar-desktop/src/dialog/handoff.rs` | die Frage und die Wahl (Bildschirm oder Fenster) |
| Hülle | `platform/ultar-desktop/src/view/watched.rs`, `platform/ultar-mobile/src/view/watched.rs` | Pille „… sieht zu“ mit „Beenden“ |
| Betrachter | `apps/ultar-remote` | Fenster: Geräteauswahl, Bild, Werkzeugleiste, Zustände |

`ultar-screend` läuft als eigener Benutzer (843) mit genau zwei Rechten beim Compositor:
`ui.capture` und `ui.remote-input` (`rootfs/etc/ultar/compositor-rights.toml`). Ein Kernrecht hat er
nicht mehr: `input_inject` und die virtuellen Eingabegeräte (`/dev/uinput`) sind seit dem 24.12.2026
weg, die Eingabe führt der Compositor selbst aus. Der Dienst startet nicht mit dem System: das Thema
`mesh.state` weckt ihn (`rootfs/etc/ultar/services/screend.toml`), und er bleibt, solange der Verbund an
ist und ein gekoppeltes Gerät das Recht „Dieses Gerät steuern“ hat oder eine Sitzung läuft; sonst endet
er nach 60 s ([dienste-bei-bedarf.md](../architecture/dienste-bei-bedarf.md), Prüfung
`tools/wake-e2e`). Den Bildschirm nimmt er erst auf,
wenn der Verbund eine Sitzung meldet.

Die App `ultar-remote` steht in `tools/release/apps.list`, im Abbild-Bau (`tools/vm/make-vmware.sh`) und im Test
`system/core/ultar-launcher/tests/app_manifests.rs`.

### Ablauf

1. Betrachter ruft `mesh.view_start` (Gerät). Der Verbund sendet `ViewStart`.
2. Die Quelle prüft: gekoppelt, `Control` erlaubt, keine andere Sitzung. Sonst `ViewRefuse`.
3. Der Verbund der Quelle fragt die Person (`sysdialog.handoff` mit der Stufe `RemoteView`, Name des
   Betrachters als Datum). Der Dialog holt die Fensterliste vom Compositor (höchstens 300 ms) und bietet
   „Ganzer Bildschirm“ (gewählt) und bis zu acht Fenster an, das vorderste zuerst; bis zu drei stehen auf
   Karten, mehr in je einer Zeile. Ohne Antwort binnen einer Minute oder bei „Ablehnen“: `ViewRefuse`.
4. Bei „Erlauben“ geht die Wahl mit der Antwort zurück (`HandoffDecision.window`), der Verbund
   veröffentlicht `mesh.view_serve` (`Begin` mit dem Fenster). `ultar-screend` nimmt auf, ruft binnen 8 s
   `mesh.view_ready` (Größe) und schickt eine Benachrichtigung mit „Beenden“. Der Verbund sendet
   `ViewAccept` und veröffentlicht `mesh.view_state` (wer zusieht, ein Fenster oder alles).
5. Bildstücke: `mesh.view_picture` → `ViewFrame` (Rechteck, QOI-artig verlustfrei kodiert).
   Der Betrachter bestätigt mit `ViewAck`.
6. Eingabe: `mesh.view_input` → `ViewInput` → `ServeEvent::Input` → `Request::ViewerInput` an den Compositor.
7. Ende: `ViewStop` von jeder Seite, Sperrbildschirm oder Wechsel der Person davor (`locked`),
   das gezeigte Fenster schließt, Verbindungsverlust, Entzug des Rechts `Control` oder Entkoppeln.

### Ein Fenster statt des ganzen Bildschirms

* Der Betrachter bekommt nur den Inhalt dieses Fensters und seiner Menüs, auch wenn ein anderes davor
  liegt oder es verkleinert ist (dann, was die App zuletzt zeichnete). Titelleiste, andere Fenster, Leiste
  und Benachrichtigungen sieht er nicht. Systemdialoge und geschützte Fenster haben für ihn kein Bild.
* Seine Hand bleibt im Fenster: Ein Druck an einer Stelle, die ein anderes Fenster verdeckt, geht nirgends hin;
  Tasten und Text kommen nur an, solange in dieses Fenster getippt wird; Kürzel des Desktops (Super,
  Alt+Tab) bleiben aus. Ein Ziehen, das im Fenster begann, darf hinausgehen.
* Ändert das Fenster (oder der Bildschirm) seine Größe, meldet `ultar-screend` `mesh.view_ready` mit
  der neuen Größe noch einmal; der Betrachter beginnt ein neues Bild. Schließt das Fenster, endet die Sitzung.

### Wer zusieht, sieht man

* **Rahmen:** Solange ein Betrachter etwas sieht, zeichnet der Compositor einen blauen Rahmen
  (`ColorRole::Info`, 4 Punkte) an die Ränder des Bildschirms oder innen um das Fenster – ohne Zutun der
  Hülle, auch wenn sie abstürzt.
* **Pille** (Tafel ViewWatched, Entwurf Welle 4, Freigabe des Inhabers steht aus): oben in der Mitte über
  allen Fenstern: „KM One sieht zu · Ein Fenster“ und **Beenden** (`mesh.view_stop`). Auf dem Telefon eine
  Pille unter der Statusleiste und „Beenden“ in den Schnelleinstellungen. Quelle ist `mesh.view_state`.
  Solange die Pille steht, erscheint die gleich lautende Benachrichtigung des Dienstes nur in der Liste.
* Auf beiden Geräten steht außerdem das Zeichen S34 in der Leiste.

### Bild

Der Differ teilt den Bildschirm in 64-Pixel-Kacheln und fasst bis zu vier nebeneinander
liegende zu einem Rechteck zusammen (höchstens 64×256 Pixel, bis `MAX_PIXELS` = 128×128
Pixel je Rahmen nach der Zerlegung durch den Verbund). Eine Kachel gilt erst als bekannt,
wenn der Verbund das Rechteck **angenommen** hat; ein verworfenes Rechteck wird daher von
selbst wiederholt. Das Tempo ist höchstens 30 Bilder/s, im Leerlauf bis 250 ms, bei
langsamer Verbindung bis 500 ms (`pace.rs`).

### Flusssteuerung

Höchstens `WINDOW = 4` Rahmen sind unbestätigt unterwegs. Ist das Fenster voll, nimmt der
Verbund das Rechteck nicht an (`PictureTaken { taken: false }`); `ultar-screend` puffert
nichts und versucht es beim nächsten Blick erneut, mit größerem Abstand. Der Speicher
bleibt damit unabhängig von der Verbindung begrenzt. Der Betrachter prüft jedes Stück
gegen die angenommene Bildgröße; der Dekoder lehnt Köpfe über `MAX_PIXELS` ab.

### Betrachter (`ultar-remote`)

Geräteauswahl aus `mesh.state` (gekoppelt und erreichbar), Warten auf das Ja (90 s),
Bild eingepasst mit Rändern (weich oder scharf), Werkzeugleiste: Beenden, Vollbild (F11 ist lokal),
„Tasten senden“ (Strg+Alt+Entf u. a.), Bildqualität. Zustände: Auswahl, Warten, Läuft, Abgelehnt,
Beendet, Gesperrt, Verbindung verloren, jeweils mit „Nochmal versuchen“. Arabisch zuerst, dazu en und de.

* **Zeiger** und Rad über dem Bild gehen zum anderen Gerät; Bewegungen werden pro Blick zu einer
  zusammengefasst.
* **Tastatur:** Jede Taste gehört dem anderen Gerät, auch Tab und die Eingabetaste. Ausnahmen: F11
  (Vollbild) und **Strg+Alt+Pos1**, das zur Werkzeugleiste geht; Escape oder ein Klick ins Bild gibt die
  Tastatur zurück.
* **Text:** Ein getipptes Zeichen reist als Zeichen (`RemoteInput::Text`), in jeder Schrift und unabhängig
  von der Belegung des anderen Geräts – auch was als Ganzes kommt: die arabische Taste „لا“, ein
  zusammengesetzter Akzent, die Bildschirmtastatur. Der Compositor drüben gibt es in das Textfeld; wo keines
  ist (ein Spiel, eine Liste), kommt es als die Taste, auf der das Zeichen steht.
* **Kürzel und Steuertasten** reisen als Tastennummern einer US-Tastatur und werden drüben auch so gelesen:
  Strg+Z bleibt Strg+Z, auch wenn dort die deutsche Belegung eingestellt ist.
* **Finger** (Tablet): Tippen ist ein Klick, ein wandernder Finger zieht, langes Drücken (0,5 s) ist die rechte
  Taste, zwei Finger drehen das Rad. Nach der ersten Berührung des Bildes hat die Leiste den Knopf „Tastatur“ für
  die Bildschirmtastatur.

### Weitergeben

Für Geräte ohne Anzeige ist die Stufe `RemoteView` in den Übergabe-Angeboten freigeschaltet
(`system/services/ultar-mesh/src/handoff.rs`).

## Verhalten und Grenzen

### Sicherheit

* Rechte: `Control` für Rahmen und Eingabe, geprüft bei jedem Rahmen, nicht nur beim Start.
* Nur `system.screend` darf `view_ready`, `view_picture`, `view_locked` rufen; Stopp darf
  die Shell oder `system.screend` (Knopf der Benachrichtigung). Regeln in `bus-policy.toml`.
* Beim Compositor darf nur `ui.remote-input` ein Fenster aufnehmen und Eingaben ausführen lassen; das Recht hat
  allein `ultar-screend` (Benutzer 843).
* **Sperrbildschirm:** Solange die Sitzung gesperrt ist, führt der Compositor keine Eingabe eines Betrachters aus und
  liefert kein Bild; der Dienst wertet das nach 2 s als gesperrt: Sitzung endet mit `locked`, nichts wird getippt.
  Wechselt die Person davor oder sitzt niemand mehr davor (`session.state`), endet sie sofort.
* Endet der Dienst oder die Sitzung – auch durch Absturz –, lässt der Compositor gehaltene Tasten und Knöpfe los.
* Text eines Betrachters trägt nie Steuerzeichen (`RemoteInput::parse`), je Ereignis ein Zeichen.
* Journal: `mesh.view_ask`, `mesh.view_incoming`, `mesh.view_serving`,
  `mesh.view_end_viewer`, `mesh.view_end_source`, `screend.begin`, `screend.end`.
* Bildschirminhalt und Eingabe laufen nur durch den verschlüsselten Verbundkanal.

### Grenzen

* Der Bildschirm (oder das Fenster) wird je Blick vollständig aufgenommen (der Compositor liefert keine
  Schadensliste); der Differ spart nur die Übertragung.
* Bei mehreren Bildschirmen sieht und bedient der Betrachter den Hauptbildschirm.
* Die Fensterwahl gibt es im Dialog des Desktops; das Telefon zeigt immer seinen ganzen Bildschirm.
* Eine Taste kommt als Druck und Loslassen in einem; eine im Betrachter gehaltene Taste wiederholt sich drüben,
  bleibt dort aber nicht gedrückt (Spiele).
* Läuft drüben eine App im Vollbild, bedeckt der Rahmen ihre äußersten 4 Punkte.

## Prüfung

* **`tools/view-e2e`** (Tools-Bereich, weil Dienste und Apps einander nicht abhängen dürfen): zwei Geräte auf einem
  Rechner, beide mit der ausgelieferten Busrichtlinie. Echt sind Compositor (ohne Bildschirm), `ultar-mesh`,
  `ultar-screend`, der Systemdialog und der Betrachter `ultar-remote`. Die Person am einen Gerät wählt im Dialog mit
  der Tastatur ein Fenster; sein Bild kommt pixelgleich an; Klick und „سلام لا“ von der arabischen Tastatur des anderen
  Geräts landen in Knopf und Textfeld; das Fenster wird größer; nach neun Sekunden geht alles weiter; „Beenden“ der
  Hülle beendet; ein Nein wird als abgelehnt gemeldet. Zweiter Test: ganzer Bildschirm, bis niemand mehr davor sitzt.
* `ultar-compositor` `tests/remote_view.rs`: Bild eines verdeckten Fensters mit Menü, Rechte, Hand bleibt im Fenster,
  Kürzel, Text in jeder Schrift, deutsche Belegung, Sperre, Loslassen am Ende, Rahmen.
* `ultar-mesh`: Codec (Rundlauf, Größe, feindlicher Kopf), Sitzungszustand, Rechte, Entzug, Verbindungsverlust
  (`tests/view.rs`), kein zweiter Kanal zu einem verbundenen Gerät (`tests/network.rs`).
* `ultar-screend`: Differ, Takt, Eingabeschritte, Engine (Sperre, Wiederholung, neue Größe), zwei Verbundknoten
  Ende-zu-Ende (`tests/e2e.rs`), echter Compositor (`tests/compositor.rs`).
* `ultar-remote`: Tasten, Text, Finger (`tests/touch.rs`), Skalierung und Zeigerabbildung, Fenster in allen Zuständen,
  ar/en × dunkel/hell, Katalog-Gleichheit, Klicks.
* Dialog und Pille: `platform/ultar-desktop/tests/{remote_view_dialog,signs,signs_shots}.rs`,
  `platform/ultar-mobile/tests/watched.rs`; Bilder in `platform/ultar-desktop/tests/snapshots/{dialog-view,view-watched}*.png`.
* 25.12.2026, Linux: alle genannten Tests grün. Gegenproben (Änderung zurückgebaut, Test rot): Text als US-Tasten, die
  Frist von 8 s, die der Verbund nach dem ersten Bild nicht löschte (die Sitzung endete an der Quelle, der Betrachter
  sah ein stehendes Bild), der Zweitkanal, verdeckte Stelle, deutsche Belegung, Taste „لا“ ohne Feld.

## Offen

- siehe OFFEN-PLAN 6.2 – zwei echte Geräte (Voraussetzung für einen Lauf der Fernansicht).
- siehe OFFEN-PLAN 6.7 – Fernansicht (Freigabe der Tafeln, Lauf auf zwei Geräten).
