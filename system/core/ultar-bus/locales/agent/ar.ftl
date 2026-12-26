# Texts of the local helper (ultar-agentd). The surface that shows its answers loads them.
agent.done = تمّ.
agent.failed = تعذّر تنفيذ ذلك.
agent.not_confirmed = لم يُؤكَّد، فلم يحدث شيء.
agent.stopped = تم الإيقاف.
agent.not_allowed = هذا غير مسموح للمساعد.
agent.act_off = التنفيذ مُطفأ. فعّل «السماح للمساعد بالتنفيذ» من الإعدادات › المساعد، وحتى ذلك أطّلع وأشرح فقط.
agent.says = {arg0}
agent.says_checked = {arg0}
    {arg1}
agent.says_sources = {arg0}
    {arg1} {arg2}
agent.says_checked_sources = {arg0}
    {arg1}
    {arg2} {arg3}
agent.tells.now = الساعة الآن {arg0}. اليوم {arg1}، {arg2} {arg3} {arg4}.
agent.tells.battery = البطارية: {arg0}%
agent.tells.battery_charging = البطارية: {arg0}%، قيد الشحن
agent.tells.no_battery = لا توجد بطارية في هذا الجهاز.
agent.tells.sound = مستوى الصوت: {arg0}% · الإخراج: {arg1}
agent.tells.sound_muted = الصوت مكتوم (المستوى {arg0}%) · الإخراج: {arg1}
agent.tells.apps = التطبيقات المثبتة: {arg0}
agent.tells.storage = المساحة الحرة:
    {arg0}{arg1}{arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}
agent.tells.storage_own = المساحة الحرة على هذا الجهاز: {arg0} من {arg1} غيغابايت.
agent.tells.storage_all = المساحة الحرة على هذا الجهاز: {arg0} من {arg1} غيغابايت. وعلى وحدات التخزين:
    {arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}{arg9}{arg10}
agent.tells.devices = متصلة: {arg0}
    غير متصلة: {arg1}
agent.tells.devices_here = متصلة: {arg0}
agent.tells.devices_away = غير متصلة: {arg0}
agent.tells.no_devices = لا يوجد جهاز مقترن.
agent.tells.notes = ملاحظاتك:
    {arg0}
agent.tells.notes_none = لا أحتفظ بشيء عن هذا.
agent.tells.tasks = مهامك:
    {arg0}
