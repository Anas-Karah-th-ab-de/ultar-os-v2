# ADR: Modellpakete bei der Ersteinrichtung (Helfer und „Hey KM“)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` ca194da0 · Beleg: Linux (Baustein `ultar-modelpack`, 13.12.2026); Dienst, Oberfläche und Lieferung unbelegt (noch nicht gebaut)

Status: **angenommen (Entwurf des Inhabers vom 13.12.2026, Entscheidungen nach Sicherheit und Tempo selbst getroffen); Schritt 1 gebaut, Dienst `ultar-modeld` und Tafel in Einstellungen › Assistent seit 15.12.2026 gebaut ([../integration/ultar-modeld.md](../integration/ultar-modeld.md)), Rest offen – `docs/OFFEN-PLAN.md` 5.14** · gehört zu
[../HELFER-AYO-PLAN.md](../HELFER-AYO-PLAN.md), [../integration/ultar-llm-bus.md](../integration/ultar-llm-bus.md),
[../integration/ultar-voiced.md](../integration/ultar-voiced.md), [../integration/delivery.md](../integration/delivery.md)

## Vorgabe

Der Inhaber (13.12.2026): Beim ersten Start meldet das Gerät, was es kann; die Person bekommt das passende Modell für
die Aufgaben des Helfers vorgeschlagen und lädt es in der Ersteinrichtung einfach herunter – auch offline über einen
USB-Stick. Nur signierte Modelle, mit Prüfsummen. Oberfläche in Arabisch, Englisch, Deutsch.

## Ausgangslage (geprüft am Code, `main` ca194da0)

| Teil | Bereit für ein geladenes Modell? | Beleg |
|---|---|---|
| Helfer-Blatt (Super+H, `platform/ultar-desktop`) | **ja.** Läuft ohne Modell als `Brain::Minimal` (feste Befehle) und zeigt den Ort des Denkens; sobald `llm.state` `ready` meldet, wählt `ultar-agentd` `Brain::Local` (`src/brain.rs`). Keine Seite zum Laden eines Modells am Desktop. | Linux (Tests `ultar-desktop/tests/helper.rs`, `ultar-agentd`) |
| Modell-Dienst `ultar-llm` | **ja.** Sucht `.gguf` in `/data/ultar/models` (seit diesem ADR auch `/data/ultar/models/llm`), nimmt das größte, das in den Speicher passt; Rechenkern `infer` (Vulkan + MTP, Teilvokabular `<modell>.mtp-vocab` daneben) mit Rückfall auf llama.cpp. `rootfs/etc/ultar/llm.toml` nennt kein Modell (5.1a). Der Bau für die Grafikeinheit ist nicht im Release-Abbild (5.1d). | Linux · gebaut |
| Laden von Modellen heute | **nein (unsicher).** Nur die alte Oberfläche `platform/ultar-shell` (nicht im Abbild) lädt über `ultar-llm/src/models.rs` von Hugging Face oder Ollama – ohne Signatur, SHA-256 nur, wo die Quelle sie liefert. | gelesen |
| Sprachsteuerung „Hey KM“ (`ultar-voiced`) | **teilweise.** Dienst im Abbild, Erkennung des Weckworts, Ablauf und Übergabe an den Helfer gebaut. Es fehlen im Abbild die Programme `whisper-server` und `espeak-ng` (Pakete in `tools/ultar-paketbau/pakete/`) und jedes whisper-Modell; `voice.set_locked`/`voice.owner_confirmed` ruft niemand (5.6). | Linux (Prozess-Tests mit Fake-Karte) |
| Installer, Schritt 8 „Komponenten“ | **vorbereitet.** `Component::Assistant` gibt es, sie wird nicht angeboten, weil der Katalog keinen Eintrag hat (`platform/ultar-installer-ui/src/components.rs`). | gelesen |
| Signierte Lieferung | **ja, wiederverwendbar.** Store-Schlüssel (`ULTAR_KEY_STORE`), vertraute Schlüssel `/etc/ultar/trusted-keys` mit Widerruf, Laden mit Fortsetzen und Prüfsummen für große Laufzeit-Komponenten im Store (`apps/ultar-store/src/component/fetch.rs`). Release-Anhänge sind höchstens 2 GiB groß. | Linux |

