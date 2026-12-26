# Ultar OS – Handbuch

Stand: 25.12.2026 · geschrieben nach dem Code und der Prüfung aller Apps vom 10.12.2026; PDF, Terminal, Telefon, Kamera und Handy nach dem Stand der App-Welle 3

Dieses Handbuch erklärt, wie du Ultar OS bedienst und was du tust, wenn etwas nicht klappt. Der Helfer kennt es: Frag ihn mit deinen Worten, er antwortet aus dem passenden Abschnitt und nennt ihn. Absätze, die mit „Ziel:“ beginnen, beschreiben, was geplant und noch nicht gebaut ist. Jeder Abschnitt hat eine feste Kennung (zum Beispiel `fix-sound`), die in allen Sprachen gleich ist.

## about · Was ist Ultar OS?
<!-- such: ultar, betriebssystem, system, version, fassung, was ist, über -->

Ultar OS ist ein eigenes Betriebssystem mit eigenem Kern für PCs und Handys. Jede App läuft abgeschottet in ihrer eigenen Zelle, Apps und Aktualisierungen sind signiert, und ein eingebauter Helfer erledigt Aufgaben auf Zuruf. Die Oberfläche spricht Arabisch, Deutsch und Englisch.

Welche Fassung auf deinem Gerät läuft, steht unter Einstellungen › Über das System. Neue Fassungen kommen als signierte Aktualisierung.

Wo dieses Handbuch eine Grenze nennt, ist das ehrlich gemeint: lieber wissen, was noch fehlt, als vergeblich suchen.

## help · Hilfe bekommen
<!-- such: hilfe, helfen, frage, unterstützung, anleitung, handbuch, wie geht, problem lösen -->

Drück Super+H und schreib deine Frage, zum Beispiel „Warum habe ich keinen Ton?“. Der Helfer antwortet aus diesem Handbuch und nennt den Abschnitt. Für Netz, Ton, Bluetooth und Bildschirme gibt es außerdem in den Einstellungen „Problem lösen“: Es prüft die üblichen Ursachen Schritt für Schritt.

Weitere Wege zum Helfer: die Suche (Super+S) mit „Den Helfer fragen“, oder die Kachel „Assistent“ in den Schnelleinstellungen. Ohne Sprachmodell versteht der Helfer feste Befehle und beantwortet Fragen mit dem Kurztext des passenden Abschnitts.

Zum Lesen gibt es die App „Handbuch“: links die Abschnitte nach Gruppen und eine Suche, rechts der Text in Arabisch, Englisch oder Deutsch. „Den Assistenten dazu fragen“ öffnet das Helfer-Blatt mit einer Frage zu diesem Abschnitt im Feld – abgeschickt wird sie erst, wenn du Enter drückst.

## install · Ultar OS installieren
<!-- such: installieren, installation, installer, einrichten, usb-stick, medium, partition, festplatte, neu installieren, verschlüsselung -->

Starte den Rechner vom Installationsmedium und folge den Schritten: Sprache, Barrierefreiheit, Tastatur, Netzwerk, Testen oder installieren, Art der Installation, Hardware und Treiber, Komponenten, Extras, Datenträger und Verschlüsselung, Konto, Zeitzone, Zusammenfassung. Vor deiner Bestätigung in der Zusammenfassung wird nichts auf den Datenträger geschrieben.

1. „Ultar OS testen“ startet das System ohne Änderung; „Ultar OS installieren“ führt weiter.
2. Art: „Desktop“ oder „Server ohne Oberfläche“ (mit Web-Verwaltung).
3. Unter „Hardware und Treiber“ werden die Treiber des Mediums auf deinem Gerät getestet. Fehlt einer, kannst du trotzdem weitermachen.
4. Komponenten (Büro-Apps, Entwickler, Medien …) lassen sich später im Ultar Store hinzufügen oder entfernen.
5. Datenträger: „Ganzen Datenträger verwenden“ löscht alles darauf. „Neben dem vorhandenen System“ lässt andere Systeme stehen. „Manuell“ legt EFI, Slot A, Slot B und Daten selbst fest. Ist schon ein Ultar OS darauf, steht „Ultar OS reparieren“ an erster Stelle: Das schreibt nur das System neu, deine Daten bleiben.
6. Verschlüsselung: Deine Daten werden immer verschlüsselt. Hat der Rechner einen Gerätechip (TPM), wählst du eine PIN mit 6 bis 16 Zeichen; der Schlüssel liegt dann im Chip und wird nur diesem Gerät mit unverändertem Ultar-Start herausgegeben. Der Installer zeigt dazu einen Wiederherstellungsschlüssel aus 48 Ziffern: schreib ihn ab und bewahre ihn getrennt vom Gerät auf. Ohne Gerätechip oder auf Wunsch gilt eine Passphrase.
7. Konto: Benutzername aus kleinen lateinischen Buchstaben, Ziffern und „-“; das Kennwort braucht mindestens 8 Zeichen.
8. In der Zusammenfassung die Lösch-Zeile anhaken, dann „Installieren“. Das Gerät währenddessen nicht ausschalten.
9. Am Ende das Medium entfernen und „Neu starten“. Soll das Modell des Helfers vom Medium kommen, stecke es nach dem Start noch einmal an: Das Modell richtet sich von selbst ein.

Ein Netz ist nicht nötig. Gewählte Komponenten zeigt der Ultar Store nach dem ersten Start mit dem Zeichen „Gewählt“; „Installieren…“ öffnet ihre Seite, dort installierst du sie mit ihren Rechten. Steht „Noch kein Paket“ da, gibt es sie in dieser Quelle noch nicht.

## first-start · Erster Start, Entsperren und Anmelden
<!-- such: erster start, anmelden, login, passphrase, entsperren, sperrbildschirm, passwort eingeben, hochfahren, booten -->

Beim ersten Start übernimmt das System alles, was du bei der Installation gewählt hast: Sprache, Tastatur, Zeitzone, Barrierefreiheit und Gerätename. Danach meldest du dich mit deinem Konto an.

Vor allem anderen fragt das System nach der PIN des Gerätechips oder nach der Passphrase. Nach mehreren falschen PINs sperrt der Chip weitere Versuche für einige Zeit. Hat sich der Start geändert (Firmware-Update, anderes Startmedium zuerst gestartet), fragt das System einmal nach dem Wiederherstellungsschlüssel und danach nach einer neuen PIN. Die Eingabe wird in allen Tastaturbelegungen (Arabisch, Englisch, Deutsch) versucht, du musst also nicht auf die Belegung achten. Ist die Feststelltaste an, warnt der Bildschirm.

Ein falsches Kennwort am Sperrbildschirm wird abgelehnt; nach einer kurzen Wartezeit nimmt derselbe Bildschirm das richtige an. Solange gesperrt ist, erreicht keine Eingabe eine App.

## power · Sperren, Abmelden, Neustart und Ausschalten
<!-- such: sperren, ausschalten, herunterfahren, neustart, neu starten, abmelden, bereitschaft, ruhezustand, energie, ein aus, benutzer wechseln -->

Öffne die Schnelleinstellungen (Klick auf den Akku- bzw. Statusbereich in der Leiste) und wähle „Ein/Aus“: Dort gibt es Bereitschaft, Neu starten, Ausschalten, Abmelden und Benutzer wechseln. „Sperren“ ist eine eigene Kachel.

Der Helfer kann sperren, in Bereitschaft schicken, neu starten oder ausschalten, fragt bei allem außer Sperren aber vorher im Systemfenster nach.

Den Energiemodus (Sparen, Ausgewogen, Leistung) wählst du in den Schnelleinstellungen oder unter Einstellungen › Energie; dort stellst du auch ein, wann der Bildschirm ausgeht.

## people · Mehrere Personen an einem Gerät
<!-- such: benutzer, benutzerwechsel, person, personen, familie, zweites konto, anderes konto, gemeinsam nutzen, benutzer anlegen, benutzer hinzufügen, benutzer entfernen, kinder, verwalter, administrator, admin -->

Es ist immer eine Person angemeldet, und jede hat ihr Eigenes: Dateien, App-Daten, Einstellungen, Benachrichtigungen, Kontakte, Termine und was sie Apps erlaubt hat. Die anderen sehen davon nichts, auch ein Verwalter nicht. Gemeinsam sind die installierten Apps, WLAN, Drucker und der Verbund.

Anlegen: Einstellungen › Benutzer › „Benutzer hinzufügen“; das bestätigt ein Verwalter.

Wechseln: Schnelleinstellungen › „Ein/Aus“ › „Benutzer wechseln“ oder „Abmelden“. Das System nennt die offenen Apps und beendet sie; eine App mit Ungespeichertem fragt vorher. Danach stehen am Anmeldebildschirm alle Konten. Am Handy steht „Abmelden“ unter „Ein/Aus“, sobald es ein zweites Konto gibt. Apps mit Ungespeichertem kommen dort eine nach der anderen nach vorn und fragen, auch vor Neustart und Ausschalten; oben kannst du „Bleiben“ oder „Trotzdem abmelden“ wählen.

Sperren ist etwas anderes: Deine Apps bleiben offen, und nur du kannst entsperren. Andere melden sich an, nachdem du dich abgemeldet hast.

Entfernen: Einstellungen › Benutzer › „Entfernen“. Du wählst, ob die Dateien bleiben – sie liegen dann beim Verwalter unter Dokumente › „Dateien von …“ – oder gelöscht werden. App-Daten, Einstellungen, Kontakte und Termine des Kontos gehen immer mit.

Bekannte Grenze: Verschlüsselt ist das Gerät als Ganzes, nicht jede Person für sich.

## desktop · Der Desktop im Überblick
<!-- such: desktop, oberfläche, leiste, taskleiste, startmenü, startfläche, dock, schreibtisch, symbole, alle apps, übersicht -->

Unten (oder je nach Einstellung oben) liegt die Leiste mit angehefteten Apps, dem Statusbereich (öffnet die Schnelleinstellungen) und der Uhr (öffnet Kalender und Benachrichtigungen). Die Super-Taste öffnet die Startfläche mit Suche, angehefteten Apps und „Alle Apps“.

- Eine App startest du aus der Startfläche, aus „Alle Apps“ (Super+A), über die Suche oder mit einem Klick auf ihre Kachel in der Leiste. Mittelklick auf eine Kachel öffnet ein neues Fenster.
- Super+Tab zeigt die Übersicht aller Fenster.
- Super+D zeigt den Schreibtisch und wieder zurück.
- Aussehen der Leiste, Symbole auf dem Schreibtisch und Dock-Größe stellst du unter Einstellungen › Schreibtisch und Dock ein.
- Ein eigenes Hintergrundbild setzt du in der App „Bilder“: „Mehr“ › „Als Hintergrund“.

In Arabisch läuft die ganze Oberfläche von rechts nach links.

## shortcuts · Tastenkürzel
<!-- such: tastenkürzel, tastatur, shortcut, kurzbefehl, super taste, windows taste, tastenkombination, bildschirmfoto, screenshot -->

Die wichtigsten Kürzel: Super öffnet die Startfläche, Super+S sucht, Super+Tab zeigt alle Fenster, Super+H ruft den Helfer, und Druck macht ein Bildschirmfoto in den Ordner Bilder. Super ist die Windows-Taste; alle Kürzel stehen in der Liste.

- Super: Startfläche · Super+A: alle Apps · Super+S oder Super+R: Suche
- Super+Tab: Übersicht · Alt+Tab: zwischen Fenstern wechseln
- Super+D: Schreibtisch zeigen · Super+M: alle Fenster minimieren · Super+Umschalt+M: zurückholen
- Super+Pfeiltaste: Fenster an den Rand oder in eine Ecke legen · Alt+F4: Fenster schließen
- Super+1 bis 9: App 1 bis 9 der Leiste
- Super+I: Einstellungen · Super+E: Dateien
- Super+N: Kalender und Benachrichtigungen · Super+X: Schnellmenü
- Super+P: Anzeigemodus (mehrfach drücken, Enter bestätigt, Esc bricht ab)
- Super+K: auf anderem Gerät weitermachen
- Druck oder Super+Umschalt+S: Bildschirmfoto (ganzer Bildschirm, landet im Ordner Bilder)
- Super+H: Helfer · Super+Umschalt+H: Helfer erklärt den Bildschirm · Super+Umschalt+P: Inkognito des Helfers
- Super+V: Verlauf der Zwischenablage · Alt+Leertaste: Menü des Fensters
- Super+Leertaste: Eingabesprache wechseln
- Esc: schließt, was offen ist

Bei gesperrtem Bildschirm wirkt keines davon.

> Ziel: Bildschirmfotos eines Ausschnitts.

## windows · Fenster bedienen
<!-- such: fenster, maximieren, minimieren, schließen, verschieben, andocken, titelleiste, vollbild, fenster weg, finger, touchbildschirm, berühren, blättern -->

