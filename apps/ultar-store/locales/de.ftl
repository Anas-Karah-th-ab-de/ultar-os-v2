# Ultar Store – deutsche Texte (gleiche Schlüssel wie ar.ftl/en.ftl; Arabisch ist die Referenz)

app.store.name = Ultar Store
app.store.desc = Apps und Komponenten finden, installieren, aktualisieren und entfernen; der Katalog ist lokal, signiert und ohne Internet benutzbar.

store.window.title = Ultar Store
store.search.placeholder = Apps und Dateitypen suchen
store.search.aria = Apps und Dateitypen suchen

store.area.discover = Entdecken
store.area.categories = Kategorien
store.area.installed = Installiert
store.area.updates = Aktualisierungen
store.area.install-file = Aus Datei installieren
store.area.offline-sources = Offline-Quellen
store.area.account = Konto
store.aria.more-areas = Weitere Bereiche: aus Datei installieren, Offline-Quellen, Konto

store.discover.title = Entdecken
store.section.components = Komponenten von Ultar
store.section.components.desc = Teile des Systems jederzeit hinzufügen oder entfernen. Das Entfernen einer Komponente hinterlässt keine Reste.
store.section.categories = Kategorien
store.section.categories.desc = Alles im Store, nach Thema.

store.badge.installed = Installiert
store.badge.not-installed = Nicht installiert
store.badge.update = Update verfügbar
store.badge.chosen = Gewählt
store.badge.no-package = Noch kein Paket
store.badge.running = Wird installiert…
store.card.install = Installieren…
store.chosen.title = {count ->
    [one] Eine bei der Installation gewählte Komponente ist noch nicht installiert
   *[other] {count} bei der Installation gewählte Komponenten sind noch nicht installiert
}
store.chosen.message = Unten mit „Gewählt“ markiert: Öffne die Seite einer Komponente, um sie mit ihren Rechten zu installieren.
store.chosen.message-absent = Unten mit „Gewählt“ markiert: Öffne die Seite einer Komponente, um sie mit ihren Rechten zu installieren. Noch kein Paket in dieser Quelle: {names}.
store.chosen.absent.title = Für bei der Installation Gewähltes gibt es hier noch kein Paket
store.chosen.absent.message = {names}: lässt sich aus dieser Quelle noch nicht installieren. Sobald es ein Paket gibt, steht hier der Knopf dafür.
store.open = Öffnen
store.aria.open = {name} öffnen
store.aria.details = {name}: Details
store.publisher.verified = {publisher} · geprüft
store.publisher.unverified = {publisher} · ungeprüft
store.publisher.verified_from = {publisher} · {source} · geprüft
store.publisher.unverified_from = {publisher} · {source} · ungeprüft
store.note.sizes = — = Größe läuft zur Laufzeit; die Spezifikation nennt keinen Wert.
store.note.discover = — = Größe nicht bekannt. Installieren und Entfernen stehen auf der App-Seite.
store.size.unknown = —

store.app.install = Installieren
store.app.unavailable = In dieser Quelle noch nicht verfügbar.
store.unknown.title = „{name}“ wurde nicht gefunden
store.unknown.not-listed = Diese App steht nicht im Katalog dieser Quelle und ist auf diesem Gerät nicht installiert. Vielleicht heißt sie jetzt anders oder wurde aus dem Store genommen. Schau unter „Entdecken“ nach oder benutze eine Offline-Quelle.
store.unknown.unreached = Der Store-Server antwortet gerade nicht, und in der letzten Fassung des Katalogs steht diese App nicht. Prüfe die Verbindung und versuche es erneut, oder benutze eine Offline-Quelle.
store.app.update = Aktualisieren
store.app.remove = Entfernen
store.app.cancel = Abbrechen
store.app.busy = Möglich, sobald die laufende Installation, Aktualisierung oder Entfernung fertig ist.
store.app.size = Größe
store.app.size.system = Teil des Systems
store.app.size.data = deine Daten: {size}
store.app.version = Version
store.app.source = Quelle
store.app.permissions = Rechte in Klartext
store.app.permissions-hint = Die App fragt nichts, wenn nur die hier gezeigten Rechte gebraucht werden.
store.app.requires = Braucht
store.app.requires-note = {name} ist nicht installiert; erst von seiner Seite installieren.
store.app.requires.not-offered = eine Komponente, die dieser Katalog nicht anbietet
store.app.installed-version = Installierte Version: {version}
store.app.description = Beschreibung
store.app.changes = Änderungen
store.app.changes.empty = Dieser Katalog enthält kein Änderungsprotokoll.
store.note.app-page = — = nicht bekannt.
store.app.free-space = Freier Platz wird zur Laufzeit geprüft
store.progress.preparing = Wird vorbereitet…
store.progress.percent = {percent} %
store.progress.loading = Wird geladen… {percent} %
store.progress.installing = Wird installiert… {percent} %

