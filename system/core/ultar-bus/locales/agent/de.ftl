# Texts of the local helper (ultar-agentd). The surface that shows its answers loads them.
agent.done = Erledigt.
agent.failed = Das ging nicht.
agent.not_confirmed = Nicht bestätigt, also ist nichts passiert.
agent.stopped = Angehalten.
agent.not_allowed = Das darf der Helfer nicht.
agent.act_off = Handeln ist ausgeschaltet. Schalte unter Einstellungen › Assistent „Assistent darf handeln“ ein; bis dahin sehe ich nur nach und erkläre.
agent.says = {arg0}
agent.says_checked = {arg0}
    {arg1}
agent.says_sources = {arg0}
    {arg1} {arg2}
agent.says_checked_sources = {arg0}
    {arg1}
    {arg2} {arg3}
agent.tells.now = Es ist {arg0}. Heute ist {arg1}, der {arg2}. {arg3} {arg4}.
agent.tells.battery = Akkustand: {arg0} %
agent.tells.battery_charging = Akkustand: {arg0} %, wird geladen
agent.tells.no_battery = Dieses Gerät hat keinen Akku.
agent.tells.sound = Lautstärke: {arg0} % · Ausgabe: {arg1}
agent.tells.sound_muted = Stumm geschaltet (Lautstärke {arg0} %) · Ausgabe: {arg1}
agent.tells.apps = Installierte Apps: {arg0}
agent.tells.storage = Freier Platz:
    {arg0}{arg1}{arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}
agent.tells.storage_own = Auf diesem Gerät sind {arg0} von {arg1} GB frei.
agent.tells.storage_all = Auf diesem Gerät sind {arg0} von {arg1} GB frei. Auf den Speichern:
    {arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}{arg9}{arg10}
agent.tells.devices = Verbunden: {arg0}
    Nicht verbunden: {arg1}
agent.tells.devices_here = Verbunden: {arg0}
agent.tells.devices_away = Nicht verbunden: {arg0}
agent.tells.no_devices = Es ist kein Gerät gekoppelt.
agent.tells.notes = Deine Notizen:
    {arg0}
agent.tells.notes_none = Dazu habe ich mir nichts gemerkt.
agent.tells.tasks = Deine Aufgaben:
    {arg0}
