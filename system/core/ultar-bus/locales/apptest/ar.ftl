# وضع فحص التطبيقات الخاصة (ultar-apptestd، ‏OFFEN-PLAN 5.16): السؤال الموجّه إلى المسؤول، ولماذا لا يبدأ
# الفحص، وكيف انتهى، وما وُجد وما يفيد، وقرارات البوابة. العربية هي الأصل.
apptest.ask = فحص {arg0} – بحد أقصى {arg1 ->
    [zero] {arg1} طلب
    [one] طلب واحد
    [two] طلبان
    [few] {arg1} طلبات
    [many] {arg1} طلبًا
   *[other] {arg1} طلب
} في الثانية، و{arg2} إجمالًا، لمدة {arg3 ->
    [zero] {arg3} دقيقة
    [one] دقيقة واحدة
    [two] دقيقتين
    [few] {arg3} دقائق
    [many] {arg3} دقيقة
   *[other] {arg3} دقيقة
}. أكّد فقط ما تملكه أو ما طلب منك مالكه فحصه
apptest.refused.busy = هناك فحص جارٍ بالفعل
apptest.refused.person = لم يسجّل أحد الدخول
apptest.refused.none = لم يُذكر أي تطبيق
apptest.refused.address = ‏«{arg0}» ليس عنوان تطبيق، مثل https://shop.example أو http://127.0.0.1:8080
apptest.refused.ports = ‏«{arg0}» ليست منافذ، مثل 22,8000-8009
apptest.refused.unknown = ‏«{arg0}» لا يؤدي إلى أي مكان
apptest.refused.never = ‏«{arg0}» يؤدي إلى عنوان لا يُفحص أبدًا
apptest.refused.limits = هذا أكثر مما يُسمح به لفحص واحد
apptest.refused.unusable = لا يعمل وضع الفحص على هذا الجهاز
apptest.end.done = اكتمل الفحص
apptest.end.stopped = أُوقف الفحص
apptest.end.declined = لم يُؤكَّد الفحص
apptest.end.over = انتهت المدة المؤكدة
apptest.end.used_up = استُنفد عدد الطلبات المؤكد
apptest.end.failed = انقطع الفحص
apptest.found.port = المنفذ {arg0} مفتوح: {arg1}
apptest.found.service = المنفذ {arg0} مفتوح للشبكة: {arg1}
apptest.found.silent = لا رد على المنفذ {arg0}
apptest.found.version = يكشف عن برنامجه: {arg0}
apptest.found.plain = الاتصال غير مشفّر
apptest.found.password_plain = تُطلب كلمة مرور في صفحة غير مشفّرة
apptest.found.tls = لم ينجح أي اتصال مشفّر
apptest.found.cert_time = الشهادة غير صالحة اليوم
apptest.found.cert_soon = تنتهي الشهادة خلال أسبوعين
apptest.found.cert_name = الشهادة صادرة لاسم آخر
apptest.found.cert_issuer = لم تُصدر الشهادة جهة معروفة
apptest.found.headers = تنقصه وسائل حماية: {arg0}
apptest.found.cookie = ملف الارتباط {arg0} ينقصه {arg1}
apptest.found.trace = يعيد الطلبات كما وصلته (TRACE)
apptest.found.exposed = يستطيع الجميع قراءة {arg0}
apptest.found.listing = يعرض ملفات أحد المجلدات
apptest.found.details = تُظهر صفحة خطأ ما بداخل البرنامج
apptest.found.cors = يحق لأي موقع آخر قراءة ردود مخصصة للمسجّلين
apptest.found.unproven = هو على الإنترنت ولا يعرض رمزك بعد
apptest.found.leads_out = يؤدي إلى {arg0} وهذا غير مؤكد
apptest.advice.port = أغلقه إن لم يحتجه أحد من الخارج
apptest.advice.service = اجعله يرد على حاسوبه فقط (127.0.0.1) أو ضع أمامه جدارًا ناريًا
apptest.advice.silent = تحقق من أن التطبيق يعمل وأن المنفذ صحيح
apptest.advice.version = أوقف إظهار الإصدار في إعدادات الخادم: فهو يدل على الثغرات المعروفة
apptest.advice.plain = قدّم https ووجّه إليه كل عنوان http
apptest.advice.tls = قدّم TLS 1.2 أو 1.3 على هذا المنفذ
apptest.advice.cert = أعد إصدار الشهادة – لهذا الاسم، من جهة معروفة، وفي الوقت المناسب
apptest.advice.headers = أرسل هذه الترويسات مع كل صفحة
apptest.advice.cookie = عيّن Secure وHttpOnly وSameSite عند إنشاء ملف الارتباط
apptest.advice.trace = أوقف الطريقة TRACE في إعدادات الخادم
apptest.advice.exposed = أخرج الملف من مجلد الويب وغيّر كل كلمة مرور ومفتاح فيه
apptest.advice.listing = أوقف عرض المجلدات في إعدادات الخادم
apptest.advice.details = اعرض للزوار صفحة خطأ بسيطة واكتب التفاصيل في سجل
apptest.advice.cors = اذكر المواقع التي يحق لها قراءة الردود بدل تكرار اسم كل من يسأل
apptest.advice.unproven = ضع هناك الملف {arg0} بالمحتوى {arg1} ثم ابدأ الفحص من جديد
apptest.advice.leads_out = اذكره كتطبيق مستقل إن كان ملكك
apptest.service.web = خادم ويب
apptest.service.unknown = خدمة غير معروفة
apptest.went.allowed = مسموح، إلى {arg0}
apptest.went.moved = سُمح بإعادة التوجيه
apptest.went.stopped = أُوقف
apptest.went.over = مرفوض: انتهت المدة
apptest.went.used_up = مرفوض: لم تبقَ طلبات
apptest.went.unreadable = مرفوض: لا عنوان مقروء
apptest.went.host = مرفوض: هذا الاسم غير مؤكد
apptest.went.port = مرفوض: هذا المنفذ غير مؤكد
apptest.went.address = مرفوض: يؤدي الاسم إلى عنوان غير مؤكد
apptest.went.redirects = مرفوض: عمليات إعادة توجيه كثيرة
apptest.went.refused = مرفوض
