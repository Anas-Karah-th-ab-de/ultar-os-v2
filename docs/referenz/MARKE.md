# Marke

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 · Für: Entwickler, Gestalter, Partner. Die Abschnittsnummern sind fest, Code verweist darauf.

Name, Firma, Adresse, Entwickler und Zeichen schreibt niemand von Hand. Sie kommen aus einer Quelle, und `ultar-check brand` schlägt
bei Abweichungen fehl.

## 1. Die Angaben

| Angabe | Wert | Schlüssel |
|---|---|---|
| Produkt | Ultar OS | `brand.product` |
| Firma | KM Code Craft | `brand.vendor` |
| Webseite | https://code-craft.tech | `brand.website` |
| Kontakt | info@code-craft.tech | `brand.contact` |
| Entwickler | محمد أنس قرة محمد · Mohamad Anas Kara Mohamad | `brand.developer` |
| Technischer Name | `ultar` | – |

„Ultar OS“ und „KM Code Craft“ werden nie übersetzt und auch im Arabischen lateinisch geschrieben.

## 2. Die Quelle

| Was | Ort |
|---|---|
| Angaben und Makros | `system/core/ultar-brand/src/lib.rs` |
| Produktzeichen | `system/core/ultar-brand/src/mark.rs` |
| Firmenlogo | `system/core/ultar-brand/src/logo.rs`, Bilder in `assets/brand/` |
| Texte | `system/core/ultar-brand/locales/{ar,en,de}.ftl` |
| `os-release`, USB-Namen, Programmkennung | `system/core/ultar-brand/src/release.rs` |

## 3. Zwei Bilder, zwei Aufgaben

| | Produktzeichen | Firmenlogo |
|---|---|---|
| Bild | zwei offene Bögen | Wolke aus Leiterbahnen mit Namen |
| Steht für | Ultar OS | KM Code Craft |
| Farbe | `accent_text` des Themas | unverändert; helle Fassung für helle Flächen |
| Kleinste Größe | 16 Punkt | 160 Pixel breit |
| Freiraum | ein Viertel der Kante | ein Viertel der Höhe |
| Im Arabischen | nicht gespiegelt | nicht gespiegelt |

Nicht verzerren, drehen, umfärben, mit Schatten versehen oder als Bild vergrößern. Das Logo steht höchstens einmal je Bildschirm.

## 4. Wo sie erscheinen

| Ort | Zeigt |
|---|---|
| Start | Firmenlogo über dem Schriftzug |
| Sperrbildschirm | Zeichen und Produktname über der Uhr, Firmenlogo unten |
| Leiste | Zeichen auf dem Startknopf |
| Startfläche | Zeichen und Produktname im Fuß |
| Schreibtisch | kein Logo |
| Einstellungen › Über | Zeichen, Produktname, Firmenlogo, dann die Angaben |
| Installer | Zeichen und Firmenlogo auf der ersten Seite |

## 5. Die Prüfung

```bash
cargo run -p ultar-check -- brand
```

Altlasten stehen in `tools/check-baseline.toml` unter `rule = "brand"`. Offen: Das Firmenlogo gibt es nur als Pixelbild; eine
Vektordatei fehlt.
