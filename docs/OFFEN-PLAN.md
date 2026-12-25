# Offene Punkte

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: alle, die am Projekt arbeiten oder es übernehmen

Die **einzige** Liste offener Arbeit. Was fertig ist, steht in [STAND.md](STAND.md). Nummern sind fest: Code und Commits verweisen
darauf, eine Nummer wird nie neu vergeben. Ausführliche Fassung mit Vorgeschichte: [Archiv](archiv/OFFEN-PLAN.md).

**172 offene Punkte:** 119 brauchen nur noch den Lauf am Gerät, 16 fehlende Hardware, 20 den Inhaber, 17 sind in Arbeit.
Dazu 7 nach 1.0 oder zurückgestellt; 59 der 211 Punkte vom 24.12.2026 sind erledigt. Stand: 25.12.2026.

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
| 1.2b | Dienste schlafen und wachen auf, Helfer-Blatt, Themen und Ton gehen. Es fehlen zwei Netze zugleich und die Kamera-App mit einer echten Kamera (am G1 steckt keine). | niedrig | Gerät | Gerät |
| 1.5 | Der Bildschirmleser liest Fenster, Felder, Listen, Fragen und den Sperrbildschirm vor und spricht Arabisch, Deutsch und Englisch; er wird in den Einstellungen, in der Einrichtung und mit Super+Alt+S geschaltet. Emoji sind farbig, auch in Webseiten. Es fehlt der Lauf am Gerät (hören, ob er spricht). | niedrig | QEMU | Gerät |
| 1.6 | Mehrere Personen an einem Gerät: jede hat eigene Dateien, App-Daten, Einstellungen, Mitteilungen und Kontakte; Wechseln, Abmelden und eine zweite Person anlegen gehen. Das Aufräumen alter Downloads und des Papierkorbs wirkt jetzt und trifft nur die Person, die vorn ist. Noch am Gerät zu prüfen: vor der Anmeldung startet keine App mehr, ein Konto entfernen mit „Dateien behalten“, Stromausfall beim Wechsel. | mittel | Gerät | Gerät |
| 1.9 | Angeheftete Apps, Anordnung am Handy und der Bildschirmleser sind gebaut; große Schrift, hoher Kontrast und weniger Bewegung wirken sofort in jedem Fenster, am Handy auch in der Hülle. Es fehlt der Lauf am Gerät. | niedrig | Linux | Gerät |

### 2. Store und Programme anderer Systeme

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 2.1b | Hochgeladene ZIP-Dateien räumt der Server künftig selbst weg; dafür muss das Skript dort einmal eingespielt werden. | niedrig | Linux | Inhaber |
| 2.6a | Jede App hat einen Ordner für Zwischenablagen, den der Store freigeben kann, und „Abbrechen“ wirkt bis in den Starter. Am Gerät fehlt noch der Druck auf „Freigeben“. | niedrig | Linux | Gerät |
| 2.6b | Laden mit Prozent, Abbrechen und die Größenangaben sind am Gerät gesehen. Es fehlt noch das volle Gerät: die Ansicht „Kein Platz“ und „Platz freigeben“. | mittel | Gerät | Gerät |
| 2.10b | Einfügen in Webseiten behält die Zeilen, auch in bearbeitbaren Seitenteilen; Kopieren geht. Eine Adresse im Heimnetz und eine Seite, die nicht antwortet, sagen das jetzt, statt leer zu bleiben. Es fehlt die Probeseite am Gerät (Auswahl, Dialoge, zwei Dateien, Rechtsklick). | niedrig | Linux | Gerät |
| 2.13 | Der Store zeigt die Fassungen einer App, geht nach Rückfrage auf die vorige zurück und bietet die, von der man zurückging, nicht gleich wieder an. Am Gerät ist die Karte „Versionen“ gesehen; es fehlt dort das Zurückgehen selbst. | niedrig | Linux | Gerät |
| 2.14 | Die kleinen Reste des Stores sind gebaut (Platz vor dem Laden geprüft, Knöpfe in der Update-Mitteilung auch am Handy). Am Gerät hat sie noch niemand benutzt. | niedrig | Linux | Gerät |
| 2.15 | Der Schlüssel für System-Updates liegt mit der Lieferung über GitHub geschützt; das gilt, sobald du die Lieferung umstellst (2.21). | niedrig | Linux | Inhaber |
| 2.16 | Eine App oder einen Baustein aus dem Store nehmen geht mit einer Lieferung. Den Knopf im Portal gibt es erst nach dem Umstellen (2.21). | niedrig | Linux | Inhaber |
| 2.19 | Windows-Programme zeigen auf dem Ultar-Kern ihr Fenster und lassen sich bedienen: Notepad++, 7-Zip aus seiner .msi und Wines Editor wurden beschrieben oder benutzt, größer und kleiner gezogen und geschlossen. Sie können jetzt auch andere eigene Prozesse beenden; vorher blieben Reste liegen, bis der Speicher der App voll war. Es fehlt der Durchgang am Gerät (fremd-geraet.md). | niedrig | QEMU | Gerät |
| 2.20 | Linux-Programme lassen sich in „Dateien“ einbauen, bedienen und in den Einstellungen wieder entfernen, auf dem Kern geprüft. Am Gerät scheiterte bis zum 25.12. jeder Einbau („kann nicht gelesen werden“); das ist behoben und muss dort einmal gezeigt werden. | niedrig | QEMU | Gerät |
| 2.21 | Die neue Lieferung über GitHub ist fertig gebaut. Der erste echte Lauf braucht deine Schlüssel, dein Portal und deine Freigabe. | niedrig | Linux | Inhaber |
| 2.21a | Der Store bietet am Gerät die Bausteine für Linux- (253 MiB), Windows- (659 MiB) und Android-Programme (887 MiB) an. Einen Baustein dort wirklich einbauen fehlt noch (`sh geraet-bausteine.sh foreign.linux-programs`). | niedrig | Gerät | Gerät |
| 2.22 | Windows-Programme, die eine feste Adresse über 4 GiB verlangen, starten noch nicht. | niedrig | in Arbeit | – |
| 2.23 | Eine Android-App übersetzt ihr Startabbild bei jedem Start neu (rund 25 s); es gehört fertig in den Baustein. Im Fenstertitel steht der Paketname statt des App-Namens. | niedrig | in Arbeit | – |
| 2.24 | Das Zeitfenster für automatische Updates gilt in der Ortszeit des Geräts, auch über die Zeitumstellung; unter Einstellungen › Aktualisierungen steht die Zeitzone dabei. Es fehlt ein Blick am Gerät. | niedrig | Linux | Gerät |
| 2.25 | Bei einem ungültigen Zertifikat im Internet steht „Diese Seite funktioniert nicht mehr“ statt des Grundes; eine eigene Seite dafür ist in Arbeit. | niedrig | in Arbeit | – |
| 2.26 | Hinweise zu Formularen zeigt der Browser noch auf Englisch. | niedrig | in Arbeit | – |
| 2.27 | Ein Gerät im Heimnetz, das nur eine verschlüsselte Verbindung zugleich annimmt, kann beim Öffnen hängen. | niedrig | in Arbeit | – |

