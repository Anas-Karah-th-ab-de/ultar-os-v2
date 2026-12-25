# ultar-modeld – Modellpakete des Helfers einrichten

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 · geprüft gegen `main` 2fa720c9 (Netzquelle, Zweig `offen/w3-modell`) · Beleg: Linux (Unit-Tests, Bau auf server1; Entfernen 21.12.2026 als Prozess am Testbus); am Gerät noch nicht gelaufen · gehört zu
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
| `model.remove {id}` (seit 21.12.2026) | nur ein installiertes Paket; fragt `sysdialog.authenticate` mit `model.confirm.remove` (Name, Größe auf dem Gerät); erst nach „Ja“ gehen seine Dateien mit ihren Prüfmarken, danach seine Zeile in `installed.toml` (`Store::remove` in `ultar-modelpack`). Dateien, die ein anderes installiertes Paket nennt, bleiben; nur Ordner der Rollen (`llm`, `voice`, `voice/npu`) und schlichte Namen werden angefasst. Danach Phase `Idle`, bei „Nein“ `Failed`/`Declined`, bei einem Fehler `Failed`/`Io` |
| `model.scan {}` | sieht die Laufwerke sofort neu an |

Phasen: `Confirming` → `Copying` → `Assembling` → `Done` oder `Failed` (`Declined`, `Checksum`, `Missing`, `Space`,
`Io`). Ein unsigniertes oder fremd signiertes Paket wird nie angeboten, nur gezählt.

**Netzquelle (seit 24.12.2026, OFFEN-PLAN 5.14a) – gebaut, in der ausgelieferten Dienstdatei aus.** Mit `--server
https://…` fragt der Dienst beim Start, jede Stunde und bei `model.scan` den Store-Server nach seinen Paketen
(`ultar_modelpack::net::Server`: `ultar-models/packs.txt`, Manifest, `.sig`) und zeigt die mit bekanntem Schlüssel
signierten als `Place::Server`; liegt dasselbe Paket auf einem Laufwerk, gilt das Laufwerk. Rückfrage, Prüfung und Ablage
sind dieselben wie vom Stick, der Systemdialog nennt den Server statt des Laufwerks. Ein abgerissener Teil wird mit
`Range` fortgesetzt; nach fünf Versuchen ohne neues Byte endet der Auftrag mit Grund und setzt später dort fort.
Umleitungen werden nicht verfolgt. `source = net` aus dem Installer wird eingelöst, sobald der Server das Paket hat. Zum
Einschalten fehlt nur noch, dass das Portal `models` ausliefert ([delivery.md](delivery.md)). Dann ein Befehl:
`tools/release/modelle.py an <https-adresse> --trusted rootfs/etc/ultar/trusted-keys` prüft den Server wie ein Gerät (Liste,
Manifest, Unterschrift, jeder Teil mit `Range`, keine Umleitung) und trägt erst dann Adresse und `netz = "an"` in `modeld.toml` und
den Grund in die Prüfung der Dienstdateien ein; `modelle.py aus` nimmt beides zurück. Einchecken bleibt beim Inhaber: ein neues Recht.

Kein Neustart der Modell-Dienste nötig: `ultar-llm` wählt sein Modell beim Laden (`resolve`/`pick_model` in
`src/service.rs`, `src/config.rs`; ein geladenes Modell bleibt bis zum Entladen im Leerlauf), `ultar-voiced` sieht in
jedem 1-s-Takt in seinen Modellordner (Test `choices_are_checked_and_a_missing_model_is_said` in
`ultar-voiced/tests/process.rs`: ein Modell, das während des Laufs kommt, ist wählbar, eines, das geht, verschwindet –
Linux 21.12.2026).

Rechte: Benutzer `modeld` (859), Gruppe mit `busd` und `logd`, keine Kernrechte, Syscall-Profil `app`, kein Netz (`netz = "aus"`, vom Kern erzwungen). Eigener
Ordner `/data/ultar/models` mit Modus `0755` (`public_dirs`), damit `ultar-llm` und `ultar-voiced` lesen. Bus-Regeln:
`system.modeld` bietet `model`, veröffentlicht `model.state`, ruft nur `sysdialog.authenticate`; `app.settings` darf
`model.install`, `model.remove` und `model.scan` rufen und `model.state` lesen; seit 21.12.2026 (UI-5) auch `system.shell` `model.install` und `model.remove` (nicht `model.scan`) und `model.state` – die Modellkarte im Helfer-Blatt; der Helfer selbst, der Verbund und Apps nie (Test `only_the_persons_surfaces_ask_to_install_or_remove_a_model_pack`). Dienstdatei `rootfs/etc/ultar/services/modeld.toml`.

Oberfläche: Einstellungen › Assistent, Abschnitt „Helfer einrichten: Sprachmodell“ (`apps/ultar-settings/src/view/models.rs`):
Speicher, Grafikeinheit, freier Platz (gibt es den Modellordner noch nicht, der des Laufwerks, `src/device.rs`, seit
24.12.2026; vorher hieß es dann „passt nicht“); jedes Paket mit Größe, Stufe und Lizenz; „Installieren“ beim passenden (das
beste hervorgehoben), sonst der Grund; während des Auftrags Phase und Fortschrittsbalken; „Suchen“ sieht die
Laufwerke neu an. Texte `app.settings.models.*` in Arabisch, Englisch, Deutsch; der Systemdialog zeigt
`model.confirm.install` (Teil `ultar_bus::messages::model::PART`, geladen von Desktop und Handy). Seit 21.12.2026 (UI-5):
„Entfernen“ am installierten Paket (`model.remove`), und dieselbe Karte im Helfer-Blatt des Desktops nach der Tafel
`HelperModelSheet` (`platform/ultar-desktop/src/view/helper_model.rs`): Gerät, Stufen als Auswahl mit Passung (nicht
passende deaktiviert mit Grund, die beste vorgewählt), installiertes Modell mit „Entfernen“, „Später“, „Installieren“;
sie steht im Blatt, solange der Helfer nicht mit eigenem Modell denkt oder eine Arbeit läuft. Der Installer nimmt die
Wahl in Schritt 8 auf (`[models]` in `selection.toml`, [installer-boot.md](installer-boot.md)).

**Wahl des Installers beim ersten Start (seit 21.12.2026, UI-5).** `ultar-modeld --selection
/data/ultar/install/selection.toml` (`modeld.toml`) liest `[models]` über `ultar_modelpack::selection::read`: nur eine
Datei von root, für Gruppe und andere nicht schreibbar, höchstens 16 KiB (sonst gilt sie als nicht da). `source = stick`:
sobald der Stick mit dem signierten Paket da ist (beim Start und bei jedem Nachsehen), installiert der Dienst es
**ohne neue Rückfrage** – die Person hat es beim Installieren gewählt, als die, die den Administrator anlegt;
Signatur, jeder Teil und jede Datei werden wie bei jeder Installation geprüft. Einmal: danach steht die Marke
`.installer-choice` im Modellordner (`src/choice.rs`). `net` wartet auf einen Server (`--server`, oben), `later` tut nichts.
`ultar-voiced --selection …` schaltet „Hey KM“ ein, wenn `voice = true` und der Dienst noch keine eigenen Einstellungen
hat (eine spätere Wahl in den Einstellungen gewinnt). Belege Linux 21.12.2026 auf 192.168.10.163: `ultar-modelpack`
`selection`-Tests, `ultar-modeld` `tests/install.rs` `the_installers_choice_installs_the_pack_from_the_stick_once`,
`ultar-voiced` `state`-Test; nicht in QEMU, nicht am Gerät.

## Verhalten und Grenzen

`tools/release/model-stick.sh` schreibt Manifest, Signatur und Teile nach `ultar-models/` (Lieferung `models`,
[delivery.md](delivery.md)). Der Stick für den ersten Test (SanDisk 57 GB, ext4, 15.12.2026) trägt
`qwen4-35b-a3b-ud-q4_k_xl` (Teile aus `ultar-modelpack stick`, 36,2 GB); die Signatur `.sig` aus dem Lauf der
Lieferung fehlt noch – ohne sie bietet der Dienst das Paket nicht an.

## Prüfung

`cargo test -p ultar-modeld` (Gerät: Speicher, freier Platz; Passung, Reihenfolge, unsigniertes Manifest abgelehnt;
Fehlerzuordnung; Größenangabe), `ultar-bus` (Vertrag, Texte), `ultar-busd` (Sockel und Gruppen der Dienste),
`ultar-settings` (Bau). Entfernen (21.12.2026): `ultar-modelpack` `tests/pack.rs`
`removing_a_pack_takes_its_own_files_and_leaves_shared_ones`; `ultar-modeld` `tests/install.rs`
`an_installed_pack_is_removed_only_after_the_administrator_said_yes` (der Dienst als Prozess am Testbus: unbekanntes
Paket ohne Frage abgelehnt, „Nein“ entfernt nichts, „Ja“ entfernt Datei und Zeile). Knopf und Karte (21.12.2026, Linux, server1): `ultar-settings` `tests/memory.rs`
`an_installed_model_offers_remove_and_the_service_is_asked`, `ultar-desktop` `tests/helper.rs`
`the_model_card_offers_the_sizes_installs_removes_and_later_closes_it`. Nicht geprüft: am Gerät (Systemdialog,
Installation von 36 GB, Übernahme durch `ultar-llm`).

## Offen

Siehe OFFEN-PLAN 5.14a/b/c.