agent.tells.tasks_none = لا توجد مهام.
agent.tells.apptest_asked = يسألك النظام الآن إن كان الفحص مسموحاً. وما يجده الفحص يظهر بعدها في الإعدادات › المشاركة › فحص تطبيقك.
agent.tells.no_sheet = لا توجد في «{arg0}» ورقة باسم «{arg1}». الموجود: {arg2}.
agent.tells.update_none = الإصدار {arg0} قيد التشغيل. لا يُعرف إصدار أحدث؛ يمكنك البحث عنه في الإعدادات › التحديثات.
agent.tells.update_new = الإصدار {arg0} قيد التشغيل. يوجد إصدار أحدث: الإعدادات › التحديثات.
agent.tells.update_restart = الإصدار {arg0} قيد التشغيل. ثُبّت إصدار أحدث ويسري بعد إعادة التشغيل القادمة.
agent.sources = المصادر:
agent.looked = بُحث في:
agent.reminder = تذكير: {arg0}
agent.flow.stuck = توقفت المهمة التلقائية «{arg0}» عند الخطوة {arg1} من {arg2}. {arg3} أخبرك بهذا مرة واحدة فقط، وتجده أيضًا في الإعدادات › المساعد › الإجراءات.
agent.flow.why.unconfirmed = لم يوافق أحد على هذه الخطوة.
agent.flow.why.closed = لا يُسمح للمساعد بهذا الآن: هو مُطفأ في الإعدادات › المساعد.
agent.flow.why.failed = رفض النظام الخطوة أو تعذّر إتمامها.
agent.suggest.open_app = غالبًا ما تفتح «{arg0}» في مثل هذا الوقت. هل أفتحه الآن؟
agent.suggest.start_usual = غالبًا ما تبدأ «{arg0}» في مثل هذا الوقت. هل أبدأه الآن؟
agent.suggest.flow_run = غالبًا ما تشغّل «{arg0}» في مثل هذا الوقت. هل أشغّله الآن؟
agent.suggest.mute = غالبًا ما تكتم الصوت في مثل هذا الوقت. هل أكتمه الآن؟
agent.suggest.unmute = غالبًا ما تشغّل الصوت في مثل هذا الوقت. هل أشغّله الآن؟
agent.link_warning = انتبه: يحتوي هذا الجواب على رابط يبدو مشبوهاً. تحقّق منه قبل أن تفتحه.
agent.tried = لم ينجح ذلك. ما جرّبته مذكور مع الخطوات.
agent.too_many_steps = أتوقف هنا: انتهت خطوات هذا الطلب. ما أُنجز مذكور مع الخطوات – قل لي بماذا أتابع.
agent.minimal.help = لا يوجد نموذج لغوي على هذا الجهاز ولا على جهاز مقترن يعيره. أفهم الآن أوامر ثابتة فقط: افتح تطبيقاً، الصوت ثم رقم، اكتم، الواي فاي تشغيل أو إيقاف، أكمل على جهاز آخر، أجهزتي.
agent.model_silent = لم يُجب النموذج اللغوي هذه المرة – ربما ما زال يبدأ. اسأل مرة أخرى بعد قليل. حتى ذلك الحين أفهم أوامر ثابتة: افتح تطبيقاً، الصوت ثم رقم، اكتم، الواي فاي تشغيل أو إيقاف، أكمل على جهاز آخر، أجهزتي.
agent.model.missing = لم يعد ملف النموذج اللغوي موجوداً على هذا الجهاز. أعد إعداد نموذج لغوي من الإعدادات › المساعد.
agent.model.damaged = لا يمكن استخدام النموذج اللغوي: ملفه تالف أو لا يناسب هذا الجهاز. ثبّته من جديد من الإعدادات › المساعد.
agent.model.memory = الذاكرة المتاحة الآن لا تكفي للنموذج اللغوي. أغلق بعض التطبيقات ثم اسأل مرة أخرى، أو اختر نموذجاً أصغر من الإعدادات › المساعد.
agent.model.resting = النموذج اللغوي متوقف مؤقتاً لأن البطارية منخفضة أو لأن الجهاز ساخن جداً. وصّل الشاحن أو دع الجهاز يبرد ثم اسأل مرة أخرى.
agent.model.too_long = هذا الطلب أطول مما يستوعبه النموذج اللغوي. اسأل عن جزء أصغر.
agent.model.slow = استغرق النموذج اللغوي وقتاً طويلاً فأوقفته. اسأل مرة أخرى، ويفضَّل باختصار.
agent.model.limit = بلغتَ حدّ استخدام النموذج السحابي، لذلك لم يُرسَل شيء. يبدأ العدّ من جديد مع اليوم أو الشهر التالي.
agent.model.gone = توقّف النموذج اللغوي أثناء الإجابة. سيعمل من جديد تلقائياً؛ اسأل مرة أخرى بعد قليل.
agent.confirm.data = قرأ المساعد في هذا الطلب نصوصًا من مصدر آخر، لذلك يسأل قبل كل تغيير.
agent.place.documents = المستندات
agent.place.downloads = التنزيلات
agent.place.desktop = سطح المكتب
agent.place.home = المجلد الرئيسي
agent.place.removable = وحدة التخزين
agent.place.media-pictures = الصور
agent.place.media-music = الموسيقى
agent.place.media-videos = الفيديو
agent.change.cells = الكتابة في «{arg0}» في الورقة «{arg1}» وحفظه: {arg2}
agent.change.cells_here = الكتابة في «{arg0}» وحفظه: {arg1}
agent.change.replace_first = استبدال أول «{arg1}» بـ«{arg2}» في المستند {arg0} وحفظه
agent.change.insert = إدراج هذا النص عند الفقرة {arg1} في المستند {arg0} وحفظه: «{arg2}»
agent.change.empty = (فارغ)
agent.change.more = {arg0} … و{arg1} أخرى
agent.change.cut = {arg0} … (مختصر، إجمالي الأحرف: {arg1})
agent.change.setting = ضبط {arg0} على «{arg1}»
agent.change.setting_on = تشغيل: {arg0}
agent.change.setting_off = إيقاف: {arg0}
agent.change.on = تشغيل
agent.change.off = إيقاف
agent.change.wifi_on = تشغيل الواي فاي
agent.change.wifi_off = إيقاف الواي فاي
agent.change.bluetooth_on = تشغيل البلوتوث
agent.change.bluetooth_off = إيقاف البلوتوث
agent.change.airplane_on = تشغيل وضع الطيران
agent.change.airplane_off = إيقاف وضع الطيران
agent.change.mute_on = كتم الصوت
agent.change.mute_off = إعادة الصوت
agent.change.media_play_pause = تشغيل المقطع أو إيقافه مؤقتًا
agent.change.media_next = الانتقال إلى المقطع التالي
agent.change.media_previous = الانتقال إلى المقطع السابق
agent.when.manual = عند طلبك فقط
agent.when.minutes = {arg0 ->
    [zero] كل دقيقة
    [one] كل دقيقة
    [two] كل دقيقتين
    [few] كل {arg0} دقائق
    [many] كل {arg0} دقيقة
   *[other] كل {arg0} دقيقة
}
agent.when.hour = كل ساعة
agent.when.hours = {arg0 ->
    [zero] كل ساعة
    [one] كل ساعة
    [two] كل ساعتين
    [few] كل {arg0} ساعات
    [many] كل {arg0} ساعة
   *[other] كل {arg0} ساعة
}
agent.when.daily = كل يوم في {arg0}
agent.when.message = عند وصول رسالة
agent.when.device = عند توصيل جهاز
agent.when.folder = عند وصول ملف جديد إلى «{arg0}»
agent.action.restart = إعادة تشغيل هذا الجهاز
agent.action.power_off = إيقاف تشغيل هذا الجهاز
agent.action.suspend = وضع هذا الجهاز في السكون
agent.action.setting_set = تغيير الإعداد {arg0} إلى «{arg1}»
agent.action.flow_delete = حذف المهمة التلقائية "{arg0}"
agent.action.forget = نسيان الملاحظة {arg0} التي يحتفظ بها المساعد لك (all = كل الملاحظات)
agent.action.task_delete = حذف المهمة {arg0} من قائمتك (all = كل المهام)
agent.action.close_app = إغلاق التطبيق {arg0}؛ يضيع ما لم يُحفظ فيه
agent.action.web_lookup = البحث في الإنترنت عن: «{arg0}» – تخرج هذه الكلمات بالضبط، مشفّرة ومجهولة المصدر (Tor)
agent.action.send_text = إرسال رسالة إلى {arg0}، نصّها بالضبط: «{arg1}»
agent.action.sign_out = تسجيل الخروج وإغلاق التطبيقات المفتوحة
agent.action.see_screen = السماح للمساعد برؤية ما تعرضه الشاشة مرة واحدة (تبقى نوافذ النظام ولوحة المفاتيح على الشاشة والإشعارات سوداء، ولا يُحفظ شيء)
agent.action.see_part = السماح للمساعد برؤية جزء من الشاشة مرة واحدة (تبقى نوافذ النظام ولوحة المفاتيح على الشاشة والإشعارات مخفية، ولا يُحفظ شيء)
agent.action.office_change = تغيير المستند {arg1} بواسطة Ultar Office ({arg0}، الوسائط {arg2}) وحفظه
agent.action.file_open = فتح المستند {arg0} في تطبيقه (الصفحة {arg1})
agent.action.sheet_write = الكتابة في الجدول {arg0} ابتداءً من {arg1}: {arg2} – وحفظه
agent.action.sheet_add = إضافة الورقة «{arg1}» إلى الجدول {arg0} وحفظه
agent.action.doc_insert = إضافة هذا النص في نهاية المستند {arg0} وحفظه: «{arg1}»
agent.action.doc_replace = استبدال «{arg1}» بـ«{arg2}» في كل المستند {arg0} وحفظه
agent.audit_down = سجلّ النظام غير متاح الآن، لذلك لا أغيّر شيئًا. ما زلت أستطيع النظر والشرح؛ اسأل مرة أخرى بعد قليل.
agent.action.open_app = فتح التطبيق {arg0}
agent.action.store_show = فتح المتجر عند {arg0}
agent.action.flow_save = حفظ المهمة التلقائية «{arg0}». تعمل {arg1}: {arg2}
agent.action.flow_run = تشغيل المهمة التلقائية "{arg0}" الآن
agent.action.usual_save = حفظ التطبيقات المفتوحة باسم "{arg0}"
agent.action.start_usual = فتح التطبيقات المحفوظة باسم "{arg0}"
agent.action.usual_delete = نسيان التطبيقات المحفوظة باسم "{arg0}"
agent.action.wifi = تشغيل الواي فاي أو إيقافه (تشغيل = {arg0})
agent.action.bluetooth = تشغيل البلوتوث أو إيقافه (تشغيل = {arg0})
agent.action.airplane = تشغيل وضع الطيران أو إيقافه (تشغيل = {arg0})
agent.action.screenshot = التقاط صورة للشاشة
agent.action.dismiss_notification = إزالة الإشعار {arg0}
agent.action.update_check = البحث عن إصدار أحدث من النظام
agent.action.eject = فصل القرص {arg0}
agent.action.continue_on = عرض ما هو مفتوح هنا على الجهاز {arg0}
agent.action.send_file = اختيار ملف وعرضه على الجهاز {arg0}
agent.action.ask_device = طلب هذا بالضبط من مساعد الجهاز {arg0}: «{arg1}»
agent.action.remember = حفظ هذه الملاحظة: «{arg0}»
agent.action.task_add = إضافة هذه المهمة إلى قائمتك: «{arg0}»
agent.action.task_done = تعليم المهمة {arg0} كمنجزة
agent.action.build_package = بناء الحزمة الموقّعة لمشروع التطبيق {arg0} بمفتاح المطوّر الخاص بك
agent.action.install_package = تثبيت الحزمة {arg0} على هذا الجهاز للتجربة
agent.action.test_app = فحص التطبيق {arg0} بحثًا عن نقاط ضعف (منافذ أخرى: {arg1})
agent.action.set_volume = ضبط مستوى الصوت على {arg0} %
agent.action.mute = كتم الصوت أو إعادته (كتم = {arg0})
agent.action.media = التحكم بالتشغيل ({arg0})
agent.action.lock = قفل الشاشة
agent.action.battery = النظر في نسبة البطارية
agent.action.storage = النظر في المساحة الحرة
agent.action.sound_status = النظر في حالة الصوت
agent.action.updates = التحقق من معرفة إصدار أحدث
agent.action.devices = النظر في أجهزتك المقترنة
agent.action.tasks = الاطلاع على مهامك
agent.action.recall = الاطلاع على ملاحظاتك
agent.action.app_start = إنشاء التطبيق "{arg1}" من القالب {arg0}{arg2} في مستنداتك داخل Apps
agent.action.code_start = إنشاء مشروع تطبيق Rust باسم "{arg0}" في مستنداتك داخل Apps
agent.action.rebuild_start = دراسة برنامج ويندوز {arg0} وبدء إعادة بنائه "{arg1}" في مستنداتك داخل Werkstatt
agent.action.app_change = تغيير التطبيق {arg0} بهذه الخطوات: {arg1}
agent.office.unavailable = Ultar Office غير مثبّت على هذا الجهاز أو تعذّر تشغيله، لذلك لا أستطيع قراءة المستندات أو تغييرها. ثبّته من المتجر ثم اسأل مرة أخرى.
agent.appbuilder.unavailable = باني التطبيقات غير مثبّت على هذا الجهاز أو غير مسموح له بالعمل في الخلفية، لذلك لا أستطيع فحص مشاريع التطبيقات أو بناءها أو تثبيتها. ثبّته من المتجر واسمح له بالعمل في الخلفية ثم اسأل مرة أخرى.
agent.codewerk.unavailable = ورشة البرمجة غير مثبّتة على هذا الجهاز أو غير مسموح لها بالعمل في الخلفية، لذلك لا أستطيع برمجة التطبيقات أو دراسة برامج ويندوز. ثبّتها من المتجر واسمح لها بالعمل في الخلفية ثم اسأل مرة أخرى.
agent.help.pairing = تقرن جهازين من أجهزتك من الإعدادات › الترابط: يعرض أحدهما رمزًا من ستة أرقام ويكتبه الآخر. الرمز صالح خمس دقائق وخمس محاولات.
agent.help.continue = للمتابعة على جهاز آخر افتح قائمة التطبيق في الشريط العلوي واختر «المتابعة على جهاز آخر» أو اضغط Super+K. يسأل الجهاز الآخر صاحبه قبل أن يُفتح أي شيء.
agent.help.files = يُعرض الملف على جهاز مقترن ولا يُحفظ هناك إلا بعد موافقة صاحبه. الملفات المستلمة في التنزيلات أو في المجلد المختار في الإعدادات › الترابط.
agent.help.model = الجهاز الذي لا يملك نموذجًا لغويًا يستطيع أن يفكّر بنموذج جهاز مقترن. اسمح بذلك هناك من الإعدادات › الترابط › الجهاز › إعارة النموذج اللغوي.
agent.help.wifi = تشغّل الواي فاي من الإعدادات السريعة، وسهم المربّع يعرض الشبكات. قل لي «شغّل الواي فاي» أو «أطفئ الواي فاي».
agent.help.bluetooth = تشغّل البلوتوث من الإعدادات السريعة، وسهم المربّع يبحث عن الأجهزة ويقرنها.
agent.help.updates = التحديثات في الإعدادات › التحديثات. ودون إنترنت يمكن تثبيتها من قرص USB.
agent.help.helper = أستطيع الوصول إلى كل أجزاء النظام التي سمحتَ بها: فتح التطبيقات وإغلاقها، قراءة أي إعداد وتغييره، الشبكة والبلوتوث ووضع الطيران، الصوت، لقطة الشاشة والقفل، الإشعارات، التخزين، أجهزتك الأخرى، والسكون وإعادة التشغيل. ما هو خطِر أسألك عنه أولًا. تحدّد ما أصل إليه وتقرأ ما فعلتُه من الإعدادات › المساعد.
agent.manual = من الدليل، «{arg0}»: {arg1}
agent.manual_instead = من الدليل، «{arg0}»: {arg1}
    {arg2}
agent.undo.button = تراجع
agent.undo.done = {arg1 ->
    [zero] لا تغييرات للتراجع عنها.
    [one] تم التراجع عن {arg0} من تغيير واحد.
    [two] تم التراجع عن {arg0} من تغييرين.
    [few] تم التراجع عن {arg0} من {arg1} تغييرات.
    [many] تم التراجع عن {arg0} من {arg1} تغييرًا.
   *[other] تم التراجع عن {arg0} من {arg1} تغيير.
}
agent.undo.nothing = لا يوجد ما يستطيع المساعد التراجع عنه.
agent.screen.text = تعرض الشاشة هذا النص:
    {arg0}{arg1}{arg2}{arg3}{arg4}{arg5}{arg6}{arg7}{arg8}
agent.screen.bar = الشريط
agent.screen.desktop = سطح المكتب
agent.screen.pointer = تحت المؤشر: {arg0}
agent.screen.empty = لا يوجد نص يمكن قراءته على الشاشة.
agent.screen.part_empty = لا يوجد نص يمكن قراءته في هذا الجزء من الشاشة.
agent.screen.off = لا أنظر إلى الشاشة الآن: لا في وضع التصفح الخفي، ولا والجهاز مقفل، ولا لطلب من جهاز آخر.
