# Texts of the local helper (ultar-agentd). The surface that shows its answers loads them.
agent.done = Done.
agent.failed = That could not be done.
agent.not_confirmed = Not confirmed, so nothing happened.
agent.stopped = Stopped.
agent.not_allowed = The helper may not do this.
agent.act_off = Acting is switched off. Switch on "Let the assistant act" under Settings › Assistant; until then I only look and explain.
agent.says = {arg0}
agent.says_checked = {arg0}
    {arg1}
agent.says_sources = {arg0}
    {arg1} {arg2}
agent.says_checked_sources = {arg0}
    {arg1}
    {arg2} {arg3}
agent.tells.now = It is {arg0}. Today is {arg1}, {arg2} {arg3} {arg4}.
agent.tells.battery = Battery: {arg0}%
agent.tells.battery_charging = Battery: {arg0}%, charging
agent.tells.no_battery = This device has no battery.
agent.tells.sound = Volume: {arg0}% · Output: {arg1}
agent.tells.sound_muted = Muted (volume {arg0}%) · Output: {arg1}
agent.tells.apps = Installed apps: {arg0}
agent.tells.storage = Free space:
    {arg0}{arg1}{arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}
agent.tells.storage_own = {arg0} of {arg1} GB are free on this device.
agent.tells.storage_all = {arg0} of {arg1} GB are free on this device. On the drives:
    {arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}{arg9}{arg10}
agent.tells.devices = Connected: {arg0}
    Not connected: {arg1}
agent.tells.devices_here = Connected: {arg0}
agent.tells.devices_away = Not connected: {arg0}
agent.tells.no_devices = No device is paired.
agent.tells.notes = Your notes:
    {arg0}
agent.tells.notes_none = I keep nothing about this.
agent.tells.tasks = Your tasks:
    {arg0}
