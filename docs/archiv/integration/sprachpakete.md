# Sprachpakete (neue Sprache ohne Neubau)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 23.12.2026 (Zweig `offen/prod-apps2`: Bedienzeilen, Schrift-Rückfall, Einstellungen; Linux) / 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Basis `main` 93c369e; Beleg der neuen Teile: Linux) / 05.12.2026 · geprüft gegen `main` e1545925 (nur die Form; Inhalt vom 04.12.2026) · Beleg: Linux (Tests von `ultar-i18n`, `test_langs.rs`)

## Zweck

Arabisch und Englisch sind in jedes Programm eingebaut (Rückfall). **Jede weitere Sprache – auch Deutsch – ist ein
Datenpaket**, das zur Laufzeit gelesen wird (UI-Plan §3.6, Leitsatz L8, Regel R10).

## Aufbau

### Format

Ein Paket ist ein Ordner `<tag>/` (BCP-47, z. B. `fa`, `tr`, `ku-Arab`; Ordnername = `tag`):

| Datei | Inhalt |
|---|---|
| `lang.toml` | Beschreibung der Sprache (siehe unten) |
| `<teil>.ftl` | Texte eines Programmteils; `<teil>` = Paketname des Crates (`ultar-i18n`, `ultar-desktop`, `ultar-settings`, …), gleiche Schlüssel wie `ar.ftl` |

```toml
tag = "fa"               # Pflicht
name = "فارسی"           # Pflicht: eigener Name (Sprachauswahl)
direction = "rtl"        # Pflicht: rtl | ltr – Oberfläche wird bei rtl gespiegelt
script = "Arab"          # Pflicht: ISO 15924 (Arab, Latn, Cyrl, Hebr …) – Zeilenhöhe/Strichstärke folgen der Schrift
plural = "fa"            # Pflicht: Regel der CLDR-Tabelle: ar, en, fa, fr, ru, he, none
digits = "latn"          # Ultar zeigt immer 0–9
calendar = "persian"     # gregorian | hijri | persian
date = "yyyy/MM/dd"
group = ","              # Tausendertrennzeichen
decimal = "."
first_weekday = "sat"    # sat | sun | mon
locale = "fa_IR.UTF-8"   # für Kindprozesse
keyboard = "fa"
version = "1"
```

Unbekannte Schlüssel, falsche Werte oder eine unbekannte Pluralregel → ganzes Paket abgelehnt. Neue Pluralregel:
Eintrag in `plural::RULES` (Bedingungen als Daten, kein Code je Sprache).

### Wo Pakete liegen

| Ort | Herkunft |
|---|---|
| `/data/ultar/locales/<tag>/` | Store oder USB (gewinnt bei gleichem Tag) |
| `/usr/share/ultar/locales/<tag>/` | mit dem Abbild geliefert (Deutsch) |

Ein Programm erkennt ein neu installiertes Paket ohne Neustart: ein unbekannter Tag (z. B. neuer Wert von
`region.language`), dessen Ordner unter einem der Wurzelordner liegt, löst sofort ein erneutes Lesen aus.
Programme mit einer Sprachliste rufen `registry::refresh()` (liest höchstens alle 2 s neu, erkennt auch
entfernte Pakete): `ultar-settingsd` bietet `region.language` (Typ `ValueType::Language`) so immer mit den
gerade installierten Sprachen an und prüft geschriebene Werte dagegen. Entfernt man das aktive Paket, fällt
die Oberfläche auf Englisch, dann Arabisch zurück (`Translator::reload`, `Lang::or_fallback`). Seit 21.12.2026 meldet
der Starter jedes installierte oder entfernte Paket auf dem Thema `launcher.locales` (`LocalesChanged{tag, installed}`,
nur `system.launcher` darf es senden, die Hülle `system.shell` und die Einstellungen `app.settings` hören zu): die Hülle liest dann die Pakete neu
(`registry::rescan`) und wechselt sofort, wenn das Paket der gezeigten Sprache fort ist – nicht erst beim nächsten
Lesen der Sprache. Das Fenster der Einstellungen folgt seit 23.12.2026 ebenso (`App::follow_packs`): Liste neu, Englisch
ohne Paket, und die gespeicherte Sprache wieder, sobald ihr Paket zurück ist.

