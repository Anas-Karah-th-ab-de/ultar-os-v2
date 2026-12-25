# Ultar OS

<div dir="rtl">

**نظام تشغيل مستقل من KM Code Craft** – نواة خاصة مكتوبة بلغة Rust، والعربية أولًا.

</div>

Ultar OS is an independent operating system by **KM Code Craft** with its own kernel written in Rust and Arabic as its first language.
It targets x86-64 PCs: desktop, server and workstations for local AI. English overview: [docs/UEBERBLICK.en.md](docs/UEBERBLICK.en.md).

Ultar OS ist ein eigenständiges Betriebssystem mit eigenem Kern in Rust. Schlüssel, Updates und Daten bleiben beim Betreiber.

![Ultar OS im Emulator, arabische Oberfläche](tools/release/site/img/shots/qemu-settings-ar.webp)

> **Reife:** Version 0.9.9 ist ausgeliefert. Geeignet für Vorführung, Bewertung und beaufsichtigten Pilotbetrieb auf dem Referenzgerät
> Beelink GTi15 Ultra, nicht für den Produktionseinsatz. Einzelheiten: [docs/STAND.md](docs/STAND.md).

## Was es kann

| Bereich | Heute |
|---|---|
| Vertrauen | Secure Boot mit eigenen Schlüsseln, signierte Updates mit automatischem Rückfall, Rettungssystem |
| Daten | immer verschlüsselt, Schlüssel im TPM mit PIN oder über Passphrase |
| Abschottung | jede App in eigener Zelle, jeder Dienst mit eigener Kennung und eigenen Rechten |
| Desktop | 15 System-Apps, Store, Einstellungen; Arabisch, Englisch und Deutsch |
| Lokale KI | Helfer mit Modell auf dem Gerät; Gefährliches nur nach Bestätigung |
| Andere Programme | Linux und Windows in Zellen (im Emulator belegt); Android nur als Laufzeit |

Womit jede Fähigkeit belegt ist, steht in [docs/STAND.md](docs/STAND.md).

**Nicht dabei:** Handy und ARM64, Bereitschaft und Akku-Steuerung, NVIDIA-Grafik, Ton über Bluetooth. IPv6 ist gebaut, aber
ausgeschaltet; WireGuard-VPN ist nur im Emulator belegt. Eine unabhängige Sicherheitsprüfung gab es noch nicht. Vollständig: [docs/HARDWARE.md](docs/HARDWARE.md), [docs/SICHERHEIT.md](docs/SICHERHEIT.md).

## Einstieg

| Ich möchte … | Dokument |
|---|---|
| verstehen, was das ist | [Überblick](docs/UEBERBLICK.md) · [English](docs/UEBERBLICK.en.md) · [العربية](docs/UEBERBLICK.ar.md) |
| es übernehmen oder prüfen | [Übergabe](docs/UEBERGABE.md), [Sicherheit](docs/SICHERHEIT.md) |
| es installieren | [Installation](docs/INSTALLATION.md), [Hardware](docs/HARDWARE.md) |
| mitentwickeln | [Entwicklung](docs/ENTWICKLUNG.md), [Architektur](docs/ARCHITEKTUR.md) |
| eine Version ausliefern | [Lieferung](docs/LIEFERUNG.md) |
| wissen, was noch fehlt | [Offene Punkte](docs/OFFEN-PLAN.md) |
| alles sehen | [Verzeichnis der Dokumente](docs/README.md) |

## Bauen und prüfen

Ubuntu 24.04 mit `rustup`; der Kern braucht zusätzlich QEMU und Rust-Quellen.

```bash
cargo run -p ultar-check -- all                # Regeln des Repositories
cargo test --workspace --exclude ultar-llm     # alle Tests des Systems
tools/kern-test/ci.sh                          # Kern bauen und in QEMU prüfen
```

Alle Voraussetzungen und der Ablauf einer Änderung: [docs/ENTWICKLUNG.md](docs/ENTWICKLUNG.md). Wer hier arbeitet, Mensch oder KI, beginnt mit [AGENTS.md](AGENTS.md).

## Aufbau

| Ordner | Inhalt |
|---|---|
| `kernel/` | Kern und Lader |
| `drivers/` | Treiberlogik und Treiberpakete |
| `system/` | erster Prozess, Systembus, Starter, Update, Dienste |
| `platform/` | Compositor, Desktop, Sperre, Baukasten |
| `apps/`, `external/` | System-Apps, Ultar Office |
| `server/` | Konto, Store, Updates |
| `rootfs/` | Dateien für das Abbild |
| `design/`, `assets/` | Entwürfe, Marke, Schriften |
| `tools/`, `scripts/` | Bauen, Prüfen, Liefern |

## Kontakt und Lizenz

**KM Code Craft** · <https://code-craft.tech> · <info@code-craft.tech> · developed by Mohamad Anas Kara Mohamad (محمد أنس قرة محمد)

Geschlossene Lizenz, alle Rechte vorbehalten: [LICENSE](LICENSE). Zugang zum Repository gibt kein Recht am Code. Bestandteile Dritter
stehen unter ihren eigenen Lizenzen (`tools/ci/fremdbestandteile.toml`). Schwachstellen bitte vertraulich an die Adresse oben melden.
