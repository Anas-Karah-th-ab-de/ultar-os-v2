# Icon table – proposal for DESKTOP-SPEC section 4 (round 2)

Source: `icons.py` (drawings), `icons.json` (name, meaning, mirrored in RTL, where used) – both written by the generator.
Rules kept: one set, stroke 1.5 at 24, two sizes (16, 24), outline. One icon = one meaning, one meaning = one icon.
"Mirrored in RTL" is a property of the icon; the generator mirrors at draw time from the direction of the board (`ic()` in `gen.py`), never in a call. The check `icon mirroring by direction` fails on any other case.

## Double meanings of round 1 and how they are resolved

| Round-1 finding | Was | Now |
|---|---|---|
| D46 `grid` | all apps + settings area Apps + Store Installed + Android | `grid` = all apps only · `apps` = settings area · `installed` = Store · `android` = component |
| D47 `shield` | security + VPN + containers + tracking protection | `shield` = security only · `vpn` = shield with key · `server` = containers and server · `block` = ad and tracker blocking |
| D48 `update` | reload + updates | `reload` = one circular arrow · `update` = arrow up in a circle |
| D49 `star` | Discover + main display | `compass` = Discover · main display = text badge with `check` (no icon of its own); `star` stays reserved for "favourite" and is not drawn yet |
| D50 `file` | text editor + Documents + .docx + .xlsx + Office | `editor` (app) · `place-documents` · `kind-text` · `kind-sheet` · `office` (component) |
| D51 `box` | Linux programs + Store section | `package` = Linux programs only; the Store section is gone (it is part of Discover) · `package-file` = install from a file |
| D52 `window` | settings area + Windows programs | `workspaces` and `dock` = the two settings areas · `windows` = component |
| D53 `globe` | Ultar Browser + Firefox | `browser` · `firefox` |
| D54 `chev` | back/forward + select arrow (rotated) | `back`, `forward` (mirrored by direction) · `chevron-down` = select, own drawing, no rotation |
| D55 `bell` | notifications + do not disturb | `bell` · `bell-off` (crossed) |
| D56 `lock` | locked + secure connection | `lock` · `secure` (lock with check) |
| D57 `trash` | delete + place Trash | `trash` = delete (action) · `bin` = place Trash (bar, dock, Files) |
| D58 `download`, `music`, `image`, `usb` | places and actions | `download` = action · `place-downloads`, `place-music`, `place-pictures` = places · `media` = component · `kind-image` = file kind · `usb` = removable drive (one meaning: the drive, wherever it is shown) |
| section 4 itself: moon = night light **and** dark | two meanings | `moon` = night light · `contrast` = dark theme |
| section 4 itself: person = account, cloud = Ultar account | overlap | `user` = account/person (sign-in, online accounts) · `cloud` = Ultar account and its services · `users` = users of this device |

## Decisions on mirroring (R10–R15)

- `back`/`forward`: mirrored; in Arabic "back" points right.
- `volume`: mirrored (waves point in the direction the slider grows).
- `kind-text`, `kind-sheet`, `place-documents`, `spark`, `message`, `copy`, `backspace`, `battery`, `cell`, call arrows, `language`, `backup`, `reload`, `sharing`, `users`: mirrored (they have a reading direction).
- Display-mode pictograms: physical picture of two screens, **never** mirrored; the arrow of round 1 is gone (extend = two outlines joined by a line).
- Media transport, clock-like and symmetric icons, brand mark: never mirrored.

## Table

### Navigation

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `back` | back (towards the start side) | yes | Account, CalendarSheet, CompactDisplay, CompactMeshSend, CompactStoreApp, DesktopBottom, DesktopTop, Main, MeshDevice, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `forward` | forward / open (towards the end side) | yes | CalendarSheet, CompactDisplay, CompactQuick, CompactSettings, DesktopBottom, DesktopTop, Main, Menus, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsMesh, SettingsMeshLight, States, StatesLight, Toasts, WindowMenu |
| `chevron-down` | opens a list of choices (select) | no | AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, CompactDisplay, InstallerDisk, InstallerDrivers, Menus, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, States, StatesLight |
| `home` | home folder | no | AppGrid, DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `grid` | all apps | no | AppGrid, CalendarSheet, CompactHome, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Toasts, WindowMenu |
| `search` | search | no | Account, AppGrid, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CalendarSheet, CompactApps, CompactHome, CompactSettings, CompactStore, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, Overview, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store, SurfaceStates, Toasts, WindowMenu |
| `more` | more actions for this element | no | CompactStore, PhoneDial |

