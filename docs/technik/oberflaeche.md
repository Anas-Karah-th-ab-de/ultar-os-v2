# Oberfläche

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler und Gestalter von Oberflächen

## Zweck

Die Oberfläche zeigt Fenster und Systemflächen und schützt Eingaben. Eine App kann weder den Sperrbildschirm noch einen Systemdialog
nachahmen, bedienen oder mitlesen.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Compositor | `platform/ultar-compositor` | Fenster, Eingabe, Rollen nach Kennung |
| Desktop | `platform/ultar-desktop` | Leiste, Startfläche, Schnelleinstellungen, Benachrichtigungen |
| Sperre und Anmeldung | `ultar-desktop` (`lock/`), `ultar-lock-core`, `ultar-unlock` | Entsperren, Wartezeit nach Fehlversuchen |
| Systemdialoge | `ultar-dialog-core` | Rechtefragen und Bestätigungen |
| Baukasten | `platform/ultar-ui` | alle Bausteine der Oberfläche |
| Tastatur | `platform/ultar-ime`, `ultar-desktop` `osk/` | Bildschirmtastatur. Eine Taste ist so hoch wie ihre Reihe, ihr Zeichen hat die ganze Breite: So ist es auch auf einem Handy zu lesen (`osk/view.rs`). Fenster über den ganzen Schirm enden über ihr, das Feld mit dem Schreibstrich rollt ins Bild; ein Systemdialog und ein Blatt der Hülle rücken so weit hoch, dass sie nichts von ihnen verdeckt; hat ein Blatt dort keinen Platz (die Seite des Handys zwischen den Leisten), wird es niedriger und bekommt seine Höhe zurück, wenn sie geht (`state/sheets.rs`, `tests/ime_keyboard.rs`) |
| Installer | `platform/ultar-installer-ui` | grafische Installation; repariert ein Ultar OS, das schon auf der Platte ist (`repair.rs`, [Ablauf](../INSTALLATION.md#reparieren)) |
| Brücke für fremde Fenster | `platform/ultar-wayland` | Wayland- und X11-Programme |
| Bildschirmleser | `platform/ultar-reader` | liest Fenster, Felder und Meldungen vor, auch am Sperrbildschirm |
| Handy-Oberfläche | `platform/ultar-mobile` | nicht Teil des heutigen Produkts |

![Rechtefrage im Systemfenster](../../tools/release/site/img/shots/permission-en.webp)

*Rechtefrage, hier auf Englisch: Das System stellt sie in seinem eigenen Fenster, nie die App.*

## Regeln

- Farben, Abstände und Größen kommen aus `design/tokens.toml`, nie aus dem Code.
- Jede Fläche hat Zustände für leer, lädt, Inhalt, Fehler, kein Recht und offline.
- Arabisch von rechts nach links ist der erste Testfall.
- Ein Schalter, der nichts bewirkt, wird nicht angeboten.
- Ein Fenster kommt nur mit dem Zeichen der Person nach vorn (Klick, Taste, oder die Hülle bürgt mit `shell.sign`). Ohne Zeichen geht es
  hinter dem benutzten auf, und die Leiste trägt einen goldenen Punkt an der App; ist kein Fenster in Gebrauch, bekommt es die Tastatur.
- Bringt ein Programm seine eigene Fenstergröße mit (Linux, Windows, Android), öffnet das Fenster in der Mitte und liegt ganz auf dem
  Bildschirm, solange es darauf passt (`ultar-compositor/tests/open_size.rs`; Notepad++ in QEMU/KVM, 25.12.2026).
- Ein Fenster im Vollbild (Film, Diaschau) hat den ganzen Bildschirm: Die Leiste darunter wird nicht gezeichnet und nimmt keinen Klick an.
  Öffnet die Hülle etwas mit Tastatur, etwa die Startfläche, ist sie wieder da; Meldungen zeigen sich ohne sie (`ultar-compositor/tests/panel_hide.rs`).
- Zeichnet eine App ihr Bild selbst, sagt sie dem Fenster, was ein Finger darin tut (`UiWindow::set_finger`: Tippen ist ein Klick, Bewegen das
  Rad, ein ruhender Finger markiert oder öffnet das Menü), oder sie liest die Finger selbst (`take_touch_events`). Ohne beides tut er dort nichts.
- Große Schrift, hoher Kontrast, weniger Bewegung und die Doppelklickzeit gelten in jedem Fenster, auch in offenen: `ultar-displayd` sagt
  sie dem Compositor, der jeder App (`AppLook`, `AppEase`; `ultar-compositor/tests/app_look.rs`). Hülle, Sperrbildschirm und Systemdialoge
  folgen ihnen selbst, am Handy mit höchstens einem Viertel größerer Schrift (`ultar-mobile/tests/render_sizes.rs`).
- Jede Uhr geht nach der Zeitzone der Einstellungen (`ultar_i18n::tz`). Das Abbild hat keine Zonendateien; dafür kennt das System alle
  Zonen der IANA-Tabelle mit ihrer heutigen Regel (`zones.txt`, Fassung 2026f, neu erzeugen mit `system/core/ultar-i18n/zones.py`). Einen
  Namen, den es nicht gibt, nimmt der Einstellungsdienst nicht an: Vorher ging die Uhr dann still nach Weltzeit.
- Eine installierte App ist so alt wie ihr Bau, das System darunter wird erneuert. Was der Compositor später dazulernt, bekommt nur ein
  Programm, dessen Begrüßung sagt, dass es Unbekanntes überliest (`Request::Hello`, Fassung 2 seit 25.12.2026); jedes andere hört nur die
  Ereignisse bis `Event::READ_BY_ALL` und läuft damit wie bisher. Vorher endete eine App aus dem Store von vor dem 24.12.2026 beim Start
  (`ultar-compositor/tests/app_look.rs`, `drag_windows.rs`; Linux). Ein neues Ereignis bekommt immer eine eigene Nummer.
- Der Name unter einem Symbol (Symbolansicht und Auswahlfenster von „Dateien“, Fotos der Kamera) hat zwei Zeilen; ein längerer wird vor
  seinem Ende gekürzt, die Endung bleibt zu sehen: „Abrechnung_der_R…2026.xlsx“ (`Overflow::Name`; `ultar-ui/tests/table_marks.rs`,
  `ultar-files/tests/explorer.rs`). Die Symbole einer Reihe stehen auf einer Höhe.
- Ein Systemdialog ist so groß wie seine Frage, höchstens so groß wie der Bildschirm: jede Antwort ist zu sehen, ohne zu rollen
  (`ultar-compositor/tests/open_size.rs`, `ultar-desktop/tests/look_live.rs`).
- Der Compositor staucht und streckt nichts (N-171, 26.12.2026). Ein Blatt oder Menü, das größer ist als sein Platz, endet an dessen Rand;
  zu sehen ist sein Anfang, und Zeiger und Finger treffen die Stelle, die dort gezeichnet ist (`State::whole`). Vorher stand ein zu hohes
  Kalenderblatt gestaucht auf dem Schirm, und Klicks gingen daneben. Auch bei 125 % oder 275 % steht jede Zeile genau einmal da. Unter der
  Lupe berührt ein Finger, was er sieht, und danach rückt die Lupe dorthin (`ultar-compositor/tests/larger_than_room.rs`, Linux).
- Ein Klick gilt dem, was beim Drücken dort stand. Baut eine App ihre Seite von selbst neu (Meldung eines Dienstes, Messwert, Ende einer
  Arbeit), wartet sie damit, solange die Person etwas hält oder ein Menü offen ist (`Ui::is_busy`, `Rebuild` in `ultar-ui`; ein Druck
  hält höchstens 5 s auf). Balken, Bilder und Ton laufen weiter. Kann die Seite trotzdem wechseln, nennt ein Knopf seine Sache beim
  Namen, nie ihren Platz in der Liste. `static_checks.py` (Teil `hold`) meldet eine App, die nicht wartet.
- Öffnet sich ein Fenster unter dem ruhenden Zeiger, erfährt es vom Zeiger vor dem Knopf (`State::meet_pointer`, seit 26.12.2026). Davor
  ging der erste Klick verloren, wenn die Maus sich nicht bewegt hatte: GTK und Android-Apps verwerfen einen Knopf an einer Fläche, die der
  Zeiger nie betreten hat (`ultar-compositor/tests/input_routing.rs`).
- Menüs der Hülle (Beenden, Auswerfen, Papierkorb) folgen ihrer Sache, wenn sich die Liste ändert, und schließen mit ihr. Verlässt eine
  Systemfrage den Bildschirm, nimmt die nächste 500 ms lang keinen Klick an: ein Doppelklick beantwortet nur eine Frage.
- Geht eine Zeile mit „Auswerfen“ oder „Vergessen“ weg, rückt die nächste unter den Zeiger. Darum behalten die Zeilen ihre Reihenfolge,
  Neues kommt darunter, und der Knopf einer Zeile, die gerade erst dorthin gerückt ist, zählt 500 ms lang nicht (`Rows` in `ultar-ui`).
  Eine Rückfrage, die ihre Zeile beim Platz nennt, hält die Liste dahinter an, bis sie beantwortet ist (Einstellungen).
- Findet eine Suche etwas, während die Maus über der Seite steht, bleibt unter ihr, was dort steht (Einstellungen › WLAN, `app/places.rs`):
  Die Seite rollt um das, was darüber dazukam, und behält unten so viel Platz, wie vorher frei war. Tippt ein Finger, zählt 500 ms lang nur,
  was schon vorher dort stand. Eine neue Suche leert die Liste nicht; ihr Knopf zeigt, dass sie läuft.
- In einem Kennwortfeld führt die Tabulatortaste gleich zum nächsten Feld, Umschalt+Tab hält zuerst auf dem Auge. Was man dort tippt,
  schreibt nichts: Vorher stand das wiederholte Kennwort als Punkte hinter dem ersten (`ultar-ui/tests/round4.rs`).
- Über einem Feld für ein Kennwort oder eine PIN steht, wessen es ist (`ultar-mobile/tests/whose_secret.rs`). Bei der Anmeldung steht das
  Auge neben dem Feld (`TextField::eye_beside`); es zeigt das Kennwort nur, solange es gedrückt ist. Ein Blatt vom unteren Rand trägt oben
  in der Mitte seine Marke; sie hat keine Funktion.
- Der Bildschirmleser sagt von einer Wahlkarte alles, was darauf steht: Name, Hinweis und was die Wahl bewirkt. Bis zum 26.12.2026 fehlte der
  zweite Satz; wer nichts sieht, erfuhr nicht, dass „Ganzen Datenträger verwenden“ alles löscht (`ultar-ui/tests/w9_board_bricks.rs`).
- Eine neue Fläche braucht einen freigegebenen Entwurf in `design/boards`. Was schon gebaut und noch nicht freigegeben ist, liegt in
  `design/entwuerfe`: 16 Tafeln (26.12.2026).
- Die Regel für Fenster ohne Zeichen ist unter Linux geprüft (25.12.2026, `ultar-compositor/tests/without_sign.rs`), am Gerät offen.
- Die Sperre hebt sich nie über dem Schreibtisch einer anderen Person.

## Was nur der Hülle zusteht

Diese Anfragen an den Compositor nimmt er nur von einem Programm mit dem Recht der Hülle an (seit 25.12.2026, Linux):

| Anfrage | Wirkung | Prüfung |
|---|---|---|
| `Places` | sagt, wo Fenster stehen (App, Lage als Anteil der Arbeitsfläche, Bildschirm, Arbeitsbereich; kein Titel), und stellt sie dorthin; ein Fenster, das erst öffnet, bis zu einer Minute später gleich an seinen Platz. Bei Sperre nichts | `ultar-compositor/tests/window_places.rs` |
| `HelperSign` | ruhiges Licht am Rand der Bildschirme, solange der Helfer zuhört oder arbeitet, nie bei Sperre oder Systemdialog; nennt das Popup, das bei ausgeblendeter Leiste stehen bleibt | `tests/helper_sign.rs` |
| `ShellFocus` | gibt einem Blatt der Hülle die Tasten; ohne sie erreicht weder die Tastatur noch die Bildschirmtastatur ein Feld darin. Ein Druck auf die Bildschirmtastatur nimmt sie ihm nicht | `tests/ime_keyboard.rs`, `ultar-mobile/tests/helper_e2e.rs` |
| `SurfaceOnOutput` | stellt Hintergrund oder Leiste auf einen anderen Bildschirm; ein Fenster, das dort den ganzen Platz nimmt, lässt der Leiste ihren | `tests/placed.rs` |
| `WindowToOutput` | bringt ein Fenster auf einen anderen Bildschirm (Fenstermenü) | `tests/window_menu.rs` |
| `WindowBeside` | ein Fenster füllt die Hälfte neben einem angedockten; das Ereignis `FreeHalf` sagt der Hülle vorher, dass sie frei ist | `tests/beside.rs` |

Welche Texte und Knöpfe ein Fenster hat, sagt nur seine App, nur dem Compositor und nur auf Frage des Vorlesers oder des Helfers
(`proto/tree.rs`); ein Kennwortfeld hat darin keinen Inhalt. Gefragt meldet die App sie vor jedem Zeichnen, auch wenn sie selbst etwas
geändert hat (`ultar-compositor/tests/tree.rs`). Zeilen, die eine App in ein Bild zeichnet, kann sie als Schaltflächen anbieten
(`PictureText::press`, gemeldet als `Selected` am Bild); eine Zeile, die sagt, wie es steht, liest der Vorleser bei jeder Änderung vor
(`Text::live`; `ultar-ui/tests/a11y_act.rs`).

## Mehrere Bildschirme

Jeder Bildschirm zeigt das Hintergrundbild. Mit „Leiste auf Bildschirmen: alle“ (`bar.displays`) hat jeder eine eigene Leiste, die sich
für sich verbirgt; was man dort öffnet, geht auf demselben Bildschirm auf. Symbole, Dock und Meldungen bleiben auf dem Hauptbildschirm.
Das Farbprofil gilt je Bildschirm; „Farbverwaltung“ aus (`colour.management`) schaltet alle ab. Geprüft am 25.12.2026 unter Linux
(`ultar-desktop/tests/e2e_displays.rs`) und in QEMU/KVM mit zwei Bildschirmen (Tor „APPS-FUNKTION (huelle)“), am Gerät offen.

Ein Fenster geht mit dem Bildschirm mit, auf dem es steht. Fällt der weg (abgezogen, aus, gespiegelt), kommt es auf den Hauptbildschirm
und kehrt zurück, sobald derselbe Bildschirm wieder da ist, auch angedockt oder maximiert; was die Person inzwischen bewegt hat, bleibt.
Aus: „Fensterpositionen je Bildschirm merken“ (`display.remember_window_positions`). Erkannt wird er an Kennung und Anschluss oder an
seiner Seriennummer (`ultar-compositor`, `state/homes.rs`, `tests/homes.rs`; Linux, 25.12.2026, am Gerät offen).

## Zwischenablage und Fenstermenü

- **Verlauf (Super+V):** die letzten 25 Texte und Bilder, höchstens 16 MB, nur im Speicher der Hülle der Person im Vordergrund; mit ihr
  ist er weg. Nur ein angehefteter Text (höchstens 10) übersteht einen Neustart. Ein vertraulich kopierter Text (Kennwortfeld,
  Tresor) kommt nie hinein, bei Sperre wird nichts gelesen oder eingefügt. Das Recht dazu heißt `ui.clipboard-history`; die Hülle
  schickt den gewählten Eintrag mit `ClipboardPaste` an das Fenster, das die Tasten hat. Aus: `privacy.clipboard_history`.
- **Die App ist zu, das Kopierte bleibt:** endet das Programm, aus dem zuletzt kopiert wurde, bietet die Hülle ihren Eintrag weiter an.
  Ein vertraulich kopierter Text geht mit seinem Programm; ist der Verlauf aus, geht alles mit ihm.
- **Fenstermenü (Alt+Leertaste, Rechtsklick auf die Titelleiste):** verschieben und Größe ändern mit den Pfeiltasten, immer oben,
  anordnen, anderer Arbeitsbereich oder Bildschirm, schließen.
- **Andocken an eine Hälfte (Super+Pfeil, an den Rand ziehen):** ist die andere Hälfte frei, stehen in ihrer Mitte die übrigen Fenster
  des Arbeitsbereichs; das gewählte füllt sie, Escape lässt sie frei. Aus: `windows.snap_suggest`.

Geprüft am 25.12.2026 unter Linux (`ultar-compositor/tests/{clipboard_history,window_menu,beside}.rs`,
`ultar-desktop/tests/{e2e_clips,beside}.rs`), in QEMU/KVM (Tor „APPS-FUNKTION (huelle)“) und am Gerät (`ablaeufe/ober.txt`, 25.12.2026).

## Bildschirmleser und Sprachausgabe

Leser und Sprachsteuerung sprechen mit eSpeak NG 1.52.0 (GPL-3.0-or-later). Es ist ein eigenes Programm, nichts davon ist in ein Programm
von Ultar gebunden. `tools/sprachausgabe/baue-espeak.sh` baut es beim Abbildbau aus dem festen Release (SHA-256), statisch und mit den
Stimmen für Arabisch, Deutsch und Englisch **im Programm**; Lizenztexte und Quellenangabe liegen im Abbild unter
`usr/share/ultar/lizenzen/espeak-ng`, die Quelle im Quelltextpaket. `SPEECH=0` lässt es weg; beide Dienste sagen dann, dass es keine
Sprachausgabe gibt.

Das Programm liest, was irgendwer geschrieben hat: jede Webseite, jede Mail. Deshalb startet `system/core/ultar-speech` es in einer
Zelle. Der Dienst ruft sich selbst noch einmal auf, gibt alle Rechte ab und lässt nur 24 Systemaufrufe übrig (`ultar_sys::pipe`:
Rohre, Speicher, Ende); dann wird er zu eSpeak NG. Darin öffnet sich keine Datei, kein Socket und kein Prozess. Text geht über die
Standardeingabe hinein, Ton über die Standardausgabe heraus. Zwei Eigenheiten fängt die Kiste ab: Das Programm verschluckt das letzte
Zeichen seiner Eingabe (darum folgt immer ein Zeilenende), und Steuerzeichen im Text wären Befehle an die Stimme.

In QEMU/KVM ist zu hören, dass der Leser sich meldet, ein Suchfeld und einen getippten Buchstaben sagt und danach schweigt (25.12.2026,
`tools/kern-test/apps-funktion.py`, Teil „ton“).

## Schrift und Emoji

Arabisch, Latein, Griechisch und Kyrillisch sind im Baukasten eingebaut; jede andere Schrift ist ein Schriftpaket, das der Textteil beim
ersten Zeichen liest (`platform/ultar-ui/src/text/font_packs.rs`). `scripts/font-packs.sh` legt die Pakete ins Abbild. Darunter ist
Noto Color Emoji 2.051 (OFL) aus dem festen Release, mit SHA-256 geprüft und nicht im Git; `EMOJI=0` lässt es weg.

Ob ein Zeichen farbig kommt, regelt der Standard (UTS #51, `text/emoji.rs`): ein Gesicht immer, ein Herz nur mit U+FE0F, mit U+FE0E nie.
Verbundene Zeichen, Hauttöne, Flaggen und Tasten werden ein Bild. Die Farben malt `text/colour.rs` aus den Formen der Schrift (`COLR`),
einmal je Größe. Alle 1.425 einzelnen Zeichen stimmen mit Skia überein (mittlere Abweichung 0,3 von 255, höchstens 1,9; Linux,
25.12.2026). Ein Programm liest die 5 MB erst, wenn es ein Emoji zeigt.

Die volle Browser-Engine hat ihre eigenen Schriften und findet Noto Color Emoji über einen Verweis auf dasselbe Paket
(`tools/vm/make-vmware.sh`). Mit echtem WebKit zeigt eine Webseite damit sechs von sechs Emoji in Farbe, ohne das Paket keines (Linux,
25.12.2026, `external/wpe-host/examples/glyphs.rs`).

Fremde Namen (Dateien, Titel, Geräte) stehen in jedem Text für sich (`text::isolate`). Zeichen, die die Schreibrichtung umkehren, fallen
dabei weg: `Bild…gpj.exe` liest sich sonst wie `Bildexe.jpg`, in der Liste wie in jeder Rückfrage.
Was in einem Namen niemand sieht – Marken der Schreibrichtung (U+200F vertauscht seine Teile: `exe.Bild.jpg` ist ein Programm), Zeichen
ohne Breite, Steuerzeichen und Zeilenenden –, steht darin überall als �. Dafür gibt es eine Funktion, `ultar_i18n::plain_name`; niemand
baut eine eigene:

| Wo der Name steht | Aufruf |
|---|---|
| allein im Fenster | `Label::name` |
| in einem Satz der Oberfläche | `Label::key_seen`: jeder eingesetzte Wert ist ein Name |
| neben anderen Angaben („App · Größe · Stelle“) | erst `plain_name`, dann `Label::line`: jede Angabe behält ihre Richtung, die Reihenfolge folgt der Oberfläche |
| in einer Mitteilung über den Bus | `TextArg::name` |
| Name eines Laufwerks | `ultar_i18n::units::drive_name`, auch für eines ohne Namen; woher er kommt: [Laufwerke](laufwerke.md) |

So stehen Dateien, Laufwerke, Geräte, Netze, Drucker und Tonausgaben in Dateien, Datenträger, Einstellungen, Mitteilungen, Systemdialogen
(Rechner und Handy) und in Titeln, Fragen und Meldungen von Editor, Dokument, PDF, Bildern, Medien und Tabelle; der Helfer nennt Laufwerke
und Geräte ebenso. Unverändert bleiben Namen in jeder Schrift, die Verbinder im Persischen und in indischen Schriften, Emoji aus mehreren
Zeichen und übersetzte Texte: Die dürfen Marken tragen, darum geht nie ein ganzer Satz durch die Funktion.
Beleg: Linux, 25.12.2026; am Gerät, 26.12.2026, steht `Rechnung�fdp.exe` so in der Liste und beim Umbenennen (`ablaeufe/dateien.txt`).

Ein Wort mitten im Text steht halbfett mit `TextSpec::strong`: Es nennt die Bytes im gezeichneten Text, und vor einem Wert aus `Label::data`
steht dort das Zeichen von `isolate`. So zeigt die Rechtschreibprüfung das falsche Wort in seinem Satz (Linux, 26.12.2026).

## Bekannte Lücken

| Lücke | Nummer |
|---|---|
| Den Bildschirmleser hat am Gerät noch niemand gehört; gemessen ist, dass er spricht und danach schweigt (25.12.2026) | – |
| Mehrere Bildschirme und die Mitteilung nach dem Absturz einer App liefen nur in QEMU/KVM; am Gerät offen | OFFEN-PLAN 11.12 |
| Die Tasten für Ein/Aus und Lautstärke erreichen kein Programm; die Einstellungen dazu fehlen deshalb | – |
| Finger in Editor, Dokument, Tabelle, Terminal und Browser: unter Linux mit echten Programmen belegt (25.12.2026, `tools/files-e2e`), an keinem echten Touchbildschirm. Webseiten bekommen Klick und Rollen, keine eigenen Berührungen; kein Nachrollen, kein Vergrößern mit zwei Fingern | – |

## Entwurf und Umsetzung abgleichen

`design/conformance/coverage.toml` ordnet jedes Element eines Entwurfs seiner Umsetzung zu. Die Klickliste
[referenz/CLICKS.md](../referenz/CLICKS.md) und die Symbolliste [referenz/ICONS.md](../referenz/ICONS.md) werden aus den Entwürfen
erzeugt (`python3 design/boards/build.py`, dann `python3 design/entwuerfe/entwuerfe.py` für die Entwürfe) und nie von Hand geändert.

Gibt der Inhaber einen Entwurf frei, wandert die Funktion der Tafel Wort für Wort von `design/entwuerfe` nach `design/boards`; das Bild
ändert sich dabei nicht. Manche Tafeln zeigen die Texte der gebauten Oberfläche. Ihre freigegebenen Worte hält `design/boards/words.json`
fest: Ändert sich danach eine Sprachdatei, bleibt die Tafel, wie sie ist, und `python3 design/boards/words.py` nennt den Unterschied.

## Prüfen

```bash
cargo test -p ultar-ui -p ultar-desktop -p ultar-compositor
python3 tools/design-conformance/static_checks.py
tools/kern-test/desktop-e2e.sh
```

## Vertiefung im Archiv

[Vorgabe für Desktop und Installation](../archiv/DESKTOP-SPEC.md) · [Compositor](../archiv/COMPOSITOR.md) ·
[Desktop-Hülle](../archiv/integration/desktop-shell.md) · [Baukasten](../archiv/integration/ultar-ui.md) ·
[Dateiauswahl](../archiv/integration/file-picker.md) · [Themen](../archiv/integration/themen.md) ·
[Einstellungen verdrahten](../archiv/integration/settings-wiring.md) · [Bildschirmleser](../archiv/integration/ultar-reader.md)
