# Werkstatt: Der Helfer baut Apps, Abläufe und Treiber auf Ultar – Plan

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa642f5 (Abschnitt 8 „Stand je Stufe“, W3 und 12.9: Code-Werkstatt, Zweig `claude/project-thread-3zg0mr` auf `main` 2c01804; Abschnitt 10: Apps aus Vorlagen, Zweig `claude/project-thread-m4gcsn`; übrige Abschnitte gegen 4eee87dd) · Art: Plan · Gilt: teilweise – der Plan gilt; Abschnitt 12 (W5 App-Nachbau) ist Plan vom 05.12.2026, gebaut ist seit 13.12. nur der statische Teil (12.9); die Abschnitte 2, 7, 10 und 11 sind Messungen und Befunde vom 03.12.2026 (Verlauf), der geltende Stand steht in `docs/STAND.md`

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

## 3. Grundsatz: Stufen, jede für sich nutzbar

Ein lokales 35B-Modell mit 17–25 Tok/s schreibt keine große Rust-App in Minuten. Darum beginnt die Werkstatt
dort, wo **kein Compiler** nötig ist, und wächst nach oben. Jede Stufe liefert dem Kunden etwas Fertiges.

| Stufe | Was der Helfer liefert | Technik | Rechnet |
|---|---|---|---|
| **W1 Abläufe** | „Wenn … dann …“: Auslöser (Zeit, Datei, Nachricht, Gerät) + Schritte aus den Werkzeugen am Bus | Beschreibung als Datei (`.uflow`), ausgeführt von `ultar-werkstattd`; nichts wird übersetzt | lokal |
| **W2 Baukasten-Apps** | App aus Formularen, Listen, Tabellen, Diagrammen, eigenem Datenbestand | Beschreibung (`.uapp-plan`), die eine feste Laufzeit (`ultar-appkit`, ein signiertes Programm von uns) darstellt; Bedienbaum, RTL, Rechte kommen von der Laufzeit | lokal |
| **W3 Programmierte Apps** | App mit eigener Logik in Rust | Rust-Werkzeugkette im Paket der Code-Werkstatt (`/app/rust`, Quellen der Crates mitgeliefert, Bau ohne Netz; `integration/ultar-codewerk.md`), später in einer eigenen Bau-Zelle | lokal + Schlüssel |
| **W4 Treiber** | Treiber für ein neues Gerät | Logik-Crate ohne `unsafe` + Host-Tests + Wiedergabe von Mitschnitten, dann Gerät unter Startwache | Schlüssel + wir |
| **W5 App-Nachbau** | Verhaltensbeschreibung, Bauplan und Nachbau einer vorhandenen Windows-App | Original (Wine) und Nachbau nebeneinander in zwei Zellen, Vergleich nach jedem Schritt (Abschnitt 12) | lokal + Server + Schlüssel |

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
- **Schlüssel und Token:** Reihenfolge bleibt lokal → Verbund → Cloud. Der gekaufte Schlüssel (Funktion `helper`)
  bleibt auf dem Ultar-Server; `ultar-llm-cloud` bekommt nur kurzlebige Tickets (seit 10.12.2026,
  `docs/PORTAL-KONTO.md` Abschnitt „Helfer-Schlüssel“). Ob er läuft, liest die Werkstatt aus `llmcloud.state`
  (`helper_until`); der eigene Schlüssel der Person liegt weiter versiegelt bei `ultar-llm-cloud`. Je Auftrag ein Kostenrahmen, den der Kunde vorher sieht und bestätigt. Ohne Schlüssel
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
`apps/ultar-appkit` und `apps/ultar-appbuilder` sind im Baum (Abschnitt 10); seit 12.12.2026 baut der Helfer Apps
nach Wunsch aus Vorlagen und erweitert sie in geprüften Schritten (Linux; am Gerät offen: `OFFEN-PLAN.md` 11.13) · W3 teilweise – seit 13.12.2026 die
Code-Werkstatt (`apps/ultar-codewerk`, `integration/ultar-codewerk.md`): Rust-Projekt, Richter, Tests und Bau offline
mit der Werkzeugkette im Paket (Linux); am Ultar-Kern und Gerät offen (`OFFEN-PLAN.md` 11.21, 3.8) · W4 offen · W5
teilweise – der statische Teil (12.9, Linux 13.12.); Beobachten, Spiegel und Dauerlauf offen (Abschnitt 12; `OFFEN-PLAN.md`
Abschnitt C, Fragen B25–B27). Die Werkstatt hat in `OFFEN-PLAN.md` keinen eigenen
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
| Vorlagen (12.12.) | `templates.rs`: Lager (`stock`), Termine mit Kunden (`appointments`), Aufgaben (`tasks`), Rechnungen (`invoices`), Kontakte (`contacts`) – jede ein geprüfter Plan; Tabellen, Felder und Auswahlen heißen nach dem Katalog `appkit.tpl.*` in der Sprache der Person und sind danach Daten des Plans |
| Erweitern (12.12.) | `change.rs`: Schritte als JSON (`add_field`, `remove_field`, `set_choices`, `add_table`, `add_screen`, `add_part`, `remove_part`, `remove_screen`, `add_document`, `set_stock`, `rename`; höchstens 24). Sie wirken auf eine Kopie; nur wenn der ganze Plan danach stimmt, bleibt sie – sonst kommt der Grund in Worten zurück. Neue Bildschirme erscheinen in Menüs und Reitern. Ein Baustein, den der Katalog nicht hat, wird abgelehnt („kann kein Baustein“) – neue Logik ist W3 |
| Laufzeit (12.12.) | `run.rs` (rein, testbar) und `window.rs` (`ultar-ui`, Feature `gui`), Programm `ultar-appkit-run`: Menü/Reiter, Tabelle, Liste, Formular (Text, Ja/Nein-Schalter, Auswahl), Einzelansicht, Suche, Filter, Kacheln, Diagramm (Balken), Kalender (Monat, Einträge je Tag), Code eintippen statt Scannen, Zugang/Abgang, Löschen erst beim zweiten Druck, laufende Nummer, Dokumente und `.xlsx` in `Dokumente/<App>`. Zeilen je Tabelle in `rows-<tabelle>.json` im Datenbereich der App; Startzeilen aus dem Paket |
| App-Builder (12.12.) | `kit.rs`: legt `Dokumente/Apps/<name>` an (Id `local.<name>`, Laufzeit aus dem eigenen Paket kopiert, Plan, Startzeilen), schreibt das Manifest selbst (eigener Datenbereich; Dokumente nur, wenn der Plan schreibt; kein Netz, kein Bus, kein Hintergrund), hält den Plan vor jeder Änderung als `app.uapp.prev` (Zurücknehmen) und zählt die Version hoch; Bus-Methoden `app_templates`, `app_start`, `app_change`, `app_show`; im Helfer die Werkzeuge gleichen Namens (`integration/ultar-agentd.md`) |
| **Fehlt** | Lauf am Gerät (11.13); Einlesen einer Tabelle in die laufende App und Scannen mit der Kamera; Spaltenbreiten der PDF-Tabelle nach Inhalt, Excel-Datumszahlen, Bausteine aus `universal-pos-erp` über Lager hinaus (Kasse, Belege mit Positionen) |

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