### Window

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `min` | minimise window | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, DesktopBottom, DesktopTop, Main, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, PhoneDial, PhoneInCall, PhoneIncoming, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store, Toasts, WindowMenu |
| `max` | maximise window | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, DesktopBottom, DesktopTop, Main, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, PhoneDial, PhoneInCall, PhoneIncoming, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store, Toasts, WindowMenu |
| `close` | close window or dialog | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, Bricks, CalendarSheet, CompactQuick, DesktopBottom, DesktopTop, Main, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, MeshStates, Overview, PhoneDial, PhoneInCall, PhoneIncoming, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store, Toasts, WindowMenu |

### Actions

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `plus` | new / add | no | DesktopBottom, DesktopTop, Main, Menus, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, MeshStates, Overview, SettingsMesh, SettingsMeshLight, Toasts, WindowMenu |
| `trash` | delete (action) | no | Account, Menus, MeshDevice |
| `copy` | copy | yes | Account, Bricks, Menus, MeshPairJoin, MeshPairShow, PhoneDial, PhoneInCall, PhoneIncoming, SettingsMesh, SettingsMeshLight |
| `download` | download (action, download list) | no | DesktopBottom, InstallerDrivers, Menus, MeshStates, SettingsDrivers |
| `reload` | reload | yes | DesktopBottom |
| `eject` | eject a removable drive | no | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `backspace` | delete the last digit | yes | PhoneDial |

### State

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `check` | done / selected | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, Bricks, CompactMeshIncoming, CompactMeshSend, CompactStore, CompactStoreApp, DesktopBottom, HelperSheet, Installer, InstallerDisk, InstallerDrivers, InstallerSummary, Login, Menus, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, MeshStates, Overview, PhoneDial, Projection, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, States, StatesLight, Store, SurfaceStates, Toasts, WindowMenu |
| `info` | hint | no | AppGrid, AssistantCloud, AssistantCloudKey, AssistantCloudLight, Bricks, CompactApps, CompactDisplay, CompactStoreApp, Installer, InstallerDisk, Menus, States, StatesLight, Store, SurfaceStates, Toasts |
| `warning` | warning | no | AssistantDid, HelperConfirm, InstallerDrivers, MeshStates, SettingsDrivers, SurfaceStates, Toasts |
| `error` | error | no | Account, AssistantCloudKey, InstallerDisk, InstallerDrivers, InstallerSummary, MeshPairJoin, MeshStates, SettingsDrivers, States, StatesLight, SurfaceStates |
| `lock` | locked / lock the screen | no | AssistantCloud, AssistantCloudKey, AssistantCloudLight, CompactDisplay, CompactLock, CompactMeshIncoming, InstallerDrivers, Lock, MeshIncoming, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, States, StatesLight |
| `secure` | encrypted connection or call | no | CompactMeshIncoming, MeshDevice, MeshIncoming, PhoneInCall, PhoneIncoming |
| `shield` | security | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactSettings, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `eye` | show (password visible) | no | Account, InstallerDisk, Login |
| `ring` | in progress (progress ring) | no | MeshStates, States, StatesLight, SurfaceStates |
| `block` | ad and tracker blocking | no | AssistantDid, DesktopBottom, HelperConfirm |

### Connection

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `wifi` | Wi-Fi (strength) | no | Account, AppGrid, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CalendarSheet, CompactApps, CompactDisplay, CompactHome, CompactLock, CompactMeshIncoming, CompactMeshSend, CompactQuick, CompactSettings, CompactStore, CompactStoreApp, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, InstallerDrivers, Lock, Main, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, Overview, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, States, StatesLight, Toasts, WindowMenu |
| `offline` | no connection (offline) | no | Account, MeshPairJoin, MeshPairShow, MeshStates, SettingsMesh, SettingsMeshLight, SurfaceStates |
| `cable` | wired network | no | InstallerDrivers, QuickSettings, SettingsDrivers |
| `cell` | mobile network (signal bars) | yes | CompactApps, CompactDisplay, CompactHome, CompactLock, CompactMeshIncoming, CompactMeshSend, CompactQuick, CompactSettings, CompactStore, CompactStoreApp, PhoneDial, PhoneInCall |
| `plane` | airplane mode | no | CompactQuick, QuickSettings |
| `bluetooth` | Bluetooth | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactQuick, CompactSettings, InstallerDrivers, MeshDevice, MeshPairJoin, MeshPairShow, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `vpn` | VPN (shield with key) | no | QuickSettings |
| `mesh` | Mesh (linked devices) | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactMeshSend, Installer, MeshDevice, MeshPairJoin, MeshPairShow, MeshSend, MeshStates, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store |
| `cloud` | Ultar account / cloud | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, PhoneDial, PhoneIncoming |
| `network` | network (settings area) | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `sharing` | sharing services (settings area) | yes | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |

### Device

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `volume` | sound / volume | yes | Account, AppGrid, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CalendarSheet, CompactQuick, CompactSettings, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, InstallerDrivers, Main, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, Overview, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Toasts, WindowMenu |
| `speaker` | loudspeaker / output device | no | CompactQuick, PhoneInCall, QuickSettings |
| `mic` | microphone | no | PhoneInCall |
| `sun` | brightness | no | CompactDisplay, CompactQuick, QuickSettings |
| `moon` | night light | no | CompactQuick, QuickSettings |
| `contrast` | dark theme | no | QuickSettings |
| `battery` | power / battery | yes | Account, AppGrid, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CalendarSheet, CompactApps, CompactDisplay, CompactHome, CompactLock, CompactMeshIncoming, CompactMeshSend, CompactQuick, CompactSettings, CompactStore, CompactStoreApp, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Lock, Main, MeshDevice, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, Overview, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Toasts, WindowMenu |
| `monitor` | display | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactSettings, InstallerDrivers, MeshDevice, MeshPairJoin, MeshPairShow, MeshSend, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `keyboard` | keyboard | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `mouse` | mouse and touchpad | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, InstallerDrivers, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `printer` | printing | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `chip` | drivers and hardware | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, HelperConfirm, HelperSheet, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `video` | camera / video on | no | InstallerDrivers, PhoneDial, PhoneInCall, SettingsDrivers |
| `camera-switch` | switch camera | no | PhoneInCall |
| `screen-share` | share the screen | no | PhoneInCall |
| `usb` | removable drive (USB) | no | AppGrid, CalendarSheet, DesktopTop, HelperConfirm, HelperSheet, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Store, SurfaceStates, Toasts, WindowMenu |
| `disk` | internal disk / storage | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `device` | this device / system information | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactMeshSend, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |

### Phone

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `phone` | phone / voice call | no | Account, AppGrid, CompactApps, CompactHome, CompactLock, CompactQuick, Lock, MeshDevice, MeshPairJoin, MeshPairShow, MeshSend, PhoneDial, PhoneIncoming, SettingsMesh, SettingsMeshLight, Toasts |
| `hangup` | end or decline a call | no | PhoneInCall, PhoneIncoming |
| `keypad` | dial pad | no | PhoneInCall |
| `pause` | hold the call | no | PhoneInCall |
| `message` | message | yes | PhoneIncoming |
| `call-in` | incoming call (list) | yes | PhoneDial |
| `call-out` | outgoing call (list) | yes | PhoneDial |
| `call-missed` | missed call (list) | yes | PhoneDial |
| `qr` | QR code | no | Account |

### System

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `gear` | Settings (only that) | no | AppGrid, AssistantReach, CalendarSheet, CompactApps, CompactHome, CompactQuick, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, Menus, MeshIncoming, MeshSend, Overview, PhoneDial, QuickSettings, States, StatesLight, Toasts, WindowMenu |
| `power` | power menu | no | AssistantReach, CompactLock, CompactQuick, HelperConfirm, Lock, Login, QuickSettings |
| `user` | account / person | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, Login, MeshDevice, MeshPairJoin, MeshPairShow, PhoneDial, PhoneInCall, PhoneIncoming, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store |
| `users` | users of this device (settings area) | yes | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `bell` | notifications | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactSettings, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `bell-off` | do not disturb | no | CompactQuick, QuickSettings |
| `clock` | time | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, MeshStates, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `bag` | Ultar Store | no | AppGrid, CalendarSheet, CompactApps, CompactHome, CompactLock, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Lock, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Toasts, WindowMenu |
| `folder` | Files (app) | no | AppGrid, CalendarSheet, CompactApps, CompactHome, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, Menus, MeshIncoming, MeshPairJoin, MeshPairShow, MeshSend, Overview, QuickSettings, SettingsMesh, SettingsMeshLight, Toasts, WindowMenu |
| `access` | accessibility | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, Login, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `spark` | Assistant | yes | Account, AppGrid, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactApps, CompactHome, CompactStore, HelperConfirm, HelperSheet, Installer, MeshDevice, MeshPairJoin, MeshPairShow, QuickSettings, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store, SurfaceStates |
| `update` | updates | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CalendarSheet, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight, Store |
| `shot` | screenshot | no | AssistantReach, QuickSettings |
| `palette` | appearance | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactSettings, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `colour` | colour management | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `dock` | desktop and dock (settings area) | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `workspaces` | windows and workspaces (settings area) | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `apps` | apps (settings area) | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactSettings, HelperSheet, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `language` | region and language | yes | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `backup` | backup | yes | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `cells` | cells and containers | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |
| `sos` | emergency | no | Account, AssistantCloud, AssistantCloudKey, AssistantCloudLight, AssistantDid, AssistantReach, CompactLock, Lock, MeshDevice, MeshPairJoin, MeshPairShow, SettingsDisplay, SettingsDisplayLight, SettingsDrivers, SettingsMesh, SettingsMeshLight |

### Media transport

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `play` | play | no | CompactLock, Lock |
| `prev` | previous track | no | CompactLock, Lock |
| `next` | next track | no | CompactLock, Lock |

### Store

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `compass` | Discover (Store) | no | Store |
| `installed` | installed (Store) | no | Store |
| `package-file` | install from a file (Store) | no | Store |

### App family

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `browser` | Ultar Browser (app) | no | AppGrid, CalendarSheet, CompactApps, CompactHome, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Toasts, WindowMenu |
| `firefox` | Firefox (fallback browser component) | no | AppGrid, CompactApps, CompactStore, Installer, Store |
| `terminal` | Terminal (app) | no | AppGrid, CalendarSheet, CompactApps, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Toasts, WindowMenu |
| `editor` | Text editor (app) | no | AppGrid, CalendarSheet, CompactApps, CompactHome, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Toasts, WindowMenu |

### Components

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `office` | component Office tools | no | CompactStore, CompactStoreApp, Installer, Store, SurfaceStates |
| `code` | component Coder | no | CompactStore, Installer, Store, SurfaceStates |
| `media` | component Media | no | CompactStore, Installer, Store |
| `mail` | component Communication | no | CompactStore, Installer, Store |
| `package` | component Linux programs | no | Installer, Store |
| `windows` | component Windows programs | no | Installer, Store |
| `android` | component Android apps | no | Installer, Store |
| `server` | component Containers and server | no | CompactMeshSend, Installer, MeshPairJoin, MeshPairShow, MeshSend, SettingsMesh, SettingsMeshLight, Store |
| `remote` | component Remote access | no | Installer, Store |

### Places in Files

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `place-documents` | place: Documents | yes | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `place-downloads` | place: Downloads | no | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `place-pictures` | place: Pictures | no | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `place-music` | place: Music | no | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `bin` | place: Trash | no | AppGrid, CalendarSheet, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Toasts, WindowMenu |

### File kinds

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `kind-folder` | file kind: folder | no | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `kind-text` | file kind: text document | yes | CompactMeshIncoming, DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `kind-sheet` | file kind: spreadsheet | yes | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |
| `kind-image` | file kind: image | no | DesktopTop, Main, MeshIncoming, MeshSend, Toasts, WindowMenu |

### Brand

| Icon | Meaning | Mirrored in RTL | Used on |
|---|---|---|---|
| `mark` | brand mark = Overview button (two open arcs, stroke 1.5, colour accent_text; path `M12 3a9 9 0 1 0 9 9` + `M12 8a4 4 0 1 0 4 4`). Drawn by `mark()` in `gen.py`; ultar-ui gets it as `IconId::Mark` ("mark", not mirrored) | no | AppGrid, CalendarSheet, DesktopBottom, DesktopTop, HelperConfirm, HelperSheet, Installer, InstallerDisk, InstallerDrivers, InstallerSummary, Login, Main, MeshIncoming, MeshSend, Overview, QuickSettings, Toasts, WindowMenu |

## Named in section 4, not needed on these boards (keep in the table, not drawn yet)

main menu (three lines), restore (two squares), pen, clipboard, scissors, share/export, import, undo, unlock, eye crossed, microphone crossed, speaker muted, video crossed, calendar sheet, star, pin, cloud variants.

## Open

- App icons are monochrome here: the coloured app family of section 4 needs colour tokens per theme (round-1 finding D40/A1). No colour outside `tokens.toml` is used.
- File and app icons larger than 24 need a size token (`icon_large`); the boards put a 24 icon in a 48 tile instead.
