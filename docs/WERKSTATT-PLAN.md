# Werkstatt: Der Helfer baut Apps, Abläufe und Treiber auf Ultar – Plan

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Art: Plan · Gilt: teilweise – der Plan gilt; die Abschnitte 2, 7, 10 und 11 sind Messungen und Befunde vom 03.12.2026 (Verlauf), der geltende Stand steht in `docs/STAND.md`

KM Code Craft · Ultar OS v2 · Plan vom 03.12.2026 · Auftrag des Inhabers vom 03.12.
Baut auf `ultar-agentd`, `ultar-llm`/`ultar-llm-bus`/`ultar-llm-cloud`, `ultar-zellen`, `tools/ultar-paketbau`,
`docs/HELFER-AYO-PLAN.md` und `docs/TREIBER-STAND.md` auf. Vorbilder gelesen: `km-code-craft-coder` (Context
Bridge, Orchestrator, Rollen, Richter, Skills), `km-code-craft-ai` (Werkzeuge in der Sandbox, Erinnerung),
`hermes-agent` (selbst angelegte Skills, Suche über Sitzungen, Zeitplan, Unteragenten; nur die Startseite gelesen).

## 1. Ziel

Der Kunde beschreibt in seiner Sprache, was er will („jeden Morgen die Rechnungen aus dem Ordner in eine Tabelle“,
„eine App für meine Kundentermine“). Er bekommt eine **fertige App oder einen fertigen Ablauf** – keinen Code.
Dieselbe Werkstatt dient uns: neue Ultar-Apps und Treiber entstehen **auf Ultar**, aus unserer Erfahrung.
Gerechnet wird zuerst lokal (Grafikeinheit, NPU); schwere Schritte gehen – nur mit gekauftem Schlüssel – an ein
größeres Modell.

## 2. Was heute da ist und was fehlt (gemessen, nicht geschätzt)

| Bereich | Stand 03.12. | Fehlt für die Werkstatt |
|---|---|---|
| Grafikeinheit | 35B-Modell direkt auf dem Beelink: 92 / 204 Tok/s Einlesen, 17,3 Tok/s Erzeugen (Paket `llama`) | Linux-Produkt erreicht 22–25 Tok/s mit spekulativem Decoding (MTP) – bei uns nicht eingeschaltet; Einlesen 20 % unter VFIO (Ursache offen); `ultar-llm` mit Vulkan hängt am 35B-Modell (Abschnitt 7) |
| NPU | **Firmware startet und rechnet einen Auftrag am Gerät** (03.12., `NPUTEST: ALLES OK` über VFIO), **keine Inferenz** | N3 `/dev/accel/accel0`, N4 Intels Laufzeit und OpenVINO, Start direkt auf dem Gerät |
| Lesen/Schreiben | NVMe-Schreiben belegt; LVM/ext4 lesend | Datei im Schreiben liegt ganz im Speicher (Grenze 256 MiB); kein Seiten-Cache-Vorauslesen (35B-Modell laden: Minuten); Abfragen statt Unterbrechungen |
| Prozesse | Threads **eines** Programms laufen nie auf mehreren Kernen zugleich (OFFEN-PLAN 3.8) | Voraussetzung für Compiler, Modell auf dem Prozessor, jeden Bau |
| Pakete | `grafik-laufzeit`, `llama` gebaut; liegen auf der Ubuntu-Platte | `/pkg` im System bereitstellen (kein Bind im ersten Namensraum, keine Verweise im RAM-Wurzelbaum), Auslieferung als `.uap` |
| Helfer | `ultar-agentd` mit 35B: 9/9 Anfragen durch das Modell, 1,4–5,2 s | Gedächtnis (P3), lange Aufgaben, Werkzeuge zum Bauen |
| Zellen | `ultar-zellen`, Namensräume im Kern | Profil für Bau-Zellen; Rechenaufgaben in einer Zelle (OFFEN-PLAN 6.5) |

## 3. Grundsatz: vier Stufen, jede für sich nutzbar

Ein lokales 35B-Modell mit 17–25 Tok/s schreibt keine große Rust-App in Minuten. Darum beginnt die Werkstatt
dort, wo **kein Compiler** nötig ist, und wächst nach oben. Jede Stufe liefert dem Kunden etwas Fertiges.