store.search.no-results = Keine Treffer für „{query}“
store.search.no-results-hint = Versuch einen anderen Namen oder einen Dateityp wie {ext}.
store.search.clear = Suche löschen
store.search.results = Ergebnisse für „{query}“

store.installed.on-device = Auf diesem Gerät installiert
store.installed.size = Größe: {size}
store.installed.size.measured = Größe: {size} (gemessen, mit deinen Daten)
store.installed.size.catalog = Größe: {size} (laut Katalog, ohne deine Daten)
store.installed.size.system = Teil des Systems · deine Daten: {size}
store.installed.last-used = Zuletzt benutzt: {when}
store.installed.last-used.never = Nie geöffnet
store.installed.empty = Aus dem Store ist noch nichts installiert.
store.installed.empty-hint = Öffne Entdecken und installiere die erste Komponente.
store.discover.empty = Aus dieser Quelle gibt es noch keine Apps.
store.discover.empty-hint = Verbinde dich mit dem Internet oder stecke einen Store-Stick ein: Die Apps kommen aus dem signierten Katalog des Ultar Store.
store.installed.remove = Entfernen
store.installed.permissions = Rechte

store.updates.apps = App-Aktualisierungen
store.updates.system = System-Aktualisierungen
store.updates.system-desc = Das System wechselt zwischen zwei Slots; der Neustart kommt, wann du willst. Systemupdates verwaltet der Updater.
store.updates.none = Alles ist aktuell.
store.updates.available = {count ->
    [one] Eine Aktualisierung verfügbar
   *[other] {count} Aktualisierungen verfügbar
}
store.updates.keep-data = Bei Aktualisierungen bleibt erhalten, was du in den Apps gespeichert hast.
store.updates.news = Was ist neu
store.updates.update-all = Alle aktualisieren
store.updates.version = Von {from} auf {to}
store.updates.history = Verlauf
store.updates.history.empty = Noch keine Vorgänge aufgezeichnet.
store.updates.rollback = Zurück auf die vorige Version
store.updates.rollback-only-offline = Zurückrollen geht, wenn die vorige Version in einer lokalen Quelle liegt.

store.file.title = Aus Datei installieren
store.file.desc = Eine Paketdatei (.uap) auf einem USB-Stick oder in einem Ordner: zuerst die Signatur prüfen, installiert wird erst nach bestandenem Prüfen.
store.file.pick = Datei aus den Quellen wählen
store.file.not-signed = Dieses Paket ist unsigniert oder hat einen unbekannten Signierer; es kann nicht installiert werden.
store.file.check = Signatur prüfen und Paket zeigen
store.file.info = {name} · Version {version} · {size}
store.file.empty = Keine Paketdateien in den lokalen Quellen.

store.offline.title = Offline-Quellen
store.offline.desc = Ein USB-Stick oder Ordner mit signiertem Katalog; der Store arbeitet daraus ohne Internet.
store.offline.usb = USB-Speicher: signierter Katalog
store.offline.sources = Offline-Quellen
store.offline.browse = Durchsuchen
store.offline.none = Keine signierte Quelle gefunden.
store.offline.sign-ok = Katalog signiert und vertraut
store.offline.sign-bad = Signaturprüfung fehlgeschlagen: {reason}
store.offline.use = Diese Quelle benutzen
store.offline.in-use = Jetzt in Gebrauch

store.account.title = Konto
store.account.desc = Das Ultar-Konto ist optional: Store-Käufe, Sicherung und Geräte über das Internet verbinden. Ohne Konto bleibt das Gerät vollständig; Store und Updates gehen über Offline-Quellen.
store.account.signed-out = Abgemeldet
store.account.signed-in = Angemeldet
store.account.services = Dienste des Kontos
store.account.sign-in-note = Anmelden und Verwalten: Einstellungen → Konto.

store.state.loading = Der Store wird geladen…
store.offline.banner.title = Nicht mit dem Internet verbunden
store.offline.banner.desc = Gezeigt werden Installiertes und Offline-Quellen.
store.retry = Erneut versuchen
store.error.title = Der Store konnte nicht geladen werden
store.error.reason = Grund: {reason}
store.error.timeout = der Server {server} hat innerhalb {seconds} Sekunden nicht geantwortet
store.error.local-read = der lokale Katalog konnte nicht gelesen werden
store.log = Protokoll speichern
store.log.saved = Bericht unter {path} gespeichert
store.log.failed = Bericht konnte nicht gespeichert werden
store.installed.header = Auf diesem Gerät installiert