agent.tells.tasks_none = There are no tasks.
agent.tells.apptest_asked = The system asks you now whether it may test. What it finds then stands in Settings › Sharing › Test your application.
agent.tells.no_sheet = “{arg0}” has no sheet “{arg1}”. There is: {arg2}.
agent.tells.update_none = Version {arg0} is running. No newer one is known; you can look for one in Settings › Updates.
agent.tells.update_new = Version {arg0} is running. A newer one is there: Settings › Updates.
agent.tells.update_restart = Version {arg0} is running. A newer one is installed and takes effect at the next restart.
agent.sources = Sources:
agent.looked = Looked at:
agent.reminder = Reminder: {arg0}
agent.flow.stuck = The flow “{arg0}” stopped at step {arg1} of {arg2}. {arg3} I tell you this only once; it is also in Settings › Assistant › Routines.
agent.flow.why.unconfirmed = Nobody agreed to this step.
agent.flow.why.closed = The helper may not do this now: it is switched off in Settings › Assistant.
agent.flow.why.failed = The system refused the step, or it went wrong.
agent.suggest.open_app = You often open “{arg0}” around this time. Open it now?
agent.suggest.start_usual = You often start “{arg0}” around this time. Start it now?
agent.suggest.flow_run = You often run “{arg0}” around this time. Run it now?
agent.suggest.mute = You often switch the sound off around this time. Switch it off now?
agent.suggest.unmute = You often switch the sound on around this time. Switch it on now?
agent.link_warning = Be careful: this answer contains a link that looks suspicious. Check it before you open it.
agent.tried = That did not work. What I tried is listed with the steps.
agent.too_many_steps = I stop here: the steps for this request are used up. What is already done is listed with the steps – tell me what to go on with.
agent.minimal.help = There is no language model on this device and none on a paired device that lends it. For now I understand fixed commands only: open an app, volume and a number, mute, Wi-Fi on or off, continue on another device, my devices.
agent.model_silent = The language model did not answer this time – it may still be starting. Please ask again in a moment. Until then I understand fixed commands: open an app, volume and a number, mute, Wi-Fi on or off, continue on another device, my devices.
agent.model.missing = The model file is not on this device any more. Set up a language model again under Settings › Assistant.
agent.model.damaged = The language model cannot be used: its file is damaged or not made for this device. Install it again under Settings › Assistant.
agent.model.memory = There is too little free memory for the language model now. Close some apps and ask again, or choose a smaller model under Settings › Assistant.
agent.model.resting = The language model rests now because the battery is low or the device is too hot. Connect the charger or let it cool down, then ask again.
agent.model.too_long = This request is too long for the language model. Ask for a smaller part.
agent.model.slow = The language model took too long, so I stopped it. Ask again, or more briefly.
agent.model.limit = The limit for the cloud model is reached, so nothing was sent. It counts anew with the next day or month.
agent.model.gone = The language model stopped while it was answering. It starts again by itself; ask again in a moment.
agent.confirm.data = The helper read text from other sources in this request, so it asks before every change.
agent.place.documents = Documents
agent.place.downloads = Downloads
agent.place.desktop = Desktop
agent.place.home = Home
agent.place.removable = Drive
agent.place.media-pictures = Pictures
agent.place.media-music = Music
agent.place.media-videos = Videos
agent.change.cells = Write into “{arg0}” on the sheet “{arg1}” and save it: {arg2}
agent.change.cells_here = Write into “{arg0}” and save it: {arg1}
agent.change.replace_first = Replace the first “{arg1}” with “{arg2}” in the document {arg0} and save it
agent.change.insert = Insert this text at paragraph {arg1} of the document {arg0} and save it: “{arg2}”
agent.change.empty = (empty)
agent.change.more = {arg0} … and {arg1} more
agent.change.cut = {arg0} … (shortened, {arg1} characters in all)
agent.change.setting = Set {arg0} to “{arg1}”
agent.change.setting_on = Switch on: {arg0}
agent.change.setting_off = Switch off: {arg0}
agent.change.on = On
agent.change.off = Off
agent.change.wifi_on = Switch Wi-Fi on
agent.change.wifi_off = Switch Wi-Fi off
agent.change.bluetooth_on = Switch Bluetooth on
agent.change.bluetooth_off = Switch Bluetooth off
agent.change.airplane_on = Switch airplane mode on
agent.change.airplane_off = Switch airplane mode off
agent.change.mute_on = Switch the sound off
agent.change.mute_off = Switch the sound on
agent.change.media_play_pause = Start or pause what is playing
agent.change.media_next = Go to the next track
agent.change.media_previous = Go to the previous track
agent.when.manual = only when you ask
agent.when.minutes = every {arg0} minutes
agent.when.hour = every hour
agent.when.hours = every {arg0} hours
agent.when.daily = every day at {arg0}
agent.when.message = when a message arrives
agent.when.device = when a device is connected
agent.when.folder = when a new file is in “{arg0}”
agent.action.restart = Restart this device
agent.action.power_off = Switch this device off
agent.action.suspend = Put this device to sleep
agent.action.setting_set = Change the setting {arg0} to “{arg1}”
agent.action.flow_delete = Delete the flow "{arg0}"
agent.action.forget = Forget the note {arg0} the helper keeps for you (all = every note)
agent.action.task_delete = Delete the task {arg0} from your list (all = every task)
agent.action.close_app = Close the app {arg0}; unsaved work in it is lost
agent.action.web_lookup = Look up in the internet: “{arg0}” – exactly these words go out, encrypted and anonymous (Tor)
agent.action.send_text = Send a message to {arg0} with exactly these words: “{arg1}”
agent.action.sign_out = Sign out and close the open apps
agent.action.see_screen = Show the helper once what the screen shows (system windows, the on-screen keyboard and notifications stay black; nothing is saved)
agent.action.see_part = Show the helper once a part of the screen (system windows, the on-screen keyboard and notifications stay hidden; nothing is saved)
agent.action.office_change = Change the document {arg1} with Ultar Office ({arg0}, arguments {arg2}) and save it
agent.action.file_open = Open the document {arg0} in its app (page {arg1})
agent.action.sheet_write = Write into the workbook {arg0} from {arg1} on: {arg2} – and save it
agent.action.sheet_add = Add the sheet "{arg1}" to the workbook {arg0} and save it
agent.action.doc_insert = Add this text at the end of the document {arg0} and save it: “{arg1}”
agent.action.doc_replace = Replace “{arg1}” with “{arg2}” everywhere in the document {arg0} and save it
agent.audit_down = The system log cannot be reached right now, so I change nothing. Looking and explaining still work; ask again in a moment.
agent.action.open_app = Open the app {arg0}
agent.action.store_show = Open the Store at {arg0}
agent.action.flow_save = Keep the flow “{arg0}”. It runs {arg1}: {arg2}
agent.action.flow_run = Run the flow "{arg0}" now
agent.action.usual_save = Keep the open apps as "{arg0}"
agent.action.start_usual = Open the apps kept as "{arg0}"
agent.action.usual_delete = Forget the apps kept as "{arg0}"
agent.action.wifi = Switch Wi-Fi on or off (on = {arg0})
agent.action.bluetooth = Switch Bluetooth on or off (on = {arg0})
agent.action.airplane = Switch airplane mode on or off (on = {arg0})
agent.action.screenshot = Take a screenshot
agent.action.dismiss_notification = Remove the notification {arg0}
agent.action.update_check = Look for a newer release of the system
agent.action.eject = Unmount the drive {arg0}
agent.action.continue_on = Offer what is open here to the device {arg0}
agent.action.send_file = Choose a file and offer it to the device {arg0}
agent.action.ask_device = Ask the helper of the device {arg0} to do exactly this: “{arg1}”
agent.action.remember = Keep this note: “{arg0}”
agent.action.task_add = Add this task to your list: “{arg0}”
agent.action.task_done = Mark the task {arg0} as done
agent.action.build_package = Build the signed package of the app project {arg0} with your developer key
agent.action.install_package = Install the package {arg0} on this device for testing
agent.action.test_app = Test the application {arg0} (more ports: {arg1}) for weak spots
agent.action.set_volume = Set the volume to {arg0} %
agent.action.mute = Switch the sound off or on (muted = {arg0})
agent.action.media = Control what is playing ({arg0})
agent.action.lock = Lock the screen
agent.action.battery = Look how full the battery is
agent.action.storage = Look how much space is free
agent.action.sound_status = Look at the sound
agent.action.updates = Look whether a newer version is known
agent.action.devices = Look for your paired devices
agent.action.tasks = Look through your tasks
agent.action.recall = Look through your notes
agent.action.app_start = Make the app "{arg1}" from the template {arg0}{arg2} in your documents under Apps
agent.action.code_start = Make the Rust app project "{arg0}" in your documents under Apps
agent.action.rebuild_start = Study the Windows program {arg0} and start its rebuild "{arg1}" in your documents under Werkstatt
agent.action.app_change = Change the app {arg0} with these steps: {arg1}
agent.office.unavailable = Ultar Office is not installed on this device or cannot be started, so I cannot read or change documents. Install it from the Store, then ask again.
agent.appbuilder.unavailable = The App-Builder is not installed on this device, or it may not work in the background, so I cannot check, build or install app projects. Install it from the Store and allow it to work in the background, then ask again.
agent.codewerk.unavailable = The Code-Werkstatt is not installed on this device, or it may not work in the background, so I cannot program apps or study Windows programs. Install it from the Store and allow it to work in the background, then ask again.
agent.help.pairing = Pair two of your devices in Settings › Mesh: one device shows a six-digit code, the other one types it. The code is valid for five minutes and five attempts.
agent.help.continue = To continue on another device, open the menu of the app in the top bar and choose "Continue on another device", or press Super+K. The other device asks its person before anything opens.
agent.help.files = A file is offered to a paired device and stored there only after its person accepts. Received files are in the downloads, or in the folder chosen in Settings › Mesh.
agent.help.model = A device without its own language model can think with the model of a paired device. Allow it there under Settings › Mesh › the device › Lend the language model.
agent.help.wifi = Wi-Fi is switched in the quick settings; the arrow of the tile lists the networks. Say "Wi-Fi on" or "Wi-Fi off" to me.
agent.help.bluetooth = Bluetooth is switched in the quick settings; the arrow of the tile searches for devices and pairs them.
agent.help.updates = Updates are under Settings › Updates. Without internet they can be installed from a USB drive.
agent.help.helper = I can reach every part of the system you left open: open and close apps, read and change any setting, Wi-Fi, Bluetooth and airplane mode, sound, screenshot and lock, notifications, storage, your other devices, sleep and restart. Anything dangerous I ask you first. You choose what I reach and read what I did under Settings › Assistant.
agent.manual = From the handbook, "{arg0}": {arg1}
agent.manual_instead = From the handbook, "{arg0}": {arg1}
    {arg2}
agent.undo.button = Undo
agent.undo.done = {arg1 ->
    [one] Taken back: {arg0} of 1 change.
   *[other] Taken back: {arg0} of {arg1} changes.
}
agent.undo.nothing = There is nothing the helper can take back.
agent.screen.text = The screen shows this text:
    {arg0}{arg1}{arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}
agent.screen.bar = Bar
agent.screen.desktop = Desktop
agent.screen.pointer = Under the mouse pointer: {arg0}
agent.screen.empty = There is no text to read on the screen.
agent.screen.part_empty = There is no text to read in this part of the screen.
agent.screen.off = I do not look at the screen now: not in incognito, not while the device is locked and not for a request from elsewhere.
