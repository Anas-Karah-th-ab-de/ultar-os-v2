# Entscheidungen für Welle 4
Der Inhaber hat der Hauptsitzung am 23.12.2026 Entscheidungen übertragen („du kannst selber Entscheidungen annehmen“). Gewählt ist jeweils die sichere, rücknehmbare Auslegung;
er kann jede ändern. Im Fachdokument als „Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar“ kennzeichnen.

- **Tafeln:** fehlende entwerfen wir selbst und bauen danach; Freigabe je Tafel holt die Hauptsitzung ein.
- **5.5a:** Der Helfer installiert nichts selbst; er sucht und öffnet die Seite im Store.
- **5.15:** Release 1 bekommt keine neuen Rechte für den Helfer (MCP, Browser bedienen, Protokolle, Dienste neu starten). Nichts bauen.
- **6.5c:** Rechenleistung verleihen bleibt im Abbild aus.
- **6.12:** Die gebauten Kartenmaße (69/67) gelten; die Tafel wird angepasst.
- **7.3a:** Geprüfter Start bleibt Pflicht.
- **9.2d:** Eine App darf `launcher.pick` rufen, wenn ihr Manifest es anmeldet und sie ein sichtbares Fenster hat; der Sicherheitsrahmen nennt die App; sie bekommt nur die gewählte Datei als Deskriptor.
- **9.7b, 9.12:** VP9, H.265, HEIC nein; AV1/AVIF nach 1.0.
- **9.7d:** Eine Wiedergabeliste reicht nie über ihren Ordner hinaus.
- **2.7:** Wechsel des Herausgeberschlüssels nur mit Übergabe, die der alte Schlüssel unterschrieben hat; sonst ist es eine andere App.
- **3.22:** Android verlangt 4 GiB Speicher; darunter bleibt der kleine Heap.
- **8.2c:** T2 (Gerät je App, Kommunikationsgerät) bauen; T3 bis T6 sind nirgends beschrieben und werden gestrichen.
- **4.8d:** gestrichen (Schreiben über das Dateisystem ist am Gerät belegt).
- **11.20:** IPPS mit dem Schlüssel des Druckers beim Hinzufügen gemerkt; ändert er sich, wird abgelehnt und gefragt. Unverschlüsselt nur, wenn der Drucker nichts anderes kann, mit Hinweis im Dialog.
- **9.9a:** Sicheres Löschen des ganzen Laufwerks nur in „Datenträger“, nur für Verwalter mit Systemdialog, nie für die Startplatte oder eine Platte mit `/data`.
- **9.9b:** Verschlüsselte Wechsellaufwerke als LUKS2; Schlüsselvernichtung überschreibt die Schlüsselplätze.
- **3.18:** IPv6 bleibt ab Werk aus, bis der Gerätelauf bestanden ist; der Schalter in den Einstellungen wird gebaut.
- **8.5:** Bei vollem Tunnel gibt es keinen Schalter „ohne Sperre“.
