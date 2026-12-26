# Offene Punkte

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 · Für: alle, die am Projekt arbeiten oder es übernehmen

Die **einzige** Liste offener Arbeit. Was fertig ist, steht in [STAND.md](STAND.md). Nummern sind fest: Code und Commits verweisen
darauf, eine Nummer wird nie neu vergeben. Ausführliche Fassung mit Vorgeschichte: [Archiv](archiv/OFFEN-PLAN.md).

**81 offene Punkte:** 24 brauchen nur noch den Lauf am Gerät, 22 fehlende Hardware, 23 den Inhaber, 12 sind in Arbeit.
Dazu 7 nach 1.0 oder zurückgestellt. 165 Punkte sind erledigt, von den 211 vom 24.12.2026 und den 42 seither dazugekommenen.

## In Arbeit

Vor jeder Arbeit hier eintragen, beim Zusammenführen entfernen. Was hier steht, fängt niemand sonst an.

| Nr | Was | Wer | Zweig | seit |
|---|---|---|---|---|
| TV-1 | Minimales Abbild für die TV-Box MXQ Pro 4K 5G | TV-Box 11.12. | `tv-box` | 11.12.2026 |
| DEMO-1 | Vorführgerät G1 für die Kundenübergabe | DEMO-1 19.12. | – (Gerät) | 19.12.2026 |
| HW-13 | Volle Geräteprüfung am G1 | HW-13 20.12. | `offen/hw13-geraet-teil2` | 20.12.2026 |
| PROD-1 | Produktionsreife des x86-64-Desktops; 72-Stunden-Lauf neu fahren | PROD-1 23.12. | `offen/prod-1` | 23.12.2026 |

## Reihenfolge

1. **Stabilität:** 7.28, 7.27, danach keine neuen Funktionen, bis die Zähler erreicht sind.
2. **Freigabe:** 7.29 und 7.32 mit einem signierten Release-Kandidaten, dazu die Aufgaben des Inhabers unten.
3. **Gerätetag:** alle Punkte mit „Braucht: Gerät“ gebündelt am Referenzgerät abarbeiten.
4. **Pilot:** 7.9, 6.2, 7.24.
5. **Danach:** übrige Punkte nach Vorrang.

## Sperren bis zur Produktionsreife

| Nr | Sperre | Zuständig | Punkt |
|---|---|---|---|
| PR-03 | TPM verweigert nach geänderter Startkette – am Gerät zeigen | Technik | 7.32 |
| PR-04 | Secure Boot mit Lieferschlüssel statt Prüfschlüssel | Technik, Inhaber | 7.32 |
| PR-05 | 20 grüne Läufe und 14 Nächte in Folge | Technik | 7.28 |
| PR-12 | USB, Ton, WLAN und Startplatte ab Werk als Prozess | Technik | 7.24 |
| PR-13 | Intel-Grafik: Neustart nach Absturz oder festgelegte Einschränkung | Technik | 7.31 |
| PR-16 | 72 Stunden Dauerlauf am Gerät; der erste Lauf wurde nach 10 h 52 min ohne Fehler abgebrochen | Technik | 7.32 |
| PR-21 | Lizenzfragen vor Weitergabe | Inhaber | 7.34 |
| PR-22 | Zweite Person, Pflicht-Review, `enforce_admins` | Inhaber | B32 |
| PR-23 | Keine Prüfläufe auf dem Signierrechner; vom Inhaber am 24.12.2026 vorerst als Risiko angenommen | Inhaber | B32 |
| PR-24 | Freigabe über den Versions-Tag einmal vollständig | Technik, Inhaber | 7.29 |
| PR-25 | Release-Kandidat und Abnahme genau darauf | Inhaber | 7.29 |
| PR-26 | Kennwortrest auf dem Installationsstick, Gegenprobe | Technik | 7.32 |
| PR-27 | Umstieg für Installationen mit altem Prüfsummenformat | Technik | 7.34 |

## Offene Punkte nach Bereich

**Stand:** gebaut (kein Lauf), Linux, CI, QEMU oder Gerät (höchster Beleg), in Arbeit. **Braucht: Gerät** heißt, der nächste Schritt ist
ein Lauf am Referenzgerät; **Hardware**, dass ein Teil fehlt, das hier niemand hat; **Inhaber**, dass nur er es tun kann.

### 1. Grundlage

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|

### 2. Store und Programme anderer Systeme

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 2.1b | Hochgeladene ZIP-Dateien räumt der Server künftig selbst weg; dafür muss das Skript dort einmal eingespielt werden. | niedrig | Linux | Inhaber |
| 2.6a | Jede App hat einen Ordner für Zwischenablagen, den der Store freigeben kann, und „Abbrechen“ wirkt bis in den Starter. Am Gerät fehlt noch der Druck auf „Freigeben“. | niedrig | Linux | Gerät |
| 2.6b | Laden mit Prozent, Abbrechen und die Größenangaben sind am Gerät gesehen. Es fehlt noch das volle Gerät: die Ansicht „Kein Platz“ und „Platz freigeben“. | mittel | Gerät | Gerät |
| 2.15 | Der Schlüssel für System-Updates liegt mit der Lieferung über GitHub geschützt; das gilt, sobald du die Lieferung umstellst (2.21). | niedrig | Linux | Inhaber |
| 2.16 | Eine App oder einen Baustein aus dem Store nehmen geht mit einer Lieferung. Den Knopf im Portal gibt es erst nach dem Umstellen (2.21). | niedrig | Linux | Inhaber |
| 2.21 | Die neue Lieferung über GitHub ist fertig gebaut. Der erste echte Lauf braucht deine Schlüssel, dein Portal und deine Freigabe. | niedrig | Linux | Inhaber |
| 2.23 | Eine Android-App startet mit fertigem Startabbild in Sekunden statt nach rund 25 s, ihr Fenster trägt ihren Namen, und sie spricht die Sprache des Geräts. Im Store liegt noch der alte Baustein, bis du eine neue Lieferung freigibst (deliver.yml, components, android). | niedrig | Gerät | Inhaber |
| 2.28 | Öffnet sich ein Fenster unter der ruhenden Maus, ging der erste Klick bei Linux-, Windows- und Android-Programmen verloren; behoben, kommt mit dem nächsten Zug. | niedrig | in Arbeit | – |

### 3. Kern

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 3.7d | Kern-Tore, Installation, Apps und die Bedienung mit nachgestellten VMware-Geräten laufen in der CI. Ein Start in VMware Workstation selbst steht aus: das Programm ist auf dem PC des Inhabers nicht mehr installiert (nur ein leerer Ordner). | mittel | QEMU | Inhaber |
| 3.18 | IPv6 ist fertig (Adressen vom Router und vom Server, feste Adressen, eigene Netze der Zellen) und bleibt ab Werk aus. Am Gerät lässt es sich ein- und ausschalten; der Router dort bietet kein IPv6 an. Es fehlt ein Anschluss mit IPv6. | mittel | Gerät | Hardware |
| 3.25 | Der Selbsttest über die Ferne schreibt sein Protokoll laufend mit, und ein Programm sagt danach, ob er zu Ende kam und wo er stand. Es fehlt ein Lauf am Gerät. | mittel | QEMU | Gerät |
| 3.26 | Ohne Bildschirm startet Ultar trotzdem mit allen Diensten und dem Fernzugriff; ein später angesteckter Bildschirm übernimmt das Bild. Am Gerät fehlt der Start ohne Monitorkabel: Du müsstest es ziehen und wieder stecken. | hoch | QEMU | Inhaber |
| 3.40 | Programme lassen sich nicht anhalten: Strg+Z im Terminal und „kill -STOP“ wirken nicht (N-168). | niedrig | in Arbeit | – |
| 3.41 | Programme aus anderen Systemen können eigene Zeitgeber stellen (timer_create); „timeout“ aus dem Linux-Bereich endete ohne sie sofort. | niedrig | in Arbeit | – |
| 3.42 | Programme können Platz auf der Platte vorab belegen (fallocate). | niedrig | in Arbeit | – |

### 4. Treiber

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 4.3c | 5 GHz wird bevorzugt, 802.11ac mit 80 MHz ist gebaut; bei 2,4 GHz läuft die Verbindung am Gerät mit 72 Mbit/s. Für 5 GHz fehlt ein Zugangspunkt, an dem sich das Gerät anmelden darf. | niedrig | Gerät | Hardware |
| 4.3d | Eine schwache WLAN-Verbindung sucht nebenbei und wechselt zum besseren Zugangspunkt desselben Netzes, die Adresse bleibt; ab Werk aus. Am Gerät belegt: Kommt ein Zugangspunkt unter anderer Kennung auf einem anderen Kanal wieder, verbindet es sich von selbst. Für den Wechsel fehlen zwei echte Zugangspunkte. | niedrig | Gerät | Hardware |
| 4.4 | Bildschirme an einem USB-C-Dock (Thunderbolt) sind gebaut. Für jeden Nachweis fehlt ein Dock mit Bildschirm. | niedrig | Gerät | Hardware |
| 4.5c | Die KI-Einheit (NPU) versteht Sprache, liest Text und erkennt Gesichter, so schnell wie unter Linux. Damit sie beim Kunden läuft, müssen das Laufzeitpaket und das Sprachmodell mit deinem Schlüssel unterschrieben und in den Store gelegt werden; danach ein Lauf des ganzen Dienstes am Gerät. | niedrig | Gerät | Inhaber |
| 4.7c | SATA-Platten melden sich selbst, statt abgefragt zu werden. Für den Gerätenachweis fehlt ein Rechner mit SATA-Platte. | niedrig | QEMU | Hardware |
| 4.8b | SD-Karten lesen und beschreiben ist gebaut. Für den Nachweis fehlt eine SD-Karte im Testrechner. | niedrig | QEMU | Hardware |
| 4.10 | Geräte hinter einem USB4-Dock kommen erst an den Rechner, wenn du im Systemdialog Ja sagst, und zwar nur genau dieses Gerät. Für den Nachweis fehlt ein USB4-Dock oder -Laufwerk. | niedrig | QEMU | Hardware |
| 4.12 | Ton über DisplayPort läuft am Gerät, das Bild bleibt dabei stehen; ob er zu hören ist, weiß nur ein Ohr am Monitor. Eingebaute Notebook-Bildschirme und das Abschalten im Betrieb sind gebaut; dafür fehlt ein Notebook. Nach 1.0 kommen der Mauszeiger als eigene Bildebene, Intel-Grafik bis 2020 und 4K mit 60 Hz über HDMI (über DisplayPort geht es). | hoch | Gerät | Hardware |
| 4.13 | Die Grafikeinheit kann mit den von Intel empfohlenen Grundeinstellungen starten, und ein seltener Lesefehler in ihrer Tabelle wird jetzt gezählt und gemessen. Beides ist am Gerät noch nicht gelaufen; die Grundeinstellungen bleiben bis dahin aus. Videos über die Grafikeinheit zu dekodieren kommt nach 1.0 (Plan, Abschnitt C). | niedrig | Linux | Gerät |
| 4.22 | Netzkarten und Platten vieler anderer Rechner sind gebaut (Realtek 1 Gbit, IDE, älterer Ton samt Mikrofon). Für den Nachweis fehlt eine Realtek-Karte RTL8168. Karten mit 2,5 und 5 Gbit und schnelleres IDE kommen nach 1.0. | niedrig | QEMU | Hardware |
| 4.25 | Am Kopfhöreranschluss eines Notebooks erkennt Ultar noch nicht, ob etwas steckt; der Weg des Tons wird dafür selbst gesucht. | niedrig | in Arbeit | – |
| 4.26 | Andere Auflösung und zweiter Bildschirm an neuer Intel-Grafik: Der Treiber prüft beim Start, ob der Prozessor einen neuen Bildpuffer erreicht, und lehnt sonst mit Grund ab, statt schwarz zu bleiben. Bestätigt sich der Verdacht am Gerät, braucht er eigene Bildpuffer im Arbeitsspeicher. | niedrig | in Arbeit | – |

