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
agent.reminder = تذكير: {arg0}
agent.link_warning = انتبه: يحتوي هذا الجواب على رابط يبدو مشبوهاً. تحقّق منه قبل أن تفتحه.
agent.too_many_steps = خطوات كثيرة. أعد الطلب بصيغة أقصر.
agent.minimal.help = لا يوجد نموذج لغوي على هذا الجهاز ولا على جهاز مقترن يعيره. أفهم الآن أوامر ثابتة فقط: افتح تطبيقاً، الصوت ثم رقم، اكتم، الواي فاي تشغيل أو إيقاف، أكمل على جهاز آخر، أجهزتي.
agent.model_silent = لم يُجب النموذج اللغوي هذه المرة – ربما ما زال يبدأ. اسأل مرة أخرى بعد قليل. حتى ذلك الحين أفهم أوامر ثابتة: افتح تطبيقاً، الصوت ثم رقم، اكتم، الواي فاي تشغيل أو إيقاف، أكمل على جهاز آخر، أجهزتي.
agent.action.restart = إعادة تشغيل هذا الجهاز
agent.action.power_off = إيقاف تشغيل هذا الجهاز
agent.action.suspend = وضع هذا الجهاز في السكون
agent.action.setting_set = تغيير الإعداد الحسّاس {arg0} إلى "{arg1}"
agent.action.flow_delete = حذف المهمة التلقائية "{arg0}"
agent.action.forget = نسيان الملاحظة {arg0} التي يحتفظ بها المساعد لك (all = كل الملاحظات)
agent.action.task_delete = حذف المهمة {arg0} من قائمتك (all = كل المهام)
agent.action.close_app = إغلاق التطبيق {arg0}؛ يضيع ما لم يُحفظ فيه
agent.action.send_text = إرسال رسالة إلى {arg0}، نصّها بالضبط: «{arg1}»
agent.action.sign_out = تسجيل الخروج وإغلاق التطبيقات المفتوحة
agent.action.see_screen = السماح للمساعد برؤية ما تعرضه الشاشة مرة واحدة (تبقى نوافذ النظام ولوحة المفاتيح على الشاشة والإشعارات سوداء، ولا يُحفظ شيء)
agent.action.office_change = تغيير المستند {arg1} بواسطة Ultar Office ({arg0}، الوسائط {arg2}) وحفظه
agent.action.file_open = فتح المستند {arg0} في تطبيقه (الصفحة {arg1})
agent.action.sheet_write = الكتابة في الجدول {arg0} ابتداءً من {arg1}: {arg2} – وحفظه
agent.action.sheet_add = إضافة الورقة «{arg1}» إلى الجدول {arg0} وحفظه
agent.action.doc_insert = إضافة هذا النص في نهاية المستند {arg0} وحفظه: «{arg1}»
agent.action.doc_replace = استبدال «{arg1}» بـ«{arg2}» في كل المستند {arg0} وحفظه
agent.audit_down = سجلّ النظام غير متاح الآن، لذلك لا أغيّر شيئًا. ما زلت أستطيع النظر والشرح؛ اسأل مرة أخرى بعد قليل.
agent.action.open_app = فتح التطبيق {arg0}
agent.action.store_show = فتح المتجر عند {arg0}
agent.action.flow_save = حفظ المهمة التلقائية "{arg0}" ({arg1}) بهذه الخطوات: {arg2}
agent.action.flow_run = تشغيل المهمة التلقائية "{arg0}" الآن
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
agent.undo.button = تراجع
agent.undo.done = تم التراجع عن {arg0} من {arg1} من التغييرات.
agent.undo.nothing = لا يوجد ما يستطيع المساعد التراجع عنه.
agent.screen.text = تعرض الشاشة هذا النص:
    {arg0}
agent.screen.empty = لا يوجد نص يمكن قراءته على الشاشة.
agent.screen.off = لا أنظر إلى الشاشة الآن: لا في وضع التصفح الخفي، ولا والجهاز مقفل، ولا لطلب من جهاز آخر.
