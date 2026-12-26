# Ultar Store – English texts (every key exists in ar.ftl; Arabic is the reference).

app.store.name = Ultar Store
app.store.desc = Discover, install, update and remove apps and components; the catalogue is local and signed and works without internet.

store.window.title = Ultar Store
store.search.placeholder = Search apps and file types
store.search.aria = Search apps and file types

store.area.discover = Discover
store.area.categories = Categories
store.area.installed = Installed
store.area.updates = Updates
store.area.install-file = Install from a file
store.area.offline-sources = Offline sources
store.area.account = Account
store.aria.more-areas = Other areas: install from a file, offline sources, account

store.discover.title = Discover
store.section.components = Components by Ultar
store.section.components.desc = Add or remove parts of the system at any time. Removing a component leaves nothing behind.
store.section.categories = Categories
store.section.categories.desc = Everything in the store, by subject.

store.badge.installed = Installed
store.badge.not-installed = Not installed
store.badge.update = Update available
store.badge.chosen = Chosen
store.badge.no-package = No package yet
store.badge.running = Installing…
store.card.install = Install…
store.chosen.title = {count ->
    [one] One component chosen at installation is not installed yet
   *[other] {count} components chosen at installation are not installed yet
}
store.chosen.message = Marked “Chosen” below: open the page of a component to install it with its rights.
store.chosen.message-absent = Marked “Chosen” below: open the page of a component to install it with its rights. No package in this source yet: {names}.
store.chosen.absent.title = There is no package here yet for what was chosen at installation
store.chosen.absent.message = {names}: cannot be installed from this source yet. Once there is a package, the button for it is here.
store.open = Open
store.aria.open = Open {name}
store.aria.details = {name}: details
store.publisher.verified = {publisher} · verified
store.publisher.unverified = {publisher} · not verified
store.publisher.verified_from = {publisher} · {source} · verified
store.publisher.unverified_from = {publisher} · {source} · not verified
store.note.sizes = — = size computed at run time; the specification defines no value.
store.note.discover = — = size not known. Install and Remove are on the app page.
store.size.unknown = —

store.app.install = Install
store.app.unavailable = Not available from this source yet.
store.unknown.title = “{name}” was not found
store.unknown.not-listed = This app is not in the catalogue of this source and is not installed on this device. It may have a new name or have been taken out of the Store. Look under “Discover” or use an offline source.
store.unknown.unreached = The store server does not answer right now, and this app is not in the last copy of the catalogue. Check the connection and try again, or use an offline source.
store.app.update = Update
store.app.remove = Remove
store.app.cancel = Cancel
store.app.busy = Possible once the running installation, update or removal has finished.
store.app.size = Size
store.app.size.system = Part of the system
store.app.size.data = your data: {size}
store.app.version = Version
store.app.source = Source
store.app.permissions = Permissions in plain words
store.app.permissions-hint = The store asks for nothing when the permissions are only those shown here.
store.app.requires = Needs
store.app.requires-note = {name} is not installed; install it first from its page.
store.app.requires.not-offered = a component this catalogue does not offer
store.app.installed-version = Installed version: {version}
store.app.description = Description
store.app.changes = Changes
store.app.changes.empty = This catalogue carries no change log.
store.note.app-page = — = not known.
store.app.free-space = Free space required at run time
store.progress.preparing = Preparing…
store.progress.percent = {percent}%
store.progress.loading = Downloading… {percent}%
store.progress.installing = Installing… {percent}%

store.search.no-results = No results for “{query}”
store.search.no-results-hint = Try another name or a file type like {ext}.
store.search.clear = Clear search
store.search.results = Results for “{query}”

store.installed.on-device = Installed on this device
store.installed.size = Size: {size}
store.installed.size.measured = Size: {size} (measured, with your data)
store.installed.size.catalog = Size: {size} (catalogue figure, without your data)
store.installed.size.system = Part of the system · your data: {size}
store.installed.last-used = Last used: {when}
store.installed.last-used.never = Never opened
store.installed.empty = Nothing is installed from the store yet.
store.installed.empty-hint = Open Discover and install your first component.
store.discover.empty = No apps from this source yet.
store.discover.empty-hint = Connect to the internet or insert a Store stick: the apps come from the signed Ultar Store catalogue.
store.installed.remove = Remove
store.installed.permissions = Permissions