### Signatur

Wie Themen- und App-Pakete: ein `.uap` mit `kind = "locale"`, `id = "<tag>"`, signiert mit `upkg`
(`ultar-pkg`, ed25519 gegen `/etc/ultar/trusted-keys`). `ultar_pkg::install_at` prüft die Signatur und entpackt erst
danach nach `/data/ultar/locales/<tag>/`. Keine eigene Kryptografie; ohne gültige Signatur keine Installation. Das
deutsche Paket kommt mit dem signierten Systemabbild.

### Schriftpakete

Die eingebauten Schriften decken Arabisch (Noto Naskh/Kufi/Sans Arabic) sowie – über Noto Sans und Noto Sans
Mono – Latein, Griechisch und Kyrillisch ab (`font_packs::BUILT_IN_SCRIPTS`). Jede andere Schrift kommt als
Schriftpaket: Ordner `<Wurzel>/<Schrift>/` (ISO 15924, z. B. `Hebr`) mit bis zu 8 Schriftdateien (`.ttf`/`.otf`,
statisch) und der Lizenz. Wurzeln: `/data/ultar/fonts` (Store/USB, Paketart `font`, `ultar_pkg::FONT_DIR`),
`/usr/share/ultar/fonts` (Abbild), in Debug-Bauten `assets/fonts/packs`. Die Sprache nennt nur ihre Schrift
(`script` in `lang.toml`); das Toolkit lädt beim ersten Text dieser Sprache das Paket
(`TextEngine::ensure_script`) und hängt seine Schnitte hinten an die Rückfallkette (nächstes Gewicht). Seit 23.12.2026
lädt auch **Text einer anderen Schrift als der der Sprache** deren installiertes Paket (ein hebräischer Name in einer
arabischen Liste, `font_packs::scripts_of`: Zeichen → Paketnamen; drei Plätze bleiben für die eigene Sprache frei). Ohne
Paket steht weiter das Fehlzeichen. Emoji heißen `Zsye` (einfarbig in der Textfarbe); ein solches Paket liegt nicht bei. Zeichen ohne Schrift bietet die
Zeichensuche der Hülle nicht an (`font_packs::drawable`).
Mitgeliefert (Quellbaum `assets/fonts/packs`, Abbild `/usr/share/ultar/fonts` über `scripts/font-packs.sh` in
`make-vmware.sh`, seit 24.12.2026 – vorher lag im Abbild kein einziges Paket): `Hebr` (Noto Sans Hebrew 3.001), `Zsym`
(DejaVu Sans 2.37: Pfeile, Zeichen, ältere Emoticons), `Thai` (Noto Sans Thai), `Hans` (Droid Sans Fallback: Han und
Kana) und `Kore` (Nanum Gothic); Herkunft und Lizenz im jeweiligen Ordner und in `assets/fonts/web/SOURCES.md`.
Höchstens 12 Schriftdateien je Programm.

### Store

Ein Sprachpaket ist im Katalog ein Eintrag der Kategorie `languages` („اللغات“/„Languages“), seine Kennung
ist der Sprach-Tag (`ultar_catalog::model::LANGUAGES`, `CatalogApp::is_language`). Installiert wird es wie
jedes Paket über `launcher.install`: der Launcher erkennt `kind = "locale"`, nimmt nur Pakete mit
**System**schlüssel (ein Sprachpaket ändert auch die Texte der Systemdialoge), prüft `lang.toml` gegen den Tag,
weist Herabstufungen ab und entpackt nach `[paths] locales_root`. Die Sprache steht danach mit Profil
`locale` in `launcher.list` und wird mit `launcher.uninstall <tag>` entfernt.

