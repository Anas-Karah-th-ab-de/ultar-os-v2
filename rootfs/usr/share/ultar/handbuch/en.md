# Ultar OS – Handbook

Status: 2026-12-25 · written against the code and the test of all apps of 2026-12-10; PDF, terminal, phone, camera and phone shell as of app wave 3

This handbook explains how to use Ultar OS and what to do when something does not work. The helper knows it: ask in your own words, and it answers from the matching section and names it. Paragraphs that start with "Planned:" describe what is planned and not built yet. Every section has a fixed id (for example `fix-sound`) that is the same in every language.

## about · What is Ultar OS?
<!-- such: ultar, operating system, system, version, what is, about -->

Ultar OS is an operating system of its own, with its own kernel, for PCs and phones. Every app runs sealed off in a cell of its own, apps and updates are signed, and a built-in helper does tasks when you ask. The interface speaks Arabic, German and English.

Settings › About shows which version runs on your device. New versions arrive as signed updates.

Where this handbook names a limit, it means it: better to know what is still missing than to look for it in vain.

## help · Getting help
<!-- such: help, question, support, guide, handbook, manual, how to, solve a problem -->

Press Super+H and type your question, for example "Why is there no sound?". The helper answers from this handbook and names the section. For network, sound, Bluetooth and displays, Settings also has "Solve a problem": it checks the usual causes step by step.

Other ways to the helper: the search (Super+S) with "Ask the helper", or the "Assistant" tile in the quick settings. Without a language model the helper understands fixed commands and answers questions with the short text of the matching section.

To read it there is the app “Handbook”: the sections by group and a search on one side, the text in Arabic, English or German on the other. “Ask the assistant about this” opens the helper’s sheet with a question about the section in the field – it is sent only when you press Enter.

## install · Installing Ultar OS
<!-- such: install, installation, installer, set up, usb stick, medium, partition, hard disk, reinstall, encryption -->

Start the computer from the installation medium and follow the steps: language, accessibility, keyboard, network, try or install, kind of installation, hardware and drivers, components, extras, disk and encryption, account, time zone, summary. Nothing is written to the disk before you confirm in the summary.

1. "Try Ultar OS" starts the system without any change; "Install Ultar OS" goes on.
2. Kind: "Desktop" or "Server without interface" (with web administration).
3. Under "Hardware and drivers" the drivers of the medium are tested on your device. If one is missing, you can still go on.
4. Components (office apps, developer, media …) can be added or removed later in the Ultar Store.
5. Disk: "Use the whole disk" erases everything on it. "Beside the existing system" leaves other systems as they are. "Manual" lets you set EFI, slot A, slot B and data yourself. If Ultar OS is on the disk already, "Repair Ultar OS" comes first: it writes only the system anew, your data stays.
6. Encryption: your data is always encrypted. If the computer has a device chip (TPM), you choose a PIN of 6 to 16 characters; the key then lies in the chip and is handed only to this device with an unchanged Ultar start. The installer also shows a recovery key of 48 digits: write it down and keep it apart from the device. Without a device chip, or if you prefer, a passphrase is used.
7. Account: user name of small Latin letters, digits and "-"; the password needs at least 8 characters.
8. In the summary tick the erase line, then "Install". Do not switch the device off meanwhile.
9. At the end remove the medium and choose "Restart". If the helper's model comes from the medium, plug it in once more after the start: the model sets itself up.

A network is not needed. The Ultar Store shows the components you chose after the first start with the badge "Chosen"; "Install…" opens their page, where you install them with their permissions. "No package yet" means that this source does not have them so far.

## first-start · First start, unlocking and signing in
<!-- such: first start, sign in, log in, login, passphrase, unlock, lock screen, enter password, boot, start up -->

At the first start the system takes over everything you chose at the installation: language, keyboard, time zone, accessibility and device name. Then you sign in with your account.

Before anything else the system asks for the PIN of the device chip or for the passphrase. After several wrong PINs the chip blocks further tries for a while. If the start changed (firmware update, another boot medium started first), the system asks once for the recovery key and then for a new PIN. What you type is tried in every keyboard layout (Arabic, English, German), so you need not mind the layout. If Caps Lock is on, the screen warns you.

A wrong password on the lock screen is refused; after a short wait the same screen takes the right one. While locked, no input reaches an app.

## power · Lock, sign out, restart and power off
<!-- such: lock, power off, shut down, shutdown, restart, reboot, sign out, log out, sleep, suspend, energy, power button, switch user -->

Open the quick settings (click the battery or status area in the bar) and choose "Power options": there you find Suspend, Restart, Power off, Sign out and Switch user. "Lock" is a tile of its own.

The helper can lock, suspend, restart or power off, but asks in the system window first for everything except locking.

You choose the power mode (Power saver, Balanced, Performance) in the quick settings or under Settings › Power; there you also set when the screen turns off.

## people · Several people on one device
<!-- such: user, users, switch user, person, people, family, second account, another account, share the device, add user, remove user, children -->

One person is signed in at a time, and everybody has their own: files, app data, settings, notifications, contacts, appointments and what they allowed apps to do. The others see nothing of it, not even an administrator. Installed apps, Wi-Fi, printers and the mesh are shared.

Adding: Settings › Users › "Add user"; an administrator confirms it.

Switching: quick settings › "Power options" › "Switch user" or "Sign out". The system names the open apps and closes them; an app with unsaved work asks first. Then the sign-in screen shows every account. On the phone "Sign out" stands under "Power" as soon as there is a second account. There, apps with unsaved work come to the front one after the other and ask, also before a restart and before switching off; at the top you can choose "Stay" or "Sign out anyway".

Locking is something else: your apps stay open, and only you can unlock. Others sign in after you have signed out.

Removing: Settings › Users › "Remove". You choose whether the files stay – the administrator then has them under Documents › "Files of …" – or are deleted. App data, settings, contacts and appointments of the account always go with it.

Known limit: the device is encrypted as a whole, not each person separately.

## desktop · The desktop at a glance
<!-- such: desktop, interface, bar, taskbar, start menu, start surface, dock, icons, all apps, overview -->

At the bottom (or at the top, as you set it) is the bar with pinned apps, the status area (opens the quick settings) and the clock (opens calendar and notifications). The Super key opens the start surface with search, pinned apps and "All apps".

- You start an app from the start surface, from "All apps" (Super+A), through the search or with a click on its tile in the bar. A middle click on a tile opens a new window.
- Super+Tab shows the overview of all windows.
- Super+D shows the desktop and back.
- Look of the bar, icons on the desktop and dock size are under Settings › Desktop and dock.
- You set a background picture of your own in the app "Pictures": "More" › "As background".

In Arabic the whole interface runs from right to left.

## shortcuts · Keyboard shortcuts
<!-- such: shortcuts, keyboard, shortcut, hotkey, super key, windows key, key combination, screenshot, screen shot -->

The most important ones: Super opens the start surface, Super+S searches, Super+Tab shows all windows, Super+H calls the helper, and Print takes a screenshot into the Pictures folder. Super is the Windows key; all shortcuts are in the list.

- Super: start surface · Super+A: all apps · Super+S or Super+R: search
- Super+Tab: overview · Alt+Tab: switch between windows
- Super+D: show desktop · Super+M: minimise all windows · Super+Shift+M: bring them back
- Super+arrow key: put a window at an edge or in a corner · Alt+F4: close a window
- Super+1 to 9: app 1 to 9 of the bar
- Super+I: Settings · Super+E: Files
- Super+N: calendar and notifications · Super+X: quick menu
- Super+P: display mode (press several times, Enter confirms, Esc cancels)
- Super+K: continue on another device
- Print or Super+Shift+S: screenshot (whole screen, saved in the Pictures folder)
- Super+H: helper · Super+Shift+H: the helper explains the screen · Super+Shift+P: incognito of the helper
- Super+V: clipboard history · Alt+Space: menu of the window
- Super+Space: switch the input language
- Esc: closes what is open

None of them works while the screen is locked.

> Planned: screenshots of a part of the screen.

## windows · Using windows
<!-- such: window, maximise, maximize, minimise, minimize, close, move, snap, title bar, full screen, window gone, finger, touch screen, touch, scroll -->