store.nospace.title = Nicht genug Platz zum Installieren von „{name}“
store.nospace.sizes = Nötig: {required} · Frei: {available}
store.nospace.sizes.least = Nötig: mindestens {required} · Frei: {available}
store.free.heading = Was frei werden kann
store.free.item.trash = Papierkorb
store.free.item.temp = Temporäre Dateien
store.free.item.old-updates = Alte Aktualisierungen
store.free.item.staging = Reste nicht beendeter Installationen
store.free.item.store-packages = Geladene Paketdateien des Stores
store.free.note = Entfernt werden nur Reste von Installationen. Deine Dateien und die Daten deiner Apps bleiben. — = Größe nicht gemessen.
store.free.none = Das System kann von sich aus nichts freigeben. Mach in Einstellungen → Speicher Platz frei und versuche es erneut.
store.free.cancel = Abbrechen
store.free.go = Platz freigeben und fortfahren
store.freed.toast = {size} freigegeben

store.error.unreadable = Der Katalog ist nicht lesbar; die Quelle fehlt oder ist nicht erlaubt.
store.error.damaged = Der Katalog ist beschädigt oder unverständlich.
store.error.unsigned = Der Katalog ist nicht signiert; er wird nicht benutzt.
store.error.bad-signature = Die Katalogsignatur passt nicht zum Inhalt.
store.error.unknown-signer = Der Katalog wurde mit keinem vertrauten Schlüssel signiert.
store.error.too-new = Das Katalogformat ist neuer als dieser Store; System aktualisieren.
store.error.package-mismatch = Das heruntergeladene Paket passt nicht zum signierten Fingerabdruck im Katalog; es wurde gelöscht und nicht installiert.
store.error.no-launcher = Der Launcher-Dienst ist in dieser Sitzung nicht erreichbar.
store.error.package-refused = Paket abgelehnt: Signatur ungültig oder Herausgeber unbekannt.
store.error.unknown-app = Diese App ist nicht installiert.
store.error.start-failed = Die App konnte nicht gestartet werden.
store.error.shutting-down = Das Gerät fährt herunter; später erneut versuchen.
store.error.storage = Der Systemzustand konnte nicht gespeichert werden.
store.error.invalid = Unzulässige Anfrage.
store.error.io = Die Datei konnte nicht gelesen oder geschrieben werden.
store.error.disk-full = Der Speicher ist beim Laden voll geworden. Nichts wurde installiert. Mach in Einstellungen → Speicher Platz frei und versuche es erneut.
store.storage.open = Speicher-Einstellungen öffnen
store.error.unreachable = Der Systemdienst war nicht erreichbar; er läuft vielleicht nicht oder die Verbindung ist weg.
store.error.protocol = Unverständliche Antwort eines Systemdienstes.

store.remove.dialog = {name} entfernen?
store.remove.dialog.desc = Bei „behalten“ bleiben die Daten im App-Bereich; bei „löschen“ werden sie endgültig entfernt.
store.remove.keep-data = Entfernen, Daten behalten
store.remove.delete-data = Entfernen und Daten löschen
store.remove.cancel = Abbrechen
store.cancel.dialog = Installation abbrechen?
store.cancel.dialog.desc = Es wurde noch nichts geschrieben; jederzeit erneut versuchen.
store.cancel.keep = Weiter warten
store.cancel.go = Installation abbrechen

store.perm.files = Dateien
store.perm.network = Netzwerk
store.perm.network.local = Geräte im Heimnetz
store.perm.network.none = Kein Internet
store.perm.printing = Drucken
store.perm.camera = Kamera
store.perm.microphone = Mikrofon
store.perm.location = Standort
store.perm.contacts = Kontakte
store.perm.notifications = Benachrichtigungen
store.perm.background = Arbeit im Hintergrund
store.perm.devices = Verbundene Geräte
store.perm.storage = Speicherplatz
store.perm.ui.input-method = Tastatur
store.perm.ui.capture = Bildschirmaufnahme
store.perm.ui.client-header = Eigene Fensterleiste

store.category.office = Büro
store.category.development = Entwicklung
store.category.media = Medien
store.category.communication = Kommunikation
store.category.assistant = Helfer und lokale KI
store.category.linux = Linux-Programme
store.category.windows = Windows-Programme
store.category.android = Android-Apps
store.category.server = Container und Server
store.category.remote = Fernzugriff
store.category.mesh = Geräte-Verbund
store.category.system = System
store.category.languages = Sprachen

