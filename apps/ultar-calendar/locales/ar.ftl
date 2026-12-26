# نصوص تطبيق التقويم. العربية هي المرجع، وتتبعها الإنجليزية والألمانية.
app.calendar.name = التقويم
app.calendar.desc = الشهر والمواعيد القادمة، ومواعيد جديدة ومتكررة، وتذكير، وقراءة ملفات iCalendar وكتابتها.

calendar.month = {month} {year}
calendar.hijri = {month} {year} هـ
calendar.prev = الشهر السابق
calendar.next = الشهر التالي
calendar.today = اليوم
calendar.new = موعد جديد
calendar.more = الملفات
calendar.read = فتح ملف تقويم…
calendar.write = حفظ كل المواعيد في ملف…
calendar.today_is = اليوم، {date}
calendar.tomorrow_is = غداً، {date}
calendar.near = {weekday}، {day} {month}
calendar.spoken = {when}، {title}
calendar.count = {count ->
    [zero] لا مواعيد
    [one] موعد واحد
    [two] موعدان
    [few] {count} مواعيد
    [many] {count} موعداً
   *[other] {count} موعد
}
calendar.none = لا مواعيد
calendar.none.text = لا شيء في هذا اليوم.
calendar.more_events = هناك مواعيد أخرى بعد ذلك. اختر يوماً لاحقاً في الشهر.
calendar.all_day = طوال اليوم
calendar.from_to = {from}–{to}
calendar.from = من {from}
calendar.until = حتى {to}
calendar.untitled = بلا عنوان

calendar.span.whole = {day}، طوال اليوم
calendar.span.days = من {day} إلى {last}
calendar.span.at = {day}، {from}
calendar.span.day = {day}، {from}–{to}
calendar.span.over = من {day}، {from} إلى {last}، {to}
calendar.zone = الأوقات بتوقيت {zone}
calendar.event.reminder = التذكير: {when}
calendar.event.place = المكان: {text}
calendar.event.note = ملاحظة: {text}

calendar.close = إغلاق
calendar.cancel = إلغاء
calendar.edit = تعديل
calendar.remove = حذف
calendar.export = حفظ كملف…
calendar.undo = تراجع
calendar.removed = حُذف الموعد.
calendar.saved_file = حُفظ الملف.
calendar.nothing = لا مواعيد في التقويم.
calendar.imported = {count ->
    [zero] لم يتغير شيء.
    [one] أُضيف موعد واحد.
    [two] أُضيف موعدان.
    [few] أُضيفت {count} مواعيد.
    [many] أُضيف {count} موعداً.
   *[other] أُضيف {count} موعد.
}

calendar.which.edit = تعديل موعد متكرر
calendar.which.remove = حذف موعد متكرر
calendar.which.text = «{name}» موعد متكرر. هل تقصد يوم {day} فقط أم كل المواعيد؟
calendar.which.one = هذا الموعد فقط
calendar.which.all = كل المواعيد

calendar.form.new = موعد جديد
calendar.form.edit = تعديل الموعد
calendar.keep = حفظ
calendar.leave = حفظ الموعد؟
calendar.leave.text = لم يُحفظ ما كتبته بعد.
calendar.leave.named = لم يُحفظ «{name}» بعد.
calendar.leave.back = رجوع
calendar.leave.discard = تجاهل
calendar.field.title = العنوان
calendar.field.all_day = طوال اليوم
calendar.field.from = البداية
calendar.field.from_time = وقت البداية
calendar.field.to = النهاية
calendar.field.to_time = وقت النهاية
calendar.field.repeat = التكرار
calendar.field.ends = ينتهي التكرار
calendar.field.until = آخر يوم
calendar.field.month = الاختيار من الشهر
calendar.field.reminder = تذكير
calendar.field.place = المكان
calendar.field.note = ملاحظة

calendar.repeat.never = لا يتكرر
calendar.repeat.daily = كل يوم
calendar.repeat.weekly = كل أسبوع
calendar.repeat.second = كل أسبوعين
calendar.repeat.monthly = كل شهر
calendar.repeat.yearly = كل سنة
calendar.repeat.other = كما في الأصل
calendar.repeats_until = {how}، حتى {day}
calendar.ends.never = أبداً
calendar.ends.day = في يوم

