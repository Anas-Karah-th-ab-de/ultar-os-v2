# Texts of the app launcher (ultar-launcher): the question before the Store changes what is
# installed, and before Files shows all data of the separated areas or shares a folder with an app from
# another system (OFFEN-PLAN 9.5). The system dialog shows them. Arabic is the reference. An app is named by
# the name of its signed manifest and, in brackets, its id: two apps may have the same name.
launcher.confirm.install = „{arg0}“ ({arg1}) in Version {arg2} über den Store installieren.
launcher.confirm.made = „{arg0}“ ({arg1}) in Version {arg2} installieren. Diese App hat dieses Gerät selbst gebaut; kein Herausgeber hat sie geprüft.
launcher.confirm.update = „{arg0}“ ({arg1}) auf Version {arg2} aktualisieren. Die neue Version verlangt mehr als die installierte.
launcher.confirm.uninstall = „{arg0}“ ({arg1}) samt Daten entfernen.
launcher.confirm.uninstall.keep = „{arg0}“ ({arg1}) entfernen; die Daten bleiben.
launcher.confirm.places_all = In „Dateien“ 10 Minuten lang alle Daten der abgetrennten Bereiche zeigen, auch Einstellungen und versteckte Daten der Apps.
launcher.confirm.share_folder = Den Ordner „{arg0}“ für „{arg1}“ ({arg2}) freigeben, nur lesend. Die App bekommt eine Kopie davon.
launcher.confirm.rollback = „{arg0}“ ({arg1}) auf Version {arg2} zurücksetzen, die Version vor dem letzten Update.
# A notification: what an app from another system could not save lies in its own folder (src/unsaved.rs of
# the launcher). arg0 in the title: the file; elsewhere the app. arg1: the folder, arg2: the files.
launcher.unsaved.one = „{arg0}“ ist nicht gespeichert
launcher.unsaved.several = Mehrere Dateien sind nicht gespeichert
launcher.unsaved.where = Die letzte Fassung liegt im Ordner „{arg1}“ von „{arg0}“. Du findest ihn in „Dateien“ unter „Abgetrennte Bereiche“.
launcher.unsaved.where_all = {arg2}: Die letzten Fassungen liegen im Ordner „{arg1}“ von „{arg0}“. Du findest ihn in „Dateien“ unter „Abgetrennte Bereiche“.
launcher.unsaved.open = „Dateien“ öffnen
# A notification: an app ended without anybody having asked it to (src/unexpected.rs of the launcher).
# arg0: the app.
launcher.fell.crashed = „{arg0}“ wurde unerwartet beendet
launcher.fell.crashed.why = Was nicht gespeichert war, kann fehlen.
launcher.fell.not_opened = „{arg0}“ konnte nicht geöffnet werden
launcher.fell.ended.why = Die App hat sich beendet, bevor ihr Fenster erschien.
launcher.fell.not_started.why = Das System konnte die App nicht starten.
launcher.fell.too_many.why = Es laufen zu viele Apps. Schließe eine und versuche es noch einmal.
launcher.fell.again = Erneut öffnen
launcher.fell.retry = Noch einmal versuchen