| Stufe | Was der Helfer liefert | Technik | Rechnet |
|---|---|---|---|
| **W1 Abläufe** | „Wenn … dann …“: Auslöser (Zeit, Datei, Nachricht, Gerät) + Schritte aus den Werkzeugen am Bus | Beschreibung als Datei (`.uflow`), ausgeführt von `ultar-werkstattd`; nichts wird übersetzt | lokal |
| **W2 Baukasten-Apps** | App aus Formularen, Listen, Tabellen, Diagrammen, eigenem Datenbestand | Beschreibung (`.uapp-plan`), die eine feste Laufzeit (`ultar-appkit`, ein signiertes Programm von uns) darstellt; Bedienbaum, RTL, Rechte kommen von der Laufzeit | lokal |
| **W3 Programmierte Apps** | App mit eigener Logik in Rust | Rust-Werkzeugkette als Paket (`/pkg/rust`, Quellen der Crates mitgeliefert, Bau ohne Netz) in einer Bau-Zelle | lokal + Schlüssel |
| **W4 Treiber** | Treiber für ein neues Gerät | Logik-Crate ohne `unsafe` + Host-Tests + Wiedergabe von Mitschnitten, dann Gerät unter Startwache | Schlüssel + wir |

W1 und W2 decken die meisten Kundenwünsche („automatisieren“, „eine App für …“) ab und sind sicher, weil nur
geprüfte Bausteine laufen. W3/W4 brauchen die Vorarbeiten aus Abschnitt 6.

## 4. Aufbau

```
Wunsch ─► ultar-agentd ─► ultar-werkstattd (neu)
                              │  Auftrag = Aufgabengraph in Dateien (übersteht Neustart, Schlaf, Stromausfall)
                              ├─ Planer ─ Bauer ─ Prüfer ─ Gutachter          (Rollen, je eigener Vorgabe)
                              ├─ Wissen:  Graph + Volltext über Quellen, Doku, Lehren (Context Bridge in Rust)
                              ├─ Können:  Anleitungen („so baut man einen USB-Klassentreiber“), wachsen mit
                              ├─ Richter: ultar-check · Bau · Tests · Oberflächenprüfung über den Bedienbaum
                              ├─ Zelle:   Profil werkstatt.bau – kein Netz, keine Geräte, nur der Auftragsordner
                              └─ Zähler:  Token lokal/Schlüssel je Auftrag, Obergrenze, Protokoll
Ergebnis ─► Vorschau ─► „Übernehmen“ ─► .uflow / .uap, vom Gerät signiert („selbst erstellt“), Profil app.standard
```

- **Rollen und Staffel** wie im Coder: Planer zerlegt, Bauer schreibt, Prüfer lässt den Richter laufen, Gutachter
  liest gegen den Wunsch. Rückfragen gehen zuerst an eine andere Rolle; an den Kunden nur, was nur er wissen kann
  (höchstens drei Fragen vor dem Bau, in seiner Sprache, ohne Fachwörter).
- **Richter ist ein Programm, kein Modell:** Eine Änderung bleibt nur, wenn der Prüfbefehl besteht, sonst wird sie
  zurückgenommen. Für W1/W2 prüft er die Beschreibung gegen das Schema und spielt sie in der Zelle mit
  Beispieldaten durch.
- **Gedächtnis in drei Schichten:** (a) Person – was der Kunde will und mag (`ultar-memoryd`, P3); (b) Auftrag –
  Stand, Entscheidungen, Annahmen, je Auftrag eine Datei, damit nach einem Abbruch genau dort weitergemacht wird;
  (c) Können – Anleitungen und Lehren. Unsere Lehren aus `docs/TREIBER-STAND.md`, „Am Gerät gelernt“ und den
  Integrationsdokumenten werden als erste Anleitungen übernommen (z. B. „Interrupt-Transfer: genau ein Paket
  anfordern“, „GGTT-Attribut Gerätespeicher nie für RAM-Seiten“). Neue Anleitungen legt der Helfer selbst an;
  sie sind Text, einsehbar und löschbar. Kundendaten gehen nie in das Können.
- **Kontext sparen:** Graph der Symbole + Volltextsuche, Zoom-Stufen mit Token-Budget, „nicht gefunden“ als
  klare Aussage – das Verfahren der Context Bridge, neu in Rust (keine Python-Laufzeit im System).
