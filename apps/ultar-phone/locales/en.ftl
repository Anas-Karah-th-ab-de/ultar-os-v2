# Ultar OS – Phone app (apps/ultar-phone), English. Reference: ar.ftl.

phone.title = Phone
phone.my_number = My number:
phone.copy = Copy Ultar number
phone.copied = Copied
phone.win.min = Minimize
phone.win.max = Maximize
phone.win.close = Close

# Dial pad and call list
phone.dial.heading = Call
phone.dial.region = Dial pad
phone.way.group = Way of the call
phone.way.ultar = Ultar number
phone.way.ultar.detail = Encrypted
phone.way.cell = Mobile network
phone.way.cell.detail = SIM { $slot }
phone.way.cell.none = No SIM card
phone.number = Number to call
phone.backspace = Delete last digit
phone.suggest = Suggestion: { $name }
phone.pad = Dial pad
phone.call.video = Video call
phone.call = Call
phone.log.heading = Call history
phone.filter.name = Filter the history
phone.filter.all = All
phone.filter.missed = Missed
phone.settings = Phone settings
phone.callback = Call back: { $name }
phone.more = More actions: { $name }
phone.dir.in = Incoming
phone.dir.out = Outgoing
phone.dir.missed = Missed
phone.entry.sub = { $dir } · { $way }
phone.when.today = Today { $time }
phone.when.yesterday = Yesterday { $time }
phone.log.empty = No calls yet
phone.log.empty.missed = No missed calls
phone.entry.contact = Add to contacts
phone.entry.block = Block number
phone.entry.delete = Delete from history
phone.entry.clear = Delete whole history
phone.blocked = Number blocked
phone.tab.dial = Call
phone.tab.log = History

# Incoming call
phone.incoming.voice = Incoming voice call
phone.incoming.video = Incoming video call
phone.incoming.name = Incoming call from { $name }
phone.incoming.note = This also appears on the lock screen, and as a banner when another app is in full screen.
phone.via.ultar = Via Ultar number
phone.via.sim = Via SIM { $slot }
phone.e2e = End-to-end encrypted
phone.key_changed = New device key – compare the safety number
phone.safety = Safety number { $n }
phone.decline = Decline
phone.decline.msg = Decline with message
phone.accept = Answer

# In a call
phone.incall.voice = Voice call with { $name }
phone.incall.video = Video call with { $name }
phone.duration = Call duration
phone.quality.good = Good connection
phone.controls = Call controls
phone.mute = Mute microphone
phone.output = Audio output
phone.output.earpiece = Earpiece
phone.output.speaker = Loudspeaker
phone.output.headset = Headset
phone.output.bluetooth = Bluetooth
phone.keypad = Dial pad
phone.keypad.close = Close dial pad
phone.hold = Hold
phone.video = Video
phone.camera = Switch camera
phone.share = Share screen
phone.hangup = End call
phone.video.peer = Picture of { $name }
phone.video.own = Your picture
phone.video.remote = Picture of the other side
phone.phase.dialing = Calling…
phone.phase.alerting = Ringing…
phone.phase.held = Call on hold
phone.waiting = Another incoming call: { $name }
phone.waiting.hold = Answer and hold current
phone.waiting.end = Answer and end current
phone.held = On hold: { $name }
phone.swap = Swap calls
phone.cancel = Cancel

# Device identity (*#06#)
phone.ids.title = Device identity
phone.ids.imei = IMEI
phone.ids.code = Device code
phone.ids.serial = Serial number
phone.ids.none = Not available
phone.ids.close = Close

# How a call ended
phone.end.local = Call ended · { $time }
phone.end.remote = The other side ended the call · { $time }
phone.end.declined = Call declined
phone.end.missed = Missed call from { $name }
phone.end.busy = The line is busy
phone.end.blocked = Declined a call from a blocked number
phone.again = Call again
phone.why.no_network = Call failed: no network
phone.why.no_sim = Call failed: no SIM card
phone.why.airplane = Call failed: airplane mode is on
phone.why.emergency = Call failed: emergency calls only
phone.why.signed_out = Call failed: not signed in to the Ultar account
phone.why.offline = Call failed: the Ultar server cannot be reached
phone.why.unreachable = Call failed: the number cannot be reached
phone.why.peer_offline = Call failed: the other device is offline
phone.why.media = Call failed: microphone or camera not available
phone.why.rejected = Call failed: the network refused the call

# State of the ways
phone.line.no_modem = This device has no modem: calls go over the Ultar number only.
phone.line.no_sim = No SIM card. Only emergency calls are possible.
phone.line.airplane = Airplane mode is on. Only emergency calls are possible.
phone.line.no_network = No network. Only emergency calls are possible.
phone.line.emergency = Emergency calls only.
phone.line.signed_out = Sign in to the Ultar account to call over the Ultar number.
phone.line.offline = The Ultar server cannot be reached right now. Try again later.

# Decline with a message
phone.text.title = Message to { $name }
phone.text.1 = I can't answer right now.
phone.text.2 = I'll call you back later.
phone.text.3 = I'm in a meeting.
phone.text.sent = Message sent
phone.error.text = The message could not be sent
phone.error.generic = That did not work
phone.error.unsupported = Not possible in this call
phone.error.launch = Settings could not be opened
phone.error.service = The call service is not available

# Contacts
phone.tab.contacts = Contacts
phone.contacts.heading = Contacts
phone.contacts.open = Show contacts
phone.contacts.back = Show call history
phone.contacts.add = New contact
phone.contacts.search = Search by name or number
phone.contacts.empty = No contacts yet
phone.contacts.none_found = No contact matches
phone.contacts.more = More contacts match. Type more to narrow the list.
phone.contacts.edit = Change { $name }
phone.contacts.new = New contact
phone.contacts.change = Change contact
phone.contacts.name = Name
phone.contacts.number = Number
phone.contacts.save = Save
phone.contacts.remove = Remove
phone.contacts.remove.title = Remove { $name }?
phone.contacts.remove.body = The contact is removed from this device. Calls with this number stay in the history.
phone.contacts.remove.confirm = Remove contact
phone.contacts.saved = Contact saved
phone.contacts.removed = Contact removed
phone.contacts.error.service = Contacts are not available
phone.contacts.error.no_user = Sign in to see your contacts
phone.contacts.error.store = Your contacts could not be read or saved
phone.contacts.error.invalid = Enter a name and a number (digits, + * # and spaces)
phone.contacts.error.full = No room for more contacts
phone.contacts.error.gone = This contact no longer exists
phone.ring.tone = Ringtone
phone.ring.tone.classic = Classic
phone.ring.tone.soft = Soft
phone.ring.tone.digital = Digital
phone.ring.tone.silent = Silent
phone.ring.test = Play sample
phone.ring.quiet = Ring during Do not disturb
phone.ring.quiet.nobody = Nobody
phone.ring.quiet.repeated = Repeat callers (15 min)
phone.ring.quiet.everyone = All calls
phone.ring.others = Also ring on my other devices
phone.ring.blocked = Blocked numbers
phone.ring.blocked.none = No number is blocked
phone.ring.unblock = Unblock
phone.ring.unblock.named = Unblock: { $number }
phone.ring.block.number = Number to block
phone.ring.block = Block
phone.ring.rights = App permissions and notifications