calendar.remind.none = بلا تذكير
calendar.remind.start = عند البداية
calendar.remind.day = في اليوم نفسه الساعة 9:00
calendar.remind.day_before = في اليوم السابق الساعة 9:00
calendar.remind.other = بوقت خاص
calendar.remind.minutes = {count ->
    [zero] عند البداية
    [one] قبل دقيقة
    [two] قبل دقيقتين
    [few] قبل {count} دقائق
    [many] قبل {count} دقيقة
   *[other] قبل {count} دقيقة
}
calendar.remind.hours = {count ->
    [zero] عند البداية
    [one] قبل ساعة
    [two] قبل ساعتين
    [few] قبل {count} ساعات
    [many] قبل {count} ساعة
   *[other] قبل {count} ساعة
}
calendar.remind.days = {count ->
    [zero] عند البداية
    [one] قبل يوم
    [two] قبل يومين
    [few] قبل {count} أيام
    [many] قبل {count} يوماً
   *[other] قبل {count} يوم
}
calendar.remind.weeks = {count ->
    [zero] عند البداية
    [one] قبل أسبوع
    [two] قبل أسبوعين
    [few] قبل {count} أسابيع
    [many] قبل {count} أسبوعاً
   *[other] قبل {count} أسبوع
}

calendar.fault.title = اكتب عنواناً.
calendar.fault.time = وقت البداية غير صحيح. اكتبه مثل 9:30.
calendar.fault.end = النهاية ليست وقتاً صحيحاً أو تسبق البداية.
calendar.fault.end_day = النهاية قبل البداية أو بعدها بأكثر من سنة.
calendar.fault.day = هذا ليس تاريخًا. اكتبه مثل {day}.
calendar.fault.until = ينتهي التكرار قبل أن يبدأ.
calendar.fault.other = لا يمكن حفظ الموعد هكذا. اختصر النصوص.

calendar.file.title = مواعيد من «{name}»
calendar.file.from = من {name}
calendar.file.events = المواعيد في الملف
calendar.file.take = {count ->
    [zero] لا مواعيد للإضافة
    [one] إضافة الموعد
    [two] إضافة موعدين
    [few] إضافة {count} مواعيد
    [many] إضافة {count} موعداً
   *[other] إضافة {count} موعد
}
calendar.file.apply = تطبيق
calendar.file.more = {count ->
    [zero] ولا مواعيد أخرى
    [one] وموعد آخر
    [two] وموعدان آخران
    [few] و{count} مواعيد أخرى
    [many] و{count} موعداً آخر
   *[other] و{count} موعد آخر
}
calendar.file.cancelled = {count ->
    [zero] لم يُلغَ أي موعد.
    [one] أُلغي موعد واحد: سيُحذف من تقويمك.
    [two] أُلغي موعدان: سيُحذفان من تقويمك.
    [few] أُلغيت {count} مواعيد: ستُحذف من تقويمك.
    [many] أُلغي {count} موعداً: ستُحذف من تقويمك.
   *[other] أُلغي {count} موعد: ستُحذف من تقويمك.
}
calendar.file.refused = {count ->
    [zero] قُرئت كل المواعيد.
    [one] تعذّرت قراءة موعد واحد.
    [two] تعذّرت قراءة موعدين.
    [few] تعذّرت قراءة {count} مواعيد.
    [many] تعذّرت قراءة {count} موعداً.
   *[other] تعذّرت قراءة {count} موعد.
}
calendar.file.unreadable = هذا ليس ملف تقويم، أو أنه تالف.
calendar.file.empty = لا مواعيد في هذا الملف.

calendar.error.unavailable = خدمة التقويم لا تجيب الآن. لم يتغير شيء.
calendar.error.gone = لم يعد هذا الموعد موجوداً.
calendar.error.file = تعذّرت كتابة الملف.
