# Server

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 · Für: Betreiber und Entwickler der Serverseite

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

## Betreiben

Einrichtung und alle Variablen: [`DEPLOY.md`](../../server/ultraos-server/DEPLOY.md). Schnittstellen und Fehlercodes:
[`API.md`](../../server/ultraos-server/API.md). Signierdienst: [`SIGNING.md`](../../server/ultar-signd/SIGNING.md). Lieferweg und
regelmäßige Aufgaben: [LIEFERUNG.md](../LIEFERUNG.md).

## Vor dem produktiven Betrieb

Gebaut und unter Linux geprüft sind die Sicherung mit Rückspielprobe und das Beenden aller Sitzungen. Noch offen sind ihre Einrichtung
auf dem Server, Überwachung, Verbindungsgrenzen, Lasttest und externer Sicherheitstest (OFFEN-PLAN 7.9). Das Kundenkonto ist gebaut, aber nicht ausgerollt (OFFEN-PLAN 10.2).

## Prüfen

```bash
cd server/ultraos-server && cargo test
cd server/cloud-e2e && cargo test
```

## Vertiefung im Archiv

[Store und Updates ohne Konto](../archiv/integration/server-store-updates.md) ·
[Konto über das Portal](../archiv/PORTAL-KONTO.md) · [Lieferung](../archiv/integration/delivery.md) ·
[Release](../archiv/integration/release.md)