Ergebnis: Helfer-Oberfläche und Modell-Dienst laufen mit einem Modell, sobald es im Modellordner liegt. Es fehlt der
**sichere Weg dorthin** (signiert, fortsetzbar, offline) und für „Hey KM“ zusätzlich die beiden Programme im Abbild.

## Entscheidung

1. **Ein Modellpaket ist ein signiertes Manifest plus Teile.** `<id>.modelpack.toml` mit `.sig` (Ed25519 streng,
   Bereich `ultar-modelpack-v1`, dieselben vertrauten Schlüssel und Widerrufszeilen wie Katalog und `.uap`). Jede Datei
   ist in Teile zu höchstens 1,5 GiB geschnitten (jeder Teil passt in einen Release-Anhang); jeder Teil heißt nach seiner
   SHA-256 und wird beim Empfang geprüft, jede ganze Datei noch einmal. Woher die Bytes kommen, ist gleich – nur die
   Prüfsummen im signierten Manifest entscheiden.
2. **Nur Daten, nie Programme.** Ein Paket bringt Gewichte (GGUF), das MTP-Teilvokabular und whisper-Modelle. Jede Rolle
   erlaubt nur ihre Dateinamen (`.gguf`, `mmproj-…gguf`, `<chat>.gguf.mtp-vocab`, `ggml-{tiny,base,small,medium}.bin`).
   `whisper-server`, `espeak-ng` und der Grafik-Bau von `ultar-llm` kommen mit dem signierten Systemabbild bzw. seinen
   Updates (5.6, 5.1d).
3. **Vier Stufen, eine Empfehlung.** Das Gerät meldet Speicher, Grafikeinheit (Vulkan) und freien Platz; vorgewählt ist
   die größte Stufe, die passt (Speicher, Grafik, Platz = Paket + ein Teil + 4 GiB Reserve). Was nicht passt, wird mit
   Grund grau gezeigt und ist nicht wählbar.

   | Stufe | Für | Helfer-Modell | Sprache („Hey KM“) | Bedarf |
   |---|---|---|---|---|
   | `klein` | Handy, kleine PCs | Qwen3 1.7B Q4_K_M (ca. 1,1 GB) | whisper `base` (142 MB) | 4 GB Speicher |
   | `standard` | PC mit 16 GB | Qwen3 8B Q4_K_M (ca. 5 GB) | whisper `small` (466 MB) | 12 GB Speicher |
   | `gross` | PC mit 48 GB und Grafik (Beelink, 96 GB) | Qwen4-35B-A3B UD-Q4_K_XL (36,2 GB, Apache-2.0) + `.mtp-vocab` (Entscheidung des Inhabers 15.12.2026, vorher Qwen3.6-35B-A3B) | whisper `small` | 40 GB Speicher, Vulkan |
   | `extra` | Zusatz, nie allein | Sehen: Qwen2.5-VL 7B + Projektor | – | 8 GB Speicher |

   Zur Stufe `gross` (15.12.2026): Qwen4 läuft im eigenen Rechenweg unter dem Ultar-Kern mit 17,8 / 26,5 Token/s
   ohne/mit MTP (`integration/ultar-infer.md`, Teil G); im Helfer-Test lag es bei den Werkzeugaufrufen gleichauf bis
   knapp unter Qwen3.6 (richtig 17/18 und 25/28 gegen 18/18 und 27/28, `integration/ultar-agentd.md`). Die Datei ist
   mit 36,2 GB größer als Qwen3.6 (rund 22 GB): Geräte mit 32 GB fallen aus der Stufe. Paket: `tools/llm-modelpack.sh`; geliefert als Lieferung `models` (Manifest `tools/release/models/`, signiert mit dem Store-Schlüssel), Teile per Stick mit `tools/release/model-stick.sh` (`integration/delivery.md`).

   Wer keine Stufe nimmt, behält den Helfer mit festen Befehlen oder nutzt das Modell eines Geräts im Verbund
   (`Brain::Mesh`). Die Größen in der Tabelle sind die des Katalogs in `ultar-llm/src/models.rs`; verbindlich ist das
   Manifest. Lizenzen nur Apache-2.0 und MIT (beim Packen geprüft; Qwen2.5-VL 3B fällt deshalb weg).