### Werkzeuge (`ultar-i18n`)

| Befehl | Wirkung |
|---|---|
| `new <tag> [--name N] [--rtl] [--script S] [--root REPO] [--out DIR]` | Gerüst `lang.toml` + leere `<teil>.ftl` je Teil |
| `check [--root REPO] [PAKETORDNER …]` | Abdeckung je Sprache in % (Sprachen im Quellbaum, z. B. `de`, und angegebene Pakete) |
| `test-langs [--root REPO] [--out DIR]` | Testsprachen `xx-long` (alle Texte +40 %, aus Englisch) und `xx-rtl` (gespiegelt, lateinisch) |

`ultar-i18n-check <ordner>` (CI, gleiche Schlüssel wie `ar.ftl`) bleibt unverändert.

### Für Programmcode

* Kataloge eines Crates: `pub const PART: Part = ultar_i18n::part!();` und `tr.add_part(&PART)` – eingebaut werden nur
  `ar.ftl` und `en.ftl`; Debug-Bauten lesen fehlende Paketdateien aus `<crate>/locales/<tag>.ftl` (Tests, Entwicklung).
* Nie nach Sprache verzweigen (R10, `ultar-check lang-branch`): `lang.direction()`, `lang.is_rtl()`,
  `lang.is_arabic_script()`, `lang.native_name()`, `numbers::separators(lang)`, `WeekStart::default_for(lang)`,
  `plural::category(lang, n)`, Datenspalten mit `lang.pick(&[("ar", …), ("en", …)])`.
* Sprachauswahl: `Lang::available()` (nie `Lang::ALL`).
* Texte, die mit einem Vertrag kommen, sind eigene Teile: `ultar_bus::messages::agent::PART`
  (`ultar-bus-agent.ftl`), `…::foreign::PART` (`ultar-bus-foreign.ftl`); Ordner `<crate>/locales/<unter>/`
  werden als Teil `<paket>-<unter>` gepackt. Bis zum 24.12.2026 ließ `scripts/locale-packs.sh` diese acht Teile von
  `ultar-bus` still weg (agent, busd, foreign, launcher, model, settings, ssh, tasks): auf deutschen Geräten blieben die Rückfragen
  des Systems und die Worte des Helfers englisch. Jetzt bricht das Skript ab, wenn ein Katalog zu keinem Teil gehört, und läuft im
  CI-Job `gate`. Markentexte kommen für Paketsprachen aus `ultar-brand.ftl`
  (nur der Kern baut Deutsch mit dem Feature `de` ein).
* `scripts/locale-packs.sh` nimmt jede `<crate>/locales/<unter>/<tag>.ftl` mit; bis 24.12.2026 fehlten im Abbild die Teile
  der Bus-Verträge (Helfer, Mitteilungen, Verbund …), und ihre Sätze standen am G1 englisch. Der Test
  `the_shipped_pack_has_every_part_with_german_texts` (`ultar-i18n`) baut das Paket und hält jeden Teil dagegen.
* Bedienzeilen der Kernprogramme (`ultar-busd`, `uinit`, `ulaunch`, `ultar-logd`/`ulog`) sind seit 23.12.2026 Teile wie
  alle anderen (`ultar-bus-busd`, `ultar-init`, `ultar-launcher`, `ultar-logd`; `ultar_bus::msg::operator_text`, Schlüssel
  im Aufzählungstyp des Programms): Arabisch und Englisch eingebaut, Deutsch und jede weitere Sprache aus dem Paket.
* Hülle → Compositor: `Request::ConfigureLook` trägt einen geprüften BCP-47-Tag (`LookLang`, höchstens 35
  Zeichen); der Compositor nimmt die installierte Sprache oder Englisch. Seine Bedienzeilen stehen in
  `platform/ultar-compositor/locales`.

