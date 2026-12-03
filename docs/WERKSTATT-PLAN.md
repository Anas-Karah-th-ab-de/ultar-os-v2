# Werkstatt: Der Helfer baut Apps, Abläufe und Treiber auf Ultar – Plan

KM Code Craft · Ultar OS v2 · 03.12.2026 · Auftrag des Inhabers vom 03.12.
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
| NPU | Einschalten belegt, Firmware/Aufträge als Code (`feat/p4-npu`), **keine Inferenz** | N1–N4: Firmware-Start, Aufträge, `/dev/accel`, Laufzeit |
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

## 7. Befund vom 03.12.: `ultar-llm` mit Vulkan

- Bau gegen den Lader des Pakets läuft; mit dem 0,5B-Modell auf der Grafikeinheit **78 Tok/s** (Prozessor: 36).
- Mit dem 35B-Modell (MoE) bleibt in jedem von vier Läufen derselbe Rechenauftrag stehen (zweiter Aufruf eines
  Stapels, 16 bzw. 64 × 1 × 256 Gruppen zu 32); der Kern stoppt die Warteschlange nach 5 s, das Programm endet mit
  `ErrorDeviceLost`. Fusion und Graph-Umbau abschalten ändert nichts. `llama-bench` aus dem Paket rechnet dasselbe
  Modell auf demselben Gerät fehlerfrei, auch ohne Ganzzahl-Skalarprodukt (36,6 / 13,6 Tok/s).
- Unterschiede der beiden Bauten: Shader-Übersetzer (`glslc` 2023.8 statt 2026.4 – der alte kennt
  `GL_EXT_integer_dot_product` und `GL_EXT_bfloat16` nicht, das kostet zusätzlich mehr als die Hälfte der
  Einlesegeschwindigkeit) und der Stand von llama.cpp im Crate `llama-cpp-2`.
- Nächster Schritt: `ultar-llm` mit den Werkzeugen des Paketbaus (`glslc` 2026.4) bauen; bleibt der Fehler,
  den hängenden Shader mit `test-backend-ops` eingrenzen. Bis dahin rechnet der Helfer das 35B-Modell über
  `llama-server` aus dem Paket (belegt: 9/9).

## 8. Reihenfolge

1. **Jetzt:** L5 abschließen, L1 und L2 (ohne sie baut nichts auf dem Gerät), parallel W1 (Abläufe) – braucht
   nur den Helfer von heute.
2. Gedächtnis (P3) + `ultar-werkstattd` mit Auftragsgraph, Wachsperre, Zähler; W2 mit `ultar-appkit`.
3. L4, L6 (Leistung), L7 (Werkzeugkette) → W3.
4. W4 mit unseren Anleitungen; erstes Ziel ein USB-Klassengerät (ungefährlich, gut prüfbar).

## 9. Entscheidungen des Inhabers

1. Reihenfolge wie in Abschnitt 8 (Abläufe und Baukasten vor programmierten Apps)?
2. Abrechnung des Schlüssels: Guthaben in Token oder Pauschale je Zeitraum? (bestimmt Zähler und Anzeige)
3. Dürfen vom Kunden erstellte Apps weitergegeben werden (Store), oder bleiben sie auf seinem Gerät?
4. Bau von `glslc` 2026.4 in der Cloud braucht vier fremde Quellen (SPIRV-Headers, SPIRV-Tools, glslang,
   shaderc) – freigeben oder auf .8 über den Paketbau bauen, sobald die CI fertig ist?