4. **Ablage `/data/ultar/models`.** `llm/` für `ultar-llm`, `voice/` für `ultar-voiced` (Dienstdatei bekommt
   `--models /data/ultar/models/voice`), `voice/npu/` für dieselben Whisper-Modelle als Netze der NPU (Rolle `stt-npu`:
   `whisper-<name>-{enc,kv,dec}.blob`, `.json`, `-vocab.json`, gebaut mit `tools/npu/whisper.py`, als Paket
   `whisper-npu-<name>` der Stufe `extra` geschnitten mit `tools/npu/whisper-modelpack.sh`); Helfer-Modelle für `ultar-llm` schneidet `tools/llm-modelpack.sh <modell.gguf> <ziel> [stufe]` (Rollen `chat` + `mtp-subset`, Lizenz aus `general.license`, nur Apache-2.0/MIT; ohne `<modell>.gguf.mtp-vocab` bricht es ab – erzeugt mit `system/services/ultar-infer/tools/mkvocab.sh`); Dateien 0644, Ordner 0755, geschrieben nur vom Installationsdienst.
   `installed.toml` hält die installierten Pakete. Teile liegen in `.staging/<id>/`; beim Zusammensetzen wird jeder Teil
   gelöscht, sobald er in der Datei ist (kein doppelter Platz); erst nach der Ganzprüfung, `fsync` und `rename` gilt eine
   Datei als da (Marke `.<name>.sha256`). Jeder Abbruch – Strom, Netz, Stick gezogen – setzt dort fort, wo er war.
5. **Ein eigener Dienst `ultar-modeld`** (Benutzer 855, keine Kernrechte, Syscall-Profil `app`) lädt, prüft und
   installiert; nur er schreibt `/data/ultar/models`. Netz nur zum Store-Server über das Portal (dieselbe Adresse wie der
   Store, HTTP `Range`), Firewall-Regel nur für diesen Dienst. Bus-Vertrag `model.*`: `model.packs` (Pakete mit Passung),
   `model.install {id, source}`, `model.pause`, `model.remove {id}`, Thema `model.state` (behalten: Paket, Phase, Bytes,
   Gesamt, Fehler). Installieren und Entfernen bestätigt eine verwaltende Person im Systemdialog (Größe, Lizenz,
   Quelle). Danach `init.restart llm` bzw. `voiced`.
6. **Offline über USB-Stick.** Auf dem Stick liegt `ultar-models/` mit Manifest, `.sig` und Teilen (`ultar-modelpack
   make` + Signatur in der Lieferung). Der Dienst sucht unter `/media/<stick>/ultar-models/`; ein unsigniertes oder
   fremd signiertes Paket wird mit Grund gezeigt, nie installiert. Liegt der Ordner auf dem **Installations-Stick**,
   nimmt die Ersteinrichtung ihn ohne Netz.
7. **Ablauf für die Person.**
   - Installer Schritt 8: „Helfer und lokale KI“ wird angeboten, mit der empfohlenen Stufe; die Wahl geht in
     `/data/ultar/install/selection.toml` (`[models] pack`, `source = net|stick|later`). Im Installer wird nichts geladen.
   - Erste Anmeldung: Karte „Helfer einrichten“ im Helfer-Blatt (auch über Einstellungen › Assistent) – Gerät, Stufen,
     Quelle (Internet / USB-Stick / Später), dann Fortschritt (Laden · Prüfen · Einrichten) mit Rest und Tempo,
     „Pausieren“, „Im Hintergrund weiter“. Der Helfer arbeitet währenddessen mit festen Befehlen.
   - Fertig: „Frag mich etwas“ und „Hey KM ausprobieren“ (nur wenn `whisper` und `espeak-ng` im Abbild sind).
   - Texte, Schlüssel `setup.models.*`, in `ar`/`en`/`de` (Arabisch zuerst, rechts nach links); Entwurf der Tafeln siehe
     „Oberfläche“.

