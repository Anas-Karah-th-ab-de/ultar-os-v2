# ultar-codes – QR- und Strichcodes in einem Bild

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (neu, Zweig `offen/w4-personen`, Linux-Tests)

## Zweck

Die Kamera-App (OFFEN-PLAN 9.11) und die Apps aus der Werkstatt (11.13) lesen Codes auf Waren und Papieren gleich: Graustufen
hinein, Text, Art und Ort heraus. Die Kiste `platform/ultar-codes` kennt keine Kamera, kein Fenster und keine Dateien.

## Aufbau

| Teil | Inhalt |
|---|---|
| `lib.rs` | `read(gray, w, h) -> Option<Code>`; `Code { kind, text, corners }`; `Kind`: `Qr`, `Ean13`, `Ean8`, `UpcA`, `Code128`, `Code39`. Zuerst QR (über `rqrr`), dann Strichcodes |
| `search.rs` | bis 48 waagrechte Linien von der Mitte nach außen, dann senkrechte, jede in beide Richtungen: über Kopf und hochkant ist es derselbe Code |
| `line.rs` | eine Linie (Mittel aus drei Bildzeilen) als Breiten von Hell und Dunkel; Grenze ist die Mitte zwischen dem hellsten und dem dunkelsten Punkt der Umgebung, gefunden zwischen den Bildpunkten |
| `ean.rs`, `code128.rs`, `code39.rs` | die Muster; verlaufene Tinte wird aus den bekannten schmalen Streifen herausgerechnet |

Ecken: beim QR-Code seine eigenen, beim Strichcode ein schmaler Streifen um die gelesenen Linien, im Uhrzeigersinn von links oben.

## Verhalten und Grenzen

- Ein Code wird erst gemeldet, wenn die Prüfziffer stimmt, neben ihm Ruhe ist und **zwei Linien dasselbe sagen**. Code 39 hat keine
  Prüfziffer, dort sind es drei Linien.
- UPC-A ist eine EAN-13 mit führender 0 und kommt zwölfstellig heraus. Code 128 mit Zeichen jenseits von ASCII (FNC4) wird nicht
  gelesen statt falsch.
- Ein Streifen darf etwa anderthalb Bildpunkte schmal sein und der Code etwa 9 Grad schief liegen (Streifen halb so hoch wie breit).
- Nicht gelesen werden UPC-E, ITF, Codabar, DataMatrix, PDF417 und Aztec.
- Der Aufrufer behandelt den Text als fremde Eingabe: er kann Steuerzeichen enthalten.

## Prüfung

- `cargo test -p ultar-codes` (Linux, 25.12.2026, 16 von 16): 22 Codes aus einem anderen Programm (reportlab,
  `tests/drawing/samples.txt`) gerade, über Kopf, hochkant, 1,6 Bildpunkte je Streifen, schief, unscharf, im Schatten, verrauscht,
  zu fett und zu mager gedruckt; Gegenproben: falsche Prüfziffer, Streifen direkt daneben, nur eine lesbare Linie, 120 Muster eines
  Raums (Jalousie, Fliesen, Rauschen) – nichts wird gemeldet.
- Die Mustertabellen von Code 128 und Code 39 stimmen mit denen von reportlab überein (107 und 44 Zeichen, 25.12.2026).
- Fuzz-Ziel `codes` (`tools/fuzz`, angelegt 25.12.2026, noch nicht gelaufen; die CI fährt alle Ziele).

## Offen

Echte Aufnahmen mit einer Kamera (Gerät), OFFEN-PLAN 9.11 und 11.13.
