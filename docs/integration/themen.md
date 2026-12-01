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

## Anordnung (`[layout]`)

* `desktop_bar = "top" | "bottom"`: Nennt das Paket in Gebrauch den Platz der Leiste, entscheidet es – vor der
  Einstellung `bar.layout`. Lässt es den Schlüssel weg, gilt die Einstellung. Der Desktop baut seine Leisten beim
  Wechsel des Pakets sofort um (`Link::bar_place`, `pack_bar`). Die Startoption `--bar` bleibt darüber.
* `mobile_nav`, `density`: werden gelesen und geprüft, aber noch nicht angewandt (siehe Offen).

## Auswahl

Einstellungen › Darstellung › „Themenpaket“ ist eine Auswahlliste: zuerst „Ultar“ (Aussehen des Systems), dann jedes
gültige installierte Paket mit seinem Namen in der Sprache des Geräts (`pack_options`). Ein Paket, das der Store unter
`/data/ultar/themes/<id>/` ablegt, erscheint dort ohne weiteres Zutun.

## Offen

* **Handy-Steuerung (`mobile_nav`)**: Die Handy-Hülle kennt nur die drei Tasten; Wischgesten gibt es im Compositor noch
  nicht – „gestures“ würde die Tasten ohne Ersatz entfernen und bleibt deshalb ohne Wirkung.
* **Dichte (`density`)**: braucht eine Stelle im Toolkit (Zeilenhöhen/Abstände aus einer Quelle); noch ohne Wirkung.
* **Eckenradien, Schriften, Hintergrundbild, Symbole** im Paket: noch nicht im Format.
* **Store-Eintrag „Themen“** (Paketart im Katalog, Signatur wie bei Apps, Installation nach `/data/ultar/themes`) und
  eine Vorschau in den Einstellungen fehlen.
* Die Handy-Hülle folgt dem Paket (Farben) sofort, dem Wechsel hell/dunkel aber weiterhin nur beim Start; der
  Sperrbildschirm folgt dem Paket noch nicht.
* Ob eine App in ihrer Zelle die Paketdatei lesen darf (`ULTAR_THEME_PACK` zeigt nach `/data/ultar/themes` bzw.
  `/usr/share/ultar/themes`), ist nur am Gerät prüfbar.
* Auf keinem Bildschirm geprüft (nur Tests).