8. **Zurückgestellt – nur als Gedanke für den Fall** (Inhaber 13.12.2026; OFFEN-PLAN Abschnitt D): **Abstimmen auf
   das Gerät nach dem Einrichten** (Gedanke aus der Engine Magnitude). Wird aufgenommen, falls `ultar-infer` am
   Beelink das Ziel von 5.1g nicht erreicht. Nach dem Einrichten misst `ultar-llm bench` einmal das neue Modell auf diesem Gerät. Gemessen wird
   der Rechenkern (`infer` mit Vulkan oder llama.cpp), die Fäden, die Entwurfslänge `k` des MTP und die Blockgröße
   des Prefill, je höchstens etwa eine Minute. Behalten wird die schnellste Einstellung, deren Ausgabe Token für
   Token gleich der greedy-Ausgabe ohne Entwurf bleibt (keine Qualität kosten, Vorgabe vom 05.12.). Das Ergebnis
   liegt je Modell-SHA-256 und Gerät in `/data/ultar/models/llm/.<name>.tune.toml` (vom Dienst geschrieben, kein
   Teil des signierten Pakets). Ein neues Abbild oder ein neuer Treiber löst das Abstimmen beim nächsten Leerlauf
   wieder aus. In der Oberfläche ist das die vierte Phase „Abstimmen“ nach Laden, Prüfen und Einrichten. Der
   Helfer antwortet schon währenddessen, mit den Vorgaben.

## Vergleich mit Magnitude

Magnitude ist eine quelloffene Inferenz-Engine in Rust (Apache-2.0, Magnitude AI, eigene Engine seit 30.09.2026).
Laut Herstellerangaben laufen dort Metal, CUDA, Vulkan 1.3 und CPU. Sie stimmt die Kerne beim ersten Laden auf den
Chip ab und behält nur Einstellungen, die die Ausgabe nicht ändern. Dazu kommen spekulatives Dekodieren (MTP,
DFlash, DSpark), ein quantisierter KV-Speicher und geteilte Präfixe. Selbst gemeldet sind für Qwen3.6 35B-A3B 4-Bit
57 statt 30 Token/s auf einem Mac M4 Pro. Eine unabhängige Nachmessung kam beim Schreiben neuer Texte auf das
0,79-fache von Ollama (Quelle: aiwiki.ai, „Magnitude (inference engine)“, Stand 12.12.2026). Intel-Grafik über
Vulkan ist dort nicht bestätigt.

Entschieden: Weder die Engine noch das Abstimmen kommen jetzt. Beides bleibt als Gedanke für den Fall (Inhaber 13.12.2026), dass `ultar-infer` am Beelink das Ziel von 5.1g nicht erreicht. Gegen die Engine selbst spricht auch dann: Gründe:
- Ultar rechnet mit `ultar-infer` im eigenen Dienst (Benutzer 810, Recht `compute`, verlustfrei geprüft).
- Magnitude bringt einen eigenen Modellkatalog und eigenes Laden mit. Das würde die Signaturkette dieses ADR umgehen.
- Arc/Vulkan ist dort unbelegt.

Für diesen Fall wäre Magnitude die Messlatte neben llama.cpp am Beelink. Liegt sie dort klar vorn, werden ihre
Verfahren (DFlash/DSpark-Entwurf, abgestimmte Kerne) in `ultar-infer` nachgebaut.

## Oberfläche (Entwurf)

Fünf Tafeln im Helfer-Blatt, gleiche Bausteine wie die übrigen Tafeln (`ultar-ui`, Stil „Ultar Klar“):

| Tafel | Inhalt | Knöpfe |
|---|---|---|
| 1 Gerät | „Dein Helfer denkt auf diesem Gerät.“ Speicher, Grafikeinheit, freier Platz | Weiter · Später |
| 2 Stufe | Liste der Stufen mit Größe, Fähigkeiten, Passung (`setup.models.fit.best/fits/memory/graphics/space`), ★ empfohlen; Schalter „Sprachsteuerung ‚Hey KM‘“, „Sehen (Zusatz)“ | Weiter · Zurück |
| 3 Quelle | Internet (Ultar-Server) · USB-Stick (gefundene Pakete mit „signiert von KM Code Craft“) · Später | Laden · Zurück |
| 4 Fortschritt | Phase (Laden · Prüfen · Einrichten), „7,4 von 22,6 GB · 38 MB/s · noch 7 Min.“, je Datei ein Haken nach der Prüfung | Pausieren · Im Hintergrund |
| 5 Fertig / Fehler | Fertig: Beispiele zum Ausprobieren. Fehler: nicht vertrauenswürdig (nichts installiert), Platz fehlt (was frei werden muss), Netz weg (geht von allein weiter) | Ausprobieren · Erneut · Anderer Weg |

Ein klickbarer Entwurf in allen drei Sprachen liegt beim Inhaber (Projektablage, Link im Thread vom 13.12.2026).

## Sicherheit