## 12. W5 App-Nachbau: der Helfer studiert eine Windows-App und baut sie nach (Plan vom 05.12.2026; statischer Teil gebaut 13.12.2026, 12.9)

Auftrag des Inhabers vom 05.12.2026: Der Helfer lässt das Original und seinen Nachbau nebeneinander laufen, studiert
das Original samt Dateien und gleicht den Nachbau an – selbständig, bis er fertig ist, auch über Tage.
Baut auf `docs/FREMD-APPS.md` (Profil `app.foreign`, Wine, `ultar-wayland`), den Abschnitten 4–6 dieses Plans und der
Arbeitsweise der Treiber („beobachten – verstehen – selbst bauen“, Wiedergabe von Mitschnitten) auf.

### 12.1 Ergebnis in drei Schritten, jeder für sich nutzbar

1. **Verhaltensbeschreibung:** Bildschirme, Abläufe, Datenmodell, Dateiformate, Registry, Netzprotokoll, Regeln –
   jede Aussage mit Beleg (Lauf und Zeile des Mitschnitts).
2. **Bauplan:** Module, Datenmodell, Bildschirme als `ultar-appkit`-Plan (W2), wo das reicht, sonst Rust (W3); Testfälle.
3. **Nachbau:** gebaut und gegen das laufende Original verglichen, bis die Abnahme (12.4) erfüllt ist.

### 12.2 Grundsatz: an den Grenzen beobachten, nicht jede Instruktion lesen