store.tab.discover = Entdecken
store.tab.installed = Installiert
store.tab.updates = Aktualisierungen
store.aria.window = Ultar Store
store.aria.back = Zurück
store.aria.app-icon = {name}-Symbol
store.app.system = System-App
store.error.protected = Das ist eine Grund-App des Systems und lässt sich nicht entfernen. Updates ersetzen sie.
store.error.app-running = Diese App läuft gerade. Schließe sie und aktualisiere erneut – deine Daten bleiben erhalten.
store.error.permissions-exceed = Das Paket verlangt mehr Rechte, als sein Eintrag im Katalog zeigt. Es wurde abgelehnt und wieder entfernt; deine Daten bleiben erhalten.
store.error.permissions-exceed-kept = Das Paket verlangt mehr Rechte, als sein Eintrag im Katalog zeigt. Es wurde abgelehnt, aber das System hat es behalten: Es ist eine Grund-App. Melde es dem Herausgeber.
store.error.declined = Niemand hat die Änderung bestätigt, daher wurde nichts installiert oder entfernt.

# Laufzeit-Komponenten (Linux-Programme, Windows-Programme, Android-Apps): Zusätze aus dem Store
store.component.installed = Installiert. Programme dieser Art lassen sich jetzt über „Dateien“ installieren.
store.component.blocked = Hier nicht angeboten: Die Installation würde den Linux-Bereich ersetzen und einen installierten Teil entfernen (Windows-Programme oder Android-Apps). Dieser Katalog hat keine Komponente mit beidem.
store.component.no-service = Der Dienst für Programme aus anderen Systemen läuft auf diesem Gerät nicht; die Installation ist jetzt nicht möglich.
store.component.note = Die Installation lädt {size} in „Downloads“ und prüft sie. Ein Verwalter bestätigt im Systemdialog; danach entpackt das System sie als Linux-Bereich.
store.component.phase.download = Herunterladen und Fingerabdruck prüfen …
store.component.phase.check = Geprüft. Übergabe an das System …
store.component.phase.confirm = Warten auf die Bestätigung eines Verwalters im Systemdialog …
store.component.phase.unpack = Das System prüft die Signatur und entpackt …
store.error.component.no-service = Der Dienst für Programme aus anderen Systemen ist nicht erreichbar. Es wurde nichts heruntergeladen.
store.error.component.download = Der Download wurde unterbrochen. Erneut versuchen: Er setzt dort fort, wo er aufgehört hat.
store.error.component.signature = Die Komponente ist nicht mit einem Schlüssel signiert, dem dieses Gerät vertraut. Das System hat sie gelöscht und nicht installiert.
store.error.component.busy = Eine andere Installation läuft. Danach erneut versuchen; der Download bleibt erhalten.
store.error.component.declined = Kein Verwalter hat bestätigt. Es wurde nichts installiert; der Download bleibt für den nächsten Versuch erhalten.
store.error.component.no-confirmation = Die Bestätigung konnte nicht erfragt werden (kein Verwalter oder kein Systemdialog). Es wurde nichts installiert.
store.error.component.kept = Der Linux-Bereich wurde nicht ersetzt: Er enthält Programme, die du installiert hast, oder einen Teil, den diese Komponente nicht hat. Entferne diese Programme zuerst.
store.error.component.damaged = Das System hat die Komponente als beschädigt erkannt, gelöscht und nicht installiert.
store.error.component.no-space = Nicht genug freier Speicher für den Linux-Bereich. Es wurde nichts installiert.
store.error.component.not-written = Das Gerät konnte die Komponente nicht auf seinen Speicher schreiben. Es wurde nichts installiert; der Download bleibt für den nächsten Versuch erhalten, Einzelheiten stehen im Systemprotokoll.
store.error.component.not-accepted = Das System hat die Komponente nicht angenommen (Herausgeber nicht im Gerät hinterlegt oder für einen anderen Gerätetyp gebaut).
store.error.component.failed = Die Installation ist im System fehlgeschlagen. Es wurde nichts geändert; Einzelheiten stehen im Systemprotokoll.

# Versions and going back (board StoreVersions, OFFEN-PLAN 2.13)
store.app.rollback = Zurück zur Vorversion
store.versions = Versionen
store.versions.sub = Die Version vor dem letzten Update bleibt auf diesem Gerät, damit du zurückgehen kannst.
store.versions.version = Version {version}
store.versions.installed = Installiert
store.versions.installed.sub = Installiert am {date}
store.versions.kept.sub = Auf diesem Gerät aufgehoben · {date}
store.versions.gone = Entfernt
store.versions.gone.sub = Nicht aufgehoben · {date}
store.rollback = Zurück zu {version}
store.rollback.dialog = Zurück zu {name} {version}?
store.rollback.dialog.desc = Version {now} wird entfernt. Deine Daten und Einstellungen bleiben. {name} wird erst wieder aktualisiert, wenn eine neuere Version als {now} kommt. Vorher bestätigt eine Person mit Verwaltungsrechten.
store.rollback.cancel = Abbrechen
store.rollback.confirm = Zurückgehen