store.updates.apps = App updates
store.updates.system = System updates
store.updates.system-desc = The system switches between two slots; restarting happens when you choose. System updates are managed by the Updater.
store.updates.none = Everything is up to date.
store.updates.available = {count ->
    [one] One update available
   *[other] {count} updates available
}
store.updates.keep-data = Updates keep what you saved in the apps.
store.updates.news = What is new
store.updates.update-all = Update all
store.updates.version = From {from} to {to}
store.updates.history = History
store.updates.history.empty = No operations recorded yet.
store.updates.rollback = Roll back to the previous version
store.updates.rollback-only-offline = Roll-back is available when the previous version sits in a local source.

store.file.title = Install from a file
store.file.desc = A package file (.uap) on a USB stick or in a folder: the signature is checked first, and nothing is installed before the check passes.
store.file.pick = Pick a file from the sources
store.file.not-signed = This package is unsigned or has an unknown signer; it cannot be installed.
store.file.check = Check the signature and show the package
store.file.info = {name} · version {version} · {size}
store.file.empty = No package files in the local sources.

store.offline.title = Offline sources
store.offline.desc = A USB stick or folder holding a signed catalogue; the store works from it without internet.
store.offline.usb = USB stick: signed catalogue
store.offline.sources = Offline sources
store.offline.browse = Browse
store.offline.none = No signed source was found.
store.offline.sign-ok = Catalogue signed and trusted
store.offline.sign-bad = Signature check failed: {reason}
store.offline.use = Use this source
store.offline.in-use = In use now

store.account.title = Account
store.account.desc = The Ultar account is optional: store purchases, backup and linking devices over the internet. Without it the device stays complete and the store and updates work from offline sources.
store.account.signed-out = Signed out
store.account.signed-in = Signed in
store.account.services = Account services
store.account.sign-in-note = Signing in and management: Settings → Account.

store.state.loading = Loading the store…
store.offline.banner.title = Not connected to the internet
store.offline.banner.desc = Installed apps and offline sources are shown.
store.retry = Retry
store.error.title = Could not load the store
store.error.reason = Reason: {reason}
store.error.timeout = the server {server} did not respond within {seconds} seconds
store.error.local-read = the local catalogue could not be read
store.log = Save the log
store.log.saved = Report saved to {path}
store.log.failed = Could not save the report
store.installed.header = Installed on this device

store.nospace.title = Not enough space to install “{name}”
store.nospace.sizes = Required: {required} · Available: {available}
store.nospace.sizes.least = Required: at least {required} · Available: {available}
store.free.heading = What can be freed
store.free.item.trash = Trash
store.free.item.temp = Temporary files
store.free.item.old-updates = Old updates
store.free.item.staging = Leftovers of unfinished installations
store.free.item.store-packages = Package files the Store downloaded
store.free.note = Only leftovers of installations are removed. Your files and the data of your apps stay. — = size not measured.
store.free.none = There is nothing the system can free by itself. Free space in Settings → Storage, then try again.
store.free.cancel = Cancel
store.free.go = Free the space and continue
store.freed.toast = Freed {size}

store.error.unreadable = The catalogue cannot be read; the source is missing or not allowed.
store.error.damaged = The catalogue is damaged or not understood.
store.error.unsigned = The catalogue is not signed; it is not used.
store.error.bad-signature = The catalogue signature does not match its contents.
store.error.unknown-signer = The catalogue was not signed by a key trusted on this device.
store.error.too-new = The catalogue format is newer than this store; update the system.
store.error.package-mismatch = The downloaded package does not match the fingerprint signed in the catalogue; it was deleted and not installed.
store.error.no-launcher = The launcher service is not available in this session.
store.error.package-refused = The package was refused: invalid signature or unknown publisher.
store.error.unknown-app = This app is not installed.
store.error.start-failed = The app could not be started.
store.error.shutting-down = The device is shutting down; try again later.
store.error.storage = The system state could not be stored.
store.error.invalid = Invalid request.
store.error.io = The file could not be read or written.
store.error.disk-full = The storage ran full during the download. Nothing was installed. Free space in Settings → Storage, then try again.
store.storage.open = Open storage settings
store.error.unreachable = The system service could not be reached; it may not be running or the link is down.
store.error.protocol = Ununderstood answer from a system service.

store.remove.dialog = Remove {name}?
store.remove.dialog.desc = Choosing keep leaves the app data in the app's own area; choosing delete removes it for good.
store.remove.keep-data = Remove, keep the data
store.remove.delete-data = Remove and delete the data
store.remove.cancel = Cancel
store.cancel.dialog = Cancel the installation?
store.cancel.dialog.desc = Nothing was written yet; you can retry at any time.
store.cancel.keep = Keep waiting
store.cancel.go = Cancel the install

