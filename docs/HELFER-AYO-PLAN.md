# Helfer nach dem Muster von AYO – Plan

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Art: Plan · Gilt: ja

KM Code Craft · Ultar OS v2 · Plan vom 30.11.2026 · baut auf `ultar-agentd` (`docs/integration/ultar-agentd.md`) und der Merkliste
`docs/OFFEN-PLAN.md` auf.

## 1. Was AYO ist (Quelle: heyayo.com, Herstellerangaben)

Ein Windows-Assistent (Electron/React, Beta, nur Englisch), der **neben** der Arbeit steht: kein Hauptfenster,
Aufruf per Weckwort „AYO“ oder Tastenkürzel, Antworten als **Karten in der Ecke**.

| AYO-Funktion | Kern der Idee |
|---|---|
| Weckwort + Tastenkürzel | Weckwort-Erkennung auf dem Gerät, erst danach wird Ton verarbeitet |
| Silent Ask (tippen) | ein Feld, Antwort als Karte; 4 Modi per Tab: Allgemein, Bildschirm, Agent, Ausschnitt |
| Hover to ask | Zeiger über Wort/Bild + Frage → Antwort genau dazu |
| Proaktiv (Standard aus) | prüft im gewählten Takt, höchstens **ein** Vorschlag mit „Machen“ / „Nicht jetzt“ |
| Agent | Aufgaben am PC, Schritte sichtbar, Freigabe vor Senden/Bezahlen/Löschen, keine Passwörter, Esc stoppt |
| Bildschirmbewusstsein | alle 30/60/120 s meist nur der **Fenstertitel**; Erinnerung bei Ablenkung + fälliger Aufgabe |
| Gedächtnis | „remember …“ → Dateien auf dem PC, einsehbar/änderbar/löschbar; 3D-Ansicht in Ringen (aktiv, Kern, kürzlich, Archiv) |
| Spielmodus | bei Vollbild-Spielen: Proaktives pausiert, Weckwort bleibt |
| „Your Usual“ | benannte Arbeitsumgebung (Apps, Links, Musik, Fensterlage) per Name starten |
| Workspace | Notizen, Aufgaben, Erinnerungen, Ergebnisse als Dateien |
| Chat mit Dateien | nur der passende Teil geht an das Modell |
| Inkognito | pausiert Merken, Bildschirmprüfung, Verlauf; bei jedem Start aus |
| Persönlichkeiten | 3 Stimmen/Charaktere |
| Zustandsanzeige | Randleuchten: Zuhören hellblau, Agent cyan; Aufgabenkarten Arbeitet / Braucht dich / Fertig |

**Nicht übernehmen:** Cloud-Spracherkennung und Cloud-Antworten als Normalfall, Bildschirmbilder an fremde
Server, Credits, Electron, „nur Englisch“, Strg+N (belegt in jeder App mit „Neu“).

## 2. Unser Vorteil – warum es bei uns besser werden kann

1. **Eigener Compositor und eigenes Toolkit:** Wir brauchen für „Bildschirm“ und „Zeigen und Fragen“ kein
   Bildmodell. Der Compositor kennt Fenster, App-Kennung, Titel; das Toolkit kann den **Bedienbaum** (Text,
   Rolle, Lage jedes Elements) liefern. Das ist exakter, schneller und braucht kein großes Modell.
2. **Offline zuerst:** Weckwort, Spracherkennung, Antwort und Sprachausgabe lokal; Verbund-Modell (`mesh.think`)
   als zweiter Weg; Cloud mit eigenem Schlüssel nur als letzter (bestehende Reihenfolge bleibt).
3. **Arabisch zuerst**, dann Englisch und Deutsch (AYO kann nur Englisch).
4. **Rechte über den Bus:** Jede Fähigkeit ist ein eigener Bus-Aufruf mit Regel; was nicht freigegeben ist,
   existiert für den Helfer nicht (schon so in `ultar-agentd`).
5. **Verbund:** Karte/Aufgabe auf ein anderes Gerät weitergeben, dort weiterreden.

## 3. Zielbild

Der Helfer ist **ambient**: eine animierte Figur (eigene Figur, nicht das Logo – Vorgabe 20.11.2026) ruht klein
am Rand. Gerufen per „Hey KM“ / „يا كي إم“, Super+Leertaste (Tippen) oder Super+H (Blatt mit Verlauf). Antworten
kommen als Karten in der Ecke (Arabisch: links unten, sonst rechts unten), die Arbeit darunter läuft weiter.