- **Wach bleiben, bis es fertig ist:** Der Auftrag hält bei `ultar-powerd` eine benannte Sperre („Helfer baut:
  Termin-App“), sichtbar in der Leiste und abbrechbar. Der Bildschirm darf ausgehen, das Gerät schläft nicht.
  Bei Akku unter 15 %, Hitze oder Deckel zu ohne Netzteil hält der Auftrag an einem Sicherungspunkt an und läuft
  beim nächsten Wachsein selbst weiter. Fortschritt als Karte: Arbeitet / Braucht dich / Fertig.
- **Schlüssel und Token:** Reihenfolge bleibt lokal → Verbund → Cloud. Der gekaufte Schlüssel liegt versiegelt
  bei `ultar-llm-cloud`; je Auftrag ein Kostenrahmen, den der Kunde vorher sieht und bestätigt. Ohne Schlüssel
  bietet die Werkstatt W1/W2 an und sagt bei W3 ehrlich, wie lange es lokal dauert. An die Cloud geht nur Text
  des Auftrags, Pfade als Pseudonyme (Datenschutz-Modus der Bridge).

## 5. Sicherheit (feste Grenzen statt Rückfragen)

- Gebaut und geprobt wird nur in der Zelle; die fertige App läuft im Profil `app.standard` und fragt Rechte wie
  jede fremde App. Die Werkstatt kann einer App keine Rechte geben, die der Kunde nicht bestätigt hat.
- Abläufe dürfen nur Werkzeuge nutzen, die am Bus freigegeben sind; Senden, Bezahlen, Löschen bleiben mit
  Bestätigung je Ausführung oder mit einer vom Kunden erteilten Dauererlaubnis je Ablauf.
- **Treiber (W4):** Ein vom Helfer geschriebener Kern-Treiber wird nie von selbst geladen. Er läuft erst in der
  Simulation und gegen Mitschnitte, dann am Gerät nur mit Startwache (Wort `trying`/`failed`) und nur nach
  ausdrücklicher Freigabe. Auslieferung an andere Geräte nur von uns signiert (`.utr`).
- Fremder Quelltext wird nicht kopiert (Lizenzen); Firmware der Hersteller wird nur geladen.

## 6. Leistung: was zuerst gebaut werden muss

| # | Arbeit | Wirkung | Abnahme |
|---|---|---|---|
| L1 | Threads eines Programms auf mehreren Kernen (ein Adressraum, mehrere Kerne; TLB-Abgleich) | Compiler, Modell auf dem Prozessor, Einlesen – alles Mehrkern | `ultar-llm bench` skaliert mit Threads; Bau von `ultar-check` auf dem Gerät nutzt alle Kerne |
| L2 | Schreiben durchreichen (Datei wächst auf der Platte, nicht im Speicher), Seiten-Cache mit Vorauslesen, `mmap` großer Dateien | Bauen auf dem Gerät, Modelle > 256 MiB ablegen, 35B-Modell in Sekunden statt Minuten laden | 4-GiB-Datei schreiben/lesen mit Prüfsumme; Ladezeit 35B gemessen vorher/nachher |
| L3 | Unterbrechungen für NVMe/xHCI (OFFEN-PLAN 4.7) | weniger Leerlauf-Last, mehr Durchsatz | Durchsatz NVMe vorher/nachher |
| L4 | Grafikeinheit: spekulatives Decoding (MTP), Prozessor-Teile mit AVX2 bauen (Kern sichert AVX inzwischen), Leistungsgrenze direkt am Gerät klären | Erzeugen Richtung 22–25 Tok/s wie unter Linux | `llama-bench` und Helfer-Messung |
| L5 | `ultar-llm` mit Vulkan fehlerfrei am 35B-Modell (Abschnitt 7), Dienst im Abbild, `/pkg` bereitstellen | Helfer findet das Modell ohne Handgriffe | frischer Start: `agent.ask` beantwortet vom 35B-Modell |
| L6 | NPU N1–N4; darauf die **kleinen** Modelle: Einbettungen (Gedächtnis, Suche), Weckwort, Spracherkennung, Texterkennung | Grafikeinheit bleibt frei für das große Modell; Dauerlast bei wenigen Watt | Einbettungen/s auf NPU gegen Prozessor |
| L7 | Rust-Werkzeugkette, `git`, Crate-Quellen als Paket; Bau-Zelle | W3/W4 und unsere eigene Entwicklung auf Ultar | „hello“-App wird auf dem Gerät gebaut, geprüft, installiert |