### 3. Kern

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 3.1 | Eine echte .apk wird auf dem Ultar-Kern gelesen, bestätigt, eingebaut, gestartet, bedient und entfernt, mit einem Ersatz für die Android-Laufzeit; die Laufzeit selbst startet dort ebenfalls. Beides zusammen fehlt: Baustein aus dem Store am Gerät. | mittel | QEMU | Gerät |
| 3.6 | Acht Dienste (Updates, Bildschirmaufnahme, Medien, Verbund, Bluetooth, Laufwerke, Systemdialog, Aufgaben) schlafen, wenn niemand sie braucht, und sind beim nächsten Klick wieder da. Es fehlt der Speichervergleich am Gerät (`sh geraet-dienste.sh`). | mittel | Linux | Gerät |
| 3.7d | Kern-Tore, Installation, Apps und die Bedienung mit nachgestellten VMware-Geräten laufen in der CI. Ein Start in VMware Workstation selbst steht aus: das Programm ist auf dem PC des Inhabers nicht mehr installiert (nur ein leerer Ordner). | mittel | QEMU | Inhaber |
| 3.9 | Große Dateien lassen sich an jeder Stelle ändern, kürzen und mit Lücken schreiben, auch auf älteren Platten (ext2, ext3); jede Prüfung des Dateisystems danach ist sauber. Am Gerät fehlt noch der Lauf ohne Bedienung (`sh geraet-platte.sh`). | mittel | QEMU | Gerät |
| 3.16 | 32-Bit-Windows-Programme laufen. Neu: Programme starten andere sofort statt nach langem Kopieren (500 MB: 1 ms statt 327 ms), und ab 4 GB Speicher gibt es 1,2 GB Platz am Stück. Am Gerät fehlt der Lauf mit einem echten 32-Bit-Programm; mehr als 1,2 GB für ein einzelnes 32-Bit-Programm braucht einen Umbau des Kerns (Plan in kern-wine.md). | mittel | QEMU | Gerät |
| 3.18 | IPv6 ist fertig (Adressen vom Router und vom Server, feste Adressen, Schalter in den Einstellungen, eigene Netze der Zellen) und bleibt ab Werk aus. Es fehlt der Gerätelauf (`netz-geraet.sh ipv6`), danach kann der Schalter ab Werk an sein. | mittel | QEMU | Gerät |
| 3.20 | Treiber lassen sich im laufenden Betrieb abmelden und wieder anmelden, auch für Grafik, KI-Einheit, Netzwerk, WLAN und USB4; Steckkarten dürfen im Betrieb kommen und gehen. Am Gerät fehlt der Lauf mit den Treibern, für die es keine Nachbildung gibt (geraet-abmelden.sh). | mittel | QEMU | Gerät |
| 3.21 | Ältere Linux-Programme (X11) zeigen auf dem Ultar-Kern ihr Fenster und lassen sich bedienen. Inhalte lassen sich zwischen Fenstern ziehen, die Zwischenablage kann Text, HTML und Bilder (unter Linux geprüft). Es fehlt der Durchgang am Gerät. | niedrig | QEMU | Gerät |
| 3.22 | Android-Apps bekommen auf Rechnern ab 4 GB einen großen Speicher (256 MB); auf kleineren sagt Ultar vorher und nach einem Speicherende, woran es liegt. Es fehlt eine echte Android-App am Gerät. | niedrig | QEMU | Gerät |
| 3.25 | Der Selbsttest über die Ferne schreibt sein Protokoll laufend mit, und ein Programm sagt danach, ob er zu Ende kam und wo er stand. Es fehlt ein Lauf am Gerät. | mittel | QEMU | Gerät |
| 3.26 | Ohne Bildschirm startet Ultar trotzdem mit allen Diensten und dem Fernzugriff; ein später angesteckter Bildschirm übernimmt das Bild. Am Gerät fehlt der Start ohne Monitorkabel; dafür muss jemand das Kabel ziehen und wieder stecken. | hoch | QEMU | Gerät |
| 3.27 | Jeder Prozess zeigt seinen wahren Besitzer, und jede Platte hat eine eigene Nummer; „df“ findet so den richtigen Ort. Am Gerät fehlen zwei Zeilen eines Skripts, das ohne Handgriff läuft (`sh geraet-kern.sh .`, Zeilen „3.27“). | mittel | QEMU | Gerät |
| 3.30 | Neben einem langsamen Stick stehen Zeiger und Netz noch bis zu 0,7 s (N-138). | niedrig | in Arbeit | – |
| 3.32 | Speichert ein Teil eines Programms lange, belegen seine anderen Teile ihre Prozessoren mit Warten (N-137). | niedrig | in Arbeit | – |
| 3.34 | Der Kern bringt jede Datei beim Schließen sofort auf die Platte. Das ist sicher, kostet aber beim Auspacken vieler kleiner Dateien Zeit; nach der Messung am Gerät wird entschieden, ob neue Dateien dem Journal überlassen werden. | niedrig | in Arbeit | – |
| 3.35 | Programme aus anderen Systemen fragen nach Diensten des Kerns, die es noch nicht gibt: Ordner beobachten (inotify), Rechte abfragen (capget), Daten ohne Kopie weiterreichen (splice). | niedrig | in Arbeit | – |
| 3.39 | Programme aus dem Linux-Bereich, die eine vorhandene Datei ausdrücklich nicht ersetzen wollen, ersetzten sie trotzdem; behoben, die Prüfung auf dem Ultar-Kern läuft. | niedrig | in Arbeit | – |

### 4. Treiber

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 4.1a | Das Mikrofon lässt sich getrennt vom Lautsprecher wählen. Neu: ein Mikrofon ist nur an, solange jemand aufnimmt (bisher lief es am G1 ständig). Am Gerät fehlt, dass die Aufnahme etwas hört und das Mikrofon in Ruhe wirklich aus ist (geraet-treiber.sh). | niedrig | QEMU | Gerät |
| 4.1c | Videos der Kamera-App bekommen Ton, wenn du im Systemdialog Ja sagst. Für den Nachweis fehlt eine USB-Kamera am Testrechner. | niedrig | Linux | Hardware |
| 4.2a | Bluetooth-Tastaturen und -Mäuse lassen sich koppeln und kommen nach einem Neustart von selbst wieder. Für den Nachweis fehlt eine Bluetooth-Tastatur oder -Maus am Testrechner. | niedrig | Linux | Hardware |
| 4.2b | Der Bluetooth-Dienst wacht in Ruhe viel seltener auf: gemessen 23-mal je Sekunde statt 125-mal, die gefundene Ursache dafür ist seitdem behoben. Es fehlt die Messung danach (Ziel: höchstens einmal je Sekunde). | niedrig | Gerät | Gerät |
| 4.3b | Der Beitritt zum WLAN sucht seit Dezember ein zweites Mal, wenn das Netz beim ersten Mal nicht zu sehen war. Es fehlt die Nachmessung am Gerät: 48 Beitritte hintereinander. | niedrig | Linux | Gerät |
| 4.3c | 5 GHz wird bevorzugt, 802.11ac mit 80 MHz ist gebaut. Es fehlt ein Gerätelauf, der Kanal, Breite und Tempo belegt (`netz-geraet.sh lesen`, `tempo`). | niedrig | Linux | Gerät |
| 4.3d | Eine schwache WLAN-Verbindung sucht nebenbei und wechselt zum besseren Zugangspunkt desselben Netzes, die Adresse bleibt; ab Werk aus. Unter Linux mit zwei Zugangspunkten belegt (Wechsel nach 16 s, Daten gehen weiter). Es fehlt der Lauf mit zwei echten Zugangspunkten. | niedrig | Linux | Gerät |
| 4.3e | Zwei Schalter, beide ab Werk aus: Stromsparen fürs WLAN (die Karte schläft zwischen den Baken) und die Regeln des Landes (Suche, Kanalbreite und eigenes WLAN folgen dem Land, das die Karte erkennt). Dazu nennt das System, was ein Zugangspunkt mit 802.11ax böte. Es fehlt der Lauf an der echten Karte: `netz-geraet.sh land` geht ohne Kennwort, `netz-geraet.sh sparen` braucht eine Verbindung. | niedrig | Linux | Gerät |
| 4.3f | Die WLAN-Karte kann ein eigenes Netz anbieten: Anmeldung mit WPA2 und WPA3, Gäste getrennt voneinander; ab Werk aus. Der Dienst ist gegen Linux und eine fremde Gegenstelle belegt, der Treiber an der nachgebildeten Karte. Es fehlt der erste Lauf an der echten Karte (`netz-geraet.sh hotspot`). | niedrig | Linux | Gerät |
| 4.3l | Eingehende Verbindungen über WLAN kamen am 12.12. am Gerät an. Zum Schließen fehlt ein zweiter Lauf auf dem heutigen Stand. | niedrig | Gerät | Gerät |
| 4.3m | Kabel und WLAN zugleich: Ursache gefunden und behoben (WLAN galt kurz als getrennt), Wege je Netz geprüft. Es fehlt der Lauf am Gerät mit beidem zugleich (`netz-geraet.sh lesen`). | mittel | QEMU | Gerät |
| 4.4 | Bildschirme an einem USB-C-Dock (Thunderbolt) sind gebaut. Für jeden Nachweis fehlt ein Dock mit Bildschirm. | niedrig | Gerät | Hardware |
| 4.5a | Der Bildaufbau kann das Kopieren der Grafikeinheit überlassen. Es fehlt die Messung am Gerät, wie viel schneller das ist und ob das Bild stimmt (geraet-treiber.sh 4.5a). | niedrig | Gerät | Gerät |
| 4.5b | Der KI-Dienst rechnet auf der Grafikeinheit. Es fehlt der Beleg am Gerät, dass eine Frage im Helfer sie wirklich benutzt; bisher ist nur das Messprogramm gemessen. | niedrig | Gerät | Gerät |
| 4.5c | Die KI-Einheit (NPU) versteht Sprache, liest Text und erkennt Gesichter, so schnell wie unter Linux. Damit sie beim Kunden läuft, müssen das Laufzeitpaket und das Sprachmodell mit deinem Schlüssel unterschrieben und in den Store gelegt werden; danach ein Lauf des ganzen Dienstes am Gerät. | niedrig | Gerät | Inhaber |
| 4.7b | USB-Tastatur und -Maus melden sich selbst, statt abgefragt zu werden: 40 Minuten am Gerät ohne Einfrieren. Es fehlt ein zweiter Lauf mit der berichtigten Zählung; bleibt „verpasst“ bei 0, kann der Schalter an. | mittel | Gerät | Gerät |
| 4.7c | SATA-Platten melden sich selbst, statt abgefragt zu werden. Für den Gerätenachweis fehlt ein Rechner mit SATA-Platte. | niedrig | QEMU | Hardware |
| 4.7d | Die eingebaute Tonkarte meldet sich selbst, statt abgefragt zu werden. Es fehlt, dass die Zahl der Meldungen am Gerät beim Abspielen steigt (geraet-treiber.sh 4.7d). | niedrig | Gerät | Gerät |
| 4.8b | SD-Karten lesen und beschreiben ist gebaut. Für den Nachweis fehlt eine SD-Karte im Testrechner. | niedrig | QEMU | Hardware |
| 4.10 | Geräte hinter einem USB4-Dock kommen erst an den Rechner, wenn du im Systemdialog Ja sagst, und zwar nur genau dieses Gerät. Für den Nachweis fehlt ein USB4-Dock oder -Laufwerk. | niedrig | QEMU | Hardware |
| 4.12 | Neu gebaut: Ton über HDMI und DisplayPort, eingebaute Notebook-Bildschirme und Bildschirme im Betrieb ganz abschalten. Alles ist aus, bis es am Gerät geprüft ist; am G1 geht das für den Ton (geraet-ton-bild.sh), für den Notebook-Bildschirm fehlt ein passendes Notebook. Nach 1.0 kommen der Mauszeiger als eigene Bildebene, Intel-Grafik bis 2020 und 4K mit 60 Hz über HDMI (über DisplayPort geht es). | hoch | Linux | Gerät |
| 4.13 | Die Grafikeinheit kann mit den von Intel empfohlenen Grundeinstellungen starten, und ein seltener Lesefehler in ihrer Tabelle wird jetzt gezählt und gemessen. Beides ist am Gerät noch nicht gelaufen; die Grundeinstellungen bleiben bis dahin aus. Videos über die Grafikeinheit zu dekodieren kommt nach 1.0 (Plan, Abschnitt C). | niedrig | Linux | Gerät |
| 4.15 | Helligkeit externer Bildschirme, Nachtlicht und Farbprofile wirken jetzt wirklich; vorher taten die Regler nichts. Es fehlt der Lauf an einem echten Monitor (geraet-helligkeit.sh). | niedrig | Linux | Gerät |
| 4.16 | Von der Taste bis zum Bild vergehen in der virtuellen Maschine im Mittel 23 ms, und stürzt die Sperre ab, ist nie der Schreibtisch zu sehen. Es fehlt die Messung am Gerät (tastebild). | niedrig | QEMU | Gerät |
| 4.19 | Kameras, die nur unkomprimierte Bilder liefern, gehen jetzt auch im Anruf. Für den Nachweis fehlt eine solche USB-Kamera am Testrechner. | niedrig | QEMU | Hardware |
| 4.21 | Das Abbild bringt die Firmware für Grafik, WLAN und KI-Einheit mit. Es fehlt eine letzte Ablesung am Gerät mit dem Auslieferungsabbild (geraet-treiber.sh 4.21). | mittel | Gerät | Gerät |
| 4.22 | Netzkarten und Platten vieler anderer Rechner sind gebaut (Realtek 1 Gbit, IDE, älterer Ton samt Mikrofon). Für den Nachweis fehlt eine Realtek-Karte RTL8168. Karten mit 2,5 und 5 Gbit und schnelleres IDE kommen nach 1.0. | niedrig | QEMU | Hardware |
| 4.23 | Ein USB-Gerät, das nicht antwortet, hält den Rechner beim Einrichten noch 6 bis 11 s auf (N-139). | niedrig | in Arbeit | – |
| 4.24 | USB-Tongeräte heißen in den Einstellungen „USB Audio 0“ statt wie das Gerät. | niedrig | in Arbeit | – |