### 5. Helfer

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 5.2a | Der Helfer kann Fenster lesen (Knöpfe, Felder, Texte unter dem Zeiger, Ausschnitte), nur nach deiner Zustimmung; Kennwortfelder sieht er nie. Es fehlt das Bild-Modell am Gerät. | niedrig | Gerät | Gerät |
| 5.3b | „Merk dir die offenen Apps als Arbeit“ merkt sich auch, wo die Fenster lagen, und stellt sie wieder hin; Vorschläge aus der eigenen Gewohnheit, abschaltbar. Es fehlt am Gerät der Knopf „Machen“ an der Vorschlagskarte. | niedrig | Gerät | Gerät |
| 5.3c | Fragen zu eigenen Dokumenten mit Quellenstelle gehen am Gerät. Die Suche im Netz über das Tor-Netz ist dort noch nicht gelaufen; der Ablauf dafür ist fertig. | niedrig | Gerät | Gerät |
| 5.6 | Hört der Helfer eine fremde Stimme, fragt er nach der PIN im Systemdialog. Es fehlt der Lauf am Gerät mit echten Stimmen, auch arabischen: deiner und der einer zweiten Person. | niedrig | Linux | Inhaber |
| 5.8 | Zähler und Grenzen für das Cloud-Modell und die Seite des Helfers am Handy gehen. Es fehlt nur ein echter Anbieter-Schlüssel von dir. | niedrig | Linux | Inhaber |
| 5.10 | Abläufe mit Auslösern (Zeit, Nachricht, Gerät, neue Datei): Der Helfer prüft jeden Schritt, bevor er fragt, die Frage steht in Worten da, und ein Ablauf, der stehen bleibt, meldet sich einmal. Am Gerät fehlt noch das zweite Nein und das Ja. | niedrig | Gerät | Gerät |
| 5.12 | „Schick diese Datei an …“ geht über das Auswahlfenster. Mit dem echten Fenster „Dateien“ am Gerät noch nicht gelaufen. | niedrig | QEMU | Gerät |
| 5.14 | Modellpakete von Stick oder Server sind fertig gebaut. Offen ist der erste echte Lieferlauf durch dich (siehe 5.14a, 5.14d) und der Gerätelauf (5.14b, 5.14c). | niedrig | Linux | Inhaber |
| 5.14a | Der Dienst holt signierte Pakete vom Server, ein Befehl prüft den Server und schaltet ihn ein (`modelle.py an <Adresse>`). Es fehlen dein Portal und deine Freigabe des Netzrechts. | niedrig | Linux | Inhaber |
| 5.14c | Die Installation bietet das passende Modell vom Stick an. Am Gerät mit Paket auf dem Stick noch nicht gelaufen. | niedrig | Linux | Gerät |
| 5.14d | Quellen festlegen, prüfen und liefern geht mit je einem Befehl. Der erste echte Lauf braucht deinen Store-Schlüssel und Platz im Release. | niedrig | Linux | Inhaber |
| 5.17 | In der Kamera liegt der erkannte Text markiert auf dem Bild selbst: Zeile antippen oder Wörter mit dem Finger wählen und gleich kopieren, wie unter Windows (Wunsch des Inhabers vom 25.12.2026). | niedrig | in Arbeit | – |

### 6. Verbund

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 6.2 | Zwei Installationen mit dem Gerätepaket finden sich, koppeln über die Zahl und sind nach dem Neustart eines Geräts von selbst wieder verbunden. Zwei echte Geräte zeigen darüber hinaus WLAN und den Weg über das Internet (Konto-Server). | mittel | QEMU | Hardware |
| 6.3a | Die Beglaubigung der Geräte ist gebaut und geprüft; sie wirkt erst, wenn der Konto-Server auf dieser Fassung läuft. Das Ausrollen ist ein Befehl und Sache des Inhabers. | niedrig | Linux | Inhaber |
| 6.3b | Beglaubigungen laufen nach 90 Tagen ab und erneuern sich von selbst; eine Kopie auf einem fremden Rechner wird abgewiesen. Zwei schwere Fehler dabei sind behoben: 14 von 15 Unterschriften galten nicht, und wer gleich nach dem Eintreffen der Beglaubigung koppelte, zeigte sie nicht vor. Es fehlt der ausgerollte Server. | niedrig | Linux | Inhaber |
| 6.8 | Ein Anruf am einen Gerät klingelt am anderen: annehmen, Ton in beide Richtungen, auflegen, Videoanruf, ablehnen. Es fehlt der Beleg in einem echten Raum (Echo, Verzögerung, Freisprechen). | niedrig | QEMU | Hardware |
| 6.13 | Koppeln über den QR-Code geht von der Kamera bis zur Frage in den Einstellungen, auch wenn sie schon offen sind; am Gerät mit dem Prüfgerät als Kamera gesehen. Es fehlt ein zweites Gerät. | niedrig | Gerät | Hardware |

### 7. Sicherheit und Freigabe

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 7.4 | Klingeln, Annehmen und Ablehnen über dem Sperrbildschirm gehen im Emulator. Für den echten Anruf fehlt ein Gerät mit Modem. | mittel | QEMU | Hardware |
| 7.7 | Ein Programm kann dem Rechner weder Speicher noch Rechenzeit wegnehmen: Anteile, Höchstzeit und eine Bremse vor dem Speicherende wirken, der Kern holt sich Zwischenspeicher zurück. Am Gerät lief der größte Teil; zwei Prüfungen waren dort rot (eine Behebung, eine Prüfung, die neben einer laufenden Sitzung falsch rechnete) und müssen noch einmal laufen (`grenztest anteile`, `listen`). | mittel | QEMU | Gerät |
| 7.9 | Der Konto-Server hat Überwachung, Grenzen je Nutzer, Sperre bei falschen Kennwörtern, Sicherung mit Rückspielprobe, einen Lasttest und ein Ausrollen mit einem Befehl. Es fehlen das Ausrollen selbst und eine Prüfung von außen. | mittel | Linux | Inhaber |
| 7.16 | Der Schutz gegen Spectre und verwandte Lücken ist je Prozessor gewählt und am Beelink geprüft. Es fehlt ein Rechner mit AMD-Prozessor. | mittel | Gerät | Hardware |
| 7.17 | Die Kennung eines Geräts ist an seinen TPM-Baustein gebunden, die Fertigung kann Geräten eine Urkunde ausstellen. Für verkaufte Geräte brauchst du die echte Hersteller-Wurzel. | mittel | Gerät | Inhaber |
| 7.18 | Platten, USB, Ton und Netzkarten starten nach einem Hänger von selbst neu, und gemeldete Fehler der Steckkarten führen zu Neustart oder Loslassen. Es fehlt der Lauf am Gerät. | mittel | QEMU | Gerät |
| 7.20 | Der Netzweg, an dem Tor hängen blieb, ist behoben. Es fehlt der Lauf mit dem Browser am Gerät; das Skript dafür stellt Tor ein, wartet auf die Verbindung und stellt zurück (`tor-geraet.sh`). | mittel | QEMU | Gerät |
| 7.23 | Alle Befunde der Sicherheitsprüfung sind behoben, jede heikle Stelle im Kern steht mit Begründung in einem Verzeichnis. Es fehlt eine zweite Person, die diese 1023 Stellen liest und unterschreibt. | mittel | Linux | Inhaber |
| 7.24 | Die meisten Treiber laufen auf Wunsch als eigenes Programm ohne Kernrechte, mit Rückfall und Neustart nach einem Absturz. Der Weg, das ab Werk einzuschalten, ist gebaut und beschrieben; es fehlt je Treiber der Lauf am Gerät (geraet-treiberprozess.sh, zuerst WLAN und Ton). Die Intel-Grafik bleibt im Kern, die Gründe stehen im Fachdokument. | hoch | QEMU | Gerät |
| 7.29 | Der ganze Weg einer Veröffentlichung läuft mit Wegwerfschlüsseln bis kurz vor den Tag; die Anleitung für den Inhaber ist eine Seite (docs/archiv/RELEASE-ANLEITUNG.md). Es fehlt der Tag v0.9.10-rc1 des Inhabers und danach die Abnahme am Gerät. | hoch | Linux | Inhaber |
| 7.30 | Nachweise, Bedrohungsmodell und Prüfpaket sind vollständig. Es fehlt eine Prüfung durch jemanden von außen. | hoch | CI | Inhaber |
| 7.31 | Treiber erholen sich nach Absturz und Speicherfehlern, am Gerät für USB, Ton, WLAN und LAN belegt. Es fehlen der Lauf aller Treiberprozesse über 24 Stunden und unter gleichzeitiger Last von Grafik, KI-Einheit und WLAN. | hoch | Gerät | Gerät |
| 7.32 | Volle Geräteprüfung: Installation, Updates, Rückfall, Angriff von außen und Sicherheitsschalter bestanden. Es fehlt der 72-Stunden-Lauf auf dem endgültigen Stand. | hoch | Gerät | Gerät |
| 7.34 | Jedes gelieferte Paket trägt Stückliste, Herkunft und Lizenztexte, und vor jeder Lieferung nennt ein Programm die offenen Lizenzpflichten. Es fehlen die Entscheidung des Inhabers zu acht genannten Pflichten, sein Unterschlüssel und die erste echte Lieferung. | hoch | Linux | Inhaber |
| 7.37 | Eine Prüfung stellt sicher, dass jedes Programm, das ein Dienst oder eine App aufruft, auch im Abbild liegt (N-169: der RAR-Entpacker fehlte). | niedrig | in Arbeit | – |

### 8. Netz und Ton

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 8.3 | Verlorene Pakete werden einzeln nachgeschickt (bei 1 % Verlust keine Aussetzer mehr), und ein Gegenüber ohne Strom fällt auf, wenn das Programm es wünscht (Keep-Alive, Zeitgrenze). Es fehlt die Messung am Gerät über WLAN und schnelles Kabel (`netz-geraet.sh tempo`). | niedrig | QEMU | Gerät |
| 8.4 | Klingeln, Musik und Gespräche laufen über einen Tondienst, der das Echo nach der wirklichen Lage des Tons herausrechnet, auch in Sprechpausen. Es fehlt ein Rechner mit Lautsprecher und Mikrofon in einem echten Raum. | niedrig | Linux | Hardware |
| 8.5 | Ein voller VPN-Tunnel trägt am Gerät, und nichts geht an ihm vorbei, auch wenn der Dienst abstürzt oder die Gegenstelle ausfällt (Gegenstelle auf dem Gerät selbst). Die Anmeldung am Kabel (802.1X) ist gebaut; dafür fehlt ein Anschluss. | niedrig | Gerät | Hardware |