Einordnung NPU (Einschätzung, noch nicht gemessen): Für das 35B-Sprachmodell taugt sie nicht (Speicher, Operatoren);
ihr Gewinn liegt bei kleinen Dauerläufern. Das Maximum des Geräts ist also: großes Modell ganz auf der
Grafikeinheit, kleine Modelle auf der NPU, Prozessor frei für Bau und Oberfläche.

## 7. Stand vom 03.12. abends: `ultar-llm` mit Vulkan, Pakete, Recht, Abläufe

**Gelöst – der Hänger am 35B-Modell kam vom Shader-Übersetzer.** Mit `glslc` 2023.8 gebaut blieb in vier von
vier Läufen derselbe Rechenauftrag stehen (`ErrorDeviceLost`); mit `glslc` 2026.4 (Quellen und Prüfsummen aus dem
Rezept `llama`, gebaut auf .8) läuft dasselbe Programm fehlerfrei. Gemessen auf server3, Qwen3.6-35B-A3B Q4_K_XL
ganz auf der Grafikeinheit:

| | Einlesen | Erzeugen |
|---|---|---|
| `ultar-llm bench` (Vulkan, 64 Token) | 64–72 Tok/s | 16,5–16,9 Tok/s |
| `llama-bench` aus dem Paket (zum Vergleich) | 92 (64 Token) / 204 (512 Token) | 17,3 Tok/s |

Der Helfer mit diesem Dienst (`assistant.model = large`): 6 von 6 gesehenen Anfragen richtig beantwortet, in drei
Sprachen, 3,4–15 s je Anfrage (über `llama-server`: 1,4–5,2 s – das langsamere Einlesen ist nicht untersucht).
Die erste Anfrage dauert rund 60 s (Modell laden).

**Zwei Lehren aus dem Gerätetest:**
- `ultar-llm-bus` fragte mit der Vorgabe-Temperatur 0,7: dieselbe Frage gab verschiedene Schritte. Für die feste
  Antwortform wird jetzt Temperatur 0 mitgeschickt.
- Liegt ein kleines Modell neben dem großen, nimmt der Helfer das **kleine**, solange `assistant.model` auf
  `small` steht (Vorgabe). Mit dem 0,5B-Modell waren die Antworten schnell und unbrauchbar. Das ist die
  Einstellung der Person, kein Fehler – für ein Gerät mit 35B-Modell muss sie auf `large` stehen.

**Am Gerät geprüft (server3, Kern von `main`, 03.12. 09:15–09:24 UTC):**
- **Pakete im System:** Der Kern zeigt unter `/pkg` den Ordner `pkg` der Datenpartition (`/data/pkg`); mit
  Entwicklerzugang auch `pkg` einer anderen eingehängten Platte (`fs::packages`, `isolation/mount.rs`).
  Protokoll: `[fs] packages: /pkg shows /media/ubuntu-vg-ubuntu-lv/pkg`; `ultar-llm` (Vulkan) startet ohne
  eigenen Namensraum und rechnet das 35B-Modell.
- **Recht `compute`** (Bit 15, 16. Kernrecht): öffnet nur `/dev/dri/renderD128`. `DRITEST: ALLES OK`, darunter
  „ohne beide Rechte: EACCES“, „nur mit COMPUTE: öffnet“, „nur mit RAW_DEVICE: öffnet“. Der erste Versuch
  scheiterte an einem zweiten Zugangstest beim Öffnen (`svcdev::opens` behebt es).
- **Abläufe (W1)** mit dem 35B-Modell und erlaubtem Handeln: festgehalten (`flow_save`), aufgelistet,
  ausgeführt – der Lauf endete ehrlich am ersten Schritt, weil server3 keine Tonausgabe hat –, Löschen wartet
  auf die Bestätigung im Systemdialog. Das Modell gab die Schritte als JSON-Liste; die wird jetzt gelesen.
  Während das Modell lädt (erste Anfrage, über 100 s), fällt die Anfrage auf die festen Befehle zurück und
  griff dabei einmal nach „Ton aus“ – **offen**: beim Laden warten statt zurückfallen.
