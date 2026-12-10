# Ultar OS – Telefon-App (apps/ultar-phone), Deutsch. Referenz: ar.ftl.

phone.title = Telefon
phone.my_number = Meine Nummer:
phone.copy = Ultar-Nummer kopieren
phone.copied = Kopiert
phone.win.min = Minimieren
phone.win.max = Maximieren
phone.win.close = Schließen

# Wählfeld und Anrufliste
phone.dial.heading = Anrufen
phone.dial.region = Wählfeld
phone.way.group = Weg des Anrufs
phone.way.ultar = Ultar-Nummer
phone.way.ultar.detail = Verschlüsselt
phone.way.cell = Mobilfunk
phone.way.cell.detail = SIM { $slot }
phone.way.cell.none = Keine SIM-Karte
phone.number = Gewählte Nummer
phone.backspace = Letzte Ziffer löschen
phone.suggest = Vorschlag: { $name }
phone.pad = Wähltasten
phone.call.video = Videoanruf
phone.call = Anrufen
phone.log.heading = Anrufliste
phone.filter.name = Anrufliste filtern
phone.filter.all = Alle
phone.filter.missed = Verpasst
phone.settings = Telefon-Einstellungen
phone.callback = Zurückrufen: { $name }
phone.more = Weitere Aktionen: { $name }
phone.dir.in = Eingehend
phone.dir.out = Ausgehend
phone.dir.missed = Verpasst
phone.entry.sub = { $dir } · { $way }
phone.when.today = Heute { $time }
phone.when.yesterday = Gestern { $time }
phone.log.empty = Noch keine Anrufe
phone.log.empty.missed = Keine verpassten Anrufe
phone.entry.contact = Zu Kontakten hinzufügen
phone.entry.block = Nummer sperren
phone.entry.delete = Aus der Liste löschen
phone.entry.clear = Ganze Liste löschen
phone.blocked = Nummer gesperrt
phone.tab.dial = Anrufen
phone.tab.log = Liste

# Eingehender Anruf
phone.incoming.voice = Eingehender Sprachanruf
phone.incoming.video = Eingehender Videoanruf
phone.incoming.name = Eingehender Anruf von { $name }
phone.incoming.note = Das erscheint auch auf dem Sperrbildschirm und als Banner, wenn eine andere App im Vollbild läuft.
phone.via.ultar = Über Ultar-Nummer
phone.via.sim = Über SIM { $slot }
phone.e2e = Ende-zu-Ende verschlüsselt
phone.key_changed = Neuer Geräteschlüssel – Sicherheitsnummer vergleichen
phone.safety = Sicherheitsnummer { $n }
phone.decline = Ablehnen
phone.decline.msg = Mit Nachricht ablehnen
phone.accept = Annehmen

# Im Gespräch
phone.incall.voice = Sprachanruf mit { $name }
phone.incall.video = Videoanruf mit { $name }
phone.duration = Gesprächsdauer
phone.quality.good = Gute Verbindung
phone.controls = Anrufsteuerung
phone.mute = Mikrofon stumm
phone.output = Audioausgabe
phone.output.earpiece = Hörmuschel
phone.output.speaker = Lautsprecher
phone.output.headset = Headset
phone.output.bluetooth = Bluetooth
phone.keypad = Wähltasten
phone.keypad.close = Wähltasten schließen
phone.hold = Halten
phone.video = Video
phone.camera = Kamera wechseln
phone.share = Bildschirm teilen
phone.hangup = Auflegen
phone.video.peer = Bild von { $name }
phone.video.own = Dein Bild
phone.video.remote = Bild der Gegenseite
phone.phase.dialing = Wird angerufen…
phone.phase.alerting = Es klingelt…
phone.phase.held = Anruf gehalten
phone.waiting = Weiterer Anruf: { $name }
phone.waiting.hold = Annehmen, aktuellen halten
phone.waiting.end = Annehmen, aktuellen beenden
phone.held = Gehalten: { $name }
phone.swap = Anrufe tauschen
phone.cancel = Abbrechen

# Device identity (*#06#)
phone.ids.title = Geräteidentität
phone.ids.imei = IMEI
phone.ids.code = Gerätekennung
phone.ids.serial = Seriennummer
phone.ids.none = Nicht verfügbar
phone.ids.close = Schließen

# Wie ein Anruf endete
phone.end.local = Anruf beendet · { $time }
phone.end.remote = Die Gegenseite hat aufgelegt · { $time }
phone.end.declined = Anruf abgelehnt
phone.end.missed = Verpasster Anruf von { $name }
phone.end.busy = Besetzt
phone.end.blocked = Anruf einer gesperrten Nummer abgelehnt
phone.again = Erneut anrufen
phone.why.no_network = Anruf fehlgeschlagen: kein Netz
phone.why.no_sim = Anruf fehlgeschlagen: keine SIM-Karte
phone.why.airplane = Anruf fehlgeschlagen: Flugmodus ist an
phone.why.emergency = Anruf fehlgeschlagen: nur Notrufe
phone.why.signed_out = Anruf fehlgeschlagen: nicht beim Ultar-Konto angemeldet
phone.why.offline = Anruf fehlgeschlagen: Ultar-Server nicht erreichbar
phone.why.unreachable = Anruf fehlgeschlagen: Nummer nicht erreichbar
phone.why.peer_offline = Anruf fehlgeschlagen: das andere Gerät ist offline
phone.why.media = Anruf fehlgeschlagen: Mikrofon oder Kamera nicht verfügbar
phone.why.rejected = Anruf fehlgeschlagen: das Netz hat den Anruf abgewiesen

# Zustand der Wege
phone.line.no_modem = Dieses Gerät hat kein Modem: Anrufe nur über die Ultar-Nummer.
phone.line.no_sim = Keine SIM-Karte. Nur Notrufe sind möglich.
phone.line.airplane = Flugmodus ist an. Nur Notrufe sind möglich.
phone.line.no_network = Kein Netz. Nur Notrufe sind möglich.
phone.line.emergency = Nur Notrufe.
phone.line.signed_out = Beim Ultar-Konto anmelden, um über die Ultar-Nummer anzurufen.
phone.line.offline = Der Ultar-Server ist gerade nicht erreichbar. Später erneut versuchen.

# Mit Nachricht ablehnen
phone.text.title = Nachricht an { $name }
phone.text.1 = Ich kann gerade nicht rangehen.
phone.text.2 = Ich rufe dich später zurück.
phone.text.3 = Ich bin in einer Besprechung.
phone.text.sent = Nachricht gesendet
phone.error.text = Die Nachricht konnte nicht gesendet werden
phone.error.generic = Das hat nicht geklappt
phone.error.unsupported = In diesem Anruf nicht möglich
phone.error.launch = Einstellungen konnten nicht geöffnet werden
phone.error.service = Der Anrufdienst ist nicht erreichbar

# Kontakte
phone.tab.contacts = Kontakte
phone.contacts.heading = Kontakte
phone.contacts.open = Kontakte zeigen
phone.contacts.back = Anrufliste zeigen
phone.contacts.add = Neuer Kontakt
phone.contacts.search = Nach Name oder Nummer suchen
phone.contacts.empty = Noch keine Kontakte
phone.contacts.none_found = Kein Kontakt passt
phone.contacts.more = Es passen noch mehr Kontakte. Tippe mehr ein, um die Liste einzugrenzen.
phone.contacts.edit = { $name } ändern
phone.contacts.new = Neuer Kontakt
phone.contacts.change = Kontakt ändern
phone.contacts.name = Name
phone.contacts.number = Nummer
phone.contacts.save = Speichern
phone.contacts.remove = Entfernen
phone.contacts.remove.title = { $name } entfernen?
phone.contacts.remove.body = Der Kontakt wird von diesem Gerät entfernt. Anrufe mit dieser Nummer bleiben in der Liste.
phone.contacts.remove.confirm = Kontakt entfernen
phone.contacts.saved = Kontakt gespeichert
phone.contacts.removed = Kontakt entfernt
phone.contacts.error.service = Kontakte sind nicht verfügbar
phone.contacts.error.no_user = Melde dich an, um deine Kontakte zu sehen
phone.contacts.error.store = Deine Kontakte konnten nicht gelesen oder gespeichert werden
phone.contacts.error.invalid = Gib einen Namen und eine Nummer ein (Ziffern, + * # und Leerzeichen)
phone.contacts.error.full = Kein Platz für weitere Kontakte
phone.contacts.error.gone = Diesen Kontakt gibt es nicht mehr
phone.ring.tone = Klingelton
phone.ring.tone.classic = Klassisch
phone.ring.tone.soft = Sanft
phone.ring.tone.digital = Digital
phone.ring.tone.silent = Lautlos
phone.ring.test = Probe hören
phone.ring.quiet = Bei „Nicht stören“ klingeln
phone.ring.quiet.nobody = Niemand
phone.ring.quiet.repeated = Wiederholte Anrufe (15 Min.)
phone.ring.quiet.everyone = Alle Anrufe
phone.ring.others = Auch auf meinen anderen Geräten klingeln
phone.ring.blocked = Gesperrte Nummern
phone.ring.blocked.none = Keine Nummer gesperrt
phone.ring.unblock = Freigeben
phone.ring.unblock.named = Freigeben: { $number }
phone.ring.block.number = Nummer sperren
phone.ring.block = Sperren
phone.ring.rights = App-Rechte und Mitteilungen
