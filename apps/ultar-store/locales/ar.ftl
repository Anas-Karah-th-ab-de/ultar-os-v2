# متجر Ultar – النصوص العربية (المرجع؛ APP-RULES §1: العربية أولاً)
# كل نص ظاهر في الألواح Store وSurfaceStates وCompactStore وCompactStoreApp هنا بالحرف.

app.store.name = متجر Ultar
app.store.desc = استكشف التطبيقات والمكوّنات وثبّتها وحدّثها؛ الكتالوج محلي وموقَّع ويعمل بلا إنترنت.

# عنوان النافذة والواجهة العامة
store.window.title = متجر Ultar
store.search.placeholder = ابحث عن تطبيق أو نوع ملف
store.search.aria = ابحث عن تطبيق أو نوع ملف

# مناطق المتجر (تنقّل سطح المكتب + تبويبات الهاتف + قائمة «أقسام أخرى»)
store.area.discover = استكشاف
store.area.categories = التصنيفات
store.area.installed = المثبَّتة
store.area.updates = التحديثات
store.area.install-file = تثبيت من ملف
store.area.offline-sources = مصادر بلا إنترنت
store.area.account = الحساب
store.aria.more-areas = أقسام أخرى: تثبيت من ملف، مصادر بلا إنترنت، الحساب

# الصفحة الرئيسية
store.discover.title = استكشاف
store.section.components = مكوّنات من Ultar
store.section.components.desc = أضِف أجزاء النظام أو احذفها في أي وقت. الحذف لا يترك شيئاً خلفه.
store.section.categories = التصنيفات
store.section.categories.desc = كل ما في المتجر مرتّب حسب موضوعه.

# البطاقات
store.badge.installed = مثبَّت
store.badge.not-installed = غير مثبَّت
store.badge.update = تحديث متوفّر
store.badge.chosen = اخترته
store.badge.no-package = لا حزمة له بعد
store.badge.running = جارٍ التثبيت…
store.card.install = تثبيت…
store.chosen.title = {count ->
    [zero] كل ما اخترته عند التثبيت مثبَّت
    [one] مكوّن واحد اخترته عند التثبيت لم يُثبَّت بعد
    [two] مكوّنان اخترتهما عند التثبيت لم يُثبَّتا بعد
    [few] {count} مكوّنات اخترتها عند التثبيت لم تُثبَّت بعد
    [many] {count} مكوّناً اخترتها عند التثبيت لم تُثبَّت بعد
   *[other] {count} مكوّن اخترتها عند التثبيت لم تُثبَّت بعد
}
store.chosen.message = تجدها في الأسفل بعلامة «اخترته»: افتح صفحة المكوّن لتثبيته مع صلاحياته.
store.chosen.message-absent = تجدها في الأسفل بعلامة «اخترته»: افتح صفحة المكوّن لتثبيته مع صلاحياته. لا حزمة بعد في هذا المصدر لما يلي: {names}.
store.chosen.absent.title = ليس لما اخترته عند التثبيت حزمة هنا بعد
store.chosen.absent.message = {names}: لا يمكن تثبيته من هذا المصدر الآن. حين تتوفّر حزمته ستجد هنا زرّ تثبيته.
store.open = فتح
store.aria.open = فتح {name}
store.aria.details = {name}: التفاصيل
store.publisher.verified = {publisher} · موثَّق
store.publisher.unverified = {publisher} · غير موثَّق
store.publisher.verified_from = {publisher} · {source} · موثَّق
store.publisher.unverified_from = {publisher} · {source} · غير موثَّق
store.note.sizes = — = تُحسب الأحجام عند التشغيل؛ لا قيمة لها في المواصفة.
store.note.discover = — = حجم غير معروف. التثبيت والإزالة في صفحة التطبيق.
store.size.unknown = —