Zustände (Randleuchten + Figur): **Ruhe** · **Hört zu** · **Denkt** · **Spricht** · **Handelt** ·
**Braucht dich** (wartet auf Bestätigung) · **Inkognito** (eigenes Zeichen, solange aktiv).

## 4. Bausteine (Clean Code: je Baustein ein kleiner Dienst oder Modul, Vertrag in `messages/`)

| # | Baustein | Ort | Vertrag | Hängt an |
|---|---|---|---|---|
| H1 | **Karten-Oberfläche** + Zustände + Randleuchten + Figur | `platform/ultar-desktop`, Handy-Hülle getrennt | `agent.state`, `agent.progress`, neu `agent.card` | bestehendes Blatt (C7) |
| H2 | **Schnellfrage** (Super+Leertaste) mit 4 Reitern: Allgemein · Bildschirm · Handeln · Ausschnitt; Datei per Ziehen | Hülle | `agent.ask { mode, attach }` | H1 |
| H3 | **Sicht** – Compositor-Rolle `sight`: Vordergrund-App, Titel, Bedienbaum des Fensters, Element unter dem Zeiger, Ausschnitt als Text (Bild nur, wenn kein Baum da ist) | `platform/ultar-compositor`, Toolkit | neu `sight.focus`, `sight.tree`, `sight.at(x,y)`, `sight.region` | Rolle wie bei B5 (Zwischenablage) |
| H4 | **Zeigen und Fragen**: während „Hört zu“ wird `sight.at` beim Sprechen mitgeschickt | agentd + Hülle | – | H3, H6 |
| H5 | **Gedächtnis** `ultar-memoryd`: „merk dir …“ → Datei je Eintrag unter `/data/ultar/areas/<person>/helfer/gedaechtnis/`, Ringe aktiv/Kern/kürzlich/Archiv, Werkzeuge `remember`, `recall`, `forget`; Seite „Was der Helfer weiß“ (lesen, ändern, löschen) + Karte der Ringe (2D zuerst, 3D später) | neuer Dienst, `apps/ultar-settings` | `memory.*` | B6 (Bereiche der Person) |
| H6 | **Sprache** `ultar-voiced`: Weckwort lokal (kleines KWS-Modell, immer an nur wenn eingeschaltet), Spracherkennung lokal (Whisper-Klasse über den Modell-Dienst), Sprachausgabe lokal; Stimmprofil der Person, fremde Sprecher abweisen; geheimes Wort bei Sperre; Ersatz Fingerabdruck/Gesicht | neuer Dienst | `voice.state`, `voice.heard`, `voice.say` | C8, Ton-Dienst |
| H7 | **Handeln wie bisher**, ergänzt: Esc/„Stopp“ bricht ab; neue Gefahrenklasse **Senden, Bezahlen, Löschen** → immer Bestätigung; Passwörter nie (Werkzeug existiert nicht) | `ultar-agentd` | `agent.cancel` | vorhanden (33 Werkzeuge) |
| H8 | **Proaktiv** (Standard aus): Takt 30/60/120 s, liest nur `sight.focus` (Titel, App), lokal; höchstens eine Karte „Machen / Nicht jetzt“; „Nicht jetzt“ dämpft dieselbe Art für eine Stunde | agentd-Modul `proactive.rs` | – | H1, H3, H9 |
| H9 | **Aufgaben und Erinnerungen** `ultar-tasksd`: fällig → Karte; bei Ablenkung + fällig kurzer Hinweis; „anrufen“ zur Erinnerung (Vorgabe 20.11.) | neuer Dienst, Uhr-/Notiz-App | `tasks.*` | Benachrichtigungen |
| H10 | **Gewohnt** (Your Usual): Compositor speichert benannte Lage (Apps, Fensterorte, Bildschirm, Links) → Werkzeug `start_usual(name)` | Compositor + Starter | `session.snapshot`, `session.restore` | – |
| H11 | **Ruhe bei Vollbild/Spiel/Präsentation/Anruf**: Proaktiv und Sicht pausieren, Weckwort bleibt | agentd liest `compositor.fullscreen` | – | H8 |
| H12 | **Mit Dateien sprechen**: PDF/Word/Excel/Text aus den Büro-Apps, lokaler Index, nur passende Abschnitte ans Modell; Größengrenze | `ultar-office` + agentd | Deskriptor über Bus | B6, Büro-Apps |
| H13 | **Inkognito** (Schnelleinstellung + Super+Umschalt+P): kein Merken, keine Sicht, kein Verlauf; bei jedem Start aus | settingsd-Schlüssel `assistant.incognito` | – | H5, H3 |
| H14 | **Charaktere**: 3 Stimmen/Tonlagen (ruhig-sachlich als Standard), wirkt nur auf Ton und Wortwahl, nie auf Rechte | agentd + voiced | – | H6 |
| H15 | **Nachschlagen im Netz** (optional, nach Erlaubnis): über die Anonymitätsschicht des Browsers, Quelle auf der Karte | agentd + Browser | `web.lookup` | Browser (Servo) |

