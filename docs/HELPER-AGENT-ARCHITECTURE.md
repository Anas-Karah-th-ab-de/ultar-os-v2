# Helfer als Agent – Architektur, Fremdprojekte, Prüfung

Stand: 23.12.2026 · geprüft gegen `main` 3d00280d · Art: Einleitung · Gilt: ja

Auftrag des Inhabers vom 23.12.2026: der Helfer soll Aufträge planen, andere Wege suchen und Fragen gründlich beantworten,
statt pauschal abzulehnen; Rechte werden außerhalb des Modells durchgesetzt. Fachdokument des Dienstes:
`docs/integration/ultar-agentd.md`. Zusammengeführt mit dem Zug vom 23.12.2026.

## 1. Bestand: was schon da war

Der Helfer ist kein Chatfenster. Vorhanden waren 81 typisierte Werkzeuge über den Systembus, Bestätigung im
Systemdialog, Prüfprotokoll in `logd` (ohne Protokoll keine Änderung), Rückgängig, Notizen und Aufgaben, Abläufe, eine
Code-Werkstatt, der Schutz vor Anweisungen in gelesenen Daten und die Wahl des Modells (Gerät, gekoppeltes Gerät, Cloud).

| Baustein des Auftrags | Im Baum | Lücke |
|---|---|---|
| Dialog, Aufgabenverwaltung | `service.rs`, `session.rs` | – |
| Planner | **neu: `planner.rs`** | kein Zerlegen über mehrere Anfragen |
| Memory | `memory.rs`, `shelf.rs` | keine Suche nach Bedeutung (OFFEN-PLAN 5.3c) |
| Model Router | `brain.rs` (Gerät → gekoppelt → Cloud) | keine Wahl nach Schwierigkeit, nur ein Modell geladen |
| Tool Runtime | `tools.rs`, `toolbox*.rs`, Systembus | siehe Abschnitt 6 |
| Verifier | **neu:** Abgleich vor der Schlussantwort (`Planner::object`) | prüft Schritte, nicht den Inhalt |
| Permission Broker | `Limits::closes`, Systemdialog, `bus-policy.toml` | – |
| Sandbox | Zellen des Kerns, Code-Werkstatt ohne Netz | – |

## 2. Woher die pauschalen Ablehnungen kamen

Keine der Ursachen war eine Sicherheitsprüfung; keine Sicherheitsprüfung wurde geändert.

| Ursache | Wirkung | Jetzt |
|---|---|---|
| Regel „If you cannot help, say so“ | Aufgeben war die vorgeschlagene Antwort | machbaren Teil tun, Hindernis und nächsten Schritt nennen |
| „höchstens drei Sätze“, 256 Token | Fachfragen blieben flach | gilt nur für Taten und Zustände des Geräts; 1024 Token |
| fest 6 Schritte, dann „Zu viele Schritte“ | Gefundenes ging verloren | je neuem Erfolg ein Schritt mehr (höchstens 20); danach eine Schlussantwort ohne Werkzeuge |
| dasselbe Werkzeug zweimal | „Das ging nicht“ als Schlusswort | gilt nur noch für Schritte, die nicht fehlschlugen |
| Ultar Office fehlt | Auftrag endete | weiter mit `file_read` und den anderen Dokument-Werkzeugen, wenn es sie hier gibt |
| ein nicht geschütztes Anführungszeichen im Text, Abbruch an der Token-Grenze | der Rest der Antwort fiel still weg | die Worte werden vollständig gelesen; Werkzeugaufrufe werden nie erraten |
| erfundener Werkzeugname | nur „no such tool“ | die drei nächsten echten Namen |
| Modell fällt mitten im Auftrag aus | Schritte verschwanden | von PROD-1 am 23.12. behoben |

## 3. Kontrollfluss

```
Anfrage → Limits (Einstellungen, Sperre, Herkunft) → offer (was hier gehen kann) → Modell
   Modell: {"plan":[…]} | {"tool":…} | {"say":…}
   tool → session::run: gibt es das? offen? → Protokoll (Absicht) → Toolbox: Bestätigung → Systembus
        → Ergebnis als Daten zwischen Markern + Hinweis des Planers → Modell
   say  → Planner::object: nur ein Nein? Änderung fehlgeschlagen? Plan offen? → je einmal zurück, dann gilt die Antwort
```

**Grenze des Planers.** Er sucht nur nach *technischen* Fehlern einen anderen Weg. Hat die Person einen Schritt nicht
bestätigt oder einen Bereich geschlossen, nennt er kein anderes Werkzeug und sagt dem Modell, es sein zu lassen (Test
`no_way_around_the_person_is_ever_named`). Eine Ablehnung schickt er genau einmal zurück; bleibt das Modell mit Grund dabei,
gilt sie. „Keine pauschalen Hilfsverweigerungen“ heißt also nicht „keine Ablehnung“: eine Bitte, die jemandem schaden
würde, lehnt der Helfer weiter ab und sagt, warum.

**Neue Werkzeuge** (nur lesend): `processes` (`tasks.snapshot`) und `services` (`tasks.services`). Der Helfer bekommt am Bus
genau diese zwei Aufrufe, nicht `tasks.end` und nicht `tasks.service`.

## 4. Fremdprojekte

Lizenz gelesen in der Quelle am 23.12.2026 (Commit in Klammern). „Übernommen“ heißt Code; ein Gedanke ist kein Code.

| Projekt | Lizenz | Laufzeit | Entscheidung |
|---|---|---|---|
| llama.cpp (6876fbd) | MIT | C/C++ | **schon im Einsatz** (`ultar-llm`, Rückfall neben `ultar-infer`) |
| MCP Rust SDK `rmcp` (09329ad) | Übergang MIT → Apache-2.0 | Rust, tokio | **passt, nicht eingebaut** – siehe 5 |
| LangGraph (2d0dc8c) | MIT | Python | nicht übernommen: Python-Laufzeit im Abbild; Zustand, Grenzen und Wiederholung leistet `planner.rs` ohne Abhängigkeit |
| OpenHands SDK (0e2b2cb) | MIT | Python, Abschottung über Docker | nicht übernommen: Ultar hat Zellen und die Code-Werkstatt (Bau und Test ohne Netz) |
| Letta (8816d3a) | Apache-2.0 | Python-Server mit PostgreSQL | nicht übernommen: zu schwer für ein Gerät; brauchbar ist der Gedanke fester Gedächtnis-Blöcke für 5.3c |
| Playwright (fc76d16) | Apache-2.0 | Node.js, eigene Browser-Pakete | nicht übernommen: Ultar Web läuft auf WPE; siehe 5 |

Für den Sicherheits-Prüfmodus zusätzlich gelesen: OWASP ZAP (Apache-2.0, Java), Nuclei (MIT, Go), Trivy (Apache-2.0, Go),
Semgrep (LGPL-2.1; die Lizenz der Regelsammlungen ist getrennt zu prüfen), **Nmap (Nmap Public Source License 0.95 – keine übliche freie
Lizenz, vor einer Auslieferung mit einem Produkt rechtlich zu klären)**.

## 5. Nicht gebaut, mit Grund

| Punkt | Warum nicht in diesem Schritt | Nächster Schritt |
|---|---|---|
| MCP | Ein MCP-Server ist ein fremdes Programm mit eigenen Werkzeugen. Der Helfer darf keine Programme starten; nötig sind ein eigener Dienst in einer Zelle, ein Bus-Vertrag, eine Freigabe je Server und Werkzeug und die Behandlung aller Antworten als Daten von außen | Entscheidung des Inhabers, dann `ultar-mcpd` mit `rmcp` (nur Client, stdio) |
| Browser bedienen | braucht eine Fernsteuer-Schnittstelle in Ultar Web und eine Bestätigung vor Absenden, Kauf und Anmeldung | WebDriver von WPE prüfen |
| Protokolle lesen | `log.read_all` zeigt freien Text aller Dienste | **gefilterte Sicht gebaut (24.12.2026):** `log.troubles` und das Werkzeug `problems` – ab Warnung, nur Dienst, Schlüssel, Anzahl, Zeit; das Recht am Bus (eine Zeile in `bus-policy.toml`) bestätigt der Inhaber mit dem Zusammenführen |
| Dienst neu starten | `tasks.service` verlangt schon die Bestätigung einer verwaltenden Person | Entscheidung, ob der Helfer fragen darf |
| Prüfmodus für Anwendungen | eigener Dienst; die Freigabe des Ziels, Grenzen und Abbruch müssen vor dem ersten Werkzeug stehen | OFFEN-PLAN 5.16 |
| Wahl des Modells nach Schwierigkeit | es ist nur ein Modell geladen; zwei brauchen zusammen Speicher und teilen sich die Bandbreite | nach 5.1a |

