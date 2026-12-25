# ultar-editor – texts of the text editor (Arabic is the reference)
app.editor.name = Text editor
app.editor.desc = Write notes, settings files and code in Arabic and English.
editor.untitled = New document
editor.text = Document text
editor.new = New
editor.save = Save
editor.undo = Undo
editor.redo = Redo
editor.status = Line {line}, column {col}
editor.saved = Saved “{name}”
editor.saving = Saving “{name}” …
editor.saving.close = Saving “{name}”, closing after that …
editor.saving.many = {count ->
    [one] Saving one file …
   *[other] Saving {count} files …
}
editor.saving.many.close = {count ->
    [one] Saving one file, closing after that …
   *[other] Saving {count} files, closing after that …
}
editor.save_failed = Couldn’t save “{name}”: {reason}
editor.open_failed = Couldn’t open the file: {reason}
editor.too_big = The file is too large to open here (limit {mb} MB)
editor.ask.title = Save changes to “{name}”?
editor.ask.message = If you don’t save, the changes are lost.
editor.ask.save = Save
editor.ask.discard = Don’t save
editor.ask.cancel = Cancel
editor.name.title = Save as
editor.name.field = File name (in Documents)
editor.name.ok = Save
editor.reason.denied = writing here is not allowed
editor.reason.missing = the file or folder does not exist
editor.reason.exists = a file with this name exists
editor.reason.name = the name is not valid
editor.reason.io = reading or writing failed
editor.open = Open
editor.find = Find
editor.close = Close
editor.find.title = Find and replace
editor.find.field = Find
editor.replace.field = Replace with
editor.find.case = Match case
editor.find.prev = Previous
editor.find.next = Next
editor.find.replace = Replace
editor.find.replace_all = Replace all
editor.find.replaced = Replaced: {n}
editor.find.count = Hits: {n}
editor.spell = Spelling
editor.spell.title = Spelling
editor.spell.unknown = Not in the dictionary: {word}
editor.spell.no_suggestion = No suggestion
editor.spell.ignore = Ignore
editor.spell.skip = Skip
editor.spell.missing = No dictionaries installed
editor.spell.done = Spelling check finished
editor.outside.title = “{name}” changed since it was opened here
editor.outside.message = Another program wrote this file after it was opened here. Overwriting it loses those changes; a copy leaves the file as it is.
editor.outside.overwrite = Overwrite
editor.outside.copy = Save as copy
editor.outside.copied = Saved as a copy, “{name}”; the changed file stays as it is
editor.save_as = Save as
editor.find.regex = Regular expression
editor.find.invalid = This is not a valid expression
editor.recover.title = Restore unsaved changes?
editor.recover.message = A copy with changes that were not saved was found, probably after an unexpected close. The file itself stays as it is until you save.
editor.recover.ok = Restore
editor.recover.discard = Discard copy
editor.recover.done = Unsaved changes restored

# Tabs and session (board EditorTabs, OFFEN-PLAN 11.2)
editor.tab.new = New tab
editor.tab.close = Close “{name}”
editor.tab.all = All tabs
editor.tab.unsaved = {name}, not saved
editor.tab.full = No more than {n} documents can be open here at the same time
editor.ask.many.title = Save changes?
editor.ask.many.save = Save all
editor.session.gone = Not opened again: {names}

# The menu of the text (secondary click); another device's entry (OFFEN-PLAN 6.10)