## 5. Reihenfolge (jede Stufe einzeln fertig, getestet, auf `main`)

| Stufe | Inhalt | Abnahme |
|---|---|---|
| **P1 Ambient-Grundlage** | H1, H2 (Reiter Allgemein + Handeln), H7 (Stopp, neue Gefahrenklasse), H13 | Karten erscheinen, Arbeit läuft weiter; Stopp bricht in < 200 ms; Inkognito greift; Tests in 3 Sprachen; Bildschirmabgleich mit Tafel |
| **P2 Sicht** | H3, H2 Reiter Bildschirm + Ausschnitt, H11 | „Was steht hier?“ beantwortet aus dem Bedienbaum ohne Bildmodell; Ausschnitt übersetzen/zusammenfassen; Pause bei Vollbild |
| **P3 Gedächtnis + Aufgaben** | H5, H9 | „merk dir …“ → Datei; Seite zeigt/ändert/löscht; fällige Aufgabe → Karte; Inkognito speichert nichts |
| **P4 Sprache** | H6, H4, H14 | „Hey KM“ lokal; Antwort gesprochen; Zeigen-und-Fragen; fremde Stimme abgewiesen; Arabisch zuerst gemessen (Wortfehlerrate) |
| **P5 Proaktiv + Gewohnt** | H8, H10 | höchstens 1 Vorschlag je Takt; „Nicht jetzt“ dämpft; „Starte Arbeit“ stellt Lage wieder her |
| **P6 Dateien + Netz** | H12, H15 | Frage an ein PDF mit Quellenstelle; Nachschlagen nur nach Erlaubnis, anonym |

### Stand je Stufe (05.12.2026, am Code nachgesehen; Offenes mit Nummer in `docs/OFFEN-PLAN.md`)

| Stufe | Stand | Vorhanden | Offen |
|---|---|---|---|
| P1 | teilweise | Karte am Bus (`agent.card`), Schnellfrage mit Auto/Allgemein/Handeln, `agent.cancel`, `assistant.incognito` | Gestalt der Karten (Ecke, Randleuchten, Figur), Blatt auf dem Handy: 5.4 |
| P2 | teilweise | `AskMode::Screen`/`Clip` am Bus, Werkzeug `see_screen` (über die Texterkennung) | Reiter „Bildschirm“/„Ausschnitt“ und der Vertrag `sight.*` (H3): 5.2a; H11 am 05.12. nicht geprüft |
| P3 | teilweise | sieben Werkzeuge in `ultar-agentd` (`toolbox_memory.rs`) – einen eigenen Dienst `ultar-memoryd`/`ultar-tasksd` gibt es nicht | 5.3a |
| P4 | teilweise | Dienst `ultar-voiced` ist im Abbild (`docs/integration/ultar-voiced.md`); Umfang (Weckwort, Stimmprofil, H4, H14) am 05.12. nicht geprüft | kein eigener Punkt in OFFEN-PLAN |
| P5 | offen | – | 5.3b |
| P6 | teilweise | Dokumente lesen über Ultar Office | lokaler Index, Antwort mit Quellenstelle, `web.lookup`: 5.3c |

Dazu in OFFEN-PLAN: Modell und Modell-Dienst 5.1a–f, Werkzeuge für den Store und Updates 5.5a/b.

### Stand je Stufe (05.12.2026, am Code nachgesehen; Offenes mit Nummer in `docs/OFFEN-PLAN.md`)

