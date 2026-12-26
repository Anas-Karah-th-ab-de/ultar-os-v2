# Regeln für Apps

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 · Für: App-Entwickler, Prüfer. Die Abschnittsnummern sind fest, Code und Manifeste verweisen darauf.

Verbindlich für jede App unter `apps/` und `external/`.

## 1. Grundsätze

1. Eine App zeigt an und nimmt Eingaben an. Zustand, Hardware, Netz und Konten gehören in Dienste.
2. Eine App ist ein eigener Prozess in einer eigenen Zelle mit den Rechten aus ihrem Manifest.
3. System-Apps haben keine Sonderwege.
4. Arabisch zuerst, in Text und Schreibrichtung.
5. Jeder Klick wirkt. Kein Element ohne Funktion und ohne Zustand.

## 2. Aufbau

Eigenes Crate `apps/ultar-<name>` mit `ultar-app.toml`, `locales/{ar,en,de}.ftl`, `src/` und `tests/`. Zustand (`state.rs`), Aktionen
(`action.rs`), Logik und Ansicht sind getrennt; Aufrufe von Diensten stehen nur in `service.rs`. Kennungen sind klein, englisch, mit
Bindestrich; Store-Apps tragen den Herausgeber davor (`<publisher>.<app>`).

## 3. Manifest `ultar-app.toml`

| Abschnitt | Inhalt |
|---|---|
| Kopf | `id`, `version`, `publisher`, `kind`, `min_os`, `category`, `name`, `description` (Sprachschlüssel), `icon` |
| `[form]` | Gerätearten und Modi |
| `[needs]` | nötige und wahlweise Fähigkeiten des Geräts |
| `[open]` | Adressen und Dateien, die die App öffnet |
| `[permissions]` | `bus`, `files`, `network`, `local_network` (nur mit `network`), `background`; Vorgabe ist nichts |
| `[limits]` | Speicher und Prozessoranteil |
| `[agent]` | was der Helfer darf und was er bestätigen lassen muss |
| `[service]` | Hintergrunddienst der App, nur auf Abruf |

Jedes Recht bekommt einen Kommentar, wofür es da ist. Die Regel in `bus-policy.toml` muss zum Manifest passen.
Netz, Heimnetz und Hintergrund bekommt eine Store-App erst, wenn sie beim ersten Gebrauch danach fragt (`launcher.ask_right`) und die
Person im Systemdialog zustimmt; Netzrechte gelten ab dem nächsten Start.

## 4. Abhängigkeiten

Erlaubt sind Plattform-Bausteine, `ultar-bus` als Client, `ultar-i18n` und geprüfte Bibliotheken. Verboten sind Dienste als Crate,
Hardware-Schnittstellen, Kern, andere Apps, Systemprogramme und eigene Pfade nach `/sys`, `/dev` oder `/proc`.

## 5. Daten

Eigene Daten liegen nur im Datenordner der App. Dateien der Person kommen über die Auswahl des Systems oder erklärte Bereiche.
Formate sind versioniert. Geheimnisse gehören in Dienste. Keine Telemetrie, keine Werbung, keine eigene Kryptografie.

## 6. Oberfläche

- Nur Bausteine aus `ultar-ui`, alle Werte aus `design/tokens.toml`.
- Zielgröße mindestens 44 Punkt für Finger, 32 für Zeiger.
- Drei Breiten: schmal, mittel, breit – ohne abgeschnittenen Text.
- Zustände für leer, lädt, Inhalt, Fehler, kein Recht, offline und fehlendes Gerät.
- Gefährliches mit Bestätigung oder Rückgängig.

## 7. Modi

Die App fragt Fähigkeiten, nie Geräteklassen. Ein Wechsel von Größe oder Bildschirm verliert keinen Zustand.

## 8. Leistung und Robustheit

| Messwert am PC | Ziel |
|---|---|
| Start warm, kalt | 150 ms, 400 ms |
| Bildzeit (99 %) | 8 ms |
| Reaktion auf Klick | 30 ms |
| Speicher im Leerlauf | 60 MB |

Keine Abfrageschleifen, nichts Blockierendes im Fenster-Faden, jeder Aufruf mit Frist. Nach einem Absturz ist der Zustand wieder da.

## 9. Schnittstelle zum Helfer

Die App bietet Handlungen als Dienst aus ihrer eigenen Zelle an (`[service]`, `start = "on-call"`). Lesende und schreibende
Handlungen sind getrennte Methoden, damit Regeln sie trennen können. Nur `system.agentd` darf rufen. Schreiben bestätigt die
Person. Kennwörter, Schlüssel und Zahlungsdaten gibt keine App heraus. Muster: `ultar_bus::messages::doc_actions`.

## 10. Code

`#![forbid(unsafe_code)]`, keine Abstürze durch `unwrap`, Texte nur über Schlüssel, Dateien höchstens 600 Zeilen. Übrige Regeln:
[ENTWICKLUNG.md](../ENTWICKLUNG.md).

## 11. Fertig heißt

- [ ] Manifest vollständig, Rechte begründet
- [ ] alle Zustände aus Abschnitt 6 umgesetzt und getestet
- [ ] Arabisch, Englisch und Deutsch vollständig
- [ ] Tests für Logik, Ablauf und Darstellung grün, `ultar-check` ohne neue Altlast
- [ ] auf dem Ultar-Kern gestartet (`tools/kern-test/apps-e2e.sh`)
- [ ] Beleg in [STAND.md](../STAND.md), Lücken in [OFFEN-PLAN.md](../OFFEN-PLAN.md)

## 12. Ablauf für eine neue App

Entwurf freigeben lassen, fehlende Fähigkeiten zuerst im Dienst bauen, dann Gerüst, Logik, Ansicht und Tests. Anleitung:
[technik/apps.md](../technik/apps.md).

## 13. Fremd-Apps

Für Store-Apps gelten dieselben Regeln; sie laufen in einem strengeren Profil. Programme aus Linux, Windows und Android laufen in eigenen
Zellen und unterliegen den Abschnitten 6 bis 11 nicht. Dienste Dritter werden nur über offizielle Wege angebunden.