store.perm.files = Files
store.perm.network = Network
store.perm.network.local = Devices in the home network
store.perm.network.none = No internet
store.perm.printing = Printing
store.perm.camera = Camera
store.perm.microphone = Microphone
store.perm.location = Location
store.perm.contacts = Contacts
store.perm.notifications = Notifications
store.perm.background = Background work
store.perm.devices = Connected devices
store.perm.storage = Storage
store.perm.ui.input-method = Keyboard
store.perm.ui.capture = Screen capture
store.perm.ui.client-header = Own window header

store.category.office = Office
store.category.development = Development
store.category.media = Media
store.category.communication = Communication
store.category.assistant = Assistant and local AI
store.category.linux = Linux programs
store.category.windows = Windows programs
store.category.android = Android apps
store.category.server = Containers and server
store.category.remote = Remote access
store.category.mesh = Device mesh
store.category.system = System
store.category.languages = Languages

store.tab.discover = Discover
store.tab.installed = Installed
store.tab.updates = Updates
store.aria.window = Ultar Store
store.aria.back = Back
store.aria.app-icon = {name} icon
store.app.system = System app
store.error.protected = This is a base app of the system and cannot be removed. Updates replace it.
store.error.app-running = This app is running. Close it, then update again – your data stays.
store.error.permissions-exceed = The package asks for more permissions than its entry in the catalogue shows. It was refused and removed again; your data stays.
store.error.permissions-exceed-kept = The package asks for more permissions than its entry in the catalogue shows. It was refused, but the system kept it: it is a base app. Report it to the publisher.
store.error.declined = Nobody confirmed the change, so nothing was installed or removed.

# Runtime components (Linux programs, Windows programs, Android apps): add-ons from the store
store.component.installed = Installed. Programs of this kind can now be installed from Files.
store.component.blocked = Not offered here: installing it would replace the Linux area and remove a part that is installed (Windows programs or Android apps). This catalogue has no component with both.
store.component.no-service = The service for programs from other systems is not running on this device, so this cannot be installed now.
store.component.note = Installing downloads {size} into Downloads and checks it. An administrator confirms in the system dialog; the system then unpacks it as the Linux area.
store.component.phase.download = Downloading and checking the fingerprint …
store.component.phase.check = Checked. Handing over to the system …
store.component.phase.confirm = Waiting for an administrator to confirm in the system dialog …
store.component.phase.unpack = The system checks the signature and unpacks …
store.error.component.no-service = The service for programs from other systems is not available. Nothing was downloaded.
store.error.component.download = The download was interrupted. Try again: it continues where it stopped.
store.error.component.signature = The component is not signed by a key trusted on this device. It was deleted and not installed.
store.error.component.busy = Another installation is running. Try again when it has finished; the download is kept.
store.error.component.declined = No administrator confirmed. Nothing was installed; the download is kept for the next try.
store.error.component.no-confirmation = The confirmation could not be asked (no administrator or no system dialog). Nothing was installed.
store.error.component.kept = The Linux area was not replaced: it holds programs you installed, or a part this component does not have. Remove those programs first.
store.error.component.damaged = The system found the component damaged. It was deleted and not installed.
store.error.component.no-space = Not enough free space for the Linux area. Nothing was installed.
store.error.component.not-written = The device could not write the component to its storage. Nothing was installed; the download is kept for the next try, and the system log has the details.
store.error.component.not-accepted = The system did not accept the component (publisher not built into this device, or made for another device type).
store.error.component.failed = The installation failed in the system. Nothing was changed; the system log has the details.

# Versions and going back (board StoreVersions, OFFEN-PLAN 2.13)
store.app.rollback = Going back
store.versions = Versions
store.versions.sub = The version before the last update stays on this device, so you can go back.
store.versions.version = Version {version}
store.versions.installed = Installed
store.versions.installed.sub = Installed {date}
store.versions.kept.sub = Kept on this device · {date}
store.versions.gone = Removed
store.versions.gone.sub = Not kept · {date}
store.rollback = Go back to {version}
store.rollback.dialog = Go back to {name} {version}?
store.rollback.dialog.desc = Version {now} is removed. Your data and settings stay. {name} is updated again only when a version newer than {now} arrives. An administrator confirms it first.
store.rollback.cancel = Cancel
store.rollback.confirm = Go back
