# Texts of the app launcher (ultar-launcher): the question before the Store changes what is
# installed, and before Files shows all data of the separated areas or shares a folder with an app from
# another system (OFFEN-PLAN 9.5). The system dialog shows them. Arabic is the reference. An app is named by
# the name of its signed manifest and, in brackets, its id: two apps may have the same name.
launcher.confirm.install = Install “{arg0}” ({arg1}) in version {arg2} through the Store.
launcher.confirm.made = Install “{arg0}” ({arg1}) in version {arg2}. This device made the app itself; no publisher checked it.
launcher.confirm.update = Update “{arg0}” ({arg1}) to version {arg2}. The new version asks for more than the installed one.
launcher.confirm.uninstall = Remove “{arg0}” ({arg1}) together with its data.
launcher.confirm.uninstall.keep = Remove “{arg0}” ({arg1}); its data stays.
launcher.confirm.places_all = Show all data of the separated areas in Files for 10 minutes, including the apps' settings and hidden data.
launcher.confirm.share_folder = Share the folder “{arg0}” with “{arg1}” ({arg2}), read-only. The app gets a copy of it.
launcher.confirm.rollback = Take “{arg0}” ({arg1}) back to version {arg2}, the version before its last update.
# A notification: what an app from another system could not save lies in its own folder (src/unsaved.rs of
# the launcher). arg0 in the title: the file; elsewhere the app. arg1: the folder, arg2: the files.
launcher.unsaved.one = “{arg0}” is not saved
launcher.unsaved.several = Several files are not saved
launcher.unsaved.where = The last version is in the folder “{arg1}” of “{arg0}”. You find it in Files under “Separated areas”.
launcher.unsaved.where_all = {arg2}: the last versions are in the folder “{arg1}” of “{arg0}”. You find it in Files under “Separated areas”.
launcher.unsaved.open = Open Files
# A notification: an app ended without anybody having asked it to (src/unexpected.rs of the launcher).
# arg0: the app.
launcher.fell.crashed = “{arg0}” closed unexpectedly
launcher.fell.crashed.why = What was not saved may be missing.
launcher.fell.not_opened = “{arg0}” could not be opened
launcher.fell.ended.why = The app ended before its window appeared.
launcher.fell.not_started.why = The system could not start the app.
launcher.fell.too_many.why = Too many apps are running. Close one and try again.
launcher.fell.again = Open again
launcher.fell.retry = Try again