### 5. Helfer

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 5.1a | Der Helfer empfiehlt nur Modelle, die mit seinen Prüffragen gemessen sind: ab 8 GB Ministral 3 (3 Mrd., 18 von 18 richtig), ab 5 GB Qwen3 (1,7 Mrd., 15 von 18), mit Grafikeinheit und ab 40 GB das große; zu schwache Geräte bekommen keins. Am Gerät einmal die Empfehlung ansehen. | niedrig | Linux | Gerät |
| 5.1e | Ein Modell, das laut denkt, antwortet bei Helfer-Fragen sofort; das Denken kommt nie als Antwort an. Mit einem solchen Modell (Ministral 3 3B) in der Probe-VM geprüft; am Gerät einmal fragen. | niedrig | Linux | Gerät |
| 5.1g | Das große Modell liest lange Texte auf der Grafikeinheit rund viermal so schnell ein (237–245 statt 66–69 Token je Sekunde, Qwen4 209 statt 60); es schreibt am G1 23,5 Token je Sekunde. Am Gerät mit geraet-modell.sh nachmessen. | niedrig | Linux | Gerät |
| 5.2a | Der Helfer kann Fenster lesen (Knöpfe, Felder, Texte unter dem Zeiger, Ausschnitte), nur nach deiner Zustimmung; Kennwortfelder sieht er nie. In der Probe-VM gelesen; am Gerät nachsehen, dazu das Bild-Modell. | niedrig | Linux | Gerät |
| 5.2b | Text aus einem Bild holen geht jetzt überall: „Text scannen“ in Dateien, „Text erkennen“ im PDF-Leser und in der Kamera, „Text“ in Bilder. Gescannte Seiten werden ein PDF, das sich durchsuchen lässt. Am Gerät fehlt ein Lauf mit echten Fotos. Entwurf Welle 4, Freigabe des Inhabers steht aus. | niedrig | Linux | Gerät |
| 5.3a | Was der Helfer weiß, steht auf vier Ringen: offene Aufgaben, kürzlich gebraucht, kürzlich gemerkt, der Rest. Merken, Nachschlagen und Ringe gingen in der Probe-VM; am Gerät ansehen. | niedrig | Linux | Gerät |
| 5.3b | „Merk dir die offenen Apps als Arbeit“ merkt sich auch, wo die Fenster lagen, und stellt sie wieder hin (in der Probe-VM dieselben Plätze); Vorschläge aus der eigenen Gewohnheit, abschaltbar. Am Gerät die Plätze und „Machen“ an der Karte nachsehen. | niedrig | Linux | Gerät |
| 5.3c | Fragen zu eigenen Dokumenten mit Quellenstelle gehen am Gerät. Die Suche im Netz über das Tor-Netz ist dort noch nicht gelaufen. | niedrig | Gerät | Gerät |
| 5.4 | Der Bildschirmrand leuchtet, solange der Helfer arbeitet, die Figur bleibt auch ohne Leiste, am Handy gibt es Blatt und Figur. In der Probe-VM mit dem Gerätepaket gesehen; am Gerät einmal nachsehen. | niedrig | Linux | Gerät |
| 5.5b | Der Helfer kann nach Updates und Treibern gefragt werden; „kein Update“ sagt er nur, wenn vorher nachgesehen wurde. Die Frage am Gerät steht noch aus. | niedrig | Linux | Gerät |
| 5.6 | Hört der Helfer eine fremde Stimme, fragt er nach der PIN im Systemdialog. Es fehlt der Lauf am Gerät mit echten Stimmen, auch arabischen. | niedrig | Linux | Gerät |
| 5.7 | „Schwärzen“ entfernt Text und Bildpunkte endgültig aus PDF und Bildern, „Als Tabelle kopieren“ hält Zeilen und Spalten, schräge und kopfüber liegende Seiten werden gelesen, Zahlen in arabischen Zeilen bleiben, wie sie dastehen. Am Gerät fehlt die Messung von Tempo und Speicher (`sh geraet-text.sh`). Entwurf Welle 4, Freigabe des Inhabers steht aus. | niedrig | Linux | Gerät |
| 5.8 | Zähler und Grenzen für das Cloud-Modell und die Seite des Helfers am Handy gehen. Es fehlt nur ein echter Anbieter-Schlüssel von dir. | niedrig | Linux | Inhaber |
| 5.9 | Tabellen ändern über Ultar Office: der Helfer kennt die richtigen Angaben, prüft vor der Rückfrage und fragt einmal. In der Probe-VM mit kleinem Modell belegt (Zelle geschrieben, eine Frage); am Gerät scheiterte es am 24.12. noch, seither nicht wiederholt. | niedrig | Gerät | Gerät |
| 5.10 | Abläufe mit Auslösern (Zeit, Nachricht, Gerät, neue Datei) sind gebaut; die wirkungslose Schlaf-Einstellung ist ausgeblendet. Am Gerät steht der geplante Start noch aus. | niedrig | Linux | Gerät |
| 5.11 | Der Helfer liest in PDF, Tabelle und Text der eigenen Apps; Lesen ging am Gerät. Schreiben mit Rückfrage dort noch nachsehen (in der Probe-VM scheiterte das kleine Modell am Ende eines Briefs, seither behoben, aber nicht noch einmal gefahren). | hoch | Gerät | Gerät |
| 5.12 | „Schick diese Datei an …“ geht über das Auswahlfenster. Mit dem echten Fenster „Dateien“ am Gerät noch nicht gelaufen. | niedrig | QEMU | Gerät |
| 5.14 | Modellpakete von Stick oder Server sind fertig gebaut. Offen ist der erste echte Lieferlauf durch dich (siehe 5.14a, 5.14d) und der Gerätelauf (5.14b, 5.14c). | niedrig | Linux | Inhaber |
| 5.14a | Der Dienst holt signierte Pakete vom Server, ein Befehl prüft den Server und schaltet ihn ein (`modelle.py an <Adresse>`). Es fehlen dein Portal und deine Freigabe des Netzrechts. | niedrig | Linux | Inhaber |
| 5.14b | Helfer einrichten in Einstellungen, Blatt und Handy ist gebaut. Einmal am Gerät mit echtem Paket durchgehen. | niedrig | Linux | Gerät |
| 5.14c | Die Installation bietet das passende Modell vom Stick an. Am Gerät mit Paket auf dem Stick noch nicht gelaufen. | niedrig | Linux | Gerät |
| 5.14d | Quellen festlegen, prüfen und liefern geht mit je einem Befehl. Der erste echte Lauf braucht deinen Store-Schlüssel und Platz im Release. | niedrig | Linux | Inhaber |
| 5.16 | Eigene Webanwendungen prüfen: Einstellungen › Freigaben › Eigene Anwendung prüfen, nur bestätigte eigene Ziele, Bericht und Protokoll. In der Probe-VM über den Helfer gestartet und die offene Datei gefunden; am Gerät einmal durchgehen. | niedrig | QEMU | Gerät |