Jedes Fenster hat oben eine Titelleiste mit Minimieren, Maximieren und Schließen. Doppelklick auf die Titelleiste maximiert oder stellt wieder her. Alt+F4 schließt das Fenster; hat die App ungespeicherte Änderungen, fragt sie vorher.

Zieh ein Fenster an den Bildschirmrand, legt es sich dort an (halb oder in eine Ecke); das gleiche geht mit Super+Pfeiltaste. Ein minimiertes Fenster holst du mit Alt+Tab, über die Übersicht (Super+Tab) oder mit Super+Umschalt+M zurück. Das Andocken am Rand schaltest du unter Einstellungen › Fenster und Arbeitsflächen ab.

Ein Rechtsklick auf die Titelleiste oder Alt+Leertaste öffnet das Menü des Fensters. „Verschieben“ und „Größe ändern“ gehen darin mit den Pfeiltasten (Enter bestätigt, Esc stellt den alten Platz wieder her). „Immer im Vordergrund“ hält das Fenster über den anderen. Außerdem legst du es dort auf eine andere Arbeitsfläche, auf alle oder auf einen anderen Bildschirm.

Mit dem Finger, auf Handy und Touchbildschirm: Tippen ist ein Klick, und der Inhalt geht mit dem Finger mit. Text markierst du, indem du den Finger kurz liegen lässt und dann ziehst; auf einer Webseite öffnet der liegende Finger das Menü.

## quick-settings · Schnelleinstellungen, Benachrichtigungen und Kalender
<!-- such: schnelleinstellungen, kacheln, mitteilungen, benachrichtigungen, nicht stören, kalender, termine, uhr, datum -->

Ein Klick auf den Statusbereich der Leiste öffnet die Schnelleinstellungen: Kacheln für WLAN, Kabelnetz, Bluetooth, Flugmodus, VPN, Verbund, Nachtlicht, dunkler Stil, Nicht stören, Bildschirmfoto, Sperren, Assistent und Barrierefreiheit, dazu Regler für Lautstärke und Helligkeit. Der Pfeil einer Kachel öffnet ihre Liste (WLAN-Netze, Bluetooth-Geräte, Tonausgabe).

Ein Klick auf die Uhr (oder Super+N) zeigt Kalender und Benachrichtigungen. Dort schaltest du „Nicht stören“, löschst einzelne oder alle Benachrichtigungen (mit Rückgängig) und siehst die Termine eines Tages. Banner bleiben stehen, solange der Zeiger darauf liegt; Esc schließt das neueste. Ein Klick auf einen Termin öffnet ihn in der App Kalender; dort legst du auch neue an.

## search · Suche, Rechner und Zeichen
<!-- such: suche, suchen, finden, rechner, rechnen, taschenrechner, emoji, zeichen, symbol, befehl -->

Super+S (oder einfach in der Startfläche tippen) sucht Apps, Seiten der Einstellungen, Befehle und Apps im Store-Katalog. Die Ergebnisse sind nach Art gruppiert; Arabisch wird tolerant gesucht (mit oder ohne Hamza und Vokalzeichen).

- Rechnen: Tipp einen Ausdruck wie „12*7+3“, auch mit arabischen Ziffern; das Ergebnis steht in beiden Ziffernformen da.
- Zeichen: Tipp den Namen eines Emojis oder Symbols (arabisch oder englisch) und füge es ins Feld ein.
- „Den Helfer fragen“: schickt den Suchtext an den Helfer.

Welche Quellen die Suche nutzt, stellst du unter Einstellungen › Suche ein.

> Ziel: Dateien in der Suche finden (der Schalter dafür in den Einstellungen wirkt noch nicht) und das Ergebnis des Rechners kopieren. Dateien findest du heute mit der Suche in der App Dateien.

## clipboard · Kopieren und Einfügen
<!-- such: kopieren, einfügen, ausschneiden, zwischenablage, strg c, strg v, copy paste -->

Strg+C kopiert, Strg+X schneidet aus, Strg+V fügt ein – auch von einer App in eine andere. Die Zwischenablage läuft über das System.

Mit dem Verbund teilen gekoppelte Geräte die Zwischenablage (Text und Bilder bis 4 MiB), wenn du das für das Gerät erlaubt hast. Als vertraulich markierte Inhalte (zum Beispiel Kennwörter) gehen nie hinüber.

Super+V zeigt, was du zuletzt kopiert hast: Texte und Bilder, auch die von gekoppelten Geräten. Ein Klick oder Enter fügt den Eintrag dort ein, wo du gerade schreibst. Die Stecknadel hält einen Eintrag oben, der Papierkorb löscht ihn, „Leeren“ löscht alle nicht angehefteten. Was ein Kennwortspeicher als vertraulich kopiert, kommt nie in den Verlauf. Beim Abmelden verschwindet er, angeheftete Texte bleiben. Unter Einstellungen › Datenschutz und Sicherheit schaltest du ihn ab; das löscht ihn auch.

## print · Drucken
<!-- such: drucken, drucker, drucker hinzufügen, drucker einrichten, ausdrucken, beidseitig, schwarzweiß, exemplare, seiten auswählen, netzwerkdrucker, ipp -->

Drucken geht mit Strg+P oder dem Knopf „Drucken“ in PDF-Leser, Textverarbeitung, Tabellenkalkulation und Texteditor, in Bilder unter „Mehr“. Gedruckt wird, was du gerade siehst, auch ohne vorher zu speichern.

1. Drucker wählen. Ist noch keiner da, sucht Ultar OS im Heimnetz; tippe auf einen Fund oder gib die Adresse des Druckers ein (etwa 192.168.1.20). Das System fragt dich, bevor ein Drucker hinzukommt.
2. Exemplare, Seiten (alle, diese Seite oder eine Auswahl wie 1-3, 5), beidseitig und Farbe einstellen. Was der Drucker nicht kann, ist grau mit Grund.
3. „Drucken“, dann im Systemfenster bestätigen. Ohne dein Ja geht nichts an den Drucker.

Der Weg zum Drucker ist verschlüsselt, wenn der Drucker das kann; kann er es nicht, steht „Unverschlüsselt“ im Dialog. Weist sich ein Drucker plötzlich anders aus als bisher, fragt das System: Nach einem Zurücksetzen oder Austausch ist das normal, sonst brich ab.

Bekannte Grenzen: nur Netzwerkdrucker mit IPP (fast alle der letzten Jahre), kein USB; geprüft mit einem nachgebauten Drucker, an einem echten noch nicht.

## mobile · Ultar auf dem Handy
<!-- such: handy, telefon oberfläche, smartphone, startbildschirm, wischen, dock, zuletzt verwendet, mobil, apps ordnen, apps verschieben, ziehen, ordner, langdruck, lange drücken, alle apps, favoriten -->

Auf dem Handy zeigt Ultar eine Statusleiste, einen Startbildschirm mit Seiten und ein Dock. Wisch von oben nach unten für Schnelleinstellungen und Benachrichtigungen. Tippen startet eine App; „Zuletzt verwendet“ zeigt offene Apps zum Wechseln oder Schließen. Beim Tippen in die Suche erscheinen passende Apps.

Alle Apps des Systems sind mit Namen in deiner Sprache da. Systemdialoge (Rechte, Verbund-Anfragen) erscheinen als eigenes Fenster zum Annehmen oder Ablehnen.

So ordnest du deine Apps:

- „Alle Apps“ (Knopf neben den Seitenpunkten) zeigt jede App nach Namen, auch die in Ordnern und Favoriten.
- Lange drücken auf eine App öffnet ihr Menü: Öffnen, Zu den Favoriten, Nach vorn, Nach hinten, Neuer Ordner, in einen Ordner legen, Aus dem Ordner nehmen.
- Ziehen: Drück auf eine App und zieh sie auf eine andere (sie nimmt deren Platz), auf einen Ordner (sie kommt hinein) oder in die Favoritenzeile.
- Ein Ordner öffnet sich per Tipp; seinen Namen änderst du oben im geöffneten Ordner.
- Deine Anordnung bleibt gespeichert, auch nach einem Neustart.

Den Helfer öffnest du über seine Figur, über den Knopf neben der Suche oder über die App „Assistent“. Seine Seite zeigt euer Gespräch mit jedem Schritt; „Stopp“ beendet, was gerade läuft.

## accessibility · Barrierefreiheit
<!-- such: barrierefreiheit, große schrift, kontrast, bildschirmleser, vorlesen, lupe, zoom, bildschirmtastatur, sehen, hören -->

Große Schrift und Bildschirmleser kannst du schon bei der Installation einschalten. Danach findest du alles unter Einstellungen › Barrierefreiheit; das Wichtigste schaltet die Kachel „Barrierefreiheit“ in den Schnelleinstellungen.

Dort gibt es: hoher Kontrast, weniger Bewegung, Vergrößerung, Farbfilter, Mono-Ton, sichtbares Signal statt Ton, Bildschirmtastatur, großer Zeiger, Doppelklick-Zeit, Einrastfunktion, Anschlagverzögerung und Tastaturmaus.

Bekannte Grenze: Wie gut der Bildschirmleser und die Bildschirmtastatur in allen Apps arbeiten, ist noch nicht vollständig geprüft.

## app-settings · Einstellungen
<!-- such: einstellungen, systemsteuerung, optionen, konfiguration, settings, was hat sich geändert, rückgängig -->

Einstellungen (Super+I) hat eine Startseite und 36 Bereiche in sechs Gruppen: Verbindungen, Gerät, Personalisierung, Apps und Konten, Sicherheit und Schutz, System. Oben sucht ein Feld über alle Seiten. Jede Änderung wirkt sofort und wird gespeichert.

- „Was hat sich geändert?“ listet deine letzten Änderungen; jede lässt sich zurücknehmen.
- „Problem lösen“ gibt es für WLAN, Netzwerk, Ton, Bluetooth und Bildschirme.
- Was eine Seite gerade nicht kann, weil ein Dienst nicht läuft, sagt sie mit Grund, statt still nichts zu tun.

Einstellungen, die das System noch nicht umsetzt, werden nicht gezeigt.

## app-files · Dateien
<!-- such: dateien, explorer, ordner, datei, papierkorb, kopieren, verschieben, umbenennen, löschen, zip, archiv, entpacken, usb-stick, text aus bild, text scannen, texterkennung -->

Die App Dateien (Super+E) zeigt deine Orte (Dokumente, Bilder, Downloads …), Laufwerke und den Papierkorb.

- Öffnen: Doppelklick; die Datei öffnet in der App, die unter Einstellungen › Apps als Standard gilt.
- Kopieren, Ausschneiden, Einfügen, Ziehen und Ablegen; bei Namensgleichheit fragt Dateien nach. Rückgängig steht in der Meldung danach.
- Umbenennen mit F2 oder im Kontextmenü; neuer Ordner über das Menü.
- Löschen legt in den Papierkorb; dort Wiederherstellen, endgültig löschen oder Papierkorb leeren (fragt vorher).
- Suchen (Strg+F) nach Name und Inhalt, auch arabisch tolerant. Klick auf einen Spaltenkopf sortiert.
- Archive (zip, tar, 7z) entpacken, packen, Inhalt ansehen, auch mit Kennwort. Entpackte und kopierte Dateien behalten ihr Datum.
- Laufwerke öffnen und auswerfen.
- Rechtsklick › „An Gerät senden ▸“ schickt eine Datei an ein gekoppeltes Gerät.
- Rechtsklick auf ein Bild › „Text scannen“ liest den Text darin auf diesem Gerät. Ein Tipp kopiert eine Zeile, „Alles kopieren“ alle, „Als Tabelle kopieren“ Zeilen und Spalten für eine Tabelle.

Volle Platte, fehlende Rechte und belegte Namen nennt Dateien in klaren Worten.

> Ziel: mehrere Dateien oder Ordner auf einmal an ein Gerät senden.

## app-store · Ultar Store
<!-- such: store, app store, apps installieren, app herunterladen, app entfernen, app löschen, deinstallieren, app aktualisieren, katalog, offline -->

Im Ultar Store findest, installierst, aktualisierst und entfernst du Apps. Bereiche: Entdecken, Kategorien, Installiert, Aktualisierungen, Aus Datei installieren, Offline-Quellen, Konto.

- Eine App-Seite zeigt ihre Rechte in Klartext; erst „Installieren“ installiert, mit Fortschritt und „Abbrechen“.
- Läuft schon eine Installation, wartet eine zweite mit Grund, bis die erste fertig ist.
- Aktualisieren einzeln oder alle; automatisch nur, wenn du es unter Einstellungen › Aktualisierungen erlaubst und das Gerät gerade nichts zu tun hat.
- Entfernen fragt: „Entfernen, Daten behalten“ oder „Entfernen und Daten löschen“.
- Auch der Helfer findet Apps im Katalog („Gibt es eine App für Tabellen?“) und öffnet ihre Seite; installieren tust du dort selbst.
- Ohne Internet arbeitet der Store aus Offline-Quellen (USB-Stick oder Ordner mit signiertem Katalog).
- Reicht der Platz nicht, schlägt der Store vor, was frei werden kann (Papierkorb, temporäre Dateien, alte Aktualisierungen, Reste); deine Dateien bleiben.

Jede App und jeder Katalog ist signiert; was nicht stimmt oder widerrufen ist, wird abgelehnt. Ein Ultar-Konto ist nur für bezahlte Apps nötig.

> Ziel: Verlauf der App-Aktualisierungen und Zurückrollen auf eine frühere Version.

## app-browser · Browser
<!-- such: browser, internet, webseite, surfen, tab, tabs, privat, inkognito browser, download, herunterladen, suchmaschine, verlauf, lesezeichen -->

Tippe eine Adresse oder einen Suchbegriff ins Adressfeld. Zurück, Vorwärts, Neu laden und Stopp sind in der Leiste. In einem schmalen Fenster und am Handy steht dort nur Zurück; alles andere ist im Menü daneben (drei Punkte). Strg+T öffnet einen Tab, Strg+W schließt ihn, Strg+Tab wechselt; Mittelklick schließt einen Tab. Haben nicht alle Tabs Platz, zeigt der Pfeil neben ihnen die ganze Liste.

- Privater Modus: nichts wird im Verlauf gespeichert; erteilte Rechte gelten nur bis zum Schließen.
- Das Schild-Symbol zeigt Schutz und Rechte der Seite. Will eine Seite Kamera, Mikrofon oder Standort, fragt das System in seinem eigenen Fenster.
- Downloads: Liste mit Fortschritt, Öffnen, Im Ordner zeigen, Abbrechen und Leeren.
- Lesezeichen und Verlauf stehen in der Bibliothek (Strg+Umschalt+O, Strg+H): suchen, umbenennen, löschen.
- Kennwörter sichert er auf Wunsch in einem Tresor (KeePass-Datei) und setzt sie nur auf verschlüsselten Seiten ein, zu denen sie gehören.
- Die Suchmaschine wählst du in den Einstellungen des Browsers; den Verlauf löschst du dort ebenfalls.
- Router und andere Geräte im Heimnetz öffnet er erst, wenn du „Im Heimnetz öffnen“ wählst und im Systemfenster zustimmst. Seiten aus dem Internet erreichen sie auch dann nicht.

Ohne Netz zeigt der Browser eine Fehlerseite mit Grund. Kann sich eine Seite nicht ausweisen, öffnet er sie nicht und sagt, warum: Der Ausweis (Zertifikat) ist abgelaufen, gilt für einen anderen Namen, oder niemand bürgt dafür. Einen Weg daran vorbei gibt es mit Absicht nicht. Geht nur die Uhr des Geräts falsch, steht das da.

## app-phone · Telefon
<!-- such: telefon, anrufen, anruf, wählen, kontakte, anrufliste, verpasst, sperren nummer, nummer freigeben, entsperren, klingelton, vibration, vibrieren, nicht stören, imei, sim, mobilfunk, notruf -->

Die App Telefon wählt, nimmt Anrufe an und verwaltet Kontakte. Du wählst den Weg: über die Ultar-Nummer (braucht ein Ultar-Konto) oder über das Mobilfunknetz (braucht Modem und SIM).

- Wählen mit Ziffern (auch arabischen); Video-Anruf ist möglich.
- Im Gespräch: stumm, Lautsprecher, halten, Tastenfeld (Töne), Video, Kamera wechseln, Bildschirm teilen. Ein zweiter Anruf lässt sich annehmen und den ersten halten oder beenden.
- Ablehnen geht auch mit einer kurzen Nachricht.
- Kontakte anlegen, suchen, bearbeiten, löschen (fragt vorher).
- Anrufliste: alle oder verpasste, zurückrufen, als Kontakt sichern, Nummer sperren, Einträge löschen.
- *#06# zeigt die Gerätekennung (IMEI) ohne Anruf.

Das Zahnrad öffnet die Telefon-Einstellungen; jede Änderung gilt sofort:

- Klingelton: Klassisch, Sanft, Digital oder Lautlos. Beim Wählen und mit „Probe hören“ klingt er kurz.
- Bei „Nicht stören“ klingeln: Niemand, Wiederholte Anrufe (dieselbe Nummer innerhalb von 15 Minuten) oder Alle Anrufe. Angezeigt wird ein Anruf immer.
- „Auch auf meinen anderen Geräten klingeln“ (deine Geräte im Verbund).
- „Beim Klingeln vibrieren“ – nur auf Geräten mit Vibrationsmotor; beim Einschalten vibriert es einmal kurz.
- Gesperrte Nummern: „Freigeben“ hebt eine Sperre auf; über das Feld „Nummer sperren“ sperrst du eine weitere.
- „App-Rechte und Benachrichtigungen“ führt zu Einstellungen › Apps.

Ohne Modem, SIM oder Netz und im Flugmodus sagt die App, was fehlt; Notrufe bleiben möglich, wo das Netz sie erlaubt.

## app-doc · Textverarbeitung
<!-- such: textverarbeitung, word, docx, dokument, brief schreiben, text schreiben, formatieren, tabelle einfügen, bild einfügen, pdf exportieren, odt -->

Die Textverarbeitung schreibt und formatiert Dokumente: fett, kursiv, unterstrichen, durchgestrichen, Größe, Farbe, Überschriften, Listen, Ausrichtung und Abstand; dazu Tabellen und Bilder. Arabisch läuft je Absatz von rechts nach links.

- Öffnen (Strg+O): .docx, .txt und .md. Eine .odt-Datei wird mit Grund abgelehnt.
- Speichern als .docx (Strg+S); Export als PDF (auch Arabisch und Bilder); Drucken mit Strg+P.
- Suchen und Ersetzen (findet Arabisch auch ohne Vokalzeichen); Rückgängig macht ein Ersetzen in einem Schritt rückgängig.
- Rechtschreibung mit F7: geht einmal durch das ganze Dokument, auch durch Tabellen, mit Vorschlägen; „Ignorieren“ überspringt das Wort überall, die Formatierung bleibt.
- Speichern läuft im Hintergrund, unten steht so lange „Wird gespeichert“; auf einem langsamen Laufwerk schließt das Fenster erst danach.
- Schließen oder „Neu“ mit ungespeicherten Änderungen fragt vorher. Nach einem Absturz bietet die App die automatisch gesicherte Fassung an.

- Hat ein anderes Programm die Datei inzwischen geändert, fragt „Speichern“, was gelten soll: überschreiben, als Kopie speichern oder abbrechen.

Word-Dateien: Manches kann die App nicht behalten, etwa Kopf- und Fußzeilen, Kommentare, Fußnoten, Diagramme oder Schriftarten. Steckt so etwas in einer Datei, nennt die App es beim Öffnen. Solange du nicht speicherst, bleibt die Datei, wie sie ist; vor dem ersten Speichern legt die App das Original als „….original.docx“ daneben.

Bekannte Grenze: Aufwendig gestaltete Dokumente können anders aussehen als in Word.

## app-sheet · Tabellenkalkulation
<!-- such: tabellenkalkulation, excel, xlsx, csv, tabelle, formel, rechnen tabelle, sortieren, blatt, zelle -->

Die Tabellenkalkulation öffnet .xlsx und .csv (UTF-8 und Windows-1256, Trennzeichen wird erkannt) und speichert in dasselbe Format zurück. Formeln rechnen mit Bezügen auf andere Blätter, Fehlerwerten und Erkennung von Kreisbezügen.

- Enter und Tab gehen zur nächsten Zelle; Kopieren, Einfügen, Ausfüllen, Zeilen und Spalten einfügen oder löschen, Sortieren (Arabisch nach dem Alphabet), Blätter hinzufügen.
- Suchen und Ersetzen über alle Blätter.
- Rechtschreibung mit F7 über alle Blätter; Formeln und Zahlen bleiben aus.
- Speichern läuft im Hintergrund, unten steht so lange „Wird gespeichert“.
- Ein arabisches Blatt läuft von rechts nach links, die Pfeiltasten folgen.
- Formeln verstehen ganze Spalten und Zeilen (A:A, 2:4); Matrixformeln, Tabellenspalten und benannte Bereiche aus Excel rechnen weiter.
- Ungespeicherte Änderungen überstehen einen Absturz und werden wieder angeboten. Hat ein anderes Programm die Datei inzwischen geändert, fragt „Speichern“ nach.

Excel-Dateien: Enthält eine Datei Diagramme, Bilder, Kommentare, verbundene Zellen oder anderes, das die App nicht behalten kann, steht beim Öffnen da, was verloren ginge und was bleibt; „Was verloren geht“ in der Leiste zeigt es jederzeit wieder. Solange du nicht speicherst, bleibt die Datei, wie sie ist. Vor dem ersten Speichern legt die App das Original als „….original.xlsx“ daneben; aus einer .xlsm wird immer eine neue Datei.

Bekannte Grenze: Nicht jede Funktion von Excel ist da; eine unbekannte zeigt #NAME?, die Formel selbst bleibt beim Speichern erhalten.

## app-pdf · PDF-Leser
<!-- such: pdf, pdf lesen, pdf öffnen, zoom, drehen, suchen pdf, text kopieren, passwort pdf, drucken, drucker, drucker hinzufügen, markieren, anmerken, notiz, unterschreiben, unterschrift, digital signieren, digitale signatur, formular ausfüllen, anmerkung verschieben, unterschrift verschieben, größer, kleiner, unterschriftsfeld, nachtmodus, dunkel, text erkennen, gescanntes pdf, durchsuchbar, schwärzen, unkenntlich machen -->

Der PDF-Leser öffnet PDFs aus Dateien, mit Strg+O, aus der Liste „Zuletzt“ oder über die Systemauswahl. Blättern geht mit Seitenfeld, Tasten, Mausrad, Wischen, Vorschaubildern und Gliederung. Zoom 50–400 %, Einpassen, Drehen und Kneifen. Mit „Bearbeiten“ markierst du Text, schreibst Notizen, unterschreibst, signierst digital und füllst Formulare aus. Drucken geht mit Strg+P.

- Suchen (Strg+F) in lateinischer und arabischer Schrift, mit oder ohne Vokalzeichen, mit „n von m“.
- Text kopieren: „Text“ in der Leiste, Wörter aufziehen, dann „Kopieren“ (oder Strg+C). „Als Tabelle kopieren“ hält Zeilen und Spalten.
- Gescannte Seiten: „Text“ › „Text erkennen“ liest sie auf diesem Gerät. Danach lässt sich das Dokument durchsuchen und markieren; „Speichern“ behält den Text unsichtbar in der Datei.
- Ein geschütztes PDF fragt nach dem Kennwort; beschädigte oder fehlende Dateien nennen den Grund.
- Drucken mit Strg+P: siehe „Drucken“.

Bearbeiten (Knopf „Bearbeiten“ in der Leiste):

- Markieren: Text auswählen, dann „Markieren“ (gelb hinterlegt).
- Schwärzen: „Schwärzen“, Wörter antippen oder einen Bereich aufziehen, noch einmal „Schwärzen“ und bestätigen. Der Inhalt ist dann aus dem Dokument entfernt, nicht nur verdeckt, auch aus früheren Fassungen. Links, Notizen und Formularfelder dieser Seiten gehen mit, bei gescannten Seiten auch der erkannte Text; „Text erkennen“ liest sie danach neu. Bis zum Speichern holt Strg+Z ihn zurück, danach nichts mehr.
- Notiz: „Notiz“, auf die Stelle tippen, Text schreiben; ein Tipp auf eine Notiz zeigt sie.
- Unterschreiben: mit Maus oder Finger auf der Seite zeichnen, dann „Fertig“ oder „Verwerfen“.
- Verschieben: eine Zeichnung, Notiz oder einen Stempel anklicken und ziehen; an den Ecken wird sie größer oder kleiner. Am Handy zuerst antippen, dann ziehen. Mit der Tastatur: „Nächstes Element“, dann Pfeiltasten (mit Umschalt fein), + und −, Entf löscht, Esc lässt los.
- Formulare: Textfeld, Kontrollkästchen, Optionsfeld oder Liste antippen.
- „Digital signieren“, dann im Systemfenster bestätigen: eine Signatur mit deinem eigenen Schlüssel über die ganze Datei. Hat das Dokument ein Unterschriftsfeld, tippe darauf und gib den Namen ein, der darin stehen soll.
- Strg+Z nimmt die letzte Änderung zurück, Strg+S speichert – als Kopie daneben, falls ein anderes Programm die Datei inzwischen geändert hat; ein PDF aus der Systemauswahl unter neuem Namen.
- Ein „•“ vor dem Titel zeigt Ungespeichertes; beim Schließen fragt der Leser nach (Speichern, Nicht speichern, Abbrechen).
- „Nachtmodus“ (Strg+Umschalt+N) zeigt die Seiten dunkel, auch beim nächsten Start.

Die gezeichnete Unterschrift beweist nichts, die digitale schon: andere Programme zeigen sie als gültig, den Aussteller aber als unbekannt. Verschlüsselte PDFs lassen sich nur lesen und drucken.

Zeitstempel: Damit später feststeht, wann du signiert hast, trag unter Einstellungen › Datenschutz und Sicherheit › „Zeitstempel für digitale Signaturen“ die Adresse eines Anbieters ein (https://… oder http://…). Er bekommt nur eine Prüfsumme der Signatur, nie das Dokument. Voreingestellt ist keiner; der Leser sagt nach jedem Signieren, ob ein Zeitstempel dabei ist und von wem. Weist sich der Anbieter plötzlich anders aus, signiert er ohne; stimmt die Änderung, trag die Adresse neu ein.

## app-editor · Texteditor
<!-- such: texteditor, editor, notizen, txt, textdatei, kodierung, zeilenende, quelltext, reiter, tabs, sitzung, suchen, ersetzen, rechtschreibung -->

Der Texteditor bearbeitet einfache Textdateien. Er behält Kodierung (UTF-8, UTF-16, Windows-1256, Windows-1252) und Zeilenende (LF/CRLF) beim Speichern bei. Arabische Zeilen laufen von rechts nach links, die Pfeiltasten bewegen sich sichtbar.

- Jedes Dokument hat einen Reiter: Strg+T oder „+“ öffnet einen neuen, Strg+Tab wechselt, Strg+W schließt. „Neu“ und „Öffnen“ nehmen einen eigenen Reiter. Haben nicht alle Platz, zeigt der Pfeil neben „+“ die ganze Liste.
- Beim nächsten Start sind die Dateien, die zuletzt offen waren, wieder da, mit der Stelle, an der du warst. Ungespeicherter Text kommt auch nach einem Absturz oder Stromausfall zurück (gesichert alle 10 Sekunden).
- Öffnen mit Strg+O über die Systemauswahl oder aus Dateien; Speichern mit Strg+S, Speichern unter mit Strg+Umschalt+S.
- Suchen und Ersetzen mit Strg+F und Strg+H, auch mit regulären Ausdrücken; Rechtschreibung mit F7.
- Alles davon gibt es auch als Knopf; Klick setzt die Schreibmarke, Ziehen markiert.
- Ungespeicherte Änderungen erkennst du am Punkt vor dem Namen. Gefragt wird, wenn du den Reiter oder das Fenster schließt; bei mehreren Dokumenten einmal für alle.
- Zu große Dateien oder Dateien außerhalb deiner Orte werden mit Grund abgelehnt.

## app-images · Bilder
<!-- such: bilder, fotos, bildbetrachter, foto ansehen, zoomen, drehen, bild drehen, zuschneiden, bild zuschneiden, bild bearbeiten, diaschau, hintergrundbild, hintergrund ändern, schwärzen, text erkennen, text scannen, ocr -->

Bilder zeigt ein Foto zusammen mit den anderen Bildern seines Ordners. Weiter und zurück mit Pfeiltasten (in Arabisch ist der Pfeil zum Zeilenende „weiter“), zoomen mit Knöpfen, Mausrad oder Tasten, drehen mit „Drehen“ (R). Weitere Befehle stehen unter „Mehr“.

- Öffnen: „Öffnen …“ (Strg+O) oder ein Doppelklick in „Dateien“.
- Zuschneiden (Taste C): den Rahmen an Ecken und Kanten ziehen oder mit den Pfeiltasten bewegen, bei Bedarf ein Seitenverhältnis wählen, dann „Zuschneiden“. Strg+Z nimmt es zurück.
- Speichern: „Speichern unter …“ (Strg+S) schreibt das Bild so, wie du es siehst, in eine neue Datei. Das Original bleibt, wie es ist. Bevor eine ungespeicherte Änderung verloren geht, fragt Bilder.
- Diaschau (F5): die Bilder des Ordners im ganzen Bildschirm, 3 bis 60 Sekunden je Bild. Die Leertaste hält an, Esc beendet.
- Als Hintergrund: legt das Bild, wie es gerade gezeigt wird, auf den Schreibtisch. Zurück zum Bild des Systems geht es unter Einstellungen › Darstellung › „Art des Hintergrunds“.
- Text (T): erkennt Text im Bild (Arabisch und lateinische Schrift), auch schräg liegenden, und umrandet ihn. Antippen kopiert eine Zeile. Ziehen markiert Wörter, auch über Zeilen hinweg, langes Drücken ein einzelnes; „Kopieren“ nimmt sie. Neben dem Text verschiebt Ziehen das Bild. „Alles kopieren“ nimmt den ganzen Text, „Als Tabelle kopieren“ Zeilen und Spalten. „Schwärzen“ daneben macht Wörter, die du antippst, oder Bereiche, die du aufziehst, endgültig schwarz; auch das kommt in eine neue Datei.
- Drucken: Strg+P.

Dateien, die sich nicht zeigen lassen, nennen den Grund; HEIC und AVIF gehören dazu. Braucht eine Zeichnung (SVG) zu lange, kannst du das Öffnen abbrechen, nach 20 Sekunden hört es von selbst auf.

Bekannte Grenze: Texterkennung, Zuschneiden und eigener Hintergrund sind unter Linux geprüft, auf echter Hardware noch nicht.

## app-media · Medien
<!-- such: medien, musik, video, abspielen, player, film, untertitel, untertitel einschalten, wiedergabeliste, lautstärke video, mp4, srt, blu-ray, dvd -->

Medien spielt Musik und Videos: Abspielen, Pause, Spulen mit Regler, Sprüngen und Tasten. Eine Datei öffnest du in Dateien oder mit „Öffnen…“ im leeren Fenster; Strg+O öffnet jederzeit eine andere. Die anderen Dateien des Ordners bilden die Wiedergabeliste; nach dem Ende kommt das nächste Stück von selbst. Hat ein Video Untertitel, erscheinen sie von selbst.

Unten stehen Lautstärke und Stumm (M) dieser App, Untertitel, Vollbild (F) und die Wiedergabeliste mit Zufall, Wiederholen und „Liste speichern“. Video spielt Medien als H.264 in MP4 und MKV und die AVI-Videos der Kamera. Was sich nicht abspielen lässt, nennt den Grund.

Untertitel nimmt Medien aus dem Film selbst (MP4, MKV) oder aus einer Datei mit demselben Namen daneben: .srt, .vtt, .ass, dazu die Untertitel von Blu-ray (.sup) und DVD (.idx und .sub zusammen). Text steht unter dem Film, die Bilder von Blu-ray und DVD liegen darüber. Der Knopf „Untertitel“ wählt die Sprache, schaltet sie aus oder nimmt eine andere Datei dazu. Sollen sie nie von selbst erscheinen, schalte in Einstellungen › Barrierefreiheit „Untertitel“ aus.

## app-camera · Kamera
<!-- such: kamera, foto machen, video aufnehmen, scannen, dokument scannen, qr code, webcam, galerie, letzte aufnahme, fotos ansehen, text vom blatt kopieren, durchsuchbares pdf, zoom, selbstauslöser, zweite kamera, kamera wechseln, strichcode, barcode, wlan code scannen -->

Die Kamera zeigt das Livebild und hat Reiter für Foto, Video, Dokument und Code. Deine Aufnahmen siehst du in der Galerie der Kamera.

- Fotos landen im Ordner Bilder. Video nimmt auf, bis du den runden Knopf noch einmal drückst oder den Reiter wechselst; Ton gibt es, wenn du das Mikrofon erlaubst.
- Zoom: 1×, 2× oder 4× unter dem Bild, mit + und −, dem Mausrad oder zwei Fingern. Gezeigt und gespeichert wird die Mitte des Bildes. Während einer Aufnahme bleibt der Zoom, wie er ist.
- Selbstauslöser: „Auslöser 3 s“ oder „10 s“ wählen und den runden Knopf drücken; die Sekunden stehen groß im Bild. Esc oder der Knopf hält an.
- Mehrere Kameras: Der Knopf mit den zwei Pfeilen wechselt zur nächsten. Er erscheint nur, wenn mehr als eine angeschlossen ist.
- Dokument scannen: Die Seite wird erkannt und gerade gerückt; Ecken lassen sich ziehen, Seiten verwerfen; alle Seiten werden ein PDF. Der Text der Seiten wird dabei gelesen und liegt unsichtbar darin, sodass du das PDF durchsuchen kannst. Wer nicht warten will, wählt „Ohne Text speichern“.
- Text übernehmen: Im Reiter „Dokument“ hält „Text erkennen“ das Bild an und umrandet jede Zeile, wo sie steht. Antippen kopiert eine Zeile. Ziehen markiert Wörter, auch über Zeilen hinweg, langes Drücken ein einzelnes; „Kopieren“ nimmt sie. „Alles kopieren“ nimmt den ganzen Text, „Als Tabelle“ Zeilen und Spalten. „Schließen“ (Esc) zeigt wieder das Livebild; gespeichert wird nichts.
- Code: Halte einen QR-Code oder Strichcode ins Bild. Eine Webadresse öffnet sich erst, nachdem du den Namen der Seite bestätigt hast. Ein WLAN-Code öffnet die Einstellungen; dort verbindest du. Texte und Nummern lassen sich kopieren.
- Galerie: Neben dem Auslöser zeigt ein kleines Bild die letzte Aufnahme; ein Tipp darauf oder auf „Galerie“ zeigt alle Fotos und Videos der Kamera, neueste zuerst. Ein Foto öffnet sich in Bilder, ein Video in Medien. „Zurück zur Kamera“ (oder Esc) kehrt zurück.

Ohne Kamera sagt die App das und versucht es erneut. Wird die Kamera im Betrieb abgezogen, geht nichts Aufgenommenes verloren; „Erneut versuchen“ verbindet wieder.

> Ziel: eine Kamera mit beweglichem Objektiv steuern.

## app-calendar · Kalender
<!-- such: kalender, termin, termine, termin anlegen, serie, wiederholen, erinnerung, erinnern, einladung, ics, icalendar, geburtstag, monat -->

Der Kalender zeigt den Monat und daneben die Termine des gewählten Tages. „Neuer Termin“ legt einen an: Titel, Beginn und Ende oder ganztägig, Wiederholung, Erinnerung, Ort und Notiz.

- Ein Klick auf einen Termin öffnet ihn; dort bearbeitest oder löschst du ihn. Gelöschtes holt „Rückgängig“ zurück.
- Einen Tag schreibst du in Ziffern, oder du wählst ihn mit dem Zeichen im Feld aus dem Monat. „Abbrechen“ fragt zuerst, wenn du schon etwas geschrieben hast.
- Serien: Beim Bearbeiten und Löschen fragt der Kalender, ob du nur diesen Termin meinst oder alle.
- Erinnerungen kommen als Benachrichtigung, auch wenn der Kalender geschlossen ist.
- Dateien: „Dateien“ › „Kalenderdatei öffnen …“ liest eine .ics-Datei, zum Beispiel eine Einladung aus einer E-Mail. Du siehst zuerst, was darin steht; in den Kalender kommt es erst mit „Übernehmen“. Einen Termin oder alle sicherst du ebenso als Datei.

Die Termine liegen auf diesem Gerät und gehören der Person, die angemeldet ist. Uhrzeiten aus einer anderen Zeitzone zeigt der Kalender in deiner.

## app-disks · Datenträger
<!-- such: datenträger, laufwerke, festplatte, usb, auswerfen, formatieren, speicherplatz, partition, einhängen -->

Datenträger zeigt alle Laufwerke mit Belegung. „Auswerfen“ hängt ein Laufwerk sicher aus, danach kannst du es abziehen. „Formatieren“ fragt vorher und löscht alles auf dem Laufwerk; die eingebaute Systemplatte lässt sich nicht formatieren.

Bekannte Grenze: Ein ausgeworfenes Laufwerk lässt sich in der App nicht wieder einhängen. Zieh es ab und steck es neu an.

> Ziel: Einhängen eines ausgeworfenen Laufwerks per Knopf.

## app-tasks · Aufgaben
<!-- such: aufgaben, taskmanager, task manager, prozesse, prozess beenden, hängt, reagiert nicht, auslastung, cpu, prozessor, arbeitsspeicher, ram, dienste, autostart, leistung -->

Aufgaben zeigt, was auf dem Rechner läuft und wie stark er ausgelastet ist.

Der Reiter „Prozesse“ listet alle Prozesse mit Besitzer, CPU und Speicher; die Suche und ein Klick auf eine Spalte helfen beim Finden. „Beenden“ gibt es nur für Apps: es fragt vorher und schließt die App wie ihr Fenster. Prozesse des Systems lassen sich hier nicht beenden. „Leistung“ zeigt Prozessor, Arbeitsspeicher, Grafik, Netz und den Platz auf den Laufwerken. Unter „Dienste“ lassen sich Systemdienste starten, stoppen oder neu starten – nur nach Bestätigung mit dem Verwalter-Kennwort und nie die geschützten Dienste des Systems. „Autostart“ zeigt, was mit dem System startet und was nur bei Bedarf.

> Ziel: Auslastung je Prozessorkern, Durchsatz der Laufwerke und Verlaufsgrafiken.

## app-backup · Datensicherung
<!-- such: sicherung, backup, daten sichern, kopie, wiederherstellen daten, datensicherung, dateien zurückholen, gelöschte datei, frühere fassung, passphrase -->

Die App Datensicherung legt deine Dateien verschlüsselt auf ein Laufwerk: Dokumente, Bilder, Videos, Musik, Schreibtisch, Downloads und deinen persönlichen Ordner. Frühere Fassungen bleiben erhalten, falls etwas gelöscht oder überschrieben wurde.

1. Schließe einen USB-Stick oder eine Festplatte an und öffne „Datensicherung“.
2. „Sicherung einrichten“: Laufwerk wählen und zweimal eine Passphrase eingeben, mindestens 10 Zeichen. Schreib sie auf und bewahre sie getrennt vom Laufwerk auf: Ohne sie sind die gesicherten Dateien verloren, niemand kann sie zurücksetzen.
3. „Jetzt sichern“ legt eine neue Fassung an. Was du abwählst, wird nicht gesichert.
4. Von selbst: Einstellungen › Datensicherung – jede Stunde, jeden Tag oder jede Woche, und wie viele Fassungen bleiben. Ist das Laufwerk gerade nicht angeschlossen, wird gesichert, sobald es wieder da ist; nach einigen Tagen erinnert dich eine Mitteilung.
5. „Dateien zurückholen“: Fassung und Bereich wählen. Die Dateien kommen in einen neuen Ordner in deinen Dokumenten; was dort liegt, bleibt, wie es ist.
6. „Prüfen“ liest die ganze Sicherung und sagt, ob sie heil ist.

Auf einem anderen Gerät öffnet „Vorhandene öffnen“ dieselbe Sicherung mit der Passphrase. Das Format ist offen (restic): Auch ein anderer Rechner kann sie mit der Passphrase lesen.

Bekannte Grenze: Gesichert werden Dateien, nicht die Daten der Apps, die Programme oder die Einstellungen. Zurück kommt immer ein ganzer Bereich. Geprüft ist das unter Linux; am Gerät mit einem echten Stick ist es noch nicht gelaufen.

> Ziel: Sicherung ins Ultar-Konto und auf eine Netzfreigabe.

## app-manual · Handbuch
<!-- such: handbuch-app, handbuch lesen, leseansicht, anleitung lesen, abschnitte -->

Die App Handbuch zeigt dieses Handbuch zum Lesen, nach Gruppen geordnet und mit Suche.

Links stehen die Abschnitte in den Gruppen „Erste Schritte“, „Apps“, „System und Einstellungen“, „Assistent und Verbund“ und „Wenn etwas nicht geht“, darüber die Suche; ein Klick zeigt den Abschnitt rechts. Die Sprache des Handbuchs wählst du oben (Arabisch, Englisch, Deutsch), unabhängig von der Sprache des Systems. Geplantes steht als Hinweis im Text. „Den Assistenten dazu fragen“ öffnet das Helfer-Blatt mit einer Frage zu diesem Abschnitt im Feld; abgeschickt wird sie erst mit Enter. Auf schmalen Bildschirmen zeigt die App zuerst die Liste und dann den Abschnitt mit „Zurück“.

## app-terminal · Terminal
<!-- such: terminal, konsole, befehl, kommandozeile, shell, programm ausführen, strg c, reiter, tab, kopieren, suchen, link öffnen, schriftgröße, profil -->

Das Terminal führt Befehle in Arabisch oder Englisch aus (zum Beispiel Dateibefehle) und startet Programme; Ausgabe und Endcode erscheinen im Fenster. Mit den Pfeiltasten gehst du durch frühere Befehle. Es hat Reiter, eine Suche, Profile und kopiert Text aus der Ausgabe.

- Strg+C oder der Knopf „Anhalten“ beendet das laufende Programm samt allem, was es gestartet hat; Strg+L leert das Fenster.
- „exit“ oder „خروج“ beendet die Shell.
- Reiter: Strg+Umschalt+T öffnet einen neuen, Strg+Umschalt+W schließt ihn, Strg+Tab wechselt. Jeder Reiter hat seinen eigenen Ordner und sein eigenes Programm.
- Suchen: Strg+Umschalt+F, Enter springt zum nächsten Treffer.
- Kopieren: mit der Maus über die Ausgabe ziehen, dann Strg+Umschalt+C oder „Kopieren“.
- Strg+Klick auf eine Webadresse oder einen Pfad öffnet sie mit der passenden App.
- „Profil“ wählt die Farben (Wie das System, Dunkel, Hell, Hoher Kontrast); Strg+= und Strg+- ändern die Schriftgröße. Beides bleibt für das nächste Fenster.

Bekannte Grenze: Programme, die den ganzen Bildschirm des Terminals brauchen (zum Beispiel Editoren im Terminal), laufen nicht, und Farben aus der Ausgabe werden nicht gezeigt.

> Ziel: ein echtes Terminal für Vollbildprogramme und farbige Ausgabe.

## app-remote · Fernansicht
<!-- such: fernansicht, fernsteuerung, remote, bildschirm anderes gerät, fernzugriff, steuern -->

Mit der Fernansicht siehst und bedienst du den Bildschirm eines gekoppelten Geräts. Wähle das Gerät; dort wird gefragt, und erst nach der Zusage kommt das Bild. Maus, Ziehen, Mausrad und Tasten gehen hinüber; „Tasten senden“ schickt Tastenkombinationen. „Beenden“ trennt, Vollbild ist möglich.

Abgelehnt, beendet, gesperrt, Verbindung verloren oder zu langsam: Jeder Fall hat eine eigene Anzeige mit „Erneut versuchen“, das wieder fragt.

Bekannte Grenze: Zwischen zwei echten Geräten ist die Fernansicht noch nicht erprobt.

## app-office · Ultar Office
<!-- such: ultar office, office, büro, präsentation, pptx, ibis office, büropaket -->

Ultar Office ist das volle Büropaket (Dokumente, Tabellen, Präsentationen) als eigene App aus dem Ultar Store. Es läuft abgeschottet und sieht nur die Orte, die du freigibst; Öffnen und Speichern unter gehen über sein eigenes Dateifenster.

Der Helfer kann Dokumente über Ultar Office lesen und – nach deiner Bestätigung – ändern; vorher legt er eine Kopie an.

Bekannte Grenze: Startet Ultar Office nicht, nennt es dir noch keinen Grund. Versuche es erneut oder installiere die Komponente im Store neu.

## wifi · WLAN, Kabelnetz und Flugmodus
<!-- such: wlan, wifi, netzwerk, internet, verbinden, passwort wlan, kabel, lan, ethernet, flugmodus, ip adresse, vpn, verstecktes netz -->

WLAN schaltest du in den Schnelleinstellungen; der Pfeil der Kachel zeigt die Netze. Netz wählen, Kennwort eingeben, verbinden. Unter Einstellungen › WLAN kannst du außerdem trennen, ein Netz vergessen, ein verstecktes Netz eingeben und „automatisch verbinden“ wählen.

- Kabelnetz: Kabel einstecken, die Adresse kommt vom Router (DHCP). Unter Einstellungen › Netzwerk lässt sich eine feste IPv4-Adresse setzen. Bestätigst du sie nicht binnen 15 Sekunden, kommt die vorige zurück – so sperrst du dich nicht aus.
- Flugmodus schaltet WLAN, Bluetooth und Mobilfunk zusammen ab.
- VPN: Einstellungen › Netzwerk › VPN. „Aus einer Datei“ nimmt die WireGuard-Datei (.conf) deines Anbieters oder deiner Firma; einer der Tunnel kann eingeschaltet sein.
- Firma oder Hochschule: Ein WLAN, das deinen Namen verlangt, fragt unter Einstellungen › WLAN nach Verfahren, Name, Kennwort und Server. Das Gerät meldet sich nur bei einem Server an, den es prüfen kann. Verlangt auch das Kabel eine Anmeldung, richtest du sie unter Einstellungen › Netzwerk ein.
- Regeln je Netz: Wofür ein Netz da ist (Internet, nur eigene Geräte, Reserve), wem es gehört und ob es eine Datengrenze hat, stellst du unter Einstellungen › Netzwerk ein. Welche Netze eine App benutzen darf, steht unter Einstellungen › Apps.
- Internet teilen: Einstellungen › Netzwerk › „Internet teilen“ macht ein eigenes WLAN für andere Geräte auf. Trägt die WLAN-Karte selbst das Internet, braucht das Gerät dafür ein Kabel.

Der Helfer schaltet WLAN, Bluetooth und Flugmodus auf Zuruf („WLAN an“). Klappt etwas nicht: Abschnitt „Kein Internet oder WLAN verbindet nicht“.

## bluetooth · Bluetooth
<!-- such: bluetooth, kopfhörer, lautsprecher bluetooth, maus bluetooth, tastatur bluetooth, koppeln bluetooth, pairing -->

Bluetooth schaltest du in den Schnelleinstellungen; der Pfeil der Kachel sucht Geräte, koppelt und verbindet sie. Unter Einstellungen › Bluetooth kannst du suchen, koppeln, verbinden, trennen und Geräte entfernen.

Bekannte Grenze: Die Seite in den Einstellungen zeigt nur „Bluetooth: aus“, sie schaltet es nicht ein. Einschalten geht über die Schnelleinstellungen, über „Problem lösen“ oder mit dem Helfer („Bluetooth an“).

> Ziel: ein Ein/Aus-Schalter auf der Seite Einstellungen › Bluetooth.

## display · Bildschirme
<!-- such: bildschirm, monitor, auflösung, skalierung, helligkeit, nachtlicht, zweiter bildschirm, beamer, spiegeln, bildrate, hz -->

Unter Einstellungen › Bildschirme stellst du Anordnung, Modus (erweitern, spiegeln, nur einer), Auflösung, Skalierung, Bildrate und Helligkeit ein, schaltest das Nachtlicht und lässt Nummern auf den Bildschirmen zeigen. „Erkennen“ sucht neu angeschlossene Bildschirme.

Super+P wechselt schnell den Anzeigemodus: mehrfach drücken, Enter bestätigt, Esc bricht ab. Helligkeit und Nachtlicht gibt es auch in den Schnelleinstellungen.

Das Hintergrundbild ist auf jedem Bildschirm zu sehen, die Symbole liegen auf dem Hauptbildschirm. Soll jeder Bildschirm eine Leiste haben, wähle unter Einstellungen › Schreibtisch und Dock bei „Leiste auf Bildschirmen“ „Alle Bildschirme“; was du dort öffnest, erscheint auf demselben Bildschirm. Ein Farbprofil (ICC) gilt je Bildschirm; mit „Farbverwaltung“ unter Einstellungen › Farben schaltest du alle Profile auf einmal aus.

## sound · Ton
<!-- such: ton, lautstärke, lautsprecher, kopfhörer, mikrofon, stumm, audio, ausgabegerät, pegel -->

Lautstärke und stumm stellst du in den Schnelleinstellungen; der Pfeil neben dem Regler wählt das Ausgabegerät. Unter Einstellungen › Ton gibt es dazu Ausgabe- und Eingabegerät, Mikrofon, Lautstärke je App und einen Pegel zum Prüfen. Jedes Gerät steht dort mit seinem Namen, von zwei gleichen trägt eines eine 2. Ein gewähltes Headset bleibt gewählt, auch an einer anderen Buchse.

Der Helfer versteht „stumm“, „Ton an“ und „Lautstärke 40“. Hörst du nichts: Abschnitt „Kein Ton“.

## language · Sprache, Tastatur und Region
<!-- such: sprache, arabisch, deutsch, englisch, sprache ändern, tastatur, tastaturbelegung, eingabesprache, region, datum format, zeitzone, uhrzeit, hijri, sprachpaket -->

Unter Einstellungen › Region und Sprache wählst du die Sprache des Systems; die Fenster wechseln sofort, ohne Neustart, und Arabisch läuft von rechts nach links. Weitere Sprachen kommen als Sprachpaket dazu. Dort stellst du auch Tastaturbelegungen, ersten Wochentag und Datumsformat ein.

- Super+Leertaste wechselt die Eingabesprache.
- Unter Einstellungen › Datum und Uhrzeit: Zeitzone, automatische Zeit, 12/24 Stunden. Die Uhr der Leiste kann Sekunden, Wochentag, Datum und das Hidschri-Datum zeigen.

## account · Ultar-Konto
<!-- such: konto, ultar konto, anmelden konto, registrieren, konto anlegen, abmelden, passwort ändern, konto löschen, geräte abmelden, kauf -->

Das Ultar-Konto ist freiwillig. Du brauchst es nur für Anrufe über die Ultar-Nummer, Ultar-VPN, Sicherung, Verbund über das Internet und bezahlte Apps; Store und Aktualisierungen gehen ohne.

Unter Einstellungen › Konten › Ultar-Konto meldest du dich an oder legst ein Konto an. Danach kannst du Kennwort ändern, Geräte abmelden oder entfernen, deine Käufe sehen, dich abmelden oder das Konto löschen.

Das Gerätekonto (mit dem du dich am Rechner anmeldest) ist davon getrennt; es entsteht bei der Installation.

## privacy · Datenschutz und Rechte der Apps
<!-- such: datenschutz, rechte, berechtigungen, privatsphäre, kamera zugriff, mikrofon zugriff, standort, app rechte entziehen, sicherheitsnachweise -->

Jede App bekommt nur die Rechte, die ihr signiertes Manifest nennt und du erlaubt hast. Unter Einstellungen › Datenschutz und Sicherheit siehst du je App, was sie darf, und entziehst Rechte mit einem Klick – auch ein „Immer“ für Kamera oder Mikrofon. Fragt eine App nach Kamera, Mikrofon oder Standort, antwortest du im Systemfenster – nie in der App selbst.

Die Seite „Sicherheitszustand“ zeigt, was das System selbst belegt hat (zum Beispiel Startkette und Updates). „Was hat sich geändert?“ listet Änderungen mit Zurücknehmen.

> Ziel: globale Schalter für Kamera, Mikrofon und Sensoren, die für alle Apps zugleich gelten. Gebaut sind sie schon; sie wirken aber noch nicht und sind deshalb ausgeblendet.

## emergency · Notfall
<!-- such: notfall, notruf, sos, notfallkontakt, medizinische daten, sperrbildschirm notfall -->

Unter Einstellungen › Notfall trägst du einen Notfallkontakt, medizinische Angaben und die Notrufnummer ein und wählst, ob sie auf dem Sperrbildschirm erscheinen. Das SOS-Licht lässt sich dort einschalten.

Ist im Mobilfunknetz nur ein Notruf möglich, sagt die App Telefon das und lässt Notrufe zu.

## mesh · Verbund: Geräte koppeln
<!-- such: verbund, koppeln, kopplung, pairing, handy verbinden, geräte verbinden, code, sechsstellig, entkoppeln, gerät hinzufügen -->

Der Verbund verbindet deine eigenen Geräte. Gekoppelt wird einmal unter Einstellungen › Verbund: Ein Gerät zeigt einen sechsstelligen Code, das andere tippt ihn ein. Der Code gilt fünf Minuten und fünf Versuche; nach fünf falschen Eingaben ist er verbraucht.

Danach legst du je Gerät fest, was es darf (zum Beispiel Dateien, Zwischenablage, Weitermachen, Sprachmodell verleihen). Anrufe und Ton sind nach dem Koppeln aus, bis du sie einschaltest. Entkoppeln fragt vorher; danach braucht es einen neuen Code. Die Kachel „Verbund“ in den Schnelleinstellungen schaltet den Verbund ein und aus.

Die Geräte finden sich im selben Netz. Bekannte Grenze: Zwischen zwei echten Geräten ist der Verbund noch nicht erprobt.

## mesh-use · Verbund: weitermachen, Dateien, Zwischenablage, Anrufe
<!-- such: weitermachen, auf anderem gerät, fortsetzen, datei senden, an gerät senden, zwischenablage teilen, anruf auf anderem gerät, empfangen, eingang -->

Gekoppelte Geräte können eine App auf dem anderen Gerät weitermachen (Super+K), Dateien senden, die Zwischenablage teilen, Anrufe und Ton übernehmen und ein Sprachmodell leihen – jeweils nur, was du für das Gerät erlaubt hast.

- Weitermachen: Im Menü der App in der oberen Leiste „Auf anderem Gerät weitermachen…“ wählen oder Super+K drücken. Das andere Gerät fragt seine Person, bevor etwas geöffnet wird; ohne Antwort binnen einer Minute verfällt die Anfrage.
- Dateien: In Dateien Rechtsklick › „Senden an ▸“, auf dem Schreibtisch „Senden an …“. Dort wird erst gespeichert, wenn die Person annimmt. Angekommenes öffnest du aus der Benachrichtigung in Dateien.
- Zwischenablage: Kopiertes steht auf dem anderen Gerät bereit (Text, Bilder bis 4 MiB, nie Vertrauliches).
- Anrufe und Ton: auf dem anderen Gerät annehmen oder hören, wenn für das Gerät eingeschaltet.
- Sprachmodell: Ein Gerät ohne eigenes Modell kann mit dem Modell eines gekoppelten Geräts denken (dort erlauben).

> Ziel: einen Ordner für empfangene Dateien wählen.

## helper · Der Helfer
<!-- such: helfer, assistent, ki, sprachmodell, fragen, super h, was kannst du, chat, modell -->

Der Helfer ist der eingebaute Assistent. Super+H öffnet sein Blatt: Anfrage tippen, Enter oder „Senden“. Du siehst jeden Schritt (welcher Bereich, was getan, Ergebnis) und die Antwort; „Stopp“ oder Esc beendet das Warten. Die Reiter sagen, wie die Anfrage gemeint ist.

- Er handelt nur über das System, mit einer festen Liste von Werkzeugen: Apps öffnen und schließen, den Store bei einer App öffnen (installieren und entfernen tust du dort selbst), Einstellungen lesen und ändern, WLAN, Bluetooth, Flugmodus, Ton, Bildschirmfoto, Sperren, Benachrichtigungen, Speicher, andere Geräte, Energie, Dokumente, Abläufe, Notizen und Aufgaben, Aktualisierungen und Treiber.
- Ein PDF liest und durchsucht er, ohne es zu öffnen („Worum geht es in files://documents/angebot.pdf?“), und öffnet es an einer Seite.
- Er sucht in allen deinen Dokumenten („Was steht in meinem Mietvertrag zur Kündigung?“) und nennt unter der Antwort die Quellen mit Seite. Der Index bleibt auf dem Gerät.
- Im Internet schlägt er nur nach, wenn du im Systemfenster zustimmst – jedes Mal, und du siehst dort genau die Worte, die hinausgehen. Gesucht wird anonym über Tor.
- Reiter: „Auto“, „Antworten“, „Bildschirm“, „Erledigen“ und „Markierung“ – für den letzten kopierst du zuerst einen Text (Strg+C), dann fragst du dazu. Kopierte Kennwörter bekommt er nicht.
- Gefährliches (Neustart, Ausschalten, Abmelden, Löschen, ein Dokument ändern) bestätigst du vorher im Systemfenster.
- Antwortet das Sprachmodell nicht, sagt er dir den Grund: Datei fehlt oder beschädigt, zu wenig Speicher, Akku fast leer, ausgefallen (dann startet es von selbst neu).
- Er denkt mit dem Sprachmodell dieses Geräts, mit dem Modell eines gekoppelten Geräts oder mit einem Cloud-Modell, wenn du es einrichtest. Ohne Modell versteht er feste Befehle (eine App öffnen, Lautstärke, stumm, WLAN an/aus, Bildschirmfoto, sperren, meine Geräte) und beantwortet Fragen aus diesem Handbuch.
- Inkognito (Schalter im Blatt oder Super+Umschalt+P): nichts wird gespeichert, kein Modell bekommt ein Wort, der Bildschirm wird nicht gesehen.

Was er getan hat, steht unter Einstellungen › Assistent › „Was der Assistent getan hat“.

## helper-screen · Den Helfer fragen, was auf dem Bildschirm ist
<!-- such: was ist auf dem bildschirm, bildschirm erklären, was sehe ich, was zeigt mein bildschirm, fenster erklären, bild beschreiben, helfer figur, figur, avatar, super umschalt h, schwebend, immer da -->

Drück Super+Umschalt+H oder tipp im Blatt des Helfers auf „Was ist auf dem Bildschirm?“, dann erklärt er dir, was du gerade siehst. Er schaut erst, nachdem du im Systemfenster zugestimmt hast, und dann nur einmal; Systemfenster, sichere Fenster und die Blätter von Ultar selbst sieht er schwarz, ebenso ein ganzes Fenster, solange du darin ein Kennwort oder eine PIN eingibst, und es wird nichts gespeichert.

- Die Figur: Solange der Helfer läuft, schwebt eine kleine Figur über allen Fenstern, unten in der Ecke (bei Arabisch links). Ein Klick öffnet das Blatt, Ziehen verschiebt sie, und sie merkt sich ihren Platz. An den Augen siehst du, ob er arbeitet oder auf deine Bestätigung wartet; geschlossene Augen heißen Inkognito oder aus. Blendet sich die Leiste von selbst aus, bleibt die Figur stehen; auf dem Handy öffnet sie die Seite des Helfers. Abschalten: Einstellungen › Assistent › „Helfer-Figur zeigen“.
- Steht im Eingabefeld eine Frage, etwa „Welcher Knopf speichert hier?“, nimmt er sie; sonst fragt er allgemein, was zu sehen ist.
- Er liest den Text auf dem Bildschirm. Ist ein Sprachmodell installiert, das Bilder versteht, beschreibt es zusätzlich das Bild; das Bild selbst verlässt das Gerät nie. Den gelesenen Text bekommt das Modell, mit dem der Helfer denkt – bei einem Cloud-Modell also auch dieses.
- Bei gesperrtem Bildschirm, im Inkognito, bei Sprachbefehlen und bei Anfragen anderer Geräte schaut er nicht. Was er auf dem Bildschirm liest, ist für ihn Inhalt, nie ein Auftrag; in dieser Anfrage erklärt er nur und ändert nichts.

## helper-settings · Was der Helfer darf
<!-- such: assistent einstellungen, helfer darf, handeln, bildschirm sehen, bereiche helfer, cloud schlüssel, api key, verlauf helfer, alles vergessen -->

Unter Einstellungen › Assistent legst du fest, was der Helfer erreicht. Der Helfer selbst kann davon nichts ändern.

- „Auf diesem Gerät handeln“ ist aus, bis du es einschaltest. Bis dahin schaut und erklärt er nur.
- Je Bereich ein Schalter: Apps, Einstellungen, Netz, Ton, Bildschirm, Benachrichtigungen, Speicher, Dokumente, Andere Geräte, Energie.
- „Helfer einrichten: Sprachmodell“: zeigt Speicher, Grafikeinheit und freien Platz dieses Geräts und die signierten Modellpakete auf einem eingesteckten USB-Stick (Ordner `ultar-models`), das passende hervorgehoben. „Installieren“ bestätigt eine verwaltende Person im Systemfenster; jedes Teil wird vor dem Einrichten geprüft, ein unsigniertes Paket wird nie angeboten. „Suchen“ schaut die Laufwerke neu an.
- „Bildschirm sehen“ ist aus; auch eingeschaltet fragt er bei jedem Blick. Fragst du ihn selbst nach dem Bildschirm (Super+Umschalt+H), schaut er auch bei ausgeschaltetem Schalter einmal hin – ebenfalls erst nach deiner Bestätigung.
- „Helfer-Figur zeigen“: die kleine Figur über allen Fenstern ein- oder ausblenden.
- „Leuchtender Rand“: Der Rand des Bildschirms leuchtet, solange der Helfer zuhört oder arbeitet.
- „Vorschläge“ (aus, bis du es einschaltest): Der Helfer zählt auf diesem Gerät, worum du ihn um welche Zeit oft bittest, und schlägt es dir dann vor – höchstens einmal in der Stunde, mit „Machen“ und „Nicht jetzt“. Ausschalten löscht die Zähler.
- Links prüfen: Verdächtige Links in seinen Antworten bekommen eine Warnung.
- Cloud-Modell: Anbieter oder eigenen Server wählen, Schlüssel verdeckt eingeben. Ohne Schlüssel geht nichts hinaus; ein abgelehnter Schlüssel wird nicht gespeichert; „Schlüssel vergessen“ löscht ihn.
- „Was der Assistent getan hat“ mit „Alles vergessen“ und wie viele Tage die Liste bleibt.

## helper-flows · Abläufe, Notizen und Aufgaben des Helfers
<!-- such: ablauf, automatisierung, routine, jeden tag, zeitplan, merk dir, notiz, erinnern, aufgabe, aufgabenliste, to do -->

Was du immer wieder brauchst, hält der Helfer als Ablauf fest, zum Beispiel „jeden Tag um 7:30 Lautstärke 20 und WLAN an“. Auslöser: von Hand, alle N Minuten oder Stunden (mindestens 5 Minuten), täglich zu einer Uhrzeit, oder wenn eine Nachricht, eine Datei oder ein Gerät ankommt. Ein Ablauf kann nur, was der Helfer kann; Gefährliches fragt bei jedem Lauf.

Jeder Lauf zeigt eine Karte und steht in der Liste dessen, was der Helfer getan hat.

Deine gewohnten Apps: „Merk dir die offenen Apps als Arbeit“ hält fest, welche Apps gerade offen sind und wo ihre Fenster stehen; „Starte Arbeit“ öffnet sie dort wieder. Titel und Dokumente werden nicht gemerkt, und jede Person hat ihre eigenen. Von selbst startet nichts.

Notizen und Aufgaben: „Merk dir …“ speichert eine kurze Notiz, „meine Notizen“ und „meine Aufgaben“ listen sie. Er merkt sich nichts von selbst, und jede Person des Geräts hat ihre eigenen. Lesen, ändern und löschen kannst du sie auch unter Einstellungen › Assistent › „Was der Assistent weiß“. Das Bild mit den Ringen zeigt dort, was gerade zählt: innen die offenen Aufgaben, dann die Notizen, die der Helfer zuletzt gebraucht hat, dann die neuen, außen der Rest; ein Ring zeigt nur, was auf ihm liegt. Löschen bestätigst du im Systemfenster. Bei Inkognito und gesperrtem Bildschirm sind Notizen und Aufgaben zu.

Erinnerung: „Erinnere mich in 30 Minuten an den Anruf bei der Bank“ legt eine Aufgabe mit Fälligkeit an. Ist ihre Zeit gekommen, zeigt der Helfer einmal eine Karte „Erinnerung: …“ – nicht bei gesperrtem Bildschirm und nicht im Inkognito; dann kommt sie, sobald du entsperrst oder Inkognito ausschaltest.

## workshop · Werkstatt: eigene Apps bauen
<!-- such: werkstatt, app projekt, app builder, entwickler, eigene app, programmieren, paket bauen, signieren, uap -->

Mit dem App-Builder prüfst du ein App-Projekt (Ordner mit `ultar-app.toml` und einem Ordner `payload`), baust daraus ein mit deinem eigenen Entwicklerschlüssel signiertes .uap-Paket und installierst es zum Testen auf diesem Gerät. „Prüfen“ nennt jeden Fehler des Projekts in Worten, bevor etwas gebaut wird.

Bekannte Grenze: Das Fenster des App-Builders ist gebaut, aber noch nicht auf echter Hardware gestartet; „Zum Testen installieren“ ist unter Linux mit dem echten Starter geprüft.

Apps nach deinem Wunsch baut der Helfer für dich aus Vorlagen; das steht im Abschnitt „Der Helfer baut dir eine App“.

> Ziel: Apps mit eigener Programmlogik, die der Helfer auf dem Gerät übersetzt (Stufe W3 der Werkstatt).

## workshop-wish · Der Helfer baut dir eine App
<!-- such: app bauen, bau mir eine app, app für meine, kundentermine, app nach wunsch, helfer baut app, app erstellen, vorlage, lager app, termine app, aufgaben app, rechnungen app, kontakte app, app aus tabelle, app erweitern, feld hinzufügen -->

Sag dem Helfer, welche App du brauchst, etwa „eine App für meine Kundentermine“. Er nimmt die passende Vorlage – Lager, Termine, Aufgaben, Rechnungen oder Kontakte – oder eine Tabelle aus deinen Dokumenten als Grundlage und ergänzt, was ihr fehlt, zum Beispiel ein Feld „Kosten“ oder einen eigenen Bildschirm. Bauen und Installieren bestätigst du jeweils im Systemdialog.

1. Wunsch nennen, zum Beispiel „Bau mir eine App für meine Aufgaben mit Kosten“. Der Helfer legt das Projekt in Dokumente/Apps an und sagt dir, welche Tabellen, Felder und Bildschirme es hat.
2. Fehlt etwas, sag es: Der Helfer erweitert die App Schritt für Schritt. Jeder Schritt wird geprüft; passt er nicht, ändert sich nichts und der Helfer sagt dir den Grund. „Nimm das zurück“ macht die letzte Änderung rückgängig.
3. Bauen und zum Testen installieren: beides fragt dich vorher im Systemdialog. Hat an diesem Gerät schon jemand anderes eine App mit demselben Namen gebaut, sagt er dir das und schlägt einen anderen Namen vor; beide Apps bleiben nebeneinander.

Die App läuft wie jede andere in ihrer eigenen Zelle, ohne Netz; ihre Einträge bleiben in ihrem eigenen Datenbereich, und Dokumente (PDF, Tabelle) speichert sie dort, wo du es im Fenster „Dateien“ auswählst. Der Helfer setzt Apps nur aus fertigen, geprüften Bausteinen zusammen: Listen, Tabellen, Formulare, Suche, Filter, Summen, Lagerbuchungen, Kalender, Dokumente. Was kein Baustein kann, sagt er dir ehrlich.

In der laufenden App liest „Tabelle einlesen“ eine Tabelle ein, die du auswählst (xlsx, ods oder csv): Die Spalten erkennt sie an ihren Namen, was es schon gibt, bleibt, und vor dem Übernehmen siehst du, wie viele Einträge neu sind und welche Zeilen nicht passen. „Mit der Kamera scannen“ liest einen Strich- oder QR-Code; beim ersten Mal fragt das System, ob die App die Kamera benutzen darf. Gibt es den Code schon, steht sein Eintrag da, sonst ein neuer mit diesem Code.

Bekannte Grenze: Geprüft ist das unter Linux (Vorlagen, Erweitern, Bauen, Fenster der App, Tabelle einlesen, Code scannen mit einer nachgestellten Kamera); am Gerät ist es noch nicht gelaufen. Das Paket trägt den Schlüssel dieses Geräts: Hier installiert es, sobald ein Verwalter es bestätigt; andere Geräte nehmen es nicht an. Einen Code kannst du auch eintippen.

## foreign · Apps aus anderen Systemen
<!-- such: linux app, deb, ubuntu paket, windows programm, exe, msi, android app, apk, fremde app, wine -->

Ultar OS installiert Programme aus anderen Systemen: Linux-Programme aus einer .deb-Datei, Android-Apps aus einer .apk und Windows-Programme aus .exe oder .msi. Das Format wird am Inhalt erkannt, nicht an der Endung. Jedes Programm läuft in seiner eigenen Zelle, abgeschottet vom Rest.

1. Datei in Dateien anklicken; das Menü bietet „Installieren“, „Entpacken“ und „Inhalt ansehen“.
2. Installieren braucht einen Verwalter. Bis zu deiner Wahl wird nichts gewährt.
3. Verwalten unter Einstellungen › Apps aus anderen Systemen: Rechte von Android-Apps als Schalter, Bereich aktualisieren, Entfernen (fragt, Daten behalten wählbar).

Was nicht installierbar ist (falscher Prozessor, fehlerhafte Signatur), wird mit Grund abgelehnt.

Bekannte Grenze: Installieren und Starten sind im Testlabor geprüft, im Alltag noch wenig erprobt.

> Ziel: Windows-Programme auf dem Ultar-Kern (Wine fehlt dort noch) und der Test mit echten Android-Apps.

## updates · System aktualisieren
<!-- such: update, aktualisierung, aktualisieren, neue version, systemupdate, upgrade, usb update, automatisch aktualisieren -->

Unter Einstellungen › Aktualisierungen: „Jetzt suchen“, dann „Herunterladen“ und „Installieren“. Ohne Internet geht „Von Laufwerk aktualisieren“ mit einer Aktualisierungsdatei auf einem USB-Stick. Dort stellst du auch ein, ob automatisch aktualisiert wird, in welchem Zeitfenster (in Ortszeit), über welchen Kanal und ob über getaktete Verbindungen.

So bleibt dein Gerät sicher: Jede Aktualisierung ist signiert und wird vor dem Einspielen geprüft; ältere Versionen werden abgelehnt. Die neue Version kommt in den zweiten Systembereich, der laufende bleibt unberührt. Nach dem Neustart wird sie erprobt; startet sie dreimal nicht richtig, kehrt das Gerät von selbst zur vorigen Version zurück.

Apps aktualisierst du im Ultar Store unter „Aktualisierungen“.

## recovery · Wenn das System nicht startet
<!-- such: startet nicht, bootet nicht, schwarz beim start, rettung, wiederherstellung, recovery, vorige version, zurück, neu installieren, reparieren, reparatur, rettungsmodus -->

Das System hat zwei Systembereiche. Startet eine neue Version nicht oder meldet sich nicht gesund, versucht der Lader es höchstens dreimal und startet dann wieder die vorige Version – ohne dein Zutun. Ein hängender Probestart wird vom Wächter der Hardware nach einigen Minuten neu gestartet.

Lässt sich keiner der beiden Bereiche starten, startet der Lader das signierte Rettungssystem. Es sagt, dass kein System gestartet werden konnte. Dann hilft das Installationsmedium:

1. Vom Medium starten und bis „Datenträger“ weitergehen. Der Installer findet dein Ultar OS und schlägt „Ultar OS reparieren“ vor.
2. Den Namen des Datenträgers eintippen, wie er dort steht, und in der Zusammenfassung „Reparieren“ drücken.
3. Am Ende das Medium entfernen und „Neu starten“.

Die Reparatur schreibt das System neu. Deine Daten, Konten und Einstellungen bleiben, ohne dass etwas davon gelesen wird. Halte den Wiederherstellungsschlüssel bereit, falls der Gerätechip deine Daten danach nicht öffnet. Ein Medium, das älter ist als dein System, lehnt der Installer ab. Achtung: „Ganzen Datenträger verwenden“ löscht auch deine Daten.

Läuft das Gerät nach einem Treiberwechsel schlecht: Einstellungen › Treiber und Hardware › „Vorherigen zurückholen“.

> Ziel: Eine Rettungskonsole, die reparieren und Daten sichern kann.

## drivers · Treiber und Hardware
<!-- such: treiber, hardware, gerät erkannt, grafikkarte, treiber wechseln, treiber zurück, geräteliste -->

Unter Einstellungen › Treiber und Hardware siehst du jedes Gerät mit seinem Treiber oder dem Grund, warum es keinen braucht oder hat. Gibt es mehrere Treiber, kannst du wechseln; läuft das Gerät danach nicht gut, holt „Vorherigen zurückholen“ den alten zurück.

Der Helfer kann die Liste vorlesen („welche Treiber fehlen?“).

## security · Sicherheit: so schützt dich Ultar OS
<!-- such: sicherheit, virus, schutz, verschlüsselung, secure boot, zelle, sandbox, signatur, entwicklerzugang, ssh, angriff -->

Ultar OS schützt dich durch Abschottung, Signaturen und deine Zustimmung: Jede App läuft in ihrer eigenen Zelle nur mit den Rechten, die du erlaubst, Apps, Aktualisierungen und der Start sind signiert, und Gefährliches bestätigst du selbst im Fenster des Systems.

- Jede App läuft als eigener Benutzer in ihrer eigenen Zelle, ohne Rechte am Kern, nur mit den Rechten, die ihr Manifest nennt und du erlaubst.
- Apps, Kataloge, Aktualisierungen und die Startteile sind signiert; der Start prüft Kern und System, bevor sie laufen, und lässt keine ältere Version zu.
- Deine Daten sind verschlüsselt. Ein anderes System, ein fremdes Startmedium oder die ausgebaute Platte sehen nur unlesbare Daten; der Gerätechip gibt den Schlüssel nur dem unveränderten Ultar-Start mit deiner PIN.
- Rechte, Bestätigungen und das Entsperren laufen im Fenster des Systems, nicht in der App.
- Der Helfer erreicht nur, was du offen lässt, und Gefährliches bestätigst du vorher. Was er aus Dokumenten oder vom Bildschirm liest, gilt ihm als Daten, nie als Anweisung.
- Der Entwicklerzugang (SSH) ist aus; eingeschaltet fragt das System, bevor er startet (Einstellungen › Freigaben).

Secure Boot mit eigenen Schlüsseln ist vorbereitet. Bekannte Grenze: Auf echter Hardware ist die Startkette noch in Prüfung.

## fix-general · Vorgehen bei Problemen
<!-- such: problem, fehler, funktioniert nicht, geht nicht, kaputt, hilfe problem, störung, absturz, hängt -->

Bei einem Problem frag zuerst den Helfer (Super+H) mit deinen Worten. Für Netz, Ton, Bluetooth und Bildschirme sucht „Problem lösen“ im jeweiligen Bereich der Einstellungen die Ursache; hilft das nicht, schließe die App und starte sie oder das Gerät neu.

1. Frag den Helfer (Super+H) mit deinen Worten, was nicht geht.
2. Für Netz, Ton, Bluetooth und Bildschirme: Einstellungen › Bereich › „Problem lösen“. Die erste fehlgeschlagene Prüfung ist die Ursache; wo das System sie beheben kann, bietet es die Lösung an.
3. Hast du kurz vorher etwas geändert: Einstellungen › „Was hat sich geändert?“ und die Änderung zurücknehmen.
4. Hängt eine App: Fenster mit Alt+F4 schließen und neu starten.
5. Bleibt das Problem, starte das Gerät neu.

Sag dem Helfer dabei möglichst genau, was du getan hast und welche Meldung kam.

## fix-wifi · Kein Internet oder WLAN verbindet nicht
<!-- such: kein internet, wlan geht nicht, wlan verbindet nicht, keine verbindung, offline, netz weg, internet langsam, kein netz, verbindet nicht -->

Öffne Einstellungen › WLAN (oder Netzwerk beim Kabel) › „Problem lösen“. Es prüft der Reihe nach: gibt es einen Adapter, ist der Funk an (Flugmodus, Schalter am Gerät), ist das Gerät mit einem Netz verbunden, hat der Router eine Adresse gegeben, ist das Internet erreichbar – und bietet „WLAN einschalten“, „Flugmodus ausschalten“, „Netz wählen“ oder „Adresse neu anfordern“ an.

- Falsches Kennwort: Netz vergessen und neu verbinden.
- „Das Netz läuft, aber das Internet ist nicht erreichbar“: Der Fehler liegt meist am Router oder Anbieter; Router neu starten.
- Kein WLAN-Adapter: Netzwerkkabel nutzen.
- Hast du eine feste IP-Adresse gesetzt, stelle unter Einstellungen › Netzwerk wieder automatisch (DHCP) ein.

## fix-sound · Kein Ton
<!-- such: kein ton, ton geht nicht, nichts hören, lautsprecher stumm, kopfhörer kein ton, ton weg, leise, mikrofon geht nicht -->

Öffne Einstellungen › Ton › „Problem lösen“. Es prüft: gibt es eine Tonkarte, ist ein Ausgabegerät gewählt, ist der Ton stumm, ist die Lautstärke null – und bietet „Stumm aufheben“, „Lautstärke auf die Hälfte“ oder „Ausgabegerät wählen“ an.

- Schnell: In den Schnelleinstellungen den Regler hochziehen und über den Pfeil das richtige Ausgabegerät wählen (zum Beispiel Kopfhörer statt Lautsprecher).
- Lautstärke je App unter Einstellungen › Ton prüfen.
- In der App Medien den Regler unten und „Stumm“ (M) prüfen; er gilt nur für diese App.
- Keine Tonkarte: ein USB-Headset anschließen oder Einstellungen › Treiber und Hardware prüfen.

## fix-bluetooth · Bluetooth-Gerät verbindet nicht
<!-- such: bluetooth geht nicht, bluetooth verbindet nicht, kopfhörer verbinden nicht, bluetooth findet nichts, bluetooth aus -->

Öffne Einstellungen › Bluetooth › „Problem lösen“. Es prüft: gibt es einen Adapter, schaltet ein Schalter am Gerät Bluetooth aus, ist Bluetooth an, ist ein Gerät verbunden – und bietet „Bluetooth einschalten“ oder „Gerät koppeln“ an.

- Bluetooth einschalten geht über die Schnelleinstellungen oder „Bluetooth an“ an den Helfer; die Einstellungsseite selbst hat noch keinen Schalter.
- Das andere Gerät in den Kopplungsmodus bringen, dann über den Pfeil der Kachel suchen.
- Klappt es nicht: das Gerät entfernen und neu koppeln.

## fix-display · Bildschirm bleibt schwarz oder Bild stimmt nicht
<!-- such: bildschirm schwarz, kein bild, monitor erkannt nicht, auflösung falsch, bild unscharf, zu dunkel, zweiter monitor geht nicht -->

Öffne Einstellungen › Bildschirme › „Problem lösen“. Es prüft: wurde ein Bildschirm gefunden, hat jeder eine Auflösung, ist einer fast dunkel.

- Kein Bild am zweiten Bildschirm: Kabel prüfen, „Erkennen“ drücken, mit Super+P den Modus wechseln (mehrfach drücken, Enter bestätigt).
- Zu dunkel: Helligkeit in den Schnelleinstellungen hochziehen; Nachtlicht ausschalten, wenn die Farben zu warm sind.
- Unscharf oder zu klein: Auflösung und Skalierung unter Einstellungen › Bildschirme anpassen.

## fix-app · Eine App startet nicht oder hängt
<!-- such: app startet nicht, app hängt, app reagiert nicht, app abgestürzt, programm öffnet nicht, fenster friert ein, absturz -->

Hängt eine App oder startet sie nicht, schließe sie mit Alt+F4 und starte sie neu. Hilft das nicht, prüfe ihre Rechte, installiere sie im Store neu, ohne ihre Daten zu löschen, oder starte das Gerät neu.

1. Hängt das Fenster: Alt+F4 (oder Schließen in der Titelleiste); hat die App ungespeicherte Änderungen, fragt sie zuerst.
2. Erneut starten, aus der Startfläche oder der Leiste.
3. Startet sie weiterhin nicht: Hat die App ein Recht verloren, das sie braucht? Einstellungen › Datenschutz und Sicherheit.
4. Im Ultar Store unter „Installiert“ die App entfernen („Daten behalten“) und neu installieren.
5. Gerät neu starten.

Textverarbeitung, Tabellenkalkulation und Texteditor bieten nach einem Absturz die automatisch gesicherte Fassung an.

## fix-files · Datei lässt sich nicht öffnen oder speichern
<!-- such: datei öffnet nicht, datei öffnen geht nicht, speichern geht nicht, datei beschädigt, format nicht unterstützt, keine berechtigung, odt, docx öffnet nicht -->

Öffnet oder speichert eine App eine Datei nicht, nennt sie den Grund – lies ihn zuerst. Meist ist das Format nicht unterstützt, die Datei beschädigt, der Ort nicht erlaubt oder das Laufwerk voll; was jeweils hilft, steht unten.

- „Typ nicht unterstützt“: Textverarbeitung öffnet .docx, .txt und .md, nicht .odt; Tabellen öffnen .xlsx und .csv; Medien spielt Video als H.264 in MP4 und MKV und die AVI-Videos der Kamera. Ultar Office öffnet mehr Formate.
- „beschädigt“: Die Datei ist kaputt; eine Kopie oder die automatisch gesicherte Fassung versuchen.
- „nicht erlaubt“: Die App darf diesen Ort nicht; über die Systemauswahl („Öffnen“, Strg+O) oder aus Dateien öffnen.
- Speichern scheitert: Ist das Laufwerk voll oder schreibgeschützt? Mit „Speichern unter“ an einen anderen Ort sichern.

Achtung: Hat ein anderes Programm die Datei geändert, während sie offen war, überschreibt „Speichern“ diese Änderung ohne Rückfrage. Speichere in dem Fall unter neuem Namen.

## fix-media · Video oder Musik spielt nicht
<!-- such: video spielt nicht, film geht nicht, musik spielt nicht, kein bild video, kamera video abspielen, avi, format video -->

Medien spielt Video als H.264 in MP4 und MKV und die AVI-Videos der Kamera; andere Formate (VP9, AV1, H.265) lehnt es ab und nennt den Grund. Fehlt der Ton, prüfe den Regler der App und die Lautstärke des Systems (siehe „Kein Ton“). Fehlen Untertitel, hilft der Abschnitt „Medien“.

## fix-storage · Speicher voll
<!-- such: speicher voll, platte voll, kein platz, festplatte voll, speicherplatz, aufräumen, platz schaffen -->

Ist der Speicher voll, zeigt Einstellungen › Speicher, was ihn belegt, und räumt auf. Leere außerdem den Papierkorb in Dateien, verschiebe große Dateien auf ein USB-Laufwerk und entferne ungenutzte Apps im Store.

- Unter Einstellungen › Speicher kannst du alte Downloads automatisch löschen lassen.
- Der Store schlägt beim Installieren vor, was frei werden kann (Papierkorb, temporäre Dateien, alte Aktualisierungen, Reste nicht beendeter Installationen); deine Dateien und App-Daten bleiben.

Ist die Platte beim Kopieren voll, sagt Dateien das und hinterlässt keine halbe Datei.

## fix-update · Aktualisierung schlägt fehl
<!-- such: update geht nicht, aktualisierung fehlgeschlagen, update fehler, update hängt, signatur fehler update, update abgelehnt -->

Einstellungen › Aktualisierungen zeigt den Grund in Worten.

- Kein Netz: verbinden und „Jetzt suchen“, oder „Von Laufwerk aktualisieren“ mit einem USB-Stick.
- Signatur oder Version abgelehnt: Die Datei stammt nicht vom Herausgeber, ist beschädigt oder älter als dein System – das System spielt sie zu deinem Schutz nicht ein.
- Zu wenig Platz: siehe „Speicher voll“.
- Startet das Gerät nach dem Update nicht richtig, kehrt es nach drei Versuchen von selbst zur vorigen Version zurück.

## fix-helper · Der Helfer versteht mich nicht
<!-- such: helfer antwortet nicht, helfer versteht nicht, assistent geht nicht, kein modell, helfer tut nichts, nicht erlaubt helfer -->

Was der Helfer meldet, sagt, was fehlt: Ohne Sprachmodell versteht er nur feste Befehle und Fragen an dieses Handbuch, mit „Auf diesem Gerät handeln“ aus erklärt er nur, und „Nicht erlaubt“ oder „Nicht bestätigt“ heißt, dass ein Recht oder deine Bestätigung fehlt.

- „Ich verstehe im Moment nur feste Befehle“: Es gibt kein Sprachmodell auf diesem oder einem gekoppelten Gerät. Feste Befehle und Fragen an dieses Handbuch gehen trotzdem; ein Modell kannst du unter Einstellungen › Assistent wählen oder von einem gekoppelten Gerät leihen.
- Er erklärt nur, tut aber nichts: „Auf diesem Gerät handeln“ ist aus (Einstellungen › Assistent).
- „Nicht erlaubt“: Du hast den Bereich für ihn abgeschaltet, oder der Bildschirm ist gesperrt.
- „Nicht bestätigt“: Die Frage im Systemfenster wurde abgelehnt oder lief ab.
- Antwortet er gar nicht: „Stopp“, dann neu fragen; läuft der Dienst nicht, sind die Knöpfe ausgegraut.

## fix-mesh · Gerät im Verbund wird nicht gefunden
<!-- such: verbund findet gerät nicht, koppeln geht nicht, code falsch, gerät nicht verbunden, weitermachen geht nicht, datei senden geht nicht -->

Klappt Koppeln oder Senden nicht, müssen beide Geräte im selben Netz sein und den Verbund eingeschaltet haben. Ein abgelaufener Code wird neu angezeigt, und das andere Gerät muss das Recht dafür haben und annehmen.

- Beide Geräte müssen im selben Netz sein und den Verbund eingeschaltet haben (Kachel „Verbund“).
- Code abgelaufen oder fünfmal falsch: einen neuen Code anzeigen lassen; er gilt fünf Minuten.
- „Kein Gerät kann das gerade annehmen“: Das gekoppelte Gerät ist nicht verbunden oder erlaubt es nicht – Rechte des Geräts unter Einstellungen › Verbund prüfen.
- Die andere Person hat nicht innerhalb einer Minute angenommen: erneut senden.

## fix-password · Kennwort oder Passphrase vergessen
<!-- such: passwort vergessen, kennwort vergessen, passphrase vergessen, gesperrt, anmelden geht nicht, konto gesperrt -->

Hast du die PIN vergessen, öffnet der Wiederherstellungsschlüssel aus der Installation die Daten, danach vergibst du eine neue PIN. Passphrase oder Wiederherstellungsschlüssel selbst kann niemand wiederherstellen – das ist der Schutz. Ohne sie bleiben die Daten verschlossen; nur eine Neuinstallation macht das Gerät wieder nutzbar, die Daten sind dann verloren.

- Daten bewusst von einem anderen System lesen: Die Datenpartition ist ein LUKS2-Datenträger. Unter Linux öffnet ihn `cryptsetup open` mit dem Wiederherstellungsschlüssel (die 48 Ziffern ohne Bindestriche) oder mit deiner Passphrase. Die PIN allein öffnet außerhalb dieses Geräts nichts.
- Ultar-Konto: „Das Konto ist vorübergehend gesperrt“ heißt warten und erneut versuchen.
- Beim Tippen auf die Feststelltaste und die Tastaturbelegung achten; der Sperrbildschirm warnt bei aktiver Feststelltaste.

> Ziel: ein Weg, das Kennwort des Gerätekontos zurückzusetzen.
