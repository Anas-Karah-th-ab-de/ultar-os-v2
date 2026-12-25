# ultar-prueffreigabe – das Tor des Prüfmodus für eigene Anwendungen

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 · geprüft gegen `main` 2fa720c9 (Zweig `offen/w3-modell`) · Beleg: Linux (Unit- und Ablauftests); kein Dienst, keine Oberfläche, kein Gerät

## Zweck

Wer seine eigene Anwendung prüfen lässt, bestätigt vorher genau, was geprüft werden darf. Dieser Baustein entscheidet für
jede einzelne Anfrage, ob sie davon gedeckt ist. Er öffnet selbst keine Verbindung und enthält **kein** Prüfwerkzeug;
Werkzeuge kommen erst, wenn der Dienst um dieses Tor steht (OFFEN-PLAN 5.16).

## Aufbau

Crate `system/core/ultar-prueffreigabe` (ohne Abhängigkeiten, ohne `unsafe`):

| Datei | Inhalt |
|---|---|
| `src/place.rs` | `Place`: Host und Anschluss einer `http`/`https`-Adresse, streng gelesen; `follow` für Weiterleitungen |
| `src/grant.rs` | `Draft` (Wunsch) → `Grant` (geprüfte Freigabe): Ziele mit genauem Host, Adressbereichen und Anschlüssen, Tempo, Zahl, Dauer; `lines` für die Frage an die Person |
| `src/gate.rs` | `Gate`: `ask` (je Anfrage), `redirect` (je Weiterleitung), `Stop` (Abbruch), `Journal` (Protokoll) |

Ablauf des Aufrufers: Adresse lesen → Namen **für jede Anfrage neu** auflösen → `ask` → Verbindung zur Adresse aus dem
`Permit`, nie zum Namen → bei einer Weiterleitung `redirect` und von vorn.

## Verhalten und Grenzen

- **Ohne Freigabe kein Netz** (`Gate::closed`): nur Quelltext und lokale Dateien.
- **Ziele:** höchstens 8, jeder Host genau genannt (kein Muster, keine Unterdomänen), je Ziel höchstens 8 Bereiche zu
  höchstens 256 Adressen. Nie erlaubt: 0.0.0.0/8, Rundruf, Multicast, link-lokale Adressen (dort antworten Cloud-Anbieter
  mit Schlüsseln der Maschine).
- **Auflösung:** führt der Name auch nur zu einer nicht freigegebenen Adresse, wird abgelehnt (DNS-Rebinding).
  `::ffff:a.b.c.d` zählt als `a.b.c.d`; Zahlenformen wie `0x7f.1` oder `2130706433` gelten nicht als Host.
- **Weiterleitungen:** jede ist ein neues Ziel mit derselben Prüfung; höchstens 5 hintereinander.
- **Grenzen:** höchstens 50 Anfragen je Sekunde (gleitende Sekunde), 100 000 je Freigabe, 480 Minuten; die Zeit misst eine
  Uhr, die nicht zurückgeht.
- **Abbruch:** `Stop` wirkt aus jedem Faden, sofort und endgültig; laufende Anfragen erfahren es über `Permit::holds`.
- **Protokoll:** jede Entscheidung mit Zeit, Host, Anschluss und Urteil, **bevor** etwas hinausgeht; ohne Protokoll keine
  Anfrage. Nie Pfade, Inhalte oder Zugangsdaten.
- Das Tor ist eine Bibliothek: es bindet nur Programme, die es fragen. Erzwungen wird die Grenze erst im Dienst (eigene Zelle
  ohne Netz, Verbindungen nur über den Dienst). Ob ein Ziel der Person gehört, kann es nicht wissen – das bestätigt sie.

## Prüfung

`cargo test -p ultar-prueffreigabe`: Lesen von Adressen, Bereiche, Grenzen der Freigabe; Ablauf `tests/gate.rs` (ohne
Freigabe, falscher Host/Anschluss/Adresse, Rebinding, Weiterleitungen, Tempo, Zahl, Zeit, Abbruch aus einem anderen Faden,
Protokoll voll, keine Geheimnisse im Protokoll).

## Offen

- siehe OFFEN-PLAN 5.16 – Dienst, Bestätigung im Systemdialog, Werkzeuge in einer Zelle, Übungsziel.

## Verlauf

- 24.12.2026: Baustein angelegt.