Every window has a title bar at the top with minimise, maximise and close. A double click on the title bar maximises or restores. Alt+F4 closes the window; if the app has unsaved changes, it asks first.

Drag a window to the edge of the screen and it settles there (half or in a corner); Super+arrow key does the same. You bring a minimised window back with Alt+Tab, through the overview (Super+Tab) or with Super+Shift+M. Snapping at the edge can be switched off under Settings › Windows and workspaces.

A right click on the title bar or Alt+Space opens the menu of the window. “Move” and “Resize” work with the arrow keys there (Enter confirms, Esc puts the window back where it was). “Always on top” keeps the window above the others. The menu also puts it on another workspace, on all of them, or on another display.

With a finger, on a phone or a touch screen: a tap is a click, and the content goes with the finger. You mark text by resting the finger for a moment and then dragging; on a web page a resting finger opens the menu.

## quick-settings · Quick settings, notifications and calendar
<!-- such: quick settings, tiles, notifications, do not disturb, calendar, appointments, events, clock, date -->

A click on the status area of the bar opens the quick settings: tiles for Wi-Fi, wired network, Bluetooth, airplane mode, VPN, mesh, night light, dark style, do not disturb, screenshot, lock, assistant and accessibility, plus sliders for volume and brightness. The arrow of a tile opens its list (Wi-Fi networks, Bluetooth devices, sound output).

A click on the clock (or Super+N) shows calendar and notifications. There you switch "Do not disturb", clear single or all notifications (with undo) and see the events of a day. Banners stay while the pointer rests on them; Esc closes the newest. A click on an event opens it in the Calendar app; there you create new ones too.

## search · Search, calculator and characters
<!-- such: search, find, calculator, calculate, emoji, character, symbol, command -->

Super+S (or just typing in the start surface) searches apps, pages of Settings, commands and apps in the Store catalogue. Results are grouped by kind; Arabic is searched tolerantly (with or without hamza and vowel marks).

- Calculate: type an expression like "12*7+3", also with Arabic digits; the result is shown in both digit forms.
- Characters: type the name of an emoji or symbol (Arabic or English) and insert it into the field.
- "Ask the helper": sends the search text to the helper.

Which sources the search uses is set under Settings › Search.

> Planned: finding files in the search (its switch in Settings has no effect yet) and copying the calculator's result. Today you find files with the search in the Files app.

## clipboard · Copy and paste
<!-- such: copy, paste, cut, clipboard, ctrl c, ctrl v, copy paste -->

Ctrl+C copies, Ctrl+X cuts, Ctrl+V pastes – also from one app into another. The clipboard runs through the system.

With the mesh, paired devices share the clipboard (text and pictures up to 4 MiB) when you allowed that for the device. Content marked as confidential (for example passwords) never goes across.

Super+V shows what you copied last: texts and pictures, those from paired devices too. A click or Enter pastes the entry where you are typing. The pin keeps an entry at the top, the bin deletes it, “Clear” deletes everything that is not pinned. What a password manager copies as confidential never gets into the history. It goes when you sign out; pinned texts stay. You switch it off under Settings › Privacy and security, which also deletes it.

## print · Printing
<!-- such: print, printing, printer, add printer, set up printer, both sides, duplex, black and white, copies, choose pages, network printer, ipp -->

Print with Ctrl+P or the "Print" button in the PDF reader, the word processor, the spreadsheet and the text editor, in Pictures under "More". What you see is printed, also without saving first.

1. Choose the printer. If there is none yet, Ultar OS looks for printers on the home network; tap one it found or enter the address of the printer (for example 192.168.1.20). The system asks you before a printer is added.
2. Set copies, pages (all, this page, or a selection such as 1-3, 5), both sides and colour. What the printer cannot do is greyed out with the reason.
3. "Print", then confirm in the system window. Without your yes nothing goes to the printer.

The way to the printer is encrypted when the printer can do that; if it cannot, the dialog says "Not encrypted". If a printer suddenly identifies itself differently than before, the system asks: after a reset or a replacement that is normal, otherwise cancel.

Known limits: only network printers with IPP (nearly all of the last years), no USB; tested with a rebuilt printer, not yet with a real one.

## mobile · Ultar on the phone
<!-- such: phone interface, smartphone, home screen, swipe, dock, recents, recent apps, mobile, arrange apps, move apps, drag, folder, long press, all apps, favourites -->

On the phone Ultar shows a status bar, a home screen with pages and a dock. Swipe down from the top for quick settings and notifications. A tap starts an app; "Recents" shows open apps to switch to or close. While you type in the search, matching apps appear.

All apps of the system are there with names in your language. System dialogs (permissions, mesh requests) appear as a window of their own to accept or decline.

How you arrange your apps:

- "All apps" (the button beside the page dots) lists every app by name, also those in folders and favourites.
- A long press on an app opens its menu: Open, Add to favourites, Move earlier, Move later, New folder, put into a folder, Take out of the folder.
- Drag: press an app and drag it onto another (it takes that place), onto a folder (it goes in) or into the favourites row.
- A tap opens a folder; you change its name at the top of the open folder.
- Your arrangement is kept, also after a restart.

You open the helper with its figure, with the button beside the search or with the app "Assistant". Its page shows your conversation with every step; "Stop" ends what is running.

## accessibility · Accessibility
<!-- such: accessibility, large text, contrast, screen reader, read aloud, magnifier, zoom, on-screen keyboard, vision, hearing -->

Large text and the screen reader can already be switched on during the installation. After that everything is under Settings › Accessibility; the "Accessibility" tile in the quick settings switches the most important ones.

There you find: high contrast, reduced motion, magnification, colour filters, mono audio, a visual alert instead of sound, on-screen keyboard, large pointer, double-click time, sticky keys, slow keys, bounce keys and mouse keys.

Known limit: how well the screen reader and the on-screen keyboard work in every app has not been fully tested yet.

## app-settings · Settings
<!-- such: settings, control panel, options, configuration, preferences, what changed, undo -->

Settings (Super+I) has a start page and 36 areas in six groups: Connections, Device, Personalisation, Apps and accounts, Security and protection, System. A field at the top searches all pages. Every change takes effect at once and is stored.

- "What changed?" lists your recent changes; each one can be taken back.
- "Solve a problem" exists for Wi-Fi, network, sound, Bluetooth and displays.
- What a page cannot do right now because a service is not running, it says with the reason instead of silently doing nothing.

Settings the system does not put into effect yet are not shown.

## app-files · Files
<!-- such: files, explorer, folder, file, trash, copy, move, rename, delete, zip, archive, extract, unzip, usb stick, text from picture, scan text, text recognition -->

The Files app (Super+E) shows your places (Documents, Pictures, Downloads …), drives and the trash.

- Open: double click; the file opens in the app set as default under Settings › Apps.
- Copy, cut, paste, drag and drop; if a name is taken, Files asks. Undo is in the notice afterwards.
- Rename with F2 or in the context menu; new folder through the menu.
- Delete moves to the trash; there restore, delete for good or empty the trash (asks first).
- Search (Ctrl+F) by name and content, Arabic tolerantly too. A click on a column header sorts.
- Archives (zip, tar, 7z): extract, pack, view the content, also with a password. Extracted and copied files keep their date.
- Open and eject drives.
- Right click › "Send to device ▸" sends a file to a paired device.
- Right click on a picture › "Scan text" reads the text in it on this device. A tap copies one line, "Copy all" all of them, "Copy as table" rows and columns for a sheet.

Full disk, missing permissions and taken names are told in plain words.

> Planned: sending several files or folders to a device at once.

## app-store · Ultar Store
<!-- such: store, app store, install apps, download app, remove app, delete app, uninstall, update app, catalogue, catalog, offline -->

In the Ultar Store you find, install, update and remove apps. Areas: Discover, Categories, Installed, Updates, Install from a file, Offline sources, Account.

