# Server

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Betreiber und Entwickler der Serverseite

## Zweck

Der Server versorgt Geräte mit Store und Updates und vermittelt Konten, Rufnummern und Verbund. Store und Updates gehen ohne Konto.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| `ultraos-server` | `server/ultraos-server` | Konten, Rufnummern, Store-Katalog, Update-Kanäle, Verbund-Relais (Rust, SQLite) |
| `ultar-signd` | `server/ultar-signd` | Signierdienst des älteren Lieferwegs |
| Portal | eigenes Repository `codecraft-platform` | Kundenkonto; reicht Lieferungen aus GitHub durch |
| Geräteseite | `system/services/ultar-cloud` | Konto und Store aus Sicht des Geräts |
| Ende-zu-Ende-Test | `server/cloud-e2e` | Server und Gerät zusammen |

## Vertrauensmodell

- Der Server ist kein Vertrauensanker. Er kann Pakete zurückhalten, aber nicht fälschen.
- Ein Gerät weist sich mit seinem eigenen Schlüssel aus; Marken sind an das Gerät gebunden.
- Das Relais sieht nur verschlüsselte Daten.
- Ein entferntes oder ersetztes Gerät verliert seine Marken sofort. In der Fassung, die heute auf dem Server läuft, gelten sie noch bis zu
  30 Tage weiter (N-46, [Sicherheit](../SICHERHEIT.md#offene-befunde)).
- Falsche Kennwörter bremsen erst und sperren dann: nach 20 in 15 Minuten von derselben Adresse, nach 200 insgesamt.
- Je Adresse gelten Grenzen für Übertragungen, Verbindungen und Tempo.

## Betreiben

Einrichtung und alle Variablen: [`DEPLOY.md`](../../server/ultraos-server/DEPLOY.md). Schnittstellen und Fehlercodes:
[`API.md`](../../server/ultraos-server/API.md). Signierdienst: [`SIGNING.md`](../../server/ultar-signd/SIGNING.md). Lieferweg und
regelmäßige Aufgaben: [LIEFERUNG.md](../LIEFERUNG.md).

## Vor dem produktiven Betrieb

Überwachung mit Meldung, Grenzen je Adresse, Sperre je Konto, Sicherung mit Rückspielprobe, Lasttest und das Ausrollen mit einem Befehl
(`deploy/ausrollen.sh`, mit Rückweg) sind gebaut und unter Linux geprüft (24.12.2026, `deploy/test-betrieb.sh`). Die nächtliche CI
wiederholt die Prüfung.
**Auf dem Server läuft noch die frühere Fassung.** Es fehlen das Ausrollen durch den Inhaber und eine Prüfung von außen (OFFEN-PLAN 7.9).
Das Kundenkonto ist gebaut, aber nicht ausgerollt (OFFEN-PLAN 10.2).

## Prüfen

```bash
cd server/ultraos-server && cargo test
cd server/cloud-e2e && cargo test
server/ultraos-server/deploy/test-betrieb.sh   # Sicherung, Grenzen, Wache, Ausrollen
```

## Vertiefung im Archiv

[Store und Updates ohne Konto](../archiv/integration/server-store-updates.md) ·
[Konto über das Portal](../archiv/PORTAL-KONTO.md) · [Lieferung](../archiv/integration/delivery.md) ·
[Release](../archiv/integration/release.md)
