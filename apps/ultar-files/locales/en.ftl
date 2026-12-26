# ultar-files – texts of the Files app
app.files.name = Files
app.files.desc = Browse your folders, files, the trash and USB drives.
files.places = Places
files.place.home = Home
files.place.documents = Documents
files.place.downloads = Downloads
files.place.pictures = Pictures
files.place.music = Music
files.place.videos = Videos
files.place.desktop = Desktop
files.place.trash = Trash
files.place.drive = Drive
files.place.read_only = {name} (read-only)
files.eject = Eject {name}
files.back = Back
files.forward = Forward
files.search = Search {place}
files.search.everywhere = Search everywhere
files.search.open = Search
files.more = More
files.view_mode = View
files.items = Items
files.desk.name = Desktop
files.count = {count ->
    [one] 1 item
   *[other] {count} items
}
files.new_folder_name = New folder
files.cmd.open = Open
files.cmd.copy = Copy
files.cmd.cut = Cut
files.cmd.paste = Paste
files.cmd.rename = Rename
files.cmd.trash = Move to trash
files.cmd.properties = Properties
files.cmd.restore = Restore
files.cmd.purge = Delete permanently
files.cmd.empty_trash = Empty trash
files.cmd.new_folder = New folder
files.cmd.select_all = Select all
files.cmd.undo = Undo
files.cmd.eject = Eject
files.col.name = Name
files.col.size = Size
files.col.modified = Modified
files.col.kind = Kind
files.kind.folder = Folder
files.kind.text = Document
files.kind.sheet = Spreadsheet
files.kind.image = Picture
files.kind.audio = Audio
files.kind.video = Video
files.kind.archive = Archive
files.kind.web = Web page
files.kind.link = Link
files.kind.other = File
files.empty.folder = This folder is empty
files.empty.peer = {name} shares nothing here yet
files.empty.peer.hint = There, choose a folder in Files and then this device in the menu under “Share with”.
files.empty.search = No results for this search
files.empty.trash = The trash is empty
files.cancel = Cancel
files.close = Close
files.rename.title = Rename “{name}”
files.rename.field = New name
files.empty_trash.title = Empty the trash?
files.empty_trash.message = {count ->
    [one] 1 item will be deleted permanently and cannot be restored.
   *[other] {count} items will be deleted permanently and cannot be restored.
}
files.purge.title = {count ->
    [one] Delete the item permanently?
   *[other] Delete {count} items permanently?
}
files.purge.message = Deleting permanently cannot be undone.
files.properties.title = Properties of “{name}”
files.prop.kind = Kind
files.prop.size = Size
files.prop.modified = Modified
files.prop.place = Location
files.prop.mode = Permissions
files.prop.origin = Original location
files.conflict.title = “{name}” already exists
files.conflict.message = Choose what happens to items with the same name.
files.conflict.skip = Skip
files.conflict.keep_both = Keep both
files.conflict.replace = Replace
files.busy.title = The drive is in use
files.busy.message = An app still uses files on this drive. Close them, then try again.
files.busy.retry = Try again
files.job.progress = Progress
files.job.cancel = Stop
files.notice.copied = {count ->
    [one] “{name}” copied
   *[other] {count} items copied
}
files.notice.moved = {count ->
    [one] “{name}” moved
   *[other] {count} items moved
}
files.notice.trashed = {count ->
    [one] “{name}” moved to the trash
   *[other] {count} items moved to the trash
}
files.notice.restored = {count ->
    [one] “{name}” restored
   *[other] {count} items restored
}
files.notice.purged = Items deleted permanently
files.notice.emptied = Trash emptied
files.notice.undone = Undone
files.notice.cancelled = Stopped
files.notice.ejected = The {name} drive can be removed safely now
files.notice.gone = “{name}” is not there any more
files.notice.no_app = No app can open “{name}”
files.notice.open_failed = Couldn’t open “{name}”: the app did not start
files.error.not_found = The item does not exist
files.error.exists = An item with this name exists
files.error.permission = You have no permission for this place
files.error.link = This is a link and is not opened here
files.error.not_folder = This is not a folder
files.error.no_space = Not enough space
files.error.not_empty = The folder is not empty
files.error.bad_name = Invalid name
files.error.no_area = This place is not available to the app
files.error.into_itself = A folder cannot go inside itself
files.error.too_deep = The folder is too deep or too large
files.error.bad_record = A trash record is damaged
files.error.bad_archive = The archive is damaged or of a kind that cannot be read
files.error.memory = Unpacking this archive takes more memory than the app may use
files.error.busy = The item is in use
files.error.cancelled = Stopped
files.error.io = Reading or writing failed
files.error.wrong_password = The password is wrong
files.error.service = The service is not available now
files.error.refused = The request was refused
files.error.folder_hint = Choose another place in the sidebar.
files.hint.permission = The system does not let this app read or write here. Ask the device administrator for permission or choose another place.
files.hint.no_space = Delete files you do not need or empty the trash, then try again.
files.hint.link = Links are not followed, to keep your files safe.
files.hint.no_area = The app was not given access to this place.
files.hint.name = Choose another name without a slash and of reasonable length.
files.hint.memory = Trying again does not change that. Ask for an archive packed with a dictionary of at most 256 MB.
files.hint.bad_archive = Get it once more: download it again or have it sent again.
files.hint.retry = Try again in a moment.
files.thumb.unsupported = No preview for this kind
files.thumb.too_large = The picture is too large to preview
files.thumb.damaged = The picture is damaged

