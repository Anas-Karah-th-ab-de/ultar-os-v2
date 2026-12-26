# Tafel-Entwürfe – Klickverzeichnis

**159 Tafeln, davon 159 als Entwurf: die Freigabe durch den Inhaber steht aus** (die am 21.12.2026 freigegebenen Tafeln stehen in `design/boards`). Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),
nimmt ihre Klicks in `design/boards/actions.py`, `docs/referenz/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.
Gesamt: **159 Tafeln, 2903 klickbare Elemente**, davon 321 neue Aktionen.

Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.

Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).

Status je Klick: **vorhanden** = Aktion steht schon in `docs/referenz/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (kommt mit der Freigabe nach `actions.py`).

| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |
|---|---|---|---|---|
| [InstallerRepair](vorschau/InstallerRepair.png) | P5.7 | Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen) | 17 | ENTWURF – Freigabe durch den Inhaber offen |
| [EditorTabs](vorschau/EditorTabs.png) | 11.2 | Texteditor · dunkel · Arabisch: ein Reiter je Dokument (Punkt = ungespeichert, Schließen am Reiter), „+“, „Alle Reiter“ mit der Liste, wenn die Leiste zu schmal ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 23 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [EditorClosing](vorschau/EditorClosing.png) | 11.2 | Texteditor · hell · Englisch: Schließen des Fensters mit mehreren ungespeicherten Dokumenten, eine Frage für alle (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 21 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintDialog](vorschau/PrintDialog.png) | 11.20 | Druckdialog · dunkel · Arabisch: Drucker, Exemplare, Seiten mit Auswahl, beidseitig, Farbe; Hinweis, wenn der Drucker nicht verschlüsseln kann (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintDialogPhone](vorschau/PrintDialogPhone.png) | 11.20 | Druckdialog am Handy · hell · Englisch: verschlüsselter Drucker (kein Hinweis), Seiten, die es nicht gibt, werden am Feld gesagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintKey](vorschau/PrintKey.png) | 11.20 | Systemdialog · dunkel · Englisch: der Drucker zeigt einen anderen Schlüssel als beim Hinzufügen – erst nach dem Ja wird gesendet; „Abbrechen“ hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 2 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfHeld](vorschau/PdfHeld.png) | 11.3 | PDF · dunkel · Arabisch: gegriffene Anmerkung mit Rahmen und vier Ecken; die Bearbeiten-Leiste zeigt, was damit geht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfHeldPhone](vorschau/PdfHeldPhone.png) | 11.3 | PDF am Handy · hell · Englisch: ein Tippen greift, das nächste Ziehen verschiebt statt zu blättern; Griffweite 44 Punkte je Ecke (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfSignField](vorschau/PdfSignField.png) | 11.3 | PDF · hell · Englisch: ein leeres Unterschriftsfeld des Dokuments fragt nach dem Namen, der darin stehen soll; danach fragt der Systemdialog (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsTimeStamp](vorschau/SettingsTimeStamp.png) | 11.3 | Einstellungen › Datenschutz und Sicherheit · dunkel · Arabisch: das Feld für den Zeitstempel-Anbieter; voreingestellt ist keiner, die Adresse läuft von links nach rechts (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 37 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfStamped](vorschau/PdfStamped.png) | 11.3 | PDF · hell · Englisch: was nach dem Signieren in der Leiste steht (jeweils ein Satz); ohne Anbieter steht klar „ohne Zeitstempel“, mit Zeitstempel der Name dessen, der ihn gab (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [MediaEmpty](vorschau/MediaEmpty.png) | 9.7a | Medien ohne Datei · dunkel · Arabisch: „Öffnen…“ (auch Strg+O) führt über die Systemauswahl weiter, statt nur auf „Dateien“ zu verweisen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesCut](vorschau/ImagesCut.png) | 9.12 | Bilder · dunkel · Arabisch: Zuschneiden mit Rahmen und Dritteln, Seitenverhältnis, Drehen, ganzes Bild; die Größe steht dabei (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesCutPhone](vorschau/ImagesCutPhone.png) | 9.12 | Bilder am Handy · hell · Englisch: Zuschneiden; die Bedienung liegt unten in Reichweite des Daumens und bricht um, wo eine Zeile nicht reicht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesShow](vorschau/ImagesShow.png) | 9.12 | Bilder · dunkel · Arabisch: Diaschau über den ganzen Bildschirm; die Bedienung kommt bei jeder Bewegung und geht nach drei Sekunden (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesMore](vorschau/ImagesMore.png) | 9.12 | Bilder · dunkel · Arabisch: das Menü „Mehr“ mit Öffnen, Rückgängig, Zuschneiden, Speichern unter, Diaschau, Als Hintergrund, Drucken – nur was gerade geht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 19 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesLeaving](vorschau/ImagesLeaving.png) | 9.12 | Bilder · hell · Englisch: ein zugeschnittenes Bild wird verlassen (weiterblättern, Diaschau, Fenster schließen) – erst die Frage (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 15 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesOpening](vorschau/ImagesOpening.png) | 9.12 | Bilder · hell · Englisch: ein Bild braucht länger als eine Sekunde, zum Beispiel eine aufwendige Zeichnung – es lässt sich abbrechen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesEmpty](vorschau/ImagesEmpty.png) | 9.12 | Bilder ohne Bild · dunkel · Arabisch: „Öffnen…“ führt über die Systemauswahl weiter (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DesktopOwnPicture](vorschau/DesktopOwnPicture.png) | 9.12 | Schreibtisch · dunkel · Arabisch: eigenes Bild als Hintergrund, auf den Bildschirm zugeschnitten; jeder Name steht auf einem eigenen Grund und bleibt lesbar (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 3 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [MediaPictures](vorschau/MediaPictures.png) | 9.7c | Medien · dunkel · Arabisch: Untertitel einer Blu-ray oder DVD liegen als Bild über dem Film, an der Stelle und in der Schrift der Scheibe; gewählt werden sie wie Text (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 21 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [MediaPicturesPhone](vorschau/MediaPicturesPhone.png) | 9.7c | Medien am Handy · hell · Englisch: im Hochformat wäre die Zeile zu klein zum Lesen; sie wird größer und bleibt am unteren Rand des Films (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [MediaListPhone](vorschau/MediaListPhone.png) | 9.7c | Medien am Handy · dunkel · Arabisch: die Wiedergabeliste steht unter dem Spieler und rollt für sich; ab 640 Punkten Breite steht sie an der Seite (Tafel MediaMusic) (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 21 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SheetLosses](vorschau/SheetLosses.png) | 9.14 | Tabelle · dunkel · Arabisch: beim Öffnen steht da, was ein Speichern verlieren würde – Inhalte, Aussehen, und was bleibt; aus der Leiste jederzeit wieder (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SheetBeyond](vorschau/SheetBeyond.png) | 9.14 | Tabelle · dunkel · Arabisch: eine CSV mit mehr Zeilen oder Spalten, als ein Blatt zeigt; der Hinweis kommt einmal beim Öffnen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SheetLossesPhone](vorschau/SheetLossesPhone.png) | 9.14 | Tabelle am Handy · hell · Englisch: dieselbe Ansicht; was nicht hineinpasst, rollt, der Knopf bleibt stehen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 2 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LeaveSession](vorschau/LeaveSession.png) | 1.6 | Desktop · dunkel · Arabisch: „Abmelden“ und „Benutzer wechseln“ (Menü Ein/Aus) beenden die Apps – die Frage nennt die offenen; ohne offene App entfällt sie. „Abbrechen“ hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 42 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LockedOthers](vorschau/LockedOthers.png) | 1.6 | Anmeldebildschirm · hell · Englisch: die gesperrte Sitzung gehört Anas; andere Konten werden nicht angeboten, eine Zeile sagt warum (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LoginOpening](vorschau/LoginOpening.png) | 1.6 | Anmeldebildschirm · dunkel · Arabisch: nach dem Abmelden stehen alle Konten da; erst wenn Dateien und App-Daten der neuen Person liegen, geht der Schirm auf – misslingt das, bleibt er mit dem Grund stehen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LoginByName](vorschau/LoginByName.png) | 1.6 | Anmeldebildschirm · hell · Arabisch: sind die Konten nicht gelistet (Einstellung „Benutzer bei der Anmeldung zeigen“ aus), tippt man den Namen; „PIN“ steht immer da und verrät nichts (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactSignOut](vorschau/CompactSignOut.png) | 1.6 | Kompakt · dunkel · Arabisch: „Abmelden“ im Menü Ein/Aus (nur, wenn noch jemand ein Konto hat) nennt die offenen Apps und fragt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactLeaving](vorschau/CompactLeaving.png) | 1.6 | Kompakt · dunkel · Arabisch: Abmelden, Neustart und Ausschalten warten auf die Apps. Die mit Ungespeichertem kommt nach vorn und fragt selbst, eine nach der anderen; der Streifen sagt, was wartet (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactSignIn](vorschau/CompactSignIn.png) | 1.6 | Kompakt · hell · Englisch: nach dem Abmelden wählt man, wer sich anmeldet; an einer gesperrten Sitzung stehen die anderen nicht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [TasksPerformance](vorschau/TasksPerformance.png) | 11.22 | Aufgaben, Leistung · dunkel · Arabisch: je Messwert eine Karte mit den letzten zwei Minuten; zwei Ströme (Netz, Platte) stehen über und unter der Grundlinie, die Seite unterscheidet sie, nicht nur die Farbe (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [TasksPerformancePhone](vorschau/TasksPerformancePhone.png) | 11.22 | Aufgaben, Leistung am Handy · hell · Englisch: die Karten untereinander, die Prozessoren in drei Spalten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHomeLow](vorschau/CompactHomeLow.png) | 7.35 | Handy 360 × 760 · dunkel · Arabisch: eine volle Seite steht enger (Zellen 80, Abstände 8), damit drei Reihen und die Favoritenzeile über der Navigationsleiste Platz haben (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 24 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SysDriveUnlock](vorschau/SysDriveUnlock.png) | 9.9b | Systemdialog · dunkel · Arabisch: ein verschlüsseltes Laufwerk wird eingesteckt oder gewählt; ein falsches Kennwort wird am Feld gesagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 3 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SysDrivePassword](vorschau/SysDrivePassword.png) | 9.9b | Systemdialog · hell · Englisch: neues Kennwort beim Verschlüsseln, zweimal, mindestens 8 Zeichen; das Kennwort sieht nur der Laufwerksdienst (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactDriveUnlock](vorschau/CompactDriveUnlock.png) | 9.9b | Handy · dunkel · Arabisch: dieselbe Frage als Blatt von unten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactDrivePassword](vorschau/CompactDrivePassword.png) | 9.9b | Handy · hell · Englisch: neues Kennwort eines Laufwerks (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksLocked](vorschau/DisksLocked.png) | 9.9b | Datenträger · dunkel · Arabisch: verschlüsselter Stick und verschlüsselte Partition eines anderen Systems (nur lesbar) mit „Entsperren…“ (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksFormatSecret](vorschau/DisksFormatSecret.png) | 9.9b · 9.13 | Datenträger · Formatieren · hell · Englisch: „Mit Kennwort verschlüsseln“ (LUKS2); war das Laufwerk verschlüsselt, wird zuerst sein Schlüssel zerstört (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksPartitions](vorschau/DisksPartitions.png) | 9.13 | Datenträger · dunkel · Arabisch: jede Platte mit Zustand (SMART/NVMe), Partitionen und freiem Platz; die Platte, von der Ultar OS läuft, wird gezeigt und nicht geändert (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksCreate](vorschau/DisksCreate.png) | 9.13 | Datenträger · hell · Englisch: neue Partition mit Name, Größe, Dateisystem und Verschlüsselung; was nicht passt, steht am Feld (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksDelete](vorschau/DisksDelete.png) | 9.13 | Datenträger · dunkel · Arabisch: vor jedem Verlust eine Frage mit dem, was verloren geht; danach der Verwalter im Systemdialog (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksErase](vorschau/DisksErase.png) | 9.9a | Datenträger · hell · Englisch: ganze Platte sicher löschen – angeboten wird nur, was diese Platte kann; nie für die Startplatte oder eine mit den Daten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksWork](vorschau/DisksWork.png) | 9.9a · 9.13 | Datenträger · dunkel · Arabisch: eine Änderung läuft – Fortschritt an der Platte, solange ohne ihre Knöpfe; das Ergebnis steht danach an derselben Stelle (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ExplorerLocked](vorschau/ExplorerLocked.png) | 9.9b | Dateien · hell · Englisch: ein gesperrtes Laufwerk steht mit Schloss in der Seitenleiste und als Kachel; ein Klick fragt nach dem Kennwort (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 18 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [FilesPack](vorschau/FilesPack.png) | 9.8b | Dateien · „Packen…“ · dunkel · Arabisch: Name, Art mit einem Satz dazu, Kennwort zweimal, Aufteilen; „Als zip packen“ bleibt der schnelle Weg ohne Frage (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 32 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactFilesPack](vorschau/CompactFilesPack.png) | 9.8b | Dateien am Handy · hell · Englisch: dieselbe Frage; ist das Fenster niedriger, rollen die Angaben und die Knöpfe bleiben stehen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SharedFolders](vorschau/SharedFolders.png) | 9.3 | Dateien · dunkel · Arabisch: „Freigegebene Ordner“ nach Empfängern getrennt, mit dem, was eine Freigabe dort bedeutet; neu kopieren, Beenden; ein verschwundenes Original wird gesagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 32 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ShareWith](vorschau/ShareWith.png) | 9.3 | Dateien · hell · Englisch: „Freigeben für ▸“ hakt an, wer das Element schon hat – noch einmal gewählt endet die Freigabe; „Alle Freigaben“ führt auf die Seite (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 43 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactFiles](vorschau/CompactFiles.png) | 9.3 | Dateien am Handy · dunkel · Arabisch: Titel mit ganzem Namen, Suche in einer eigenen Zeile, „Mehr“ mit dem Menü des Ordners; ein Tipp öffnet, gehalten kommt das Menü (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 18 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactSharedFolders](vorschau/CompactSharedFolders.png) | 9.3 | Dateien am Handy · hell · Englisch: „Freigegebene Ordner“ ohne Freigabe sagt, wie es geht, und führt zu einem Ordner (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactPicker](vorschau/CompactPicker.png) | 9.2b | Dateiauswahl am Handy · hell · Englisch: der Rahmen nennt die App, die fragt; sie bekommt nur die gewählte Datei; Abbrechen und Auswählen in Daumennähe (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ViewWatched](vorschau/ViewWatched.png) | 6.7 | Fernansicht · dunkel · Arabisch: Solange ein anderes Gerät diesen Bildschirm sieht, steht oben über jedem Fenster, wer es ist und was es sieht, mit „Beenden“ (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 15 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactViewWatched](vorschau/CompactViewWatched.png) | 6.7 | Fernansicht am Telefon · hell · Englisch: dieselbe Pille unter der Statusleiste (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 3 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ViewIncoming](vorschau/ViewIncoming.png) | 6.7 | Fernansicht · hell · Englisch: Die Frage im Systemdialog bietet den ganzen Bildschirm oder eines der offenen Fenster an (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 19 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ViewIncomingMany](vorschau/ViewIncomingMany.png) | 6.7 | Fernansicht · dunkel · Arabisch: ab vier offenen Fenstern je Fenster eine Zeile, damit die Knöpfe auch auf niedrigen Bildschirmen zu sehen sind (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 22 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [RemoteRunning](vorschau/RemoteRunning.png) | 6.7 | Betrachter · dunkel · Arabisch: Leiste mit Tastenfolgen, Bildgüte, Bildschirmtastatur (nur nach einer Berührung), Vollbild und Beenden; Getipptes geht als Text hinüber, auch Arabisch (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [MeshIncomingDraft](vorschau/MeshIncomingDraft.png) | 6.4 | Weitermachen · dunkel · Arabisch: Reist Ungespeichertes mit, sagt die Frage „Entwurf“; gespeichert wird hier erst nach „Annehmen“ (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactMeshIncomingDraft](vorschau/CompactMeshIncomingDraft.png) | 6.4 | Weitermachen am Telefon · hell · Englisch: dieselbe Zeile im Blatt von unten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsMeshRefused](vorschau/SettingsMeshRefused.png) | 6.3c | Einstellungen › Verbund · hell · Englisch: Sind nur noch abgewiesene Geräte gekoppelt, stehen sie mit ihrem Grund da; „Erneut koppeln“, solange eines in Reichweite ist, und „Entfernen“, das fragt wie die Seite des Geräts (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 41 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CallHereOutput](vorschau/CallHereOutput.png) | 6.8 | Anruf am Rechner · dunkel · Arabisch: Die Mitteilung des laufenden Anrufs nennt den Lautsprecher und wechselt ihn, wenn es mehrere gibt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 18 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CallHereVideo](vorschau/CallHereVideo.png) | 6.8 | Anruf am Rechner · hell · Englisch: Ein Videoanruf klingelt als solcher; hier wird nur gesprochen, die Kamera des Telefons bleibt aus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 17 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkShare](vorschau/SettingsNetworkShare.png) | 8.1 | Desktop · dunkel · Arabisch: ein zweites Kabel ist geteilt, zwei Geräte sind verbunden; was im Weg steht, sagt die Zeile des Schalters (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 40 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkShareWifi](vorschau/SettingsNetworkShareWifi.png) | 8.1 | Desktop · hell · Englisch: dieselbe Karte mit WLAN – Name, Kennwort auf Wunsch, Frequenzband; nur wo die Karte Zugangspunkt sein darf (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 43 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DesktopWaiting](vorschau/DesktopWaiting.png) | 2.19, 2.20 | Desktop · dunkel · Arabisch: der Browser hat von selbst ein Fenster geöffnet, während jemand schreibt – es liegt hinter dem Editor und nimmt ihm nichts; seine Kachel trägt den goldenen Punkt, ein Klick holt es nach vorn (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 19 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PhoneWaiting](vorschau/PhoneWaiting.png) | 2.20 | Kompakt · dunkel · Arabisch: mit Tasten statt Gesten trägt „Zuletzt benutzt“ den Punkt; das neue Fenster steht in der Übersicht, die App davor bleibt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [HelperMemoryRings](vorschau/HelperMemoryRings.png) | 5.3a | Einstellungen › Assistent › „Was der Assistent weiß“ · dunkel · Arabisch: vier Ringe, innen das Nächste; ein Punkt je Notiz oder Aufgabe, daneben Name und Zahl; ein Ring filtert die Listen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 52 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHelperMemoryRings](vorschau/CompactHelperMemoryRings.png) | 5.3a | Kompakt · hell · Englisch: die Ringe stehen unter den Listen; ein gewählter Ring führt nach oben, dort steht, was gezeigt wird, und „Alles zeigen“ (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 10 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [HelperSuggestion](vorschau/HelperSuggestion.png) | 5.3b | Hülle · dunkel · Arabisch: ein Vorschlag aus der eigenen Gewohnheit (gezählt nur auf dem Gerät, aus bis eingeschaltet), höchstens einmal je Stunde; geht wie jede Mitteilung nach ein paar Sekunden in die Liste (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 22 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHelperSuggestion](vorschau/CompactHelperSuggestion.png) | 5.3b | Kompakt · hell · Arabisch: der Vorschlag über der Navigationsleiste; auf dem Startbildschirm weichen ihm die Reihen, nichts liegt unter dem Rand (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [HelperGlow](vorschau/HelperGlow.png) | 5.4 | Desktop · dunkel · Arabisch: ruhiges Licht am Rand, solange der Helfer zuhört oder arbeitet (Akzentfarbe); nie bei Sperre oder Systemdialog; abschaltbar (assistant.glow) (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 40 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHelper](vorschau/CompactHelper.png) | 5.4 | Kompakt · dunkel · Arabisch: die Seite des Helfers mit dem Gespräch, jedem Schritt und dem Feld; während er arbeitet, steht „Stopp“ an der Stelle von „Senden“ (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHelperEmpty](vorschau/CompactHelperEmpty.png) | 5.4 | Kompakt · hell · Englisch: noch keine Frage; drei Beispiele, die ins Feld gehen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHelperFigure](vorschau/CompactHelperFigure.png) | 5.4 | Kompakt · dunkel · Arabisch: die Figur über Startbildschirm und Apps; Tipp öffnet die Seite, Ziehen verschiebt sie, der Platz bleibt je Person (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 12 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SysHelperConsent](vorschau/SysHelperConsent.png) | 5.2a, 5.9 | Systemdialog · dunkel · Arabisch: ein gewöhnlicher Schritt des Helfers wird mit seinen genauen Angaben erlaubt oder abgelehnt, ohne Kennwort; „Ablehnen“ hat den Fokus. Was löscht, sendet, einrichtet oder Rechte ändert, verlangt weiter das Kennwort (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 2 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHelperConsent](vorschau/CompactHelperConsent.png) | 5.2a, 5.9 | Handy · hell · Englisch: dieselbe Frage als Blatt von unten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SysWasItYou](vorschau/SysWasItYou.png) | 5.6 | Systemdialog · hell · Englisch: nach einer fremden Stimme fragt er die Person vorn nach ihrer PIN; den abgelehnten Wunsch zeigt er nicht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 3 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactWasItYou](vorschau/CompactWasItYou.png) | 5.6 | Handy · dunkel · Arabisch: dieselbe Frage als Blatt von unten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsAppTest](vorschau/SettingsAppTest.png) | 5.16 | Einstellungen › Freigaben › „Eigene Anwendung prüfen“ · dunkel · Arabisch: Adresse und Anschlüsse, darunter der letzte Bericht nach Gewicht; geprüft wird nur, was eine verwaltende Person im Systemdialog als eigen bestätigt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 41 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactAppTest](vorschau/CompactAppTest.png) | 5.16 | Kompakt · hell · Englisch: während der Prüfung: gesendete von höchstens erlaubten Anfragen, Befunde, „Stopp“ wirkt sofort (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CameraPhoto](vorschau/CameraPhoto.png) | 9.11 | Kamera · hell · Englisch: Zoom und Selbstauslöser neben dem runden Knopf, davor das letzte Bild, dahinter die nächste Kamera (nur bei mehreren) (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactCameraPhoto](vorschau/CompactCameraPhoto.png) | 9.11 | Kamera am Telefon · dunkel · Arabisch: Zoom und Selbstauslöser haben eine eigene Zeile; zwei Finger ändern den Zoom (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CameraTimer](vorschau/CameraTimer.png) | 9.11 | Kamera · dunkel · Arabisch: Die Sekunden stehen groß im Bild (gebaut: 40 % der Bildhöhe); der Knopf und Esc halten an (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CameraCodeWeb](vorschau/CameraCodeWeb.png) | 9.11 | Kamera, Code · hell · Englisch: Vor dem Öffnen steht der Name der Seite groß und die ganze Adresse darunter; „Abbrechen“ hat die Tastatur (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactCameraCodeWeb](vorschau/CompactCameraCodeWeb.png) | 9.11 | Kamera am Telefon, Code · dunkel · Arabisch: dieselbe Frage im Blatt von unten, mit Warnung bei einer unverschlüsselten Seite (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CameraCodeNet](vorschau/CameraCodeNet.png) | 9.11 | Kamera, Code · dunkel · Arabisch: Ein WLAN-Code nennt das Netz, nie das Kennwort; „Verbinden …“ öffnet die Einstellungen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CameraCodeBar](vorschau/CameraCodeBar.png) | 9.11 | Kamera, Code · hell · Englisch: Ein Strichcode nennt seine Art und seine Nummer; sie lässt sich kopieren (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsWifiCode](vorschau/SettingsWifiCode.png) | 9.11 | Einstellungen, WLAN · hell · Englisch: Das Netz aus einem gescannten Code; verbunden wird erst nach „Verbinden“ (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 40 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsWifiOpen](vorschau/SettingsWifiOpen.png) | 9.11 | Einstellungen, WLAN · dunkel · Arabisch: Ein offenes Netz aus einem Code ist eine Frage ohne Eingabe; „Abbrechen“ hat die Tastatur (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 39 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [FilesText](vorschau/FilesText.png) | 5.2b | Dateien · „Text scannen“ im Menü eines Bildes · dunkel · Arabisch: die erkannten Zeilen, einzeln, alle oder als Tabelle zu kopieren; gelesen wird auf dem Gerät (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 30 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [FilesTextMenu](vorschau/FilesTextMenu.png) | 5.2b | Dateien · hell · Englisch: „Text scannen“ steht im Menü eines einzelnen Bildes; bei anderen Dateien und bei mehreren fehlt der Eintrag (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 28 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfText](vorschau/PdfText.png) | 5.7 | PDF · dunkel · Arabisch: Wörter einer gescannten Seite sind markiert; „Als Tabelle kopieren“ hält Zeilen und Spalten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfTextReading](vorschau/PdfTextReading.png) | 5.2b | PDF · hell · Englisch: „Text erkennen“ liest Seite für Seite neben dem Fenster; „Anhalten“ behält, was schon gelesen ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfBlack](vorschau/PdfBlack.png) | 5.7 | PDF · hell · Englisch: Schwärzen – Wörter antippen oder Bereiche aufziehen; bis zur Bestätigung scheint das Wort durch (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfBlackAsk](vorschau/PdfBlackAsk.png) | 5.7 | PDF · dunkel · Arabisch: die Frage sagt, was endgültig weg ist – Text, Bildpunkte, frühere Fassungen; „Abbrechen“ hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ImagesText](vorschau/ImagesText.png) | 5.7 | Bilder · dunkel · Englisch: jede erkannte Zeile ist im Bild umrandet, auch eine schräge, und lässt sich antippen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 12 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactImagesBlack](vorschau/CompactImagesBlack.png) | 5.7 | Bilder am Handy · hell · Arabisch: die Leiste bricht um; geschwärzt werden die Bildpunkte, gespeichert wird eine neue Datei (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CameraDocument](vorschau/CameraDocument.png) | 5.2b, 5.7 | Kamera, Dokument · hell · Englisch: nach „Als PDF speichern“ wartet die Datei auf den Text ihrer Seiten; wer nicht warten will, speichert ohne ihn (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 15 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactCameraDocument](vorschau/CompactCameraDocument.png) | 5.2b | Kamera am Handy, Dokument · hell · Arabisch: „Text erkennen“ hält das Bild an und liest das Blatt; „Als PDF speichern“ schreibt die gescannten Seiten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactCameraText](vorschau/CompactCameraText.png) | 5.17 | Kamera am Handy, Dokument · dunkel · Arabisch: Nach „Text erkennen“ steht das Bild still, jede Zeile hat ihren Rahmen, wo sie liegt. Antippen kopiert eine Zeile, Ziehen markiert Wörter von rechts nach links über Zeilen hinweg, langes Drücken eines; „Kopieren“ nimmt das Markierte (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CameraText](vorschau/CameraText.png) | 5.17 | Kamera im Fenster, Dokument · hell · Englisch: dieselbe Auswahl auf dem Standbild, die Leiste oben. Ein Klick hat „Coffee“ kopiert; ohne Markierung kopiert der erste Knopf alles (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsDeveloper](vorschau/SettingsDeveloper.png) | 7.6a | Einstellungen › Freigaben › Entwicklerzugang · dunkel · Arabisch: Schalter, erlaubte Schlüssel mit Fingerabdruck; Hinzufügen und Entfernen bestätigt ein Verwalter im Systemdialog; der Sperrbildschirm zeigt den offenen Zugang (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 41 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [AssistantCloudLimits](vorschau/AssistantCloudLimits.png) | 5.8 | Einstellungen › Assistent, Karte „Cloud-Modell“ · hell · Englisch: Anfragen des Tages und Tokens des Monats mit eigener Grenze; darüber der Hinweis, wenn eine erreicht ist; der gekaufte Helfer-Schlüssel zählt für sich (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 38 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsSoundRoutes](vorschau/SettingsSoundRoutes.png) | 8.2c | Einstellungen › Ton · dunkel · Arabisch: je App, die spielt, Lautstärke und Ausgang; für Anrufe eigener Ausgang und eigenes Mikrofon. Nur mit mehr als einem Gerät (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 42 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkIpv6](vorschau/SettingsNetworkIpv6.png) | 3.18 | Einstellungen › Netzwerk, Abschnitt IPv6 · hell · Englisch: Schalter (ab Werk aus), jede Adresse mit ihrer Herkunft, Router und Namensserver; je Kabelanschluss eine feste Adresse oder zurück auf automatisch (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 38 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsScreenReader](vorschau/SettingsScreenReader.png) | 1.5 | Einstellungen › Bedienungshilfen · dunkel · Arabisch: der Schalter und, solange er an ist, die Tasten des Bildschirmlesers; ohne Sprachausgabe steht darüber, dass nichts zu hören ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 37 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNotifyApps](vorschau/SettingsNotifyApps.png) | 11.12 | Einstellungen › Benachrichtigungen, Abschnitt „Apps“ · hell · Englisch: jede App mit einem Satz, wie ihre Benachrichtigungen ankommen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 42 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNotifyApp](vorschau/SettingsNotifyApp.png) | 11.12 | Benachrichtigungen einer App · dunkel · Arabisch: erlaubt, sichtbar, mit Ton, am Sperrbildschirm, wichtig; was der Sperrbildschirm insgesamt nicht zeigt, ist hier gesperrt und sagt warum (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 42 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkRules](vorschau/SettingsNetworkRules.png) | 8.2b | Einstellungen › Netzwerk › Regeln je Netz · dunkel · Arabisch: Aufgabe, Vertrauen, begrenztes Datenvolumen, Rang und Namen eines Netzes; bei einem Kabel die Anmeldung (802.1X) (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 44 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsSignIn](vorschau/SettingsSignIn.png) | 8.2b | Anmeldung an einem Firmennetz (802.1X) · hell · Englisch: Art der Anmeldung, die Felder dazu, das Zertifikat der Firma aus „Dateien“; dieselbe Frage für ein Kabel (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 45 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkVpn](vorschau/SettingsNetworkVpn.png) | 8.2b | Einstellungen › Netzwerk › VPN · dunkel · Arabisch: gespeicherte Tunnel (WireGuard) mit Zustand, einer zugleich; ein neuer kommt aus der Datei des Betreibers (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 42 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsAppNetworks](vorschau/SettingsAppNetworks.png) | 8.2b | Einstellungen › Apps, Zeile „Netz“ je App · hell · Englisch: jedes Netz, nur ohne Datengrenze, nur gewählte, keines; der Schalter daneben nimmt das Recht ganz (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 42 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkMore](vorschau/SettingsNetworkMore.png) | 8.2b | Einstellungen › Netzwerk, die beiden Einstiege · dunkel · Arabisch: „Regeln je Netz“ und „VPN“, jeder mit seinem Stand (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 38 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsAppsRest](vorschau/SettingsAppsRest.png) | 3.2c | Einstellungen › Apps, Abschnitt „Apps im Hintergrund“ · dunkel · Arabisch: wer still steht und wer zu oft aufwacht und deshalb Strom kostet (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 36 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNotSaved](vorschau/SettingsNotSaved.png) | 1.6 | Jede Seite der Einstellungen, solange der Dienst eine Änderung nicht auf die Platte bringt · hell · Englisch: die Änderung gilt, geht aber beim Neustart verloren (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 38 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserLibrary](vorschau/BrowserLibrary.png) | 11.8 | Browser, Bibliothek (Strg+H, Strg+Umschalt+O) · dunkel · Arabisch: Lesezeichen und Verlauf in einem Blatt am Ende des Fensters, Suche, Menü je Zeile, der Verlauf eines Zeitraums löschbar (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 27 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserVaultSave](vorschau/BrowserVaultSave.png) | 11.8 | Browser, Kennwörter: eine Anmeldung für diese Seite sichern · hell · Englisch: Name, Kennwort (auch erzeugt), geschrieben in den Tresor (KeePass); nur auf verschlüsselten Seiten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 18 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserVaultNew](vorschau/BrowserVaultNew.png) | 11.8 | Browser, Kennwörter: neuer Tresor · dunkel · Arabisch: Hauptkennwort zweimal, was es bedeutet steht darüber, ein Fehler steht unter seinem Feld (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 17 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserNoFilter](vorschau/BrowserNoFilter.png) | 2.10b | Browser ohne Filterliste, Startseite · dunkel · Arabisch: Startseite und Schild sagen es, nichts verspricht einen Schutz; dasselbe Bild mit anderen Worten, solange eine neue Liste übersetzt wird oder der Schutz ausgeschaltet ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserNoFilterSetting](vorschau/BrowserNoFilterSetting.png) | 2.10b | Browser ohne Filterliste, Einstellungen · hell · Englisch: der Schalter ist aus und gesperrt, darunter steht, warum; im Blatt einer Seite ebenso (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 19 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserUnreachable](vorschau/BrowserUnreachable.png) | 2.10b | Browser: eine Seite antwortet nicht oder ihr Name ist unbekannt · dunkel · Arabisch: das Fenster sagt es an ihrer Stelle, „Neu laden“ in der Leiste versucht es noch einmal (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserRefused](vorschau/BrowserRefused.png) | 2.10b | Browser: eine Adresse dieses Geräts (getippt, angeklickt oder als Weiterleitung) wird nie geöffnet · hell · Englisch: statt einer leeren Seite steht da, warum; die Adresse bleibt stehen und hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserLocalOffer](vorschau/BrowserLocalOffer.png) | 2.10b | Browser: eine Adresse im Heimnetz · dunkel · Arabisch: von selbst öffnet er sie nicht, der Knopf fragt im Systemdialog; hat eine Seite oder App die Adresse genannt, steht das da, und geöffnet wird nur die Startseite des Geräts (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserCertificate](vorschau/BrowserCertificate.png) | 2.25 | Browser: das Zertifikat einer Seite wird nicht angenommen · dunkel · Arabisch: der Grund in Alltagssprache (abgelaufen, falscher Name, unbekannter Aussteller, zurückgezogen, fälschbar), „Zurück“ hat den Fokus; einen Weg an der Warnung vorbei gibt es nicht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserCertificateClock](vorschau/BrowserCertificateClock.png) | 2.25 | Browser: die Uhr des Geräts steht vor dem Beginn des Zertifikats · hell · Englisch: nicht die Seite ist schuld; genannt sind beide Tage und wo man die Uhr stellt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserCertificateHome](vorschau/BrowserCertificateHome.png) | 2.25 | Browser: ein Gerät im Heimnetz, unter seinem Namen geöffnet · dunkel · Arabisch: sein selbst ausgestelltes Zertifikat gilt nur unter seiner Adresse, der zweite Knopf führt dorthin; zeigt es dort später ein anderes, steht das da und der Knopf fehlt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 15 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserLocalAsk](vorschau/BrowserLocalAsk.png) | 2.10b | Systemdialog · hell · Englisch: einmal je Adresse; nennt sie, sagt, wie weit die Antwort reicht und dass Seiten aus dem Internet auch danach nicht ins Heimnetz kommen; „Ablehnen“ hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 17 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserLocalPage](vorschau/BrowserLocalPage.png) | 2.10b | Browser, Blatt einer Seite im Heimnetz · dunkel · Arabisch: „ohne Nachfrage öffnen“ lässt sich hier zurücknehmen; die Rechte der Seite wie bei jeder anderen (hier weggelassen) (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserLocalOutside](vorschau/BrowserLocalOutside.png) | 2.10b | Browser: eine Seite aus dem Heimnetz führt hinaus · hell · Englisch: ihr Weg endet am Gerät; die Adresse öffnet sich in einem eigenen Tab, getrennt vom Heimnetz (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsTimeStampPlain](vorschau/SettingsTimeStampPlain.png) | 11.3 | Einstellungen › Datenschutz und Sicherheit · hell · Englisch: eine Adresse mit http:// wird angenommen, darunter steht, was dann geschehen kann; mit https:// verschwindet der Hinweis (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 37 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [Calendar](vorschau/Calendar.png) | 11.14 | Kalender · dunkel · Arabisch: Monat (mit Hidschra-Monat und Woche nach der Region), daneben der gewählte Tag und was danach kommt; am Handy untereinander (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 47 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CalendarEvent](vorschau/CalendarEvent.png) | 11.14 | Kalender, ein Termin · hell · Englisch: wann, wie oft, Erinnerung, Ort, Notiz; ändern, löschen (mit „Rückgängig“), als Datei sichern (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 51 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CalendarSeries](vorschau/CalendarSeries.png) | 11.14 | Kalender, Serie löschen · dunkel · Arabisch: nur dieser Termin oder alle; dieselbe Frage beim Ändern (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 50 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CalendarForm](vorschau/CalendarForm.png) | 11.14 | Kalender, neuer Termin · hell · Englisch: Titel, ganztägig, Beginn und Ende, Wiederholung, Erinnerung, Ort, Notiz; ein Ende vor dem Beginn sagt es unter dem Feld (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 59 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CalendarFile](vorschau/CalendarFile.png) | 11.23a | Kalender, Datei .ics öffnen (auch eine Einladung aus „Dateien“ oder dem Browser) · dunkel · Arabisch: wer sie schickt, was darin steht, was abgesagt ist; erst „Übernehmen“ ändert den Kalender (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 49 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ClipboardHistory](vorschau/ClipboardHistory.png) | 11.14 | Hülle, Verlauf der Zwischenablage (Super+V) · dunkel · Arabisch: was zuletzt kopiert wurde, Kennwörter nie; ein Eintrag wird ins Fenster dahinter eingefügt; anheften, löschen, leeren; in den Einstellungen abschaltbar (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 27 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [WindowBeside](vorschau/WindowBeside.png) | 11.12 | Hülle: ein Fenster ist an eine Hälfte angedockt (an den Rand gezogen oder Super+Pfeil), in der freien Hälfte stehen die anderen Fenster · hell · Englisch: ein Klick oder Eingabe füllt die Hälfte, Escape lässt sie frei; in den Einstellungen abschaltbar (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 20 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [AppFell](vorschau/AppFell.png) | 11.12 | Hülle, Mitteilungen des Starters · dunkel · Arabisch: eine App ist abgestürzt, eine andere hat sich beendet, bevor ihr Fenster erschien; der Knopf öffnet sie wieder. Höchstens eine je App und Minute, keine bei gewolltem Ende (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 18 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [FilesPickSave](vorschau/FilesPickSave.png) | 11.18 | Dateien als Dialog „Sichern unter“ · hell · Englisch: das Feld für den Namen und beide Knöpfe stehen in jeder Fensterbreite in einer Reihe unter dem Ordner (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserCompact](vorschau/BrowserCompact.png) | 2.10b | Browser in einem schmalen Fenster (Handy, angedockt) · dunkel · Arabisch: das Adressfeld hat mindestens die halbe Breite und zeigt den Namen der Website; daneben nur „Zurück“ und das Menü, jedes Ziel 44 Punkte groß (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 10 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserCompactTyping](vorschau/BrowserCompactTyping.png) | 2.10b | Browser in einem schmalen Fenster · hell · Englisch: getippt wird in der ganzen Breite, die Adresse steht vollständig da und ist markiert; Eingabe, Esc, „Zurück“ oder ein Druck daneben, und die Knöpfe sind wieder da (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserCompactMenu](vorschau/BrowserCompactMenu.png) | 2.10b | Browser in einem schmalen Fenster, Menü · dunkel · Arabisch: „Vorwärts“ und „Neu laden“ (während des Ladens „Laden abbrechen“) stehen oben im Menü, Downloads und der Schutz der Seite wie immer darin (hier ohne die Zeile „Zoom“) (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 20 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BrowserTabs](vorschau/BrowserTabs.png) | 2.10b | Browser, alle Tabs (Knopf neben den Tabs, sobald nicht alle Platz haben) · hell · Englisch: ein Tipp zeigt den Tab, der Knopf am Ende der Zeile schließt ihn, die Liste bleibt offen; „Neuer Tab“ bleibt immer im Fenster (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 24 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [EditorSaving](vorschau/EditorSaving.png) | 9.15 | Texteditor · dunkel · Arabisch: Speichern läuft im Hintergrund, die Statuszeile sagt es; getippt werden kann weiter. Wer dabei schließt, liest „danach wird geschlossen“. Dokument und Tabelle zeigen dieselbe Zeile (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DocSpell](vorschau/DocSpell.png) | 11.23 | Dokument · dunkel · Arabisch: F7 geht einmal um das ganze Dokument, ab der Schreibmarke, durch Absätze und Tabellen; ein Vorschlag behält das Format (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SheetSpell](vorschau/SheetSpell.png) | 11.23 | Tabelle · hell · Englisch: dieselbe Frage nennt Blatt und Zelle; Formeln und Zahlen werden nicht geprüft (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [KitImport](vorschau/KitImport.png) | 11.13 | Gebaute App (Vorlage Lager) · dunkel · Arabisch: die gewählte Tabelle ist gelesen; nichts ist übernommen, bevor die Person es sagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [KitScan](vorschau/KitScan.png) | 11.13 | Gebaute App · hell · Englisch: die Kamera liest einen Strich- oder QR-Code; er zählt, wenn ihn zwei Bilder nacheinander zeigen, dann ist sie wieder frei (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BuilderNameTaken](vorschau/BuilderNameTaken.png) | 11.13 | App-Builder · hell · Englisch: der Name gehört auf diesem Gerät schon der App einer anderen Person; angeboten wird ein anderer, unter dem sie daneben eingebaut wird (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BackupStart](vorschau/BackupStart.png) | 11.23 | Datensicherung · dunkel · Arabisch: noch keine; einrichten oder eine öffnen, die schon auf einem Laufwerk liegt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BackupSetup](vorschau/BackupSetup.png) | 11.23 | Datensicherung · hell · Englisch: Laufwerk, Bereiche und Passphrase, zweimal; erst was sich abziehen lässt, das mit dem meisten Platz ist gewählt; was nicht reicht, sagt es und ist nicht wählbar; Startpartitionen und Platten anderer Systeme stehen nicht da (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BackupHome](vorschau/BackupHome.png) | 11.23 | Datensicherung · hell · Englisch: wie es steht, was gesichert wird und wann von selbst; „Andere Geräte“ steht nur da, wenn ihre Fassungen in der Sicherung liegen; ohne Laufwerk sind die Knöpfe aus und eine Zeile sagt, welches fehlt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 15 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BackupRemove](vorschau/BackupRemove.png) | 11.23 | Datensicherung · dunkel · Arabisch: Rückfrage, bevor die Fassungen eines anderen Geräts gehen; entfernt wird nur, was hier genannt ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 17 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactBackup](vorschau/CompactBackup.png) | 11.23 | Handy · dunkel · Arabisch: dieselbe Seite (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BackupVersions](vorschau/BackupVersions.png) | 11.23 | Datensicherung · dunkel · Arabisch: Fassung und Bereich wählen; was zurückkommt, überschreibt nichts (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [BackupRunning](vorschau/BackupRunning.png) | 11.23 | Datensicherung · hell · Englisch: ein Lauf mit Fortschritt; wer das Fenster dabei schließt, wird gefragt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |

## Neue Symbole (noch nicht in `ultar-ui`)

| Name | Bedeutung | Pfad (24er Raster) |
|---|---|---|

## InstallerRepair (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إصلاح Ultar OS | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 2 | استخدام القرص كاملاً | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 3 | يدوي | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 4 | القرص | `installer.disk.select` | Choice of the disk (name and size). | vorhanden |
| 5 | اكتب اسم القرص للتأكيد | `installer.repair.confirm` | Repair: the disk name typed again confirms that the system is rewritten; the data partition and the partition table stay untouched. | NEU (P5.7, Definition im Entwurf, Freigabe offen) |
| 6 | الخطوة 1: اللغة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 7 | الخطوة 2: تسهيلات الاستخدام | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 8 | الخطوة 3: لوحة المفاتيح | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 9 | الخطوة 4: الشبكة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 10 | الخطوة 5: تجربة أو تثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 11 | الخطوة 6: نوع التثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 12 | الخطوة 7: العتاد والتعريفات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 13 | الخطوة 8: المكوّنات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 14 | الخطوة 9: إضافات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 15 | إلغاء التثبيت | `installer.cancel` | Asks "Cancel the installation?" and restarts the computer; nothing has been written before step 15. | vorhanden |
| 16 | السابق | `installer.prev` | Goes to the previous step; entries of the current step stay. | vorhanden |
| 17 | التالي | `installer.next` | Goes to the next step. Disabled while the step is not valid (not enough space, passphrases differ, erase not confirmed); the reason stands next to it. On the summary it is called "Install" and starts step 15. | vorhanden |