- Vertrauen nur über die Signatur des Manifests mit einem Schlüssel aus `/etc/ultar/trusted-keys`; ein Katalog- oder
  Paket-Signatur gilt dafür nicht (eigener Bereich, Test `foreign_or_changed_manifests_are_refused`).
- Jeder Teil wird vor dem Zusammensetzen, jede Datei vor dem `rename` geprüft; ein falscher Teil wird gelöscht.
- Namen sind schlichte Dateinamen je Rolle, kein Pfad, kein `..`; ein Paket kann keinen ausführbaren Code bringen.
- Der Dienst hat keine Kernrechte und nur das Netz zum Store-Server; die Modell-Dienste lesen nur.
- Modelle laufen weiter in `ultar-llm` (eigener Benutzer 810, Recht `compute`) – ein bösartiges Gewicht kann den Text
  des Modells verderben, nicht das System; die Werkzeuge des Helfers bleiben hinter seinen Bestätigungen.

## Verworfen

- **Direkt von Hugging Face/Ollama laden** (heutiger Weg der alten Oberfläche): keine Signatur, fremder Server sieht jedes
  Gerät. Hugging Face wird nur beim Packen in der CI benutzt (Prüfsumme festgehalten).
- **Modelle im Systemabbild:** 22 GB in jedem Update und auf jedem Handy; die Stufe hängt vom Gerät ab.
- **Store-App lädt und installiert:** die Ersteinrichtung braucht den Weg vor jeder App; Modelldateien sind keine Apps des
  Starters. Das Muster der Store-Komponenten (Fortsetzen, Prüfsumme, Systemdialog) ist übernommen.
- **Eine Datei je Modell ohne Teile:** passt nicht in Release-Anhänge (2 GiB) und ein Fehler nach 20 GB hieße alles neu.

## Schritte

| # | Schritt | Stand |
|---|---|---|
| 1 | Baustein `system/core/ultar-modelpack`: Manifest, Signatur, Passung, Ablage mit Fortsetzen, Stick-Suche, Werkzeug `make/sign/verify/find/install` | **gebaut**, Linux (13.12.: 6 Einheiten- und 5 Ablauftests) |
| 2 | Pfade: `ultar-llm` sucht `/data/ultar/models/llm`, `voiced.toml` nimmt `/data/ultar/models/voice` | **gebaut** (13.12.) |
| 3 | Dienst `ultar-modeld` mit Bus-Vertrag `model.*`, Netzquelle mit `Range`, Systemdialog, Firewall-Regel, Benutzer 859 | **gebaut** (Dienst 15.12., Netzquelle 24.12.); ausgeliefert ohne Netz, bis das Portal `models` liefert – 5.14a |
| 4 | Tafeln im Helfer-Blatt und in Einstellungen › Assistent, Texte `setup.models.*` ar/en/de, Handbuch-Abschnitt | offen – 5.14b |
| 5 | Installer: `Component::Assistant` anbieten, Stufe in `selection.toml`, Stick-Ordner des Installations-Sticks | offen – 5.14c |
| 6 | Lieferung: Pakete in GitHub Actions packen (Hugging Face → Teile, Lizenzprüfung), mit Store-Schlüssel signieren, Teile als Release-Anhänge, Portal-Durchreiche | **Werkzeug und Workflow gebaut** (24.12., Probe mit Ersatzservern); offen: Quellen für `klein`/`standard` festlegen, erster Lauf, Portal – 5.14d |
| 7 | „Hey KM“ fertig: `whisper-server` und `espeak-ng` ins Abbild, `voice.set_locked`/`owner_confirmed` anschließen | offen – 5.6 |

## Prüfung

`cargo test -p ultar-modelpack` (13.12.2026: 6 + 5 grün): Manifest-Regeln (Format, Namen je Rolle, Teile decken die
Datei, Lizenz, Stufen), Passung (Beelink → `gross`; ohne Grafik oder Platz → `standard`; 4 GB → `klein`; 2 GB → keine),
Stick finden und installieren (Inhalt gleich, Modus 0644), Fortsetzen eines halben Teils, Fortsetzen eines halb
zusammengesetzten Files ohne neues Laden, beschädigter Teil wird abgewiesen und gelöscht, geänderter Inhalt / Katalog-
Signatur / fremder Schlüssel werden abgewiesen. Nicht gelaufen: Dienst, Netz, Oberfläche, echtes Paket, Gerät.