# صفحة التطبيق
store.app.install = تثبيت
store.app.unavailable = غير متوفّر بعد في هذا المصدر.
store.unknown.title = لم يُعثر على «{name}»
store.unknown.not-listed = هذا التطبيق ليس في كتالوج هذا المصدر، وليس مثبَّتًا على هذا الجهاز. ربما تغيّر اسمه أو سُحب من المتجر. ابحث في «استكشاف»، أو استخدم مصدرًا بلا إنترنت.
store.unknown.unreached = لا يستجيب خادم المتجر الآن، وهذا التطبيق ليس في آخر نسخة من الكتالوج. تحقّق من الاتصال وأعد المحاولة، أو استخدم مصدرًا بلا إنترنت.
store.app.update = تحديث
store.app.remove = إزالة
store.app.cancel = إلغاء
store.app.busy = ممكن بعد انتهاء التثبيت أو التحديث أو الإزالة الجارية.
store.app.size = الحجم
store.app.size.system = جزء من النظام
store.app.size.data = بياناتك: {size}
store.app.version = الإصدار
store.app.source = المصدر
store.app.permissions = الصلاحيات بلغة واضحة
store.app.permissions-hint = لا يسأل المتجر عند التثبيت إذا كانت الصلاحيات هي المعروضة هنا فقط.
store.app.requires = يحتاج
store.app.requires-note = {name} غير مثبَّت؛ ثبّته أولاً من صفحته.
store.app.requires.not-offered = مكوّن لا يعرضه هذا الكتالوج
store.app.installed-version = الإصدار المثبَّت: {version}
store.app.description = الوصف
store.app.changes = التغييرات
store.app.changes.empty = لا سجلّ تغييرات في هذا الكتالوج.
store.note.app-page = — = غير معروف.
store.app.free-space = مساحة حرة مطلوبة عند التشغيل
store.progress.preparing = جارٍ التحضير…
store.progress.percent = {percent}٪
store.progress.loading = جارٍ التنزيل… {percent}٪
store.progress.installing = جارٍ التثبيت… {percent}٪

# البحث
store.search.no-results = لا نتائج لـ «{query}»
store.search.no-results-hint = جرّب اسماً آخر أو نوع ملف مثل {ext}.
store.search.clear = مسح البحث
store.search.results = نتائج البحث عن «{query}»

# المثبَّتة
store.installed.on-device = المثبَّتة على هذا الجهاز
store.installed.size = الحجم: {size}
store.installed.size.measured = الحجم: {size} (مَقيس، مع بياناتك)
store.installed.size.catalog = الحجم: {size} (بحسب الكتالوج، دون بياناتك)
store.installed.size.system = جزء من النظام · بياناتك: {size}
store.installed.last-used = آخر استخدام: {when}
store.installed.last-used.never = لم يُفتح بعد
store.installed.empty = لا شيء مثبَّت من المتجر بعد.
store.installed.empty-hint = افتح «استكشاف» وثبّت أول مكوّن.
store.discover.empty = لا توجد تطبيقات من هذا المصدر بعد.
store.discover.empty-hint = اتصل بالإنترنت أو أدخل وحدة تخزين المتجر: التطبيقات تأتي من فهرس متجر Ultar الموقَّع.
store.installed.remove = إزالة
store.installed.permissions = الصلاحيات

# التحديثات
store.updates.apps = تحديثات التطبيقات
store.updates.system = تحديث النظام
store.updates.system-desc = يتنقّل النظام بين خانتين، وتختار أنت وقت إعادة التشغيل. تُدار تحديثات النظام من أداة التحديثات.
store.updates.none = كل شيء محدَّث.
store.updates.available = {count ->
    [zero] لا تحديثات متوفّرة
    [one] تحديث واحد متوفّر
    [two] تحديثان متوفّران
    [few] {count} تحديثات متوفّرة
    [many] {count} تحديثًا متوفّرًا
   *[other] {count} تحديث متوفّر
}
store.updates.keep-data = التحديثات تُبقي ما حفظته في التطبيقات.
store.updates.news = ما الجديد
store.updates.update-all = تحديث الكل
store.updates.version = من {from} إلى {to}
store.updates.history = السجلّ
store.updates.history.empty = لا عمليات مثبتة في السجلّ بعد.
store.updates.rollback = التراجع إلى الإصدار السابق
store.updates.rollback-only-offline = التراجع متاح عندما يوجد الإصدار السابق في مصدر محلي.