### 6. Verbund

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 6.1a | Mehrfaches Speichern über den Starter geht wieder: der Fehler lag im Kern und ist behoben. Das Prüfskript ist auf dem Ultar-Kern grün; es fehlt sein Lauf am Gerät. | niedrig | QEMU | Gerät |
| 6.1b | Die Prüfungen mit Verweisen auf Dateien sind auf dem Ultar-Kern und seiner Datenplatte grün. Verweise legt dort nur eine abgeschottete App an, das ist eine gewollte Schutzregel. Es fehlt der Lauf am Gerät. | niedrig | QEMU | Gerät |
| 6.1c | Starter und Verbund arbeiten als echte Dienste zusammen, auch wenn einer dazwischen abstürzt, unter Linux und auf dem Ultar-Kern. Es fehlt der Lauf am Gerät (ein Skript ohne Handgriff). | niedrig | QEMU | Gerät |
| 6.2 | Zwei Installationen mit dem Gerätepaket finden sich, koppeln über die Zahl und sind nach dem Neustart eines Geräts von selbst wieder verbunden. Zwei echte Geräte zeigen darüber hinaus WLAN und den Weg über das Internet (Konto-Server). | mittel | QEMU | Hardware |
| 6.3a | Die Beglaubigung der Geräte ist gebaut und geprüft; sie wirkt erst, wenn der Konto-Server auf dieser Fassung läuft. Das Ausrollen ist ein Befehl und Sache des Inhabers. | niedrig | Linux | Inhaber |
| 6.3b | Beglaubigungen laufen nach 90 Tagen ab und erneuern sich von selbst; eine Kopie auf einem fremden Rechner wird abgewiesen. Zwei schwere Fehler dabei sind behoben: 14 von 15 Unterschriften galten nicht, und wer gleich nach dem Eintreffen der Beglaubigung koppelte, zeigte sie nicht vor. Es fehlt der ausgerollte Server. | niedrig | Linux | Inhaber |
| 6.3c | Die Einstellungen sagen, ob der Weg über das Internet steht und warum ein Gerät abgewiesen wurde. Der Grund kommt auch auf dem Ultar-Kern an; am Gerät ist die Seite noch nicht angesehen. | niedrig | Linux | Gerät |
| 6.5a | Zwei Rechenaufgaben zugleich gehen; damals störten sich nur die Tests. Auf dem Ultar-Kern laufen die elf Prüfungen nebeneinander; es fehlt der Lauf am Gerät. | niedrig | QEMU | Gerät |
| 6.5b | Eine Rechenaufgabe eines gekoppelten Geräts läuft in einer echten, abgeschotteten Zelle, auch auf dem Ultar-Kern. Es fehlt der Lauf am Gerät (ein Skript ohne Handgriff). | niedrig | QEMU | Gerät |
| 6.7 | Zwischen zwei Installationen geht es: fragen, zusehen, tippen, beenden, nur ein Fenster zeigen; wer zusieht, steht oben im Bild. Es fehlt nur deine Freigabe der Tafeln. | niedrig | QEMU | Inhaber |
| 6.8 | Ein Anruf am einen Gerät klingelt am anderen: annehmen, Ton in beide Richtungen, auflegen, Videoanruf, ablehnen. Es fehlt der Beleg in einem echten Raum (Echo, Verzögerung, Freisprechen). | niedrig | QEMU | Hardware |
| 6.13 | Koppeln über den QR-Code geht von der Kamera bis zur Frage in den Einstellungen, auch wenn sie schon offen sind. Es fehlen eine echte Kamera und ein zweites Gerät. | niedrig | Linux | Hardware |

### 7. Sicherheit und Freigabe

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 7.4 | Klingeln, Annehmen und Ablehnen über dem Sperrbildschirm gehen im Emulator. Für den echten Anruf fehlt ein Gerät mit Modem. | mittel | QEMU | Hardware |
| 7.6a | Freigaben › Entwicklerzugang zeigt die Schlüssel, fügt sie hinzu und entfernt sie, je mit Verwalterfrage. Es fehlt der Lauf am Gerät. | mittel | Linux | Gerät |
| 7.7 | Ein Programm kann dem Rechner weder Speicher noch Rechenzeit wegnehmen: Anteile, Höchstzeit und eine Bremse vor dem Speicherende wirken, der Kern holt sich Zwischenspeicher zurück. Am Gerät lief der größte Teil; zwei Prüfungen waren dort rot (eine Behebung, eine Prüfung, die neben einer laufenden Sitzung falsch rechnete) und müssen noch einmal laufen (`grenztest anteile`, `listen`). | mittel | QEMU | Gerät |
| 7.9 | Der Konto-Server hat Überwachung, Grenzen je Nutzer, Sperre bei falschen Kennwörtern, Sicherung mit Rückspielprobe, einen Lasttest und ein Ausrollen mit einem Befehl. Es fehlen das Ausrollen selbst und eine Prüfung von außen. | mittel | Linux | Inhaber |
| 7.10a | „Immer erlauben“ für die Kamera lässt sich in den Einstellungen zurücknehmen; am Gerät noch nicht angesehen. | mittel | Linux | Gerät |
| 7.13 | Jeder Dienst und jede App darf nur die Systemaufrufe benutzen, die sie braucht; verbotene werden gezählt. Es fehlt das Ablesen am Gerät (`tools/kern-test/geraet-ablesen.sh <gerät>`, zehn Sekunden, nur lesend). | mittel | QEMU | Gerät |
| 7.14 | Der Schutz gegen Meltdown schaltet sich je Prozessor selbst ein und prüft sich. Es fehlt das Ablesen am Gerät (dasselbe Skript wie 7.13; am Beelink muss „nicht nötig“ stehen). | mittel | QEMU | Gerät |
| 7.16 | Der Schutz gegen Spectre und verwandte Lücken ist je Prozessor gewählt; die Kernprüfung dazu lief am Beelink fehlerfrei. Es fehlen das Ablesen der einzelnen Maßnahmen am Gerät (Skript wie 7.13) und ein Rechner mit AMD-Prozessor. | mittel | Gerät | Gerät |
| 7.17 | Die Kennung eines Geräts ist an seinen TPM-Baustein gebunden, die Fertigung kann Geräten eine Urkunde ausstellen. Es fehlen das Ablesen am Gerät (Skript wie 7.13) und, für verkaufte Geräte, die echte Hersteller-Wurzel des Inhabers. | mittel | QEMU | Gerät |
| 7.18 | Platten, USB, Ton und Netzkarten starten nach einem Hänger von selbst neu, und gemeldete Fehler der Steckkarten führen zu Neustart oder Loslassen. Es fehlt der Lauf am Gerät. | mittel | QEMU | Gerät |
| 7.20 | Der Netzweg, an dem Tor hängen blieb, ist behoben. Es fehlt der Lauf mit dem Browser am Gerät; das Skript dafür stellt Tor ein, wartet auf die Verbindung und stellt zurück (`tor-geraet.sh`). | mittel | QEMU | Gerät |
| 7.23 | Alle Befunde der Sicherheitsprüfung sind behoben, jede heikle Stelle im Kern steht mit Begründung in einem Verzeichnis. Es fehlt eine zweite Person, die diese 1023 Stellen liest und unterschreibt. | mittel | Linux | Inhaber |
| 7.24 | Die meisten Treiber laufen auf Wunsch als eigenes Programm ohne Kernrechte, mit Rückfall und Neustart nach einem Absturz. Der Weg, das ab Werk einzuschalten, ist gebaut und beschrieben; es fehlt je Treiber der Lauf am Gerät (geraet-treiberprozess.sh, zuerst WLAN und Ton). Die Intel-Grafik bleibt im Kern, die Gründe stehen im Fachdokument. | hoch | QEMU | Gerät |
| 7.29 | Der ganze Weg einer Veröffentlichung läuft mit Wegwerfschlüsseln bis kurz vor den Tag; die Anleitung für den Inhaber ist eine Seite (docs/archiv/RELEASE-ANLEITUNG.md). Es fehlt der Tag v0.9.10-rc1 des Inhabers und danach die Abnahme am Gerät. | hoch | Linux | Inhaber |
| 7.30 | Nachweise, Bedrohungsmodell und Prüfpaket sind vollständig. Es fehlt eine Prüfung durch jemanden von außen. | hoch | CI | Inhaber |
| 7.31 | Treiber erholen sich nach Absturz und Speicherfehlern, am Gerät für USB, Ton, WLAN und LAN belegt. Es fehlen der Lauf aller Treiberprozesse über 24 Stunden und unter gleichzeitiger Last von Grafik, KI-Einheit und WLAN. | hoch | Gerät | Gerät |
| 7.32 | Volle Geräteprüfung: Installation, Updates, Rückfall, Angriff von außen und Sicherheitsschalter bestanden. Es fehlt der 72-Stunden-Lauf auf dem endgültigen Stand. | hoch | Gerät | Gerät |
| 7.34 | Jedes gelieferte Paket trägt Stückliste, Herkunft und Lizenztexte, und vor jeder Lieferung nennt ein Programm die offenen Lizenzpflichten. Es fehlen die Entscheidung des Inhabers zu acht genannten Pflichten, sein Unterschlüssel und die erste echte Lieferung. | hoch | Linux | Inhaber |
| 7.35 | Alle Befunde der Sitzung vom 23.12. sind behoben, zuletzt die Favoritenzeile am Handy, die bei vielen Apps unter der Leiste lag. Am Gerät nachzumessen: Schreibtempo und Dauerlast (`sh geraet-platte.sh . 30`). | mittel | QEMU | Gerät |
| 7.36 | Der Kern wird in der CI noch nicht mit Clippy geprüft; 36 Meldungen stehen in main.rs. | niedrig | in Arbeit | – |

