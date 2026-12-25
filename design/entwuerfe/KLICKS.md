# Tafel-Entwürfe – Klickverzeichnis

**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),
nimmt ihre Klicks in `design/boards/actions.py`, `docs/ui/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.
Gesamt: **21 Tafeln, 335 klickbare Elemente**, davon 57 neue Aktionen.

Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.

Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).

Status je Klick: **vorhanden** = Aktion steht schon in `docs/ui/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).

| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |
|---|---|---|---|---|
| [InstallerRepair](vorschau/InstallerRepair.png) | P5.7 | Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen) | 17 | ENTWURF – Freigabe durch den Inhaber offen |
| [EditorTabs](vorschau/EditorTabs.png) | 11.2 | Texteditor · dunkel · Arabisch: ein Reiter je Dokument (Punkt = ungespeichert, Schließen am Reiter), „+“, „Alle Reiter“ mit der Liste, wenn die Leiste zu schmal ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 23 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [EditorClosing](vorschau/EditorClosing.png) | 11.2 | Texteditor · hell · Englisch: Schließen des Fensters mit mehreren ungespeicherten Dokumenten, eine Frage für alle (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 21 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintDialog](vorschau/PrintDialog.png) | 11.20 | Druckdialog · dunkel · Arabisch: Drucker, Exemplare, Seiten mit Auswahl, beidseitig, Farbe; Hinweis, wenn der Drucker nicht verschlüsseln kann (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintDialogPhone](vorschau/PrintDialogPhone.png) | 11.20 | Druckdialog am Handy · hell · Englisch: verschlüsselter Drucker (kein Hinweis), Seiten, die es nicht gibt, werden am Feld gesagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintKey](vorschau/PrintKey.png) | 11.20 | Systemdialog · dunkel · Englisch: der Drucker zeigt einen anderen Schlüssel als beim Hinzufügen – erst nach dem Ja wird gesendet; „Abbrechen“ hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 2 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfHeld](vorschau/PdfHeld.png) | 11.3 | PDF · dunkel · Arabisch: gegriffene Anmerkung mit Rahmen und vier Ecken; die Bearbeiten-Leiste zeigt, was damit geht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfHeldPhone](vorschau/PdfHeldPhone.png) | 11.3 | PDF am Handy · hell · Englisch: ein Tippen greift, das nächste Ziehen verschiebt statt zu blättern; Griffweite 44 Punkte je Ecke (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfSignField](vorschau/PdfSignField.png) | 11.3 | PDF · hell · Englisch: ein leeres Unterschriftsfeld des Dokuments fragt nach dem Namen, der darin stehen soll; danach fragt der Systemdialog (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [MediaEmpty](vorschau/MediaEmpty.png) | 9.7a | Medien ohne Datei · dunkel · Arabisch: „Öffnen…“ (auch Strg+O) führt über die Systemauswahl weiter, statt nur auf „Dateien“ zu verweisen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LeaveSession](vorschau/LeaveSession.png) | 1.6 | Desktop · dunkel · Arabisch: „Abmelden“ und „Benutzer wechseln“ (Menü Ein/Aus) beenden die Apps – die Frage nennt die offenen; ohne offene App entfällt sie. „Abbrechen“ hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 42 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LockedOthers](vorschau/LockedOthers.png) | 1.6 | Anmeldebildschirm · hell · Englisch: die gesperrte Sitzung gehört Anas; andere Konten werden nicht angeboten, eine Zeile sagt warum (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LoginOpening](vorschau/LoginOpening.png) | 1.6 | Anmeldebildschirm · dunkel · Arabisch: nach dem Abmelden stehen alle Konten da; erst wenn Dateien und App-Daten der neuen Person liegen, geht der Schirm auf – misslingt das, bleibt er mit dem Grund stehen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [LoginByName](vorschau/LoginByName.png) | 1.6 | Anmeldebildschirm · hell · Arabisch: sind die Konten nicht gelistet (Einstellung „Benutzer bei der Anmeldung zeigen“ aus), tippt man den Namen; „PIN“ steht immer da und verrät nichts (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactSignOut](vorschau/CompactSignOut.png) | 1.6 | Kompakt · dunkel · Arabisch: „Abmelden“ im Menü Ein/Aus (nur, wenn noch jemand ein Konto hat) nennt die offenen Apps und fragt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactSignIn](vorschau/CompactSignIn.png) | 1.6 | Kompakt · hell · Englisch: nach dem Abmelden wählt man, wer sich anmeldet; an einer gesperrten Sitzung stehen die anderen nicht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [TasksPerformance](vorschau/TasksPerformance.png) | 11.22 | Aufgaben, Leistung · dunkel · Arabisch: je Messwert eine Karte mit den letzten zwei Minuten; zwei Ströme (Netz, Platte) stehen über und unter der Grundlinie, die Seite unterscheidet sie, nicht nur die Farbe (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [TasksPerformancePhone](vorschau/TasksPerformancePhone.png) | 11.22 | Aufgaben, Leistung am Handy · hell · Englisch: die Karten untereinander, die Prozessoren in drei Spalten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHomeLow](vorschau/CompactHomeLow.png) | 7.35 | Handy 360 × 760 · dunkel · Arabisch: eine volle Seite steht enger (Zellen 80, Abstände 8), damit drei Reihen und die Favoritenzeile über der Navigationsleiste Platz haben (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 24 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkShare](vorschau/SettingsNetworkShare.png) | 8.1 | Desktop · dunkel · Arabisch: ein zweites Kabel ist geteilt, zwei Geräte sind verbunden; was im Weg steht, sagt die Zeile des Schalters (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 40 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SettingsNetworkShareWifi](vorschau/SettingsNetworkShareWifi.png) | 8.1 | Desktop · hell · Englisch: dieselbe Karte mit WLAN – Name, Kennwort auf Wunsch, Frequenzband; nur wo die Karte Zugangspunkt sein darf (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 43 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |

## Neue Symbole (noch nicht in `ultar-ui`)

| Name | Bedeutung | Pfad (24er Raster) |
|---|---|---|

## InstallerRepair (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إصلاح Ultar OS | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 2 | استخدام القرص كاملاً | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 3 | يدوي | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 4 | القرص | `installer.disk.select` | Choice of the disk (name and size). | vorhanden |
| 5 | اكتب اسم القرص للتأكيد | `installer.repair.confirm` | Repair: the disk name typed again confirms that the system is rewritten; the data partition and the partition table stay untouched. | NEU (P5.7, Definition im Entwurf, Freigabe offen) |
| 6 | الخطوة 1: اللغة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 7 | الخطوة 2: تسهيلات الاستخدام | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 8 | الخطوة 3: لوحة المفاتيح | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 9 | الخطوة 4: الشبكة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 10 | الخطوة 5: تجربة أو تثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 11 | الخطوة 6: نوع التثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 12 | الخطوة 7: العتاد والتعريفات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 13 | الخطوة 8: المكوّنات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 14 | الخطوة 9: إضافات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 15 | إلغاء التثبيت | `installer.cancel` | Asks "Cancel the installation?" and restarts the computer; nothing has been written before step 15. | vorhanden |
| 16 | السابق | `installer.prev` | Goes to the previous step; entries of the current step stay. | vorhanden |
| 17 | التالي | `installer.next` | Goes to the next step. Disabled while the step is not valid (not enough space, passphrases differ, erase not confirmed); the reason stands next to it. On the summary it is called "Install" and starts step 15. | vorhanden |

## EditorTabs (23)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 2 | • notizen.md | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 3 | رسالة إلى البلدية.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | • مستند جديد | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | إغلاق Einkauf.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 7 | notizen.md، غير محفوظ | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 8 | إغلاق notizen.md | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 9 | رسالة إلى البلدية.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 10 | إغلاق رسالة إلى البلدية.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 11 | علامة تبويب جديدة | `editor.newtab` | A new, empty document in a tab of its own (Ctrl+T, Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 12 | كل علامات التبويب | `editor.alltabs` | Shown only when the strip has no room for every tab: the list of all documents, the shown one checked. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | جديد | `editor.new` | A new, empty document in a tab of its own (Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 14 | فتح | `editor.open` | Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 15 | حفظ | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 16 | حفظ باسم | `editor.save.as` | Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 17 | تراجع | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 18 | إعادة | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 19 | بحث | `editor.find` | Find and replace (Ctrl+F, Ctrl+H), also with regular expressions. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 20 | الإملاء | `editor.spell` | Checks the spelling from the caret on (F7). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 21 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 22 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 23 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## EditorClosing (21)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 2 | Don't save | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 3 | Save all | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | Close Einkauf.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | notizen.md, not saved | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 7 | Close notizen.md | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 8 | New document, not saved | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 9 | Close New document | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 10 | New tab | `editor.newtab` | A new, empty document in a tab of its own (Ctrl+T, Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 11 | New | `editor.new` | A new, empty document in a tab of its own (Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 12 | Open | `editor.open` | Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | Save | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 14 | Save as | `editor.save.as` | Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 15 | Undo | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 16 | Redo | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 17 | Find | `editor.find` | Find and replace (Ctrl+F, Ctrl+H), also with regular expressions. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 18 | Spelling | `editor.spell` | Checks the spelling from the caret on (F7). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 19 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 20 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 21 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PrintDialog (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | نسخة أقل | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | نسخة أكثر | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 3 | الطابعة | `print.printer` | The printer, one of those the person added. A printer that cannot encrypt is named as such below. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 4 | الصفحات | `print.pages` | All pages, the one the window shows, or a selection; hidden for a document of one page. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 5 | الصفحات، مثلًا 1-3, 5 | `print.range` | The pages of the selection as people write them (1-3, 5); pages that are not there are said below the field and nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 6 | على الوجهين | `print.sides` | Off, turned over the long edge (as a book) or the short edge (as a pad). What the printer cannot do is greyed with the reason. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 7 | اللون | `print.color` | In colour, or black and white; a printer without colour has only the second. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 8 | أضف طابعة | `print.add` | Shows the field for the address and searches the home network; the system dialog asks before a printer is added. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 9 | أزل الطابعة | `print.remove` | Forgets the chosen printer. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 10 | إلغاء | `print.cancel` | Closes the dialog; nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 11 | اطبع | `print.send` | Sends the job; the system dialog asks first and names the app, document, printer, pages and copies. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 12 | حفظ | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | طباعة | `print.open` | Opens the print dialog for the document as it is shown, changes included (Ctrl+P). Only where the print service is there. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PrintDialogPhone (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | One copy fewer | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | One copy more | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 3 | Printer | `print.printer` | The printer, one of those the person added. A printer that cannot encrypt is named as such below. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 4 | Pages | `print.pages` | All pages, the one the window shows, or a selection; hidden for a document of one page. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 5 | Pages, for example 1-3, 5 | `print.range` | The pages of the selection as people write them (1-3, 5); pages that are not there are said below the field and nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 6 | Both sides | `print.sides` | Off, turned over the long edge (as a book) or the short edge (as a pad). What the printer cannot do is greyed with the reason. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 7 | Colour | `print.color` | In colour, or black and white; a printer without colour has only the second. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 8 | Add printer | `print.add` | Shows the field for the address and searches the home network; the system dialog asks before a printer is added. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 9 | Remove printer | `print.remove` | Forgets the chosen printer. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 10 | Cancel | `print.cancel` | Closes the dialog; nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 11 | Print | `print.send` | Sends the job; the system dialog asks first and names the app, document, printer, pages and copies. | NEU (11.20, Definition im Entwurf, Freigabe offen) |

## PrintKey (2)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `print.refuse` | System dialog: nothing is sent, the kept key stays (has the focus; no answer counts as this). | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | Trust the new key | `print.trust` | System dialog: the printer shows another key than when it was added. Only after this is anything sent, and the new key is kept. | NEU (11.20, Definition im Entwurf, Freigabe offen) |

## PdfHeld (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الزاوية العليا | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | الزاوية العليا الأخرى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | الزاوية السفلى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | الزاوية السفلى الأخرى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | رسم | `pdf.hold` | A press picks the annotation; dragging moves it on its page (at the edge the pages scroll on). Arrow keys: 8 points, with Shift 1. Escape lets go. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | تعديل | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 7 | تصغير | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 8 | تكبير | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 9 | حذف | `pdf.hold.delete` | Takes the annotation off its page (Delete); undo brings it back. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 10 | تم | `pdf.hold.done` | Lets go; the edit bar shows its tools again. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | العنصر التالي | `pdf.hold.next` | Picks the next field or annotation in reading order and scrolls to it; the way there without a pointer. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 12 | تراجع | `pdf.undo` | Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 13 | حفظ | `pdf.save` | Saves into the file (Ctrl+S). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfHeldPhone (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Upper corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Other upper corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | Lower corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | Other lower corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | Drawing | `pdf.hold` | A press picks the annotation; dragging moves it on its page (at the edge the pages scroll on). Arrow keys: 8 points, with Shift 1. Escape lets go. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 7 | Smaller | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 8 | Larger | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 9 | Delete | `pdf.hold.delete` | Takes the annotation off its page (Delete); undo brings it back. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 10 | Done | `pdf.hold.done` | Lets go; the edit bar shows its tools again. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | Next element | `pdf.hold.next` | Picks the next field or annotation in reading order and scrolls to it; the way there without a pointer. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 12 | Undo | `pdf.undo` | Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 13 | Save | `pdf.save` | Saves into the file (Ctrl+S). | NEU (11.3, Definition im Entwurf, Freigabe offen) |

## PdfSignField (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `pdf.sign.cancel` | Nothing is signed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Sign digitally | `pdf.sign.go` | Signs digitally: the system dialog asks first, the key stays in the signing service. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | Name in the field | `pdf.sign.name` | The name the field shows; it may stay empty. The certificate names the person anyway. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | Tenant | `pdf.sign.field` | An empty signature field of the document: asks for the name to be shown in it. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 7 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## MediaEmpty (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح… | `media.open` | Asks for a file to play in the system picker, starting in the folder of the file that plays (Ctrl+O at any time). The button stands in the empty window and where a file cannot be played. | NEU (9.7a, Definition im Entwurf, Freigabe offen) |
| 2 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 3 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## LeaveSession (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `desk.leave.cancel` | Nothing ends and the session stays (has the focus; Escape does the same). | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | تبديل المستخدم | `desk.leave.confirm` | Every app is asked to close its windows, one with unsaved work asks its own question first. Then the session ends; whoever signs in next finds only their own files, app data, settings and notifications. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 3 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 4 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 5 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 6 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 7 | الموسيقى | `files.place` | Opens the place in this window. | vorhanden |
| 8 | إخراج ذاكرة USB | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 9 | ذاكرة USB | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 10 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 11 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 12 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 13 | مشاريع | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 14 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 15 | فواتير | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | تقرير.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 18 | مخطط.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 19 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 20 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 21 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 22 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 23 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 24 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 25 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 26 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 27 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 28 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 29 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 30 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 31 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 32 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 33 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 34 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 35 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 36 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 37 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 38 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 39 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 40 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 41 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 42 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## LockedOthers (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Show password | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 2 | Password of Anas | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 3 | Sign in | `login.submit` | Signs in. | vorhanden |
| 4 | Use PIN | `login.method` | Switches the field to the other sign-in method the user has set up (PIN; fingerprint, face, voice only with the hardware). | vorhanden |
| 5 | Input language: English | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 6 | Accessibility | `login.access` | Opens the accessibility menu (large text, high contrast, screen reader, on-screen keyboard); takes effect at once. | vorhanden |
| 7 | Power options | `qs.power` | Opens the power menu: Suspend, Restart, Power off, Sign out, Switch user. | vorhanden |

## LoginOpening (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | أنس | `login.user` | Selects the user; the password field belongs to the selected user. Arrow keys move, the list is one Tab stop. | vorhanden |
| 2 | ليلى | `login.user` | Selects the user; the password field belongs to the selected user. Arrow keys move, the list is one Tab stop. | vorhanden |
| 3 | سامر | `login.user` | Selects the user; the password field belongs to the selected user. Arrow keys move, the list is one Tab stop. | vorhanden |
| 4 | إظهار كلمة المرور | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 5 | كلمة مرور ليلى | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 6 | تسجيل الدخول | `login.submit` | Signs in. | vorhanden |
| 7 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 8 | تسهيلات الاستخدام | `login.access` | Opens the accessibility menu (large text, high contrast, screen reader, on-screen keyboard); takes effect at once. | vorhanden |
| 9 | خيارات الطاقة | `qs.power` | Opens the power menu: Suspend, Restart, Power off, Sign out, Switch user. | vorhanden |

## LoginByName (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | اسم المستخدم | `login.name` | Who signs in, typed: only where the accounts are not listed (setting "Show users at sign-in"), several people have one and nobody is signed in. The name of the account or the one shown for it; Enter leads to the password. A name nobody has is answered like a wrong password. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | إظهار كلمة المرور | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 3 | كلمة المرور | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 4 | تسجيل الدخول | `login.submit` | Signs in. | vorhanden |
| 5 | استخدام الرمز PIN | `login.method` | Switches the field to the other sign-in method the user has set up (PIN; fingerprint, face, voice only with the hardware). | vorhanden |
| 6 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 7 | تسهيلات الاستخدام | `login.access` | Opens the accessibility menu (large text, high contrast, screen reader, on-screen keyboard); takes effect at once. | vorhanden |
| 8 | خيارات الطاقة | `qs.power` | Opens the power menu: Suspend, Restart, Power off, Sign out, Switch user. | vorhanden |

## CompactSignOut (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | تسجيل الخروج | `mobile.power.signout` | In the power menu of the phone, only where somebody else has an account: names the open apps and asks. After the second press they end and the sign-in offers everybody with an account. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | إلغاء | `mobile.power.cancel` | Closes the question; nothing ends. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 3 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 4 | ابحث في الهاتف | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 5 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 6 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 7 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 9 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 12 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactSignIn (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Anas | `mobile.signin.user` | Chooses who signs in. Offered only while nobody is signed in: a locked session belongs to its owner until they sign out. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 2 | Samer | `mobile.signin.user` | Chooses who signs in. Offered only while nobody is signed in: a locked session belongs to its owner until they sign out. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 3 | Back | `mobile.signin.back` | Back to the lock screen; what was typed is forgotten. | NEU (1.6, Definition im Entwurf, Freigabe offen) |
| 4 | Show password | `login.show` | Shows or hides the typed password while pressed. | vorhanden |
| 5 | Password of Layla | `login.password` | Password of the selected user; Enter signs in. A wrong password shows the error text under the field and keeps the field. | vorhanden |
| 6 | Sign in | `login.submit` | Signs in. | vorhanden |
| 7 | Use PIN | `login.method` | Switches the field to the other sign-in method the user has set up (PIN; fingerprint, face, voice only with the hardware). | vorhanden |

## TasksPerformance (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | العمليات | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 2 | الأداء | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 3 | الخدمات | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 4 | بدء التشغيل | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 5 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 6 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 7 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## TasksPerformancePhone (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Processes | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 2 | Performance | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 3 | Services | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 4 | Startup | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |

## CompactHomeLow (24)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الصفحة 1 | `mobile.page` | Shows this page of the app grid; a swipe sideways over the grid does the same, in reading direction. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 2 | الصفحة 2 | `mobile.page` | Shows this page of the app grid; a swipe sideways over the grid does the same, in reading direction. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 3 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 4 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 5 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 6 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 7 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | ابحث عن تطبيقات وملفات | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 9 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 12 | الطرفية | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 13 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 14 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 15 | Firefox | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 16 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 17 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 18 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 19 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 20 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 21 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 22 | التطبيقات الأخيرة | `mobile.recents` | Opens the recent apps; a swipe up from the bottom edge does the same. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 23 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |
| 24 | رجوع | `mobile.back` | One step back: closes the sheet or page on top; on the home screen it does nothing. | NEU (7.35, Definition im Entwurf, Freigabe offen) |

## SettingsNetworkShare (40)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المشاركة | `network.share` | Shares this device's internet at the chosen port, or ends it. The row says how it stands, or what is in the way (a router at that cable, no cable, Wi-Fi off, the port carries this device's own internet) – it goes on by itself once that is over. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 2 | منفذ الضيوف | `network.share.port` | The port the guests are at: every wired port but the one with the internet, and Wi-Fi cards that can be an access point. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 3 | افتح شبكتك أيضًا | `network.share.lan` | Guests may also reach the networks this device is in (the printer at home). Off: only the internet. This device itself they never reach. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 4 | التشغيل عند بدء الجهاز | `network.share.start` | Sharing starts with the device. Off: it ends when the device goes off. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 5 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 6 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 39 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 40 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## SettingsNetworkShareWifi (43)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Hide password | `network.share.password` | Shows the password a guest types, or hides it again. It is never shown unasked. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 2 | Change… | `network.share.wifi` | Asks for another name and password of the guests' Wi-Fi; what is left empty stays as it is. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 3 | Frequency band | `network.share.band` | Automatic, 2.4 GHz or 5 GHz. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 4 | Sharing | `network.share` | Shares this device's internet at the chosen port, or ends it. The row says how it stands, or what is in the way (a router at that cable, no cable, Wi-Fi off, the port carries this device's own internet) – it goes on by itself once that is over. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 5 | Port for the guests | `network.share.port` | The port the guests are at: every wired port but the one with the internet, and Wi-Fi cards that can be an access point. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 6 | Open your network as well | `network.share.lan` | Guests may also reach the networks this device is in (the printer at home). Off: only the internet. This device itself they never reach. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 7 | Turn on at start | `network.share.start` | Sharing starts with the device. Off: it ends when the device goes off. | NEU (8.1, Definition im Entwurf, Freigabe offen) |
| 8 | Search settings | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 9 | Wi-Fi | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | Network | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | Bluetooth | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | Displays | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | Sound | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | Power | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | Desktop and dock | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | Windows and workspaces | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | Appearance | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | Notifications | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | Search | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | Apps | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | Mouse and touchpad | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | Keyboard | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | Printers and scanners | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | Colour | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | Accessibility | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | Privacy and security | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | Sharing | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | Accounts | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | Users | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | Region and language | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | Date and time | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | Storage | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | Drivers and hardware | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | Updates | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | Backup | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | Mesh | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | Assistant | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | Cells and containers | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | Emergency | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | About | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 42 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 43 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |
