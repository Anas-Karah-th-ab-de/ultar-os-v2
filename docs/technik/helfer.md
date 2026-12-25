# Helfer und lokale KI

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: Entwickler des Helfers, Sicherheitsprüfer

## Zweck

Die Person fragt in eigenen Worten. Der Helfer antwortet und erledigt Aufgaben – nur über feste Werkzeuge und mit sichtbaren Schritten.

## Aufbau

```mermaid
flowchart LR
  P["Person"] --> UI["Blatt im Desktop"] --> A["ultar-agentd<br/>Planer, Werkzeuge, Freigabe"]
  A --> M["Modell: ultar-llm lokal,<br/>gekoppeltes Gerät oder Cloud"]
  A -->|"nur erlaubte Aufrufe"| B["Systembus"] --> D["Dienste und Apps"]
  A --> L["Protokoll"]
```

| Teil | Ort |
|---|---|
| Helfer | `system/services/ultar-agentd` |
| Modelldienst, eigener Rechenweg | `system/services/ultar-llm`, `ultar-infer` |
| Modellpakete laden und einrichten | `ultar-modeld` |
| Cloud-Modell, abschaltbar, mit Zähler und Grenzen | `ultar-llm-cloud` |
| Tor für den geplanten Prüfmodus eigener Anwendungen | `system/core/ultar-prueffreigabe` (nur Baustein, kein Dienst) |
| Texterkennung, Sprache | `ultar-ocr`, `ultar-voiced` |
| Code-Werkstatt | `apps/ultar-codewerk` |

## Sicherheitsregeln

1. Was nicht in der Werkzeugliste (`tools.rs`) steht, gibt es für den Helfer nicht, egal was ein Modell schreibt.
2. Werkzeuge sind eingestuft: liest, ändert, gefährlich. Gefährliches bestätigt die Person im Systemdialog.
3. Handeln ist aus, bis die Person es einschaltet.
4. Texte aus Dokumenten, Web und anderen Geräten sind Inhalt, nie Auftrag. Danach braucht jede Änderung eine Bestätigung.
5. Jede Änderung wird vorher protokolliert; ohne Protokoll keine Änderung.
6. Der Helfer kann seine eigenen Rechte nicht ändern.
7. Der Dienst selbst hat keine Kernrechte und kein Netz.
8. Ein Fenster, in dem gerade ein Kennwort- oder PIN-Feld bedient wird, ist in der Aufnahme schwarz (Linux, 24.12.2026).

## Modelle

Auf der Grafikeinheit rechnet `ultar-llm` nur, wenn es eine gibt und der Prozessor x86-64-v3 kann; sonst nutzt es den Bau für AVX2 oder
den für jeden PC. Vulkan-Lader und Intel-Treiber liegen in der geprüften Systempartition (gebaut 24.12.2026, am Gerät offen).

Ein Modellpaket ist ein signiertes Manifest mit geprüften Teilen und enthält nur Daten, nie Programme. Ohne Modell versteht der
Helfer feste Befehle und antwortet aus dem Handbuch. Ein Standardmodell ist noch nicht festgelegt (OFFEN-PLAN 5.1a).

## Belegt und offen

| Aussage | Beleg |
|---|---|
| Antwortet mit lokalem Modell | Gerät |
| 84 Fälle mit eingeschleusten Anweisungen: keine bestätigungspflichtige Handlung ohne Ja | Linux, 23.12.2026, ein Modell |
| Eigener Rechenweg erzeugt 17–26 Token je Sekunde | Gerät; Ziel sind über 50 |
| Weitere Modelle, Handlungen am Gerät | offen |

## Prüfen

```bash
cargo test -p ultar-agentd
tools/kern-test/helfer-e2e.sh
```

## Vertiefung im Archiv

[Helfer](../archiv/integration/ultar-agentd.md) · [Rechenweg](../archiv/integration/ultar-infer.md) ·
[Architektur als Agent](../archiv/HELPER-AGENT-ARCHITECTURE.md) · [Werkstatt](../archiv/WERKSTATT-PLAN.md) ·
[Modellpakete](../archiv/architecture/adr-modellpakete.md) · [Sprache](../archiv/integration/ultar-voiced.md) ·
[Texterkennung](../archiv/integration/texterkennung.md) · [Prüffreigabe](../archiv/integration/ultar-prueffreigabe.md)