Jede Maschineninstruktion zu verfolgen ergibt Milliarden Ereignisse je Sekunde; das liest kein Modell. Beobachtet
wird dort, wo die App durch Code von Ultar muss; in den Binärcode wird nur gezielt gesehen, um eine Abweichung zu erklären.

| Grenze | Was mitgeschnitten wird |
|---|---|
| Win32-API (Wine) | Funktion, Parameter, Rückgabe (Wine-Debugkanäle, gefiltert) |
| Oberfläche (`ultar-wayland`, je Zelle) | Fenster, Texte, Bild, jede Eingabe; Eingaben lassen sich einspeisen |
| Dateien und Registry (Overlay der Zelle, Wine-Präfix) | angelegt, geändert, gelöscht; Inhalt vorher/nachher |
| Netz (Netz-Namensraum der Zelle) | Mitschnitt; TLS nur mit eigener Wurzel-CA im Präfix und ohne Pinning der App |
| Kern („Zellen-Spur“, neu) | Systemaufrufe einer Zelle; Haltepunkte an Funktionsanfängen für die Abdeckung |
| Binärcode (statisch) | einzelne Funktionen als Pseudocode (Ghidra ohne Oberfläche; .NET: `ilspycmd`) |

### 12.3 Die Vergleichsschleife

```
            ┌──────── Spiegel: dieselbe Eingabe an beide ────────┐
            ▼                                                    ▼
  Zelle A: Original (Wine)                              Zelle B: Nachbau
  gleicher Startzustand: Dateien, Registry, Uhr, Zufallswert, Sprache, Bildschirmgröße
            └──── Beobachter ──► Vergleicher ◄──── Beobachter ────┘
                                    │ gleich     → nächster Schritt
                                    │ Abweichung → Ermittler (warum?) → Bauer (ändert, baut nur diesen Teil)
                                    │              → Testfall bleibt dauerhaft in der Sammlung
```

1. **Erkunden:** nur das Original bedienen; Karte aus Fenstern, Steuerelementen, Dialogen und Übergängen.
2. **Zerlegen:** die Karte in Funktionen teilen („Artikel anlegen“, „Export CSV“); jede ist ein Knoten im Auftragsgraphen.
3. **Nachbauen und vergleichen**, Funktion für Funktion.
4. **Abdeckung erhöhen:** gemessen wird, welche Teile des Originals schon liefen; für den Rest sucht der Ermittler
   die Bedingung im Binärcode. Dazu Zufalls- und Grenzeingaben an beide Apps (leer, Höchstwert, falsches Format,
   Abbruch mitten im Speichern).

„Gleich“ heißt: Dateien bytegleich nach Herausrechnen von Zeitstempeln, Pfaden und Kennungen (die Regeln je App
liegen offen im Auftragsordner); Netzverkehr gleich in Methode, Ziel und Feldern; Oberfläche gleich im Bedienbaum
und nur grob im Bild.

### 12.4 Selbständiger Dauerlauf, bis der Auftrag fertig ist

Grundlage ist Abschnitt 4: Auftragsgraph in Dateien (übersteht Neustart, Schlaf, Stromausfall), Wachsperre bei
`ultar-powerd`, Anhalten bei Hitze oder leerem Akku und Weiterlaufen von selbst. Für einen Lauf über Tage kommt dazu:

| Regel | Inhalt |
|---|---|
| **Fertig ist messbar** | Eine Funktion ist abgenommen, wenn alle ihre Testfälle gleich sind **und** ihre Abdeckung über der Schwelle liegt (Vorgabe 90 % ihrer Grundblöcke, Frage B26). Der Auftrag endet, wenn jede Funktion abgenommen oder als offen begründet ist. Gleichheit wird belegt, nicht bewiesen. |
| **Der Richter entscheidet** | Abgenommen wird nur durch das Programm (Vergleicher + Tests), nie durch die Aussage eines Modells. |
| **Fortschrittswächter** | Bringt eine Funktion in N Runden (Vorgabe 5) weder mehr Abdeckung noch weniger Abweichungen, wechselt die Strategie in fester Folge: andere Eingaben → statische Analyse → größeres Modell (Verbund, dann Schlüssel) → als „offen, Grund …“ ablegen und die nächste Funktion beginnen. Keine Runde wiederholt eine gescheiterte unverändert. |
| **Rahmen** | Zeit je Funktion und für den ganzen Auftrag, Speicher für Mitschnitte (ältere Läufe werden verdichtet, Testfälle bleiben), Token über den Schlüssel. Die Person setzt den Rahmen vor dem Start; ist er erreicht, hält der Auftrag am Sicherungspunkt und fragt. |
| **Sicherungspunkt** | Nach jedem abgeschlossenen Schritt Stand in `stand.json` und der Nachbau als Commit im Auftragsordner; nach einem Abbruch beginnt nur der unterbrochene Schritt neu. |
| **Selbstheilung** | Hängt Zelle, Wine oder Modell (kein Ereignis in der Frist), wird neu gestartet und auf den Schnappschuss zurückgesetzt; drei Fehlstarts derselben Stelle → Funktion „offen“. |
| **Rückfragen halten nichts an** | Was nur die Person kann (Anmeldung oder Lizenz im Original, Netzfreigabe, Übernahme), kommt gesammelt auf die Karte „Braucht dich“; alle anderen Funktionen laufen weiter. Passwörter gibt nur die Person ein. |
| **Bericht** | Karte Arbeitet / Braucht dich / Fertig, einmal am Tag eine Zusammenfassung: Funktionen abgenommen / in Arbeit / offen, Abdeckung, verbrauchter Rahmen, Schätzung der Restzeit aus dem bisherigen Tempo. |
| **Rechnen ohne Stau** | Vergleichsläufe und Bau brauchen kein Modell und laufen parallel auf dem Prozessor; das Modell arbeitet eine Warteschlange ab (Ermittler, Beschreiber, Bauer). Analyse auf den Servern .8/.12. |

Ablauf des Auftrags: `angenommen → erkunden → zerlegen → je Funktion {beschreiben → bauen → vergleichen → abgenommen | offen} → Gutachten → Vorschau → „Übernehmen“`.

### 12.5 Bausteine

| Baustein | Wo | Aufgabe |
|---|---|---|
| `ultar-appwerk` (Dienst, eigener Benutzer) | System | baut die Zellen A und B, setzt den Startzustand, verwaltet Mitschnitte, Vergleicher; einziger Teil mit Zugriff auf beide Zellen |
| Profil `werkstatt.vergleich` | `ultar-zellen` | wie `app.foreign`, dazu Overlay mit Schnappschuss, feste Uhr, fester Zufall, Mitschnitt nach außen |
| Mitschnitt, Einspeisung, Spiegel | `ultar-wayland` | Fenster- und Eingabeereignisse aufzeichnen und in beide Zellen geben |
| Zellen-Spur | Ultar-Kern | Systemaufrufe und Abdeckung einer Zelle; nur mit dem Schalter der Entwicklung, nie im ausgelieferten Abbild |
| Analyse-Dienst | Server .8/.12 | liefert je Anfrage **eine** Funktion (Pseudocode, Aufrufer, Zeichenketten), nie die ganze App |
| Auftrag, Wächter, Rahmen, Bericht | `ultar-werkstattd` | Abschnitt 12.4 |

Werkzeuge des Helfers (typisierte Bus-Aufrufe, nur in der Werkstatt): `aw_start`, `aw_snapshot`, `aw_reset`,
`aw_input`, `aw_observe`, `aw_diff`, `aw_coverage`, `aw_disasm`, `aw_spec_write`, `aw_build`. Antworten kurz und
in fester Form; Erklärungen stehen nur in der Beschreibung.

Rollen: Erkunder · Ermittler (erklärt Abweichungen aus Mitschnitt und Binärcode) · Beschreiber · Bauer (sieht **nur**
Beschreibung und Testfälle) · Prüfer = Richter-Programm · Gutachter. Die Trennung Ermittler/Bauer erzwingt
`ultar-appwerk` technisch (eigener Code statt Kopie, wie in Abschnitt 5).

Ablage je Auftrag unter `/data/werkstatt/apps/<app-id>/`: `original/`, `laeufe/<n>/` (API, Oberfläche, Dateien,
Registry, Netz, Spur), `karte.json`, `beschreibung/`, `formate/`, `bauplan.md`, `tests/`, `nachbau/`, `stand.json`.

### 12.6 Stufen (alle offen)