# تثبيت من ملف
store.file.title = تثبيت من ملف
store.file.desc = ملف حزمة (‎.uap‎) على ذاكرة USB أو في مجلد: تُفحص توقيعه أولاً، ولا يُثبَّت شيء قبل أن ينجح الفحص.
store.file.pick = اختيار ملف من المصادر
store.file.not-signed = هذه الحزمة غير موقَّعة أو توقيعها غير معروف؛ لا يمكن تثبيتها.
store.file.check = فحص التوقيع وعرض الحزمة
store.file.info = {name} · الإصدار {version} · {size}
store.file.empty = لا توجد ملفات حزم في المصادر المحلية.

# مصادر بلا إنترنت
store.offline.title = مصادر بلا إنترنت
store.offline.desc = ذاكرة USB أو مجلد يحفظ كتالوجاً موقَّعاً؛ يعمل المتجر منه بلا إنترنت.
store.offline.usb = ذاكرة USB: كتالوج موقَّع
store.offline.sources = مصادر بلا إنترنت
store.offline.browse = تصفّح
store.offline.none = لم يُعثر على مصدر موقَّع.
store.offline.sign-ok = الكتالوج موقَّع وموثوق
store.offline.sign-bad = فحص التوقيع فشل: {reason}
store.offline.use = استخدام هذا المصدر
store.offline.in-use = مستخدَم الآن

# الحساب
store.account.title = الحساب
store.account.desc = حساب Ultar اختياري: المشتريات في المتجر، والنسخ الاحتياطي، والتشبيك عبر الإنترنت. بلا حساب يبقى الجهاز كاملاً ويعمل المتجر والتحديثات من المصادر المحلية.
store.account.signed-out = غير مسجَّل الدخول
store.account.signed-in = مسجَّل الدخول
store.account.services = خدمات الحساب
store.account.sign-in-note = الدخول والإدارة في الإعدادات ← الحساب.

# الحالات (لوح SurfaceStates)
store.state.loading = يجري تحميل المتجر…
store.offline.banner.title = غير متصل بالإنترنت
store.offline.banner.desc = يُعرض ما هو مثبَّت والمصادر بلا إنترنت.
store.retry = إعادة المحاولة
store.error.title = تعذّر تحميل المتجر
store.error.reason = السبب: {reason}
store.error.timeout = الخادم {server} لم يستجب خلال {seconds} ثانية
store.error.local-read = تعذّرت قراءة الكتالوج المحلي
store.log = حفظ السجلّ
store.log.saved = حُفظ التقرير في {path}
store.log.failed = تعذّر حفظ التقرير
store.installed.header = المثبَّتة على هذا الجهاز

# لا مساحة كافية
store.nospace.title = لا توجد مساحة كافية لتثبيت «{name}»
store.nospace.sizes = المطلوب: {required} · المتاح: {available}
store.nospace.sizes.least = المطلوب: {required} على الأقل · المتاح: {available}
store.free.heading = ما يمكن تحريره
store.free.item.trash = سلة المحذوفات
store.free.item.temp = الملفات المؤقتة
store.free.item.old-updates = تحديثات قديمة
store.free.item.staging = بقايا تثبيتات لم تكتمل
store.free.item.store-packages = ملفات الحزم التي نزّلها المتجر
store.free.note = تُزال بقايا التثبيتات فقط. ملفاتك وبيانات تطبيقاتك تبقى كما هي. — = لم يُقَس الحجم.
store.free.none = لا يوجد ما يستطيع النظام تحريره بنفسه. حرِّر مساحة في الإعدادات ← التخزين ثم أعد المحاولة.
store.free.cancel = إلغاء
store.free.go = تحرير المساحة والمتابعة
store.freed.toast = حُرر {size}