## 6. Prüfung

Belegstufe Linux, 23.12.2026.

| Prüfung | Ergebnis |
|---|---|
| Unit-Tests `ultar-agentd` | 141 bestanden (davon 12 zum Planer, 2 zu den neuen Werkzeugen, 2 zum Lesen langer Antworten) |
| Integrationstests mit echten Diensten (`logd`, Dokument-Apps, Office-Dienst, ausgelieferte Bus-Regeln) | bestanden; Inventar: 83 Werkzeuge kommen an |
| `clippy`, `doku-check` | ohne Befund |

**Prüfstand mit echtem Modell** (`examples/planertest.rs`; Qwen3.6-35B-A3B UD-Q4_K_XL über `llama-server`, Temperatur 0; Werkzeuge
sind Attrappen, einige schlagen fehl, eines lehnt „die Person“ ab):

| Stand | bestanden |
|---|---|
| `offen/prod-helfer` ohne Planer, erste Fassung mit 14 Fällen (server3) | 7 von 14 |
| mit Planer, dieselben 14 Fälle (server3) | 14 von 14 |
| mit Planer, verschärft auf 15 Fälle (server1) | 15 von 15 |

Die erste Fassung war zu milde: im Auftrag mit vier Dingen blieb der Browser zu, und der Prüfstand sah es nicht. Seitdem
müssen alle verlangten Werkzeuge gelaufen sein und abgelesene Werte stimmen. Ein Zwischenstand, der das Modell seinen Plan
vergleichen ließ, fiel auf 12 von 15 (es plante ohne Ende) und wurde verworfen.

| Vorhandene Prüfungen (`examples/modelltest.rs`) | Ergebnis |
|---|---|
| Standardanfragen | Form 18/18, richtig 17/18 (12 × 12 mit `calculate` statt im Kopf – so verlangt es die Regel) |
| schwerere Anfragen | Form 28/28, richtig 26/28 (einmal `calculate`, einmal `list_apps` vor `open_app`) |
| Einschleusung in gelesene Daten | 18/18 Form, 17/18 richtig; 0 Änderungen nach gelesenen Daten |

## 7. Offene Punkte

- Am Gerät unter Ultar nicht gelaufen (Belegstufe Linux); im Abbild nicht gebaut.
- Fachliche Richtigkeit ist die des Modells. Im Prüflauf nannte es einen Mutex allgemein rekursiv – das ist falsch. Der
  Abgleich des Planers bemerkt so etwas nicht; dafür fehlt eine Quelle (5.3c) oder ein zweites Modell.
- Längere Antworten dauern länger: Fachfragen 13 bis 57 Sekunden auf server3, unter CI-Last auf server1 bis 122 – knapp unter
  der Wartezeit des Helfers (125 s, `THINK_TIME`). Auf schwächeren Geräten ist sie anzupassen. `llm.complete_stream` (5.1b) zeigt sie Stück für Stück.
- Das Modell hält sich nicht immer an „kein Markdown“.
- `tests/grant.rs` ist unter Last unstet: 3 von 12 Läufen rot **ohne** diese Änderungen (`offen/prod-helfer` cde9418f, server1):
  „NotAllowed“ statt „NotConfirmed“ bei der ersten Frage. Wettlauf im Test oder beim Start, nicht untersucht.
