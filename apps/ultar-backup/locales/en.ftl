app.backup.name = Backup
app.backup.desc = Your files, encrypted on a drive, with their earlier versions
backup.home = Backup
backup.empty.title = No backup yet
backup.empty.message = Your files go to a drive, encrypted. Earlier versions are kept in case something was deleted or overwritten.
backup.setup = Set up a backup
backup.setup.drive = Drive
backup.setup.free = {size} free
backup.setup.small = Too small: {size} free, {needs} needed
backup.setup.choose = Choose a drive above.
backup.setup.all_small = No drive is large enough. Leave something out above or connect a larger one.
backup.setup.nothing = Choose above what is to be backed up.
backup.setup.none = No drive is connected
backup.setup.none_what = Connect a USB drive or a hard disk. It appears here by itself when it can be written to.
backup.words = Passphrase
backup.words.again = Passphrase again
backup.setup.hint = A few words you can remember work best. You will not need them again on this device, but on any other one.
backup.setup.lost = Without the passphrase the backup is lost
backup.setup.lost_what = Nobody can reset it. Write it down and keep it apart from the drive.
backup.setup.short = At least {least} characters
backup.setup.differ = This is not the same as above
backup.setup.go = Create and back up
backup.back = Back
backup.other = Open an existing one
backup.other.title = Open an existing backup
backup.other.which = Backup
backup.other.name = Folder {name}
backup.other.none = No backup was found
backup.other.none_what = Connect the drive it is on. It appears here by itself.
backup.other.empty = Enter the passphrase of this backup
backup.other.go = Open
backup.another = Set up another backup
backup.never = There is no version of your files yet.
backup.last = Last backed up: {when}
backup.last.files = {count ->
    [one] 1 file
   *[other] {count} files
}
backup.last.added = New on the drive: {size}
backup.last.unread = {count ->
    [one] 1 file could not be read and is missing in this version
   *[other] {count} files could not be read and are missing in this version
}
backup.failed = Since then it did not work
backup.elsewhere = A backup is running in the background
backup.drive.there = Drive: {drive}, connected
backup.drive.away = The drive {drive} is not connected
backup.drive.connect = Connect it to back up or to bring files back.
backup.now = Back up now
backup.versions = Bring files back
backup.check = Check
backup.check.whole = Everything was read and compared: the backup is whole
backup.done = {count ->
    [one] Backed up: 1 file
   *[other] Backed up: {count} files
}
backup.auto = By itself
backup.auto.off = Off. Files are backed up only when you say so.
backup.auto.hour = Every hour while the drive is connected.
backup.auto.day = Every day at {time}. If the drive is not connected then, as soon as it is back.
backup.auto.week = Every week at {time}. If the drive is not connected then, as soon as it is back.
backup.auto.keep = {count ->
    [one] Only the newest version is kept.
   *[other] The newest {count} versions are kept.
}
backup.auto.settings = Settings
backup.what = What is backed up
backup.what.not = Data of apps, programs and settings are not part of it.
backup.area.documents = Documents
backup.area.media-pictures = Pictures
backup.area.media-videos = Videos
backup.area.media-music = Music
backup.area.desktop = Desktop
backup.area.downloads = Downloads
backup.area.home = Home folder
backup.area.other = Another folder
backup.others = Other devices
backup.others.what = The versions of other devices stay until you remove them. If this device was set up anew, its earlier ones are listed here too.
backup.others.nameless = Device without a name
backup.others.span = {from} to {to}
backup.others.sized = {count ->
    [one] 1 version from {when}, {size}
   *[other] {count} versions from {when}, latest {size}
}
backup.others.has = {count ->
    [one] 1 version from {when}
   *[other] {count} versions from {when}
}
backup.others.remove = Remove
backup.others.ask = Remove the versions of {device}?
backup.others.ask_what = {count ->
    [one] 1 version from {when} is deleted. Nothing can be brought back from it after that. The versions of this device stay.
   *[other] {count} versions from {when} are deleted. Nothing can be brought back from them after that. The versions of this device stay.
}
backup.others.keep = Keep
backup.others.gone = {count ->
    [one] 1 version removed
   *[other] {count} versions removed
}
backup.versions.title = Bring files back
backup.versions.which = Version
backup.versions.size = {size}
backup.versions.of = {size}, from {device}
backup.versions.folder = What
backup.versions.where = The files go to a new folder in your documents. What is there stays as it is.
backup.versions.go = Bring back
backup.back.done = Brought back to the documents: {folder}
backup.run.create = The backup is being created
backup.run.open = The backup is being opened
backup.run.run = Files are being backed up
backup.run.restore = Files are being brought back
backup.run.check = The backup is being checked
backup.run.forget = Versions are being removed
backup.run.bar = Progress
backup.run.what = Keep the drive connected and this window open.
backup.run.stop = Cancel
backup.run.stopping = Being cancelled
backup.close.title = It is still running
backup.close.what = Closing cancels it. The versions there are already stay as they are.
backup.close.quit = Cancel and close
backup.close.on = Let it run
backup.fault.passphrase = The passphrase does not fit this backup
backup.fault.drive = The drive does not answer any more. Connect it again.
backup.fault.full = The drive is full
backup.fault.damaged = The backup is damaged. Set up a new one, best on another drive.
backup.fault.stopped = Cancelled
backup.fault.busy = A backup is running already. Try again in a moment.
backup.fault.files = Nothing could be written on this device, or the backup is damaged. “Check” shows whether it is whole.
backup.fault.memory = There is too little free memory right now. Close some apps and try again.