## EditorTabs (23)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 2 | • notizen.md | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 3 | رسالة إلى البلدية.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | • مستند جديد | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | إغلاق Einkauf.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 7 | notizen.md، غير محفوظ | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 8 | إغلاق notizen.md | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 9 | رسالة إلى البلدية.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 10 | إغلاق رسالة إلى البلدية.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 11 | علامة تبويب جديدة | `editor.newtab` | A new, empty document in a tab of its own (Ctrl+T, Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 12 | كل علامات التبويب | `editor.alltabs` | Shown only when the strip has no room for every tab: the list of all documents, the shown one checked. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | جديد | `editor.new` | A new, empty document in a tab of its own (Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 14 | فتح | `editor.open` | Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 15 | حفظ | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 16 | حفظ باسم | `editor.save.as` | Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 17 | تراجع | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 18 | إعادة | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 19 | بحث | `editor.find` | Find and replace (Ctrl+F, Ctrl+H), also with regular expressions. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 20 | الإملاء | `editor.spell` | Checks the spelling from the caret on (F7). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 21 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 22 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 23 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## EditorClosing (21)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 2 | Don't save | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 3 | Save all | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | Close Einkauf.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | notizen.md, not saved | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 7 | Close notizen.md | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 8 | New document, not saved | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 9 | Close New document | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 10 | New tab | `editor.newtab` | A new, empty document in a tab of its own (Ctrl+T, Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 11 | New | `editor.new` | A new, empty document in a tab of its own (Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 12 | Open | `editor.open` | Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | Save | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 14 | Save as | `editor.save.as` | Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 15 | Undo | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 16 | Redo | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 17 | Find | `editor.find` | Find and replace (Ctrl+F, Ctrl+H), also with regular expressions. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 18 | Spelling | `editor.spell` | Checks the spelling from the caret on (F7). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 19 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 20 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 21 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PrintDialog (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | نسخة أقل | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | نسخة أكثر | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 3 | الطابعة | `print.printer` | The printer, one of those the person added. A printer that cannot encrypt is named as such below. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 4 | الصفحات | `print.pages` | All pages, the one the window shows, or a selection; hidden for a document of one page. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 5 | الصفحات، مثلًا 1-3, 5 | `print.range` | The pages of the selection as people write them (1-3, 5); pages that are not there are said below the field and nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 6 | على الوجهين | `print.sides` | Off, turned over the long edge (as a book) or the short edge (as a pad). What the printer cannot do is greyed with the reason. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 7 | اللون | `print.color` | In colour, or black and white; a printer without colour has only the second. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 8 | أضف طابعة | `print.add` | Shows the field for the address and searches the home network; the system dialog asks before a printer is added. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 9 | أزل الطابعة | `print.remove` | Forgets the chosen printer. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 10 | إلغاء | `print.cancel` | Closes the dialog; nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 11 | اطبع | `print.send` | Sends the job; the system dialog asks first and names the app, document, printer, pages and copies. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 12 | حفظ | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | طباعة | `print.open` | Opens the print dialog for the document as it is shown, changes included (Ctrl+P). Only where the print service is there. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PrintDialogPhone (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | One copy fewer | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | One copy more | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 3 | Printer | `print.printer` | The printer, one of those the person added. A printer that cannot encrypt is named as such below. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 4 | Pages | `print.pages` | All pages, the one the window shows, or a selection; hidden for a document of one page. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 5 | Pages, for example 1-3, 5 | `print.range` | The pages of the selection as people write them (1-3, 5); pages that are not there are said below the field and nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 6 | Both sides | `print.sides` | Off, turned over the long edge (as a book) or the short edge (as a pad). What the printer cannot do is greyed with the reason. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 7 | Colour | `print.color` | In colour, or black and white; a printer without colour has only the second. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 8 | Add printer | `print.add` | Shows the field for the address and searches the home network; the system dialog asks before a printer is added. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 9 | Remove printer | `print.remove` | Forgets the chosen printer. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 10 | Cancel | `print.cancel` | Closes the dialog; nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 11 | Print | `print.send` | Sends the job; the system dialog asks first and names the app, document, printer, pages and copies. | NEU (11.20, Definition im Entwurf, Freigabe offen) |

## PrintKey (2)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `print.refuse` | System dialog: nothing is sent, the kept key stays (has the focus; no answer counts as this). | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | Trust the new key | `print.trust` | System dialog: the printer shows another key than when it was added. Only after this is anything sent, and the new key is kept. | NEU (11.20, Definition im Entwurf, Freigabe offen) |

## PdfHeld (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الزاوية العليا | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | الزاوية العليا الأخرى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | الزاوية السفلى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | الزاوية السفلى الأخرى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | رسم | `pdf.hold` | A press picks the annotation; dragging moves it on its page (at the edge the pages scroll on). Arrow keys: 8 points, with Shift 1. Escape lets go. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | تعديل | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 7 | تصغير | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 8 | تكبير | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 9 | حذف | `pdf.hold.delete` | Takes the annotation off its page (Delete); undo brings it back. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 10 | تم | `pdf.hold.done` | Lets go; the edit bar shows its tools again. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | العنصر التالي | `pdf.hold.next` | Picks the next field or annotation in reading order and scrolls to it; the way there without a pointer. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 12 | تراجع | `pdf.undo` | Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 13 | حفظ | `pdf.save` | Saves into the file (Ctrl+S). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfHeldPhone (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Upper corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Other upper corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | Lower corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | Other lower corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | Drawing | `pdf.hold` | A press picks the annotation; dragging moves it on its page (at the edge the pages scroll on). Arrow keys: 8 points, with Shift 1. Escape lets go. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 7 | Smaller | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 8 | Larger | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 9 | Delete | `pdf.hold.delete` | Takes the annotation off its page (Delete); undo brings it back. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 10 | Done | `pdf.hold.done` | Lets go; the edit bar shows its tools again. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | Next element | `pdf.hold.next` | Picks the next field or annotation in reading order and scrolls to it; the way there without a pointer. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 12 | Undo | `pdf.undo` | Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 13 | Save | `pdf.save` | Saves into the file (Ctrl+S). | NEU (11.3, Definition im Entwurf, Freigabe offen) |

## PdfSignField (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `pdf.sign.cancel` | Nothing is signed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Sign digitally | `pdf.sign.go` | Signs digitally: the system dialog asks first, the key stays in the signing service. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | Name in the field | `pdf.sign.name` | The name the field shows; it may stay empty. The certificate names the person anyway. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | Tenant | `pdf.sign.field` | An empty signature field of the document: asks for the name to be shown in it. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 7 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsTimeStamp (37)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الختم الزمني للتوقيعات الرقمية | `privacy.time_stamp` | The address of the provider of time stamps for digital signatures; empty: none. Enter stores it, also once more: the provider is then taken as it is now. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 3 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 4 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 36 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 37 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfStamped (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Sign digitally | `pdf.sign.go` | Signs digitally: the system dialog asks first, the key stays in the signing service. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Undo | `pdf.undo` | Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | Save | `pdf.save` | Saves into the file (Ctrl+S). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 6 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 7 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## MediaEmpty (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح… | `media.open` | Asks for a file to play in the system picker, starting in the folder of the file that plays (Ctrl+O at any time). The button stands in the empty window and where a file cannot be played. | NEU (9.7a, Definition im Entwurf, Freigabe offen) |
| 2 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 3 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ImagesCut (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `images.cut.cancel` | Leaves the picture as it was before, a turn made meanwhile included (Escape). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 2 | نسبة الأبعاد | `images.cut.ratio` | Free, or a fixed proportion that the frame then keeps; 4:3, 3:2 and 16:9 lie or stand as the picture does. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 3 | تدوير | `images.cut.turn` | A quarter turn clockwise; the frame stays on the same part (R). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 4 | الصورة كاملة | `images.cut.whole` | The frame around the whole picture again, or as large as the proportion allows. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 5 | اقتصاص | `images.cut.apply` | Cuts away what lies outside the frame (Enter). The file stays as it is until the picture is saved as a new one. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 6 | إطار الاقتصاص | `images.cut.frame` | Pull a corner or an edge, or the frame itself; also with the arrow keys (Shift: size, Ctrl: single points). It never leaves the picture. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 7 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 8 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 9 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ImagesCutPhone (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `images.cut.cancel` | Leaves the picture as it was before, a turn made meanwhile included (Escape). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 2 | Crop | `images.cut.apply` | Cuts away what lies outside the frame (Enter). The file stays as it is until the picture is saved as a new one. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 3 | Frame of the cut | `images.cut.frame` | Pull a corner or an edge, or the frame itself; also with the arrow keys (Shift: size, Ctrl: single points). It never leaves the picture. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 4 | Proportion | `images.cut.ratio` | Free, or a fixed proportion that the frame then keeps; 4:3, 3:2 and 16:9 lie or stand as the picture does. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 5 | Turn | `images.cut.turn` | A quarter turn clockwise; the frame stays on the same part (R). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 6 | Whole picture | `images.cut.whole` | The frame around the whole picture again, or as large as the proportion allows. | NEU (9.12, Definition im Entwurf, Freigabe offen) |

## ImagesShow (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | السابقة | `images.prev` | The picture before this one in its folder (arrow keys, Page Up). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 2 | إيقاف مؤقت | `images.show.pause` | Holds the show at this picture, or goes on (Space). While it holds, the controls stay. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 3 | التالية | `images.next` | The picture after this one in its folder (arrow keys, Page Down). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 4 | مدة العرض | `images.show.time` | How long each picture is shown: 3, 5, 10, 30 or 60 seconds. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 5 | إنهاء العرض | `images.show.end` | Ends the show at the picture shown last (Escape, F5). | NEU (9.12, Definition im Entwurf, Freigabe offen) |

## ImagesMore (19)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح… | `images.open` | Asks for a picture in the system picker, starting in the folder of the one shown (Ctrl+O). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 2 | تراجع | `images.undo` | Takes the last cut back (Ctrl+Z); the message about a cut offers it too. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 3 | اقتصاص | `images.cut` | Shows the frame over the picture (C). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 4 | حفظ باسم… | `images.save` | Asks in the system picker for a new file and writes the picture as it is shown, turned and cut (Ctrl+S). The old file stays as it is. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 5 | عرض الشرائح | `images.show` | Shows the pictures of the folder one after the other on the whole screen (F5). Only with more than one picture. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 6 | كخلفية | `images.background` | The picture as it is shown becomes the background of the desktop. The way back is in Settings, Appearance. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 7 | طباعة | `images.print` | Opens the print dialog for the picture as it is shown (Ctrl+P). | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 8 | السابقة | `images.prev` | The picture before this one in its folder (arrow keys, Page Up). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 9 | التالية | `images.next` | The picture after this one in its folder (arrow keys, Page Down). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 10 | أصغر | `images.zoom` | Smaller or larger around the middle (+ and −, also Ctrl and the wheel); the number between them is the size now. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 11 | أكبر | `images.zoom` | Smaller or larger around the middle (+ and −, also Ctrl and the wheel); the number between them is the size now. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 12 | ملاءمة | `images.fit` | As large as the window allows (0). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 13 | الحجم الفعلي | `images.actual` | One point of the screen per point of the picture (1). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 14 | تدوير | `images.turn` | A quarter turn clockwise (R). Only what is shown turns; “Save as” writes it into a new file. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 15 | نص | `images.text` | Reads the text in the picture and shows or hides the text bar. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 16 | المزيد | `images.more` | The commands that have no button. Only what can be done now is in the menu. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 17 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 18 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 19 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ImagesLeaving (15)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `images.leave.cancel` | Stays with the picture. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 2 | Don't save | `images.leave.drop` | Goes on without the changes; the file is as it was. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 3 | Save as… | `images.leave.save` | Asks for the new file, saves and then goes on. Where nothing can be saved it is not offered. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 4 | Previous | `images.prev` | The picture before this one in its folder (arrow keys, Page Up). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 5 | Next | `images.next` | The picture after this one in its folder (arrow keys, Page Down). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 6 | Smaller | `images.zoom` | Smaller or larger around the middle (+ and −, also Ctrl and the wheel); the number between them is the size now. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 7 | Larger | `images.zoom` | Smaller or larger around the middle (+ and −, also Ctrl and the wheel); the number between them is the size now. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 8 | Fit | `images.fit` | As large as the window allows (0). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 9 | Actual size | `images.actual` | One point of the screen per point of the picture (1). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 10 | Turn | `images.turn` | A quarter turn clockwise (R). Only what is shown turns; “Save as” writes it into a new file. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 11 | Text | `images.text` | Reads the text in the picture and shows or hides the text bar. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 12 | More | `images.more` | The commands that have no button. Only what can be done now is in the menu. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 13 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 14 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 15 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ImagesOpening (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `images.stop` | Gives up a picture that takes longer than a second to open. A drawing that needs more than 20 seconds is given up by itself. | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 2 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 3 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ImagesEmpty (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح… | `images.open` | Asks for a picture in the system picker, starting in the folder of the one shown (Ctrl+O). | NEU (9.12, Definition im Entwurf, Freigabe offen) |
| 2 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 3 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DesktopOwnPicture (3)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 2 | الصور | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 3 | سلة المحذوفات | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |

## MediaPictures (21)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | بلا ترجمة | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | vorhanden |
| 2 | العربية · في الملف | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | vorhanden |
| 3 | Deutsch · في الملف | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | vorhanden |
| 4 | film.idx · English · بجانب الملف | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | vorhanden |
| 5 | إضافة ملف ترجمة… | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | vorhanden |
| 6 | الموضع | `media.seek` | Position in the file; arrow keys step 10 s. | vorhanden |
| 7 | الملف السابق | `media.prev` | Previous file of the list. | vorhanden |
| 8 | عشر ثوانٍ إلى الوراء | `media.jump` | Ten seconds back or forward in the file (arrow keys; in Arabic the other way round). | NEU (9.7c, Definition im Entwurf, Freigabe offen) |
| 9 | إيقاف مؤقت | `media.play` | Plays or pauses (Space). | vorhanden |
| 10 | عشر ثوانٍ إلى الأمام | `media.jump` | Ten seconds back or forward in the file (arrow keys; in Arabic the other way round). | NEU (9.7c, Definition im Entwurf, Freigabe offen) |
| 11 | الملف التالي | `media.next` | Next file of the list. | vorhanden |
| 12 | كتم صوت الوسائط | `media.mute` | Mutes or unmutes this app. | vorhanden |
| 13 | صوت الوسائط | `media.volume` | Volume of this app only, on top of the system volume; arrow keys step 5. | vorhanden |
| 14 | ترتيب عشوائي | `media.shuffle` | Switches random order on or off. | vorhanden |
| 15 | التكرار | `media.repeat` | Steps through: no repeat, repeat the list, repeat this file. | vorhanden |
| 16 | الترجمة | `media.subtitles` | Opens the list of subtitle tracks: in the file, beside the file (.srt, .vtt, .ass), off, add a file. | vorhanden |
| 17 | قائمة التشغيل | `media.list` | Shows or hides the play list at the end side. | vorhanden |
| 18 | ملء الشاشة | `media.fullscreen` | Full screen (F); Esc leaves it. | vorhanden |
| 19 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 20 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 21 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## MediaPicturesPhone (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Position | `media.seek` | Position in the file; arrow keys step 10 s. | vorhanden |
| 2 | Previous file | `media.prev` | Previous file of the list. | vorhanden |
| 3 | Ten seconds back | `media.jump` | Ten seconds back or forward in the file (arrow keys; in Arabic the other way round). | NEU (9.7c, Definition im Entwurf, Freigabe offen) |
| 4 | Pause | `media.play` | Plays or pauses (Space). | vorhanden |
| 5 | Ten seconds forward | `media.jump` | Ten seconds back or forward in the file (arrow keys; in Arabic the other way round). | NEU (9.7c, Definition im Entwurf, Freigabe offen) |
| 6 | Next file | `media.next` | Next file of the list. | vorhanden |
| 7 | Mute media | `media.mute` | Mutes or unmutes this app. | vorhanden |
| 8 | Media volume | `media.volume` | Volume of this app only, on top of the system volume; arrow keys step 5. | vorhanden |
| 9 | Random order | `media.shuffle` | Switches random order on or off. | vorhanden |
| 10 | Repeat | `media.repeat` | Steps through: no repeat, repeat the list, repeat this file. | vorhanden |
| 11 | Subtitles | `media.subtitles` | Opens the list of subtitle tracks: in the file, beside the file (.srt, .vtt, .ass), off, add a file. | vorhanden |
| 12 | Play list | `media.list` | Shows or hides the play list at the end side. | vorhanden |
| 13 | Full screen | `media.fullscreen` | Full screen (F); Esc leaves it. | vorhanden |

## MediaListPhone (21)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | قائمة التشغيل | `media.list.choose` | Chooses a saved list or "This folder". | vorhanden |
| 2 | حفظ القائمة | `media.list.save` | Saves the current list under a name (a file in Music). | vorhanden |
| 3 | يا مال الشام.flac | `media.list.item` | Plays this entry; dragging changes the order. | vorhanden |
| 4 | لما بدا يتثنى.flac | `media.list.item` | Plays this entry; dragging changes the order. | vorhanden |
| 5 | زوروني.flac | `media.list.item` | Plays this entry; dragging changes the order. | vorhanden |
| 6 | البنت الشلبية.flac | `media.list.item` | Plays this entry; dragging changes the order. | vorhanden |
| 7 | نسم علينا الهوى.flac | `media.list.item` | Plays this entry; dragging changes the order. | vorhanden |
| 8 | قدك المياس.flac | `media.list.item` | Plays this entry; dragging changes the order. | vorhanden |
| 9 | الموضع | `media.seek` | Position in the file; arrow keys step 10 s. | vorhanden |
| 10 | الملف السابق | `media.prev` | Previous file of the list. | vorhanden |
| 11 | عشر ثوانٍ إلى الوراء | `media.jump` | Ten seconds back or forward in the file (arrow keys; in Arabic the other way round). | NEU (9.7c, Definition im Entwurf, Freigabe offen) |
| 12 | إيقاف مؤقت | `media.play` | Plays or pauses (Space). | vorhanden |
| 13 | عشر ثوانٍ إلى الأمام | `media.jump` | Ten seconds back or forward in the file (arrow keys; in Arabic the other way round). | NEU (9.7c, Definition im Entwurf, Freigabe offen) |
| 14 | الملف التالي | `media.next` | Next file of the list. | vorhanden |
| 15 | كتم صوت الوسائط | `media.mute` | Mutes or unmutes this app. | vorhanden |
| 16 | صوت الوسائط | `media.volume` | Volume of this app only, on top of the system volume; arrow keys step 5. | vorhanden |
| 17 | ترتيب عشوائي | `media.shuffle` | Switches random order on or off. | vorhanden |
| 18 | التكرار | `media.repeat` | Steps through: no repeat, repeat the list, repeat this file. | vorhanden |
| 19 | الترجمة | `media.subtitles` | Opens the list of subtitle tracks: in the file, beside the file (.srt, .vtt, .ass), off, add a file. | vorhanden |
| 20 | قائمة التشغيل | `media.list` | Shows or hides the play list at the end side. | vorhanden |
| 21 | ملء الشاشة | `media.fullscreen` | Full screen (F); Esc leaves it. | vorhanden |

## SheetLosses (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | ما سيضيع | `sheet.losses.show` | Shows what a save would lose of this file. Only while there is something to lose: after a save into the file it is gone. | NEU (9.14, Definition im Entwurf, Freigabe offen) |
| 2 | فهمت | `sheet.losses.ok` | Closes the view (Enter, Escape). Nothing was written; the view opened by itself with the file. | NEU (9.14, Definition im Entwurf, Freigabe offen) |
| 3 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 4 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 5 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SheetBeyond (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فهمت | `sheet.beyond.ok` | Closes the notice (Enter, Escape): the file has more rows or columns than a sheet shows. Nothing is lost; saved as CSV it keeps them. | NEU (9.14, Definition im Entwurf, Freigabe offen) |
| 2 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 3 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SheetLossesPhone (2)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | What gets lost | `sheet.losses.show` | Shows what a save would lose of this file. Only while there is something to lose: after a save into the file it is gone. | NEU (9.14, Definition im Entwurf, Freigabe offen) |
| 2 | Got it | `sheet.losses.ok` | Closes the view (Enter, Escape). Nothing was written; the view opened by itself with the file. | NEU (9.14, Definition im Entwurf, Freigabe offen) |

## LeaveSession (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `desk.leave.cancel` | Nothing ends and the session stays (has the focus; Escape does the same). | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | تبديل المستخدم | `desk.leave.confirm` | Every app is asked to close its windows, one with unsaved work asks its own question first. Then the session ends; whoever signs in next finds only their own files, app data, settings and notifications. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 3 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 4 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 5 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 6 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 7 | الموسيقى | `files.place` | Opens the place in this window. | vorhanden |
| 8 | إخراج ذاكرة USB | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 9 | ذاكرة USB | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 10 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 11 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 12 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 13 | مشاريع | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 14 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 15 | فواتير | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | تقرير.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 18 | مخطط.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 19 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 20 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 21 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 22 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 23 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 24 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 25 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 26 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 27 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 28 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 29 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 30 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 31 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 32 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 33 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 34 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 35 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 36 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 37 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 38 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 39 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 40 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 41 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 42 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## LockedOthers (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Show password | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 2 | Password of Anas | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 3 | Sign in | `login.submit` | Signs in. | vorhanden |
| 4 | Use PIN | `login.method` | Switches the field to the other sign-in method the user has set up (PIN; fingerprint, face, voice only with the hardware). | vorhanden |
| 5 | Input language: English | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 6 | Accessibility | `login.access` | Opens the accessibility menu (large text, high contrast, screen reader, on-screen keyboard); takes effect at once. | vorhanden |
| 7 | Power options | `qs.power` | Opens the power menu: Suspend, Restart, Power off, Sign out, Switch user. | vorhanden |

## LoginOpening (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | أنس | `login.user` | Selects the user; the password field belongs to the selected user. Arrow keys move, the list is one Tab stop. | vorhanden |
| 2 | ليلى | `login.user` | Selects the user; the password field belongs to the selected user. Arrow keys move, the list is one Tab stop. | vorhanden |
| 3 | سامر | `login.user` | Selects the user; the password field belongs to the selected user. Arrow keys move, the list is one Tab stop. | vorhanden |
| 4 | إظهار كلمة المرور | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 5 | كلمة مرور ليلى | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 6 | تسجيل الدخول | `login.submit` | Signs in. | vorhanden |
| 7 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 8 | تسهيلات الاستخدام | `login.access` | Opens the accessibility menu (large text, high contrast, screen reader, on-screen keyboard); takes effect at once. | vorhanden |
| 9 | خيارات الطاقة | `qs.power` | Opens the power menu: Suspend, Restart, Power off, Sign out, Switch user. | vorhanden |

## LoginByName (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | اسم المستخدم | `login.name` | Who signs in, typed: only where the accounts are not listed (setting "Show users at sign-in"), several people have one and nobody is signed in. The name of the account or the one shown for it; Enter leads to the password. A name nobody has is answered like a wrong password. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | إظهار كلمة المرور | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 3 | كلمة المرور | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 4 | تسجيل الدخول | `login.submit` | Signs in. | vorhanden |
| 5 | استخدام الرمز PIN | `login.method` | Switches the field to the other sign-in method the user has set up (PIN; fingerprint, face, voice only with the hardware). | vorhanden |
| 6 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 7 | تسهيلات الاستخدام | `login.access` | Opens the accessibility menu (large text, high contrast, screen reader, on-screen keyboard); takes effect at once. | vorhanden |
| 8 | خيارات الطاقة | `qs.power` | Opens the power menu: Suspend, Restart, Power off, Sign out, Switch user. | vorhanden |

## CompactSignOut (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | تسجيل الخروج | `mobile.power.signout` | In the power menu of the phone, only where somebody else has an account: names the open apps and asks. After the second press each is asked to close, one with unsaved work asks its own question first; then the sign-in offers everybody with an account. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | إلغاء | `mobile.power.cancel` | Closes the question; nothing ends. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 3 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 4 | ابحث في الهاتف | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 5 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 6 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 7 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 9 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 12 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactLeaving (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | البقاء | `mobile.leaving.stay` | Signing out, the restart or switching off is given up; the app stays open as it is. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | تسجيل الخروج على أي حال | `mobile.leaving.anyway` | Ends the apps that are still open without waiting any longer; what they did not save is lost. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 3 | حفظ | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | عدم الحفظ | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | إلغاء | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 7 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactSignIn (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Anas | `mobile.signin.user` | Chooses who signs in. Offered only while nobody is signed in: a locked session belongs to its owner until they sign out. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | Samer | `mobile.signin.user` | Chooses who signs in. Offered only while nobody is signed in: a locked session belongs to its owner until they sign out. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 3 | Back | `mobile.signin.back` | Back to the lock screen; what was typed is forgotten. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 4 | Show password | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 5 | Password of Layla | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 6 | Sign in | `login.submit` | Signs in. | vorhanden |
| 7 | Use PIN | `login.method` | Switches the field to the other sign-in method the user has set up (PIN; fingerprint, face, voice only with the hardware). | vorhanden |

## TasksPerformance (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | العمليات | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 2 | الأداء | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 3 | الخدمات | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 4 | بدء التشغيل | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 5 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 6 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 7 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## TasksPerformancePhone (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Processes | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 2 | Performance | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 3 | Services | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 4 | Startup | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |

## CompactHomeLow (24)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الصفحة 1 | `mobile.page` | Shows this page of the app grid; a swipe sideways over the grid does the same, in reading direction. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 2 | الصفحة 2 | `mobile.page` | Shows this page of the app grid; a swipe sideways over the grid does the same, in reading direction. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 3 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 4 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 5 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 6 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 7 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | ابحث عن تطبيقات وملفات | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 9 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 12 | الطرفية | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 13 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 14 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 15 | Firefox | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 16 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 17 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 18 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 19 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 20 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 21 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 22 | التطبيقات الأخيرة | `mobile.recents` | Opens the recent apps; a swipe up from the bottom edge does the same. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 23 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |
| 24 | رجوع | `mobile.back` | One step back: closes the sheet or page on top; on the home screen it does nothing. | NEU (7.35, Definition im Entwurf, Freigabe offen) |

## SysDriveUnlock (3)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | فتح القفل | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | كلمة مرور الذاكرة | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |

## SysDrivePassword (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | Encrypt | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | New password | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | Repeat the password | `drive.repeat` | System dialog, a new password: typed once more; a difference or less than 8 characters is said below the field. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |

## CompactDriveUnlock (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | كلمة مرور الذاكرة | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | فتح القفل | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | إلغاء | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 5 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactDrivePassword (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | New password | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | Repeat the password | `drive.repeat` | System dialog, a new password: typed once more; a difference or less than 8 characters is said below the field. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | Encrypt | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | Cancel | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 5 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 6 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## DisksLocked (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إخراج STICK | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 2 | فتح قفل ذاكرة USB بسعة 64.0 غيغابايت | `disks.unlock` | The system dialog asks for the password of the encrypted drive; after it the drive is mounted. A partition of another system is only read. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | فتح قفل قرص بسعة 500.0 غيغابايت | `disks.unlock` | The system dialog asks for the password of the encrypted drive; after it the drive is mounted. A partition of another system is only read. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 5 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 7 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksFormatSecret (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Name of the storage | `disks.format.name` | Name of the new file system (FAT32 at most 11 characters, exFAT 15, ext4 16); an error text below the field says what does not fit. | vorhanden |
| 2 | exFAT | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 3 | ext4 | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 4 | Encrypt with a password | `disks.format.encrypt` | The new file system lies in an encrypted partition; the system dialog asks for the new password. Off: as before. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 5 | Cancel | `disks.format.cancel` | Closes the dialog; nothing is written. | vorhanden |
| 6 | Format | `disks.format.go` | Formats after this question; the window shows the progress in percent. | vorhanden |
| 7 | Drives | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | Partitions | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 10 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 11 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksPartitions (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المزيد عن Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | إنشاء قسم… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | إعادة التقسيم… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 4 | محو آمن… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 5 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 7 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 8 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 9 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksCreate (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Name | `disks.change.name` | The name of the partition as the lists show it. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | Size in GB | `disks.change.size` | The size in GB with the sign for decimals of the person’s language; what does not fit is said below the field. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | exFAT | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 4 | ext4 | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 5 | Encrypt with a password | `disks.format.encrypt` | The new file system lies in an encrypted partition; the system dialog asks for the new password. Off: as before. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 6 | Cancel | `disks.change.cancel` | Closes the question; nothing is changed. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 7 | Create | `disks.change.go` | Goes on to the administrator in the system dialog; only then the drive service changes the disk. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | More about Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | New partition… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 10 | Set up anew… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 11 | Erase securely… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 12 | Drives | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 13 | Partitions | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 14 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 15 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksDelete (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `disks.change.cancel` | Closes the question; nothing is changed. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | حذف | `disks.change.go` | Goes on to the administrator in the system dialog; only then the drive service changes the disk. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | المزيد عن Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 4 | إنشاء قسم… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 5 | إعادة التقسيم… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | محو آمن… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 7 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 10 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 11 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksErase (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | The disk erases itself | `disks.erase.way` | The disk erases itself, throws its key away, or is overwritten; only what this disk can do is offered. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 2 | Destroy the key | `disks.erase.way` | The disk erases itself, throws its key away, or is overwritten; only what this disk can do is offered. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 3 | Overwrite | `disks.erase.way` | The disk erases itself, throws its key away, or is overwritten; only what this disk can do is offered. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 4 | Cancel | `disks.change.cancel` | Closes the question; nothing is changed. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 5 | Erase | `disks.change.go` | Goes on to the administrator in the system dialog; only then the drive service changes the disk. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | More about Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 7 | New partition… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | Set up anew… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | Erase securely… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 10 | Drives | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 11 | Partitions | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksWork (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 4 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 5 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ExplorerLocked (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Home folder | `files.place` | Opens the place in this window. | vorhanden |
| 2 | Documents | `files.place` | Opens the place in this window. | vorhanden |
| 3 | Eject STICK | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 4 | STICK | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 5 | USB drive 64.0 GB | `files.locked` | An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 6 | Trash | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 7 | This device | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 8 | Unlock USB drive 64.0 GB | `files.locked` | An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 9 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 10 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 11 | New folder | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 12 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 13 | Show as list | `files.view` | Switches the folder between grid and list. | vorhanden |
| 14 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 15 | Search everywhere | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 16 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 17 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 18 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## FilesPack (32)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | عطلة | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 2 | رسالة.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 3 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 4 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 5 | ابحث هنا | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 6 | أين يُبحث | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | vorhanden |
| 7 | عرض كقائمة | `files.view` | Switches the folder between grid and list. | vorhanden |
| 8 | جزء المعاينة | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 9 | جهتان متجاورتان | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 10 | المجلد الرئيسي | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 11 | المستندات | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 12 | البداية | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 13 | هذا الجهاز | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 14 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 15 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 16 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 17 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 18 | إخراج ذاكرة KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 19 | ذاكرة KINGSTON | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 20 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 21 | إلغاء | `files.pack.cancel` | Closes the question; nothing is packed. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 22 | ضغط | `files.pack.go` | Packs in the background with progress and Cancel; what breaks off leaves nothing. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 23 | ZIP | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 24 | 7z | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 25 | tar.zst | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 26 | التقسيم | `files.pack.parts` | One archive, or parts of 100 MB, 700 MB, 1 GB or just below 4 GB. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 27 | اسم الأرشيف | `files.pack.name` | The name of the archive without its ending; a name that is taken gets a number. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 28 | كلمة المرور (اختياري) | `files.pack.password` | Encrypts the archive (AES-256). A kind that cannot be encrypted has no field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 29 | تكرار كلمة المرور | `files.pack.repeat` | The password once more; a difference is said below the field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 30 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 31 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 32 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactFilesPack (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `files.pack.cancel` | Closes the question; nothing is packed. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 2 | Compress | `files.pack.go` | Packs in the background with progress and Cancel; what breaks off leaves nothing. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 3 | ZIP | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 4 | 7z | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 5 | tar.zst | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 6 | Split | `files.pack.parts` | One archive, or parts of 100 MB, 700 MB, 1 GB or just below 4 GB. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 7 | Name of the archive | `files.pack.name` | The name of the archive without its ending; a name that is taken gets a number. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 8 | Password (optional) | `files.pack.password` | Encrypts the archive (AES-256). A kind that cannot be encrypted has no field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 9 | Repeat the password | `files.pack.repeat` | The password once more; a difference is said below the field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |

## SharedFolders (32)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | نسخ من جديد: عقود | `files.share.again` | The app gets the item as it is now, under the same name. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 2 | إنهاء مشاركة عقود | `files.share.stop` | Ends the share: an app’s copy is removed at once, a device sees the item no longer. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 3 | عقود | `files.share.item` | Shows the shared item in its folder; one that is gone the folder it lay in. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 4 | إنهاء مشاركة عقود | `files.share.stop` | Ends the share: an app’s copy is removed at once, a device sees the item no longer. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 5 | عقود | `files.share.item` | Shows the shared item in its folder; one that is gone the folder it lay in. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 6 | إنهاء مشاركة ميزانية 2027.xlsx | `files.share.stop` | Ends the share: an app’s copy is removed at once, a device sees the item no longer. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 7 | ميزانية 2027.xlsx | `files.share.item` | Shows the shared item in its folder; one that is gone the folder it lay in. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 8 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 9 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 10 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 11 | جزء المعاينة | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 12 | عرض كقائمة | `files.view` | Switches the folder between grid and list. | vorhanden |
| 13 | جهتان متجاورتان | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 14 | بحث في كل مكان | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 15 | البداية | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 16 | هذا الجهاز | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 17 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 18 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 19 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 20 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 21 | إخراج ذاكرة KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 22 | ذاكرة KINGSTON | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 23 | برامج Linux | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 24 | Notepad++ | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 25 | Signal | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 26 | حاوية web-dev | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 27 | المجلدات المشتركة | `files.shared` | Opens the shared folders: folders that several areas see at the same time. | vorhanden |
| 28 | KM One | `files.peer` | Opens what a paired device shares through Mesh; a device that is not connected is shown disabled. | vorhanden |
| 29 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 30 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 31 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 32 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ShareWith (43)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Open | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 2 | Cut | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 3 | Copy | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 4 | Rename | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | Move to the Trash | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | Compress as zip | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | Compress… | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 8 | Send to | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 9 | Share with | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 10 | Properties | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 11 | mousepad | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 12 | KM One | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 13 | Laptop | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 14 | All shares | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 15 | Contracts | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | Budget 2027.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 18 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 19 | Search here | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 20 | Search where | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | vorhanden |
| 21 | Show as list | `files.view` | Switches the folder between grid and list. | vorhanden |
| 22 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 23 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 24 | Home folder | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 25 | Documents | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 26 | Start | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 27 | This device | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 28 | Home folder | `files.place` | Opens the place in this window. | vorhanden |
| 29 | Documents | `files.place` | Opens the place in this window. | vorhanden |
| 30 | Downloads | `files.place` | Opens the place in this window. | vorhanden |
| 31 | Pictures | `files.place` | Opens the place in this window. | vorhanden |
| 32 | Eject KINGSTON drive | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 33 | KINGSTON drive | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 34 | Linux programs | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 35 | Notepad++ | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 36 | Signal | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 37 | Container web-dev | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 38 | Shared folders | `files.shared` | Opens the shared folders: folders that several areas see at the same time. | vorhanden |
| 39 | KM One | `files.peer` | Opens what a paired device shares through Mesh; a device that is not connected is shown disabled. | vorhanden |
| 40 | Trash | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 41 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 42 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 43 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactFiles (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مجلد جديد | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 2 | لصق | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 3 | تحديد الكل | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 4 | تراجع | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | الخصائص | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | عرض كقائمة | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | إظهار الملفات المخفية | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 8 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 9 | الأماكن | `files.places` | A phone’s way to every place: the menu holds what the sidebar of a wide window shows. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 10 | بحث | `files.search.open` | A phone: shows the search field in a row of its own and types into it; again: puts it and its text away. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 11 | المزيد | `files.more` | A phone: the menu of the folder (new folder, paste, select all, as a list, hidden files, properties). | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 12 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 13 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 14 | المكتب.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 15 | رسالة.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 18 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactSharedFolders (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 2 | Places | `files.places` | A phone’s way to every place: the menu holds what the sidebar of a wide window shows. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 3 | Search | `files.search.open` | A phone: shows the search field in a row of its own and types into it; again: puts it and its text away. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 4 | Open Documents | `files.place` | Opens the place in this window. | vorhanden |
| 5 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 6 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactPicker (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `files.pick.cancel` | The app gets nothing. | NEU (9.2b, Definition im Entwurf, Freigabe offen) |
| 2 | Choose | `files.pick.choose` | Hands the chosen file to the app named in the bar; the app gets this one file and nothing else. | NEU (9.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 4 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 5 | Places | `files.places` | A phone’s way to every place: the menu holds what the sidebar of a wide window shows. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 6 | Search | `files.search.open` | A phone: shows the search field in a row of its own and types into it; again: puts it and its text away. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 7 | More | `files.more` | A phone: the menu of the folder (new folder, paste, select all, as a list, hidden files, properties). | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 8 | Contracts | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 9 | Office.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 10 | Letter.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 11 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## ViewWatched (15)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إيقاف | `view.stop` | Ends the remote view at once; the other device is told (mesh.view_stop). The pill stands above every window as long as somebody watches. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 2 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 3 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 4 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 5 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 6 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 7 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 8 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 9 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 10 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 11 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 14 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 15 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## CompactViewWatched (3)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 2 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |
| 3 | Stop | `view.stop` | Ends the remote view at once; the other device is told (mesh.view_stop). The pill stands above every window as long as somebody watches. | NEU (6.7, Definition im Entwurf, Freigabe offen) |

## ViewIncoming (19)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Whole screen | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 2 | Einkaufsliste.txt | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 3 | Files | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 4 | Deny | `view.deny` | Nothing is shown (has the focus; no answer within a minute counts as this). | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 5 | Allow | `view.allow` | Allows the view of what is chosen. Nothing is shown before. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 6 | Trash | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 7 | USB drive | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 8 | Overview | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 9 | All apps | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 10 | Search | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 11 | Files | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | Browser | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | Terminal | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 14 | Text editor | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 15 | Ultar Store | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 16 | Settings | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 17 | Input language: English | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 18 | Quick settings | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 19 | Calendar and notifications | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## ViewIncomingMany (22)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الشاشة كاملة | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 2 | محرر النصوص · Einkaufsliste.txt | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 3 | الملفات | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 4 | Ultar OS · Web | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 5 | الطرفية · anas@ultar | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 6 | المستند · عقد الإيجار.docx | `view.what` | What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 7 | رفض | `view.deny` | Nothing is shown (has the focus; no answer within a minute counts as this). | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 8 | سماح | `view.allow` | Allows the view of what is chosen. Nothing is shown before. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 9 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 10 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 11 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 12 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 13 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 14 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 15 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 16 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 17 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 18 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 19 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 20 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 21 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 22 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## RemoteRunning (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إرسال مفاتيح | `remote.keys` | Sends a combination of keys this device would keep for itself (Ctrl+Alt+Delete, Alt+Tab, the Super key …). | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 2 | جودة الصورة | `remote.quality` | Smooth picture or sharp pixels. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 3 | لوحة المفاتيح | `remote.keyboard` | Shows or hides the on-screen keyboard. Only where a finger touched the window; what it writes – Arabic, composed letters – goes over as text, not as keys. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 4 | ملء الشاشة | `remote.fullscreen` | The picture over the whole screen, and back. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 5 | إيقاف | `remote.stop` | Ends the view; the window offers to look again. | NEU (6.7, Definition im Entwurf, Freigabe offen) |
| 6 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 7 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## MeshIncomingDraft (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | رفض | `mesh.decline` | Declines the offer; the sending device is told. No answer within 60 seconds counts as declined. | vorhanden |
| 2 | قبول | `mesh.accept` | Accepts the offer (mesh.handoff_answer): the file is received, checked and opened in the named app at the same place. Until then nothing is stored and nothing is opened. | vorhanden |
| 3 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 4 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 5 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 6 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 7 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 8 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 9 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 10 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 11 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 14 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 15 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 16 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## CompactMeshIncomingDraft (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Accept | `mesh.accept` | Accepts the offer (mesh.handoff_answer): the file is received, checked and opened in the named app at the same place. Until then nothing is stored and nothing is opened. | vorhanden |
| 2 | Decline | `mesh.decline` | Declines the offer; the sending device is told. No answer within 60 seconds counts as declined. | vorhanden |
| 3 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 4 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## SettingsMeshRefused (41)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Mesh | `mesh.toggle` | Switches Mesh on or off at once (mesh.set_enabled). Off: no port is open and no device sees this one; paired devices stay paired. The quick-settings tile shows the same state. | vorhanden |
| 2 | Pair again with KM One | `mesh.near.pair` | Opens the dialog to type the code the named nearby device shows. | vorhanden |
| 3 | Remove KM One | `mesh.unpair` | Asks "Unpair this device?" and then forgets it (mesh.unpair): open offers fail, it needs a new code to come back. | vorhanden |
| 4 | Remove beelink | `mesh.unpair` | Asks "Unpair this device?" and then forgets it (mesh.unpair): open offers fail, it needs a new code to come back. | vorhanden |
| 5 | Pair a device | `mesh.pair` | Opens the pairing dialog: this device shows a six-digit code (valid 5 minutes, 5 attempts) for the other device to type. | vorhanden |
| 6 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 7 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 40 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 41 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CallHereOutput (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء الكتم | `phone.mute` | Mutes or unmutes the microphone. | vorhanden |
| 2 | إنهاء المكالمة | `phone.hangup` | Ends the call. | vorhanden |
| 3 | تبديل جهاز الإخراج | `call.output` | The next output for the sound of the call on this computer (loudspeaker, headset); the line above names the one in use. Shown only where there is more than one. | NEU (6.8, Definition im Entwurf, Freigabe offen) |
| 4 | إخفاء الإشعار | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 5 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 6 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 7 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 8 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 9 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 10 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 11 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 14 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 15 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 16 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 17 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 18 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## CallHereVideo (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Answer | `phone.accept` | Accepts the call and shows the in-call surface. | vorhanden |
| 2 | Decline | `phone.decline` | Declines the call. | vorhanden |
| 3 | Hide the notification | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 4 | Trash | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 5 | USB drive | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 6 | Overview | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 7 | All apps | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 8 | Search | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 9 | Files | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 10 | Browser | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 11 | Terminal | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | Text editor | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | Ultar Store | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 14 | Settings | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 15 | Input language: English | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 16 | Quick settings | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 17 | Calendar and notifications | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## SettingsNetworkShare (40)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المشاركة | `network.share` | Shares this device's internet at the chosen port, or ends it. The row says how it stands, or what is in the way (a router at that cable, no cable, Wi-Fi off, the port carries this device's own internet) – it goes on by itself once that is over. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 2 | منفذ الضيوف | `network.share.port` | The port the guests are at: every wired port but the one with the internet, and Wi-Fi cards that can be an access point. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 3 | افتح شبكتك أيضًا | `network.share.lan` | Guests may also reach the networks this device is in (the printer at home). Off: only the internet. This device itself they never reach. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 4 | التشغيل عند بدء الجهاز | `network.share.start` | Sharing starts with the device. Off: it ends when the device goes off. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 5 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 6 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 39 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 40 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNetworkShareWifi (43)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Hide password | `network.share.password` | Shows the password a guest types, or hides it again. It is never shown unasked. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 2 | Change… | `network.share.wifi` | Asks for another name and password of the guests' Wi-Fi; what is left empty stays as it is. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 3 | Frequency band | `network.share.band` | Automatic, 2.4 GHz or 5 GHz. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 4 | Sharing | `network.share` | Shares this device's internet at the chosen port, or ends it. The row says how it stands, or what is in the way (a router at that cable, no cable, Wi-Fi off, the port carries this device's own internet) – it goes on by itself once that is over. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 5 | Port for the guests | `network.share.port` | The port the guests are at: every wired port but the one with the internet, and Wi-Fi cards that can be an access point. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 6 | Open your network as well | `network.share.lan` | Guests may also reach the networks this device is in (the printer at home). Off: only the internet. This device itself they never reach. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 7 | Turn on at start | `network.share.start` | Sharing starts with the device. Off: it ends when the device goes off. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 8 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 9 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 42 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 43 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DesktopWaiting (19)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 2 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 3 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 4 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 5 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 6 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 7 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 8 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 9 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 10 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 11 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 13 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 14 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |
| 15 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 16 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 17 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 18 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 19 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |

## PhoneWaiting (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | التطبيقات الأخيرة، تنتظر نافذة جديدة | `mobile.nav.recents` | Shows the recent apps. The gold point on it: an app opened a window behind the one in use; it goes as soon as somebody turns to that window or closes it. | NEU (2.20, Definition im Entwurf, Freigabe offen) |
| 2 | الشاشة الرئيسية | `mobile.nav.home` | The home screen. | NEU (2.20, Definition im Entwurf, Freigabe offen) |
| 3 | رجوع | `mobile.nav.back` | One step back in the app in front. | NEU (2.20, Definition im Entwurf, Freigabe offen) |
| 4 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 5 | ابحث في الهاتف | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 6 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 7 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 9 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 12 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 13 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |

## HelperMemoryRings (52)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | تعديل: رمز باب المكتب يتغيّر كل شهر | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | vorhanden |
| 2 | نسيان: رمز باب المكتب يتغيّر كل شهر | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | vorhanden |
| 3 | تعديل: منى تحبّ الشاي | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | vorhanden |
| 4 | نسيان: منى تحبّ الشاي | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | vorhanden |
| 5 | تعديل: مقاس ورق الطابعة القديمة A4 | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | vorhanden |
| 6 | نسيان: مقاس ورق الطابعة القديمة A4 | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | vorhanden |
| 7 | تعديل: الاتصال بالبنك | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | vorhanden |
| 8 | نسيان: الاتصال بالبنك | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | vorhanden |
| 9 | تعديل: إرسال تقرير الربع الثالث | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | vorhanden |
| 10 | نسيان: إرسال تقرير الربع الثالث | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | vorhanden |
| 11 | نشط | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 12 | أساسي | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 13 | حديث | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 14 | الأرشيف | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 15 | نسيان الكل | `assistant.memory.clear` | Asks in the system dialog "Forget all notes and tasks?" and then removes them all. | vorhanden |
| 16 | رجوع إلى المساعد | `assistant.back` | Returns to Settings › Assistant (Alt+Left; in Arabic the arrow points right). | vorhanden |
| 17 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 18 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 42 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 43 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 44 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 45 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 46 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 47 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 48 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 49 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 50 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 51 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 52 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactHelperMemoryRings (10)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Show everything | `assistant.memory.ring.all` | The phone, over the lists: shows every note and task again. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 2 | رجوع | `assistant.back` | Returns to Settings › Assistant (Alt+Left; in Arabic the arrow points right). | vorhanden |
| 3 | Edit: Old printer: A4 | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | vorhanden |
| 4 | Forget: Old printer: A4 | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | vorhanden |
| 5 | Active | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 6 | Core | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 7 | Recent | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 8 | Archive | `assistant.memory.ring` | Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything. | NEU (5.3a, Definition im Entwurf, Freigabe offen) |
| 9 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 10 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## HelperSuggestion (22)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | نفّذ | `helper.suggestion.yes` | The assistant does the one thing it proposed; no second question. | NEU (5.3b, Definition im Entwurf, Freigabe offen) |
| 2 | ليس الآن | `helper.suggestion.no` | The proposal goes; it rests for a week, the second time for a month, then for good. | NEU (5.3b, Definition im Entwurf, Freigabe offen) |
| 3 | إخفاء الإشعار: اقتراح | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 4 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 5 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 6 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 7 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 8 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 9 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 10 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 11 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 12 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 13 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 14 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 15 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 16 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 17 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 18 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 19 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 20 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 21 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 22 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## CompactHelperSuggestion (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 2 | ابحث في الهاتف | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 3 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 4 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 5 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 6 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 7 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 9 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | نفّذ | `helper.suggestion.yes` | The assistant does the one thing it proposed; no second question. | NEU (5.3b, Definition im Entwurf, Freigabe offen) |
| 12 | ليس الآن | `helper.suggestion.no` | The proposal goes; it rests for a week, the second time for a month, then for good. | NEU (5.3b, Definition im Entwurf, Freigabe offen) |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## HelperGlow (40)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | ما يصل إليه المساعد | `helper.settings` | Opens Settings › Assistant: what the helper reaches and what it did. | vorhanden |
| 2 | إيقاف | `helper.stop` | Stops waiting for the answer; a step already done stays done and stays in the list. | vorhanden |
| 3 | اسأل المساعد | `helper.ask.field` | The request in the person's words, at most 4096 bytes. | vorhanden |
| 4 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 5 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 6 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 7 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 8 | الموسيقى | `files.place` | Opens the place in this window. | vorhanden |
| 9 | إخراج ذاكرة USB | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 10 | ذاكرة USB | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 11 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 12 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 13 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 14 | مشاريع | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 15 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | فواتير | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | تقرير.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 18 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 19 | مخطط.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 20 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 21 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 22 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 23 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 24 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 25 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 26 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 27 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 28 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 29 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 30 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 31 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 32 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 33 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 34 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 35 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 36 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 37 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 38 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 39 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 40 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## CompactHelper (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إعدادات المساعد | `mobile.helper.settings` | Opens Settings › Assistant. | NEU (5.4, Definition im Entwurf, Freigabe offen) |
| 2 | رجوع | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |
| 3 | اسأل بكلماتك | `helper.ask.field` | The request in the person's words, at most 4096 bytes. | vorhanden |
| 4 | إرسال | `helper.ask.send` | Sends the request (agent.ask); the steps appear one by one with their area and outcome, then the answer. | vorhanden |
| 5 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 6 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactHelperEmpty (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Assistant settings | `mobile.helper.settings` | Opens Settings › Assistant. | NEU (5.4, Definition im Entwurf, Freigabe offen) |
| 2 | رجوع | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |
| 3 | Open the settings | `mobile.helper.example` | Puts the example into the field; the person sends it. | NEU (5.4, Definition im Entwurf, Freigabe offen) |
| 4 | How full is the battery? | `mobile.helper.example` | Puts the example into the field; the person sends it. | NEU (5.4, Definition im Entwurf, Freigabe offen) |
| 5 | Switch to the dark design | `mobile.helper.example` | Puts the example into the field; the person sends it. | NEU (5.4, Definition im Entwurf, Freigabe offen) |
| 6 | Ask in your own words | `helper.ask.field` | The request in the person's words, at most 4096 bytes. | vorhanden |
| 7 | Send | `helper.ask.send` | Sends the request (agent.ask); the steps appear one by one with their area and outcome, then the answer. | vorhanden |
| 8 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 9 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactHelperFigure (12)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 2 | ابحث في الهاتف | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 3 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 4 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 5 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 6 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 7 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 9 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | المساعد | `mobile.helper` | Opens the page of the assistant (the figure, the button beside the search). | NEU (5.4, Definition im Entwurf, Freigabe offen) |
| 12 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## SysHelperConsent (2)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | رفض | `consent.deny` | Nothing is done (has the focus; Escape and no answer do the same). | NEU (5.9, Definition im Entwurf, Freigabe offen) |
| 2 | سماح | `consent.allow` | Allows exactly the step named here, once. No password: what deletes, sends, sets up or changes rights asks for one. | NEU (5.9, Definition im Entwurf, Freigabe offen) |

## CompactHelperConsent (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Allow | `consent.allow` | Allows exactly the step named here, once. No password: what deletes, sends, sets up or changes rights asks for one. | NEU (5.9, Definition im Entwurf, Freigabe offen) |
| 2 | Deny | `consent.deny` | Nothing is done (has the focus; Escape and no answer do the same). | NEU (5.9, Definition im Entwurf, Freigabe offen) |
| 3 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 4 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## SysWasItYou (3)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `owner.cancel` | Closes the question; the voice stays refused. | NEU (5.6, Definition im Entwurf, Freigabe offen) |
| 2 | Confirm | `owner.confirm` | Checks the PIN; then the next request counts once without the voice check, for two minutes at most. | NEU (5.6, Definition im Entwurf, Freigabe offen) |
| 3 | PIN of Layla | `owner.pin` | The PIN of the person who is signed in; without a PIN their password. The voice service never sees it. | NEU (5.6, Definition im Entwurf, Freigabe offen) |

## CompactWasItYou (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الرمز PIN لـ ليلى | `owner.pin` | The PIN of the person who is signed in; without a PIN their password. The voice service never sees it. | NEU (5.6, Definition im Entwurf, Freigabe offen) |
| 2 | تأكيد | `owner.confirm` | Checks the PIN; then the next request counts once without the voice check, for two minutes at most. | NEU (5.6, Definition im Entwurf, Freigabe offen) |
| 3 | إلغاء | `owner.cancel` | Closes the question; the voice stays refused. | NEU (5.6, Definition im Entwurf, Freigabe offen) |
| 4 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 5 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## SettingsAppTest (41)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | عنوان التطبيق | `sharing.apptest.address` | The address of the application to test. | NEU (5.16, Definition im Entwurf, Freigabe offen) |
| 2 | منافذ أخرى (اختياري) | `sharing.apptest.ports` | More ports to look at, with commas; empty: only the one of the address. | NEU (5.16, Definition im Entwurf, Freigabe offen) |
| 3 | فحص | `sharing.apptest.start` | Asks an administrator in the system dialog, which names the names, addresses, ports and limits; only then the test begins. | NEU (5.16, Definition im Entwurf, Freigabe offen) |
| 4 | السجل | `sharing.apptest.journal` | Shows or hides every request of the test and every one that was refused. | NEU (5.16, Definition im Entwurf, Freigabe offen) |
| 5 | رجوع إلى المشاركة | `sharing.back` | Back to Settings › Sharing. | NEU (5.16, Definition im Entwurf, Freigabe offen) |
| 6 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 7 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 40 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 41 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactAppTest (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Stop | `sharing.apptest.stop` | Ends the test at once; what was found stays in the report. | NEU (5.16, Definition im Entwurf, Freigabe offen) |
| 2 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 3 | رجوع | `sharing.back` | Back to Settings › Sharing. | NEU (5.16, Definition im Entwurf, Freigabe offen) |
| 4 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CameraPhoto (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Gallery | `camera.gallery` | Opens what the camera took, newest first. | NEU (11.7, Definition im Entwurf, Freigabe offen) |
| 2 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 3 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 4 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 5 | Take photo | `camera.shoot` | Takes a photo, or one more page of a document. With the self-timer it counts first; pressed again it stops the timer. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 6 | Self-timer | `camera.timer` | The photo is taken at once, after 3 or after 10 seconds. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 7 | Other camera | `camera.next` | Turns to the next camera. Shown only with more than one; where the other gives no picture, this one goes on. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | Photo | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 9 | Video | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 10 | Document | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 11 | Code | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactCameraPhoto (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المعرض | `camera.gallery` | Opens what the camera took, newest first. | NEU (11.7, Definition im Entwurf, Freigabe offen) |
| 2 | صورة | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 3 | فيديو | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 4 | مستند | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 5 | رمز | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 6 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 7 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 9 | المؤقّت الذاتي | `camera.timer` | The photo is taken at once, after 3 or after 10 seconds. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 10 | التقاط صورة | `camera.shoot` | Takes a photo, or one more page of a document. With the self-timer it counts first; pressed again it stops the timer. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 11 | الكاميرا الأخرى | `camera.next` | Turns to the next camera. Shown only with more than one; where the other gives no picture, this one goes on. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 12 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CameraTimer (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المعرض | `camera.gallery` | Opens what the camera took, newest first. | NEU (11.7, Definition im Entwurf, Freigabe offen) |
| 2 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 3 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 4 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 5 | إيقاف المؤقّت | `camera.shoot` | Takes a photo, or one more page of a document. With the self-timer it counts first; pressed again it stops the timer. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 6 | المؤقّت الذاتي | `camera.timer` | The photo is taken at once, after 3 or after 10 seconds. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 7 | الكاميرا الأخرى | `camera.next` | Turns to the next camera. Shown only with more than one; where the other gives no picture, this one goes on. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | صورة | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 9 | فيديو | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 10 | مستند | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 11 | رمز | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 12 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 13 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CameraCodeWeb (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Copy text | `camera.copy` | Copies what the code says. Not offered where a password or a pairing stands in it. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 2 | Open address | `camera.open` | Asks whether the web address of the code shall be opened. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 3 | Photo | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 4 | Video | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 5 | Document | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 6 | Code | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 7 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 9 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 10 | Cancel | `camera.open.no` | Opens nothing (has the focus). | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 11 | Open | `camera.open.yes` | Opens the address in the browser. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactCameraCodeWeb (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | صورة | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 2 | فيديو | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 3 | مستند | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 4 | رمز | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 5 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 6 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 7 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | نسخ النص | `camera.copy` | Copies what the code says. Not offered where a password or a pairing stands in it. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 9 | فتح العنوان | `camera.open` | Asks whether the web address of the code shall be opened. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 10 | فتح | `camera.open.yes` | Opens the address in the browser. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 11 | إلغاء | `camera.open.no` | Opens nothing (has the focus). | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 12 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CameraCodeNet (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | اتصال… | `camera.net.join` | Opens Settings at the question about this Wi-Fi network; nothing is joined before the yes there. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 2 | صورة | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 3 | فيديو | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 4 | مستند | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 5 | رمز | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 6 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 7 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 9 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 10 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 11 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CameraCodeBar (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Copy text | `camera.copy` | Copies what the code says. Not offered where a password or a pairing stands in it. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 2 | Photo | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 3 | Video | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 4 | Document | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 5 | Code | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 6 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 7 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 9 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 10 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 11 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsWifiCode (40)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Save this network and connect automatically | `net.code.remember` | Saves the network and connects by itself from now on. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 2 | Password | `net.code.password` | The password of the network. It comes with the code; without it the person types it. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 3 | Cancel | `net.code.cancel` | Joins nothing (has the focus for an open network). | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 4 | Connect | `net.code.connect` | Joins the network the code names. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 5 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 6 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 39 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 40 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsWifiOpen (39)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | حفظ الشبكة والاتصال تلقائياً | `net.code.remember` | Saves the network and connects by itself from now on. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 2 | إلغاء | `net.code.cancel` | Joins nothing (has the focus for an open network). | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 3 | اتصال | `net.code.connect` | Joins the network the code names. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 4 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 5 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 38 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 39 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## FilesText (30)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إيصال.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 2 | رسالة.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 3 | إغلاق | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 4 | نسخ كجدول | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 5 | نسخ الكل | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 6 | شاي | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 7 | 3.50 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 8 | قهوة | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 9 | 4.20 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 10 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 11 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 12 | ابحث هنا | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 13 | أين يُبحث | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | vorhanden |
| 14 | عرض كقائمة | `files.view` | Switches the folder between grid and list. | vorhanden |
| 15 | جزء المعاينة | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 16 | جهتان متجاورتان | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 17 | المجلد الرئيسي | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 18 | المستندات | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 19 | البداية | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 20 | هذا الجهاز | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 21 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 22 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 23 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 24 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 25 | إخراج ذاكرة KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 26 | ذاكرة KINGSTON | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 27 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 28 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 29 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 30 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## FilesTextMenu (28)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Open | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 2 | Scan text | `text.scan` | Reads the text in the selected picture on this device; the window shows what was found, line by line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Copy | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 4 | Rename | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | Move to trash | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | Receipt.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 7 | Letter.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 8 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 9 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 10 | Search here | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 11 | Search where | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | vorhanden |
| 12 | Show as list | `files.view` | Switches the folder between grid and list. | vorhanden |
| 13 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 14 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 15 | Home | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 16 | Documents | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 17 | Start | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 18 | This device | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 19 | Home folder | `files.place` | Opens the place in this window. | vorhanden |
| 20 | Documents | `files.place` | Opens the place in this window. | vorhanden |
| 21 | Downloads | `files.place` | Opens the place in this window. | vorhanden |
| 22 | Pictures | `files.place` | Opens the place in this window. | vorhanden |
| 23 | Eject KINGSTON drive | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 24 | KINGSTON drive | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 25 | Trash | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 26 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 27 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 28 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfText (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | التعرّف على النص | `pdf.text.scan` | Reads every page that is a picture. The words then lie invisibly over the picture: the document can be searched, marked and copied. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 2 | نسخ | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 3 | نسخ كجدول | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 4 | حفظ | `pdf.text.save` | Saves the recognised words into the file (Ctrl+S); every other program finds them there. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 5 | إغلاق | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 6 | شاي | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 7 | 3.50 | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 8 | قهوة | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 9 | 4.20 | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 10 | المجموع | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 11 | 7.70 | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 12 | نص | `pdf.text` | Shows or hides the text bar; while it is shown, dragging marks words. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 13 | تعديل | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfTextReading (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Stop | `text.stop` | Stops the reading; what was read so far stays. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 2 | Copy | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Copy as table | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 4 | Save | `pdf.text.save` | Saves the recognised words into the file (Ctrl+S); every other program finds them there. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 5 | Close | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 6 | Tee | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 7 | 3.50 | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 8 | Coffee | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 9 | 4.20 | `pdf.text.mark` | Dragging marks the words from here to there; a double click marks one. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 10 | Text | `pdf.text` | Shows or hides the text bar; while it is shown, dragging marks words. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 11 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfBlack (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Black out | `black.go` | Blacks out for good. In a document it asks first; in a picture the pixels are painted over, and undo brings them back until the picture is saved. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 2 | Discard | `black.discard` | Takes all marks back; nothing was changed. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 3 | Tenant: | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 4 | Anna | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 5 | Berger | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 6 | Rent: | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 7 | 850 | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 8 | EUR | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 9 | Text | `pdf.text` | Shows or hides the text bar; while it is shown, dragging marks words. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 10 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 12 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfBlackAsk (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `black.no` | Changes nothing (has the focus). | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 2 | حجب | `black.yes` | The text under the marks leaves the document – also its hidden text, its picture parts and its earlier versions. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 3 | حجب | `black.go` | Blacks out for good. In a document it asks first; in a picture the pixels are painted over, and undo brings them back until the picture is saved. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 4 | تجاهل | `black.discard` | Takes all marks back; nothing was changed. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 5 | المستأجر: | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 6 | أنس | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 7 | الإيجار: | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 8 | 850 | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 9 | نص | `pdf.text` | Shows or hides the text bar; while it is shown, dragging marks words. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 10 | تعديل | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 12 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ImagesText (12)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Text | `images.text` | Reads the text in the picture and shows or hides the text bar. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 2 | Copy all | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Copy as table | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 4 | Black out | `black.start` | Marks what is to be blacked out: tap words, or drag a box over anything. Marked words are taken over at once. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 5 | Close | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 6 | Tee | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 7 | 3.50 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 8 | Coffee | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 9 | 4.20 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 10 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 11 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 12 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactImagesBlack (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | نص | `images.text` | Reads the text in the picture and shows or hides the text bar. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 2 | حجب | `black.go` | Blacks out for good. In a document it asks first; in a picture the pixels are painted over, and undo brings them back until the picture is saved. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 3 | تجاهل | `black.discard` | Takes all marks back; nothing was changed. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 4 | شاي | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 5 | 3.50 | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 6 | قهوة | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 7 | 4.20 | `black.mark` | Marks this word, or takes the mark back. | NEU (5.7, Definition im Entwurf, Freigabe offen) |

## CameraDocument (15)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Read text | `camera.text` | The picture stands still and the sheet on it is read; the text is picked there, on the picture. Nothing is stored. | NEU (5.2b, 5.17, Definition im Entwurf, Freigabe offen) |
| 2 | Discard pages | `camera.discard` | Throws the scanned pages away. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Save without the text | `camera.finish.now` | Shown while pages are still being read: saves at once, without the text that is missing. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 4 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 5 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 6 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 7 | Scan page | `camera.shoot` | Takes a photo, or one more page of a document. With the self-timer it counts first; pressed again it stops the timer. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | How pages are stored | `camera.tone` | How the pages are stored: in colour, in grey, or black writing on white paper. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 9 | Photo | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 10 | Video | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 11 | Document | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 12 | Code | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 13 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 14 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 15 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactCameraDocument (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | التعرّف على النص | `camera.text` | The picture stands still and the sheet on it is read; the text is picked there, on the picture. Nothing is stored. | NEU (5.2b, 5.17, Definition im Entwurf, Freigabe offen) |
| 2 | حفظ كملف PDF | `camera.finish` | Saves the pages as one PDF; their words lie invisibly over the pictures. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 3 | صورة | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 4 | فيديو | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 5 | مستند | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 6 | رمز | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 7 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 8 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 9 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 10 | كيف تُحفظ الصفحات | `camera.tone` | How the pages are stored: in colour, in grey, or black writing on white paper. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 11 | مسح الصفحة | `camera.shoot` | Takes a photo, or one more page of a document. With the self-timer it counts first; pressed again it stops the timer. | NEU (9.11, Definition im Entwurf, Freigabe offen) |
| 12 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactCameraText (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مقهى الميناء | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 2 | شاي | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (5.17, Definition im Entwurf, Freigabe offen) |
| 3 | بالنعناع | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (5.17, Definition im Entwurf, Freigabe offen) |
| 4 | 3.50 | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (5.17, Definition im Entwurf, Freigabe offen) |
| 5 | قهوة | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (5.17, Definition im Entwurf, Freigabe offen) |
| 6 | 4.20 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 7 | المجموع | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 8 | 7.70 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 9 | إغلاق | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 10 | نسخ | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 11 | نسخ كجدول | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 12 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CameraText (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Harbour Café | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 2 | Tea with milk | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 3 | 3.50 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 4 | Coffee | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 5 | 4.20 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 6 | Total | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 7 | 7.70 | `text.line` | Copies this one line. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 8 | Copy all | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 9 | As table | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | NEU (5.7, Definition im Entwurf, Freigabe offen) |
| 10 | Close | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | NEU (5.2b, Definition im Entwurf, Freigabe offen) |
| 11 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 12 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsDeveloper (41)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الدخول عن بعد (SSH) | `sharing.developer` | Opens Sharing › Developer access. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 2 | التحكم عن بعد من قبل المطوّر | `sharing.developer` | Opens Sharing › Developer access. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 3 | إزالة: Laptop | `sharing.key.remove` | Removes this key after an administrator confirmed it; open sessions of the key end. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 4 | السماح بمفتاح… | `sharing.key.add` | Asks for a public key (one line); an administrator confirms its name and fingerprint in the system dialog. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 5 | رجوع | `settings.page.back` | Back from a page inside an area to the area. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 6 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 7 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 40 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 41 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## AssistantCloudLimits (38)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Requests today, At most | `assistant.cloud.requests` | The most requests a day with the person's own key; beyond it the service refuses. | NEU (5.8, Definition im Entwurf, Freigabe offen) |
| 2 | Tokens this month, At most | `assistant.cloud.tokens` | The most tokens a month with the person's own key; beyond it the service refuses. | NEU (5.8, Definition im Entwurf, Freigabe offen) |
| 3 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 4 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 37 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 38 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsSoundRoutes (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مستوى صوت الوسائط | `sound.app.output` | Where this app is heard; an output that is unplugged stays in the list and the app plays at the chosen one meanwhile. | NEU (8.2c, Definition im Entwurf, Freigabe offen) |
| 2 | مخرج الوسائط | `sound.app.output` | Where this app is heard; an output that is unplugged stays in the list and the app plays at the chosen one meanwhile. | NEU (8.2c, Definition im Entwurf, Freigabe offen) |
| 3 | مستوى صوت المتصفح | `sound.app.output` | Where this app is heard; an output that is unplugged stays in the list and the app plays at the chosen one meanwhile. | NEU (8.2c, Definition im Entwurf, Freigabe offen) |
| 4 | مخرج المتصفح | `sound.app.output` | Where this app is heard; an output that is unplugged stays in the list and the app plays at the chosen one meanwhile. | NEU (8.2c, Definition im Entwurf, Freigabe offen) |
| 5 | مخرج المكالمات | `sound.call.output` | Where calls are heard, apart from everything else. | NEU (8.2c, Definition im Entwurf, Freigabe offen) |
| 6 | ميكروفون المكالمات | `sound.call.input` | The microphone of calls; “Automatic” takes the one of the output for calls when it has one. | NEU (8.2c, Definition im Entwurf, Freigabe offen) |
| 7 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 8 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 41 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 42 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNetworkIpv6 (38)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | IPv6 | `network.ipv6.auto` | Back to the address the network gives. | NEU (3.18, Definition im Entwurf, Freigabe offen) |
| 2 | Fixed address… | `network.ipv6.fixed` | Asks for a fixed IPv6 address, router and name servers of this wired interface. | NEU (3.18, Definition im Entwurf, Freigabe offen) |
| 3 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 4 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 37 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 38 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsScreenReader (37)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | قارئ الشاشة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 2 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 3 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 4 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 36 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 37 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNotifyApps (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Notifications from Browser | `notifications.app` | Opens the page of this app's notifications. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 2 | Notifications from Calendar | `notifications.app` | Opens the page of this app's notifications. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 3 | Notifications from Files | `notifications.app` | Opens the page of this app's notifications. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 4 | Notifications from Media | `notifications.app` | Opens the page of this app's notifications. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 5 | Notifications from Ultar Store | `notifications.app` | Opens the page of this app's notifications. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 6 | Notifications from Phone | `notifications.app` | Opens the page of this app's notifications. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 7 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 8 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 41 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 42 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNotifyApp (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إشعارات التطبيق | `notifications.app.set` | Switches this one way of the app's notifications; “On” off switches the others off as well. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 2 | إشعار منبثق | `notifications.app.set` | Switches this one way of the app's notifications; “On” off switches the others off as well. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 3 | صوت الإشعار | `notifications.app.set` | Switches this one way of the app's notifications; “On” off switches the others off as well. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 4 | على شاشة القفل | `notifications.app.set` | Switches this one way of the app's notifications; “On” off switches the others off as well. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 5 | إشعارات مهمّة | `notifications.app.set` | Switches this one way of the app's notifications; “On” off switches the others off as well. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 6 | رجوع | `settings.page.back` | Back from a page inside an area to the area. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 7 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 8 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 41 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 42 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNetworkRules (44)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الشبكة | `network.rule.of` | The network the rules below are for: what is connected or saved, the cable, VPN tunnels. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 2 | الغرض | `network.rule.role` | Decided by the device, internet, only its own network, or a spare one. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 3 | لمن هي | `network.rule.trust` | Decided by the device, the person's own network, or a public one. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 4 | حدّ بيانات | `network.rule.metered` | The network has a data limit: updates and large downloads wait. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 5 | الترتيب والأسماء | `network.rule.more` | Asks for the rank among the networks and the names that are asked only here. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 6 | إزالة | `network.signin.cable.remove` | Forgets the sign-in for the cable. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 7 | تسجيل الدخول عبر الكابل | `network.signin.cable` | Opens the sign-in for the cable (802.1X). | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 8 | رجوع | `settings.page.back` | Back from a page inside an area to the area. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 9 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 10 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 42 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 43 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 44 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsSignIn (45)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Name, e.g. name@company.example | `network.signin.field` | Name, password, name of the sign-in server, anonymous name; a wrong one says so below it. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 2 | Password | `network.signin.field` | Name, password, name of the sign-in server, anonymous name; a wrong one says so below it. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Name of the server or its domain | `network.signin.field` | Name, password, name of the sign-in server, anonymous name; a wrong one says so below it. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 4 | Name shown to everybody (optional) | `network.signin.field` | Name, password, name of the sign-in server, anonymous name; a wrong one says so below it. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 5 | Method | `network.signin.method` | How the network checks the person; the fields below follow it. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 6 | Choose a file: Certificate of the operator | `network.signin.file` | Opens Files to choose the certificate or the key. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 7 | Save the network and connect automatically | `network.signin.remember` | Signs in again by itself at this Wi-Fi. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 8 | Cancel | `network.signin.cancel` | Closes the dialog; nothing is kept. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 9 | Connect | `network.signin.ok` | Connects, or saves the sign-in of the cable. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 10 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 11 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 42 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 43 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 44 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 45 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNetworkVpn (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | تشغيل النفق «firma» | `network.vpn.switch` | Switches this tunnel on (and another one off), or off. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 2 | إزالة النفق «firma» | `network.vpn.remove` | Asks “Remove the tunnel?” and deletes it together with its key. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 3 | تشغيل النفق «zuhause» | `network.vpn.switch` | Switches this tunnel on (and another one off), or off. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 4 | إزالة النفق «zuhause» | `network.vpn.remove` | Asks “Remove the tunnel?” and deletes it together with its key. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 5 | من ملف | `network.vpn.import` | Opens Files to choose the tunnel's file (.conf); its key goes into the store of the VPN service. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 6 | رجوع | `settings.page.back` | Back from a page inside an area to the area. | NEU (7.6a, Definition im Entwurf, Freigabe offen) |
| 7 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 8 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 41 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 42 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsAppNetworks (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Networks for Browser | `apps.networks` | On which networks the app may be: every one, only without a data limit, chosen ones, none. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 2 | Permission network of Browser | `apps.permission` | Takes this permission back, or gives a permission back that was taken here. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Networks for Media | `apps.networks` | On which networks the app may be: every one, only without a data limit, chosen ones, none. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 4 | Permission network of Media | `apps.permission` | Takes this permission back, or gives a permission back that was taken here. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 5 | Networks for Ultar Store | `apps.networks` | On which networks the app may be: every one, only without a data limit, chosen ones, none. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 6 | Permission network of Ultar Store | `apps.permission` | Takes this permission back, or gives a permission back that was taken here. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 7 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 8 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 41 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 42 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNetworkMore (38)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | قواعد لكل شبكة | `network.rules` | Opens Network › Rules per network. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 2 | VPN | `network.vpn` | Opens Network › VPN. | NEU (8.2b, Definition im Entwurf, Freigabe offen) |
| 3 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 4 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 37 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 38 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsAppsRest (36)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 2 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 3 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 4 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 35 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 36 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNotSaved (38)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Theme | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 2 | Text size | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 3 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 4 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 37 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 38 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserLibrary (27)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الإشارات | `browser.library.tab` | Bookmarks or history (Ctrl+Shift+O, Ctrl+H). | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 2 | السجل | `browser.library.tab` | Bookmarks or history (Ctrl+Shift+O, Ctrl+H). | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 3 | البحث بالاسم أو العنوان | `browser.library.search` | Shows only pages with this in their name or address, while typing. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 4 | مكتبة المدينة | `browser.library.open` | Opens the page here; with the middle button or Ctrl in a new tab. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 5 | خيارات مكتبة المدينة | `browser.library.more` | Open in a new tab, copy address, rename (bookmark), delete; deleting can be undone. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 6 | Ultar OS | `browser.library.open` | Opens the page here; with the middle button or Ctrl in a new tab. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 7 | خيارات Ultar OS | `browser.library.more` | Open in a new tab, copy address, rename (bookmark), delete; deleting can be undone. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 8 | الطقس في حلب | `browser.library.open` | Opens the page here; with the middle button or Ctrl in a new tab. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 9 | خيارات الطقس في حلب | `browser.library.more` | Open in a new tab, copy address, rename (bookmark), delete; deleting can be undone. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 10 | وصفات الشتاء | `browser.library.open` | Opens the page here; with the middle button or Ctrl in a new tab. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 11 | خيارات وصفات الشتاء | `browser.library.more` | Open in a new tab, copy address, rename (bookmark), delete; deleting can be undone. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 12 | المدة المراد حذفها | `browser.library.span` | The period “Delete” is about: the last hour, today, everything. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 13 | حذف | `browser.library.forget` | Deletes the history of the chosen period. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 14 | إغلاق | `browser.library.close` | Closes the library; the page is there again. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 15 | code-craft.tech | `browser.tab` | Shows this tab. | vorhanden |
| 16 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 17 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 18 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 19 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 20 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 21 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 22 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 23 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 24 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 25 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 26 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 27 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserVaultSave (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | User name | `browser.vault.user` | The user name of the login for this page. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 2 | Password | `browser.vault.password` | The password; the eye shows it. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 3 | Make a password | `browser.vault.make` | Fills in a password of 20 characters. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 4 | Cancel | `browser.vault.cancel` | Nothing is written. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 5 | Save | `browser.vault.save` | Writes the login into the vault (KeePass, KDBX 4); a file another program changed is not overwritten. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 6 | bank.example | `browser.tab` | Shows this tab. | vorhanden |
| 7 | Close tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 8 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 9 | Tracking protection: on | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 10 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 11 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 12 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 13 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 14 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 15 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 16 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 17 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 18 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserVaultNew (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | كلمة المرور الرئيسية | `browser.vault.master` | The master password of the new vault, twice; at least 12 characters. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 2 | كلمة المرور الرئيسية مرة أخرى | `browser.vault.master` | The master password of the new vault, twice; at least 12 characters. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 3 | إلغاء | `browser.vault.cancel` | Nothing is written. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 4 | إنشاء | `browser.vault.create` | Makes the vault, a KeePass file kept by the browser. | NEU (11.8, Definition im Entwurf, Freigabe offen) |
| 5 | bank.example | `browser.tab` | Shows this tab. | vorhanden |
| 6 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 7 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 8 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 9 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 10 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 11 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 12 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 13 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 14 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 15 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 16 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 17 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserNoFilter (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | ابحث في الويب بخصوصية | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 2 | علامة تبويب جديدة | `browser.tab` | Shows this tab. | vorhanden |
| 3 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 4 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 5 | الحماية من التتبع: لا توجد قائمة حظر | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 6 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 8 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 9 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 10 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 11 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 12 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 13 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserNoFilterSetting (19)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Search engine | `browser.settings.search` | The search engine for words typed into the address field. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 2 | Block ads and trackers | `browser.settings.protection` | Blocks ads and trackers on every page. Without a filter list it is off and locked, and the row says why. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 3 | Browse through Tor (anonymous, slower) | `browser.settings.tor` | Pages go through Tor from the next start of the browser on. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 4 | Clear history | `browser.settings.clear` | Clears the history. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 5 | Close | `browser.settings.close` | Closes the settings. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 6 | Search the web privately | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 7 | New tab | `browser.tab` | Shows this tab. | vorhanden |
| 8 | Close tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 9 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 10 | Tracking protection: no filter list | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 11 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 12 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 13 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 14 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 15 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 16 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 17 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 18 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 19 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserUnreachable (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | gibtsnicht.example | `browser.tab` | Shows this tab. | vorhanden |
| 2 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 4 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 5 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 6 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 7 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 8 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 9 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 10 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 11 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 12 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserRefused (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | localhost | `browser.tab` | Shows this tab. | vorhanden |
| 2 | Close tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 4 | Tracking protection: on | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 5 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 6 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 7 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 8 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 9 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 10 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 11 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 12 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserLocalOffer (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح في الشبكة المنزلية | `browser.local.open` | The system dialog asks once per address; then the page opens in this tab, through a way of its own that leads to this device alone. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 2 | 192.168.0.1 | `browser.tab` | Shows this tab. | vorhanden |
| 3 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 4 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 5 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 6 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 8 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 9 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 10 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 11 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 12 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 13 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserCertificate (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | رجوع | `browser.refused.back` | Back to the page before; without one, to the start page. There is no button that opens the page all the same. | NEU (2.25, Definition im Entwurf, Freigabe offen) |
| 2 | bank.example | `browser.tab` | Shows this tab. | vorhanden |
| 3 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 4 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 5 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 6 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 8 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 9 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 10 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 11 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 12 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 13 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserCertificateClock (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Back | `browser.refused.back` | Back to the page before; without one, to the start page. There is no button that opens the page all the same. | NEU (2.25, Definition im Entwurf, Freigabe offen) |
| 2 | bank.example | `browser.tab` | Shows this tab. | vorhanden |
| 3 | Close tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 4 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 5 | Tracking protection: on | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 6 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 8 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 9 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 10 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 11 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserCertificateHome (15)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح عنوان الجهاز | `browser.local.address` | Opens the device in the home network at its address, where the browser takes the certificate the device made itself. | NEU (2.25, Definition im Entwurf, Freigabe offen) |
| 2 | رجوع | `browser.refused.back` | Back to the page before; without one, to the start page. There is no button that opens the page all the same. | NEU (2.25, Definition im Entwurf, Freigabe offen) |
| 3 | router.lan | `browser.tab` | Shows this tab. | vorhanden |
| 4 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 6 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 7 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 8 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 9 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 10 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 11 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 12 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 13 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 14 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 15 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserLocalAsk (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Deny | `perm.deny` | System question: refuses; the video is recorded without sound and the app says so. | vorhanden |
| 2 | Allow once | `perm.once` | System question: allows it this time. An address in the home network: until the browser is closed. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 3 | Always allow | `perm.allow` | System question: allows the app this right; it can be taken back in Settings › Apps. | vorhanden |
| 4 | Open in home network | `browser.local.open` | The system dialog asks once per address; then the page opens in this tab, through a way of its own that leads to this device alone. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 5 | 192.168.0.1 | `browser.tab` | Shows this tab. | vorhanden |
| 6 | Close tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 7 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 8 | Tracking protection: on | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 9 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 10 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 11 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 12 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 13 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 14 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 15 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 16 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 17 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserLocalPage (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الحماية لهذا الموقع | `browser.page.protection` | Blocks ads and trackers on this site; the page loads again. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 2 | فتح دون سؤال | `browser.local.keep` | Whether this address of the home network opens without a question; off: it asks again after the browser was closed. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 3 | إغلاق | `browser.page.close` | Closes the sheet of the page. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 4 | 192.168.0.1 | `browser.tab` | Shows this tab. | vorhanden |
| 5 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 6 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 7 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 8 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 9 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 10 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 11 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 12 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 13 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserLocalOutside (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Open in a new tab | `browser.local.outside` | Opens the address in a new tab, apart from the home network. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 2 | hersteller.example | `browser.tab` | Shows this tab. | vorhanden |
| 3 | Close tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 4 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 5 | Tracking protection: on | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 6 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 8 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 9 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 10 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 11 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsTimeStampPlain (37)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Time stamps for digital signatures | `privacy.time_stamp` | The address of the provider of time stamps for digital signatures; empty: none. Enter stores it, also once more: the provider is then taken as it is now. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 3 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 4 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 5 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 6 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 36 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 37 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## Calendar (47)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | موعد جديد | `calendar.new` | Opens the form for a new event on the chosen day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 2 | الملفات | `calendar.files` | Open a calendar file, or save all events as one (.ics). | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 3 | 31 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 4 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 5 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 6 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 7 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 8 | 5 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 9 | 6 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 10 | 7 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 11 | 8 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 12 | 9 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 13 | 10 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 14 | 11 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 15 | 12 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 16 | 13 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 17 | 14 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 18 | 15 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 19 | 16 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 20 | 17 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 21 | 18 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 22 | 19 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 23 | 20 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 24 | 21 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 25 | 22 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 26 | 23 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 27 | 24 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 28 | 25 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 29 | 26 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 30 | 27 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 31 | 28 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 32 | 29 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 33 | 30 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 34 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 35 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 36 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 37 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 38 | الشهر السابق | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 39 | الشهر التالي | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 40 | اليوم | `calendar.today` | Back to today. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 41 | اجتماع فريق التصميم | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 42 | موعد طبيب الأسنان | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 43 | عيد ميلاد منى | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 44 | ورشة | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 45 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 46 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 47 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CalendarEvent (51)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Save as a file… | `calendar.event.export` | Saves this event as a file (.ics). | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 2 | Delete | `calendar.event.remove` | Deletes the event; “Undo” brings it back. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 3 | Edit | `calendar.event.edit` | Opens the form; a repeating event first asks which ones are meant. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 4 | Close | `calendar.event.close` | Closes the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 5 | New event | `calendar.new` | Opens the form for a new event on the chosen day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 6 | Files | `calendar.files` | Open a calendar file, or save all events as one (.ics). | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 7 | 26 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 8 | 27 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 9 | 28 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 10 | 29 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 11 | 30 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 12 | 31 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 13 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 14 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 15 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 16 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 17 | 5 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 18 | 6 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 19 | 7 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 20 | 8 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 21 | 9 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 22 | 10 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 23 | 11 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 24 | 12 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 25 | 13 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 26 | 14 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 27 | 15 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 28 | 16 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 29 | 17 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 30 | 18 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 31 | 19 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 32 | 20 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 33 | 21 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 34 | 22 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 35 | 23 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 36 | 24 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 37 | 25 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 38 | 26 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 39 | 27 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 40 | 28 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 41 | 29 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 42 | Previous month | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 43 | Next month | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 44 | Today | `calendar.today` | Back to today. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 45 | Design team meeting | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 46 | Dentist | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 47 | Mona's birthday | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 48 | Workshop | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 49 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 50 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 51 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CalendarSeries (50)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `calendar.which.cancel` | Nothing is changed. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 2 | كل المواعيد | `calendar.which.all` | All events of the series. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 3 | هذا الموعد فقط | `calendar.which.one` | Only this event of the series. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 4 | موعد جديد | `calendar.new` | Opens the form for a new event on the chosen day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 5 | الملفات | `calendar.files` | Open a calendar file, or save all events as one (.ics). | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 6 | 31 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 7 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 8 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 9 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 10 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 11 | 5 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 12 | 6 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 13 | 7 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 14 | 8 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 15 | 9 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 16 | 10 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 17 | 11 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 18 | 12 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 19 | 13 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 20 | 14 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 21 | 15 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 22 | 16 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 23 | 17 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 24 | 18 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 25 | 19 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 26 | 20 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 27 | 21 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 28 | 22 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 29 | 23 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 30 | 24 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 31 | 25 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 32 | 26 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 33 | 27 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 34 | 28 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 35 | 29 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 36 | 30 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 37 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 38 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 39 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 40 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 41 | الشهر السابق | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 42 | الشهر التالي | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 43 | اليوم | `calendar.today` | Back to today. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 44 | اجتماع فريق التصميم | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 45 | موعد طبيب الأسنان | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 46 | عيد ميلاد منى | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 47 | ورشة | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 48 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 49 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 50 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CalendarForm (59)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Title | `calendar.form.field` | Title, start, end, place, note; a wrong time says so below the field. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 2 | All day | `calendar.form.all_day` | The event has no times. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 3 | Start | `calendar.form.field` | Title, start, end, place, note; a wrong time says so below the field. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 4 | Start time | `calendar.form.field` | Title, start, end, place, note; a wrong time says so below the field. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 5 | End | `calendar.form.field` | Title, start, end, place, note; a wrong time says so below the field. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 6 | End time | `calendar.form.field` | Title, start, end, place, note; a wrong time says so below the field. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 7 | Repeat | `calendar.form.repeat` | Never, every day, week, two weeks, month, year; one from a file stays as it was. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 8 | Reminder | `calendar.form.reminder` | When the notification comes. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 9 | Place | `calendar.form.field` | Title, start, end, place, note; a wrong time says so below the field. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 10 | Note | `calendar.form.field` | Title, start, end, place, note; a wrong time says so below the field. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 11 | Cancel | `calendar.form.cancel` | Closes the form; what was typed asks first. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 12 | Save | `calendar.form.save` | Saves the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 13 | New event | `calendar.new` | Opens the form for a new event on the chosen day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 14 | Files | `calendar.files` | Open a calendar file, or save all events as one (.ics). | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 15 | 26 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 16 | 27 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 17 | 28 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 18 | 29 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 19 | 30 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 20 | 31 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 21 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 22 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 23 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 24 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 25 | 5 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 26 | 6 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 27 | 7 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 28 | 8 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 29 | 9 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 30 | 10 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 31 | 11 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 32 | 12 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 33 | 13 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 34 | 14 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 35 | 15 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 36 | 16 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 37 | 17 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 38 | 18 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 39 | 19 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 40 | 20 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 41 | 21 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 42 | 22 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 43 | 23 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 44 | 24 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 45 | 25 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 46 | 26 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 47 | 27 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 48 | 28 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 49 | 29 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 50 | Previous month | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 51 | Next month | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 52 | Today | `calendar.today` | Back to today. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 53 | Design team meeting | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 54 | Dentist | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 55 | Mona's birthday | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 56 | Workshop | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 57 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 58 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 59 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CalendarFile (49)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `calendar.file.cancel` | Nothing is added. | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 2 | تطبيق | `calendar.file.take` | Adds the events of the file, changes those that are there already, deletes those that were called off. | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 3 | موعد جديد | `calendar.new` | Opens the form for a new event on the chosen day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 4 | الملفات | `calendar.files` | Open a calendar file, or save all events as one (.ics). | NEU (11.23a, Definition im Entwurf, Freigabe offen) |
| 5 | 31 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 6 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 7 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 8 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 9 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 10 | 5 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 11 | 6 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 12 | 7 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 13 | 8 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 14 | 9 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 15 | 10 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 16 | 11 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 17 | 12 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 18 | 13 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 19 | 14 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 20 | 15 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 21 | 16 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 22 | 17 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 23 | 18 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 24 | 19 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 25 | 20 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 26 | 21 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 27 | 22 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 28 | 23 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 29 | 24 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 30 | 25 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 31 | 26 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 32 | 27 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 33 | 28 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 34 | 29 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 35 | 30 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 36 | 1 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 37 | 2 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 38 | 3 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 39 | 4 | `calendar.day` | Shows this day and what comes after it; the arrow keys go from day to day. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 40 | الشهر السابق | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 41 | الشهر التالي | `calendar.month` | The month before or after. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 42 | اليوم | `calendar.today` | Back to today. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 43 | اجتماع فريق التصميم | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 44 | موعد طبيب الأسنان | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 45 | عيد ميلاد منى | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 46 | ورشة | `calendar.event` | Opens the event. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 47 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 48 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 49 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ClipboardHistory (27)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إفراغ | `clipboard.clear` | Deletes every entry that is not pinned. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 2 | تثبيت «العنوان: شارع النيل 12، حلب» | `clipboard.pin` | Keeps the entry when the history is cleared and over a restart of the session; again: lets it go. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 3 | العنوان: شارع النيل 12، حلب | `clipboard.entry` | Puts this entry back into the clipboard and pastes it into the window behind. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 4 | حذف «العنوان: شارع النيل 12، حلب» | `clipboard.forget` | Deletes this entry. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 5 | تثبيت «صورة، 1280 × 800» | `clipboard.pin` | Keeps the entry when the history is cleared and over a restart of the session; again: lets it go. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 6 | صورة، 1280 × 800 | `clipboard.entry` | Puts this entry back into the clipboard and pastes it into the window behind. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 7 | حذف «صورة، 1280 × 800» | `clipboard.forget` | Deletes this entry. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 8 | إلغاء تثبيت «mona@post.example» | `clipboard.pin` | Keeps the entry when the history is cleared and over a restart of the session; again: lets it go. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 9 | mona@post.example | `clipboard.entry` | Puts this entry back into the clipboard and pastes it into the window behind. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 10 | حذف «mona@post.example» | `clipboard.forget` | Deletes this entry. | NEU (11.14, Definition im Entwurf, Freigabe offen) |
| 11 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 12 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 14 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 15 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 16 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 17 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 18 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 19 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 20 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 21 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 22 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 23 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 24 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 25 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 26 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 27 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## WindowBeside (20)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Documents | `win.beside` | This window fills the free half beside the docked one and has the keys; Escape or a click elsewhere leaves the half free. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 2 | code-craft.tech | `win.beside` | This window fills the free half beside the docked one and has the keys; Escape or a click elsewhere leaves the half free. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 3 | Appearance | `win.beside` | This window fills the free half beside the docked one and has the keys; Escape or a click elsewhere leaves the half free. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 4 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 5 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 6 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 7 | Trash | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 8 | USB drive | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 9 | Overview | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 10 | All apps | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 11 | Search | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 12 | Files | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | Browser | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 14 | Terminal | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 15 | Text editor | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 16 | Ultar Store | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 17 | Settings | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 18 | Input language: English | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 19 | Quick settings | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 20 | Calendar and notifications | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## AppFell (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | توقّف «المتصفح» بشكل غير متوقّع: إعادة الفتح | `note.again` | Opens the app again; the notice goes. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 2 | إخفاء الإشعار: توقّف «المتصفح» بشكل غير متوقّع | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 3 | تعذّر فتح «محرر النصوص»: إعادة المحاولة | `note.again` | Opens the app again; the notice goes. | NEU (11.12, Definition im Entwurf, Freigabe offen) |
| 4 | إخفاء الإشعار: تعذّر فتح «محرر النصوص» | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 5 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 6 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 7 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 8 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 9 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 10 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 11 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 14 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 15 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 16 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 17 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 18 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## FilesPickSave (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | File name | `files.pick.name` | The name of the file to be saved; the end of the name is not marked. | NEU (11.18, Definition im Entwurf, Freigabe offen) |
| 2 | Cancel | `files.pick.cancel` | The app gets nothing. | NEU (9.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Save | `files.pick.save` | Saves here; a file of this name asks “Replace?”. | NEU (11.18, Definition im Entwurf, Freigabe offen) |
| 4 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 5 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 6 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserCompact (10)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مكتبة المدينة | `browser.tab` | Shows this tab. | vorhanden |
| 2 | إغلاق علامة التبويب مكتبة المدينة | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | الطقس في حلب | `browser.tab` | Shows this tab. | vorhanden |
| 4 | إغلاق علامة التبويب الطقس في حلب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 6 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | ابحث أو أدخل عنوانًا | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 8 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 9 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 10 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## BrowserCompactTyping (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | City library | `browser.tab` | Shows this tab. | vorhanden |
| 2 | Close tab City library | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | Weather in Aleppo | `browser.tab` | Shows this tab. | vorhanden |
| 4 | Close tab Weather in Aleppo | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 6 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 7 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 8 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## BrowserCompactMenu (20)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلى الأمام | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 2 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 3 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 4 | علامة تبويب خاصة جديدة | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | السجل | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | الإشارات المرجعية | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 8 | حماية هذه الصفحة وأذوناتها | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 9 | كلمات المرور | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 10 | الإعدادات | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 11 | مكتبة المدينة | `browser.tab` | Shows this tab. | vorhanden |
| 12 | إغلاق علامة التبويب مكتبة المدينة | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 13 | الطقس في حلب | `browser.tab` | Shows this tab. | vorhanden |
| 14 | إغلاق علامة التبويب الطقس في حلب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 15 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 16 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 17 | ابحث أو أدخل عنوانًا | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 18 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 19 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 20 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## BrowserTabs (24)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | City library | `browser.tab` | Shows this tab. | vorhanden |
| 2 | Close tab City library | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | Weather in Aleppo | `browser.tab` | Shows this tab. | vorhanden |
| 4 | Close tab Weather in Aleppo | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | Winter recipes for a small kitchen | `browser.tab` | Shows this tab. | vorhanden |
| 6 | Close tab Winter recipes for a small kitchen | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 7 | Ultar OS | `browser.tab` | Shows this tab. | vorhanden |
| 8 | Close tab Ultar OS | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 9 | Bus timetable | `browser.tab` | Shows this tab. | vorhanden |
| 10 | Close tab Bus timetable | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 11 | Private tab | `browser.tab` | Shows this tab. | vorhanden |
| 12 | Close tab Private tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 13 | Close | `browser.tabs.close` | Closes the list; the page is there again. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 14 | Winter recipes | `browser.tab` | Shows this tab. | vorhanden |
| 15 | Close tab Winter recipes | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 16 | Ultar OS | `browser.tab` | Shows this tab. | vorhanden |
| 17 | Close tab Ultar OS | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 18 | All tabs (6) | `browser.tabs` | Lists all tabs, when they do not all have room: a click shows one, the button at its end closes it, and the list stays. | NEU (2.10b, Definition im Entwurf, Freigabe offen) |
| 19 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 20 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 21 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 22 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 23 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 24 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## EditorSaving (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 2 | إغلاق Einkauf.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 3 | notizen.md، غير محفوظ | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | إغلاق notizen.md | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | علامة تبويب جديدة | `editor.newtab` | A new, empty document in a tab of its own (Ctrl+T, Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | جديد | `editor.new` | A new, empty document in a tab of its own (Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 7 | فتح | `editor.open` | Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 8 | حفظ | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 9 | حفظ باسم | `editor.save.as` | Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 10 | تراجع | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 11 | إعادة | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 12 | بحث | `editor.find` | Find and replace (Ctrl+F, Ctrl+H), also with regular expressions. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | الإملاء | `editor.spell` | Checks the spelling from the caret on (F7). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DocSpell (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الموعد | `spell.take` | Puts this suggestion in place of the word; the format stays, and undo takes it back in one step. The next word follows. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | المواعيد | `spell.take` | Puts this suggestion in place of the word; the format stays, and undo takes it back in one step. The next word follows. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | إغلاق | `spell.close` | Ends the spelling; what was changed stays (Escape does the same). | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | تجاهل | `spell.ignore` | Leaves the word as it is, here and everywhere else in the document. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 5 | تخطٍّ | `spell.skip` | Leaves the word as it is, only here. The next word follows. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 6 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 7 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SheetSpell (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | world | `spell.take` | Puts this suggestion in place of the word; the format stays, and undo takes it back in one step. The next word follows. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | Close | `spell.close` | Ends the spelling; what was changed stays (Escape does the same). | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | Ignore | `spell.ignore` | Leaves the word as it is, here and everywhere else in the document. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | Skip | `spell.skip` | Leaves the word as it is, only here. The next word follows. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 5 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 6 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 7 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## KitImport (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `kit.import.leave` | Puts the sheet away; nothing is added. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 2 | إضافة | `kit.import.take` | Adds the new rows; what is there already stays as it is. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 3 | المادة | `kit.field` | A field of the row in the form. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 4 | الرمز | `kit.field` | A field of the row in the form. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 5 | المخزون | `kit.field` | A field of the row in the form. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 6 | الرمز | `kit.code` | The code to look for, typed. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 7 | مسح بالكاميرا | `kit.scan` | Shows the camera until it has read a code; the first time the system asks whether this app may use the camera. The row with the code is chosen, else a new one with it is begun. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 8 | بحث | `kit.find` | Chooses the row that has the typed code. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 9 | حفظ | `kit.save` | Keeps the row of the form. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 10 | قراءة جدول | `kit.import` | Opens the Files window for a sheet (xlsx, ods, csv) whose rows this table of the app shall take. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 11 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 12 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## KitScan (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `kit.scan.stop` | Back to the screen; the camera is let go. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 2 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 3 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BuilderNameTaken (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Check | `appbuilder.check` | Checks the project and lists what is missing. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 2 | Build package | `appbuilder.build` | Checks the project, packs it and signs it with the key of this device. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 3 | Install for testing | `appbuilder.install` | Hands the built package to the launcher; an administrator agrees in the system dialog. Off until a package is built. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 4 | Project folder | `appbuilder.project` | The folder of the app project, typed; Enter checks it. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 5 | Install as “Lager 2” | `appbuilder.rename` | Only when somebody else built an app of this name on this device: gives the app the name offered, builds it and installs it beside the other one. | NEU (11.13, Definition im Entwurf, Freigabe offen) |
| 6 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 7 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BackupStart (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح نسخة موجودة | `backup.other` | Leads to a backup that is on a drive already; its passphrase opens it on this device too. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | إعداد نسخة احتياطية | `backup.setup` | Leads to a new backup: the drive and the passphrase. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 4 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 5 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BackupSetup (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | STICK | `backup.place` | Chooses the drive the backup goes to. Listed are the drives of the person that can be written: first the ones that can be pulled out, the one with the most room is chosen already; a built-in disk is chosen only by the person. One with too little room says so and cannot be chosen; one that is put in appears by itself. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | USB drive 8.0 GB | `backup.place` | Chooses the drive the backup goes to. Listed are the drives of the person that can be written: first the ones that can be pulled out, the one with the most room is chosen already; a built-in disk is chosen only by the person. One with too little room says so and cannot be chosen; one that is put in appears by itself. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | Documents | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | Pictures | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 5 | Videos | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 6 | Home folder | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 7 | Passphrase | `backup.words` | The passphrase of the backup, at least 10 characters. The device keeps the key, never the passphrase. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 8 | Passphrase again | `backup.again` | The passphrase once more; a difference is said below the field. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 9 | Back | `backup.back` | Back to the first page; nothing is made. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 10 | Create and back up | `backup.go` | Makes the backup and its first version. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 11 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 12 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BackupHome (15)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Back up now | `backup.now` | Adds a version with everything that is chosen; only what is new goes to the drive. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | Bring files back | `backup.versions` | Lists the versions, to bring files back. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | Check | `backup.check` | Reads the whole backup and compares it with its checksums. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | Settings | `backup.settings` | Opens Settings at "Backup": how often, when, how many versions. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 5 | Documents | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 6 | Pictures | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 7 | Videos | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 8 | Home folder | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 9 | Remove | `backup.others.remove` | Asks whether what this other device has in the backup shall go. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 10 | Remove | `backup.others.remove` | Asks whether what this other device has in the backup shall go. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 11 | Set up another backup | `backup.setup` | Leads to a new backup: the drive and the passphrase. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 12 | Open an existing one | `backup.other` | Leads to a backup that is on a drive already; its passphrase opens it on this device too. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 13 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 14 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 15 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BackupRemove (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إزالة | `backup.others.forget` | Removes these versions and what only they needed: the drive has the room again. The versions of this device and of the others stay. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | إبقاء | `backup.others.keep` | Nothing is removed (has the focus; Escape does the same). | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | انسخ الآن | `backup.now` | Adds a version with everything that is chosen; only what is new goes to the drive. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | استعادة ملفات | `backup.versions` | Lists the versions, to bring files back. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 5 | فحص | `backup.check` | Reads the whole backup and compares it with its checksums. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 6 | الإعدادات | `backup.settings` | Opens Settings at "Backup": how often, when, how many versions. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 7 | المستندات | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 8 | الصور | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 9 | الفيديو | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 10 | المجلد الشخصي | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 11 | إزالة | `backup.others.remove` | Asks whether what this other device has in the backup shall go. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 12 | إزالة | `backup.others.remove` | Asks whether what this other device has in the backup shall go. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 13 | إعداد نسخة أخرى | `backup.setup` | Leads to a new backup: the drive and the passphrase. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 14 | فتح نسخة موجودة | `backup.other` | Leads to a backup that is on a drive already; its passphrase opens it on this device too. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 15 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 16 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 17 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactBackup (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | انسخ الآن | `backup.now` | Adds a version with everything that is chosen; only what is new goes to the drive. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | استعادة ملفات | `backup.versions` | Lists the versions, to bring files back. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | فحص | `backup.check` | Reads the whole backup and compares it with its checksums. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | الإعدادات | `backup.settings` | Opens Settings at "Backup": how often, when, how many versions. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 5 | المستندات | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 6 | الصور | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 7 | الفيديو | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 8 | المجلد الشخصي | `backup.area` | This area is backed up or left out, from the next version on. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 9 | إزالة | `backup.others.remove` | Asks whether what this other device has in the backup shall go. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 10 | إزالة | `backup.others.remove` | Asks whether what this other device has in the backup shall go. Off while the drive is away or the background program is at it. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 11 | إعداد نسخة أخرى | `backup.setup` | Leads to a new backup: the drive and the passphrase. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 12 | فتح نسخة موجودة | `backup.other` | Leads to a backup that is on a drive already; its passphrase opens it on this device too. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 13 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 14 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## BackupVersions (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | 25/12/2026 21:00 | `backup.version` | Chooses the version, the newest first. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | 24/12/2026 21:00 | `backup.version` | Chooses the version, the newest first. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | المستندات | `backup.folder` | Chooses the area of the version. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | الصور | `backup.folder` | Chooses the area of the version. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 5 | رجوع | `backup.back` | Back to the first page; nothing is made. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 6 | استعادة | `backup.restore` | Writes the area into a new folder in the documents; nothing is overwritten. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 7 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 8 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 9 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BackupRunning (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel and close | `backup.quit` | Ends what is running and closes the window once it has ended. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 2 | Let it run | `backup.goon` | The window stays and the run goes on (has the focus; Escape does the same). | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 3 | Cancel | `backup.stop` | Ends what is running at the next file; the versions there are stay as they are. | NEU (11.23, Definition im Entwurf, Freigabe offen) |
| 4 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 5 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 6 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |
