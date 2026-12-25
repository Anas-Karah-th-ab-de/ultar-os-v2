# Tafel-Entwürfe – Klickverzeichnis

**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),
nimmt ihre Klicks in `design/boards/actions.py`, `docs/ui/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.
Gesamt: **29 Tafeln, 392 klickbare Elemente**, davon 72 neue Aktionen.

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
| [SysDriveUnlock](vorschau/SysDriveUnlock.png) | 9.9b | Systemdialog · dunkel · Arabisch: ein verschlüsseltes Laufwerk wird eingesteckt oder gewählt; ein falsches Kennwort wird am Feld gesagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 3 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SysDrivePassword](vorschau/SysDrivePassword.png) | 9.9b | Systemdialog · hell · Englisch: neues Kennwort beim Verschlüsseln, zweimal, mindestens 8 Zeichen; das Kennwort sieht nur der Laufwerksdienst (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactDriveUnlock](vorschau/CompactDriveUnlock.png) | 9.9b | Handy · dunkel · Arabisch: dieselbe Frage als Blatt von unten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactDrivePassword](vorschau/CompactDrivePassword.png) | 9.9b | Handy · hell · Englisch: neues Kennwort eines Laufwerks (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksLocked](vorschau/DisksLocked.png) | 9.9b | Datenträger · dunkel · Arabisch: verschlüsselter Stick und verschlüsselte Partition eines anderen Systems (nur lesbar) mit „Entsperren…“ (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksFormatSecret](vorschau/DisksFormatSecret.png) | 9.9b · 9.13 | Datenträger · Formatieren · hell · Englisch: „Mit Kennwort verschlüsseln“ (LUKS2); war das Laufwerk verschlüsselt, wird zuerst sein Schlüssel zerstört (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksPartitions](vorschau/DisksPartitions.png) | 9.13 | Datenträger · dunkel · Arabisch: jede Platte mit Zustand (SMART/NVMe), Partitionen und freiem Platz; die Platte, von der Ultar OS läuft, wird gezeigt und nicht geändert (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksCreate](vorschau/DisksCreate.png) | 9.13 | Datenträger · hell · Englisch: neue Partition mit Name, Größe, Dateisystem und Verschlüsselung; was nicht passt, steht am Feld (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksDelete](vorschau/DisksDelete.png) | 9.13 | Datenträger · dunkel · Arabisch: vor jedem Verlust eine Frage mit dem, was verloren geht; danach der Verwalter im Systemdialog (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksErase](vorschau/DisksErase.png) | 9.9a | Datenträger · hell · Englisch: ganze Platte sicher löschen – angeboten wird nur, was diese Platte kann; nie für die Startplatte oder eine mit den Daten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 14 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [DisksWork](vorschau/DisksWork.png) | 9.9a · 9.13 | Datenträger · dunkel · Arabisch: eine Änderung läuft – Fortschritt an der Platte, solange ohne ihre Knöpfe; das Ergebnis steht danach an derselben Stelle (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 5 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ExplorerLocked](vorschau/ExplorerLocked.png) | 9.9b | Dateien · hell · Englisch: ein gesperrtes Laufwerk steht mit Schloss in der Seitenleiste und als Kachel; ein Klick fragt nach dem Kennwort (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 18 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [FilesPack](vorschau/FilesPack.png) | 9.8b | Dateien · „Packen…“ · dunkel · Arabisch: Name, Art mit einem Satz dazu, Kennwort zweimal, Aufteilen; „Als zip packen“ bleibt der schnelle Weg ohne Frage (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 32 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactFilesPack](vorschau/CompactFilesPack.png) | 9.8b | Dateien am Handy · hell · Englisch: dieselbe Frage; ist das Fenster niedriger, rollen die Angaben und die Knöpfe bleiben stehen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 9 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [SharedFolders](vorschau/SharedFolders.png) | 9.3 | Dateien · dunkel · Arabisch: „Freigegebene Ordner“ nach Empfängern getrennt, mit dem, was eine Freigabe dort bedeutet; neu kopieren, Beenden; ein verschwundenes Original wird gesagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 32 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [ShareWith](vorschau/ShareWith.png) | 9.3 | Dateien · hell · Englisch: „Freigeben für ▸“ hakt an, wer das Element schon hat – noch einmal gewählt endet die Freigabe; „Alle Freigaben“ führt auf die Seite (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 43 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactFiles](vorschau/CompactFiles.png) | 9.3 | Dateien am Handy · dunkel · Arabisch: Titel mit ganzem Namen, Suche in einer eigenen Zeile, „Mehr“ mit dem Menü des Ordners; ein Tipp öffnet, gehalten kommt das Menü (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 18 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactSharedFolders](vorschau/CompactSharedFolders.png) | 9.3 | Dateien am Handy · hell · Englisch: „Freigegebene Ordner“ ohne Freigabe sagt, wie es geht, und führt zu einem Ordner (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 6 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactPicker](vorschau/CompactPicker.png) | 9.2b | Dateiauswahl am Handy · hell · Englisch: der Rahmen nennt die App, die fragt; sie bekommt nur die gewählte Datei; Abbrechen und Auswählen in Daumennähe (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |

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

## SysDriveUnlock (3)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | فتح القفل | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | كلمة مرور الذاكرة | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |

## SysDrivePassword (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | Encrypt | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | New password | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | Repeat the password | `drive.repeat` | System dialog, a new password: typed once more; a difference or less than 8 characters is said below the field. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |

## CompactDriveUnlock (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | كلمة مرور الذاكرة | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | فتح القفل | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | إلغاء | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 5 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactDrivePassword (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | New password | `drive.password` | System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 2 | Repeat the password | `drive.repeat` | System dialog, a new password: typed once more; a difference or less than 8 characters is said below the field. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | Encrypt | `drive.go` | Opens the drive with the password, or encrypts it with the new one. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | Cancel | `drive.cancel` | Nothing is opened or encrypted; the drive stays as it is. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 5 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 6 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## DisksLocked (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إخراج STICK | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 2 | فتح قفل ذاكرة USB بسعة 64.0 غيغابايت | `disks.unlock` | The system dialog asks for the password of the encrypted drive; after it the drive is mounted. A partition of another system is only read. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 3 | فتح قفل قرص بسعة 500.0 غيغابايت | `disks.unlock` | The system dialog asks for the password of the encrypted drive; after it the drive is mounted. A partition of another system is only read. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 4 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 5 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 7 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksFormatSecret (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Name of the storage | `disks.format.name` | Name of the new file system (FAT32 at most 11 characters, exFAT 15, ext4 16); an error text below the field says what does not fit. | vorhanden |
| 2 | exFAT | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 3 | ext4 | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 4 | Encrypt with a password | `disks.format.encrypt` | The new file system lies in an encrypted partition; the system dialog asks for the new password. Off: as before. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 5 | Cancel | `disks.format.cancel` | Closes the dialog; nothing is written. | vorhanden |
| 6 | Format | `disks.format.go` | Formats after this question; the window shows the progress in percent. | vorhanden |
| 7 | Drives | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | Partitions | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 10 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 11 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksPartitions (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المزيد عن Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | إنشاء قسم… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | إعادة التقسيم… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 4 | محو آمن… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 5 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 7 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 8 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 9 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksCreate (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Name | `disks.change.name` | The name of the partition as the lists show it. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | Size in GB | `disks.change.size` | The size in GB with the sign for decimals of the person’s language; what does not fit is said below the field. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | exFAT | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 4 | ext4 | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | vorhanden |
| 5 | Encrypt with a password | `disks.format.encrypt` | The new file system lies in an encrypted partition; the system dialog asks for the new password. Off: as before. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 6 | Cancel | `disks.change.cancel` | Closes the question; nothing is changed. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 7 | Create | `disks.change.go` | Goes on to the administrator in the system dialog; only then the drive service changes the disk. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | More about Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | New partition… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 10 | Set up anew… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 11 | Erase securely… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 12 | Drives | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 13 | Partitions | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 14 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 15 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksDelete (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء | `disks.change.cancel` | Closes the question; nothing is changed. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | حذف | `disks.change.go` | Goes on to the administrator in the system dialog; only then the drive service changes the disk. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | المزيد عن Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 4 | إنشاء قسم… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 5 | إعادة التقسيم… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | محو آمن… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 7 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 10 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 11 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksErase (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | The disk erases itself | `disks.erase.way` | The disk erases itself, throws its key away, or is overwritten; only what this disk can do is offered. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 2 | Destroy the key | `disks.erase.way` | The disk erases itself, throws its key away, or is overwritten; only what this disk can do is offered. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 3 | Overwrite | `disks.erase.way` | The disk erases itself, throws its key away, or is overwritten; only what this disk can do is offered. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 4 | Cancel | `disks.change.cancel` | Closes the question; nothing is changed. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 5 | Erase | `disks.change.go` | Goes on to the administrator in the system dialog; only then the drive service changes the disk. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 6 | More about Bilder | `disks.part.more` | The menu of one partition: rename, enlarge into the free space behind it, delete. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 7 | New partition… | `disks.part.create` | Asks for name, size, file system and encryption of a new partition in this free space. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 8 | Set up anew… | `disks.disk.table` | Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 9 | Erase securely… | `disks.disk.erase` | Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on. | NEU (9.9a, Definition im Entwurf, Freigabe offen) |
| 10 | Drives | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 11 | Partitions | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksWork (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | المحركات | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 2 | الأقسام | `disks.page` | The drives, or the partitions of every disk (arrow keys change the tab). | NEU (9.13, Definition im Entwurf, Freigabe offen) |
| 3 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 4 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 5 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ExplorerLocked (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Home folder | `files.place` | Opens the place in this window. | vorhanden |
| 2 | Documents | `files.place` | Opens the place in this window. | vorhanden |
| 3 | Eject STICK | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 4 | STICK | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 5 | USB drive 64.0 GB | `files.locked` | An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 6 | Trash | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 7 | This device | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 8 | Unlock USB drive 64.0 GB | `files.locked` | An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here. | NEU (9.9b, Definition im Entwurf, Freigabe offen) |
| 9 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 10 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 11 | New folder | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 12 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 13 | Show as list | `files.view` | Switches the folder between grid and list. | vorhanden |
| 14 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 15 | Search everywhere | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 16 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 17 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 18 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## FilesPack (32)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | عطلة | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 2 | رسالة.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 3 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 4 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 5 | ابحث هنا | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 6 | أين يُبحث | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | vorhanden |
| 7 | عرض كقائمة | `files.view` | Switches the folder between grid and list. | vorhanden |
| 8 | جزء المعاينة | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 9 | جهتان متجاورتان | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 10 | المجلد الرئيسي | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 11 | المستندات | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 12 | البداية | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 13 | هذا الجهاز | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 14 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 15 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 16 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 17 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 18 | إخراج ذاكرة KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 19 | ذاكرة KINGSTON | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 20 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 21 | إلغاء | `files.pack.cancel` | Closes the question; nothing is packed. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 22 | ضغط | `files.pack.go` | Packs in the background with progress and Cancel; what breaks off leaves nothing. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 23 | ZIP | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 24 | 7z | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 25 | tar.zst | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 26 | التقسيم | `files.pack.parts` | One archive, or parts of 100 MB, 700 MB, 1 GB or just below 4 GB. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 27 | اسم الأرشيف | `files.pack.name` | The name of the archive without its ending; a name that is taken gets a number. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 28 | كلمة المرور (اختياري) | `files.pack.password` | Encrypts the archive (AES-256). A kind that cannot be encrypted has no field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 29 | تكرار كلمة المرور | `files.pack.repeat` | The password once more; a difference is said below the field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 30 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 31 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 32 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactFilesPack (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `files.pack.cancel` | Closes the question; nothing is packed. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 2 | Compress | `files.pack.go` | Packs in the background with progress and Cancel; what breaks off leaves nothing. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 3 | ZIP | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 4 | 7z | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 5 | tar.zst | `files.pack.kind` | ZIP, 7z or tar.zst; each says what it is good for. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 6 | Split | `files.pack.parts` | One archive, or parts of 100 MB, 700 MB, 1 GB or just below 4 GB. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 7 | Name of the archive | `files.pack.name` | The name of the archive without its ending; a name that is taken gets a number. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 8 | Password (optional) | `files.pack.password` | Encrypts the archive (AES-256). A kind that cannot be encrypted has no field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |
| 9 | Repeat the password | `files.pack.repeat` | The password once more; a difference is said below the field. | NEU (9.8b, Definition im Entwurf, Freigabe offen) |

## SharedFolders (32)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | نسخ من جديد: عقود | `files.share.again` | The app gets the item as it is now, under the same name. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 2 | إنهاء مشاركة عقود | `files.share.stop` | Ends the share: an app’s copy is removed at once, a device sees the item no longer. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 3 | عقود | `files.share.item` | Shows the shared item in its folder; one that is gone the folder it lay in. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 4 | إنهاء مشاركة عقود | `files.share.stop` | Ends the share: an app’s copy is removed at once, a device sees the item no longer. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 5 | عقود | `files.share.item` | Shows the shared item in its folder; one that is gone the folder it lay in. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 6 | إنهاء مشاركة ميزانية 2027.xlsx | `files.share.stop` | Ends the share: an app’s copy is removed at once, a device sees the item no longer. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 7 | ميزانية 2027.xlsx | `files.share.item` | Shows the shared item in its folder; one that is gone the folder it lay in. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 8 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 9 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 10 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 11 | جزء المعاينة | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 12 | عرض كقائمة | `files.view` | Switches the folder between grid and list. | vorhanden |
| 13 | جهتان متجاورتان | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 14 | بحث في كل مكان | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 15 | البداية | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 16 | هذا الجهاز | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 17 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 18 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 19 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 20 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 21 | إخراج ذاكرة KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 22 | ذاكرة KINGSTON | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 23 | برامج Linux | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 24 | Notepad++ | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 25 | Signal | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 26 | حاوية web-dev | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 27 | المجلدات المشتركة | `files.shared` | Opens the shared folders: folders that several areas see at the same time. | vorhanden |
| 28 | KM One | `files.peer` | Opens what a paired device shares through Mesh; a device that is not connected is shown disabled. | vorhanden |
| 29 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 30 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 31 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 32 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ShareWith (43)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Open | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 2 | Cut | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 3 | Copy | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 4 | Rename | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | Move to the Trash | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | Compress as zip | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | Compress… | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 8 | Send to | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 9 | Share with | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 10 | Properties | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 11 | mousepad | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 12 | KM One | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 13 | Laptop | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 14 | All shares | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 15 | Contracts | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | Budget 2027.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 18 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 19 | Search here | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 20 | Search where | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | vorhanden |
| 21 | Show as list | `files.view` | Switches the folder between grid and list. | vorhanden |
| 22 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 23 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 24 | Home folder | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 25 | Documents | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | vorhanden |
| 26 | Start | `files.start` | Opens the start page: pinned folders and recently used files. | vorhanden |
| 27 | This device | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 28 | Home folder | `files.place` | Opens the place in this window. | vorhanden |
| 29 | Documents | `files.place` | Opens the place in this window. | vorhanden |
| 30 | Downloads | `files.place` | Opens the place in this window. | vorhanden |
| 31 | Pictures | `files.place` | Opens the place in this window. | vorhanden |
| 32 | Eject KINGSTON drive | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 33 | KINGSTON drive | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 34 | Linux programs | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 35 | Notepad++ | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 36 | Signal | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 37 | Container web-dev | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | vorhanden |
| 38 | Shared folders | `files.shared` | Opens the shared folders: folders that several areas see at the same time. | vorhanden |
| 39 | KM One | `files.peer` | Opens what a paired device shares through Mesh; a device that is not connected is shown disabled. | vorhanden |
| 40 | Trash | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 41 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 42 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 43 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactFiles (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مجلد جديد | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 2 | لصق | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 3 | تحديد الكل | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 4 | تراجع | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | الخصائص | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | عرض كقائمة | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | إظهار الملفات المخفية | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 8 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 9 | الأماكن | `files.places` | A phone’s way to every place: the menu holds what the sidebar of a wide window shows. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 10 | بحث | `files.search.open` | A phone: shows the search field in a row of its own and types into it; again: puts it and its text away. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 11 | المزيد | `files.more` | A phone: the menu of the folder (new folder, paste, select all, as a list, hidden files, properties). | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 12 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 13 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 14 | المكتب.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 15 | رسالة.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 18 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactSharedFolders (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 2 | Places | `files.places` | A phone’s way to every place: the menu holds what the sidebar of a wide window shows. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 3 | Search | `files.search.open` | A phone: shows the search field in a row of its own and types into it; again: puts it and its text away. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 4 | Open Documents | `files.place` | Opens the place in this window. | vorhanden |
| 5 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 6 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactPicker (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `files.pick.cancel` | The app gets nothing. | NEU (9.2b, Definition im Entwurf, Freigabe offen) |
| 2 | Choose | `files.pick.choose` | Hands the chosen file to the app named in the bar; the app gets this one file and nothing else. | NEU (9.2b, Definition im Entwurf, Freigabe offen) |
| 3 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 4 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 5 | Places | `files.places` | A phone’s way to every place: the menu holds what the sidebar of a wide window shows. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 6 | Search | `files.search.open` | A phone: shows the search field in a row of its own and types into it; again: puts it and its text away. | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 7 | More | `files.more` | A phone: the menu of the folder (new folder, paste, select all, as a list, hidden files, properties). | NEU (9.3, Definition im Entwurf, Freigabe offen) |
| 8 | Contracts | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 9 | Office.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 10 | Letter.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 11 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |
