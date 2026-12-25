app.backup.name = Datensicherung
app.backup.desc = Deine Dateien verschlüsselt auf einem Laufwerk, mit früheren Fassungen
backup.home = Datensicherung
backup.empty.title = Noch keine Sicherung
backup.empty.message = Deine Dateien kommen verschlüsselt auf ein Laufwerk. Frühere Fassungen bleiben erhalten, falls etwas gelöscht oder überschrieben wurde.
backup.setup = Sicherung einrichten
backup.setup.drive = Laufwerk
backup.setup.free = {size} frei
backup.setup.small = Zu klein: {size} frei, nötig sind {needs}
backup.setup.choose = Wähle oben ein Laufwerk aus.
backup.setup.all_small = Kein Laufwerk ist groß genug. Lass oben etwas weg oder schließe ein größeres an.
backup.setup.nothing = Wähle oben aus, was gesichert werden soll.
backup.setup.none = Kein Laufwerk angeschlossen
backup.setup.none_what = Schließe einen USB-Stick oder eine Festplatte an. Das Laufwerk erscheint hier von selbst, wenn darauf geschrieben werden darf.
backup.words = Passphrase
backup.words.again = Passphrase wiederholen
backup.setup.hint = Am besten ein paar Wörter, die du dir merken kannst. Auf diesem Gerät brauchst du sie nicht wieder, auf jedem anderen schon.
backup.setup.lost = Ohne die Passphrase sind die gesicherten Dateien verloren
backup.setup.lost_what = Niemand kann sie zurücksetzen. Schreib sie auf und bewahre sie getrennt vom Laufwerk auf.
backup.setup.short = Mindestens {least} Zeichen
backup.setup.differ = Das ist nicht dasselbe wie oben
backup.setup.go = Anlegen und sichern
backup.back = Zurück
backup.other = Vorhandene öffnen
backup.other.title = Vorhandene Sicherung öffnen
backup.other.which = Sicherung
backup.other.name = Ordner {name}
backup.other.none = Keine Sicherung gefunden
backup.other.none_what = Schließe das Laufwerk an, auf dem sie liegt; dann erscheint sie hier von selbst.
backup.other.empty = Gib die Passphrase dieser Sicherung ein
backup.other.go = Öffnen
backup.another = Neue Sicherung einrichten
backup.never = Es gibt noch keine Fassung deiner Dateien.
backup.last = Zuletzt gesichert: {when}
backup.last.files = {count ->
    [one] 1 Datei
   *[other] {count} Dateien
}
backup.last.added = Neu auf dem Laufwerk: {size}
backup.last.unread = {count ->
    [one] 1 Datei ließ sich nicht lesen und fehlt in dieser Fassung
   *[other] {count} Dateien ließen sich nicht lesen und fehlen in dieser Fassung
}
backup.failed = Danach hat es nicht mehr geklappt
backup.elsewhere = Gerade wird im Hintergrund gesichert
backup.drive.there = Laufwerk: {drive}, angeschlossen
backup.drive.away = Das Laufwerk {drive} ist nicht angeschlossen
backup.drive.connect = Schließe es an, um zu sichern oder Dateien zurückzuholen.
backup.now = Jetzt sichern
backup.versions = Dateien zurückholen
backup.check = Prüfen
backup.check.whole = Alles gelesen und verglichen: Die Sicherung ist heil
backup.done = {count ->
    [one] Gesichert: 1 Datei
   *[other] Gesichert: {count} Dateien
}
backup.auto = Von selbst
backup.auto.off = Aus. Gesichert wird nur, wenn du es sagst.
backup.auto.hour = Jede Stunde, wenn das Laufwerk angeschlossen ist.
backup.auto.day = Jeden Tag um {time}. Ist das Laufwerk dann nicht angeschlossen, sobald es wieder da ist.
backup.auto.week = Jede Woche um {time}. Ist das Laufwerk dann nicht angeschlossen, sobald es wieder da ist.
backup.auto.keep = {count ->
    [one] Nur die neueste Fassung bleibt.
   *[other] Die neuesten {count} Fassungen bleiben.
}
backup.auto.settings = Einstellungen
backup.what = Was gesichert wird
backup.what.not = Daten der Apps, Programme und Einstellungen gehören nicht dazu.
backup.area.documents = Dokumente
backup.area.media-pictures = Bilder
backup.area.media-videos = Videos
backup.area.media-music = Musik
backup.area.desktop = Schreibtisch
backup.area.downloads = Downloads
backup.area.home = Persönlicher Ordner
backup.area.other = Anderer Ordner
backup.others = Andere Geräte
backup.others.what = Die Fassungen anderer Geräte bleiben, bis du sie entfernst. Wurde dieses Gerät neu eingerichtet, stehen seine früheren auch hier.
backup.others.nameless = Gerät ohne Namen
backup.others.span = {from} bis {to}
backup.others.sized = {count ->
    [one] 1 Fassung vom {when}, {size}
   *[other] {count} Fassungen vom {when}, zuletzt {size}
}
backup.others.has = {count ->
    [one] 1 Fassung vom {when}
   *[other] {count} Fassungen vom {when}
}
backup.others.remove = Entfernen
backup.others.ask = Fassungen von {device} entfernen?
backup.others.ask_what = {count ->
    [one] 1 Fassung vom {when} wird gelöscht. Daraus lässt sich dann nichts mehr zurückholen. Die Fassungen dieses Geräts bleiben.
   *[other] {count} Fassungen vom {when} werden gelöscht. Daraus lässt sich dann nichts mehr zurückholen. Die Fassungen dieses Geräts bleiben.
}
backup.others.keep = Behalten
backup.others.gone = {count ->
    [one] 1 Fassung entfernt
   *[other] {count} Fassungen entfernt
}
backup.versions.title = Dateien zurückholen
backup.versions.which = Fassung
backup.versions.size = {size}
backup.versions.of = {size}, von {device}
backup.versions.folder = Was
backup.versions.where = Die Dateien kommen in einen neuen Ordner in deinen Dokumenten. Was dort liegt, bleibt, wie es ist.
backup.versions.go = Zurückholen
backup.back.done = Zurückgeholt in die Dokumente: {folder}
backup.run.create = Sicherung wird angelegt
backup.run.open = Sicherung wird geöffnet
backup.run.run = Dateien werden gesichert
backup.run.restore = Dateien werden zurückgeholt
backup.run.check = Sicherung wird geprüft
backup.run.forget = Fassungen werden entfernt
backup.run.bar = Fortschritt
backup.run.what = Lass das Laufwerk angeschlossen und dieses Fenster offen.
backup.run.stop = Abbrechen
backup.run.stopping = Wird abgebrochen
backup.close.title = Es läuft noch
backup.close.what = Beim Schließen wird abgebrochen. Die Fassungen, die es schon gibt, bleiben, wie sie sind.
backup.close.quit = Abbrechen und schließen
backup.close.on = Weiterlaufen lassen
backup.fault.passphrase = Die Passphrase passt nicht zu dieser Sicherung
backup.fault.drive = Das Laufwerk antwortet nicht mehr. Schließe es wieder an.
backup.fault.full = Das Laufwerk ist voll
backup.fault.damaged = Die Sicherung ist beschädigt. Richte eine neue ein, am besten auf einem anderen Laufwerk.
backup.fault.stopped = Abgebrochen
backup.fault.busy = Es wird gerade schon gesichert. Versuch es gleich noch einmal.
backup.fault.files = Auf diesem Gerät ließ sich nichts schreiben, oder die Sicherung ist beschädigt. „Prüfen“ zeigt, ob sie heil ist.
backup.fault.memory = Gerade ist zu wenig Arbeitsspeicher frei. Schließe einige Apps und versuch es noch einmal.
