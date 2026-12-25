# Unbenutzter Code, der bewusst stehen bleibt

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 · Für: Entwickler

Stellen mit `#[allow(dead_code)]` verweisen hierher. Der Code ist gebaut, aber noch nicht angeschlossen. Alle Stellen findet:

```bash
grep -rn "docs/referenz/WARNUNGEN.md" platform system
```

| Bereich | Warum er bleibt |
|---|---|
| `platform/ultar-shell` | alte Oberfläche; entfällt als Ganzes |
| `system/services/ultar-audio` | Wege für Mikrofon, Mischer und Modem, die noch niemand ruft |
| `kernel/ultar-kern` | Hilfen und Felder für NVIDIA und Geräte, einzeln im Code begründet |

Wer eine Stelle anschließt oder streicht, entfernt die Markierung. Neue Stellen brauchen einen Grund im Code. Zählung und
Einzelheiten vom November: [Archiv](../archiv/OFFEN-WARNUNGEN.md).