- An app page shows its permissions in plain words; only "Install" installs, with progress and "Cancel".
- If an installation is already running, a second one waits, with the reason, until the first is done.
- Update one or all; automatically only when you allow it under Settings › Updates and the device has nothing to do.
- Remove asks: "Remove, keep the data" or "Remove and delete the data".
- The helper finds apps in the catalogue too ("Is there an app for tables?") and opens their page; installing is your step there.
- Without internet the Store works from offline sources (USB stick or folder with a signed catalogue).
- If the space is not enough, the Store proposes what can be freed (trash, temporary files, old updates, leftovers); your files stay.

Every app and every catalogue is signed; what does not match or is revoked is refused. An Ultar account is only needed for paid apps.

> Planned: history of app updates and rolling back to an earlier version.

## app-browser · Browser
<!-- such: browser, internet, web page, website, surf, tab, tabs, private, incognito browser, download, search engine, history, bookmarks -->

Type an address or a search term into the address field. Back, Forward, Reload and Stop are in the bar. In a narrow window and on a phone only Back is there; everything else is in the menu beside it (three dots). Ctrl+T opens a tab, Ctrl+W closes it, Ctrl+Tab switches; a middle click closes a tab. When not all tabs have room, the arrow beside them shows the whole list.

- Private mode: nothing is kept in the history; permissions you grant last only until closing.
- The shield icon shows the protection and permissions of the page. If a page wants camera, microphone or location, the system asks in its own window.
- Downloads: list with progress, Open, Show in folder, Cancel and Clear.
- Bookmarks and history are in the library (Ctrl+Shift+O, Ctrl+H): search, rename, delete.
- If you want, it keeps passwords in a vault (KeePass file) and fills them in only on encrypted pages they belong to.
- You choose the search engine in the browser's settings; you clear the history there too.
- It opens routers and other devices in your home network only after you choose "Open in home network" and agree in the system window. Pages from the internet cannot reach them even then.

Without a network the browser shows an error page with the reason. If a page cannot prove who it is, the browser does not open it and says why: its ID (certificate) has expired, belongs to another name, or nobody vouches for it. There is no way past that, on purpose. If only the clock of the device is wrong, it says so.

## app-phone · Phone
<!-- such: phone, call, calling, dial, contacts, call history, missed, block number, unblock, ringtone, vibration, vibrate, do not disturb, imei, sim, mobile network, emergency call -->

The Phone app dials, takes calls and manages contacts. You choose the way: through the Ultar number (needs an Ultar account) or through the mobile network (needs modem and SIM).

- Dial with digits (Arabic ones too); a video call is possible.
- In a call: mute, speaker, hold, keypad (tones), video, switch camera, share screen. A second call can be answered while the first is held or ended.
- Declining also works with a short message.
- Contacts: create, search, edit, delete (asks first).
- Call history: all or missed, call back, save as contact, block a number, delete entries.
- *#06# shows the device identity (IMEI) without a call.

The gear opens the phone settings; every change takes effect at once:

- Ringtone: Classic, Soft, Digital or Silent. Choosing one and "Play sample" let you hear it briefly.
- Ring during Do not disturb: Nobody, Repeat callers (the same number within 15 minutes) or All calls. A call is always shown.
- "Also ring on my other devices" (your devices in the mesh).
- "Vibrate when ringing" – only on devices with a vibration motor; turning it on vibrates once briefly.
- Blocked numbers: "Unblock" lifts a block; the field "Number to block" blocks one more.
- "App permissions and notifications" leads to Settings › Apps.

Without modem, SIM or network and in airplane mode the app says what is missing; emergency calls stay possible where the network allows them.

## app-doc · Word processor
<!-- such: word processor, word, docx, document, write a document, write text, format, insert table, insert picture, export pdf, odt -->

The word processor writes and formats documents: bold, italic, underlined, struck through, size, colour, headings, lists, alignment and spacing; plus tables and pictures. Arabic runs from right to left per paragraph.

- Open (Ctrl+O): .docx, .txt and .md. An .odt file is refused with the reason.
- Save as .docx (Ctrl+S); export as PDF (Arabic and pictures too); print with Ctrl+P.
- Find and replace (finds Arabic without vowel marks too); undo takes a replace back in one step.
- Spelling with F7: goes once through the whole document, tables too, with suggestions; "Ignore" skips the word everywhere, the formatting stays.
- Saving runs in the background, "Saving" is shown below meanwhile; on a slow drive the window closes only after that.
- Closing or "New" with unsaved changes asks first. After a crash the app offers the automatically saved version.

- If another program changed the file meanwhile, "Save" asks what should count: overwrite, save a copy, or cancel.

Word files: some things this app cannot keep, such as headers and footers, comments, footnotes, charts or fonts. If a file holds any, the app names them when it opens. As long as you do not save, the file stays as it is; before the first save the app puts the original beside it as "….original.docx".

Known limit: elaborately designed documents may look different than in Word.

## app-sheet · Spreadsheet
<!-- such: spreadsheet, excel, xlsx, csv, table, formula, calculate table, sort, sheet, cell -->

The spreadsheet opens .xlsx and .csv (UTF-8 and Windows-1256, the separator is recognised) and saves back into the same format. Formulas calculate with references to other sheets, error values and detection of circular references.

- Enter and Tab go to the next cell; copy, paste, fill, insert or delete rows and columns, sort (Arabic by the alphabet), add sheets.
- Find and replace across all sheets.
- Spelling with F7 across all sheets; formulas and numbers are left out.
- Saving runs in the background, "Saving" is shown below meanwhile.
- An Arabic sheet runs from right to left, the arrow keys follow.
- Formulas know whole columns and rows (A:A, 2:4); array formulas, table columns and named areas from Excel go on calculating.
- Unsaved changes survive a crash and are offered again. If another program changed the file meanwhile, "Save" asks first.

Excel files: if a file holds charts, pictures, comments, merged cells or anything else this app cannot keep, it says when opening what would be lost and what stays; "What gets lost" in the bar shows it again at any time. As long as you do not save, the file stays as it is. Before the first save the app puts the original beside it as "….original.xlsx"; an .xlsm always becomes a new file.

Known limit: not every function of Excel is there; an unknown one shows #NAME?, and the formula itself is kept on saving.

## app-pdf · PDF reader
<!-- such: pdf, read pdf, open pdf, zoom, rotate, search pdf, copy text, pdf password, print, printer, add printer, highlight, annotate, note, sign, signature, sign digitally, digital signature, fill in form, move annotation, move signature, larger, smaller, signature field, night mode, dark, read text, scanned pdf, searchable, black out, redact -->

The PDF reader opens PDFs from Files, with Ctrl+O, from the "Recent" list or through the system picker. Turn pages with the page field, keys, mouse wheel, swiping, thumbnails and outline. Zoom 50–400 %, fit, rotate and pinch. With "Edit" you highlight text, write notes, sign, sign digitally and fill in forms. Ctrl+P prints.

- Search (Ctrl+F) in Latin and Arabic script, with or without vowel marks, with "n of m".
- Copy text: "Text" in the bar, drag over the words, then "Copy" (or Ctrl+C). "Copy as table" keeps rows and columns.
- Scanned pages: "Text" › "Read text" reads them on this device. After that the document can be searched and its words selected; "Save" keeps the text invisibly in the file.
- A protected PDF asks for the password; damaged or missing files name the reason.
- Print with Ctrl+P: see "Printing".

Editing (the "Edit" button in the bar):

