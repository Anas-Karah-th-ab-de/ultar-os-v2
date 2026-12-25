# ultar-editor – نصوص محرر النصوص (العربية هي المرجع)
app.editor.name = محرر النصوص
app.editor.desc = اكتب الملاحظات وملفات الإعداد والبرمجة بالعربية والإنجليزية.
editor.untitled = مستند جديد
editor.text = نص المستند
editor.new = جديد
editor.save = حفظ
editor.undo = تراجع
editor.redo = إعادة
editor.status = سطر {line}، عمود {col}
editor.saved = حُفظ «{name}»
editor.saving = يجري حفظ «{name}» …
editor.saving.close = يجري حفظ «{name}»، ثم يُغلق …
editor.saving.many = {count ->
    [zero] لا ملفات قيد الحفظ
    [one] يجري حفظ ملف واحد …
    [two] يجري حفظ ملفين …
    [few] يجري حفظ {count} ملفات …
    [many] يجري حفظ {count} ملفًا …
   *[other] يجري حفظ {count} ملف …
}
editor.saving.many.close = {count ->
    [zero] لا ملفات قيد الحفظ، ثم الإغلاق
    [one] يجري حفظ ملف واحد، ثم الإغلاق …
    [two] يجري حفظ ملفين، ثم الإغلاق …
    [few] يجري حفظ {count} ملفات، ثم الإغلاق …
    [many] يجري حفظ {count} ملفًا، ثم الإغلاق …
   *[other] يجري حفظ {count} ملف، ثم الإغلاق …
}
editor.save_failed = تعذّر حفظ «{name}»: {reason}
editor.open_failed = تعذّر فتح الملف: {reason}
editor.too_big = الملف أكبر من أن يُفتح هنا (الحد {mb} ميغابايت)
editor.ask.title = حفظ التغييرات في «{name}»؟
editor.ask.message = إن لم تحفظ تضيع التغييرات.
editor.ask.save = حفظ
editor.ask.discard = عدم الحفظ
editor.ask.cancel = إلغاء
editor.name.title = حفظ باسم
editor.name.field = اسم الملف (في المستندات)
editor.name.ok = حفظ
editor.reason.denied = لا يُسمح بالكتابة هنا
editor.reason.missing = الملف أو المجلد غير موجود
editor.reason.exists = يوجد ملف بهذا الاسم
editor.reason.name = اسم غير صالح
editor.reason.io = خطأ في القراءة أو الكتابة
editor.open = فتح
editor.find = بحث
editor.close = إغلاق
editor.find.title = بحث واستبدال
editor.find.field = ابحث عن
editor.replace.field = استبدل بـ
editor.find.case = مطابقة حالة الأحرف
editor.find.prev = السابق
editor.find.next = التالي
editor.find.replace = استبدال
editor.find.replace_all = استبدال الكل
editor.find.replaced = تم الاستبدال: {n}
editor.find.count = عدد النتائج: {n}
editor.spell = الإملاء
editor.spell.title = الإملاء
editor.spell.unknown = ليست في القاموس: {word}
editor.spell.no_suggestion = لا اقتراح
editor.spell.ignore = تجاهل
editor.spell.skip = تخطٍّ
editor.spell.missing = لا قواميس مثبّتة
editor.spell.done = انتهى التدقيق الإملائي
editor.outside.title = تغيّر «{name}» منذ فتحه هنا
editor.outside.message = كتب برنامج آخر هذا الملف بعد أن فُتح هنا. إن استبدلته ضاعت تغييراته؛ وإن حفظت نسخةً بقي كما هو.
editor.outside.overwrite = استبدال الملف
editor.outside.copy = حفظ نسخة
editor.outside.copied = حُفظت نسخة باسم «{name}»، وبقي الملف المتغيّر كما هو
editor.save_as = حفظ باسم
editor.find.regex = تعبير نمطي
editor.find.invalid = التعبير غير صالح
editor.recover.title = استعادة تغييرات غير محفوظة؟
editor.recover.message = وُجدت نسخة فيها تغييرات لم تُحفظ، ربما بسبب إغلاق غير متوقع. يبقى الملف نفسه كما هو إلى أن تحفظ.
editor.recover.ok = استعادة
editor.recover.discard = تجاهل النسخة
editor.recover.done = استُعيدت التغييرات غير المحفوظة

# علامات التبويب والجلسة (اللوحة EditorTabs، OFFEN-PLAN 11.2)
editor.tab.new = علامة تبويب جديدة
editor.tab.close = إغلاق «{name}»
editor.tab.all = كل علامات التبويب
editor.tab.unsaved = {name}، غير محفوظ
editor.tab.full = لا يمكن فتح أكثر من {n} مستنداً هنا في الوقت نفسه
editor.ask.many.title = حفظ التغييرات؟
editor.ask.many.save = حفظ الكل
editor.session.gone = لم يُفتح من جديد: {names}

# The menu of the text (secondary click); another device's entry (OFFEN-PLAN 6.10)
