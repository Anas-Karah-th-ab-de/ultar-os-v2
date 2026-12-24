# Tafel-Entwürfe – Klickverzeichnis

**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),
nimmt ihre Klicks in `design/boards/actions.py`, `docs/referenz/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.
Gesamt: **1 Tafeln, 17 klickbare Elemente**, davon 1 neue Aktionen.

Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.

Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).

Status je Klick: **vorhanden** = Aktion steht schon in `docs/referenz/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).

| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |
|---|---|---|---|---|
| [InstallerRepair](vorschau/InstallerRepair.png) | P5.7 | Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen) | 17 | ENTWURF – Freigabe durch den Inhaber offen |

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
