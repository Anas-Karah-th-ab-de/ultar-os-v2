# Themenpakete (Aussehen wechseln)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Linux (Tests in `platform/ultar-ui/tests/pack.rs`); auf keinem Bildschirm geprüft

## Zweck

Ein Themenpaket ändert das Aussehen von Handy und Desktop, ohne Code mitzubringen: Es ist **eine Textdatei**
`theme.toml` mit Werten für Farbrollen und Anordnung, die das System schon kennt. Pakete liegen im System oder
werden später über den Store abgelegt.

## Aufbau

### Format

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

### Wo Pakete liegen

| Ort | Herkunft |
|---|---|
| `/data/ultar/themes/<id>/theme.toml` | vom Store installiert (gewinnt bei gleicher Kennung) |
| `/usr/share/ultar/themes/<id>/theme.toml` | mit dem System geliefert (Beispiel `sand`) |

Der Store muss nur diesen Ordner anlegen und die Einstellung setzen – kein Neustart, kein Bau.

### Wie es wirkt

* Einstellung `appearance.theme_pack` (Kennung; `ultar` = Aussehen des Systems).
* Der Starter gibt jeder App den Pfad als `ULTAR_THEME_PACK` mit (wie `ULTAR_THEME`); das Toolkit lädt und prüft das
  Paket beim Start der App (`PaintEnv::with_session`). Eine laufende App behält ihr Aussehen bis zum nächsten Start.
* Die Desktop-Hülle, Systemdialoge, die Bildschirmtastatur und (seit 24.12.2026) der Sperrbildschirm folgen der
  Einstellung sofort (`app/look_follow.rs` `use_pack`; der Sperrbildschirm liest sie wie Schriftgröße und Kontrast,
  `ultar-lock-core` `prefs.rs`).
* Im Toolkit holt genau eine Stelle die Palette (`ultar_ui::pack::palette`); Apps nennen weiter nur Rollen.

### Auswahl

Einstellungen › Darstellung › „Themenpaket“ ist eine Auswahlliste: zuerst „Ultar“ (Aussehen des Systems), dann jedes
gültige installierte Paket mit seinem Namen in der Sprache des Geräts (`pack_options`). Ein Paket, das der Store unter
`/data/ultar/themes/<id>/` ablegt, erscheint dort ohne weiteres Zutun.

## Verhalten und Grenzen

### Regeln

* Ein Paket nennt nur **Werte für Rollen, die das System schon hat**. Es enthält keinen Code; ein unbekannter Schlüssel
  führt zur Ablehnung des ganzen Pakets.
* Lesbarkeit wird geprüft (`ultar_ui::pack`): Text auf Grund, Leiste, Fläche und erhöhter Fläche, gedämpfter Text, Text
  auf der Akzentfarbe, Akzenttext, Gefahr mindestens 4,5:1; Rand von Bedienelementen mindestens 3:1. Sonst wird das Paket
  abgelehnt und das Aussehen des Systems bleibt.
* Hoher Kontrast (`accessibility.high_contrast`) behält immer seine eigene Palette.
* Größe höchstens 16 KiB.

### Anordnung (`[layout]`)

* `desktop_bar = "top" | "bottom"`: Nennt das Paket in Gebrauch den Platz der Leiste, entscheidet es – vor der
  Einstellung `bar.layout`. Lässt es den Schlüssel weg, gilt die Einstellung. Der Desktop baut seine Leisten beim
  Wechsel des Pakets sofort um (`Link::bar_place`, `pack_bar`). Die Startoption `--bar` bleibt darüber.
* `mobile_nav`, `density`: werden gelesen und geprüft, aber nicht angewandt. Die Handy-Hülle kennt nur die drei
  Tasten, Wischgesten gibt es im Compositor nicht – „gestures“ würde die Tasten ohne Ersatz entfernen. Für die Dichte
  fehlt im Toolkit eine Stelle, aus der Zeilenhöhen und Abstände kommen.

### Grenzen

* Eckenradien, Schriften, Hintergrundbild und Symbole sind nicht im Format.
* Es gibt keinen Store-Eintrag „Themen“ (Paketart im Katalog, Signatur wie bei Apps, Installation nach
  `/data/ultar/themes`) und keine Vorschau in den Einstellungen.
* Die Handy-Hülle folgt dem Paket (Farben) sofort, dem Wechsel hell/dunkel nur beim Start.
* Ob eine App in ihrer Zelle die Paketdatei lesen darf (`ULTAR_THEME_PACK` zeigt nach `/data/ultar/themes` bzw.
  `/usr/share/ultar/themes`): ungeprüft, nur am Gerät prüfbar.

## Prüfung

`platform/ultar-ui/tests/pack.rs` (Format, Ablehnung, Lesbarkeit). Am 05.12.2026 nicht neu ausgeführt. Kein Lauf an
einem Gerät oder Bildschirm. `platform/ultar-desktop/tests/look_live.rs`
`the_lock_screen_shows_the_theme_pack_in_use` (Linux, 24.12.2026: echter Compositor und Bus, der laufende
Sperrbildschirm wechselt den Grund; Gegenprobe ohne `use_pack` rot).

## Offen

- siehe OFFEN-PLAN, Abschnitt D „Themenpakete-Rest“ – `mobile_nav`, `density`, weitere Formatteile, Store-Eintrag,
  Vorschau (zurückgestellt).
- siehe OFFEN-PLAN 1.2b – Themenpaket am Gerät prüfen.
