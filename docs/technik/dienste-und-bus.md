# Dienste und Systembus

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 · Für: Entwickler von Diensten

## Zweck

Alles, was Hardware, Netz, Konten oder Systemzustand betrifft, erledigt ein Dienst. Apps und Oberflächen fragen ihn über den Bus.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| `ultar-init` | `system/core/ultar-init` | erster Prozess; startet Dienste mit Kennung, Rechten, Filter und Grenzen |
| `ultar-busd` | `system/core/ultar-busd` | vermittelt Aufrufe und Themen nach Regeln |
| `ultar-bus` | `system/core/ultar-bus` | Bibliothek und Verträge (`src/messages/`) |
| `ultar-settingsd` | `system/core/ultar-settingsd` | Einstellungen je Gerät und je Person |
| `ultar-logd` | `system/services/ultar-logd` | Protokoll mit Hash-Kette |
| Dienste | `system/services/` | Liste mit Rechten: [referenz/DIENSTE.md](../referenz/DIENSTE.md) |

## Regeln

1. Jeder Dienst hat eine eigene Kennung und nur die Rechte, die seine Datei nennt und begründet.
2. Jede Datei nennt `netz = "an"` oder `"aus"`. Der Kern setzt es durch.
3. Unbekannte Schlüssel in einer Dienstdatei führen zur Ablehnung der ganzen Datei.
4. Am Bus ist verboten, was `bus-policy.toml` nicht erlaubt.
5. Was selten gebraucht wird, startet durch einen Aufruf (`wake`) und endet nach Ruhe (`idle_stop`).
6. Ein Dienst mit Netzkontakt läuft nie als root.

## Einen Dienst anlegen

1. Crate unter `system/services/ultar-<name>` mit dem Gerüst `ultar-svckit`.
2. Vertrag in `system/core/ultar-bus/src/messages/<name>.rs`: typisiert und mit Versionsnummer.
3. Kennung in `rootfs/etc/ultar/ids.toml`, Dienstdatei in `rootfs/etc/ultar/services/`, Regel in `bus-policy.toml`.
4. Tests: Logik, Dienst gegen den echten Vermittler, ausgelieferte Datei (`ultar-init/tests/shipped_services.rs`).
5. `python3 tools/doku-generieren.py` aktualisiert die Dienstliste.

Beispiel einer Dienstdatei (gekürzt aus `printd.toml`):

```toml
exec = "/usr/bin/ultar-printd"
user = 854
syscalls = "app"
netz = "an"
dirs = ["/data/ultar/print"]
manual = true
wake = ["call:print"]
idle_stop = 120
restart = "on-failure"
```

## Grenzen

Von den Auslösern nutzt bisher kein ausgelieferter Dienst `topic:`, `path:` oder `timer:` (OFFEN-PLAN 3.6). CPU-Grenzen je Dienst
fehlen (OFFEN-PLAN 7.7).

## Prüfen

```bash
cargo test -p ultar-init -p ultar-bus -p ultar-busd
tools/kern-test/init-e2e.sh           # Dienstverwalter auf dem Kern
tools/kern-test/dienste-e2e.sh        # alle Dienste zusammen
```

## Vertiefung im Archiv

[Systembus](../archiv/integration/ultar-bus.md) · [Dienstverwalter](../archiv/integration/ultar-init.md) ·
[Systemdienste](../archiv/integration/system-services.md) · [Einstellungen](../archiv/integration/ultar-settingsd.md) ·
[Protokoll](../archiv/integration/ultar-service-logd.md) · [Tonserver](../archiv/integration/ultar-audiod.md) ·
[SSH](../archiv/integration/ssh.md) · [Drucken](../archiv/integration/ultar-print.md)
