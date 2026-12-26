app.backup.name = النسخ الاحتياطي
app.backup.desc = ملفاتك مشفّرة على قرص، مع إصداراتها السابقة
backup.home = النسخ الاحتياطي
backup.empty.title = لا نسخة احتياطية بعد
backup.empty.message = تُحفَظ ملفاتك مشفّرةً على قرص، وتبقى إصداراتها السابقة إن حُذف شيء أو كُتب فوقه.
backup.setup = إعداد نسخة احتياطية
backup.setup.drive = القرص
backup.setup.free = {size} متاحة
backup.setup.small = صغير جدًا: المتاح {size}، والمطلوب {needs}
backup.setup.choose = اختر قرصًا من الأعلى.
backup.setup.all_small = لا قرص بسعة كافية. ألغِ تحديد شيء في الأعلى أو صِل قرصًا أكبر.
backup.setup.nothing = حدّد في الأعلى ما تريد نسخه.
backup.setup.none = لا قرص موصول
backup.setup.none_what = صِل ذاكرة USB أو قرصًا صلبًا، فيظهر هنا تلقائيًا إن كانت الكتابة عليه ممكنة.
backup.words = عبارة المرور
backup.words.again = عبارة المرور مرة أخرى
backup.setup.hint = الأفضل بضع كلمات يسهل تذكّرها. لن تحتاج إليها ثانيةً على هذا الجهاز، بل على أي جهاز آخر.
backup.setup.lost = بدون عبارة المرور تضيع النسخة الاحتياطية
backup.setup.lost_what = لا أحد يستطيع إعادة تعيينها. اكتبها واحفظها بعيدًا عن القرص.
backup.setup.short = {least} أحرف على الأقل
backup.setup.differ = هذه لا تطابق ما كُتب أعلاه
backup.setup.go = إنشاء ونسخ
backup.back = رجوع
backup.other = فتح نسخة موجودة
backup.other.title = فتح نسخة احتياطية موجودة
backup.other.which = النسخة الاحتياطية
backup.other.name = المجلد {name}
backup.other.none = لم يُعثر على نسخة احتياطية
backup.other.none_what = صِل القرص الذي توجد عليه، فتظهر هنا تلقائيًا.
backup.other.empty = أدخل عبارة مرور هذه النسخة
backup.other.go = فتح
backup.another = إعداد نسخة أخرى
backup.never = لا إصدار من ملفاتك بعد.
backup.last = آخر نسخ: {when}
backup.last.files = {count ->
    [zero] لا ملفات
    [one] ملف واحد
    [two] ملفان
    [few] {count} ملفات
    [many] {count} ملفًا
   *[other] {count} ملف
}
backup.last.added = جديد على القرص: {size}
backup.last.unread = {count ->
    [zero] قُرئت كل الملفات
    [one] تعذّرت قراءة ملف واحد وهو ناقص في هذا الإصدار
    [two] تعذّرت قراءة ملفين وهما ناقصان في هذا الإصدار
    [few] تعذّرت قراءة {count} ملفات وهي ناقصة في هذا الإصدار
    [many] تعذّرت قراءة {count} ملفًا وهي ناقصة في هذا الإصدار
   *[other] تعذّرت قراءة {count} ملف وهي ناقصة في هذا الإصدار
}
backup.failed = بعد ذلك لم ينجح النسخ
backup.elsewhere = يجري النسخ الآن في الخلفية
backup.drive.there = القرص: {drive}، موصول
backup.drive.away = القرص {drive} غير موصول
backup.drive.connect = صِله لتنسخ أو لتستعيد ملفات.
backup.now = النسخ الاحتياطي الآن
backup.versions = استعادة ملفات
backup.check = فحص
backup.check.whole = قُرئ كل شيء وقورن: النسخة الاحتياطية سليمة
backup.done = {count ->
    [zero] لم يكن هناك ملف للنسخ
    [one] نُسخ ملف واحد
    [two] نُسخ ملفان
    [few] نُسخت {count} ملفات
    [many] نُسخ {count} ملفًا
   *[other] نُسخ {count} ملف
}
backup.auto = تلقائيًا
backup.auto.off = متوقف. لا يُنسخ شيء إلا عندما تطلب.
backup.auto.hour = كل ساعة ما دام القرص موصولًا.
backup.auto.day = كل يوم عند {time}. إن لم يكن القرص موصولًا حينها فعندما يعود.
backup.auto.week = كل أسبوع عند {time}. إن لم يكن القرص موصولًا حينها فعندما يعود.
backup.auto.keep = {count ->
    [zero] لا يبقى أي إصدار.
    [one] يبقى أحدث إصدار فقط.
    [two] يبقى أحدث إصدارين.
    [few] تبقى أحدث {count} إصدارات.
    [many] يبقى أحدث {count} إصدارًا.
   *[other] يبقى أحدث {count} إصدار.
}
backup.auto.settings = الإعدادات
backup.what = ما يُنسخ
backup.what.not = لا تشمل بيانات التطبيقات ولا البرامج ولا الإعدادات.
backup.area.documents = المستندات
backup.area.media-pictures = الصور
backup.area.media-videos = الفيديو
backup.area.media-music = الموسيقى
backup.area.desktop = سطح المكتب
backup.area.downloads = التنزيلات
backup.area.home = المجلد الشخصي
backup.area.other = مجلد آخر
backup.others = أجهزة أخرى
backup.others.what = تبقى إصدارات الأجهزة الأخرى حتى تزيلها. وإن أُعِدّ هذا الجهاز من جديد فإصداراته السابقة هنا أيضًا.
backup.others.nameless = جهاز بلا اسم
backup.others.span = {from} إلى {to}
backup.others.sized = {count ->
    [zero] لا إصدارات
    [one] إصدار واحد من {when}، {size}
    [two] إصداران من {when}، أحدثهما {size}
    [few] {count} إصدارات من {when}، أحدثها {size}
    [many] {count} إصدارًا من {when}، أحدثها {size}
   *[other] {count} إصدار من {when}، أحدثها {size}
}
backup.others.has = {count ->
    [zero] لا إصدارات
    [one] إصدار واحد من {when}
    [two] إصداران من {when}
    [few] {count} إصدارات من {when}
    [many] {count} إصدارًا من {when}
   *[other] {count} إصدار من {when}
}
backup.others.remove = إزالة
backup.others.ask = إزالة إصدارات {device}؟
backup.others.ask_what = {count ->
    [zero] لا يُحذف شيء.
    [one] يُحذف إصدار واحد من {when}، ولا تمكن بعدها استعادة شيء منه. تبقى إصدارات هذا الجهاز.
    [two] يُحذف إصداران من {when}، ولا تمكن بعدها استعادة شيء منهما. تبقى إصدارات هذا الجهاز.
    [few] تُحذف {count} إصدارات من {when}، ولا تمكن بعدها استعادة شيء منها. تبقى إصدارات هذا الجهاز.
    [many] يُحذف {count} إصدارًا من {when}، ولا تمكن بعدها استعادة شيء منها. تبقى إصدارات هذا الجهاز.
   *[other] يُحذف {count} إصدار من {when}، ولا تمكن بعدها استعادة شيء منها. تبقى إصدارات هذا الجهاز.
}
backup.others.keep = إبقاء
backup.others.gone = {count ->
    [zero] لم يُزَل أي إصدار
    [one] أُزيل إصدار واحد
    [two] أُزيل إصداران
    [few] أُزيلت {count} إصدارات
    [many] أُزيل {count} إصدارًا
   *[other] أُزيل {count} إصدار
}
backup.versions.title = استعادة ملفات
backup.versions.which = الإصدار
backup.versions.size = {size}
backup.versions.of = {size}، من {device}
backup.versions.folder = ماذا
backup.versions.where = تُحفظ الملفات في مجلد جديد ضمن مستنداتك، ويبقى ما فيها كما هو.
backup.versions.go = استعادة
backup.back.done = استُعيدت إلى المستندات: {folder}
backup.run.create = يجري إنشاء النسخة الاحتياطية
backup.run.open = يجري فتح النسخة الاحتياطية
backup.run.run = يجري نسخ الملفات
backup.run.restore = تجري استعادة الملفات
backup.run.check = يجري فحص النسخة الاحتياطية
backup.run.forget = تجري إزالة الإصدارات
backup.run.bar = التقدّم
backup.run.what = أبقِ القرص موصولًا وهذه النافذة مفتوحة.
backup.run.stop = إلغاء
backup.run.stopping = يجري الإلغاء
backup.close.title = ما زال العمل جاريًا
backup.close.what = الإغلاق يلغيه، وتبقى الإصدارات الموجودة كما هي.
backup.close.quit = إلغاء وإغلاق
backup.close.on = مواصلة العمل
backup.fault.passphrase = عبارة المرور لا تناسب هذه النسخة
backup.fault.drive = لم يعد القرص يستجيب. صِله من جديد.
backup.fault.full = القرص ممتلئ
backup.fault.damaged = النسخة الاحتياطية تالفة. أعِدّ نسخة جديدة، ويفضَّل على قرص آخر.
backup.fault.stopped = أُلغي
backup.fault.busy = يجري نسخ آخر الآن. حاول بعد قليل.
backup.fault.files = تعذّرت الكتابة على هذا الجهاز أو أن النسخة تالفة. «فحص» يبيّن إن كانت سليمة.
backup.fault.memory = الذاكرة المتاحة الآن لا تكفي. أغلِق بعض التطبيقات ثم حاول من جديد.