### 9. Dateien

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 9.2b | Die Frage „Welche Datei?“ geht auch in der Handy-Oberfläche: Der Rahmen nennt die App, Suche, Orte und „Neuer Ordner“ sind erreichbar, „Abbrechen“ und „Auswählen“ stehen unten. Für den Gerätelauf fehlt ein Handy mit Ultar. | mittel | Linux | Hardware |
| 9.6a | Verschlüsselte Partitionen eines anderen Systems auf eingebauten Platten lassen sich mit ihrem Kennwort öffnen, nur lesend. Am Gerät fehlt der Lauf mit so einer Partition; eine SD-Karte braucht einen Leser. | niedrig | QEMU | Gerät |
| 9.6d | Linux-, Windows- und Android-Programme fragen über das Dateifenster des Systems, auch mehrere Dateien und jede Größe; sie sehen nur, was die Person wählt. Am Gerät zeigte ein Programm am 26.12. noch sein eigenes, leeres Fenster, und nach „Abbrechen“ hing es; beides ist behoben. Es fehlt der Durchgang am Gerät mit dem nächsten Paket. | niedrig | QEMU | Gerät |
| 9.9a | „Sicher löschen“ für ganze Platten: Die Platte löscht sich selbst, vernichtet ihren Schlüssel oder wird überschrieben; nie die Startplatte oder eine mit deinen Daten. Zwei der Wege (NVMe Sanitize, ATA Secure Erase) lassen sich nur an einer echten Platte prüfen, die dabei leer wird. | niedrig | QEMU | Hardware |
| 9.9b | Ein Stick lässt sich mit Kennwort verschlüsseln, fragt beim Einstecken danach und geht auch unter Linux auf; beim Formatieren wird der alte Schlüssel vernichtet. Am Gerät fehlt ein Stick, der dafür leer werden darf. | niedrig | QEMU | Gerät |
| 9.9d | Ein Stick oder eine Karte lässt sich im Fenster „Datenträger“ auswerfen und neu formatieren (FAT32, exFAT, ext4), auf Wunsch vollständig gelöscht. Auswerfen ist am Gerät gesehen; Formatieren dort fehlt noch (`sh geraet-stick.sh`, braucht einen Stick mit der Datei ultar-probestick). | niedrig | Gerät | Gerät |
| 9.10d | Sticks und Karten werden im Betrieb ein- und ausgehängt, auch solche, die schon beim Einschalten steckten (die mit einfacher Einteilung blieben bisher unsichtbar). Am Gerät fehlt das Abziehen im Betrieb (`sh geraet-stick.sh . ziehen`). | niedrig | Gerät | Gerät |
| 9.13 | Partitionen anlegen, vergrößern (mit den Dateien darauf), umbenennen und löschen, auch verschlüsselt. Am Gerät fehlt eine zweite Platte oder ein Stick, der dafür leer werden darf. | niedrig | QEMU | Gerät |
| 9.21 | „Kopplung aufheben“ beendet auch die Freigaben an dieses Gerät; bisher galten sie nach einem neuen Koppeln still weiter. | niedrig | in Arbeit | – |
| 9.22 | Ein großer Stick ist schneller formatiert: FAT32 wird in großen Stücken geschrieben (274 statt 6485 Schreibbefehle). | niedrig | in Arbeit | – |

### 10. Konto

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 10.2 | Portal und Konto-Server müssen in der neuen Fassung ausgerollt werden (Skript konto-portal.sh liegt bereit). | niedrig | gebaut | Inhaber |
| 10.3 | Preise für VPN, Anrufe und Helfer-Schlüssel legst du fest. | niedrig | gebaut | Inhaber |

### 11. Apps

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 11.11 | Vibration beim Klingeln ist gebaut; es fehlt ein Gerät mit Motor. | niedrig | Linux | Hardware |
| 11.15 | Die Wahl der SIM-Karte braucht ein Gerät mit zwei SIM-Karten; alles andere an der Handy-Hülle ist gebaut. | niedrig | Linux | Hardware |
| 11.18 | Alle System-Apps starten und arbeiten auf dem Ultar-Kern, der Download im Browser ist mit dem echten WebKit geprüft. „Fernansicht“ läuft zwischen zwei Maschinen: koppeln, ablehnen, sehen, bedienen, beenden, auch wenn der Betrachter abstürzt. Es fehlt ein zweites echtes Gerät. | hoch | QEMU | Hardware |
| 11.20 | Drucken geht aus Editor, Dokument, Tabelle, Bildern und PDF: Exemplare, Seitenauswahl, beidseitig, Farbe, verschlüsselt mit gemerktem Schlüssel. Es fehlt ein echter Drucker. | niedrig | Linux | Hardware |
| 11.21 | Der Helfer programmiert Apps; ihre Tests laufen in einer eigenen Zelle ohne Dateien, Netz und Rechte. Der Ablauf dafür (kleine App bauen, einbauen, starten, entfernen) ist fertig; er braucht die Code-Werkstatt aus dem Store. | niedrig | QEMU | Gerät |
| 11.28 | Im Kennwortfeld führt die Tabulatortaste gleich zum nächsten Feld; Getipptes landet nicht mehr unsichtbar im falschen. | niedrig | in Arbeit | – |
| 11.29 | Ein Blatt der Leiste war mit vielen Mitteilungen höher als der Bildschirm, wurde gestaucht, und Klicks gingen daneben (N-171). Jetzt rollt es, und der Bildaufbau staucht nichts mehr. | niedrig | in Arbeit | – |

## Fragen und Aufgaben für den Inhaber

| Nr | Art | Was |
|---|---|---|
| B3 | Aufgabe | Installation in VMware Workstation am PC durchklicken und melden |
| B4 | Frage | Dürfen alte WLAN-Testreste auf dem Baurechner gelöscht werden? |
| B5 | Aufgabe | Hardware anschließen: USB4-Dock, zweiter Bildschirm, Netzadapter, 10-GbE-Gegenstelle, SD-Karte |
| B6 | Aufgabe | Arabische Texte gegenlesen |
| B8 | Frage | H.265 aufnehmen? Dafür ist eine Patentlizenz nötig |
| B14 | Frage | Medienleiste im Arabischen spiegeln? |
| B15 | Frage | Weitere Tonstufen ausarbeiten oder streichen? |
| B16 | Aufgabe | Schlüssel eines Cloud-Anbieters für 5.8 |
| B20 | Frage | Update-Manifeste über einen Dienst mit eigener Rolle signieren? |
| B21 | Frage | Gebaute Maße der Gerätekarten freigeben? |
| B22 | Frage | Welche Punkte aus 7.9 müssen vor dem Betrieb fertig sein? |
| B25 | Frage | Nachbau von Apps: erstes Ziel und rechtliche Freigabe |
| B26 | Frage | Nachbau von Apps: Abnahmegrenze und Zeitrahmen |
| B27 | Frage | Nachbau von Apps: Analyse nur auf eigenen Servern? |
| B30 | Aufgabe | Vertrauliche Meldungen in GitHub einschalten; `security.txt` vor dem 30.06.2027 erneuern |
| B31 | Aufgabe | Rest der Lieferung über GitHub: Zertifikat `sb-db` auf Geräten eintragen, alten Weg abbauen |
| B32 | Aufgabe | Zweite Person, `enforce_admins`, Pflicht-Review, Dependabot-Warnungen, Beleg für den Schutz der Signierumgebung, keine Prüfläufe auf dem Signierrechner |
| B33 | Aufgabe | Unabhängige Prüfung beauftragen |
| B35 | Aufgabe | Die nächste Ausgabe aus `main` ausliefern und dem Helfer ein Modellpaket für Kunden beilegen: Drei Aussagen der Webseite stimmen erst damit |
| B36 | Frage | Welche der seit dem 24.12.2026 gebauten Zusatzfunktionen sagt Release 1 zu (Android 3.22, Zugangspunkt 8.1, Verbund-Anrufe 6.8, Übergabe 6.12 und weitere)? |
| B37 | Aufgabe | In der Git-Geschichte steht ein Kennwort aus einem WLAN-Prüffall (N-148). War es das eines echten Netzes, dort ändern |
| B38 | Aufgabe | Zwölf Tafeln ansehen und freigeben: sieben neue des Browsers, zwei geänderte (Datensicherung einrichten, Leistung in Aufgaben) und drei ohne Urteil; die anderen 146 sind am 25.12.2026 freigegeben |

## Umfang von Release 1

Die 42 Punkte, die am 24.12.2026 als „außerhalb des vorgeschlagenen Umfangs“ galten, sind gebaut oder in der Tabelle „Nach 1.0“.
Was Release 1 davon zusagt, entscheidet der Inhaber (B36).

### Nach 1.0 oder zurückgestellt

| Nr | Was |
|---|---|
| 1.11 | Die Prüfungen eines Zugs laufen jetzt nebeneinander, jeder Bau entsteht einmal je Rechner, kurze Jobs haben einen eigenen Platz, und ein roter Lauf nennt gleich alle Fehler. Der erste Lauf dieser Art dauerte auf leeren, stark belasteten Rechnern 79 Minuten (vorher 77 bis 90); es fehlt die Messung an einem gewöhnlichen Zug (erwartet rund 44 Minuten). |
| 4.2c | Musik und Gespräche über Bluetooth-Kopfhörer kommen nach 1.0; Ultar zeigt solange „kein Ton“ an. |
| 4.3n | Senden mit 802.11ax (80 und 160 MHz) und A-MSDU im A-MPDU (bisher Teil von 4.3e) kommen nach 1.0: Die Karte braucht dafür Befehle, die mit ihr noch niemand aufgezeichnet hat, und geratene lassen ihre Firmware abstürzen. Weg: am G1 unter Ubuntu eine Verbindung mit 802.11ax mitschreiben, dann bauen. |
| 4.18 | Telefonieren über das Samsung-Modem (A30) ist eingefroren; geprüft ist es nur mit einem nachgebildeten Modem. |
| 7.10b | Zurückgestellt: der Bildstrom der Kamera reicht so für 30 Bilder je Sekunde ohne Verlust. |
| 7.28 | Kein Test bleibt mehr ohne Lauf, und zu jedem Tor gibt es einen eingebauten Fehler, der es rot machen muss. Es fehlen 20 grüne Läufe hintereinander, 14 grüne Nächte und der erste Wochenlauf der eingebauten Fehler. |
| 9.6b | Netzlaufwerke kommen nach Version 1.0. Den Anfang macht SFTP (Ordner auf einem Server), weil der Teil dafür im System schon da ist; Windows-Freigaben und Nextcloud folgen. |

## Große Vorhaben nach Release 1

Akku und Thermik (ACPI-AML), Bereitschaft und tiefe Ruhezustände, TPM-Treiber und Attestierung im Kern, ARM64, Videodekodierung auf
der Grafikeinheit, ladbare Kernmodule, Nachbau von Apps mit Dauerlauf.

## Erledigt

Neu Erledigtes kommt mit Datum und Beleg hierher; beim nächsten Release wandert die Liste ins Archiv. Alles bis zum 24.12.2026 steht
im [Archiv](archiv/OFFEN-PLAN.md), Abschnitt „Erledigt“.

