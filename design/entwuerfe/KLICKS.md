# Tafel-Entwürfe – Klickverzeichnis

**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),
nimmt ihre Klicks in `design/boards/actions.py`, `docs/ui/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.
Gesamt: **3 Tafeln, 61 klickbare Elemente**, davon 13 neue Aktionen.

Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.

Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).

Status je Klick: **vorhanden** = Aktion steht schon in `docs/ui/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).

| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |
|---|---|---|---|---|
| [InstallerRepair](vorschau/InstallerRepair.png) | P5.7 | Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen) | 17 | ENTWURF – Freigabe durch den Inhaber offen |
| [EditorTabs](vorschau/EditorTabs.png) | 11.2 | Texteditor · dunkel · Arabisch: ein Reiter je Dokument (Punkt = ungespeichert, Schließen am Reiter), „+“, „Alle Reiter“ mit der Liste, wenn die Leiste zu schmal ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 23 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [EditorClosing](vorschau/EditorClosing.png) | 11.2 | Texteditor · hell · Englisch: Schließen des Fensters mit mehreren ungespeicherten Dokumenten, eine Frage für alle (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 21 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |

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