- Highlight: select text, then "Highlight"; it gets a yellow background.
- Black out: "Black out", tap words or drag over an area, "Black out" once more and confirm. The content is then removed from the document, not just covered, from its earlier versions as well. Links, notes and form fields on these pages go with it, and on scanned pages the text that was read; "Read text" reads them again afterwards. Until you save, Ctrl+Z brings it back; after that nothing does.
- Note: "Note", then tap the place and write the text. A tap on a note shows it.
- Sign: "Sign", draw on the page with the mouse or a finger, then "Done" (or "Discard").
- Move: click a drawing, note or stamp and drag it; its corners make it larger or smaller. On a phone tap it first, then drag. With the keyboard: "Next element", then the arrow keys (with Shift in small steps), + and −, Delete removes it, Escape lets go.
- Forms: tap a text field, a check box, an option button or a list.
- "Sign digitally", then confirm in the system window: a signature with your own key over the whole file. If the document has a signature field, tap it and enter the name it should show.
- Ctrl+Z takes the last change back, Ctrl+S saves. If another program changed the file meanwhile, the reader saves a copy beside it. A PDF from the system picker is saved under a new name.
- A "•" before the title shows unsaved changes; when you close, the reader asks (Save, Don't save, Cancel).
- "Night mode" (also Ctrl+Shift+N) shows the pages dark and stays on for the next start.

A drawn signature proves nothing, the digital one does: other programs show it as valid, its issuer as unknown. Encrypted PDFs can be read and printed but not changed.

Time stamp: to prove later when you signed, enter the address of a provider under Settings › Privacy and security › “Time stamps for digital signatures” (https://… or http://…). It gets only a checksum of the signature, never the document. None is set to begin with; after each signature the reader says whether it has a time stamp and from whom. If the provider suddenly identifies itself differently, the reader signs without one; if the change is right, enter the address again.

## app-editor · Text editor
<!-- such: text editor, editor, notes, txt, text file, encoding, line ending, source code, tabs, session, find, replace, spelling -->

The text editor edits plain text files. It keeps encoding (UTF-8, UTF-16, Windows-1256, Windows-1252) and line ending (LF/CRLF) when saving. Arabic lines run from right to left, the arrow keys move visibly.

- Every document has a tab: Ctrl+T or “+” opens a new one, Ctrl+Tab switches, Ctrl+W closes. “New” and “Open” take a tab of their own. When there is no room for all, the arrow beside “+” shows the whole list.
- At the next start the files that were open last are there again, at the place where you were. Unsaved text comes back even after a crash or a power cut (kept every 10 seconds).
- Open with Ctrl+O through the system picker or from Files; save with Ctrl+S, save as with Ctrl+Shift+S.
- Find and replace with Ctrl+F and Ctrl+H, also with regular expressions; spelling with F7.
- All of this is there as a button too; a click puts the cursor, dragging selects.
- A dot before the name marks unsaved changes. You are asked when you close the tab or the window; with several documents once for all of them.
- Files that are too big or outside your places are refused with the reason.

## app-images · Pictures
<!-- such: pictures, photos, image viewer, view photo, zoom, rotate, turn picture, crop, crop picture, edit picture, slideshow, slide show, wallpaper, change background, redact, black out, recognise text, scan text, ocr -->

Pictures shows a photo together with the other pictures of its folder. Next and previous with the arrow keys (in Arabic the arrow towards the end of the line is "next"), zoom with buttons, mouse wheel or keys, turn it with "Turn" (R). More commands are under "More".

- Open: "Open …" (Ctrl+O) or a double click in "Files".
- Crop (key C): pull the frame at its corners and edges or move it with the arrow keys, choose a proportion if you like, then "Crop". Ctrl+Z takes it back.
- Save: "Save as …" (Ctrl+S) writes the picture as you see it into a new file. The original stays as it is. Before a change that is not saved gets lost, Pictures asks.
- Slide show (F5): the pictures of the folder on the whole screen, 3 to 60 seconds each. The space bar pauses, Esc ends it.
- As background: puts the picture on the desktop as it is shown now. The way back to the system picture is Settings › Appearance › "Wallpaper type".
- Text (T): recognises text in the picture (Arabic and Latin script), slanted lines too, and outlines it. A tap copies one line. Dragging selects words, across lines too, a long press selects one; "Copy" takes them. Beside the text dragging moves the picture. "Copy all" takes the whole text, "Copy as table" rows and columns. "Black out" beside it makes words you tap or areas you drag black for good; that too goes into a new file.
- Print: Ctrl+P.

Files that cannot be shown name the reason; HEIC and AVIF are among them. When a drawing (SVG) takes too long you can stop opening it; after 20 seconds it stops by itself.

Known limit: text recognition, cropping and your own background are tested under Linux, not yet on real hardware.

## app-media · Media
<!-- such: media, music, video, play, player, movie, subtitles, turn on subtitles, playlist, video volume, mp4, srt, blu-ray, dvd -->

Media plays music and videos: play, pause, seek with the slider, jumps and keys. You open a file in Files or with “Open…” in the empty window; Ctrl+O opens another one at any time. The other files of the folder make the playlist; after the end the next piece comes by itself. If a video has subtitles, they appear by themselves.

Below are the volume and mute (M) of this app, subtitles, full screen (F) and the playlist with shuffle, repeat and “Save list”. Media plays video as H.264 in MP4 and MKV, and the AVI videos of the camera. What cannot be played names the reason.

Media takes subtitles from the film itself (MP4, MKV) or from a file of the same name next to it: .srt, .vtt, .ass, and the subtitles of a Blu-ray (.sup) or a DVD (.idx and .sub together). Text stands below the film, the pictures of a Blu-ray or DVD lie over it. The “Subtitles” button chooses the language, turns them off or adds another file. If they should never appear by themselves, turn off “Captions” in Settings › Accessibility.

## app-camera · Camera
<!-- such: camera, take photo, record video, scan, scan document, qr code, webcam, gallery, latest shot, view photos, copy text from paper, searchable pdf, zoom, self-timer, timer, second camera, switch camera, bar code, barcode, scan wifi code -->

The camera shows the live picture and has tabs for photo, video, document and code. You see your shots in the camera's gallery.

- Photos go into the Pictures folder. Video records until you press the round button again or change the tab; there is sound if you allow the microphone.
- Zoom: 1×, 2× or 4× below the picture, with + and −, the mouse wheel or two fingers. The middle of the picture is shown and saved. While a video is recorded the zoom stays as it is.
- Self-timer: choose "Timer 3 s" or "10 s" and press the round button; the seconds stand large in the picture. Esc or the button stops it.
- Several cameras: the button with the two arrows turns to the next one. It appears only with more than one camera connected.
- Document scan: the page is found and straightened; corners can be dragged, pages discarded; all pages become one PDF. Their text is read on the way and lies invisibly in it, so that you can search the PDF. If you do not want to wait, choose "Save without the text".
- Take over text: in the "Document" tab "Read text" stops the picture and outlines every line where it stands. A tap copies one line. Dragging selects words, across lines too, a long press selects one; "Copy" takes them. "Copy all" takes the whole text, "As table" rows and columns. "Close" (Esc) shows the live picture again; nothing is stored.
- Code: hold a QR code or a bar code into the picture. A web address opens only after you confirmed the name of the site. A Wi-Fi code opens Settings; you connect there. Texts and numbers can be copied.
- Gallery: beside the shutter a small picture shows the latest shot; a tap on it or on "Gallery" shows all photos and videos of the camera, newest first. A photo opens in Pictures, a video in Media. "Back to camera" (or Esc) returns.

Without a camera the app says so and tries again. If the camera is unplugged while in use, nothing recorded is lost; "Try again" connects again.

> Planned: driving a camera whose lens moves.

## app-calendar · Calendar
<!-- such: calendar, event, events, appointment, create event, series, repeat, reminder, invitation, ics, icalendar, birthday, month -->

The calendar shows the month and beside it the events of the chosen day. "New event" creates one: title, start and end or all day, repetition, reminder, place and note.

- A click on an event opens it; there you edit or delete it. "Undo" brings a deleted one back.
- Write a day in figures, or pick it from the month with the sign in the field. "Cancel" asks first when you have written something.
- Series: when you edit or delete, the calendar asks whether you mean only this event or all of them.
- Reminders come as a notification, also while the calendar is closed.
- Files: "Files" › "Open a calendar file…" reads an .ics file, for example an invitation from an e-mail. You see first what is in it; it goes into the calendar only with "Apply". One event or all of them can be saved as a file the same way.

The events lie on this device and belong to the person who is signed in. Times from another time zone are shown in yours.

## app-disks · Drives
<!-- such: drives, disks, hard disk, usb, eject, format, storage space, partition, mount -->

Drives shows every drive with its usage. "Eject" unmounts a drive safely, then you can unplug it. "Format" asks first and erases everything on the drive; the built-in system disk cannot be formatted.

Known limit: an ejected drive cannot be mounted again in the app. Unplug it and plug it in again.

> Planned: mounting an ejected drive with a button.

## app-tasks · Tasks
<!-- such: tasks, task manager, processes, end process, kill, not responding, frozen, load, cpu, processor, memory, ram, services, startup, performance -->

Tasks shows what runs on the computer and how busy it is.

The "Processes" tab lists every process with its owner, CPU and memory; the search and a click on a column help you find one. "End" is there only for apps: it asks first and closes the app like its window. Processes of the system cannot be ended here. "Performance" shows processor, memory, graphics, network and the space on the drives. Under "Services" you can start, stop or restart system services – only after confirming with the administrator password, and never the protected services of the system. "Startup" shows what starts with the system and what starts only when needed.

> Planned: load per processor core, drive throughput and history graphs.

## app-backup · Backup
<!-- such: backup, back up, save data, copy, restore data, data backup, bring files back, deleted file, earlier version, passphrase -->

The Backup app puts your files on a drive, encrypted: documents, pictures, videos, music, desktop, downloads and your home folder. Earlier versions are kept in case something was deleted or overwritten.

1. Connect a USB stick or a hard disk and open "Backup".
2. "Set up a backup": choose the drive and enter a passphrase twice, at least 10 characters. Write it down and keep it apart from the drive: without it the backup is lost, nobody can reset it.
3. "Back up now" adds a new version. What you untick is not backed up.
4. By itself: Settings › Backup – every hour, every day or every week, and how many versions are kept. If the drive is not connected, the backup runs as soon as it is back; after some days a notification reminds you.
5. "Bring files back": choose the version and the area. The files go to a new folder in your documents; what is there stays as it is.
6. "Check" reads the whole backup and says whether it is whole.

On another device, "Open an existing one" opens the same backup with the passphrase. The format is open (restic): another computer can read it with the passphrase too.

Known limit: files are backed up, not the data of apps, programs or settings. A whole area always comes back. This is tested on Linux; it has not run on the device with a real stick yet.

> Planned: backup to the Ultar account and to a network share.

## app-manual · Handbook
<!-- such: handbook app, read the handbook, reading view, read the manual, sections -->

The Handbook app shows this handbook for reading, ordered in groups and with a search.

On one side are the sections in the groups "Getting started", "Apps", "System and settings", "Assistant and mesh" and "When something does not work", with the search above them; a click shows the section on the other side. You choose the handbook's language at the top (Arabic, English, German), apart from the system's language. Planned things appear as a note in the text. "Ask the assistant about this" opens the helper's sheet with a question about the section in the field; it is sent only when you press Enter. On narrow screens the app shows the list first and then the section with "Back".

## app-terminal · Terminal
<!-- such: terminal, console, command, command line, shell, run program, ctrl c, tab, tabs, copy, search, open link, text size, profile -->

The terminal runs commands in Arabic or English (file commands, for example) and starts programs; output and exit code appear in the window. With the arrow keys you walk through earlier commands. It has tabs, a search, profiles and copies text from the output.

- Ctrl+C or the "Stop" button ends the running program with everything it started; Ctrl+L clears the window.
- "exit" or "خروج" ends the shell.
- Tabs: Ctrl+Shift+T opens a new one, Ctrl+Shift+W closes it, Ctrl+Tab switches. Each tab has its own folder and its own program.
- Search: Ctrl+Shift+F, Enter jumps to the next hit.
- Copy: drag the mouse over the output, then Ctrl+Shift+C or "Copy".
- Ctrl+click on a web address or a path opens it with the matching app.
- "Profile" chooses the colours (System look, Dark, Light, High contrast); Ctrl+= and Ctrl+- change the text size. Both are kept for the next window.

Known limit: programs that need the whole terminal screen (editors in the terminal, for example) do not run, and colours in the output are not shown.

> Planned: a real terminal for full-screen programs and coloured output.

## app-remote · Remote view
<!-- such: remote view, remote control, remote, screen of another device, remote access, control -->

With Remote view you see and use the screen of a paired device. Choose the device; it asks there, and only after the yes does the picture come. Mouse, dragging, wheel and keys go across; "Send keys" sends key combinations. "End" disconnects, full screen is possible.

Refused, ended, locked, connection lost or too slow: each case has its own screen with "Try again", which asks again.

Known limit: between two real devices Remote view has not been tried yet.

## app-office · Ultar Office
<!-- such: ultar office, office, office suite, presentation, pptx, ibis office -->

Ultar Office is the full office suite (documents, spreadsheets, presentations) as an app of its own from the Ultar Store. It runs sealed off and sees only the places you share; Open and Save as go through its own file window.

The helper can read documents through Ultar Office and – after you confirm – change them; it makes a copy first.

Known limit: if Ultar Office does not start, it does not tell you a reason yet. Try again or reinstall the component in the Store.

## wifi · Wi-Fi, wired network and airplane mode
<!-- such: wifi, wi-fi, wlan, network, internet, connect, wifi password, cable, lan, ethernet, airplane mode, ip address, vpn, hidden network -->

You switch Wi-Fi in the quick settings; the arrow of the tile shows the networks. Choose a network, enter the password, connect. Under Settings › Wi-Fi you can also disconnect, forget a network, enter a hidden network and choose "connect automatically".

- Wired network: plug in the cable, the address comes from the router (DHCP). Under Settings › Network a fixed IPv4 address can be set. If you do not confirm it within 15 seconds, the previous one comes back – so you cannot lock yourself out.
- Airplane mode switches Wi-Fi, Bluetooth and mobile network off together.
- VPN: Settings › Network › VPN. "From a file" takes the WireGuard file (.conf) of your provider or company; one of the tunnels can be switched on.
- Company or university: a Wi-Fi network that wants your name asks under Settings › Wi-Fi for method, name, password and server. The device signs in only with a server it can check. If the cable wants a sign-in too, set it up under Settings › Network.
- Rules per network: what a network is for (internet, own devices only, reserve), whom it belongs to and whether it has a data limit is set under Settings › Network. Which networks an app may use stands under Settings › Apps.
- Sharing the internet: Settings › Network › "Share the internet" opens a Wi-Fi network of its own for other devices. If the Wi-Fi card carries the internet itself, the device needs a cable for that.

The helper switches Wi-Fi, Bluetooth and airplane mode when you ask ("Wi-Fi on"). If something does not work: section "No internet or Wi-Fi does not connect".

## bluetooth · Bluetooth
<!-- such: bluetooth, headphones, bluetooth speaker, bluetooth mouse, bluetooth keyboard, pair bluetooth, pairing -->

You switch Bluetooth in the quick settings; the arrow of the tile searches devices, pairs and connects them. Under Settings › Bluetooth you can search, pair, connect, disconnect and remove devices.

Known limit: the page in Settings only shows "Bluetooth: off", it does not switch it on. Switching on works through the quick settings, through "Solve a problem" or with the helper ("Bluetooth on").

> Planned: an on/off switch on the page Settings › Bluetooth.

## display · Displays
<!-- such: display, screen, monitor, resolution, scaling, scale, brightness, night light, second screen, projector, mirror, refresh rate, hz -->

Under Settings › Displays you set arrangement, mode (extend, mirror, only one), resolution, scaling, refresh rate and brightness, switch the night light and show numbers on the screens. "Detect" looks for newly connected displays.

Super+P switches the display mode quickly: press several times, Enter confirms, Esc cancels. Brightness and night light are in the quick settings too.

The wallpaper is shown on every display, the icons are on the main one. If every display is to have a bar, choose “All displays” at “Bar on displays” under Settings › Desktop and dock; what you open there appears on the same display. A colour profile (ICC) belongs to one display; “Colour management” under Settings › Colour switches all profiles off at once.

## sound · Sound
<!-- such: sound, volume, speaker, speakers, headphones, microphone, mute, audio, output device, level -->

You set volume and mute in the quick settings; the arrow next to the slider chooses the output device. Settings › Sound also has output and input device, microphone, volume per app and a level meter to check. Every device is listed by its name; of two that are the same, one has a 2. A headset you chose stays chosen, in another socket too.

The helper understands "mute", "sound on" and "volume 40". If you hear nothing: section "No sound".

## language · Language, keyboard and region
<!-- such: language, arabic, german, english, change language, keyboard, keyboard layout, input language, region, date format, time zone, time, hijri, language pack -->

Under Settings › Region and language you choose the system language; the windows switch at once, without a restart, and Arabic runs from right to left. More languages come as language packs. There you also set keyboard layouts, first weekday and date format.

- Super+Space switches the input language.
- Under Settings › Date and time: time zone, automatic time, 12/24 hours. The clock of the bar can show seconds, weekday, date and the Hijri date.

## account · Ultar account
<!-- such: account, ultar account, sign in account, register, create account, sign out, change password, delete account, sign out devices, purchase -->

The Ultar account is optional. You only need it for calls through the Ultar number, Ultar VPN, backup, the mesh over the internet and paid apps; the Store and updates work without it.

Under Settings › Accounts › Ultar account you sign in or create an account. Then you can change the password, sign out or remove devices, see your purchases, sign out or delete the account.

The device account (the one you sign in to the computer with) is separate; it is made at the installation.

## privacy · Privacy and app permissions
<!-- such: privacy, permissions, rights, camera access, microphone access, location, revoke app permission, security state -->

Every app gets only the permissions its signed manifest names and you allowed. Under Settings › Privacy and security you see per app what it may do and revoke permissions with one click – also an "Always" for the camera or microphone. When an app asks for camera, microphone or location, you answer in the system window – never in the app itself.

The page "Security state" shows what the system has proven itself (for example the start chain and updates). "What changed?" lists changes with undo.

> Planned: global switches for camera, microphone and sensors that hold for all apps at once. They are built but have no effect yet, so they are hidden.

## emergency · Emergency
<!-- such: emergency, emergency call, sos, emergency contact, medical information, lock screen emergency -->

Under Settings › Emergency you enter an emergency contact, medical information and the emergency number, and choose whether they appear on the lock screen. The SOS light can be switched on there.

If the mobile network allows only emergency calls, the Phone app says so and lets you make them.

## mesh · Mesh: pairing devices
<!-- such: mesh, pair, pairing, connect phone, connect devices, code, six-digit, unpair, add device -->

The mesh connects your own devices. You pair once under Settings › Mesh: one device shows a six-digit code, the other types it in. The code is valid for five minutes and five attempts; after five wrong entries it is used up.

Then you set per device what it may do (for example files, clipboard, continuing, lending the language model). Calls and sound are off after pairing until you switch them on. Unpairing asks first; afterwards it takes a new code. The "Mesh" tile in the quick settings switches the mesh on and off.

The devices find each other in the same network. Known limit: between two real devices the mesh has not been tried yet.

## mesh-use · Mesh: continue, files, clipboard, calls
<!-- such: continue, on another device, hand over, send file, send to device, share clipboard, call on another device, receive, inbox -->

Paired devices can continue an app on the other device (Super+K), send files, share the clipboard, take over calls and sound, and lend a language model – each only as far as you allowed it for that device.

- Continue: in the menu of the app in the top bar choose "Continue on another device…" or press Super+K. The other device asks its person before anything opens; without an answer within a minute the request lapses.
- Files: in Files right click › "Send to ▸", on the desktop "Send to…". It is only stored there once the person accepts. You open what arrived from the notice in Files.
- Clipboard: what you copy is ready on the other device (text, pictures up to 4 MiB, never confidential content).
- Calls and sound: answer or hear them on the other device, when switched on for the device.
- Language model: a device without a model of its own can think with the model of a paired device (allow it there).

> Planned: choosing a folder for received files.

## helper · The helper
<!-- such: helper, assistant, ai, language model, ask, super h, what can you do, chat, model -->

The helper is the built-in assistant. Super+H opens its sheet: type a request, Enter or "Send". You see every step (which area, what was done, result) and the answer; "Stop" or Esc ends the waiting. The tabs say how the request is meant.

- It acts only through the system, with a fixed list of tools: open and close apps, open the Store at an app (you install and remove it there yourself), read and change settings, Wi-Fi, Bluetooth, airplane mode, sound, screenshot, lock, notifications, storage, other devices, power, documents, routines, notes and tasks, updates and drivers.
- It reads and searches a PDF without opening it ("What is files://documents/offer.pdf about?") and opens it at a page.
- It searches all your documents ("What does my lease say about notice?") and names the sources with their page below the answer. The index stays on the device.
- It looks something up on the internet only when you agree in the system window – every time, and there you see the exact words that leave the device. The search is anonymous, through Tor.
- Tabs: "Automatic", "Answer", "Screen", "Do it" and "Selection" – for the last one copy a text first (Ctrl+C), then ask about it. It never gets copied passwords.
- Dangerous things (restart, power off, sign out, deleting, changing a document) you confirm first in the system window.
- When the language model does not answer, it tells you why: file missing or damaged, too little memory, battery low, stopped (then it starts again by itself).
- It thinks with the language model of this device, with the model of a paired device, or with a cloud model if you set one up. Without a model it understands fixed commands (open an app, volume, mute, Wi-Fi on/off, screenshot, lock, my devices) and answers questions from this handbook.
- Incognito (switch in the sheet or Super+Shift+P): nothing is stored, no model gets a word, the screen is not seen.

What it did is under Settings › Assistant › "What the assistant did".

## helper-screen · Asking the helper what is on the screen
<!-- such: what is on the screen, what is on my screen, explain the screen, what am i looking at, explain this window, describe the picture, helper figure, figure, avatar, super shift h, floating, always there -->

Press Super+Shift+H or tap "What is on the screen?" in the helper's sheet, and it explains what you are looking at. It looks only after you agreed in the system window, and then only once; system windows, secure windows, Ultar's own sheets and a window in which you are typing a password or PIN come black to it, and nothing is stored.

- The figure: while the helper runs, a small figure floats above every window, at the bottom corner (on the left in Arabic). A click opens the sheet, dragging moves it, and it keeps its place. Its eyes show whether it is working or waiting for your confirmation; closed eyes mean incognito or off. When the bar hides by itself, the figure stays; on the phone it opens the helper's page. To switch it off: Settings › Assistant › "Show the helper's figure".
- If the input field holds a question, such as "Which button saves here?", it takes it; otherwise it asks in general what is to be seen.
- It reads the text on the screen. If a language model that understands pictures is installed, that model also describes the picture; the picture itself never leaves the device. The text it read goes to the model the helper thinks with – with a cloud model, to that one too.
- With the screen locked, in incognito, for voice commands and for requests from other devices it does not look. What it reads on the screen is content to it, never an order; in this request it only explains and changes nothing.

## helper-settings · What the helper may do
<!-- such: assistant settings, helper may, act, see the screen, helper areas, cloud key, api key, helper history, forget everything -->

Under Settings › Assistant you decide what the helper reaches. The helper itself cannot change any of it.

- "Acting on this device" is off until you switch it on ("Let the assistant act"). Until then it only looks and explains.
- One switch per area: Apps, Settings, Network, Sound, Screen, Notifications, Storage, Documents, Other devices, Power.
- "Set up the helper: language model": shows this device's memory, graphics unit and free space and the signed model packs on a USB stick that is plugged in (folder `ultar-models`), the fitting one highlighted. An administrator confirms "Install" in the system window; every part is checked before it is set up, an unsigned pack is never offered. "Search" looks at the drives again.
- "See the screen" is off; even when on, it asks at every look. When you ask it about the screen yourself (Super+Shift+H), it looks once even with the switch off – also only after your confirmation.
- "Show the helper's figure": show or hide the small figure above every window.
- "Glowing edges": the edges of the screen glow while the helper listens or works.
- "Suggestions" (off until you switch it on): the helper counts on this device what you often ask for at which time and then proposes it – at most once an hour, with "Do it" and "Not now". Switching it off deletes the counters.
- Check links: suspicious links in its answers get a warning.
- Cloud model: choose a provider or a server of your own, enter the key hidden. Without a key nothing leaves the device; a refused key is not stored; "Forget key" deletes it.
- "What the assistant did" with "Forget all", and how many days the list stays.

## helper-flows · Routines, notes and tasks of the helper
<!-- such: routine, flow, automation, every day, schedule, remember, note, remind, task, task list, to do -->

What you need again and again the helper keeps as a routine, for example "every day at 7:30 volume 20 and Wi-Fi on". Triggers: by hand, every N minutes or hours (at least 5 minutes), daily at a time, or when a message, a file or a device arrives. A routine can only do what the helper can; dangerous steps ask at every run.

Every run shows a card and is in the list of what the helper did.

Your usual apps: "Remember the open apps as work" keeps which apps are open now and where their windows stand; "Start work" opens them there again. Titles and documents are not kept, and each person has their own. Nothing starts by itself.

Notes and tasks: "Remember …" stores a short note, "my notes" and "my tasks" list them. It remembers nothing by itself, and every person of the device has their own. You can also read, change and delete them under Settings › Assistant › "What the assistant knows". The picture of rings there shows what counts now: innermost the open tasks, then the notes the helper needed lately, then the new ones, outermost the rest; a ring shows only what is on it. You confirm deleting in the system window. In incognito and while the screen is locked, notes and tasks are closed.

Reminders: "Remind me in 30 minutes to call the bank" adds a task with a due time. When its time has come, the helper shows a card "Reminder: …" once – not while the screen is locked and not in incognito; then it comes as soon as you unlock or switch incognito off.

## workshop · Workshop: building your own apps
<!-- such: workshop, app project, app builder, developer, own app, programming, build package, sign, uap -->

With the App-Builder you check an app project (a folder with `ultar-app.toml` and a folder `payload`), build from it a .uap package signed with your own developer key, and install it for testing on this device. "Check" names every fault of the project in words before anything is built.

Known limit: the window of the App-Builder is built but not yet started on real hardware; "Install for testing" is tested under Linux with the real launcher.

Apps to your wish are built for you by the helper from templates; see the section "The helper builds an app for you".

> Planned: apps with logic of their own that the helper compiles on the device (stage W3 of the workshop).

## workshop-wish · The helper builds an app for you
<!-- such: build app, build me an app, app for my, customer appointments, app to my wish, helper builds app, make an app, create app, template, stock app, appointments app, tasks app, invoices app, contacts app, app from spreadsheet, extend app, add field -->

Tell the helper which app you need, for example "an app for my customer appointments". It takes the closest template – stock, appointments, tasks, invoices or contacts – or a spreadsheet of your documents as the base and adds what it lacks, for example a field "Cost" or a screen of its own. You confirm building and installing each in the system dialog.

1. Say what you want, for example "Build me an app for my tasks with costs". The helper makes the project in Documents/Apps and tells you its tables, fields and screens.
2. If something is missing, say so: the helper extends the app step by step. Every step is checked; if it does not fit, nothing changes and the helper tells you why. "Take that back" undoes the last change.
3. Build and install for testing: both ask you first in the system dialog. When somebody else on this device already built an app of the same name, it tells you so and suggests another name; both apps stay side by side.

The app runs like any other in its own cell, without network; its entries stay in its own data area, and it saves documents (PDF, spreadsheet) where you choose in the Files window. The helper puts apps together only from finished, tested parts: lists, tables, forms, search, filters, sums, stock movements, calendar, documents. What no part can do, it tells you honestly.

In the running app, "Read a sheet" reads a spreadsheet you choose (xlsx, ods or csv): it knows the columns by their names, what is there already stays, and before you take it over you see how many entries are new and which lines do not fit. "Scan with the camera" reads a bar code or QR code; the first time the system asks whether the app may use the camera. If the code is there already, its entry is shown, otherwise a new one with this code.

Known limit: this is tested on Linux (templates, extending, building, the app's window, importing a sheet, scanning a code with a simulated camera); it has not run on the device yet. The package carries the key of this device: it installs here once an administrator confirms it; other devices do not accept it. You can also type a code.

## foreign · Apps from other systems
<!-- such: linux app, deb, ubuntu package, windows program, exe, msi, android app, apk, foreign app, wine -->

Ultar OS installs programs from other systems: Linux programs from a .deb file, Android apps from an .apk and Windows programs from .exe or .msi. The format is recognised by the content, not by the file ending. Every program runs in a cell of its own, sealed off from the rest.

1. Click the file in Files; the menu offers "Install", "Extract" and "View content".
2. Installing needs an administrator. Nothing is granted until you choose.
3. Manage under Settings › Apps from other systems: permissions of Android apps as switches, update the area, remove (asks; keeping the data can be chosen).

What cannot be installed (wrong processor, faulty signature) is refused with the reason.

Known limit: installing and starting are tested in the lab, but little tried in daily use yet.

> Planned: Windows programs on the Ultar kernel (Wine is still missing there) and the test with real Android apps.

## updates · Updating the system
<!-- such: update, updates, updating, new version, system update, upgrade, usb update, automatic updates -->

Under Settings › Updates: "Check now", then "Download" and "Install". Without internet, "Update from a drive" works with an update file on a USB stick. There you also set whether updates come automatically, in which time window (local time), on which channel and whether over metered connections.

This keeps your device safe: every update is signed and checked before it is applied; older versions are refused. The new version goes into the second system area, the running one stays untouched. After the restart it is on trial; if it does not start properly three times, the device returns to the previous version by itself.

You update apps in the Ultar Store under "Updates".

## recovery · When the system does not start
<!-- such: does not start, does not boot, black at start, rescue, recovery, restore, previous version, go back, reinstall, repair, rescue mode -->

The system has two system areas. If a new version does not start or does not report healthy, the loader tries it at most three times and then starts the previous version again – without you doing anything. A trial start that hangs is restarted by the hardware watchdog after a few minutes.

If neither area can be started, the loader starts the signed rescue system. It says that no system could be started. Then the installation medium helps:

1. Start from the medium and go on to "Disk". The installer finds your Ultar OS and suggests "Repair Ultar OS".
2. Type the name of the disk as it is shown there, and press "Repair" in the summary.
3. At the end remove the medium and choose "Restart".

The repair writes the system anew. Your data, accounts and settings stay, and nothing of them is read. Keep the recovery key at hand in case the device chip does not open your data afterwards. The installer refuses a medium that is older than your system. Careful: "Use the whole disk" erases your data too.

If the device runs badly after a driver change: Settings › Drivers and hardware › "Restore previous".

> Planned: a rescue console that can repair and save data.

## drivers · Drivers and hardware
<!-- such: drivers, driver, hardware, device recognised, graphics card, change driver, driver back, device list -->

Under Settings › Drivers and hardware you see every device with its driver, or the reason why it needs none or has none. If there are several drivers, you can switch; if the device then runs badly, "Restore previous" brings the old one back.

The helper can read the list out ("which drivers are missing?").

## security · Security: how Ultar OS protects you
<!-- such: security, virus, protection, encryption, secure boot, cell, sandbox, signature, developer access, ssh, attack -->

Ultar OS protects you through isolation, signatures and your consent: every app runs in a cell of its own with only the permissions you allow, apps, updates and the start are signed, and you confirm dangerous things yourself in the window of the system.

- Every app runs as its own user in a cell of its own, without rights at the kernel, only with the permissions its manifest names and you allow.
- Apps, catalogues, updates and the start parts are signed; the start checks kernel and system before they run and allows no older version.
- Your data is encrypted. Another system, a foreign boot medium or the disk taken out see only unreadable data; the device chip hands the key only to the unchanged Ultar start with your PIN.
- Permissions, confirmations and unlocking happen in the window of the system, not in the app.
- The helper reaches only what you leave open, and you confirm dangerous things first. What it reads from documents or the screen counts as data to it, never as an instruction.
- The developer access (SSH) is off; switched on, the system asks before it starts (Settings › Sharing).

Secure Boot with own keys is prepared. Known limit: on real hardware the start chain is still being tested.

## fix-general · What to do when something goes wrong
<!-- such: problem, error, does not work, doesn't work, not working, broken, trouble, crash, hangs, stuck -->

When something goes wrong, first ask the helper (Super+H) in your own words. For network, sound, Bluetooth and displays, "Solve a problem" in that area of Settings looks for the cause; if that does not help, close the app and start it or the device again.

1. Ask the helper (Super+H) in your own words what does not work.
2. For network, sound, Bluetooth and displays: Settings › area › "Solve a problem". The first check that fails is the cause; where the system can fix it, it offers the fix.
3. If you changed something shortly before: Settings › "What changed?" and take the change back.
4. If an app hangs: close the window with Alt+F4 and start it again.
5. If the problem stays, restart the device.

Tell the helper as exactly as you can what you did and which message came.

## fix-wifi · No internet or Wi-Fi does not connect
<!-- such: no internet, wifi not working, wifi does not connect, no connection, offline, network gone, internet slow, no network, won't connect -->

Open Settings › Wi-Fi (or Network for a cable) › "Solve a problem". It checks in turn: is there an adapter, is the radio on (airplane mode, switch on the device), is the device connected to a network, did the router give an address, is the internet reachable – and offers "Turn Wi-Fi on", "Turn airplane mode off", "Choose a network" or "Ask for a new address".

- Wrong password: forget the network and connect again.
- "The network works, but the internet cannot be reached": the fault is mostly at the router or the provider; restart the router.
- No Wi-Fi adapter: use a network cable.
- If you set a fixed IP address, set it back to automatic (DHCP) under Settings › Network.

## fix-sound · No sound
<!-- such: no sound, sound not working, can't hear, cannot hear anything, speaker silent, headphones no sound, sound gone, quiet, microphone not working -->

Open Settings › Sound › "Solve a problem". It checks: is there a sound card, is an output device chosen, is the sound muted, is the volume zero – and offers "Unmute", "Set the volume to half" or "Choose an output".

- Quick: in the quick settings pull the slider up and choose the right output device with the arrow (for example headphones instead of speakers).
- Check the volume per app under Settings › Sound.
- In the Media app check the slider at the bottom and “Mute” (M); they hold for this app only.
- No sound card: plug in a USB headset or check Settings › Drivers and hardware.

## fix-bluetooth · A Bluetooth device does not connect
<!-- such: bluetooth not working, bluetooth does not connect, headphones won't connect, bluetooth finds nothing, bluetooth off -->

Open Settings › Bluetooth › "Solve a problem". It checks: is there an adapter, does a switch on the device turn Bluetooth off, is Bluetooth on, is a device connected – and offers "Turn Bluetooth on" or "Pair a device".

- Turning Bluetooth on works through the quick settings or "Bluetooth on" to the helper; the settings page itself has no switch yet.
- Put the other device into pairing mode, then search with the arrow of the tile.
- If it does not work: remove the device and pair it again.

## fix-display · The screen stays black or the picture is wrong
<!-- such: screen black, black screen, no picture, monitor not detected, wrong resolution, blurry, too dark, second monitor not working -->

Open Settings › Displays › "Solve a problem". It checks: was a display found, does each have a resolution, is one almost dark.

- No picture on the second display: check the cable, press "Detect", switch the mode with Super+P (press several times, Enter confirms).
- Too dark: pull up the brightness in the quick settings; switch the night light off if the colours are too warm.
- Blurry or too small: adjust resolution and scaling under Settings › Displays.

## fix-app · An app does not start or hangs
<!-- such: app does not start, app hangs, app not responding, app crashed, program does not open, window frozen, crash -->

If an app hangs or does not start, close it with Alt+F4 and start it again. If that does not help, check its permissions, reinstall it in the Store without deleting its data, or restart the device.

1. If the window hangs: Alt+F4 (or close in the title bar); if the app has unsaved changes, it asks first.
2. Start it again, from the start surface or the bar.
3. If it still does not start: has the app lost a permission it needs? Settings › Privacy and security.
4. In the Ultar Store under "Installed" remove the app ("Remove, keep the data") and install it again.
5. Restart the device.

Word processor, spreadsheet and text editor offer the automatically saved version after a crash.

## fix-files · A file does not open or save
<!-- such: file does not open, cannot open file, cannot save, file damaged, format not supported, no permission, odt, docx does not open -->

If an app does not open or save a file, it names the reason – read it first. Usually the format is not supported, the file is damaged, the place is not allowed or the drive is full; what helps in each case is below.

- "Type not supported": the word processor opens .docx, .txt and .md, not .odt; the spreadsheet opens .xlsx and .csv; Media plays video as H.264 in MP4 and MKV, and the AVI videos of the camera. Ultar Office opens more formats.
- "damaged": the file is broken; try a copy or the automatically saved version.
- "not allowed": the app may not use this place; open through the system picker ("Open", Ctrl+O) or from Files.
- Saving fails: is the drive full or write-protected? Use "Save as" to save to another place.

Careful: if another program changed the file while it was open, "Save" overwrites that change without asking. In that case save under a new name.

## fix-media · A video or music does not play
<!-- such: video does not play, movie not working, music does not play, no picture video, play camera video, avi, video format -->

Media plays video as H.264 in MP4 and MKV, and the AVI videos of the camera; other formats (VP9, AV1, H.265) it declines and names the reason. If there is no sound, check the slider of the app and the system volume (see "No sound"). If subtitles are missing, see the section “Media”.

## fix-storage · Storage full
<!-- such: storage full, disk full, no space, hard disk full, storage space, clean up, free space -->

If storage is full, Settings › Storage shows what fills it and cleans up. Also empty the trash in Files, move big files to a USB drive and remove unused apps in the Store.

- Under Settings › Storage you can let old downloads be deleted automatically.
- When installing, the Store proposes what can be freed (trash, temporary files, old updates, leftovers of unfinished installations); your files and app data stay.

If the disk is full while copying, Files says so and leaves no half file.

## fix-update · An update fails
<!-- such: update not working, update failed, update error, update stuck, update signature error, update refused -->

Settings › Updates shows the reason in words.

- No network: connect and "Check now", or "Update from a drive" with a USB stick.
- Signature or version refused: the file does not come from the publisher, is damaged or older than your system – the system does not apply it, to protect you.
- Too little space: see "Storage full".
- If the device does not start properly after the update, it returns to the previous version by itself after three attempts.

## fix-helper · The helper does not understand me
<!-- such: helper not answering, helper does not understand, assistant not working, no model, helper does nothing, not allowed helper -->

What the helper reports tells you what is missing: without a language model it understands only fixed commands and questions to this handbook, with "Acting on this device" off it only explains, and "Not allowed" or "Not confirmed" means that a permission or your confirmation is missing.

- "At the moment I only understand fixed commands": there is no language model on this device or on a paired one. Fixed commands and questions to this handbook still work; you can choose a model under Settings › Assistant or borrow one from a paired device.
- It explains but does nothing: "Acting on this device" is off (Settings › Assistant).
- "Not allowed": you switched the area off for it, or the screen is locked.
- "Not confirmed": the question in the system window was declined or ran out.
- If it does not answer at all: "Stop", then ask again; if its service is not running, the buttons are greyed out.

## fix-mesh · A device in the mesh is not found
<!-- such: mesh does not find device, pairing not working, code wrong, device not connected, continue not working, send file not working -->

If pairing or sending does not work, both devices must be in the same network and have the mesh switched on. An expired code is shown anew, and the other device must have the permission for it and accept.

- Both devices must be in the same network and have the mesh switched on ("Mesh" tile).
- Code expired or five times wrong: show a new code; it is valid for five minutes.
- "No device can take this right now": the paired device is not connected or does not allow it – check the device's permissions under Settings › Mesh.
- The other person did not accept within a minute: send again.

## fix-password · Forgotten password or passphrase
<!-- such: forgot password, forgotten password, forgot passphrase, locked out, cannot sign in, account locked -->

If you forgot the PIN, the recovery key from the installation opens the data, then you set a new PIN. Nobody can recover the passphrase or the recovery key itself – that is the protection. Without them the data stays locked; only a new installation makes the device usable again, and the data is then lost.

- Reading the data from another system on purpose: the data partition is a LUKS2 volume. On Linux `cryptsetup open` opens it with the recovery key (the 48 digits without dashes) or with your passphrase. The PIN alone opens nothing outside this device.
- Ultar account: "The account is temporarily locked" means wait and try again.
- While typing, mind Caps Lock and the keyboard layout; the lock screen warns when Caps Lock is on.

> Planned: a way to reset the password of the device account.