| Stufe | Stand | Vorhanden | Offen |
|---|---|---|---|
| P1 | teilweise | Karte am Bus (`agent.card`), Schnellfrage mit Auto/Allgemein/Handeln, `agent.cancel`, `assistant.incognito` | Gestalt der Karten (Ecke, Randleuchten, Figur), Blatt auf dem Handy: 5.4 |
| P2 | teilweise | `AskMode::Screen`/`Clip` am Bus, Werkzeug `see_screen` (über die Texterkennung) | Reiter „Bildschirm“/„Ausschnitt“ und der Vertrag `sight.*` (H3): 5.2a; H11 am 05.12. nicht geprüft |
| P3 | teilweise | sieben Werkzeuge in `ultar-agentd` (`toolbox_memory.rs`) – einen eigenen Dienst `ultar-memoryd`/`ultar-tasksd` gibt es nicht | 5.3a |
| P4 | teilweise | Dienst `ultar-voiced` ist im Abbild (`docs/integration/ultar-voiced.md`); Umfang (Weckwort, Stimmprofil, H4, H14) am 05.12. nicht geprüft | kein eigener Punkt in OFFEN-PLAN |
| P5 | offen | – | 5.3b |
| P6 | teilweise | Dokumente lesen über Ultar Office | lokaler Index, Antwort mit Quellenstelle, `web.lookup`: 5.3c |

Dazu in OFFEN-PLAN: Modell und Modell-Dienst 5.1a–f, Werkzeuge für den Store und Updates 5.5a/b.

P1 und P2 zuerst, weil sie den größten sichtbaren Sprung bringen und kein neues Modell brauchen.
P4 hängt an Modellen auf dem Gerät (iGPU/NPU-Arbeit nicht stören; Sprachmodelle als eigene Klasse beim Modell-Dienst).

## 6. Regeln, die gelten bleiben

- Helfer und Handeln bleiben **aus**, bis die Person sie einschaltet; Proaktiv, Sicht, Weckwort einzeln schaltbar.
- Alles Gesehene/Gehörte bleibt auf dem Gerät; an Verbund-Gerät oder Cloud geht nur der **Text** der Anfrage,
  nie Ton oder Bild ohne eigene Zustimmung je Anfrage.
- Jede Aktion steht im Protokoll „Was der Helfer getan hat“ (für die Person, Inkognito schaltet es ab) und im
  Prüfprotokoll in logd, das niemand abschaltet; ohne logd ändert der Helfer nichts (P6.8, gebaut 06.12.2026,
  `docs/integration/ultar-agentd.md`).
- Was Werkzeuge zurückgeben, ist Daten, nie Anweisung; nach solchen Daten fragt jede Änderung die Person
  (P6.7, gebaut 06.12.2026).
- Handy- und Desktop-Oberfläche getrennt bauen.
- Kein Vergleich mit AYO in Webseiten-/Werbetexten.

## 7. Entscheidungen (30.11.2026, vom Eigentümer bestätigt)

1. **Schnellfrage: Super+Leertaste.** Strg+N bleibt den Apps („Neu“). Liegt der Wechsel der Tastaturbelegung
   heute auf Super+Leertaste, zieht er auf Super+Umschalt+Leertaste um (bei P1 prüfen und in
   `docs/DESKTOP-SPEC.md` nachtragen).
   **Stand 05.12.2026 (UI-Umbau, Zweig `ui-umbau/helfer`): im Code gilt eine Belegung – Super+H öffnet
   die Helfer-Fläche (Bitte oben, Schritte, Anhalten), Super+Leertaste bleibt der Wechsel der
   Eingabesprache (Compositor, auch auf Sperr- und Anmeldebildschirm), Super+Umschalt+P Inkognito.
   Ein Umzug der Sprachumschaltung ist nicht gemacht; bis der Inhaber anders entscheidet, gilt das.**
2. **Weckwörter: „Hey KM“ und „يا كي إم“**, beide lokal erkannt, einzeln abschaltbar.
3. **Bedienbaum ist Pflicht** für jede Ultar-App (Regel kommt in `docs/APP-RULES.md`); fremde Apps
   (Android, Windows, Linux) nur über ein Bildschirmbild, nach Zustimmung.
4. **Karte des Gedächtnisses: jetzt 2D**, 3D erst nach der iGPU-Arbeit.

## 8. Geschätzte Dauer (Schätzung, kein Messwert; 2–3 Agenten parallel)

| Stufe | Arbeitstage |
|---|---|
| P1 | 3–5 |
| P2 | 3–5 |
| P3 | 2–3 |
| P4 | 5–15 |
| P5 | 2–3 |
| P6 | 5–10 |

Gesamt etwa 4–7 Wochen, nutzbare Grundlage (P1–P3) nach 1,5–2 Wochen. Dazu je Stufe 1–2 Tage Prüfung auf
Beelink/VMware. B6 (Dateien über den Bus) parallel zu P1/P2 bauen; P4 erst nach der iGPU/NPU-Arbeit.