agent.tells.tasks_none = Es gibt keine Aufgaben.
agent.tells.apptest_asked = Das System fragt dich jetzt, ob geprüft werden darf. Was die Prüfung findet, steht danach in Einstellungen › Freigaben › Eigene Anwendung prüfen.
agent.tells.no_sheet = In „{arg0}“ gibt es kein Blatt „{arg1}“. Vorhanden: {arg2}.
agent.tells.update_none = Es läuft Version {arg0}. Eine neuere ist nicht bekannt; nachsehen kannst du in Einstellungen › Aktualisierungen.
agent.tells.update_new = Es läuft Version {arg0}. Eine neuere ist da: Einstellungen › Aktualisierungen.
agent.tells.update_restart = Es läuft Version {arg0}. Eine neuere ist installiert und gilt ab dem nächsten Neustart.
agent.sources = Quellen:
agent.looked = Nachgesehen in:
agent.reminder = Erinnerung: {arg0}
agent.flow.stuck = Der Ablauf „{arg0}“ ist bei Schritt {arg1} von {arg2} stehen geblieben. {arg3} Ich melde das nur einmal; es steht auch unter Einstellungen › Assistent › Abläufe.
agent.flow.why.unconfirmed = Diesem Schritt hat niemand zugestimmt.
agent.flow.why.closed = Der Helfer darf das gerade nicht: Es ist unter Einstellungen › Assistent ausgeschaltet.
agent.flow.why.failed = Das System hat den Schritt abgelehnt, oder er ging schief.
agent.suggest.open_app = Um diese Zeit öffnest du oft „{arg0}“. Jetzt öffnen?
agent.suggest.start_usual = Um diese Zeit startest du oft „{arg0}“. Jetzt starten?
agent.suggest.flow_run = Um diese Zeit lässt du oft „{arg0}“ laufen. Jetzt starten?
agent.suggest.mute = Um diese Zeit schaltest du oft den Ton aus. Jetzt ausschalten?
agent.suggest.unmute = Um diese Zeit schaltest du oft den Ton ein. Jetzt einschalten?
agent.link_warning = Vorsicht: Diese Antwort enthält einen Link, der verdächtig aussieht. Prüfe ihn, bevor du ihn öffnest.
agent.tried = Das hat nicht geklappt. Was ich versucht habe, steht bei den Schritten.
agent.too_many_steps = Hier halte ich an: Die Schritte für diesen Auftrag sind aufgebraucht. Was schon erledigt ist, steht bei den Schritten – sag mir, womit ich weitermachen soll.
agent.minimal.help = Auf diesem Gerät gibt es kein Sprachmodell und auf keinem gekoppelten Gerät eines, das es verleiht. Ich verstehe im Moment nur feste Befehle: eine App öffnen, Lautstärke und eine Zahl, stumm, WLAN an oder aus, auf anderem Gerät fortsetzen, meine Geräte.
agent.model_silent = Das Sprachmodell hat diesmal nicht geantwortet – vielleicht startet es noch. Frag bitte gleich noch einmal. Bis dahin verstehe ich feste Befehle: eine App öffnen, Lautstärke und eine Zahl, stumm, WLAN an oder aus, auf anderem Gerät fortsetzen, meine Geräte.
agent.model.missing = Die Modelldatei ist nicht mehr auf diesem Gerät. Richte unter Einstellungen › Assistent wieder ein Sprachmodell ein.
agent.model.damaged = Das Sprachmodell lässt sich nicht benutzen: Die Datei ist beschädigt oder passt nicht zu diesem Gerät. Installiere es unter Einstellungen › Assistent neu.
agent.model.memory = Für das Sprachmodell ist gerade zu wenig Speicher frei. Schließe einige Apps und frage noch einmal, oder wähle unter Einstellungen › Assistent ein kleineres Modell.
agent.model.resting = Das Sprachmodell pausiert, weil der Akku fast leer oder das Gerät zu warm ist. Schließe das Ladegerät an oder lass es abkühlen und frage dann noch einmal.
agent.model.too_long = Diese Anfrage ist zu lang für das Sprachmodell. Frage nach einem kleineren Teil.
agent.model.slow = Das Sprachmodell hat zu lange gebraucht, deshalb habe ich es angehalten. Frage noch einmal, am besten kürzer.
agent.model.limit = Die Grenze für das Cloud-Modell ist erreicht, deshalb wurde nichts gesendet. Mit dem nächsten Tag oder Monat zählt sie neu.
agent.model.gone = Das Sprachmodell ist beim Antworten ausgefallen. Es startet von selbst neu; frage gleich noch einmal.
agent.confirm.data = Der Helfer hat in dieser Anfrage Texte aus anderen Quellen gelesen, deshalb fragt er vor jeder Änderung.
agent.place.documents = Dokumente
agent.place.downloads = Downloads
agent.place.desktop = Schreibtisch
agent.place.home = Persönlicher Ordner
agent.place.removable = Laufwerk
agent.place.media-pictures = Bilder
agent.place.media-music = Musik
agent.place.media-videos = Videos
agent.change.cells = In „{arg0}“ auf dem Blatt „{arg1}“ eintragen und speichern: {arg2}
agent.change.cells_here = In „{arg0}“ eintragen und speichern: {arg1}
agent.change.replace_first = Im Dokument {arg0} die erste Stelle mit „{arg1}“ durch „{arg2}“ ersetzen und speichern
agent.change.insert = Im Dokument {arg0} bei Absatz {arg1} diesen Text einfügen und speichern: „{arg2}“
agent.change.empty = (leer)
agent.change.more = {arg0} … und {arg1} weitere
agent.change.cut = {arg0} … (gekürzt, insgesamt {arg1} Zeichen)
agent.change.setting = {arg0} auf „{arg1}“ stellen
agent.change.setting_on = {arg0} einschalten
agent.change.setting_off = {arg0} ausschalten
agent.change.on = An
agent.change.off = Aus
agent.change.wifi_on = Das WLAN einschalten
agent.change.wifi_off = Das WLAN ausschalten
agent.change.bluetooth_on = Bluetooth einschalten
agent.change.bluetooth_off = Bluetooth ausschalten
agent.change.airplane_on = Den Flugmodus einschalten
agent.change.airplane_off = Den Flugmodus ausschalten
agent.change.mute_on = Den Ton ausschalten
agent.change.mute_off = Den Ton einschalten
agent.change.media_play_pause = Die Wiedergabe starten oder anhalten
agent.change.media_next = Zum nächsten Titel springen
agent.change.media_previous = Zum vorigen Titel springen
agent.when.manual = nur auf deine Bitte
agent.when.minutes = alle {arg0} Minuten
agent.when.hour = jede Stunde
agent.when.hours = alle {arg0} Stunden
agent.when.daily = täglich um {arg0}
agent.when.message = wenn eine Nachricht kommt
agent.when.device = wenn ein Gerät verbunden wird
agent.when.folder = wenn in „{arg0}“ eine neue Datei liegt
agent.action.restart = Dieses Gerät neu starten
agent.action.power_off = Dieses Gerät ausschalten
agent.action.suspend = Dieses Gerät schlafen legen
agent.action.setting_set = Die Einstellung {arg0} auf „{arg1}“ ändern
agent.action.flow_delete = Den Ablauf „{arg0}“ löschen
agent.action.forget = Die Notiz {arg0} vergessen, die der Helfer für dich aufbewahrt (all = alle Notizen)
agent.action.task_delete = Die Aufgabe {arg0} aus deiner Liste löschen (all = alle Aufgaben)
agent.action.close_app = Die App {arg0} schließen; Ungespeichertes darin geht verloren
agent.action.web_lookup = Im Internet nachschlagen: „{arg0}“ – genau diese Worte gehen verschlüsselt und anonym (Tor) hinaus
agent.action.send_text = Eine Nachricht an {arg0} senden, genau mit diesem Text: „{arg1}“
agent.action.sign_out = Abmelden und die offenen Apps schließen
agent.action.see_screen = Dem Helfer einmal zeigen, was der Bildschirm zeigt (Systemfenster, Bildschirmtastatur und Benachrichtigungen bleiben schwarz; nichts wird gespeichert)
agent.action.see_part = Dem Helfer einmal einen Teil des Bildschirms zeigen (Systemfenster, Bildschirmtastatur und Benachrichtigungen bleiben verborgen; nichts wird gespeichert)
agent.action.office_change = Das Dokument {arg1} mit Ultar Office ändern ({arg0}, Argumente {arg2}) und speichern
agent.action.file_open = Das Dokument {arg0} in seiner App öffnen (Seite {arg1})
agent.action.sheet_write = In die Tabelle {arg0} ab {arg1} schreiben: {arg2} – und speichern
agent.action.sheet_add = Der Tabelle {arg0} das Blatt „{arg1}“ hinzufügen und speichern
agent.action.doc_insert = Diesen Text am Ende des Dokuments {arg0} anfügen und speichern: „{arg1}“
agent.action.doc_replace = Im Dokument {arg0} überall „{arg1}“ durch „{arg2}“ ersetzen und speichern
agent.audit_down = Das Systemprotokoll ist gerade nicht erreichbar, deshalb ändere ich nichts. Nachsehen und Erklären gehen weiter; frage gleich noch einmal.
agent.action.open_app = Die App {arg0} öffnen
agent.action.store_show = Den Store bei {arg0} öffnen
agent.action.flow_save = Den Ablauf „{arg0}“ aufbewahren. Er läuft {arg1}: {arg2}
agent.action.flow_run = Den Ablauf „{arg0}“ jetzt ausführen
agent.action.usual_save = Die offenen Apps als „{arg0}“ merken
agent.action.start_usual = Die als „{arg0}“ gemerkten Apps öffnen
agent.action.usual_delete = Die als „{arg0}“ gemerkten Apps vergessen
agent.action.wifi = WLAN ein- oder ausschalten (an = {arg0})
agent.action.bluetooth = Bluetooth ein- oder ausschalten (an = {arg0})
agent.action.airplane = Flugmodus ein- oder ausschalten (an = {arg0})
agent.action.screenshot = Ein Bildschirmfoto aufnehmen
agent.action.dismiss_notification = Die Benachrichtigung {arg0} entfernen
agent.action.update_check = Nach einer neueren Version des Systems suchen
agent.action.eject = Das Laufwerk {arg0} auswerfen
agent.action.continue_on = Was hier offen ist, dem Gerät {arg0} anbieten
agent.action.send_file = Eine Datei wählen und dem Gerät {arg0} anbieten
agent.action.ask_device = Den Helfer des Geräts {arg0} genau darum bitten: „{arg1}“
agent.action.remember = Diese Notiz aufbewahren: „{arg0}“
agent.action.task_add = Diese Aufgabe in deine Liste aufnehmen: „{arg0}“
agent.action.task_done = Die Aufgabe {arg0} als erledigt markieren
agent.action.build_package = Das signierte Paket des App-Projekts {arg0} mit deinem Entwicklerschlüssel bauen
agent.action.install_package = Das Paket {arg0} zum Testen auf diesem Gerät installieren
agent.action.test_app = Die Anwendung {arg0} auf Schwachstellen prüfen (weitere Anschlüsse: {arg1})
agent.action.set_volume = Die Lautstärke auf {arg0} % stellen
agent.action.mute = Den Ton aus- oder einschalten (stumm = {arg0})
agent.action.media = Die Wiedergabe steuern ({arg0})
agent.action.lock = Den Bildschirm sperren
agent.action.battery = Den Akkustand nachsehen
agent.action.storage = Den freien Speicherplatz nachsehen
agent.action.sound_status = Nach dem Ton sehen
agent.action.updates = Nachsehen, ob eine neuere Version bekannt ist
agent.action.devices = Nach deinen gekoppelten Geräten sehen
agent.action.tasks = Deine Aufgaben durchsehen
agent.action.recall = Deine Notizen durchsehen
agent.action.app_start = Die App „{arg1}“ aus der Vorlage {arg0}{arg2} in deinen Dokumenten unter Apps anlegen
agent.action.code_start = Das Rust-App-Projekt „{arg0}“ in deinen Dokumenten unter Apps anlegen
agent.action.rebuild_start = Das Windows-Programm {arg0} untersuchen und seinen Nachbau „{arg1}“ in deinen Dokumenten unter Werkstatt beginnen
agent.action.app_change = Die App {arg0} mit diesen Schritten ändern: {arg1}
agent.office.unavailable = Ultar Office ist auf diesem Gerät nicht installiert oder lässt sich nicht starten; deshalb kann ich keine Dokumente lesen oder ändern. Installiere es aus dem Store und frage dann noch einmal.
agent.appbuilder.unavailable = Der App-Builder ist auf diesem Gerät nicht installiert oder darf nicht im Hintergrund arbeiten; deshalb kann ich keine App-Projekte prüfen, bauen oder installieren. Installiere ihn aus dem Store, erlaube ihm die Arbeit im Hintergrund und frage dann noch einmal.
agent.codewerk.unavailable = Die Code-Werkstatt ist auf diesem Gerät nicht installiert oder darf nicht im Hintergrund arbeiten; deshalb kann ich keine Apps programmieren und keine Windows-Programme untersuchen. Installiere sie aus dem Store, erlaube ihr die Arbeit im Hintergrund und frage dann noch einmal.
agent.help.pairing = Zwei deiner Geräte koppelst du unter Einstellungen › Verbund: Ein Gerät zeigt einen sechsstelligen Code, das andere tippt ihn ein. Der Code gilt fünf Minuten und fünf Versuche.
agent.help.continue = Zum Weitermachen auf einem anderen Gerät öffne das Menü der App in der oberen Leiste und wähle „Auf anderem Gerät weitermachen“, oder drücke Super+K. Das andere Gerät fragt seine Person, bevor etwas geöffnet wird.
agent.help.files = Eine Datei wird einem gekoppelten Gerät angeboten und dort erst gespeichert, wenn seine Person annimmt. Empfangene Dateien liegen in den Downloads oder in dem Ordner, der unter Einstellungen › Verbund gewählt ist.
agent.help.model = Ein Gerät ohne eigenes Sprachmodell kann mit dem Modell eines gekoppelten Geräts denken. Erlaube es dort unter Einstellungen › Verbund › das Gerät › Sprachmodell verleihen.
agent.help.wifi = WLAN schaltest du in den Schnelleinstellungen; der Pfeil der Kachel zeigt die Netze. Sag mir „WLAN an“ oder „WLAN aus“.
agent.help.bluetooth = Bluetooth schaltest du in den Schnelleinstellungen; der Pfeil der Kachel sucht Geräte und koppelt sie.
agent.help.updates = Aktualisierungen findest du unter Einstellungen › Aktualisierungen. Ohne Internet lassen sie sich von einem USB-Laufwerk einspielen.
agent.help.helper = Ich erreiche jeden Teil des Systems, den du offen gelassen hast: Apps öffnen und schließen, jede Einstellung lesen und ändern, WLAN, Bluetooth und Flugmodus, Ton, Bildschirmfoto und Sperre, Benachrichtigungen, Speicher, deine anderen Geräte, Schlafen und Neustart. Gefährliches frage ich dich vorher. Was ich erreiche, legst du unter Einstellungen › Assistent fest; dort liest du auch, was ich getan habe.
agent.manual = Aus dem Handbuch, „{arg0}“: {arg1}
agent.manual_instead = Aus dem Handbuch, „{arg0}“: {arg1}
    {arg2}
agent.undo.button = Rückgängig
agent.undo.done = {arg1 ->
    [one] Zurückgenommen: {arg0} von 1 Änderung.
   *[other] Zurückgenommen: {arg0} von {arg1} Änderungen.
}
agent.undo.nothing = Es gibt nichts, was der Helfer zurücknehmen kann.
agent.screen.text = Auf dem Bildschirm steht:
    {arg0}{arg1}{arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}
agent.screen.bar = Leiste
agent.screen.desktop = Schreibtisch
agent.screen.pointer = Unter dem Mauszeiger: {arg0}
agent.screen.empty = Auf dem Bildschirm ist kein Text zu lesen.
agent.screen.part_empty = In diesem Teil des Bildschirms ist kein Text zu lesen.
agent.screen.off = Den Bildschirm sehe ich jetzt nicht: im Inkognito-Modus, bei gesperrtem Gerät oder bei einer Anfrage von außen schaue ich nicht hin.