| Nr | Was | Beleg |
|---|---|---|
| DOKU-2 | Dokumentation neu aufgebaut, Früheres im Archiv | 24.12.2026, `tools/doku-check.py` ohne Befund |
| WEB-12 | Webseite: Texte aller Produktseiten neu in Arabisch, Englisch und Deutsch, Film auf der Startseite | 25.12.2026, ausgerollt; geprüft in Chromium 156 (Windows), nicht in Safari, Firefox und auf einem Handy ([Archiv](archiv/STAND.md), 1.1q) |
| 11.25 | „Im Ordner zeigen“ im Browser öffnet Dateien mit der ausgewählten Datei | Linux, 24.12.2026 (4c696cd3c, `apps/ultar-files/tests/show.rs`) |
| 1.1b | Der Prüflauf mit kleinem USB-Bildschirm war wochenlang wacklig; Ursache war ein spät antwortender Dienst. Seit dem 23.12. in jedem Lauf grün. | QEMU, CI (Tor usb-xga), 23.–25.12.2026 |
| 1.2a | Der Hänger bei der Geräteerkennung ist weg: über 45 Starts am G1 ohne einen einzigen. | Gerät, 20.–25.12.2026 |
| 1.2b | Dienste schlafen und wachen auf; Helfer-Blatt, Themen und Ton gehen, ebenso zwei Netze zugleich und die Kamera-App. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Abläufe „kamera“ und „wlan“ (Prüfgerät als Kamera und Zugangspunkt); Gerät, 24./25.12.2026 |
| 1.3 | Kontakte: anlegen, ändern, entfernen; nach dem Neustart noch da, je Person getrennt. | Gerät, 24.12.2026 |
| 1.5 | Der Bildschirmleser liest Fenster, Felder, Listen, Fragen und den Sperrbildschirm vor und spricht Arabisch, Deutsch und Englisch; er wird in den Einstellungen, in der Einrichtung und mit Super+Alt+S geschaltet. Emoji sind farbig, auch in Webseiten. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“ (gemessen, nicht gehört: er spricht und schweigt danach); QEMU/KVM 25.12.2026 (Tor APPS-FUNKTION „ton leser“: gesprochen, danach still); Linux 25.12.2026 (30a05da3c, 04997ccaa, a7a3d013b); Linux mit echtem WebKit 25.12.2026 (Emoji 6 von 6 in Farbe, 715873cc0) |
| 1.6 | Mehrere Personen an einem Gerät: jede hat eigene Dateien, App-Daten, Einstellungen, Mitteilungen und Kontakte. Wechseln, Abmelden, eine zweite Person anlegen und ihr Konto mit „Dateien behalten“ entfernen gehen, auch nachdem sie Ultar Office benutzt hat. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „personen“ 1.6a, 1.6b; Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „personen“ (Befund 1.6b); Gerät G1 25.12.2026 (91c1bbad3: anlegen, wechseln, abmelden, getrennte Dateien); QEMU 25.12.2026 (Tore PERSONEN, LAUNCHER, HELFER); Linux 25.12.2026 |
| 1.8 | Kontakte in der Telefon-App am echten Bildschirm: Liste, Karte, Ändern, Entfernen. | Gerät, 24.12.2026 |
| 1.9 | Angeheftete Apps, Anordnung am Handy und der Bildschirmleser sind gebaut; große Schrift, hoher Kontrast und weniger Bewegung wirken sofort in jedem Fenster, am Handy auch in der Hülle. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“; Handy: Linux 25.12.2026 (8149fa729, a7a3d013b, d16391c8f, 1c23eef3c); QEMU/KVM 25.12.2026 („ton leser“) |
| 2.1a | Der App-Satz ist veröffentlicht: 18 Apps liegen im öffentlichen Store, Unterschrift und Prüfsummen stimmen, alle ließen sich laden. | Linux gegen den echten Store-Server, 25.12.2026 (tools/release/live-check.sh) |
| 2.4 | Auch sehr große Pakete lassen sich einbauen: der Starter liest sie stückweise und braucht dabei höchstens 47 von 64 MiB, gleich wie groß das Paket ist. | Gerät, 25.12.2026 (geraet-paket.sh: Ultar Office 98 MiB, FERTIG); QEMU 80 und 160 MiB (Tor LAUNCHER) |
| 2.5c | Der Browser zeigt normale Webseiten mit Text und Bildern (WebKit), auch unsere eigene Seite. | Gerät, 24.12.2026 |
| 2.7 | Ist eine App schon offen, geht die nächste Datei trotzdem auf: PDF, Bilder, Dokument, Tabelle, Dateien, Editor, Terminal und Medien öffnen ein weiteres Fenster, Browser und Einstellungen nehmen die Adresse in das offene. Ein neuer Schlüssel eines Herausgebers gilt nur, wenn der alte ihn übergibt. | QEMU/KVM 25.12.2026, Tor APPS-FUNKTION Teil zweites „ALLES OK (5)“, f9b6e2554; Schlüsselwechsel Linux 24.12.2026, „Entscheidung der Sitzung, änderbar“ (E-09) |
| 2.10b | Einfügen in Webseiten behält die Zeilen, auch in bearbeitbaren Seitenteilen; Kopieren, Auswahllisten, Fragen einer Seite, mehrere Dateien und der Rechtsklick gehen. Eine Adresse im Heimnetz und eine Seite, die nicht antwortet, sagen das jetzt, statt leer zu bleiben. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“ (Probeseite 8 von 8); Linux mit echtem WebKit 25.12.2026 (8149fa729, 78566685f: WPE-PAGE und WPE-NOT-OPENED OK); VM mit dem echten Paket 25.12.2026 (Probeseite 8 von 8) |
| 2.13 | Der Store zeigt die Fassungen einer App, geht nach Rückfrage auf die vorige zurück und bietet die, von der man zurückging, nicht gleich wieder an. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „store“; Linux, 25.12.2026 (ultar-store versions 7, watch 10, Gegenproben rot; 47cecc359); Karte am Gerät, 24.12.2026 |
| 2.14 | Der Store prüft den Platz vor dem Laden, und die Mitteilung über Updates hat Knöpfe, die wirken. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „store“ (Mitteilung → Aktualisieren); Linux, 21.12.2026 (space_bus, service_update) |
| 2.19 | Windows-Programme zeigen ihr Fenster und lassen sich bedienen: Notepad++, 7-Zip aus seiner .msi und Wines Editor. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ 2.19, 2.19h; größer und kleiner ziehen, schließen, entfernen: QEMU/KVM 25.12.2026 (FOREIGN-FENSTER); QEMU/KVM 25.12.2026, FOREIGN-FENSTER: ALLES OK für Wines Editor (Tor FOREIGN-FENSTER (Windows)), 7-Zip und Notepad++, 6e6ef8cbd |
| 2.20 | Linux-Programme lassen sich in „Dateien“ einbauen, bedienen und in den Einstellungen wieder entfernen. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ 2.19, 2.19h, weg; QEMU/KVM 25.12.2026, Tor APPS-FUNKTION (fremd): ALLES OK (4), und FOREIGN-FENSTER: ALLES OK (mousepad), 6e6ef8cbd |
| 2.21a | Der Store baut am Gerät die Bausteine für Linux-, Windows- und Android-Programme ein und nimmt sie wieder heraus (253, 659 und 887 MiB). Geht ein Einbau schief, nennt er den richtigen Grund: beschädigt, kein Platz oder das Gerät konnte nicht schreiben. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ 2.21a, 3.1, ende; Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „fremd“ 2.21a; QEMU/KVM 26.12.2026, Tor AUSPACKEN, 2442e12fc |
| 2.22 | Windows-Programme, die eine feste Adresse über 4 GiB verlangen, starten. | QEMU/KVM 25.12.2026, Tor WINE-KERN, 1952026e1 |
| 2.24 | Das Zeitfenster für automatische Updates gilt in der Ortszeit des Geräts, auch über die Zeitumstellung; unter Einstellungen › Aktualisierungen steht die Zeitzone dabei. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „ober“ 2.24; Linux und QEMU/KVM 25.12.2026, fb347a625 |
| 2.25 | Bei einem ungültigen Zertifikat sagt der Browser den Grund und führt zurück; einen Weg daran vorbei gibt es mit Absicht nicht. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „browser“ (fünf Gründe); Linux 25.12.2026 mit echtem WebKit (web-check.sh: fünf Gründe, keine Anfrage kam an), 240013a08 |
| 2.26 | Fehlt einem Formular etwas, sagt es das Fenster in der Sprache der Person. „Choose File“ und andere Vorgaben bleiben Englisch, weil Seiten sonst die Sprache erführen. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „browser“; Linux 25.12.2026 mit echtem WebKit (24 Formulare), 240013a08 |
| 2.27 | Ein Gerät im Heimnetz, das nur eine verschlüsselte Verbindung zugleich annimmt, öffnet sich ohne Hängen, und auf einer behaltenen Verbindung geht jede Anfrage in der richtigen Form hinaus. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „browser“ (heimnetz, immer); Linux 25.12.2026, 9dde61ed1, ecb6a60b3; am G1 (Paket 4c2f39bb1) schickte der Browser im zweiten Tab die Adresse in der Form für Proxys |
| 3.1 | Eine fremde Android-App (ein kleines Spiel mit Bildern) lässt sich einbauen, öffnen, bedienen und entfernen. Der Baustein dafür kommt aus dem Store (887 MiB). | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ 3.1, 3.1a–c; QEMU/KVM 26.12.2026, FOREIGN-FENSTER: ALLES OK (Gravity Defied, bei 3 und 6 GiB Speicher), c7ae065c4 |
| 3.2 | Apps ohne Fenster können schlafen, bis jemand sie öffnet, eine Nachricht kommt oder ihr Wecker klingelt; „Einstellungen › Apps“ nennt Apps, die zu oft aufwachen. Ab Werk bleibt das aus, weil es am G1 nur 0,1 von 16 Watt spart; für Geräte mit Akku steht der Schalter bereit. | Gerät 25.12.2026 (geraet-schlaf.sh: FERTIG, 16 089 mW wach, 15 981 mW im Schlaf); Entscheidung der Sitzung vom 25.12.2026, änderbar |
| 3.6 | Acht Dienste (Updates, Bildschirmaufnahme, Medien, Verbund, Bluetooth, Laufwerke, Systemdialog, Aufgaben) schlafen, wenn niemand sie braucht, und sind beim nächsten Klick wieder da. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: geraet-dienste.sh; Linux 25.12.2026 (tools/wake-e2e mit echtem ultar-init, Gegenprobe 6 von 8 rot); QEMU/KVM 25.12.2026 (dienste-e2e.sh: Bluetooth, Medien, Aufgaben und Laufwerke schlafen auf dem Ultar-Kern und antworten nach dem Wecken; 02d958d48 auf server1 3 von 3, be333a95f auf dem G1 4 von 4; Gegenprobe ohne Ruhezeit rot) |
| 3.7b | Die ausgelieferte Fassung hat keine Kern-Konsole; geprüft wird mit einem eigenen Testkern, der eine hat. | QEMU, CI (Tor KONSOLE-ZU) |
| 3.8 | Rechenarbeit verteilt sich auf mehrere Prozessorkerne: die KI schreibt mit 8 Fäden 3,3-mal so schnell wie mit einem, und der Dienst wählt die Zahl selbst. | Gerät 25.12.2026 (geraet-faeden.sh: FERTIG, 2,0 bis 6,7 Token/s; mehrkern ALLES OK) |
| 3.9 | Große Dateien lassen sich an jeder Stelle ändern, kürzen und mit Lücken schreiben, auch auf älteren Platten (ext2, ext3); jede Prüfung des Dateisystems danach ist sauber. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Phase „geraet“; QEMU/KVM 25.12.2026 (ext4-gross.sh bb7ee916f; fdtest datei, zelltest; stromausfall 60 Zustände ohne Befund, d9db39110) |
| 3.10 | Im Ruhezustand wecken sich die Dienste nur noch 138-mal je Sekunde (Ziel 150). | Gerät, 25.12.2026 |
| 3.11 | Die Prozessorkerne wecken sich im Ruhezustand 161-mal je Sekunde statt 12 000- bis 16 000-mal. | Gerät, 24.12.2026 |
| 3.12 | Zwanzig Abfragen einer Datei brauchen keinen Plattenzugriff mehr (vorher 33 je Abfrage). | Gerät, 24.12.2026 |
| 3.13 | Verweise im gemeinsamen Ordner /tmp bleiben verboten, im eigenen /tmp einer App gehen sie. | Gerät, 25.12.2026 |
| 3.16 | 32-Bit-Windows-Programme laufen; am Gerät baute sich so Notepad++ ein. Programme starten andere sofort statt nach langem Kopieren (500 MB: 1 ms statt 327 ms), und ab 4 GB Speicher gibt es 1,2 GB Platz am Stück. Mehr für ein einzelnes 32-Bit-Programm kommt nach 1.0. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ 2.19 (Einbauprogramm von Notepad++, PE32); QEMU/KVM 25.12.2026 (fork-kopie.sh, fremd-kern.sh, wine-kern.sh; 5723325e2); Gerät 25.12.2026 (fremdtest ALLES OK) |
| 3.17 | Das Sprachmodell rechnet auf dem Prozessor doppelt so schnell (14 statt 7 Token je Sekunde), weil der schnelle Bau von selbst gewählt wird. | Gerät, 24./25.12.2026 |
| 3.20 | Treiber lassen sich im laufenden Betrieb abmelden und wieder anmelden, auch für KI-Einheit, WLAN und USB4; Steckkarten dürfen im Betrieb kommen und gehen. | Gerät (G1) 26.12.2026, Paket 4c2f39bb1: geraet-abmelden.sh (KI-Einheit, USB4, WLAN je zehn Runden, Speicher danach gleich); Karten stecken: QEMU/KVM 25.12.2026 (pci-hotplug.sh); QEMU/KVM 25.12.2026 (pci-hotplug.sh, treiber-abbau.sh ALLES OK, 10cbab7d7); Intel, WLAN, USB4, NPU nur gegen nachgebaute Register (Linux 24.12.2026) |
| 3.21 | Ältere Linux-Programme (X11) zeigen ihr Fenster und lassen sich bedienen. Inhalte lassen sich zwischen Fenstern ziehen, die Zwischenablage kann Text, HTML und Bilder. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ 2.19 (x11editor); Ziehen und Zwischenablage: Linux 24.12.2026; QEMU/KVM 25.12.2026, FOREIGN-FENSTER: ALLES OK (x11editor), 6e6ef8cbd; Linux 24.12.2026, Tore LINUX-GTK4, LINUX-QT6, WINE-WAYLAND |
| 3.22 | Android-Apps bekommen auf Rechnern ab 4 GB einen großen Speicher (256 MB); auf kleineren sagt Ultar vorher und nach einem Speicherende, woran es liegt. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ 3.1c (eine fremde App läuft und lässt sich bedienen; die Größe selbst: QEMU); QEMU 23.12.2026 (android-art); Linux 24.12.2026 (ultar-foreign android_memory, Gegenproben rot; 42ab7b6f8) |
| 3.27 | Jeder Prozess zeigt seinen wahren Besitzer, und jede Platte hat eine eigene Nummer; „df“ findet so den richtigen Ort. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: geraet-kern.sh; QEMU 23.12.2026 (rechtetest, rechte-ext4.sh); Linux 21.12.2026 (devnum) |
| 3.28 | Der Fehler beim Freigeben von Speicher auf Rechnern mit vielen Kernen ist gefunden und behoben; ein Zähler im Kern bleibt als Prüfung und stand am Gerät auf 0. | Gerät 25.12.2026 (grenztest anteile und listen: keine fehlerhafte Freigabe); QEMU/KVM 24.12.2026 (neun Läufe, 16 Kerne) |
| 3.29 | Der Planer des ersten Prozessors hat einen eigenen Stapel mit Schutzseite, wie die übrigen (N-35). | QEMU/KVM, 25.12.2026 (Tor PANIK-TEST, 31 Prüfungen, eb0fd9d82) |
| 3.30 | Neben einem langsamen Stick liest ein anderer Prozessor Tastatur, Zeiger und Netz weiter; nur bei zwei Prozessoren, von denen einer schreibt, bleibt eine kurze Pause (N-138). | QEMU/KVM 25.12.2026, Tor NEBENHER mit zwei Gegenproben, 1f147a6f4 |
| 3.31 | Beendete Kindprozesse eines Programms, das nicht auf sie wartet, verschwinden sofort aus der Prozessliste (N-141). | QEMU/KVM 25.12.2026, Tor GRUNDLAUF, 1738b12de |
| 3.32 | Speichert ein Teil eines Programms lange, geben die wartenden Teile ihre Prozessoren her (N-137). | QEMU/KVM 25.12.2026, marktest in GRUNDLAUF, NEBENHER, PANIK-TEST, aadee4a8a |
| 3.33 | Der Kern merkt sich Pfade: Nachsehen kostet in großen Ordnern noch ein Drittel, Öffnen ein Sechstel der Zeit. | QEMU/KVM 25.12.2026, server1, 215b40889 (stat 3,2 → 1,2 ms, öffnen 1,8 → 0,3 ms bei 10 000 Namen) |
| 3.34 | Der Kern merkt sich, welche Datei hinter einem Namen steht, und überlässt neue Dateien dem Journal: Eine kleine Datei anlegen, schreiben und schließen kostet 1,8 ms, der Baustein für Linux-Programme ist in 21 statt 48 Sekunden ausgepackt. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „fremd“ zeit, 2.21a; QEMU/KVM 26.12.2026, Tore GROSSDATEI, STROMAUSFALL, GEBRAUCHT, AUSPACKEN, b8e9d8140 |
| 3.35 | Programme aus anderen Systemen können Ordner beobachten (inotify), Rechte abfragen (capget) und Daten ohne Kopie weiterreichen (splice). | QEMU/KVM 25.12.2026, dbc907933, a9f6cca54, 041c44ab3 |
| 3.36 | Was ein Programm gleich nach dem Ende einer Abbildung in eine große Datei schreibt, geht nicht mehr verloren, und gesetzte Dateizeiten bleiben stehen. | QEMU/KVM 25.12.2026, Tore GROSSDATEI und GRUNDLAUF, bc7e216b3 (vorher 735 von 800 Runden mit Verlust) |
| 3.37 | Schreibt der Kern sein eigenes Protokoll auf die Startpartition, kommen alle anderen weiter an ihre Dateien (vorher bis 8 s Warten). | QEMU/KVM 25.12.2026, Tor KONSOLE-ZU, bc7e216b3 |
| 3.38 | Die Schutzseite unter jedem Fadenstapel wirkt auch bei Programmen mit neuer C-Bibliothek; „madvise“ sagt nur noch zu, was der Kern tut. | QEMU/KVM 25.12.2026, Tor PANIK-TEST, 4c2f39bb1 |
| 3.39 | Programme aus dem Linux-Bereich, die eine vorhandene Datei ausdrücklich nicht ersetzen wollen, ersetzen sie nicht mehr. | QEMU/KVM 25.12.2026, 1945bbafe |
| 4.1a | Das Mikrofon lässt sich getrennt vom Lautsprecher wählen und ist nur an, solange jemand aufnimmt; das eines Headsets hört. Das eingebaute des G1 liefert auch unter Ubuntu nur Stille: Es ist defekt oder nicht angeschlossen. | Gerät (G1) 26.12.2026, Paket 2426825d9; Gegenprobe unter Ubuntu 26.12.2026 (3 s, 16 und 48 kHz, jeder Wert null); Gerät (G1) 26.12.2026, Paket 2426825d9: geraet-treiber.sh 4.1a (3002 Übertragungen, nur Nullen); Ablauf „ton“ (Headset); Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ton“ 4.1a (Headset: Pegel da, danach aus); behoben d2d8bd78b; QEMU 25.12.2026 (ton-treiber.sh, pcm-e2e.sh: Aufnahme läuft nur, solange sie offen ist; db52fd16e); Linux 25.12.2026 (ultar-audiod engine_rest_tests); Gerät 24.12.2026 (Auswahl in den Einstellungen) |
| 4.1c | Videos der Kamera-App bekommen Ton, wenn du im Systemdialog Ja sagst. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „kamera“ (Prüfgerät als USB-Kamera); Linux 21.12.2026 (camera_mic_process.rs, video_sound.rs); Gerät 24.12.2026: Kamera-App sagt richtig „keine Kamera“ |
| 4.2a | Bluetooth-Tastaturen und -Mäuse lassen sich koppeln, mit einem Klick trennen und verbinden und kommen nach einem Neustart von selbst wieder. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „bluetooth“ (Prüfgerät ESP32-S3 als Tastatur und Maus); Linux (Prüfungen classic.rs, sim.rs); Gerät 05.12.2026: ein Kopfhörer gekoppelt |
| 4.2b | Der Bluetooth-Dienst schläft in Ruhe wirklich und wacht nur auf, wenn etwas geschieht: 16-mal in der Minute, vorher über 1300-mal. | Gerät (G1) 26.12.2026, Paket 2426825d9: geraet-treiber.sh 4.2b; Gerät (G1) 25.12.2026, Paket 4c2f39bb1: 1324 Weckungen in 60 s vor der Behebung; danach QEMU/KVM bt-e2e.sh, b6cb02849; Gerät 25.12.2026 (23/s, vor e4ddf584e); Linux 21.12.2026 (idle.rs) |
| 4.3b | Der Beitritt zum WLAN klappt jedes Mal: am Gerät 48 von 48 hintereinander, jeder bis zur Adresse, dazu 4 von 4 nur mit WPA3. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „wlan“ (nur mit WPA2 3 von 4: der erste gleich nach dem Umschalten des Prüfgeräts blieb ohne Antwort); Linux (Tests), 03.12.2026, 7f72d44a |
| 4.3e | Zwei Schalter, beide ab Werk aus: Stromsparen fürs WLAN (die Karte schläft zwischen den Baken) und die Regeln des Landes. Beides nimmt die echte Karte an. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: netz-geraet.sh land („Regeln der Firmware OK“) und sparen (20 von 20 Antworten, wach wie schlafend); Linux (Tests an der nachgebildeten Karte, am Netlink-Teil des Kerns und gegen Elemente, die Linux gesendet hat), 25.12.2026, a9e3f38ec, c9b389c2a, 9b6be16ff |
| 4.3f | Die WLAN-Karte kann ein eigenes Netz anbieten: Anmeldung mit WPA2 und WPA3, Gäste getrennt voneinander; ab Werk aus. Am Gerät hat sich ein fremdes Gerät angemeldet und Daten ausgetauscht. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: netz-geraet.sh hotspot, zweimal ALLES OK (Gast: ESP32-S3 mit WPA3); Linux mit wpa_supplicant, G1 unter Ubuntu (ZUGANGSPUNKT-LINUX: ALLES OK, auch Rahmen an alle), 25.12.2026, 27dba7005, ca61b229d |
| 4.3l | Verbindungen von außen kommen auch über WLAN an. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „wlan“ 4.3l (Fernsitzung von außen, Antwort nach 10 ms); Gerät 12.12.2026 (937be42f) |
| 4.3m | Kabel und WLAN zugleich: Das Kabel trägt das Internet, das WLAN bleibt bereit; auch Namen fragt das Gerät am Kabel. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „wlan“ 4.3m; Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „wlan“ 4.3m (Befund), behoben 6b8baffc4; QEMU/KVM (NETZ-ZWEI, KARTEN-E2E), 24.12.2026 |
| 4.3o | Startet ein Zugangspunkt still neu, merkt es das Gerät nach 5 Sekunden und verbindet sich neu; vorher kam rund eine Minute lang nichts durch. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „wlan“ neustart; Gerät (G1) 25.12.2026 (Befund, dreimal rund 60 s); Linux an der nachgebildeten Karte, 7a19d7c52 |
| 4.5a | Der Bildaufbau kann das Kopieren der Grafikeinheit überlassen, und das Bild stimmt. Der Prozessor ist schneller (0,62 statt 0,81 ms je Vollbild), darum bleibt es bei ihm. | Gerät (G1) 26.12.2026, Paket 2426825d9: XEBLIT OK, 60 Runden; Code; Gerät 05.12.2026: der Grafikkern läuft |
| 4.5b | Der KI-Dienst rechnet auf der Grafikeinheit, auch für eine Frage im Helfer. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „ayo“ 4.5b (4311 ms Rechenzeit je Frage, in Ruhe 0); Gerät 24.12.2026 (ultar-llm bench: 23,5 Token/s auf der Grafikeinheit) |
| 4.6 | In virtuellen Maschinen meldet die Grafikkarte sich jetzt von selbst, statt ständig gefragt zu werden, und ein zweiter Bildschirm geht. Das betrifft nur virtuelle Maschinen, ein Gerätetest ist nicht nötig. | QEMU/KVM 25.12.2026 (virtio-gpu.sh ALLES OK, 10cbab7d7) |
| 4.7b | USB-Tastatur und -Maus melden sich selbst, statt abgefragt zu werden; ab Werk an. | Gerät (G1) 26.12.2026, Paket 2426825d9: drei Stunden, 770 000 Unterbrechungen, 909 Berichte, keiner verpasst, auch unter Dauerlast (/proc/ultar/geraet); Gerät 25.12.2026 (Laborkern xhci-irq, 1,13 Mio. Unterbrechungen); QEMU/KVM 25.12.2026 (xhci-kern.sh ALLES OK, 10cbab7d7) |
| 4.7d | Die eingebaute Tonkarte meldet sich selbst, statt abgefragt zu werden. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: geraet-treiber.sh 4.7d; Gerät 05.12.2026: eingerichtet; Linux 21.12.2026 (Leser) |
| 4.8d | Gestrichen: ein eigener Schreibtest der SSD bringt nichts, das Schreiben über das Dateisystem ist belegt. | Entscheidung der Sitzung, änderbar |
| 4.11 | Netzadapter am USB-Anschluss sind für die üblichen Bauarten gebaut und am Rechner geprüft. Einen Gerätetest gibt es nicht, weil kein Adapter da ist; das hast du am 21.12.2026 so entschieden. | Entscheidung des Inhabers vom 21.12.2026; Linux 22.12.2026 (ultar-usbnetz, 28 Prüfungen) |
| 4.15 | Helligkeit externer Bildschirme, Nachtlicht und Farbprofile wirken wirklich; vorher taten die Regler nichts. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „aufgaben“ (echter Monitor); Linux 25.12.2026 (ultar-displayd 73, ultar-compositor 112 Prüfungen); QEMU 25.12.2026 (helligkeit.sh ALLES OK, db52fd16e) |
| 4.16 | Von der Taste bis zum Bild vergehen im Mittel 23 ms (virtuelle Maschine), und stürzt die Sperre ab, ist nie der Schreibtisch zu sehen. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „aufgaben“; QEMU 24.12.2026 (23,4 ms im Mittel) |
| 4.19 | Kameras, die nur unkomprimierte Bilder liefern, gehen jetzt auch im Anruf. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „kamera“ (Prüfgerät als Kamera ohne MJPEG); QEMU 25.12.2026 (kamera-e2e.sh ALLES OK, db52fd16e); Linux 25.12.2026 (ultar-uvc 9, ultar-camerad 28, ultar-usbtreiber 30 Prüfungen) |
| 4.21 | Das Abbild bringt die Firmware für Grafik, WLAN und KI-Einheit mit. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: geraet-treiber.sh 4.21; Gerät 10.12.2026 (GuC 70.53.0 und WLAN laufen) |
| 4.23 | Ein USB-Gerät, das nicht antwortet, hält beim Einstecken niemanden mehr auf (N-139). | QEMU/KVM 25.12.2026, Tore NEBENHER und STICK-WECHSEL mit Gegenprobe, b68e28fe2 |
| 4.24 | Tongeräte stehen in Einstellungen › Ton, in der Schnelleinstellung und beim Helfer mit ihrem eigenen Namen; zwei gleiche tragen eine Nummer, und ein gewähltes Gerät bleibt gewählt, auch an einer anderen Buchse. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „ober“ 4.24; zwei gleiche: QEMU/KVM 25.12.2026; QEMU/KVM 25.12.2026 (USB-TON-E2E, TON-TREIBER, USB-TREIBER), 5dacce212 |
| 5.1a | Der Helfer empfiehlt nur Modelle, die mit seinen Prüffragen gemessen sind: ab 8 GB Ministral 3 (3 Mrd., 18 von 18 richtig), ab 5 GB Qwen3 (1,7 Mrd., 15 von 18), mit Grafikeinheit und ab 40 GB das große; zu schwache Geräte bekommen keins. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Empfehlung am Gerät gelesen; Linux G1, 25.12.2026 (Zahlen je Sprache in docs/technik/helfer.md) |
| 5.1b | Die Antwort des Helfers erscheint Stück für Stück, die ersten Worte nach 1,8 Sekunden. | Gerät, 24.12.2026 |
| 5.1c | Der Modell-Dienst ist im System und läuft. | Gerät, 24.12.2026 |
| 5.1d | Das große Modell rechnet auf der Grafikeinheit mit 23,5 Token je Sekunde. | Gerät, 24.12.2026 |
| 5.1e | Ein Modell, das laut denkt, antwortet bei Helfer-Fragen sofort; das Denken kommt nie als Antwort an. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“; Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt); echtes Modell unter Linux, 25.12.2026 (18e518b06) |
| 5.1f | Die Zusatzpakete stehen nach dem Start bereit, das Modellpaket wird gefunden. | Gerät, 24.12.2026 |
| 5.1g | Das große Modell liest lange Texte auf der Grafikeinheit rund viermal so schnell ein (am Gerät 296 Token je Sekunde) und schreibt 23,5 Token je Sekunde. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: geraet-modell.sh, 296 Token/s bei 1337 Token; Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt), geraet-modell.sh: 1337 Token, 0 Fehler; Schreiben: Gerät G1, 24.12.2026 |
| 5.2b | Text aus einem Bild holen geht überall: „Text scannen“ in Dateien, „Text erkennen“ im PDF-Leser und in der Kamera, „Text“ in Bilder. Gescannte Seiten werden ein PDF, das sich durchsuchen lässt. | Gerät (G1) 26.12.2026, Paket 4c2f39bb1: Ablauf „dateien“ (Foto und eingescannte Seite, alle Zeilen richtig); Linux 25.12.2026 (Tests von ultar-files, ultar-pdf, ultar-camera, ultar-images; tools/ocr-e2e scan.rs mit echten Modellen auf server1, 6948d3c81: Blatt auf dem Tisch → PDF → gesucht und gefunden) |
| 5.3a | Was der Helfer weiß, steht auf vier Ringen: offene Aufgaben, kürzlich gebraucht, kürzlich gemerkt, der Rest. Merken, Nachschlagen und Ringe gehen. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“; Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt) |
| 5.4 | Der Bildschirmrand leuchtet, solange der Helfer arbeitet, die Figur bleibt auch ohne Leiste, am Handy gibt es Blatt und Figur. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“; Handy: Linux 25.12.2026; Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt) (31 von 32 Bildern hell, danach aus); Handy: Linux, 25.12.2026 |
| 5.5a | Der Helfer sucht im Store und öffnet die Seite einer App; installieren tut immer die Person. | Entscheidung der Sitzung, änderbar; Linux |
| 5.5b | Der Helfer kann nach Updates und Treibern gefragt werden; „kein Update“ sagt er nur, wenn vorher nachgesehen wurde. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“; Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt) |
| 5.7 | „Schwärzen“ entfernt Text und Bildpunkte endgültig aus PDF und Bildern, „Als Tabelle kopieren“ hält Zeilen und Spalten, schräge und kopfüber liegende Seiten werden gelesen, Zahlen in arabischen Zeilen bleiben, wie sie dastehen. | Gerät (G1) 26.12.2026, Paket 2426825d9: geraet-text.sh ALLES OK (Tempo und Speicher); Linux 25.12.2026 (Schwärzen am geschriebenen PDF geprüft, 7ea2d2915, b23342874, 00294fef9; tools/ocr-e2e mit echten Modellen auf server1, 6948d3c81: 298 von 300 Zeilen ohne Fehler, nur mit arabischen Ziffern 288 von 300; Gegenprobe mit den alten Quellen 225 und 161, rot) |
| 5.9 | Tabellen ändern über Ultar Office: Der Helfer kennt die richtigen Angaben, prüft vor der Rückfrage und fragt einmal; fehlt das genannte Blatt, sagt er, welche es gibt. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“ (Zelle geschrieben, falsches Blatt abgelehnt); Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt); echtes ibisOffice auf server1, 25.12.2026 (838593442, f272eb694) |
| 5.11 | Der Helfer liest in PDF, Tabelle und Text der eigenen Apps und schreibt mit Rückfrage, auch ans Ende eines Briefs. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“; Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt); Lesen: Gerät G1, 24.12.2026 |
| 5.13 | „Den Assistenten dazu fragen“ im Handbuch öffnet den Helfer mit der Frage, die Antwort kommt aus dem Handbuch. | Gerät, 24.12.2026 |
| 5.14b | Helfer einrichten in Einstellungen, Blatt und Handy: Paket wählen, bestätigen, Fortschritt; das vorhandene Modell bleibt unberührt. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „ayo“ 5.14b (8,5 GB kopiert, geprüft, eingerichtet); Linux 26.12.2026 (Dienst, Seite, Blatt, Handy); Probe: WSL, 25.12.2026 (unterschrieben, geprüft, installiert, Byte für Byte gleich) |
| 5.15 | Für die erste Fassung bekommt der Helfer keine weiteren Rechte. | Entscheidung der Sitzung, änderbar |
| 5.16 | Eigene Webanwendungen prüfen: Einstellungen › Freigaben › Eigene Anwendung prüfen, nur bestätigte eigene Ziele, mit Bericht und Protokoll; der Helfer kann die Prüfung starten. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“; Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt); QEMU 25.12.2026: dienste-e2e ALLES OK, 9 Befunde (18e518b06) |
| 6.1a | Mehrfaches Speichern über den Starter geht wieder: Der Fehler lag im Kern und ist behoben. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Phase „geraet“; QEMU/KVM, 25.12.2026 (Tor GERAET-VERBUND, 625a10f5b) |
| 6.1b | Die Prüfungen mit Verweisen auf Dateien sind grün. Verweise legt nur eine abgeschottete App an, das ist eine gewollte Schutzregel. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Phase „geraet“; QEMU/KVM, 25.12.2026 (Tor GERAET-VERBUND, 625a10f5b) |
| 6.1c | Starter und Verbund arbeiten als echte Dienste zusammen, auch wenn einer dazwischen abstürzt. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Phase „geraet“, Ablauf „verbund“; QEMU/KVM, 25.12.2026 (Tor GERAET-VERBUND, 625a10f5b) |
| 6.1d | „Senden an“ ein gekoppeltes Gerät geht in beide Richtungen: die Datei kommt byte-gleich an, und wer ablehnt, bekommt nichts. Vom Schreibtisch und an Laufwerke geht es auch. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (0515f0fa4), 25.12.2026 (Ablauf zweigeraete); Schreibtisch und Laufwerke Linux, 23.12.2026 (ultar-files tests/send.rs) |
| 6.3c | Die Einstellungen sagen, ob der Weg über das Internet steht und warum ein Gerät abgewiesen wurde. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „verbund“ mit Gegenstelle; Linux, 21.12.2026 (ultar-settings tests/mesh_reason.rs); QEMU/KVM, 25.12.2026 (Gegenstelle) |
| 6.3d | Hebt jemand die Kopplung auf, sagt das andere Gerät „Abgewiesen“ mit dem Grund, zeigt keinen Ordner mehr und lässt sich mit einem neuen Code wieder koppeln. Die Kopplung hängt am Schlüssel des Geräts. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (0515f0fa4), 25.12.2026 (Ablauf zweigeraete); Bindung an den Schlüssel Linux, 25.12.2026 (tests/binding.rs, binding_fresh.rs) |
| 6.3e | Der alte erste Verbund ist vollständig entfernt: Dienst, Kernteil, Ports und Oberfläche. | Linux/QEMU, 24.12.2026 (9abbb1357) |
| 6.4 | „Dort weitermachen“ nimmt die Stelle und Ungespeichertes mit: das andere Gerät fragt, nennt es Entwurf und öffnet es in derselben App. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (0515f0fa4), 25.12.2026 (Ablauf zweigeraete) |
| 6.5a | Zwei Rechenaufgaben zugleich gehen; damals störten sich nur die Tests. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Phase „geraet“; QEMU/KVM, 25.12.2026 (Tor GERAET-VERBUND, 625a10f5b) |
| 6.5b | Eine Rechenaufgabe eines gekoppelten Geräts läuft in einer echten, abgeschotteten Zelle. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Phase „geraet“; QEMU/KVM, 25.12.2026 (Tor GERAET-VERBUND, 625a10f5b) |
| 6.5c | Rechenleistung an andere Geräte verleihen bleibt ab Werk aus. | Entscheidung der Sitzung, änderbar |
| 6.6 | Ein Abbild ganz ohne Verbund lässt sich bauen, startet und wird jede Nacht geprüft. | QEMU, 25.12.2026 (Tor ABBILD-OHNE-VERBUND, 315277ac2) |
| 6.7 | Zwischen zwei Installationen geht es: fragen, zusehen, tippen, beenden, nur ein Fenster zeigen; wer zusieht, steht oben im Bild. | Tafeln vom Inhaber freigegeben (25.12.2026); QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (f4ae4f40f), 25.12.2026 (Ablauf zweigeraete) |
| 6.10 | Kopiertes erscheint auf dem anderen Gerät, nennt seine Herkunft und verschwindet nach zwei Minuten. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (f4ae4f40f), 25.12.2026 (Ablauf zweigeraete) |
| 6.12 | Die Tafeln der Übergabe zeigen genau das, was gebaut ist. | Linux, 24.12.2026 (Konformanztests 4 + 3; Entscheidung der Sitzung, änderbar) |
| 7.1a | Der ausgelieferte Kern enthält keine Konsole; der Bau bricht ab, wenn doch. | QEMU, CI |
| 7.3a | Das System startet nur mit geprüfter, unterschriebener Systempartition. | Gerät, 24./25.12.2026; Entscheidung, änderbar |
| 7.3d | Ältere Fassungen starten nicht mehr: die Untergrenze steht im Sicherheitschip. | Gerät, 24.12.2026 |
| 7.6a | Freigaben › Entwicklerzugang zeigt die Schlüssel, fügt sie hinzu und entfernt sie, je mit Verwalterfrage. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“ (das Prüfmuster war zu eng, berichtigt mit 8b6a8f39d); Linux 24.12.2026 (a5b436e1b, 8f405c028) |
| 7.10a | „Immer erlauben“ für die Kamera lässt sich in den Einstellungen geben und zurücknehmen. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Abläufe „ober“ und „kamera“; Linux, 23.12.2026 |
| 7.12 | Jedes Gerät im Rechner kommt nur an seinen eigenen Speicher: 31 getrennte Bereiche, kein einziger Verstoß. | Gerät, 25.12.2026 |
| 7.13 | Jeder Dienst und jede App darf nur die Systemaufrufe benutzen, die sie braucht; verbotene werden gezählt. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: abgelesen; QEMU/KVM 21.12.2026 (filtertest, launcher-e2e, foreign-e2e); CI 25.12.2026 (KONSOLE-ZU, FILTERTEST) |
| 7.14 | Der Schutz gegen Meltdown schaltet sich je Prozessor selbst ein und prüft sich (am Beelink „nicht nötig“). | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: abgelesen; QEMU/KVM 24.12.2026 auf zwei Intel-Prozessoren (cpu-schutz-kvm.sh) |
| 7.15 | Grenzen je Programm (offene Dateien, Speicher, Stapel, Dateigröße, Rechenzeit, Vorrang) gelten; was der Kern nicht kennt, ist im Fachdokument genannt. | Gerät 25.12.2026 (schutztest ALLES OK, 91c1bbad3); QEMU/KVM 21.12.2026 (mehrkern.sh) |
| 7.22 | Der Angriffsvergleich mit Ubuntu ist gemessen, jetzt auch mit Ubuntu Desktop 26.04: Dasselbe angreifende Programm kommt bei Ubuntu Server und Desktop je achtmal durch (fremde Daten lesen, andere Programme beenden, sich in den Autostart schreiben und mehr), aus der Ultar-Store-App nie; ein eingebautes Linux-Programm darf in Ultar nur viele Prozesse starten, bis zur Grenze seiner Zelle. | QEMU/KVM 25.12.2026 (vergleich.sh ultar, ubuntu: CI-Lauf 51788015645; ubuntu-desktop: G1, 9a4eae2ba, VERGLEICH ubuntu-desktop: GEMESSEN) |
| 7.26 | Eine ältere, abgelöste Systemversion lässt sich nicht mehr starten: die Untergrenze steht im Sicherheitsbaustein des Beelink (Intel PTT) und wurde dort nach der Installation richtig gelesen (Version 9018). | Gerät 25.12.2026 (tpmnv.py --geraet: ALLES OK, INTC, 9018); QEMU 24.12.2026 (22 Abbrüche) |
| 7.27 | Stürzt ein Treiber ab, hängt er oder greift er auf fremden Speicher zu, wird er beendet und neu gestartet; das ist für zwölf Treiberarten durchgespielt, auch mit falsch zugeteiltem Speicherbereich. | QEMU/KVM 25.12.2026 (treiber-recovery.sh ALLES OK, 10cbab7d7); QEMU/KVM Nacht 24./25.12.2026 (zwölf Klassen, Gegenprobe rot; 62c7caf97) |
| 7.33 | Jeder Dienst hat seine Netzsperre, eingehende Prüfsummen werden geprüft, der Browser läuft mit den neuen Antworten des Kerns am Gerät (Seiten, Bilder). | Gerät 24.12.2026 (Browser lädt zwei Seiten); QEMU/KVM 23.12.2026 |
| 7.35 | Alle Befunde der Sitzung vom 23.12. sind behoben; Schreibtempo und 30 Minuten Dauerlast am Gerät ohne Fehler. | Gerät (G1) 26.12.2026, Paket 2426825d9: GERAET-PLATTE ALLES OK (519 und 700 MiB/s); QEMU/KVM 25.12.2026 (stromausfall, dauerlast, messtest); Linux 25.12.2026 (home_heights, 1c32d1441) |
| 7.36 | Kern, Lader und Treiber werden in der CI mit Clippy geprüft, in 36 Bauarten; keine Meldung mehr. | Linux 26.12.2026 (server1, WSL), 36 Läufe ohne Befund |
| 8.1 | Internet teilen geht über ein zweites Kabel und über WLAN: Am Gerät bekam ein Gast eine Adresse, holte eine Seite aus dem Internet und kam weder ins eigene Netz noch auf das Gerät. Über WLAN ist es ab Werk aus. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „wlan“ 8.1 (Gast: ESP32-S3); das zweite Kabel QEMU/KVM; QEMU/KVM (HOTSPOT-E2E, 60 Prüfungen und Dienstteil), 25.12.2026, c2bb3f2cb, 6a5d56656; erneut grün auf 269eea86e, 25.12.2026 |
| 8.2a | Der Dienst misst, wie schnell jedes Netz wirklich ist, und führt mehrere WLAN-Karten. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „wlan“ 4.3m; QEMU/KVM 24.12.2026, f003d683c; Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „wlan“ 4.3m; QEMU/KVM, 24.12.2026, f003d683c |
| 8.2b | Rolle, Kosten, Vertrauen und Namen je Netz und die Netze je App wirken: Eine Regel lenkte am Gerät das Internet vom Kabel ins WLAN und zurück. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „wlan“ 8.2b; QEMU/KVM (KARTEN-E2E, REGELN-E2E), 25.12.2026, 0fb226d0b, 5f08c74a5; erneut grün auf 269eea86e, 25.12.2026 |
| 8.2c | Ton je App und ein eigenes Gerät für Gespräche lassen sich wählen; die Musik wandert ins Headset und zurück, ohne auszusetzen. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „ton“ 8.2c, N-166; Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ton“ (Prüfgerät als Headset); Linux (Tests), 24.12.2026, e0aeab2d2 |
| 8.6 | Der Browser behandelt öffentliche IPv6-Adressen von Geräten im eigenen Netz wie das Heimnetz (N-140); IPv6 ist ab Werk aus. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „browser“ ipv6-tunnel; Linux 25.12.2026, ebc5de906; der Angriff ist in QEMU nachgestellt |
| 8.7 | Wechselt das Gerät das Netz, findet auch eine schon laufende App weiter Namen (N-164). | Linux 25.12.2026 mit echten Zellen, QEMU/KVM ZELL-BIND, 2152a103d |
| 9.1 | Die Einstellungen öffnen „Dateien“ als Auswahlfenster für Ordner. | Gerät (G1) 26.12.2026, Paket 4c2f39bb1: Ablauf „dateien“; QEMU, 23.12.2026 (Tor APPS-FUNKTION) |
| 9.2a | Apps bekommen nur die Dateien, die die Person im Auswahlfenster wählt; auch „Speichern unter“ geht darüber. | Gerät (G1) 26.12.2026, Paket 4c2f39bb1: Ablauf „dateien“; QEMU, 23.12.2026 (Tor APPS-FUNKTION) |
| 9.2d | Jede App, die es anmeldet und ein Fenster zeigt, darf nach einer Datei fragen und bekommt nur die gewählte. Ultar Office öffnet und speichert über das Dateifenster des Systems. | Gerät (G1) 26.12.2026, Paket 4c2f39bb1: Ablauf „dateien“ (Öffnen und Speichern unter in Ultar Office); Linux 24.12.2026 (4c696cd3c, 69be20846, c0216e198; Store-App als eigener Prozess am echten Starter) |
| 9.3 | „Freigegebene Ordner“ zeigt getrennt, was Apps und was deine Geräte haben, seit wann, mit „Beenden“ und „Neu kopieren“; „Freigeben für“ hakt an, wer etwas schon hat. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „dateien“ 9.3 (Geräte); Apps: Linux 25.12.2026; Linux 25.12.2026 (c68cf99b5; ultar-files/tests/shared.rs, outer.rs; ultar-launcher/tests/places.rs) |
| 9.4 | Ankreuzfelder in der Liste, Ziehen zwischen zwei Fenstern von „Dateien“, neue Registerkarten beginnen mit „Start“, und ein offener Ordner zeigt, was andere darin ändern. | Gerät (G1) 26.12.2026, Paket 4c2f39bb1: Ablauf „dateien“ mit der Maus; Linux 25.12.2026 (897c060e1, ae1226ce1; tools/files-e2e mit zwei echten Fenstern); QEMU/KVM 25.12.2026 (53257e60e, platten.sh: Ordnerzeit) |
| 9.7a | Bilder und Medien laufen: Der Text eines Bildes lässt sich lesen, ein MP4 spielt mit Ton bis zum Ende, bei einem nicht unterstützten Film steht der Grund da, und das leere Medien-Fenster hat „Öffnen…“. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „medien“; Gerät 24.12.2026 (geraet-24-12.md, 9.7a: MP3, VP9); „Öffnen…“ Linux 24.12.2026, 805f7b709 |
| 9.7b | VP9, H.265 und HEIC kommen nicht, AV1 und AVIF nach 1.0; ein nicht unterstützter Film sagt den Grund. | Gerät, 24.12.2026; Entscheidung, änderbar |
| 9.7c | Untertitel gehen als Text und als Bild: Blu-ray (PGS) und DVD (VobSub), als Spur im Film (MKV) oder als Datei daneben (.sup, .idx mit .sub), gewählt im selben Menü. Dabei behoben: Hochkant aufgenommene Handyfilme stehen aufrecht, Full HD bleibt scharf, und am Handy sind alle Werkzeuge erreichbar. | Linux 25.12.2026, df4635523; auf a37944045 sind Medien, Abspieler und Browser grün (309 Prüfungen, 0 rot), 61 Gegenproben rot; ffmpeg liest dieselben Dateien gleich; Aussehen nach eigenem Entwurf, Freigabe des Inhabers steht aus |
| 9.7d | Wiedergabelisten bleiben in ihrem Ordner. | Linux; Entscheidung der Sitzung, änderbar |
| 9.8a | RAR-Archive mit sehr großem Wörterbuch gehen auf, solange der Speicher der App reicht (256 MiB am Gerät: höchstens 544 von 768 MiB); sonst sagt „Dateien“, was fehlt. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „dateien“ 9.8a; QEMU/KVM 24.12.2026 (3e04d455d, b9d0a79e6; APPS-FUNKTION, Schritt rar) |
| 9.8b | „Packen…“ macht ZIP, 7z und tar.zst, auf Wunsch mit Kennwort, verborgenen Namen und in Teilen; andere Programme lesen die Archive. Ein großer Ordner bleibt beim Packen im Speicher der App. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „dateien“ 9.8b (108 MB, gepackt und wieder entpackt gleich); Linux am G1, 25.12.2026 (ultar-files/tests/pack.rs what_a_large_folder_costs; gegengelesen von unzip, tar, zstd, bsdtar) |
| 9.9c | „Datenträger“ zeigt eingebaute Platten mit Zustand und Partitionen; ein Verwalter kann sie nach Kennwort ändern, die Startplatte und die mit deinen Daten nicht. | Gerät (G1) 26.12.2026, Paket 4c2f39bb1: Ablauf „dateien“ (vier Platten angesehen, nichts geändert); ändern: QEMU/KVM 25.12.2026 (platten.sh); QEMU/KVM 25.12.2026 (53257e60e, platten.sh ALLES OK, 41 Punkte); Linux 25.12.2026 |
| 9.10e | Fremde Platten mit NTFS und exFAT werden bei jedem Zug mitgeprüft. | QEMU/KVM 25.12.2026 (CI-Lauf 51703965456, Tor FREMD-PLATTEN grün) |
| 9.11 | Die Kamera-App macht Fotos mit Zoom und Selbstauslöser, liest Adressen, WLAN-Codes und Strichcodes und fragt vor jedem Öffnen; dazu Kamera wechseln und ein eigenes Layout fürs Handy. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „kamera“ (Prüfgerät); Linux, 25.12.2026 (cf214ca26, 4a460bb27, 23 Gegenproben rot); QEMU/KVM mit zwei Kameras (Tor KAMERA-E2E, 625a10f5b) |
| 9.12 | Bilder öffnen, zuschneiden, drehen, als neue Datei speichern, drucken, Diaschau und „Als Hintergrund“ gehen, mit Handbuch. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „medien“; Linux 25.12.2026, fbb0a4e3d; Lauf auf G1 unter Ubuntu (d7aab3654): 1287 Prüfungen grün, 0 rot; 42 Gegenproben rot; Schritte in medien-geraet.md |
| 9.14 | Excel- und Word-Dateien verlieren nichts mehr still: Die Tabelle zeigt in einer eigenen Ansicht, was verloren ginge, das Original bleibt daneben. Eine Tabelle mit 100 000 Zeilen öffnet am Gerät in 0,4 s. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „medien“, alle Zeiten in der Vorgabe; Linux 25.12.2026, fbb0a4e3d; Lauf auf G1 unter Ubuntu (d7aab3654): 1287 Prüfungen grün, 0 rot; 22 Gegenproben rot; Schritt in medien-geraet.md |
| 9.15 | Speichern läuft im Hintergrund, Getipptes bleibt erhalten, unten im Fenster steht „wird gespeichert“, und Schließen wartet, bis alles auf der Platte ist. Alle sieben Orts-Einstellungen wirken oder stehen nicht zur Wahl. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „personen“ (Stick); Linux 25.12.2026 (2d1fbc51e) |
| 9.17 | Alle Untertitelspuren eines Films teilen sich eine Grenze für die Rechenarbeit; kaputte Dateien halten die App nicht mehr minutenlang auf (N-143). | Linux 25.12.2026, d6149435f, Gegenproben 8 von 8 rot |
| 9.18 | Unsichtbare Zeichen sind in jedem Namen zu sehen (Dateien, Laufwerke, Geräte, Netze, Drucker; Mitteilungen, Systemdialoge, Büro-Apps), eine Funktion für alle. | Linux 25.12.2026, 9c0c13abe |
| 9.19 | Führende Nullen, Rufnummern und lange Zahlen bleiben in Tabellen Text, auch als .xlsx. Sicherungskopie und Speichern laufen neben dem Fenster (4 Mio. Zellen: 2 ms statt 5 bis 15 s). | Linux 25.12.2026, e1c45165b |
| 9.20 | Fremde Bilder und PDFs liest ein eigener Prozess ohne Rechte: Stürzt der Leser ab, bleibt das Fenster und sagt es (N-142). | Linux 25.12.2026, mit Gegenproben; docs/SICHERHEIT.md „Fremde Dateien“ |
| 10.1 | Anmeldung mit dem KM-Kundenkonto über Code oder QR. | Linux, 05.12.2026 |
| 11.1 | Text, Tabelle und Dokument bemerken fremde Änderungen, überschreiben nichts Schreibgeschütztes und speichern über den echten Starter. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“ (Texteditor); Linux 24.12.2026 (Welle 3) |
| 11.2 | Der Editor hat Reiter je Datei und merkt sich die Sitzung: offene Dateien, Stelle und ungespeicherter Text sind beim nächsten Start wieder da. | Linux (WSL) 25.12.2026, 1a03c2c5d; Lauf auf 1dabb5d09 grün, 11 Gegenproben rot |
| 11.3 | PDF: Anmerkungen verschieben und in der Größe ändern, Unterschriftsfelder ausfüllen und signieren geht. Einen Anbieter für Zeitstempel trägt jede Person selbst in den Einstellungen ein, voreingestellt ist keiner; der Leser sagt nach jedem Signieren, ob ein Zeitstempel dabei ist und von wem. | Entscheidung der Sitzung, änderbar (kein Anbieter voreingestellt); Linux 25.12.2026, df4635523; auf a37944045 sind PDF, Signierdienst, Einstellungen und Bus grün (601 Prüfungen, 0 rot), 20 Gegenproben rot; Zeitstempel gegen Prüfpartner und eine Antwort von OpenSSL, gegen einen echten Anbieter nicht gelaufen; Aussehen nach eigenem Entwurf, Freigabe des Inhabers steht aus |
| 11.4 | Ultar Office öffnet, ändert und speichert Word-, Excel- und PowerPoint-Dateien; liegt eine Datei an einem fremden Ort, sagt es eine Mitteilung. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „medien“; Gerät 25.12.2026: nur Einbau des Pakets (geraet-24-12.md, geraet-paket.sh); Schritte für den Rest in medien-geraet.md |
| 11.8 | Lesezeichen, Verlauf und Kennwörter haben eine eigene Verwaltungsseite; Kennwörter werden im Tresor gespeichert; die Wahl der Engine ist geprüft. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“; Linux 24.12.2026 (39484aa77 bis 2142ee2f6) |
| 11.12 | Jede Einstellung wirkt oder wird mit Grund nicht angeboten: Hintergrundbild und Leiste auf jedem Bildschirm, Farben je Bildschirm, Vorschlag für die freie Hälfte beim Andocken, Ruhe und Sperre, Benachrichtigungen je App; stürzt eine App ab, sagt es eine Mitteilung. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „ober“ absturz; Gerät (G1) 25.12.2026 (Hintergrundbild, Andocken); QEMU/KVM 25.12.2026 (zweiter Bildschirm); Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“ (Hintergrundbild, Andocken); QEMU/KVM 25.12.2026 (Tor APPS-FUNKTION „huelle“: bildschirme, andocken, absturz); Linux 25.12.2026 (25edc76e6, 2cf68d97b, 720d23295, 1232258fe, 5e8ee507d) |
| 11.13 | Apps nach Wunsch lesen eine Tabelle ein, scannen Codes mit der Kamera und legen Übersichten als Tabelle oder PDF ab; ein Verwalter bestätigt den Einbau. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Abläufe „personen“ und „kamera“ (Prüfgerät als Kamera); Linux 25.12.2026 (36d1c382a) |
| 11.14 | Die Kalender-App legt Termine und Serien an, ändert und löscht sie, erinnert und liest Einladungen. Super+V zeigt, was zuletzt kopiert wurde (Kennwörter nie), Alt+Leertaste das Fenstermenü. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1, Ablauf „ober“; QEMU/KVM 25.12.2026 (Tor APPS-FUNKTION „huelle verlauf“, „huelle fenstermenue“); Linux 25.12.2026 (27cb722ba, 92523ff8a) |
| 11.16 | Der Verbund übersteht Abstürze, gezogene Kabel, gestörte Leitungen, das Verlassen des Hauses und lange Stille, geprüft mit fünf Geräten und dem echten Konto-Server. | Linux als root, 25.12.2026 (chaos.sh 20 von 20, G1, 5bf4253ea; Gegenprobe rot) |
| 11.22 | Die App Aufgaben zeigt die Last jedes Prozessorkerns, Lesen und Schreiben der Platten je Programm und Verläufe als Kurven; die Liste springt nicht mehr unter dem Zeiger. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „aufgaben“; Gerät 24.12.2026 (Liste, Suche, Beenden); QEMU/KVM 25.12.2026 (messtest; dienste-e2e.sh 5585b59a2, 6 von 6 Läufen); Linux 25.12.2026 (Kurven, 18 Sprachbilder) |
| 11.23 | Eingebaut sind Rechnen, Kennwortstärke, Druckersuche, Inhaltssuche, Rechtschreibung, Tresor, Termine als .ics mit Serien, strenge Kennwortregeln und eine verschlüsselte Datensicherung, die nie ein fremdes Laufwerk vorwählt. | Gerät (G1) 26.12.2026, Paket 2426825d9: Ablauf „personen“ 11.23b; Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „personen“ (Sicherung einrichten, sichern, zurückholen, prüfen; Rechtschreibung); Linux 25.12.2026 (8178aa90e, 27cb722ba, 2d1fbc51e, 36d1c382a); QEMU 25.12.2026 (Tor SICHERUNG auf dem Ultar-Kern) |
| 11.24 | Der Helfer wartet das Laden des Modells ab, auch bei geliehenem Modell und Sprache, und zählt das Einlesen nicht als Denkzeit; ein geöffnetes Dokument steht danach im Startmenü unter „Zuletzt“. | Gerät (G1) 25.12.2026, Paket 4c2f39bb1: Ablauf „ayo“ (erste Frage nach dem Einschalten); Gerät G1, 25.12.2026 (Paket 4c2f39bb1, Ablauf ayo.txt), Abschnitte 11.24a und 11.24c |
| 11.26 | Alles, was ausgeliefert wird, duzt: System, Apps, Handbuch, Store-Texte und Ultar Office. Der Verwalter heißt überall so, arabische Knöpfe stehen als Verbalnomen. Eine Prüfung achtet auf Anrede und Begriff; die arabischen Texte liegen beim Inhaber zur Durchsicht (B6). | Linux 26.12.2026, b66ba28c4, 7c8875624 |
| 11.27 | In Einstellungen › WLAN bleibt die Zeile unter dem Zeiger stehen, auch wenn der Suchlauf Netze dazutut (N-167). | Linux 26.12.2026, 7a725b700 |
