# Verbund

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: Entwickler, Sicherheitsprüfer

## Zweck

Geräte derselben Person arbeiten zusammen: Dateien senden, Zwischenablage teilen, Arbeit fortsetzen, Anrufe annehmen, Modelle leihen.

## Grundregeln

1. Nichts kommt ungefragt an. Das empfangende Gerät fragt immer seine Person.
2. Können mehrere Geräte etwas annehmen, wählt die sendende Person.
3. Rechte gelten je gekoppeltem Gerät und sind einzeln entziehbar.
4. Vertrauliche Einträge der Zwischenablage verlassen das Gerät nie.

## Aufbau

| Teil | Lösung |
|---|---|
| Dienst | `system/services/ultar-mesh`, Vertrag `mesh.*` am Systembus |
| Kanal | Noise XX mit X25519, ChaCha20-Poly1305 und BLAKE2s; beide Seiten beweisen ihren Schlüssel |
| Kopplung | Code über SPAKE2, fünf Versuche, fünf Minuten |
| Netz | Port 47810 (UDP zum Finden, TCP für den Kanal), nur offen, solange der Verbund an ist |
| Andere Netze | Relais des Konto-Servers leitet nur verschlüsselte Daten weiter |
| Identität | Verbundschlüssel an den Geräteschlüssel gebunden, Beglaubigung gilt 90 Tage. Vorgezeigt wird, was jetzt in ihrer Datei steht: beim Koppeln und bei jedem neuen Kanal, sonst alle 2 s nachgesehen. Wechselt sie, enden die übrigen Kanäle |
| Rechenaufgaben | nur Programme aus einem festen Ordner, in einer Zelle; ab Werk aus |

## Belegt und offen

Geprüft ist mit echten Prozessen unter Linux und mit zwei gekoppelten Maschinen in QEMU (Dateien, Neustart; 24.12.2026).
**Zwischen zwei echten Geräten ist der Verbund nie gelaufen** (OFFEN-PLAN 6.2). `OHNE_VERBUND=1` baut ein Abbild ohne ihn; ein solches
Abbild ist noch nicht gebaut (OFFEN-PLAN 6.6). Das Gerüst für die Beglaubigung ist auf dem Server noch nicht ausgerollt (OFFEN-PLAN 6.3a).

## Prüfen

```bash
cargo test -p ultar-mesh
tools/kern-test/verbund-zwei.sh       # zwei Maschinen in QEMU
tools/verbund-chaos/chaos.sh          # fünf Geräte und der Server unter Störungen, 20 Prüfungen
tools/kern-test/geraet-verbund.sh     # auf einem Gerät: Verbund, Starter, Zwischenablage ohne Handgriff
tools/kern-test/geraet-gegenstelle.sh # auf einem Gerät: ein zweites Gerät zum Koppeln, Senden, Abweisen
```

## Vertiefung im Archiv

[Verbund](../archiv/integration/ultar-mesh.md) · [Übergabe](../archiv/integration/mesh-handoff.md) ·
[Zwischenablage](../archiv/integration/mesh-clipboard.md) · [Anrufe](../archiv/integration/mesh-calls.md) ·
[Fernansicht](../archiv/integration/remote-view.md) · [Geräteidentität](../archiv/DEVICE-IDENTITY.md)