### 8. Netz und Ton

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 8.1 | Internet teilen geht über ein zweites Kabel: Adressen, Namen, Brandmauer, Seite „Internet teilen“ in den Einstellungen (Tafel wartet auf deine Freigabe). Über WLAN ist es gebaut und ab Werk aus, bis der Zugangspunkt am Gerät belegt ist. | niedrig | QEMU | Gerät |
| 8.2a | Der Dienst misst, wie schnell jedes Netz wirklich ist, und führt mehrere WLAN-Karten. Es fehlt der Gerätelauf mit Kabel und WLAN zugleich. | niedrig | QEMU | Gerät |
| 8.2b | Rolle, Kosten, Vertrauen und Namen je Netz und die Netze je App wirken in Kern und Dienst (Oberfläche: Bereich ober). Es fehlt der Gerätelauf mit zwei Netzen. | niedrig | QEMU | Gerät |
| 8.2c | Gerät je App und Kommunikationsgerät sind gebaut (Bereich ober). Die nie beschriebenen Stufen T3 bis T6 sind gestrichen (Entscheidung der Sitzung, änderbar). Es fehlt der Gerätelauf mit zwei Tongeräten. | niedrig | Linux | Gerät |
| 8.3 | Verlorene Pakete werden einzeln nachgeschickt (bei 1 % Verlust keine Aussetzer mehr), und ein Gegenüber ohne Strom fällt auf, wenn das Programm es wünscht (Keep-Alive, Zeitgrenze). Es fehlt die Messung am Gerät über WLAN und schnelles Kabel (`netz-geraet.sh tempo`). | niedrig | QEMU | Gerät |
| 8.4 | Klingeln, Musik und Gespräche laufen über einen Tondienst, der das Echo jetzt nach der wirklichen Lage des Tons herausrechnet, auch in Sprechpausen. Es fehlt das Echo in einem echten Raum mit Lautsprecher und Mikrofon. | niedrig | Linux | Gerät |
| 8.5 | Anmeldung am Kabel (802.1X mit PEAP, TTLS, Zertifikat), IPv6 im Tunnel und die Sperre am VPN vorbei sind gebaut; mit vollem Tunnel gibt es keinen Schalter „ohne Sperre“ (Entscheidung der Sitzung, änderbar). Es fehlt ein Lauf am Gerät mit Tunnel; einen Anschluss mit 802.1X gibt es hier nicht. | niedrig | QEMU | Gerät |
| 8.6 | Der Browser behandelt öffentliche IPv6-Adressen von Geräten im eigenen Netz wie das Heimnetz (N-140); IPv6 ist ab Werk aus. Es fehlt der Lauf auf Ultar selbst. | niedrig | Linux | Gerät |

### 9. Dateien

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 9.1 | Die Einstellungen öffnen „Dateien“ als Auswahlfenster; am Gerät noch nicht angesehen. | mittel | QEMU | Gerät |
| 9.2a | Apps bekommen nur die Dateien, die die Person im Auswahlfenster wählt; am Gerät noch nicht angesehen. | mittel | QEMU | Gerät |
| 9.2b | Die Frage „Welche Datei?“ geht jetzt auch am Handy: Der Rahmen nennt die App, Suche, Orte und „Neuer Ordner“ sind erreichbar, „Abbrechen“ und „Auswählen“ stehen unten. Am Gerät fehlt der Lauf im Handy-Modus; die Tafel CompactPicker wartet auf deine Freigabe. | mittel | Linux | Gerät |
| 9.2d | Jede App, die es anmeldet und ein Fenster zeigt, darf nach einer Datei fragen und bekommt nur die gewählte. Ultar Office benutzt dafür das Dateifenster des Systems. Am Gerät fehlt: in Ultar Office „Öffnen“ und „Speichern unter“ drücken. | niedrig | Linux | Gerät |
| 9.3 | „Freigegebene Ordner“ zeigt getrennt, was Apps und was deine Geräte haben, seit wann, mit „Beenden“ und „Neu kopieren“; „Freigeben für“ hakt an, wer etwas schon hat. Es fehlen der Blick am Gerät und deine Freigabe der Tafeln. | niedrig | Linux | Gerät |
| 9.4 | Ankreuzfelder in der Liste, Ziehen zwischen zwei Fenstern von „Dateien“ (gleiches Laufwerk verschiebt, anderes kopiert), neue Registerkarten beginnen mit „Start“, und ein offener Ordner zeigt, was andere darin ändern. Am Gerät fehlt der Lauf mit der Maus. | niedrig | Linux | Gerät |
| 9.6a | Verschlüsselte Partitionen eines anderen Systems auf eingebauten Platten lassen sich mit ihrem Kennwort öffnen, nur lesend. Am Gerät fehlt der Lauf mit so einer Partition; eine SD-Karte braucht einen Leser. | niedrig | QEMU | Gerät |
| 9.6d | Linux-, Windows- und Android-Programme fragen über das Dateifenster des Systems, auch mehrere Dateien und jede Größe; sie sehen nur, was die Person wählt. Es fehlt der Durchgang am Gerät. | niedrig | Linux | Gerät |
| 9.7a | Bilder und Medien laufen am Gerät: eine MP3 spielt, bei einem nicht unterstützten Film (VP9) steht der Grund da, und das leere Medien-Fenster hat jetzt „Öffnen…“. Am Gerät noch zu prüfen: ein Bild öffnen und seinen Text lesen, ein MP4 mit Ton. | niedrig | Gerät | Gerät |
| 9.8a | RAR-Archive mit sehr großem Wörterbuch gehen auf, solange der Speicher der App reicht; sonst heißt es „braucht mehr Speicher“ statt „beschädigt“. Am Gerät fehlt ein Entpacken mit so einem Archiv. | niedrig | QEMU | Gerät |
| 9.8b | „Packen…“ macht ZIP, 7z und tar.zst, auf Wunsch mit Kennwort und in Teilen; andere Programme lesen die Archive. Ein großer Ordner bleibt beim Packen im Speicher der App: bei 10 und bei 25 Filmen zu 120 MB gleich viel, als 7z 100 MB, als tar.zst 25 MB, als ZIP 5 MB (Grenze 384 MB); 7z braucht für 3 GB aber 35 Minuten, ZIP gut eine. Es fehlt ein Blick am Gerät. | niedrig | Linux | Gerät |
| 9.9a | „Sicher löschen“ für ganze Platten: Die Platte löscht sich selbst, vernichtet ihren Schlüssel oder wird überschrieben; nie die Startplatte oder eine mit deinen Daten. Zwei der Wege (NVMe Sanitize, ATA Secure Erase) lassen sich nur an einer echten Platte prüfen, die dabei leer wird. | niedrig | QEMU | Hardware |
| 9.9b | Ein Stick lässt sich mit Kennwort verschlüsseln, fragt beim Einstecken danach und geht auch unter Linux auf; beim Formatieren wird der alte Schlüssel vernichtet. Am Gerät fehlt ein Stick, der dafür leer werden darf. | niedrig | QEMU | Gerät |
| 9.9c | „Datenträger“ zeigt eingebaute Platten mit Zustand und Partitionen; ein Verwalter kann sie nach Kennwort ändern, die Startplatte und die mit deinen Daten nicht. Am Gerät fehlt der Blick auf Zustand und Partitionen. | niedrig | QEMU | Gerät |
| 9.9d | Ein Stick oder eine Karte lässt sich im Fenster „Datenträger“ auswerfen und neu formatieren (FAT32, exFAT, ext4), auf Wunsch vollständig gelöscht. Auswerfen ist am Gerät gesehen; Formatieren dort fehlt noch (`sh geraet-stick.sh`, braucht einen Stick mit der Datei ultar-probestick). | niedrig | Gerät | Gerät |
| 9.10d | Sticks und Karten werden im Betrieb ein- und ausgehängt, auch solche, die schon beim Einschalten steckten (die mit einfacher Einteilung blieben bisher unsichtbar). Am Gerät fehlt das Abziehen im Betrieb (`sh geraet-stick.sh . ziehen`). | niedrig | Gerät | Gerät |
| 9.11 | Die Kamera-App ist fertig gebaut: Adressen öffnen nach einer Rückfrage mit dem Namen der Seite, WLAN-Codes führen in die Einstellungen, dazu Strichcodes, Zoom, Selbstauslöser, Kamera wechseln und ein eigenes Layout fürs Handy. Im Emulator liefen zwei Kameras zugleich. Es fehlen eine echte Kamera am Gerät und die Freigabe der Tafeln. | niedrig | Linux | Hardware |
| 9.12 | Bilder öffnen, zuschneiden, drehen, als neue Datei speichern, drucken, Diaschau und „Als Hintergrund“ sind gebaut, mit Tafeln und Handbuch. Es fehlt der Lauf am Gerät. | niedrig | Linux | Gerät |
| 9.13 | Partitionen anlegen, vergrößern (mit den Dateien darauf), umbenennen und löschen, auch verschlüsselt. Am Gerät fehlt eine zweite Platte oder ein Stick, der dafür leer werden darf. | niedrig | QEMU | Gerät |
| 9.14 | Excel- und Word-Dateien verlieren nichts mehr still: Die Tabelle zeigt in einer eigenen Ansicht, was verloren ginge, das Original bleibt daneben; geprüft an Dateien, die Excel und Word selbst gespeichert haben (Apache POI). Es fehlt die Zeitmessung am Gerät (ein Befehl). | niedrig | Linux | Gerät |
| 9.15 | Speichern läuft im Hintergrund, Getipptes bleibt erhalten, unten im Fenster steht „wird gespeichert“, und Schließen wartet, bis alles auf der Platte ist (Editor, Dokument, Tabelle, PDF, Bilder). Alle sieben Orts-Einstellungen wirken oder stehen nicht zur Wahl. Fehlt: Lauf am Gerät mit langsamem Stick. | niedrig | Linux | Gerät |
| 9.18 | Unsichtbare Zeichen in Namen sind in Dateien sichtbar gemacht; in Namen von Laufwerken und Geräten und in Meldungen von Editor, Dokument und Bildern noch nicht. | niedrig | in Arbeit | – |
| 9.19 | In Tabellen werden führende Nullen („01067“) beim Speichern als .xlsx zu Zahlen; bei Millionen Zellen hält die Sicherungskopie das Fenster rund 5 s an. | niedrig | in Arbeit | – |
| 9.20 | Fremde Punktbilder und PDFs werden noch im Prozess der App gelesen: Stürzt ein Leser ab, endet das Fenster (N-142). | niedrig | in Arbeit | – |

### 10. Konto

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 10.2 | Portal und Konto-Server müssen in der neuen Fassung ausgerollt werden (Skript konto-portal.sh liegt bereit). | niedrig | gebaut | Inhaber |
| 10.3 | Preise für VPN, Anrufe und Helfer-Schlüssel legst du fest. | niedrig | gebaut | Inhaber |

### 11. Apps

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 11.1 | Text, Tabelle und Dokument bemerken fremde Änderungen, überschreiben nichts Schreibgeschütztes und speichern über den echten Starter. Es fehlt der Lauf am Gerät. | niedrig | Linux | Gerät |
| 11.4 | Ultar Office steckt im Desktop-Abbild, das Paket lässt sich am Gerät einbauen und die App startet. Dass dort eine Word-, eine Excel- und eine PowerPoint-Datei aufgeht, sich ändern und speichern lässt und eine Ablehnung als Mitteilung erscheint, ist noch nicht belegt. | niedrig | Gerät | Gerät |
| 11.8 | Lesezeichen, Verlauf und Kennwörter haben eine eigene Verwaltungsseite; Kennwörter werden im Tresor gespeichert; die Wahl der Engine ist geprüft. Es fehlt der Lauf am Gerät. | niedrig | Linux | Gerät |
| 11.11 | Vibration beim Klingeln ist gebaut; es fehlt ein Gerät mit Motor. | niedrig | Linux | Hardware |
| 11.12 | Jede Einstellung wirkt oder wird mit Grund nicht angeboten. Neu: Hintergrundbild und Leiste auf jedem Bildschirm, Farben je Bildschirm, Vorschlag für die freie Hälfte beim Andocken, Ruhe und Sperre, Benachrichtigungen je App; kommt ein Bildschirm wieder, stehen die Fenster wieder dort; stürzt eine App ab oder lässt sie sich nicht öffnen, sagt es eine Mitteilung mit „Erneut öffnen“. Es fehlt der Lauf am Gerät, mit zweitem Bildschirm nur, wenn einer da ist. | mittel | QEMU | Gerät |
| 11.13 | Apps nach Wunsch lesen eine Tabelle ein, scannen Codes mit der Kamera und legen Übersichten als Tabelle oder PDF ab. Installieren ging am Gerät bisher nie (der Starter lehnte die selbst gebauten Pakete ab) und ist behoben; ein Verwalter bestätigt. Fehlt: Lauf am Gerät mit Kamera. | niedrig | Linux | Gerät |
| 11.14 | Die Kalender-App legt Termine und Serien an, ändert und löscht sie, erinnert und liest Einladungen. Super+V zeigt, was zuletzt kopiert wurde (Kennwörter nie), Alt+Leertaste das Fenstermenü. Es fehlt der Lauf am Gerät. | niedrig | QEMU | Gerät |
| 11.15 | Die Wahl der SIM-Karte braucht ein Gerät mit zwei SIM-Karten; alles andere an der Handy-Hülle ist gebaut. | niedrig | Linux | Hardware |
| 11.18 | Alle System-Apps starten und arbeiten auf dem Ultar-Kern, der Download im Browser ist mit dem echten WebKit geprüft. „Fernansicht“ läuft zwischen zwei Maschinen: koppeln, ablehnen, sehen, bedienen, beenden, auch wenn der Betrachter abstürzt. Es fehlt der Lauf mit zwei echten Geräten. | hoch | QEMU | Gerät |
| 11.20 | Drucken geht aus Editor, Dokument, Tabelle, Bildern und PDF: Exemplare, Seitenauswahl, beidseitig, Farbe, verschlüsselt mit gemerktem Schlüssel. Es fehlt ein Ausdruck auf einem echten Drucker vom Gerät aus. | niedrig | Linux | Gerät |
| 11.21 | Der Helfer programmiert Apps; ihre Tests laufen in einer eigenen Zelle ohne Dateien, Netz und Rechte. Am Gerät einmal eine kleine App bauen lassen. | niedrig | QEMU | Gerät |
| 11.22 | Die App Aufgaben zeigt jetzt auch die Last jedes Prozessorkerns, Lesen und Schreiben der Platten je Programm und Verläufe als Kurven; die Liste springt nicht mehr unter dem Zeiger. Am Gerät fehlt ein Blick auf die neuen Kurven. Entwurf Welle 4, Freigabe des Inhabers steht aus. | niedrig | Gerät | Gerät |
| 11.23 | Eingebaut sind Rechnen, Kennwortstärke, Druckersuche, Inhaltssuche, Rechtschreibung (auch in Dokument und Tabelle), Tresor, Termine als .ics mit Serien, strenge Kennwortregeln und eine verschlüsselte Datensicherung auf ein Laufwerk (App „Datensicherung“, auch von selbst). Fehlt: Lauf am Gerät (Stick einrichten, sichern, zurückholen, Stick mitten im Lauf ziehen). | niedrig | Linux | Gerät |
| 11.24 | Der Helfer wartet das Laden des Modells ab, auch bei geliehenem Modell und Sprache, und zählt auch das Einlesen nicht mehr als Denkzeit; ein geöffnetes Dokument steht danach im Startmenü unter „Zuletzt“ (in der Probe-VM mit dem Gerätepaket gesehen). Am Gerät die erste Frage nach dem Einschalten ansehen. | hoch | Linux | Gerät |
| 11.26 | In den deutschen Texten stehen „Sie“ und „du“ gemischt. | niedrig | in Arbeit | – |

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
| 1.3 | Kontakte: anlegen, ändern, entfernen; nach dem Neustart noch da, je Person getrennt. | Gerät, 24.12.2026 |
| 1.8 | Kontakte in der Telefon-App am echten Bildschirm: Liste, Karte, Ändern, Entfernen. | Gerät, 24.12.2026 |
| 2.1a | Der App-Satz ist veröffentlicht: 18 Apps liegen im öffentlichen Store, Unterschrift und Prüfsummen stimmen, alle ließen sich laden. | Linux gegen den echten Store-Server, 25.12.2026 (tools/release/live-check.sh) |
| 2.4 | Auch sehr große Pakete lassen sich einbauen: der Starter liest sie stückweise und braucht dabei höchstens 47 von 64 MiB, gleich wie groß das Paket ist. | Gerät, 25.12.2026 (geraet-paket.sh: Ultar Office 98 MiB, FERTIG); QEMU 80 und 160 MiB (Tor LAUNCHER) |
| 2.5c | Der Browser zeigt normale Webseiten mit Text und Bildern (WebKit), auch unsere eigene Seite. | Gerät, 24.12.2026 |
| 2.7 | Ist eine App schon offen, geht die nächste Datei trotzdem auf: PDF, Bilder, Dokument, Tabelle, Dateien, Editor, Terminal und Medien öffnen ein weiteres Fenster, Browser und Einstellungen nehmen die Adresse in das offene. Ein neuer Schlüssel eines Herausgebers gilt nur, wenn der alte ihn übergibt. | QEMU/KVM 25.12.2026, Tor APPS-FUNKTION Teil zweites „ALLES OK (5)“, f9b6e2554; Schlüsselwechsel Linux 24.12.2026, „Entscheidung der Sitzung, änderbar“ (E-09) |
| 3.2 | Apps ohne Fenster können schlafen, bis jemand sie öffnet, eine Nachricht kommt oder ihr Wecker klingelt; „Einstellungen › Apps“ nennt Apps, die zu oft aufwachen. Ab Werk bleibt das aus, weil es am G1 nur 0,1 von 16 Watt spart; für Geräte mit Akku steht der Schalter bereit. | Gerät 25.12.2026 (geraet-schlaf.sh: FERTIG, 16 089 mW wach, 15 981 mW im Schlaf); Entscheidung der Sitzung vom 25.12.2026, änderbar |
| 3.7b | Die ausgelieferte Fassung hat keine Kern-Konsole; geprüft wird mit einem eigenen Testkern, der eine hat. | QEMU, CI (Tor KONSOLE-ZU) |
| 3.8 | Rechenarbeit verteilt sich auf mehrere Prozessorkerne: die KI schreibt mit 8 Fäden 3,3-mal so schnell wie mit einem, und der Dienst wählt die Zahl selbst. | Gerät 25.12.2026 (geraet-faeden.sh: FERTIG, 2,0 bis 6,7 Token/s; mehrkern ALLES OK) |
| 3.10 | Im Ruhezustand wecken sich die Dienste nur noch 138-mal je Sekunde (Ziel 150). | Gerät, 25.12.2026 |
| 3.11 | Die Prozessorkerne wecken sich im Ruhezustand 161-mal je Sekunde statt 12 000- bis 16 000-mal. | Gerät, 24.12.2026 |
| 3.12 | Zwanzig Abfragen einer Datei brauchen keinen Plattenzugriff mehr (vorher 33 je Abfrage). | Gerät, 24.12.2026 |
| 3.13 | Verweise im gemeinsamen Ordner /tmp bleiben verboten, im eigenen /tmp einer App gehen sie. | Gerät, 25.12.2026 |
| 3.17 | Das Sprachmodell rechnet auf dem Prozessor doppelt so schnell (14 statt 7 Token je Sekunde), weil der schnelle Bau von selbst gewählt wird. | Gerät, 24./25.12.2026 |
| 3.28 | Der Fehler beim Freigeben von Speicher auf Rechnern mit vielen Kernen ist gefunden und behoben; ein Zähler im Kern bleibt als Prüfung und stand am Gerät auf 0. | Gerät 25.12.2026 (grenztest anteile und listen: keine fehlerhafte Freigabe); QEMU/KVM 24.12.2026 (neun Läufe, 16 Kerne) |
| 3.29 | Der Planer des ersten Prozessors hat einen eigenen Stapel mit Schutzseite, wie die übrigen (N-35). | QEMU/KVM, 25.12.2026 (Tor PANIK-TEST, 31 Prüfungen, eb0fd9d82) |
| 3.31 | Beendete Kindprozesse eines Programms, das nicht auf sie wartet, verschwinden sofort aus der Prozessliste (N-141). | QEMU/KVM 25.12.2026, Tor GRUNDLAUF, 1738b12de |
| 3.33 | Der Kern merkt sich Pfade: Nachsehen kostet in großen Ordnern noch ein Drittel, Öffnen ein Sechstel der Zeit. | QEMU/KVM 25.12.2026, server1, 215b40889 (stat 3,2 → 1,2 ms, öffnen 1,8 → 0,3 ms bei 10 000 Namen) |
| 3.36 | Was ein Programm gleich nach dem Ende einer Abbildung in eine große Datei schreibt, geht nicht mehr verloren, und gesetzte Dateizeiten bleiben stehen. | QEMU/KVM 25.12.2026, Tore GROSSDATEI und GRUNDLAUF, bc7e216b3 (vorher 735 von 800 Runden mit Verlust) |
| 3.37 | Schreibt der Kern sein eigenes Protokoll auf die Startpartition, kommen alle anderen weiter an ihre Dateien (vorher bis 8 s Warten). | QEMU/KVM 25.12.2026, Tor KONSOLE-ZU, bc7e216b3 |
| 3.38 | Die Schutzseite unter jedem Fadenstapel wirkt auch bei Programmen mit neuer C-Bibliothek; „madvise“ sagt nur noch zu, was der Kern tut. | QEMU/KVM 25.12.2026, Tor PANIK-TEST, 4c2f39bb1 |
| 4.6 | In virtuellen Maschinen meldet die Grafikkarte sich jetzt von selbst, statt ständig gefragt zu werden, und ein zweiter Bildschirm geht. Das betrifft nur virtuelle Maschinen, ein Gerätetest ist nicht nötig. | QEMU/KVM 25.12.2026 (virtio-gpu.sh ALLES OK, 10cbab7d7) |
| 4.8d | Gestrichen: ein eigener Schreibtest der SSD bringt nichts, das Schreiben über das Dateisystem ist belegt. | Entscheidung der Sitzung, änderbar |
| 4.11 | Netzadapter am USB-Anschluss sind für die üblichen Bauarten gebaut und am Rechner geprüft. Einen Gerätetest gibt es nicht, weil kein Adapter da ist; das hast du am 21.12.2026 so entschieden. | Entscheidung des Inhabers vom 21.12.2026; Linux 22.12.2026 (ultar-usbnetz, 28 Prüfungen) |
| 5.1b | Die Antwort des Helfers erscheint Stück für Stück, die ersten Worte nach 1,8 Sekunden. | Gerät, 24.12.2026 |
| 5.1c | Der Modell-Dienst ist im System und läuft. | Gerät, 24.12.2026 |
| 5.1d | Das große Modell rechnet auf der Grafikeinheit mit 23,5 Token je Sekunde. | Gerät, 24.12.2026 |
| 5.1f | Die Zusatzpakete stehen nach dem Start bereit, das Modellpaket wird gefunden. | Gerät, 24.12.2026 |
| 5.5a | Der Helfer sucht im Store und öffnet die Seite einer App; installieren tut immer die Person. | Entscheidung der Sitzung, änderbar; Linux |
| 5.13 | „Den Assistenten dazu fragen“ im Handbuch öffnet den Helfer mit der Frage, die Antwort kommt aus dem Handbuch. | Gerät, 24.12.2026 |
| 5.15 | Für die erste Fassung bekommt der Helfer keine weiteren Rechte. | Entscheidung der Sitzung, änderbar |
| 6.1d | „Senden an“ ein gekoppeltes Gerät geht in beide Richtungen: die Datei kommt byte-gleich an, und wer ablehnt, bekommt nichts. Vom Schreibtisch und an Laufwerke geht es auch. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (0515f0fa4), 25.12.2026 (Ablauf zweigeraete); Schreibtisch und Laufwerke Linux, 23.12.2026 (ultar-files tests/send.rs) |
| 6.3d | Hebt jemand die Kopplung auf, sagt das andere Gerät „Abgewiesen“ mit dem Grund, zeigt keinen Ordner mehr und lässt sich mit einem neuen Code wieder koppeln. Die Kopplung hängt am Schlüssel des Geräts. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (0515f0fa4), 25.12.2026 (Ablauf zweigeraete); Bindung an den Schlüssel Linux, 25.12.2026 (tests/binding.rs, binding_fresh.rs) |
| 6.3e | Der alte erste Verbund ist vollständig entfernt: Dienst, Kernteil, Ports und Oberfläche. | Linux/QEMU, 24.12.2026 (9abbb1357) |
| 6.4 | „Dort weitermachen“ nimmt die Stelle und Ungespeichertes mit: das andere Gerät fragt, nennt es Entwurf und öffnet es in derselben App. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (0515f0fa4), 25.12.2026 (Ablauf zweigeraete) |
| 6.5c | Rechenleistung an andere Geräte verleihen bleibt ab Werk aus. | Entscheidung der Sitzung, änderbar |
| 6.6 | Ein Abbild ganz ohne Verbund lässt sich bauen, startet und wird jede Nacht geprüft. | QEMU, 25.12.2026 (Tor ABBILD-OHNE-VERBUND, 315277ac2) |
| 6.10 | Kopiertes erscheint auf dem anderen Gerät, nennt seine Herkunft und verschwindet nach zwei Minuten. | QEMU/KVM, zwei Installationen mit dem Gerätepaket 9018 (f4ae4f40f), 25.12.2026 (Ablauf zweigeraete) |
| 6.12 | Die Tafeln der Übergabe zeigen genau das, was gebaut ist. | Linux, 24.12.2026 (Konformanztests 4 + 3; Entscheidung der Sitzung, änderbar) |
| 7.1a | Der ausgelieferte Kern enthält keine Konsole; der Bau bricht ab, wenn doch. | QEMU, CI |
| 7.3a | Das System startet nur mit geprüfter, unterschriebener Systempartition. | Gerät, 24./25.12.2026; Entscheidung, änderbar |
| 7.3d | Ältere Fassungen starten nicht mehr: die Untergrenze steht im Sicherheitschip. | Gerät, 24.12.2026 |
| 7.12 | Jedes Gerät im Rechner kommt nur an seinen eigenen Speicher: 31 getrennte Bereiche, kein einziger Verstoß. | Gerät, 25.12.2026 |
| 7.15 | Grenzen je Programm (offene Dateien, Speicher, Stapel, Dateigröße, Rechenzeit, Vorrang) gelten; was der Kern nicht kennt, ist im Fachdokument genannt. | Gerät 25.12.2026 (schutztest ALLES OK, 91c1bbad3); QEMU/KVM 21.12.2026 (mehrkern.sh) |
| 7.22 | Der Angriffsvergleich mit Ubuntu ist gemessen, jetzt auch mit Ubuntu Desktop 26.04: Dasselbe angreifende Programm kommt bei Ubuntu Server und Desktop je achtmal durch (fremde Daten lesen, andere Programme beenden, sich in den Autostart schreiben und mehr), aus der Ultar-Store-App nie; ein eingebautes Linux-Programm darf in Ultar nur viele Prozesse starten, bis zur Grenze seiner Zelle. | QEMU/KVM 25.12.2026 (vergleich.sh ultar, ubuntu: CI-Lauf 51788015645; ubuntu-desktop: G1, 9a4eae2ba, VERGLEICH ubuntu-desktop: GEMESSEN) |
| 7.26 | Eine ältere, abgelöste Systemversion lässt sich nicht mehr starten: die Untergrenze steht im Sicherheitsbaustein des Beelink (Intel PTT) und wurde dort nach der Installation richtig gelesen (Version 9018). | Gerät 25.12.2026 (tpmnv.py --geraet: ALLES OK, INTC, 9018); QEMU 24.12.2026 (22 Abbrüche) |
| 7.27 | Stürzt ein Treiber ab, hängt er oder greift er auf fremden Speicher zu, wird er beendet und neu gestartet; das ist für zwölf Treiberarten durchgespielt, auch mit falsch zugeteiltem Speicherbereich. | QEMU/KVM 25.12.2026 (treiber-recovery.sh ALLES OK, 10cbab7d7); QEMU/KVM Nacht 24./25.12.2026 (zwölf Klassen, Gegenprobe rot; 62c7caf97) |
| 7.33 | Jeder Dienst hat seine Netzsperre, eingehende Prüfsummen werden geprüft, der Browser läuft mit den neuen Antworten des Kerns am Gerät (Seiten, Bilder). | Gerät 24.12.2026 (Browser lädt zwei Seiten); QEMU/KVM 23.12.2026 |
| 9.7b | VP9, H.265 und HEIC kommen nicht, AV1 und AVIF nach 1.0; ein nicht unterstützter Film sagt den Grund. | Gerät, 24.12.2026; Entscheidung, änderbar |
| 9.7c | Untertitel gehen als Text und als Bild: Blu-ray (PGS) und DVD (VobSub), als Spur im Film (MKV) oder als Datei daneben (.sup, .idx mit .sub), gewählt im selben Menü. Dabei behoben: Hochkant aufgenommene Handyfilme stehen aufrecht, Full HD bleibt scharf, und am Handy sind alle Werkzeuge erreichbar. | Linux 25.12.2026, df4635523; auf a37944045 sind Medien, Abspieler und Browser grün (309 Prüfungen, 0 rot), 61 Gegenproben rot; ffmpeg liest dieselben Dateien gleich; Aussehen nach eigenem Entwurf, Freigabe des Inhabers steht aus |
| 9.7d | Wiedergabelisten bleiben in ihrem Ordner. | Linux; Entscheidung der Sitzung, änderbar |
| 9.10e | Fremde Platten mit NTFS und exFAT werden bei jedem Zug mitgeprüft. | QEMU/KVM 25.12.2026 (CI-Lauf 51703965456, Tor FREMD-PLATTEN grün) |
| 9.17 | Alle Untertitelspuren eines Films teilen sich eine Grenze für die Rechenarbeit; kaputte Dateien halten die App nicht mehr minutenlang auf (N-143). | Linux 25.12.2026, d6149435f, Gegenproben 8 von 8 rot |
| 10.1 | Anmeldung mit dem KM-Kundenkonto über Code oder QR. | Linux, 05.12.2026 |
| 11.2 | Der Editor hat Reiter je Datei und merkt sich die Sitzung: offene Dateien, Stelle und ungespeicherter Text sind beim nächsten Start wieder da. Aussehen nach eigenem Entwurf, Freigabe des Inhabers steht aus. | Linux (WSL) 25.12.2026, 1a03c2c5d; Lauf auf 1dabb5d09 grün, 11 Gegenproben rot |
| 11.3 | PDF: Anmerkungen verschieben und in der Größe ändern, Unterschriftsfelder ausfüllen und signieren geht. Einen Anbieter für Zeitstempel trägt jede Person selbst in den Einstellungen ein, voreingestellt ist keiner; der Leser sagt nach jedem Signieren, ob ein Zeitstempel dabei ist und von wem. | Entscheidung der Sitzung, änderbar (kein Anbieter voreingestellt); Linux 25.12.2026, df4635523; auf a37944045 sind PDF, Signierdienst, Einstellungen und Bus grün (601 Prüfungen, 0 rot), 20 Gegenproben rot; Zeitstempel gegen Prüfpartner und eine Antwort von OpenSSL, gegen einen echten Anbieter nicht gelaufen; Aussehen nach eigenem Entwurf, Freigabe des Inhabers steht aus |
| 11.16 | Der Verbund übersteht Abstürze, gezogene Kabel, gestörte Leitungen, das Verlassen des Hauses und lange Stille, geprüft mit fünf Geräten und dem echten Konto-Server. | Linux als root, 25.12.2026 (chaos.sh 20 von 20, G1, 5bf4253ea; Gegenprobe rot) |