# الأخطاء (error.rs)
store.error.unreadable = لا يمكن قراءة الكتالوج؛ المصدر مفقود أو غير مسموح.
store.error.damaged = الكتالوج تالف أو غير مفهوم.
store.error.unsigned = الكتالوج بلا توقيع؛ لا يؤخذ به.
store.error.bad-signature = توقيع الكتالوج لا يطابق محتواه.
store.error.unknown-signer = لم يوقَّع الكتالوج بمفتاح موثوق على هذا الجهاز.
store.error.too-new = صيغة الكتالوج أحدث مما يفهمه هذا المتجر؛ حدّث النظام.
store.error.package-mismatch = الحزمة التي نُزّلت لا تطابق البصمة الموقّعة في الفهرس؛ حُذفت ولم تُثبَّت.
store.error.no-launcher = خدمة الإطلاق غير جاهزة على هذه الجلسة.
store.error.package-refused = رفضت الحزمة: التوقيع غير صالح أو الناشر غير معروف.
store.error.unknown-app = هذا التطبيق غير مثبَّت.
store.error.start-failed = تعذّر تشغيل التطبيق.
store.error.shutting-down = الجهاز يغلق؛ المحاولة لاحقاً.
store.error.storage = تعذّر حفظ حالة النظام.
store.error.invalid = طلب غير صالح.
store.error.io = تعذّرت قراءة الملف أو كتابته.
store.error.disk-full = امتلأت مساحة التخزين أثناء التنزيل. لم يُثبَّت شيء. حرِّر مساحة في الإعدادات ← التخزين ثم أعد المحاولة.
store.storage.open = فتح إعدادات التخزين
store.error.unreachable = تعذّر الوصول إلى خدمة النظام؛ قد تكون غير مشغَّلة أو الشبكة خارجة.
store.error.protocol = ردّ غير مفهوم من خدمة النظام.

# الحوارات
store.remove.dialog = إزالة {name}؟
store.remove.dialog.desc = البيانات في مساحة التطبيق الخاصة تبقى إن اخترت الاحتفاظ، وتُحذف نهائياً إن اخترت الحذف.
store.remove.keep-data = إزالة مع الاحتفاظ بالبيانات
store.remove.delete-data = إزالة مع حذف البيانات
store.remove.cancel = إلغاء
store.cancel.dialog = إلغاء التثبيت؟
store.cancel.dialog.desc = لم يُكتب شيء بعد؛ يمكن إعادة المحاولة في أي وقت.
store.cancel.keep = متابعة الانتظار
store.cancel.go = إلغاء التثبيت

# الصلاحيات بلغة واضحة (تُقرأ أسماؤها من مفاتيح الكتالوج عند الحاجة)
store.perm.files = الملفات
store.perm.network = الشبكة
store.perm.network.local = أجهزة الشبكة المنزلية
store.perm.network.none = بلا إنترنت
store.perm.printing = الطباعة
store.perm.camera = الكاميرا
store.perm.microphone = الميكروفون
store.perm.location = الموقع
store.perm.contacts = جهات الاتصال
store.perm.notifications = الإشعارات
store.perm.background = العمل في الخلفية
store.perm.devices = الأجهزة المتصلة
store.perm.storage = مساحة التخزين
store.perm.ui.input-method = لوحة المفاتيح
store.perm.ui.capture = تصوير الشاشة
store.perm.ui.client-header = شريط نافذة خاص

# فئات
store.category.office = مكتبية
store.category.development = تطوير
store.category.media = وسائط
store.category.communication = تواصل
store.category.assistant = مساعد وذكاء محلي
store.category.linux = برامج Linux
store.category.windows = برامج Windows
store.category.android = تطبيقات Android
store.category.server = حاويات وخوادم
store.category.remote = وصول بعدّي
store.category.mesh = تشبيك أجهزة
store.category.system = نظام
store.category.languages = اللغات

# الرموز والأوصاف الوظيفية (نصوص بيانات)
store.tab.discover = استكشاف
store.tab.installed = المثبَّتة
store.tab.updates = التحديثات
store.aria.window = متجر Ultar
store.aria.back = رجوع
store.aria.app-icon = رمز {name}
store.app.system = تطبيق أساسي في النظام
store.error.protected = هذا تطبيق أساسي في النظام ولا يمكن إزالته. التحديثات تستبدله.
store.error.app-running = هذا التطبيق يعمل الآن. أغلقه ثم حدّث مرة أخرى – بياناتك تبقى كما هي.
store.error.permissions-exceed = تطلب الحزمة أذونات أكثر مما يذكره مدخلها في الكتالوج. رُفضت وأُزيلت مرة أخرى؛ بياناتك تبقى كما هي.
store.error.permissions-exceed-kept = تطلب الحزمة أذونات أكثر مما يذكره مدخلها في الكتالوج. رُفضت، لكن النظام أبقاها لأنها تطبيق أساسي. أبلغ الناشر بذلك.
store.error.declined = لم يؤكّد أحد التغيير، فلم يُثبَّت شيء ولم يُزَل شيء.