| Stufe | Inhalt | Abnahme |
|---|---|---|
| A0 | Voraussetzungen: FREMD-APPS P0, P1, P4 · Fäden auf mehreren Kernen (`OFFEN-PLAN.md` 3.8) · große Dateien (Abschnitt 11, L2) · `ultar-werkstattd` | wie dort |
| A1 Beobachten | `ultar-appwerk`, Profil, Wine-Kanäle, Datei-/Registry-Abgleich, Netz | Mitschnitte einer eigenen Test-App (Quelltext bekannt) passen zu ihrem Quelltext |
| A2 Bedienen | Mitschnitt und Einspeisung in `ultar-wayland`, Karte, Werkzeuge | Karte der Test-App vollständig |
| A3 Beschreiben | Analyse-Dienst, Beschreiber | Beschreibung der Test-App ohne Lücke gegen ihren Quelltext |
| A4 Vergleichen | Zelle B, Spiegel, Vergleicher, Testsammlung | alle absichtlich eingebauten Abweichungen werden gefunden |
| A5 Nachbauen | Bauer (W2, sonst W3), Schleife je Funktion | Test-App nachgebaut, Sammlung gleich |
| A6 Abdeckung | Zellen-Spur, Zufallseingaben | ein absichtlich versteckter Sonderfall wird gefunden |
| A7 Dauerlauf | Wächter, Rahmen, Selbstheilung, Bericht (12.4) | Test-Auftrag läuft 72 h ohne Eingriff; dabei Stromausfall, getötete Zelle, hängendes Modell und eine unlösbare Funktion – er endet mit Bericht, die unlösbare Funktion steht als „offen“ |

Erst nach A7 an einer fremden App: zuerst eine kleine .NET-App, dann eine kleine native.

### 12.7 Was erreichbar ist

| App-Art | Ergebnis |
|---|---|
| .NET / Java | Logik fast vollständig rekonstruierbar; Nachbau realistisch |
| nativ, klein (einige MB) | Beschreibung und Nachbau realistisch, Aufwand hoch (lokal: Tage) |
| nativ, groß (> 100 000 Funktionen) | lokal zu langsam (Wochen); nur Kernlogik oder mit Schlüssel und Servern |
| gepackt, virtualisiert, mit Abwehr gegen Analyse | praktisch nicht; die Werkstatt meldet es in A1 und hört auf |
| Logik auf dem Server der App | unsichtbar; nur die Schnittstelle wird beschrieben |

### 12.8 Sicherheit und Recht

- Das Original läuft im engsten Profil und sieht weder Helfer noch Nachbau noch Bus; Netz aus, Freigabe je App durch die Person.
- Kopierschutz und Lizenzprüfung werden nicht umgangen; erkennt die Werkstatt einen, bricht sie ab.
- Kein Code, keine Grafik, kein Text des Originals im Nachbau.
- Vor A3 an einer fremden App entscheidet der Inhaber über die rechtliche Zulässigkeit (Frage B25).

### 12.9 Gebaut: der statische Teil (13.12.2026, Linux)

Ohne Wine, Spiegel und Zellen-Spur kann der Helfer heute mit der Code-Werkstatt (`integration/ultar-codewerk.md`):

| Schritt aus 12.1–12.5 | Werkzeug | Stand |
|---|---|---|
| Original lesen (statt Erkunden im Lauf) | `win_inspect`: Imports mit Bedeutung (Dateien, Netz, Registry, Drucken …), Dialoge mit Steuerelementen, Menüs, Zeichenketten, Version, .NET, Packer | gebaut; das Programm wird nie gestartet |
| Karte, Beschreibung, Bauplan, Testliste | `rebuild_start` → `Dokumente/Werkstatt/<name>/` mit `karte.json`, `beschreibung.md`, `bauplan.json` (Schritte für `ultar-appkit`), `tests.md`, `stand.json` | gebaut; gepackt/geschützt → `stopped-packed` (12.7, 12.8) |
| Beschreiben | `rebuild_note` (Abschnitt der Beschreibung ergänzen) | gebaut |
| Nachbauen | Bauplan mit `app_change` (W2), Logik mit `code_*` (W3) | gebaut, Linux |
| Vergleichen | `rebuild_compare`: zwei Ausgabedateien, Zahlen und Daten normalisiert, Spalten ausnehmbar; Ergebnis in `tests.md`/`stand.json` | gebaut; Ausgaben legt die Person oder der Helfer bereit |
| Beobachten, Spiegel, Abdeckung, Dauerlauf (A1, A2, A4, A6, A7) | `aw_*`, `ultar-appwerk`, `ultar-werkstattd` | offen |
