# ultar-modeld – Modellpakete des Helfers einrichten

Stand: 15.12.2026 · Beleg: Linux (Unit-Tests, Bau auf server1); am Gerät noch nicht gelaufen · gehört zu
[../architecture/adr-modellpakete.md](../architecture/adr-modellpakete.md) (Schritte 2 und 3), OFFEN-PLAN 5.14a/5.14b

## Zweck

Der Dienst findet signierte Modellpakete auf den Laufwerken (`/media/<laufwerk>/ultar-models/`), sagt, wie gut jedes
zum Gerät passt (Arbeitsspeicher, Grafikeinheit mit Vulkan, freier Platz), und installiert eines nach
`/data/ultar/models` – erst nachdem eine verwaltende Person es im Systemdialog bestätigt hat. Jeder Teil und jede ganze
Datei wird gegen das signierte Manifest geprüft (Baustein `system/core/ultar-modelpack`); ein Abbruch (Stick gezogen,
Strom weg) setzt beim nächsten Mal dort fort, wo er war. Er ist der einzige, der den Modellordner schreibt; der
Modell-Dienst `ultar-llm` liest ihn und nimmt das neue Modell beim nächsten Laden (`config::pick_model`).

## Aufbau

Vertrag `model` (`system/core/ultar-bus/src/messages/model.rs`):

| Teil | Inhalt |
|---|---|
| Thema `model.state` (behalten) | Pakete (Id, Version, Name, Stufe, Größe, Lizenz, Speicherbedarf, Passung, Ort, installiert), Zahl der abgelehnten Manifeste, Gerät (Speicher, Vulkan, frei), Auftrag (Phase, Paket, Bytes, Grund eines Fehlers) |
| `model.install {id}` | prüft Passung und ob schon ein Auftrag läuft, fragt dann `sysdialog.authenticate` mit dem Gegenstand `model.confirm.install` (Name, Größe, Lizenz, Laufwerk – gezeigt und an die Freigabe gebunden); die Antwort kommt sofort (gestartet oder Grund), der Fortschritt im Thema |
| `model.scan {}` | sieht die Laufwerke sofort neu an |

Phasen: `Confirming` → `Copying` → `Assembling` → `Done` oder `Failed` (`Declined`, `Checksum`, `Missing`, `Space`,
`Io`). Ein unsigniertes oder fremd signiertes Paket wird nie angeboten, nur gezählt. Entfernen eines Pakets ist noch
nicht gebaut (offen).

Rechte: Benutzer `modeld` (859), Gruppe mit `busd` und `logd`, keine Kernrechte, Syscall-Profil `app`, kein Netz. Eigener
Ordner `/data/ultar/models` mit Modus `0755` (`public_dirs`), damit `ultar-llm` und `ultar-voiced` lesen. Bus-Regeln:
`system.modeld` bietet `model`, veröffentlicht `model.state`, ruft nur `sysdialog.authenticate`; `app.settings` darf
`model.install` und `model.scan` rufen und `model.state` lesen. Dienstdatei `rootfs/etc/ultar/services/modeld.toml`.

Oberfläche: Einstellungen › Assistent, Abschnitt „Helfer einrichten: Sprachmodell“ (`apps/ultar-settings/src/view/models.rs`):
Speicher, Grafikeinheit, freier Platz; jedes Paket mit Größe, Stufe und Lizenz; „Installieren“ beim passenden (das
beste hervorgehoben), sonst der Grund; während des Auftrags Phase und Fortschrittsbalken; „Suchen“ sieht die
Laufwerke neu an. Texte `app.settings.models.*` in Arabisch, Englisch, Deutsch; der Systemdialog zeigt
`model.confirm.install` (Teil `ultar_bus::messages::model::PART`, geladen von Desktop und Handy).

## Verhalten und Grenzen

`tools/release/model-stick.sh` schreibt Manifest, Signatur und Teile nach `ultar-models/` (Lieferung `models`,
[delivery.md](delivery.md)). Der Stick für den ersten Test (SanDisk 57 GB, ext4, 15.12.2026) trägt
`qwen4-35b-a3b-ud-q4_k_xl` (Teile aus `ultar-modelpack stick`, 36,2 GB); die Signatur `.sig` aus dem Lauf der
Lieferung fehlt noch – ohne sie bietet der Dienst das Paket nicht an.

## Prüfung

`cargo test -p ultar-modeld` (Gerät: Speicher, freier Platz; Passung, Reihenfolge, unsigniertes Manifest abgelehnt;
Fehlerzuordnung; Größenangabe), `ultar-bus` (Vertrag, Texte), `ultar-busd` (Sockel und Gruppen der Dienste),
`ultar-settings` (Bau). Nicht geprüft: am Gerät (Systemdialog, Installation von 36 GB, Übernahme durch `ultar-llm`).

## Offen

Netzquelle zum Store-Server, Entfernen eines Pakets, `voiced` nach einem Sprachpaket neu starten, dieselbe Karte
im Helfer-Blatt, Lauf am Gerät (OFFEN-PLAN 5.14a/b).