## Apps from other systems (docs/archiv/FREMD-APPS.md): the install sheet
files.cmd.install = Install
files.foreign.title = Install “{name}”?
files.foreign.title.done = “{name}” is installed
files.foreign.title.problem = “{name}” cannot be installed
files.foreign.install = Install
files.foreign.open = Open
files.foreign.reading = Reading the file…
files.foreign.starting = Starting the installation…
files.foreign.running_hint = Confirm in the system dialog with an administrator's password. You can close this window: the installation goes on.
files.foreign.done = “{name}” is in the app grid now. It runs in its own isolated cell.
files.foreign.details = Details of the file
files.foreign.unchecked = Not checked by KM Code Craft
files.foreign.unchecked_hint = This file comes from another system. Ultar OS runs it in its own isolated cell with nothing but what you allow here. Only allow what it really needs.
files.foreign.may_use = What the app may use – everything stays off until you switch it on:
files.foreign.internet = Internet
files.foreign.internet_hint = Never this device itself, its other apps or its services.
files.foreign.lan = Local network
files.foreign.lan_hint = Printers and other devices in your network.
files.foreign.folders = Your folders it may read and change:
files.foreign.kind = Kind
files.foreign.kind.linux = Linux program
files.foreign.kind.windows = Windows program
files.foreign.kind.android = Android app
files.foreign.kind.unknown = Unknown kind
files.foreign.name = Name (according to the file)
files.foreign.version = Version
files.foreign.publisher = Publisher
files.foreign.publisher_said = {name} – according to the file, not checked
files.foreign.no_publisher = The file names none
files.foreign.step.confirm = Waiting for the confirmation
files.foreign.step.prepare = Preparing
files.foreign.step.install = Installing
files.foreign.step.register = Adding to the app grid
files.foreign.unreadable = The file cannot be read. Check that it is complete and in one of your folders.
files.foreign.too_large = The file is too large to install.
files.foreign.invalid = This file cannot be installed from here.
files.foreign.unknown = Ultar OS cannot install this kind of file.
files.foreign.not_yet = This program needs a part of Ultar OS that is not installed on this device (“Windows programs” or “Android apps”). Linux programs (.deb) can always be installed.
files.foreign.runtime_missing = This program needs the component “Linux programs”. The Ultar Store is open – install it there, then open the file again.
files.foreign.runtime_missing_windows = This Windows program needs the component “Windows programs”. The Ultar Store is open – install it there, then open the file again.
files.foreign.runtime_missing_android = This Android app needs the component “Android apps”. The Ultar Store is open – install it there, then open the file again.
files.foreign.busy = Another installation is running. Try again when it has finished.
files.foreign.no_service = The service for apps from other systems does not answer. Try again later.
files.foreign.refused = The service refused the request.
files.foreign.cancelled = The installation was not confirmed. Nothing was installed.
files.foreign.failed.damaged = The file is damaged or not what it claims to be. Nothing was installed.
files.foreign.failed.refused = The Linux area refused the package (missing parts or a failing script). Nothing was installed.
files.foreign.failed.no_programs = The package brings no program with a window. Nothing was installed.
files.foreign.failed.network = A download for the installation failed. Nothing was installed.
files.foreign.failed.space = There is not enough space. Nothing was installed.
files.foreign.failed.not_written = The device could not write to its storage. Nothing was installed.
files.foreign.failed.launcher = The app could not be added. Nothing was installed.
files.foreign.failed.no_confirmation = The confirmation could not be asked. Nothing was installed.
files.foreign.failed.signer_changed = The update is signed by someone else than the installed app; it was not installed.
files.foreign.failed.older = This is an older version than the installed one; it was not installed.
files.foreign.refusal.needs_arm = This app is built for ARM processors only and needs a device with an ARM processor.
files.foreign.refusal.needs_other_processor = This app is built for another processor and does not run on this device.
files.foreign.refusal.unsigned = The app is not signed, so its origin cannot be followed across updates.
files.foreign.refusal.old_signature = The app is signed only the old way (v1), which does not protect the whole file.
files.foreign.refusal.bad_signature = The signature does not match: the file was changed after it was signed.
files.foreign.refusal.no_start_screen = The app has no start screen.
files.foreign.refusal.runtime_missing = The component “Android apps” is not installed.
files.foreign.failed.internal = Something went wrong. Nothing was installed.
files.notice.installed = “{name}” is installed
files.notice.install_cancelled = “{name}” was not installed
files.notice.install_failed = “{name}” could not be installed
files.pick.title.file = Choose a file
files.pick.title.files = Choose files
files.pick.title.folder = Choose a folder
files.pick.file = Choose a file in “{place}”
files.pick.files = Choose files in “{place}”
files.pick.folder = Choose the folder “{place}”
files.pick.for = “{app}” gets only the file chosen here
files.pick.for_several = “{app}” gets only the files chosen here
files.pick.for_save = “{app}” writes into this one file only
files.pick.choose = Choose
files.pick.cancel = Cancel
files.pick.save = Save in “{place}” as
files.pick.name = File name
files.pick.save_here = Save
files.pick.replace = The new file takes the place of the one there; its contents are lost.
files.pick.title.save = Save a file
files.cmd.extract = Extract here
files.cmd.compress = Compress to zip
files.cmd.peek = Show contents
files.password.title = “{name}” is protected
files.password.field = Password of the archive
files.cmd.format = Format…
files.cmd.send_to_device = Send to
files.format.title = Format “{name}”?
files.format.message = Everything on this drive will be deleted. This cannot be undone.
files.format.flash = “Erase completely” overwrites the whole drive once (slow). On USB sticks, memory cards and SSDs, remains can still survive in spare blocks the system cannot reach.
files.format.quick = Format only
files.format.full = Erase completely
files.notice.formatting = “{name}” is being formatted. It appears again when it is done.
files.notice.format_refused = “{name}” cannot be formatted now (it is in use, or it is not a removable drive).
files.text.title = Text in “{name}”
files.contents.title = Contents of “{name}”
files.contents.count = {count ->
    [one] 1 entry
   *[other] {count} entries
}
files.contents.more = More than {count} entries; the first ones:
files.contents.rest = … and {count} more
files.notice.unreadable = This archive cannot be read.
files.notice.extracted = “{name}” was extracted into a new folder
files.notice.packed = The archive was created

