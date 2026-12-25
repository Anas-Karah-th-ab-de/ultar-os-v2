# Produktionsabnahme x86-64-Desktop

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 24.12.2026 · geprüft gegen `main` (#230) und dem Zweig `offen/zug-abschluss-24-12` · Art: Stand · Gilt: ja

Abschlussbericht zum Auftrag PROD-1 des Inhabers. Aufgaben und Sperren stehen in `PRODUCTION-READINESS.md`, Einzelheiten je Nummer nur in
`OFFEN-PLAN.md`. Hier steht, was belegt ist und was nicht. QEMU gilt nicht als Hardwarebeleg.

## A. Gesamtstatus

**`NOT PRODUCTION READY`** (Abschnitt F). Der Code ist in QEMU und unter Linux weit geprüft. Auf dem Referenzgerät ist der heutige Stand
zum Teil belegt: der Lebenszyklus von der Installation bis zur Reparatur ist bestanden (Abschnitt D), mit Laborkern, ohne und mit Secure Boot. Einen Release-Kandidaten gibt es nicht.

## B. Erledigt (23.12.2026)

| Bereich | Ergebnis | Agent | Commit | Test | Ort |
|---|---|---|---|---|---|
| Offline-Wurzel | neue Wurzel aus der Zeremonie des Inhabers, Zertifikate für Kern und Rettung ab 9010 | Inhaber, 0 | e82fd42a3 | `test-wurzel.sh` | Linux |
| Stromausfall | kein Sektor unlesbar, ext4 über das Journal ohne `e2fsck`-Befund | 2, 1 | daf33b656, 42178d5fb | `stromausfall.sh`, 60 Zustände | QEMU/KVM |
| Netzsperre je Dienst | Kern setzt sie durch, vererbt, nicht rücknehmbar | 2 | bb27d17d7 | `zell-netz-e2e.sh` | QEMU/KVM |
| NVMe-Treiber | unstetes Tor: Phasenwort wurde zu spät gelesen | 3 | 65f65406c | 40 von 40 Läufen | QEMU/KVM |
| Neustart der Treiberprozesse | sieben Klassen mit eingespeisten Fehlern | 3 | `offen/prod-treiber` | `treiber-recovery.sh` | QEMU/KVM |
| Kern unter Dauerlast | Speicher zerstückelte, Adressraum ging aus, Schläfer wurden nicht geweckt | 1 | 7f97491cd, ef93ed474 | `dauerlast.sh`, 30 min | QEMU/KVM |
| Lebenszyklus | Installation, Update, Rückfall, Rettung, Reparatur auf einer Platte | 4 | c945da223 | `lebenszyklus.sh`, 34 Prüfungen | QEMU/KVM |
| Fehler beim Installieren | Stromausfall, Schreibfehler, Absturz, zu altes Medium | 4 | e51fcea65 | `installer-fehler.sh`, 40 Prüfungen | QEMU/KVM |
| System-Apps | Funktion, Rechte, Absturz, volle Platte | 5 | 601e36092, 087f8e3b4 | `apps-funktion.sh`, 80 Prüfungen | QEMU/KVM |
| Store | Installieren, Aktualisieren, Entfernen, Fremdes abweisen; vorher scheiterte jede Installation | 5 | d949cddbd | `apps-funktion.sh` Teil `laden` | QEMU/KVM |
| Helfer | 84 eingeschleuste Anweisungen, ohne Ja geschah nichts | 6 | c97d91ec2 | `injektion.sh`, ein Modell | Linux |
| Lieferkette | SBOM, signierte Herkunft, Quelltextpaket | 7 | 246bc53db | Lieferprobe, Wegwerfschlüssel | Linux |
| Lebenszyklus am Gerät | Installation, Update, Rückfall, Rettung, Reparatur; fünf Fehler gefunden und behoben | 0 | 4f9594c70 | `tools/geraet-lebenszyklus/`, 64 Prüfungen | G1 |
| Lebenszyklus am Gerät mit Secure Boot | dieselben zwölf Phasen mit Prüfschlüssel; unsigniert und fremd signiert abgewiesen | 0 | f0dbc36ac | `tools/geraet-lebenszyklus/`, 64 Prüfungen; Kamerabild der Abweisung | G1 |
| Eigene Lizenz | `LICENSE`, im Abbild enthalten und dort geprüft | 0 | 031c95579 | `lieferkette.py` | Linux |
| Abbild | auf zwei Rechnern bitgleich | 7, 0 | ef44146df | CI-Lauf 51325448289 | CI |
| Zusammenführung | Zug 1 mit allen Pflichtprüfungen grün auf `main` | 0 | cc082070e | CI-Läufe 51325448289, 51338956463 | CI |

## C. Offen

| Punkt | Priorität | Risiko und Auswirkung | Ursache | Abhängig von | Maßnahme |
|---|---|---|---|---|---|
| Release-Kandidat | kritisch | Abnahme gilt nur für ausgelieferte Dateien | kein Tag, keine Produktionssignatur | Inhaber | Tag setzen, Abnahme darauf wiederholen |
| Lizenz von Ultar Office | hoch | Pflichten der AGPL bei Weitergabe von Ultar Office | eigene Teile sind mit ibisOffice (AGPL-3.0) verbunden | – | Entscheidung des Inhabers vom 24.12.2026: wird nicht weiter verfolgt; betrifft nur die Komponente, nicht das Grundabbild. Projektlizenz: `LICENSE` (24.12.2026, nicht anwaltlich geprüft) |
| Secure Boot mit Lieferschlüssel | hoch | mit dem heutigen Stand nur mit Prüfschlüssel belegt | kein signierter Release-Kandidat | Inhaber | Lauf auf dem Release-Kandidaten |
| Stabilität | hoch | seltene Fehler bleiben unentdeckt | 20 Läufe und 14 Nächte brauchen Zeit | – | Zähler laufen lassen |
| Dauerlauf 72 h am G1 | hoch | Abfluss oder Überhitzung | 30 min bestanden; 72 h nach 10 h 52 min ohne Fehler abgebrochen, neu mit dem Release-Kandidaten | – | Lauf mit Last und Messung |
| Eine Person für alles | hoch | Fehler oder Missbrauch ohne Gegenprüfung | keine zweite Person | Inhaber | zweite Person, `enforce_admins` |
| Signierrechner führt CI-Läufe aus | hoch | Prüfcode erreicht den Rechner mit Schlüsseln | gemeinsame Nutzung | Inhaber | Runner dort abschalten |
| Intel-Grafik ohne Neustart nach Absturz | mittel | Bild steht, Neustart nötig | Treiber im Kern | – | Neustart bauen oder Einschränkung festlegen |
| Zweite Hardware | mittel | Umfang gilt nur für ein Modell | nur ein Gerätetyp vorhanden | Inhaber | weitere Geräte |

Alle weiteren Nummern: `PRODUCTION-READINESS.md`, Tabelle der offenen Punkte.

## D. Hardware-Nachweise

Server3 und G1 sind dasselbe Gerät (Beelink GTi15 Ultra); es gibt keinen zweiten unabhängigen Beleg.

**Server3 (unter Ubuntu):** Bau, Linux-Tests, QEMU-Läufe. Kein Nachweis für Ultar auf Hardware.

**G1 (unter Ultar), 23.12.2026:**

| Feld | Wert |
|---|---|
| Hardware | Beelink GTi15 Ultra, Zielplatte 2533EADAD8B6, Firmware GTi15T203, Secure Boot aus |
| Abbild | Laborfassung 9014 aus 13842d1df, Stick 7df083bb0fd2a1b8…, Kern ed1b6fa46861e6ce… |
| Schritte | Stick starten, Installation ohne Bedienung abwarten, danach Bedienung über USB-Tastatur |
| Soll | Installation auf die Ultar-Platte, Rückkehr zu Ubuntu |
| Ist | Kern und System richtig geschrieben, die Prüfung danach scheiterte an Prüfmarken einer früheren Nutzung (7.35 i); nach „Abbrechen“ blieb der Bildschirm leer |
| Wiederholung | zweiter Lauf (9014 aus 36d4ca06e, Stick 6168a13c08b781a9…): derselbe Fehler; Hinweis und Neustart gehen |
| Entscheidung | **nicht bestanden** |

Dritter Lauf, dasselbe Gerät, Paket 9014 aus fefe7f11e, Stick 1ee79cb5ae75ae7a…, Kern 209256d3a70bcc72…, Beginn 23.12.2026 21:35 UTC:

| Phase | Ist | Entscheidung |
|---|---|---|
| installieren | sieben Partitionen, Slot a, `/data` verschlüsselt, Satz für das TPM; 6 Prüfungen | **bestanden** |
| erststart | Verity geprüft, `/data` mit dem TPM geöffnet, Daten geschrieben; 6 Prüfungen | **bestanden** |
| update | Lesefehler nach 84 MiB des Bündels: Speichergrenze des Dienstes (7.35 m); Daten unverändert, `e2fsck` nach dem Journal ohne Befund | **nicht bestanden** |

Vierter Lauf (Paket aus 38be8022a, Stick f5b6ecf985fb687a…, Kern 1900fd16b4ae26a8…): installieren und erststart bestanden, update am selben Byte
nicht bestanden. Fünfter Lauf, Paket 9014 aus 4f9594c70, Stick 1e57736bda714814…, Kern e115555ca59d081d…, 24.12.2026 00:03 bis 00:51 MEZ:

| Phase | Ist | Prüfungen | Entscheidung |
|---|---|---|---|
| installieren | Platte neu, Slot a, `/data` verschlüsselt über die ganze Platte | 6 | **bestanden** |
| erststart | Verity, `/data` mit dem TPM geöffnet | 6 | **bestanden** |
| update, probe | 9015 vom Stick eingespielt, gestartet, bestätigt | 12 | **bestanden** |
| defekt, defekt-1 bis -3 | defektes System startet nicht, nach drei Versuchen läuft das alte | 15 | **bestanden** |
| rueckkehr | altes System in Ordnung, ältere Fassung abgelehnt | 7 | **bestanden** |
| rettung | beide Kerne beschädigt, Rettungsabbild startet | 2 | **bestanden** |
| reparieren | System neu, Daten bleiben | 6 | **bestanden** |
| abschluss | Daten gleich, Konto da, `e2fsck` ohne Befund | 10 | **bestanden** (zweite Auswertung, siehe unten) |

Die erste Auswertung von abschluss meldete einen Fehler: nie geschriebene Kopien der freigehaltenen Gruppentabelle (Inode 7) zählten als Inhalt. Die
Auswertung wurde berichtigt und auf derselben Platte wiederholt.

**Sechster Lauf, Secure Boot an** (Firmware im Benutzermodus, zusätzlicher Prüfschlüssel „Ultar OS db (laboratory)“ in `db`, Ablauf und Rückweg in
`integration/secure-boot.md`), Paket 9015 aus f0dbc36ac, Stick 8c7e68947fd0bd2f…, Kern 03fae723f4a46021…, 24.12.2026 02:01 bis 02:37 MEZ:

| Schritt | Ist | Prüfungen | Entscheidung |
|---|---|---|---|
| alle zwölf Phasen wie oben | jede im ersten Anlauf, `/data` jedes Mal mit dem TPM geöffnet, Daten gleich, `e2fsck` ohne Befund | 64 | **bestanden** |
| unsignierter Lader | Firmware: „Secure Boot Violation“, danach Ubuntu | 1, Kamera | **bestanden** |
| fremd signierter Lader | Firmware: „Secure Boot Violation“, danach Ubuntu | 1, Kamera | **bestanden** |

**Dauerlauf**, dasselbe installierte System (Fassung 9016), Secure Boot an, Last aus `dauerlast` (Netz, Programmstarts, Dateien):

| Lauf | Ist | Prüfungen | Entscheidung |
|---|---|---|---|
| 30 min, 24.12.2026 02:46 bis 03:17 MEZ | freier Speicher am Ende wie am Anfang, kein Dienst neu gestartet, keine DMA abgewiesen, Daten gleich, `e2fsck` ohne Befund | 16 | **bestanden** |
| 72 h, Beginn 24.12.2026 03:26 MEZ | nach 10 h 52 min abgebrochen (Rechner auf Ubuntu umgeschaltet, kein Fehler des Systems); 66 Messstände: Speicher gleich, 0 Fehler, Daten gleich | – | **nicht bestanden, neu zu fahren** |

Dabei gefunden: Die Uhr der Sperre blieb ohne Eingabe stehen (7.35 q); behoben und unter Linux geprüft, im laufenden Abbild noch nicht enthalten.

Nicht geprüft: Start mit einem Lieferschlüssel, Verweigerung des TPM nach geänderter Startkette, WLAN-Verbindung.

Ältere Geräteläufe (0.9.8, 0.9.9, bis 21.12.) stehen in `STAND.md`; für den heutigen Stand zählen sie nicht.

## E. Noten (0 bis 10)

Einschätzung, keine Messung. Ohne Gerätebeleg höchstens 7.

| Bereich | Note | Grund |
|---|---|---|
| Architektur | 7 | klare Trennung von Kern, Diensten und Apps; Grafik im Kern |
| Kernel | 6 | viele Tore grün; drei schwere Fehler erst an diesem Tag gefunden |
| Hardware und Treiber | 5 | Neustart nach Fehlern in QEMU; nur ein Gerätetyp |
| Installation, Update, Wiederherstellung | 7 | QEMU vollständig, Gerät zweimal ganz bestanden, einmal mit Secure Boot |
| Sicherheit | 6 | Offline-Wurzel, Netzsperre; keine Prüfung von außen |
| Startkette und Schlüssel | 7 | getrennte Wurzel; Secure Boot und TPM am Gerät mit Prüfschlüssel |
| Datensicherheit | 7 | Stromausfall an 60 Stellen ohne Verlust; am Gerät offen |
| Stabilität | 4 | 30 min Dauerlast in QEMU und am Gerät; 72 h und Nächte fehlen |
| Apps und Oberfläche | 6 | Funktionen geprüft; Kamera, Fernzugriff und Drucken nicht |
| KI-Helfer | 6 | nichts ohne Ja; ein Modell geprüft, nicht am Gerät |
| CI und Lieferkette | 6 | bitgleiches Abbild, SBOM; Prüfungen teils unter Last unstet |
| Betrieb und Recht | 3 | eigene Lizenz ohne anwaltliche Prüfung, AGPL-Teil offen, eine Person, kein Release-Kandidat |
| **Gesamt** | **5** | die Geräteabnahme entscheidet, nicht der Mittelwert |

## F. Status

`NOT PRODUCTION READY`

Nächste Stufe `LIMITED PILOT READY`: Lebenszyklus am G1 (erfüllt), Secure Boot und TPM am Gerät (erfüllt mit Prüfschlüssel), 72 h ohne Ausfall (offen).
`PRODUCTION CANDIDATE` verlangt zusätzlich 20 grüne Läufe, 14 fehlerfreie Nächte und die Abnahme auf signierten Release-Dateien.