## Verhalten und Grenzen

### Rückfallkette

gewählte Sprache → Englisch → Arabisch. Ein fehlender Text zeigt nie den Schlüssel; nur ein Schlüssel, der selbst im
arabischen Referenzkatalog fehlt (Programmierfehler, von den Tests abgefangen), erscheint als Schlüssel.

### Eine Sprache hinzufügen – Schritte

1. Gerüst anlegen: `ultar-i18n new fa --name فارسی --rtl --script Arab --root . --out /tmp/packs`
   (Pluralregel nach CLDR wird gewählt; jede Datei listet alle Schlüssel aus `ar.ftl` als Kommentar mit dem arabischen Text).
2. `lang.toml` prüfen (Kalender, Datumsformat, Trennzeichen, erster Wochentag), Texte übersetzen.
3. Abdeckung prüfen: `ultar-i18n check --root . /tmp/packs` → `fa: 60 % (… von …)` je Sprache und je Teil.
   Fehlendes erscheint englisch.
4. Paket bauen und signieren: Ordnerinhalt als Payload, Manifest `kind = "locale"`, `upkg` wie bei Apps; über Store oder USB
   installieren. Sofort wählbar in *Einstellungen › Region & Sprache* und im Installer (Liste aus der Registry, nicht fest).
5. Soll die Sprache mit dem Abbild kommen: `rootfs/usr/share/ultar/locales/<tag>/lang.toml` anlegen und die Texte als
   `<crate>/locales/<tag>.ftl` neben `ar.ftl` ablegen; `scripts/locale-packs.sh` (aus `tools/vm/make-vmware.sh`) setzt
   das Paket zusammen.

## Prüfung

### Layout-Schutz (S29)

`ultar_ui::audit::record` zeichnet beim Malen jeden Text mit Feld, Zeilen und Ausschnitt auf;
`audit::problems` meldet abgeschnittene Texte (ohne „…“) und überlappende Texte. Die Tests
`apps/ultar-settings/tests/test_langs.rs` (alle Bereiche, 640×480 und 1280×800) und
`platform/ultar-desktop/tests/test_langs.rs` (Leiste, Schnelleinstellungen, App-Raster, Übersicht, Kalender,
Menüs, Sperr-/Anmeldebildschirm, Systemdialoge; 1024×640 und 1440×900) laufen mit `xx-long` und `xx-rtl`.

`ultar-i18n-check <ordner>` prüft in der CI je Katalog dieselben Schlüssel in jeder Sprache (Schritt „i18n check“ in
`.github/workflows/ci.yml`).

## Offen

- siehe OFFEN-PLAN 1.10 (Lauf in QEMU/am Gerät), 1.5 (Emoji-Schriftpaket).

## Verlauf

- 04.12.2026: Sprachpakete in Paketverwaltung, Abbild, Einstellungen; Store-Kategorie „Sprachen“.
- 05.12.2026: in die feste Form der Fachdokumente gebracht (Inhalt unverändert, Offenes nach OFFEN-PLAN 1.10).
- 21.12.2026 (FN-11, Zweig `offen/fn11-apps`): Thema `launcher.locales`, die Hülle folgt ihm (OFFEN-PLAN 1.10); Linux:
  `ultar-launcher` `tests/locale_packs.rs` `a_pack_that_comes_or_goes_is_told_on_the_bus` (Gegenprobe: ein abgelehntes
  Paket meldet nichts), `ultar-desktop` `a_removed_language_pack_falls_back_at_once`.
- 23.12.2026 (Zweig `offen/prod-apps2`): Bedienzeilen als Katalogteile, Einstellungen folgen `launcher.locales`
  (`ultar-settings` `tests/locale_packs.rs`), Text jeder Schrift lädt ihr Paket (`ultar-ui` `tests/font_packs.rs`).
