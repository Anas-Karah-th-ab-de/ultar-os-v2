# Themenpakete (Aussehen wechseln, später über den Store)

Stand 01.12.2026. Ein Themenpaket ist **eine Textdatei** `theme.toml`; es gilt für Handy und Desktop.

```toml
id = "sand"                # a-z, 0-9, - (höchstens 32 Zeichen) = Name des Ordners
version = "1"
name.en = "Sand"           # name.ar, name.de …

[dark]                     # Farbrollen aus design/tokens.toml; was fehlt, bleibt wie im System
ground = "#12100C"
[light]
ground = "#EFE8DC"

[layout]                   # Anordnung der Hüllen (jeder Schlüssel freiwillig)
desktop_bar = "bottom"     # bottom | top
mobile_nav = "gestures"    # gestures | buttons
density = "comfortable"    # comfortable | compact
```

## Regeln

* Ein Paket nennt nur **Werte für Rollen, die das System schon hat**. Es enthält keinen Code; ein unbekannter Schlüssel
  führt zur Ablehnung des ganzen Pakets.
* Lesbarkeit wird geprüft (`ultar_ui::pack`): Text auf Grund, Leiste, Fläche und erhöhter Fläche, gedämpfter Text, Text
  auf der Akzentfarbe, Akzenttext, Gefahr mindestens 4,5:1; Rand von Bedienelementen mindestens 3:1. Sonst wird das Paket
  abgelehnt und das Aussehen des Systems bleibt.
* Hoher Kontrast (`accessibility.high_contrast`) behält immer seine eigene Palette.
* Größe höchstens 16 KiB.

## Wo Pakete liegen

| Ort | Herkunft |
|---|---|
| `/data/ultar/themes/<id>/theme.toml` | vom Store installiert (gewinnt bei gleicher Kennung) |
| `/usr/share/ultar/themes/<id>/theme.toml` | mit dem System geliefert (Beispiel `sand`) |

Der Store muss nur diesen Ordner anlegen und die Einstellung setzen – kein Neustart, kein Bau.

## Wie es wirkt

* Einstellung `appearance.theme_pack` (Kennung; `ultar` = Aussehen des Systems).
* Der Starter gibt jeder App den Pfad als `ULTAR_THEME_PACK` mit (wie `ULTAR_THEME`); das Toolkit lädt und prüft das
  Paket beim Start der App (`PaintEnv::with_session`). Eine laufende App behält ihr Aussehen bis zum nächsten Start.
* Die Desktop-Hülle, Systemdialoge und die Bildschirmtastatur folgen der Einstellung sofort.
* Im Toolkit holt genau eine Stelle die Palette (`ultar_ui::pack::palette`); Apps nennen weiter nur Rollen.

## Offen

* **Anordnung (`[layout]`)**: wird gelesen, geprüft und über `ultar_ui::pack::layout()` angeboten, aber von den Hüllen noch
  nicht angewandt. Die Leiste des Desktops hat dafür schon die Einstellung `bar.layout` (unten / oben mit Dock); der
  Schritt „Paket anwenden“ soll sie setzen. Handy-Steuerung und Dichte brauchen die Stellen in der Handy-Hülle und im Toolkit.
* **Eckenradien, Schriften, Hintergrundbild, Symbole** im Paket: noch nicht im Format.
* **Einstellungen › Darstellung**: Liste der installierten Pakete mit Vorschau (`ultar_ui::pack::installed`) und der
  Store-Eintrag „Themen“ (Paketart, Signatur wie bei Apps) fehlen.
* Handy-Hülle und Sperrbildschirm folgen der Einstellung noch nicht live.
* Auf keinem Bildschirm geprüft (nur Tests).
