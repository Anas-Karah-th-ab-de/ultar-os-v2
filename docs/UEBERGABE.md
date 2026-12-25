# Übergabe und Prüfung vor Übernahme

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: übernehmende Unternehmen, Prüfer, Investoren mit technischer Prüfung

Dieses Dokument sagt, was zum Projekt gehört, was außerhalb des Repositories übergeben werden muss und woran man erkennt, dass die
Übergabe gelungen ist. Geheimnisse, Kontodaten und interne Adressen stehen hier bewusst nicht.

## 1. Was übergeben wird

| Bestandteil | Ort | Hinweis |
|---|---|---|
| Quellcode des Systems | dieses Repository | Aufbau: [ARCHITEKTUR.md](ARCHITEKTUR.md) |
| Konto- und Store-Server, Signierdienst | `server/` | eigene Bauanleitung in `server/ultraos-server/DEPLOY.md` |
| Webseite des Produkts | `tools/release/site-src/`, Ausgabe `tools/release/site/` | wird aus Python erzeugt |
| Gestaltung | `design/`, `assets/` | Entwürfe, Farben, Marke |
| Ausgelieferte Dateien | privates Repository `ultar-lieferung` | getrennt vom Quellcode |
| Firmenportal | Repository `codecraft-platform` | reicht Store und Updates durch, gehört nicht zu diesem Repository |
| Android-App | Repository `ultar-android-app` | eigenes Projekt |

## 2. Was außerhalb des Repositories liegt

Diese Punkte übergibt der Inhaber persönlich, mit Protokoll und ohne sie in Chats oder Repositories abzulegen.

| Was | Warum es kritisch ist |
|---|---|
| Offline-Wurzel der Startkette | Ohne sie lassen sich keine neuen Start-Schlüssel ausstellen; installierte Geräte vertrauen nur ihr |
| Secure-Boot-Schlüssel PK und KEK | Nur damit lassen sich Schlüssel auf Geräten ändern |
| Sieben Online-Schlüssel (`store`, `system`, `os`, `update`, `boot-kernel`, `boot-rescue`, `sb-db`) | Signieren jede Lieferung |
| Passphrase des Schlüssel-Containers auf dem Signierrechner | Ersatz, wenn die automatische Entsperrung per TPM ausfällt |
| Zugänge: GitHub, Server, Domain, Mail | Betrieb und Lieferung |
| Eigene Prüfrechner (CI-Läufer), Referenzgerät und das selbst gebaute [Prüfgerät](HARDWARE.md#selbst-gebautes-prüfgerät) | Ohne sie laufen die Emulator- und Gerätetests nicht |

## 3. Reihenfolge der Übergabe

1. **Lesen:** [UEBERBLICK.md](UEBERBLICK.md), [STAND.md](STAND.md), [ARCHITEKTUR.md](ARCHITEKTUR.md), [SICHERHEIT.md](SICHERHEIT.md).
2. **Bauen:** auf einem frischen Rechner nach [ENTWICKLUNG.md](ENTWICKLUNG.md); Tests und Regelprüfung müssen grün sein.
3. **Starten:** Kern in QEMU prüfen (`tools/kern-test/ci.sh`), danach am Referenzgerät installieren ([INSTALLATION.md](INSTALLATION.md)).
4. **Liefern:** eine Probelieferung im Kanal `preview` nach [LIEFERUNG.md](LIEFERUNG.md).
5. **Schlüssel:** Bestand prüfen, danach neue Online-Schlüssel ausstellen und die alten sperren.
6. **Zugänge:** auf die neuen Verantwortlichen umstellen, alte entziehen.
7. **Abnahme:** Liste in Abschnitt 7 gemeinsam durchgehen.

## 4. Rechte und Lizenzen

| Punkt | Lage |
|---|---|
| Eigener Code | geschlossene Lizenz, alle Rechte vorbehalten ([LICENSE](../LICENSE)); nicht anwaltlich geprüft |
| Bestandteile Dritter | vollständig in `tools/ci/fremdbestandteile.toml` und `Cargo.lock`; geprüft von `tools/ci/lieferkette.py` |
| Ultar Office | beruht auf ibisOffice unter AGPL-3.0. Der Inhaber verfolgt die Frage nach seiner Entscheidung vom 24.12.2026 nicht weiter. Ein Übernehmer sollte sie anwaltlich klären, bevor er die Komponente weitergibt |
| Firmware ohne geklärte Lizenz | `calliope_dram.bin` und `calliope_sram.bin` sind in der Liste ohne Lizenzaussage (`NOASSERTION`) geführt; vor einer Weitergabe klären oder entfernen |
| Werkzeuge unter GPL im Abbild | unter anderem BusyBox; das Quelltextpaket erzeugt `tools/release/quellen.py` |
| Namen und Logo | gehören KM Code Craft; Regeln in [referenz/MARKE.md](referenz/MARKE.md) |

## 5. Wie der Code entstanden ist

Das Repository besteht seit dem 22.11.2026 und baut auf einem Vorgänger auf. Von rund 6 600 Commits (mit PR #238) stammen etwa 6 200 von einem
KI-Agenten („Claude“), der im Auftrag des Inhabers gearbeitet hat; Vorgaben und Entscheidungen kommen vom Inhaber. Wer das Projekt
bewertet, sollte daraus drei Dinge ableiten: Die Schutzfähigkeit solcher Teile ist rechtlich zu prüfen, eine unabhängige Durchsicht
durch Menschen steht aus, und die Absicherung beruht vor allem auf automatischen Tests. Auch die Durchsichten vom 25.12.2026 machte dieselbe KI.

## 6. Bekannte Risiken

| Risiko | Stufe | Gegenmaßnahme |
|---|---|---|
| Eine Person trägt Wissen, Freigabe und Schlüssel | hoch | zweite Person einarbeiten, Vier-Augen-Prinzip einschalten |
| Hauptzweig darf von Verwaltern ohne Prüfung geändert werden | hoch | `enforce_admins` und Pflicht-Review in GitHub setzen |
| Signierrechner führt auch Prüfläufe aus; der Inhaber hat das Risiko am 24.12.2026 angenommen | hoch | Läufer dort entfernen und den Zustand belegen |
| Keine unabhängige Sicherheitsprüfung | hoch | Prüfung beauftragen; Umfang in [SICHERHEIT.md](SICHERHEIT.md) |
| Die eigenen Durchsichten fanden am 24. und 25.12.2026 noch 139 Fehler, 37 davon hoch. Mindestens 48 stehen in der ausgelieferten Version 0.9.9 | hoch | nächste Ausgabe bald liefern, Durchsichten und Fuzzing fortsetzen |
| Prüfläufe noch nicht dauerhaft stabil | mittel | Zähler in [STAND.md](STAND.md) verfolgen |
| Nur ein Gerätetyp freigegeben | mittel | zweites Gerät aufnehmen |
| Geschäftsdaten (Kunden, Zahlen, Verträge) | – | liegen nicht im Repository, direkt beim Inhaber anfragen |

## 7. Abnahme der Übergabe

- [ ] Neues Team baut und testet das System ohne Hilfe des Vorbesitzers.
- [ ] Installation, Update und Rückfall am Referenzgerät selbst durchgeführt.
- [ ] Probelieferung gebaut, signiert, heruntergeladen und mit `tools/release/pruefe-lieferung.py` geprüft.
- [ ] Alle Schlüssel aus Abschnitt 2 übernommen, Rotation einmal geübt.
- [ ] Alte Zugänge entzogen, neue dokumentiert.
- [ ] Lizenzfragen aus Abschnitt 4 entschieden.
- [ ] Offene Punkte aus [OFFEN-PLAN.md](OFFEN-PLAN.md) gemeinsam gesichtet und neu priorisiert.
