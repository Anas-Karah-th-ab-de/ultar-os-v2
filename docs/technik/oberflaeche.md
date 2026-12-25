# Oberfläche

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 und PR #236 · Für: Entwickler und Gestalter von Oberflächen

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
| Tastatur | `platform/ultar-ime` | Bildschirmtastatur |
| Installer | `platform/ultar-installer-ui` | grafische Installation |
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
- Zeichnet eine App ihr Bild selbst, sagt sie dem Fenster, was ein Finger darin tut (`UiWindow::set_finger`: Tippen ist ein Klick, Bewegen das
  Rad, ein ruhender Finger markiert oder öffnet das Menü), oder sie liest die Finger selbst (`take_touch_events`). Ohne beides tut er dort nichts.
- Eine neue Fläche braucht einen freigegebenen Entwurf in `design/boards`.
- Die Tafeln vom 24. und 25.12.2026 liegen in `design/entwuerfe`; sie sind gebaut, ihre Freigabe durch den Inhaber steht aus.
- Die Regel für Fenster ohne Zeichen ist unter Linux geprüft (25.12.2026, `ultar-compositor/tests/without_sign.rs`), am Gerät offen.
- Die Sperre hebt sich nie über dem Schreibtisch einer anderen Person.

## Was nur der Hülle zusteht

Diese Anfragen an den Compositor nimmt er nur von einem Programm mit dem Recht der Hülle an (seit 25.12.2026, Linux):

| Anfrage | Wirkung | Prüfung |
|---|---|---|
| `Places` | sagt, wo Fenster stehen (App, Lage als Anteil der Arbeitsfläche, Bildschirm, Arbeitsbereich; kein Titel), und stellt sie dorthin; ein Fenster, das erst öffnet, bis zu einer Minute später gleich an seinen Platz. Bei Sperre nichts | `ultar-compositor/tests/window_places.rs` |
| `HelperSign` | ruhiges Licht am Rand der Bildschirme, solange der Helfer zuhört oder arbeitet, nie bei Sperre oder Systemdialog; nennt das Popup, das bei ausgeblendeter Leiste stehen bleibt | `tests/helper_sign.rs` |
| `ShellFocus` | gibt einem Blatt der Hülle die Tasten; ohne sie erreicht weder die Tastatur noch die Bildschirmtastatur ein Feld darin. Ein Druck auf die Bildschirmtastatur nimmt sie ihm nicht | `tests/ime_keyboard.rs`, `ultar-mobile/tests/helper_e2e.rs` |

Welche Texte und Knöpfe ein Fenster hat, sagt nur seine App, nur dem Compositor und nur auf Frage des Vorlesers oder des Helfers
(`proto/tree.rs`); ein Kennwortfeld hat darin keinen Inhalt.

## Bekannte Lücken

| Lücke | Nummer |
|---|---|
| Der Bildschirmleser ist stumm, solange `espeak-ng` im Abbild fehlt; am Gerät ist er nie gelaufen | OFFEN-PLAN 1.5, 1.9 |
| Farben je Bildschirm, Hintergrundbild und Leiste auf weiteren Bildschirmen | OFFEN-PLAN 11.12 |
| Verlauf der Zwischenablage und Fenstermenü | OFFEN-PLAN 11.14 |
| Finger in Editor, Dokument, Tabelle, Terminal und Browser: unter Linux mit echten Programmen belegt (25.12.2026, `tools/files-e2e`), an keinem echten Touchbildschirm. Webseiten bekommen Klick und Rollen, keine eigenen Berührungen; kein Nachrollen, kein Vergrößern mit zwei Fingern | – |
| Helligkeit, Nachtlicht und Farbprofile sind nur in QEMU belegt, nicht an einem echten Monitor | OFFEN-PLAN 4.15 |

## Entwurf und Umsetzung abgleichen

`design/conformance/coverage.toml` ordnet jedes Element eines Entwurfs seiner Umsetzung zu. Die Klickliste
[referenz/CLICKS.md](../referenz/CLICKS.md) und die Symbolliste [referenz/ICONS.md](../referenz/ICONS.md) werden aus den Entwürfen
erzeugt (`design/boards/build.py`, `icons.py`) und nie von Hand geändert.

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