files.notice.sent = “{name}” was offered to the device; it asks there before it takes it
files.notice.send_no_device = The device cannot take “{name}” now
files.notice.send_failed = “{name}” could not be sent

# Tabs, two sides, quick look (as in rustyfiles)
files.cmd.open_tab = Open in new tab
files.cmd.glance = Quick look
files.tab.new = New tab
files.tab.close = Close tab “{name}”
files.dual.on = Two folders side by side
files.dual.off = Show one folder
files.other = Items of the other side
files.glance.picture = Picture
files.glance.more = The text goes on; open it for all of it.
files.glance.folders = {count ->
    [one] 1 folder
   *[other] {count} folders
}
files.glance.files = {count ->
    [one] 1 file
   *[other] {count} files
}
files.password.message = Type the password of the archive. It is used only to open this archive and is not stored.
files.password.open = Open
files.password.wrong = Wrong password. Check the keyboard language and Caps Lock.
files.contents.extract = Extract
files.contents.extract_all = Extract all
files.contents.beside = Choose an entry to extract it alone, or extract all. The file lands beside the archive.
files.start = Start
files.start.pinned = Pinned
files.start.recent = Recently used
files.start.show = Show in folder
files.start.none = Files you open appear here.
files.start.off = The files you open are not remembered (Settings › Privacy).
files.start.hint = Start is the first page of the window. No path is typed anywhere: the path is buttons; Ctrl+L turns it into a field only when needed.
files.device = This device
files.device.hint = Every storage with its name and symbol. No drive letters.
files.device.own = Internal storage
files.device.used = Used space
files.locked = encrypted
files.unlock = Unlock…
files.notice.unlock_busy = The drive cannot be unlocked right now: a password is already being asked for, or a drive is being formatted.
files.notice.unlock_failed = The drive cannot be unlocked. Unplug it and plug it in again.
files.device.free = {free} free of {total}
files.device.free.short = {free} free
files.found = Found everywhere
files.found.count = {count ->
    [one] 1 found
   *[other] {count} found
}
files.scope = Search where
files.scope.here = Here
files.scope.everywhere = Everywhere
files.preview.show = Show the preview pane
files.preview.hide = Hide the preview pane
files.preview.none = Select one item to see it here.
files.preview.open = Open
files.preview.hint = Space opens the quick look; the arrow keys step through the files.
files.side.activate = Activate
files.cmd.pin = Pin to Start
files.cmd.unpin = Unpin from Start
files.notice.pinned = “{name}” is pinned to Start
files.notice.unpinned = “{name}” is no longer pinned
# Separated areas, shares and paired devices as places (OFFEN-PLAN 9.5, 9.6c)
files.place.area = Separated area
files.place.peer = Paired device
files.areas = Separated areas
files.areas.hint = Apps from other systems keep their files apart. By default you see only the files of each app.
files.areas.none = No app with a separated area is installed.
files.areas.origin = Files from a separated area carry their origin
files.areas.origin_hint = They never run from here. Copy them with Copy and Paste or open them; a copy goes to your downloads. Each access is logged.
files.area.all = Show all data
files.area.all.name = Show all data of the areas
files.area.asking = Waiting for an administrator in the system dialog…
files.area.app_files = Files of the app
files.area.all_data = All data
files.area.linux = Linux program
files.area.windows = Windows program
files.area.android = Android app
files.area.app = App
files.outside = Shared and my devices
files.shared = Shared folders
files.shared.hint = What you gave an app or one of your devices: read-only, and you can end it at any time.
files.shared.apps = For apps
files.shared.apps.hint = Each app gets a copy from the moment you shared it. When the share ends, the copy is gone at once.
files.shared.devices = For your devices
files.shared.devices.hint = The device reads the current state while it is connected. What it already fetched stays there.
files.shared.device.away = Device not in your mesh now
files.shared.row = {target} · {place} · since {date}
files.shared.gone = {target} · original no longer there
files.shared.again = Copy “{name}” again for {target}
files.shared.stop = Stop
files.shared.stop.name = Stop sharing “{name}” with {target}
files.shared.none = Nothing is shared
files.shared.none.hint = Select a file or folder, then choose an app or one of your devices under “Share with” in its menu.
files.shared.start = Open Documents
files.share.all = All shares
files.cmd.hidden = Show hidden files
files.cmd.list = Show as a list
files.cmd.share = Share with
files.notice.imported = {count ->
    [one] One file copied
   *[other] {count} files copied
}
files.notice.fetching = “{name}” is being fetched from the device
files.notice.fetch_failed = “{name}” could not be fetched
files.notice.all_refused = All data is not shown: no administrator confirmed it
files.notice.shared = Shared
files.notice.unshared = The share has ended
files.notice.unshare_failed = Could not stop sharing
files.notice.share_failed = Could not share
# the apps of the system that ask for a file (the name in the frame of the choice)
files.asker.editor = Text editor
files.asker.doc = Word processor
files.asker.sheet = Spreadsheet
files.asker.pdf = PDF reader
files.asker.media = Media
files.asker.images = Pictures
files.asker.camera = Camera
files.asker.settings = Settings
files.asker.browser = Browser
files.asker.office-suite = Ultar Office
# Packing with a kind, a password and parts (board FilesPack, OFFEN-PLAN 9.8b)
files.cmd.pack = Compress…
files.pack.one = Compress “{name}”
files.pack.many = {count ->
    [one] Compress one item
   *[other] Compress {count} items
}
files.pack.go = Compress
files.pack.choices = How it is compressed
files.pack.name = Name of the archive
files.pack.kind = Kind of archive
files.pack.zip = ZIP
files.pack.zip.what = Opens on every device
files.pack.seven = 7z
files.pack.seven.what = Smallest, takes the longest
files.pack.tar = tar.zst
files.pack.tar.what = Fastest, for Linux and Ultar devices
files.pack.password = Password (optional)
files.pack.repeat = Repeat the password
files.pack.differ = The two passwords are not the same.
files.pack.letters = Some programs open a ZIP only with English letters and digits in its password; 7z takes any. “Compress” again makes the ZIP anyway.
files.pack.lock.zip = Without the password the archive cannot be opened again. The names of the files stay readable; 7z hides them too.
files.pack.lock.seven = Without the password the archive cannot be opened again. The names of the files are hidden too.
files.pack.lock.none = This kind has no password. Choose ZIP or 7z for one.
files.pack.parts = Split
files.pack.whole = Do not split
files.pack.fat = Below 4 GB (for FAT32)
files.pack.parts.what = The parts are called .001, .002 and so on. Open the first one to extract them.