- **Baukasten:** `appkit_make` lief auf Ultar: Lagerliste (CSV) → Plan, Daten, zwei PDF, Tabelle
  (`APPKIT: ALLES OK`).

**Gebaut, am Gerät nicht prüfbar ohne neues Abbild:** der Dienst `llm` mit `compute` unter `ultar-init`
(das laufende System hat noch den alten `ultar-init` und die alte Dienstdatei), Modellort unter `/media`.

## 8. Reihenfolge

1. **Jetzt:** L5 abschließen, L1 und L2 (ohne sie baut nichts auf dem Gerät), parallel W1 (Abläufe) – braucht
   nur den Helfer von heute.
2. Gedächtnis (P3) + `ultar-werkstattd` mit Auftragsgraph, Wachsperre, Zähler; W2 mit `ultar-appkit`.
3. L4, L6 (Leistung), L7 (Werkzeugkette) → W3.
4. W4 mit unseren Anleitungen; erstes Ziel ein USB-Klassengerät (ungefährlich, gut prüfbar).

**Stand je Stufe (05.12.2026, am Code nachgesehen):** W1 teilweise – Abläufe im Helfer
(`system/services/ultar-agentd/src/flows.rs`); einen Dienst `ultar-werkstattd` gibt es nicht · W2 teilweise –
`apps/ultar-appkit` und `apps/ultar-appbuilder` sind im Baum (Abschnitt 10) · W3 offen – hängt an Fäden auf mehreren
Kernen (`docs/OFFEN-PLAN.md` 3.8) und an `/pkg` (5.1f) · W4 offen. Die Werkstatt hat in `OFFEN-PLAN.md` keinen eigenen
Abschnitt; berührt sind 3.8, 5.1, 5.3a und 6.5. NPU: Intels Level-Zero-Laufzeit läuft inzwischen (ZETEST, OFFEN-PLAN 4.5c).

## 9. Entscheidungen des Inhabers (03.12.2026)

1. **Bausteine statt Neubau:** Der Helfer baut nichts von null. Er setzt fertige Teile zusammen – Tabellen,
   Felder, Knöpfe, Menüs, Listen, kleine Funktionen, Standard-Dokumente –, wie sie `universal-pos-erp` als
   Anwendung zeigt (Lager, Belege, Berichte). Umsetzung: `apps/ultar-appkit` (Abschnitt 10).
2. **Recht `compute` ist intern:** Kein Benutzer und keine App bekommt es. Wer es halten darf, steht fest im
   Werk: `ultar-init` lässt es nur dem Dienst `llm` (`COMPUTE_SERVICES`), der Starter lehnt jedes Paket ab, das
   es nennt (`INTERNAL_RIGHTS`).
3. **Schlüssel:** Pauschale je Zeitraum (kein Token-Guthaben). Der Zähler zeigt deshalb Laufzeit und Gültigkeit,
   keine Kosten je Auftrag.
4. **Store:** Vom Kunden erstellte Apps kommen vorerst nicht in den Store; sie bleiben auf seinem Gerät.

## 10. Baukasten `ultar-appkit` – Stand 03.12.

| Teil | Stand |
|---|---|
| Katalog | 28 Bausteine: 13 Ansichten (Tabelle, Liste, Formular, Suche, Filter, Kacheln, Diagramm, Kalender, Reiter, Menü, Scannen …), 11 Funktionen (Anzahl, Summe, Durchschnitt, Mindestbestand, Zugang, Abgang, Lagerwert, laufende Nummer, Import, Export, Löschen), 4 Dokumente (PDF-Liste, PDF-Lagerübersicht, PDF-Einzelblatt, Tabelle) |
| Plan | `app.uapp` (JSON): Tabellen mit Feldarten, Bildschirme mit Bausteinen, Dokumente. Die Prüfung lehnt unbekannte Bausteine, fehlende Felder und unpassende Feldarten mit dem Grund in Worten ab – das ist die Rückmeldung an das Modell |
| Aus Excel | `.xlsx`/`.csv` → Feldarten aus Namen und Werten (Text, Zahl, Geld, Datum, Ja/Nein, Auswahl, Kennung), Lager-Felder (Bestand, Mindestbestand) in Deutsch, Englisch, Arabisch, dazu die üblichen Bildschirme und Dokumente |
| Dokumente | PDF über den Export der Textverarbeitung (geformter Text, Arabisch geprüft) und `.xlsx` |
| Geprüft | 6 Tests; `appkit_make` macht aus einer Lagerliste Plan, Daten, zwei PDF und eine Tabelle |
| **Fehlt** | das Fenster, das die Bildschirme zeigt (Laufzeit mit `ultar-ui`), Werkzeuge des Helfers (`app_plan`, `app_from_sheet`), Installation als App im Profil `app.standard`, Spaltenbreiten der PDF-Tabelle nach Inhalt, Excel-Datumszahlen, Bausteine aus `universal-pos-erp` über Lager hinaus (Belege, Kasse, Termine) |