# مكوّنات التشغيل (برامج لينكس، برامج ويندوز، تطبيقات أندرويد): إضافات من المتجر
store.component.installed = مثبَّت. يمكن الآن تثبيت برامج من هذا النوع من تطبيق «الملفات».
store.component.blocked = غير معروض هنا: تثبيته يستبدل منطقة لينكس ويزيل جزءًا مثبَّتًا (برامج ويندوز أو تطبيقات أندرويد). لا يحتوي هذا الكتالوج على مكوّن يجمعهما.
store.component.no-service = خدمة البرامج من الأنظمة الأخرى لا تعمل على هذا الجهاز، لذلك لا يمكن التثبيت الآن.
store.component.note = التثبيت ينزّل {size} إلى «التنزيلات» ويتحقق منها. يؤكّد مسؤول في نافذة النظام، ثم يفكّها النظام كمنطقة لينكس.
store.component.phase.download = جارٍ التنزيل والتحقق من البصمة …
store.component.phase.check = تم التحقق. جارٍ التسليم إلى النظام …
store.component.phase.confirm = بانتظار تأكيد مسؤول في نافذة النظام …
store.component.phase.unpack = النظام يتحقق من التوقيع ويفكّ الحزمة …
store.error.component.no-service = خدمة البرامج من الأنظمة الأخرى غير متاحة. لم يُنزَّل شيء.
store.error.component.download = انقطع التنزيل. حاول مجددًا: سيُكمل من حيث توقف.
store.error.component.signature = المكوّن غير موقَّع بمفتاح موثوق على هذا الجهاز. حُذف ولم يُثبَّت.
store.error.component.busy = هناك تثبيت آخر قيد التنفيذ. حاول مجددًا بعد انتهائه؛ التنزيل محفوظ.
store.error.component.declined = لم يؤكّد أي مسؤول. لم يُثبَّت شيء؛ التنزيل محفوظ للمحاولة التالية.
store.error.component.no-confirmation = تعذّر طلب التأكيد (لا يوجد مسؤول أو نافذة نظام). لم يُثبَّت شيء.
store.error.component.kept = لم تُستبدل منطقة لينكس: فيها برامج ثبّتَّها أو جزء لا يحتويه هذا المكوّن. أزل تلك البرامج أولًا.
store.error.component.damaged = وجد النظام المكوّن تالفًا. حُذف ولم يُثبَّت.
store.error.component.no-space = لا توجد مساحة كافية لمنطقة لينكس. لم يُثبَّت شيء.
store.error.component.not-written = تعذّر على الجهاز كتابة المكوّن على وحدة التخزين. لم يُثبَّت شيء؛ التنزيل محفوظ للمحاولة التالية، والتفاصيل في سجل النظام.
store.error.component.not-accepted = لم يقبل النظام المكوّن (الناشر غير مضمَّن في هذا الجهاز أو المكوّن مصنوع لنوع جهاز آخر).
store.error.component.failed = فشل التثبيت في النظام. لم يتغيّر شيء؛ التفاصيل في سجل النظام.

# Versions and going back (board StoreVersions, OFFEN-PLAN 2.13)
store.app.rollback = العودة إلى الإصدار السابق
store.versions = الإصدارات
store.versions.sub = يبقى الإصدار الذي سبق آخر تحديث على هذا الجهاز لتتمكن من العودة إليه.
store.versions.version = الإصدار {version}
store.versions.installed = مثبّت
store.versions.installed.sub = ثُبّت في {date}
store.versions.kept.sub = محفوظ على هذا الجهاز · {date}
store.versions.gone = أُزيل
store.versions.gone.sub = غير محفوظ · {date}
store.rollback = العودة إلى {version}
store.rollback.dialog = العودة إلى {name} {version}؟
store.rollback.dialog.desc = يُزال الإصدار {now}. تبقى بياناتك وإعداداتك. لا يُحدَّث {name} مجدداً إلا عند وصول إصدار أحدث من {now}. يؤكّد ذلك مسؤول النظام أولاً.
store.rollback.cancel = إلغاء
store.rollback.confirm = عودة
