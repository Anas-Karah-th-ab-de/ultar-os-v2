# erzeugt haupt.tsv (Nummern der Hauptsitzung)
Z = """
1.1b|E|Der Prüflauf mit kleinem USB-Bildschirm war wochenlang wacklig; Ursache war ein spät antwortender Dienst. Seit dem 23.12. in jedem Lauf grün.|QEMU, CI (Tor usb-xga), 23.–25.12.2026
1.2a|E|Der Hänger bei der Geräteerkennung ist weg: über 45 Starts am G1 ohne einen einzigen.|Gerät, 20.–25.12.2026
1.2b|G|Dienste schlafen und wachen auf, Helfer-Blatt, Themen und Ton gehen. Es fehlen zwei Netze zugleich und die Kamera-App mit einer echten Kamera (am G1 steckt keine).|Gerät, 24./25.12.2026
1.3|E|Kontakte: anlegen, ändern, entfernen; nach dem Neustart noch da, je Person getrennt.|Gerät, 24.12.2026
1.8|E|Kontakte in der Telefon-App am echten Bildschirm: Liste, Karte, Ändern, Entfernen.|Gerät, 24.12.2026
2.1a|E|Der App-Satz ist veröffentlicht: 18 Apps liegen im öffentlichen Store, Unterschrift und Prüfsummen stimmen, alle ließen sich laden.|Linux gegen den echten Store-Server, 25.12.2026 (tools/release/live-check.sh)
2.1b|I|Hochgeladene ZIP-Dateien räumt der Server künftig selbst weg; dafür muss das Skript dort einmal eingespielt werden.|Linux, 05.12.2026; Einspielen: Inhaber
2.5c|E|Der Browser zeigt normale Webseiten mit Text und Bildern (WebKit), auch unsere eigene Seite.|Gerät, 24.12.2026
2.15|I|Der Schlüssel für System-Updates liegt mit der Lieferung über GitHub geschützt; das gilt, sobald du die Lieferung umstellst (2.21).|Linux, 12.12.2026; Umstellung: Inhaber
2.16|I|Eine App oder einen Baustein aus dem Store nehmen geht mit einer Lieferung. Den Knopf im Portal gibt es erst nach dem Umstellen (2.21).|Linux, 24.12.2026
2.21|I|Die neue Lieferung über GitHub ist fertig gebaut. Der erste echte Lauf braucht deine Schlüssel, dein Portal und deine Freigabe.|Linux mit Ersatz, 12.12.2026
3.7b|E|Die ausgelieferte Fassung hat keine Kern-Konsole; geprüft wird mit einem eigenen Testkern, der eine hat.|QEMU, CI (Tor KONSOLE-ZU)
3.10|E|Im Ruhezustand wecken sich die Dienste nur noch 138-mal je Sekunde (Ziel 150).|Gerät, 25.12.2026
3.11|E|Die Prozessorkerne wecken sich im Ruhezustand 161-mal je Sekunde statt 12 000- bis 16 000-mal.|Gerät, 24.12.2026
3.12|E|Zwanzig Abfragen einer Datei brauchen keinen Plattenzugriff mehr (vorher 33 je Abfrage).|Gerät, 24.12.2026
3.13|E|Verweise im gemeinsamen Ordner /tmp bleiben verboten, im eigenen /tmp einer App gehen sie.|Gerät, 25.12.2026
3.17|E|Das Sprachmodell rechnet auf dem Prozessor doppelt so schnell (14 statt 7 Token je Sekunde), weil der schnelle Bau von selbst gewählt wird.|Gerät, 24./25.12.2026
4.8d|E|Gestrichen: ein eigener Schreibtest der SSD bringt nichts, das Schreiben über das Dateisystem ist belegt.|Entscheidung der Sitzung, änderbar
5.1a|C|Ein kleines Modell (1,7 Mrd.) für Geräte mit wenig Speicher ist im Katalog; es fehlt der Lauf mit den 18 Prüffragen, danach wird die Vorgabe festgelegt.|–
5.1b|E|Die Antwort des Helfers erscheint Stück für Stück, die ersten Worte nach 1,8 Sekunden.|Gerät, 24.12.2026
5.1c|E|Der Modell-Dienst ist im System und läuft.|Gerät, 24.12.2026
5.1d|E|Das große Modell rechnet auf der Grafikeinheit mit 23,5 Token je Sekunde.|Gerät, 24.12.2026
5.1f|E|Die Zusatzpakete stehen nach dem Start bereit, das Modellpaket wird gefunden.|Gerät, 24.12.2026
5.5a|E|Der Helfer sucht im Store und öffnet die Seite einer App; installieren tut immer die Person.|Entscheidung der Sitzung, änderbar; Linux
5.13|E|„Den Assistenten dazu fragen“ im Handbuch öffnet den Helfer mit der Frage, die Antwort kommt aus dem Handbuch.|Gerät, 24.12.2026
5.15|E|Für die erste Fassung bekommt der Helfer keine weiteren Rechte.|Entscheidung der Sitzung, änderbar
6.5c|E|Rechenleistung an andere Geräte verleihen bleibt ab Werk aus.|Entscheidung der Sitzung, änderbar
7.1a|E|Der ausgelieferte Kern enthält keine Konsole; der Bau bricht ab, wenn doch.|QEMU, CI
7.3a|E|Das System startet nur mit geprüfter, unterschriebener Systempartition.|Gerät, 24./25.12.2026; Entscheidung, änderbar
7.3d|E|Ältere Fassungen starten nicht mehr: die Untergrenze steht im Sicherheitschip.|Gerät, 24.12.2026
7.4|H|Klingeln, Annehmen und Ablehnen über dem Sperrbildschirm gehen im Emulator. Für den echten Anruf fehlt ein Gerät mit Modem.|QEMU, 23.12.2026
7.10a|G|„Immer erlauben“ für die Kamera lässt sich in den Einstellungen zurücknehmen; am Gerät noch nicht angesehen.|Linux, 23.12.2026
7.10b|Z|Zurückgestellt: der Bildstrom der Kamera reicht so für 30 Bilder je Sekunde ohne Verlust.|Linux, 23.12.2026
7.12|E|Jedes Gerät im Rechner kommt nur an seinen eigenen Speicher: 31 getrennte Bereiche, kein einziger Verstoß.|Gerät, 25.12.2026
7.30|I|Nachweise, Bedrohungsmodell und Prüfpaket sind vollständig. Es fehlt eine Prüfung durch jemanden von außen.|CI, 20.12.2026
7.32|G|Volle Geräteprüfung: Installation, Updates, Rückfall, Angriff von außen und Sicherheitsschalter bestanden. Es fehlt der 72-Stunden-Lauf auf dem endgültigen Stand.|Gerät, 20.–25.12.2026
9.1|G|Die Einstellungen öffnen „Dateien“ als Auswahlfenster; am Gerät noch nicht angesehen.|QEMU, 23.12.2026 (Tor APPS-FUNKTION)
9.2a|G|Apps bekommen nur die Dateien, die die Person im Auswahlfenster wählt; am Gerät noch nicht angesehen.|QEMU, 23.12.2026 (Tor APPS-FUNKTION)
9.7b|E|VP9, H.265 und HEIC kommen nicht, AV1 und AVIF nach 1.0; ein nicht unterstützter Film sagt den Grund.|Gerät, 24.12.2026; Entscheidung, änderbar
9.7d|E|Wiedergabelisten bleiben in ihrem Ordner.|Linux; Entscheidung der Sitzung, änderbar
10.1|E|Anmeldung mit dem KM-Kundenkonto über Code oder QR.|Linux, 05.12.2026
10.2|I|Portal und Konto-Server müssen in der neuen Fassung ausgerollt werden (Skript konto-portal.sh liegt bereit).|Handgriff des Inhabers
10.3|I|Preise für VPN, Anrufe und Helfer-Schlüssel legst du fest.|Entscheidung des Inhabers
11.11|H|Vibration beim Klingeln ist gebaut; es fehlt ein Gerät mit Motor.|Linux
11.15|H|Die Wahl der SIM-Karte braucht ein Gerät mit zwei SIM-Karten; alles andere an der Handy-Hülle ist gebaut.|Linux, 21.12.2026
"""
L=[l.split('|') for l in Z.strip().split('\n')]
assert all(len(l)==4 for l in L),[l for l in L if len(l)!=4]
open('/home/claude/prod/w4/stand/haupt.tsv','w').write(''.join('\t'.join(l)+'\n' for l in L)); print(len(L))
