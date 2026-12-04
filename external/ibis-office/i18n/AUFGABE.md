# Aufgabe: ein Stück der Oberflächentexte von Ultar Office ins Arabische übersetzen

Du bekommst einen Stück-Namen, z. B. `shell.003` (Handarbeit oder ein Agent; für ein lokales Modell: `run-local.py`).
Jede Zeile: `Nummer<TAB>englischer Text` (Menüs, Knöpfe, Dialoge einer Office-Anwendung: Textverarbeitung,
Tabellenkalkulation, Präsentation).

Schreibe die Datei `<Stück>.ar.txt` im selben Ordner: **dieselben Nummern in derselben Reihenfolge**, jede Zeile
`Nummer<TAB>arabischer Text`. Nichts sonst in der Datei, keine Erklärungen, keine Leerzeilen. Ändere keine andere Datei.

Regeln (eine Zeile, die sie bricht, wird verworfen):

1. Modernes Hocharabisch, kurz, so wie Microsoft Office auf Arabisch seine Menüs nennt.
2. Platzhalter in geschweiften Klammern (`{name}`, `{count}`, `{n}` …) bleiben **buchstabengleich** stehen.
3. Tastenkürzel-Zeichen (⌘ ⌃ ⌥ ⇧ und die Taste danach, z. B. `⌘B`, `⇧⌘J`) bleiben unverändert.
4. Ziffern immer 0–9, nie ٠١٢٣٤٥٦٧٨٩. Senkrechte Striche `|` bleiben in gleicher Zahl.
5. `ibisOffice`, Dateiendungen (`.docx`), Formelnamen (`SUM`, `VLOOKUP`), Formatnamen (`PDF`, `PNG`, `CSV`),
   Schriftnamen und Einheiten (`pt`, `cm`, `px`) bleiben lateinisch.
6. Kein Tabulator im Text, kein Zeilenumbruch. `…` am Ende bleibt.
7. Zeilen ohne Wörter (nur Zahlen/Zeichen wie `100%`) unverändert übernehmen.

Begriffe (einheitlich verwenden):
File ملف · Edit تحرير · View عرض · Insert إدراج · Format تنسيق · Tools أدوات · Help تعليمات · Home الشريط الرئيسي ·
Save حفظ · Save As حفظ باسم · Open فتح · Close إغلاق · Print طباعة · Undo تراجع · Redo إعادة · Cut قص · Copy نسخ ·
Paste لصق · Delete حذف · Find بحث · Replace استبدال · Select All تحديد الكل · Settings الإعدادات · Cancel إلغاء · OK موافق ·
Document مستند · Workbook مصنف · Sheet ورقة · Cell خلية · Row صف · Column عمود · Range نطاق · Formula صيغة ·
Slide شريحة · Presentation عرض تقديمي · Layout تخطيط · Theme نسق · Table جدول · Chart مخطط · Picture صورة ·
Shape شكل · Text Box مربع نص · Header رأس · Footer تذييل · Page صفحة · Paragraph فقرة · Font خط · Bold غامق ·
Italic مائل · Underline تسطير · Align محاذاة · Left يسار · Right يمين · Center توسيط · Justify ضبط · Border حد ·
Fill تعبئة · Comment تعليق · Track Changes تعقب التغييرات · Hyperlink ارتباط تشعبي · Zoom تكبير/تصغير ·
Merge دمج · Sort فرز · Filter تصفية · Pivot Table جدول محوري · Animation حركة · Transition انتقال ·
Update تحديث · Error خطأ · Warning تحذير
