# Stil „Ultar Klar“

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 05.12.2026 · geprüft gegen `main` e1545925 · Art: Regel · Gilt: ja

KM Code Craft · Grundlage: `claude/UI-UMBAU-PLAN.md` §3 · einzige Wertequelle: `design/tokens.toml` (v2)

Schlicht, ruhig, präzise – und Sicherheit ist sichtbar. Drei Grundsätze:

| # | Grundsatz | Heißt im Code |
|---|---|---|
| K1 | Schlicht = weniger, nicht leer | eine Hauptaktion (Gold) je Fläche; keine Verläufe, kein Blur, Schatten nur „schwebend“ |
| K2 | Modern = ruhige Präzision | 8er-Raster, große klare Schrift, weiche Ecken, kurze Bewegung ohne Federn |
| K3 | Sicherheit ist sichtbar | Grün „Geschützt“ nur für belegten Sicherheitszustand, nur Compositor/Hülle (Regel R8) |

## Werte (`design/tokens.toml`)

`design/tokens.toml` und `platform/ultar-ui/tokens.toml` sind byte-gleich (Prüfung: `platform/ultar-ui/tests/tokens.rs`,
`tools/design-conformance/static_checks.py`). Änderung immer in `design/`, dann kopieren.

| Rolle | Dunkel „Noir“ | Hell | Verwendung |
|---|---|---|---|
| `ground` | `#0B0D11` | `#F5F6F8` | Grund |
| `surface`, `bar` | `#14171D` | `#FFFFFF` | Karte, Leiste, Seitenleiste |
| `raised` | `#1B1F27` | `#FFFFFF` (+ Schatten) | schwebend: Menü, Dialog, Blatt; neutrale Bedienelemente |
| `hover` | `#232833` | `#EEF0F3` | Hover, offene Seite der Seitenleiste |
| `line` | `#262B35` | `#E3E6EB` | Linien, Kartenrand, gedrückt |
| `text` / `text_muted` | `#ECEEF2` / `#9AA1AD` | `#14171D` / `#5B6270` | Text |
| `accent` | `#D4A72C` | `#8A6700` | Gold: nur Hauptaktion und „an“ |
| `accent_text` | `#D4A72C` | `#7A5B00` | Gold als Schrift/Strich (≥ 4,5:1 auch auf `line`) |
| `protected` | `#3DBE8B` | `#146F49` | nur Sicherheitszustand (R8) |
| `warning` / `danger` | `#E0A33A` / `#F06E66` | `#8F5400` / `#BB2B25` | Warnung / Gefahr |
| Hoher Kontrast | `[theme.contrast]` | | Text ≥ 7:1 |

Abweichungen vom Plan §3.2 (nachgerechnet, sonst unter 4,5:1): Gefahr dunkel `#E5534B` → `#F06E66` (auf `raised`/`line`);
hell `accent_text`, `warning`, `danger`, `protected` je eine Spur dunkler, weil `line` auch Hintergrund „gedrückt“ ist.
Die Goldfläche hell bleibt `#8A6700`.

- **Schrift:** Stufen `13 · 15 · 17 · 20 · 28` (`TypeSize::S13 … S28`), Text 15. **Arabisch +1** (`type.arabic_offset`):
  `PaintEnv::type_points` setzt jede Arabisch-Schrift-Größe einen Punkt größer (auch Zeilenhöhen); Arabisch unter 15 zusätzlich
  eine Strichstärke kräftiger (`small_weight_arabic`). Zeilenhöhe ar 1,6. Die Tafeln (`design/boards/gen.py`) rechnen gleich.
- **Ecken:** 10 Bedienelemente · 14 Karten/Fenster · rund (Schalter).
- **Raster:** 4 · 8 · 12 · 16 · 24 · 32 · 48.
- **Bewegung:** 120 / 200 / 300 ms.
- **Schatten:** genau eine Stufe „schwebend“ (`[shadow]`).
- **Kontrast (S26):** `[contrast]` nennt alle Text-, Kanten-, Füll- und App-Zeichen-Paare; `platform/ultar-ui/tests/contrast.rs`
  prüft sie in allen drei Paletten automatisch (Text 4,5:1, hoher Kontrast 7:1, Kanten/Kacheln 3:1).

## App-Symbole (Befund B9)

Abgerundetes Quadrat (Ecke 10) in der gedämpften Farbe der Gruppe, weißes Umriss-Zeichen (60 % der Kante). Im hohen Kontrast
zusätzlich ein `line`-Rand. Keine Fotos, kein 3D, kein Glanz.

| Gruppe | Rolle | Apps (Tabelle `[apps]` in `tokens.toml` – die eine Stelle) |
|---|---|---|
| System | `app_system` | Einstellungen, Store, Dateien, Helfer |
| Internet | `app_internet` | Browser |
| Büro | `app_office` | Ultar Office, Dokument, Tabelle, PDF, Texteditor |
| Medien | `app_media` | Medien, Bilder, Kamera |
| Kommunikation | `app_comms` | Telefon |
| Werkzeuge | `app_tools` | Terminal, Datenträger, Fernzugriff |
| Entwicklung | `app_dev` | App-Baukasten, Coder |
| Fremd-Apps | `app_foreign` | Firefox, Android-, Windows-, Linux-Programme – mit Herkunftszeichen |

Store-Kategorien → Gruppe: `[app_categories]`. Code: `ultar_ui::icon::family` (`AppGroup`, `app_symbol(id)`, `origin_sign`),
Zeichnen: `widgets/app_symbol.rs` (Leiste, App-Raster, Desktop-Verknüpfung, Handy, Store-Zeilen über `ListItem::app`).
Neue App = eine Zeile in `[apps]`.

## Bausteine

| Baustein | „Ultar Klar“ |
|---|---|
| Knopf | Haupt = Gold (`accent`), normal = `raised` + Kontrollrand, leise = nur Hover, Gefahr = Text/Rand `danger` |
| Schalter | an = Gold-Spur, aus = Rand. **Deaktiviert (N6):** neutrale Spur `raised`/`line`, Knopf `text_muted`, Schloss im freien Teil – nie Gold, auch nicht „an“ |
| Karte | `surface` + feine Linie, kein Schatten |
| Liste/Zeile | Auswahl = Fläche + Goldstrich (4 × 16) an der Anfangskante + kräftigere Schrift |
| Seitenleiste | offene Seite = `hover`-Fläche + Goldstrich an der **Anfangskante** (vorher Ende) |
| Kopfleiste | `bar`, Linie unten |
| Leisten-Kachel | ruhig bis Hover; App-Symbol; Fenster = gedämpfte Punkte; aktive App = kurzer Goldstrich; ein Fenster, das hinter dem benutzten aufging und wartet = Goldpunkt an der oberen Ecke des Symbols am Ende (am Handy am Knopf „Zuletzt verwendet“). Entwurf Welle 4, Freigabe des Inhabers steht aus |
| Kachel geteilt | `SplitTile` (Schalter + Pfeil, zwei Ziele, ein Aussehen) – Hülle nutzt ihn in den Schnelleinstellungen |
| Dialog, Blatt, Menü, Tooltip | `raised` + Linie + Schattenstufe „schwebend“ |
| Hinweisleiste, Fortschritt, Leerzustand, Abzeichen | Tonfarben `info/success/warning/danger`, Fortschritt in `accent_text` |

## Regeln

- **R9** (`ultar-check effects`): außerhalb von `platform/ultar-ui` und `platform/ultar-compositor` keine Aufrufe von
  `shadow`/`soft_shadow`/`glow`/`drop_shadow` und nichts mit `gradient`/`blur`. Alte Hülle `ultar-shell` steht mit ihrer Zahl in der Baseline.
- Werte nur aus `tokens.toml`; Tafeln = Referenz (Entwurf §2.2c): `design/boards/*.py` lesen `tokens.toml`, danach
  `tools/design-conformance/*_manifest.py` neu erzeugen.

## Sicherheitszeichen (§3.3, gezeichnet nur vom System)

Sicherheitsrahmen (2 pt „Geschützt“ + „Ultar fragt: …“), Herkunfts-Abzeichen in der Titelleiste, Aufnahme-Punkte,
Schild in der Leiste, „Verschlüsselt · Startkette geprüft“ am Sperrbildschirm. Grün erscheint nur bei vom Kern belegtem
Zustand; Apps haben dafür keine Schnittstelle (`ultar-check signs`).