## 11. Kern-Vorarbeiten L1 und L2 – Befund am Quelltext und Entwurf (03.12., noch nicht gebaut)

**L1 Threads eines Programms auf mehreren Kernen.** Heute wählt der Planer (`proc.rs`, `run_one`) keinen Faden,
dessen Gruppe oder Adressraum schon auf einem anderen Kern läuft. Grund laut Quelltext: Die Seitentabellen eines
Adressraums ändert immer nur ein Kern (keine Sperre je Tabelle, kein TLB-Abgleich). Der Zustand der Gruppe
(Dateien, Signale, `brk`) liegt dagegen schon unter der Sperre `PROCS`, und einen TLB-Abgleich zwischen Kernen
gibt es inzwischen (`apic::flush_tlb_others`, `ask_tlb_flush`).

Entwurf in kleinen Schritten, jeder für sich prüfbar:
1. **Parallel nur im Benutzermodus.** Fäden einer Gruppe dürfen gleichzeitig laufen, solange sie Programmcode
   rechnen. Wer in den Kern eintritt (Systemaufruf, Seitenfehler, Signalzustellung), nimmt zuerst die
   **Kernmarke des Adressraums**; sie hält genau die heutige Zusage „ein Kern ändert den Adressraum“. Abgegeben
   wird sie beim Rücksprung und wenn der Faden wartet. Das genügt für das, was fehlt: Modell auf dem Prozessor,
   Compiler, Einlesen – sie rechnen fast nur im Benutzermodus.
2. **TLB-Abgleich** bei jedem Entfernen oder Einschränken einer Abbildung (`munmap`, `mprotect`, Kopie beim
   Schreiben), bevor die Seite frei wird; die Aufrufe dafür gibt es.
3. **Ende und `execve`:** Geschwister-Fäden auf anderen Kernen erst anhalten (IPI, warten), dann den Adressraum
   freigeben.
4. Danach erst feinere Sperren (Lesen ohne Marke), wenn Messungen es verlangen.

Abnahme: `ultar-llm bench` skaliert mit Threads; ein Prüfprogramm mit 8 Fäden, die gemeinsam `mmap`/`munmap`,
Seitenfehler und `futex` treiben, läuft in der CI (QEMU, 8 Kerne) 1000 Runden ohne Abweichung.

**L2 Dateien.** Befund: Der Kern hält eine offene Datei **ganz im Speicher** – beim Schreiben bis zum Schließen
(`store_file`), beim Lesen als ein Block (`read_all`). Daher die Grenze von 256 MiB für neue Dateien und die
Minuten zum Laden des 21-GB-Modells. Das ist kein Schalter, sondern ein Umbau der Dateischicht:
1. Lesen seitenweise aus ext4 (Seiten-Cache je Datei, Vorauslesen), `mmap` auf diesen Cache statt auf eine Kopie.
2. Schreiben blockweise in ext4 (Zuweisen von Blöcken beim Schreiben, `fsync`), der Cache nimmt nur geänderte
   Seiten auf.
3. Rückschreiben bei Speicherdruck.

Abnahme: 4-GiB-Datei schreiben und lesen mit Prüfsumme; Ladezeit des 35B-Modells vorher/nachher.

Beides sind Arbeiten von Tagen mit je mehreren CI-Runden (70 min je Runde), kein Teil dieses Laufs.
