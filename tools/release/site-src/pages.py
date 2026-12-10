"""Content of ultar.code-craft.tech – every text in Arabic first, then English and German.

Rules for this file (owner, 2026-11-28):
* Arabic first; digits always 0–9.
* Comparisons with other systems (owner, 2026-12-10; replaces the rule of 2026-11-28 not to compare): only on
  /why/, only with evidence – every Ultar claim carries its evidence mark (EV below: device, emulator CI, Linux
  tests, built, published, goal); what is only planned is marked as a goal. Facts about other systems only where
  they are generally known and stable, and where another system is equal, the page says so.
* Only what is true today: what works, what is new in development and what is not there yet. Maturity as in
  docs/PRE-PRODUCTION-READINESS.md (/status/).
* No link to the customer portal yet; the account binding comes later.
Markup inside texts: [label](/path/), **bold**, `code`. Internal paths get the language prefix.
"""

ASSET_VERSION = "096"


def L(ar, en, de):
    return {"ar": ar, "en": en, "de": de}


LANG_NAME = {"ar": "العربية", "en": "English", "de": "Deutsch"}
LANG_SHORT = {"ar": "ع", "en": "EN", "de": "DE"}

# ------------------------------------------------------------------ interface words
T = {
    "menu": L("القائمة", "Menu", "Menü"),
    "lang_label": L("اللغة", "Language", "Sprache"),
    "nav_label": L("التنقل الرئيسي", "Main navigation", "Hauptnavigation"),
    "sub_label": L("صفحات هذا القسم", "Pages of this section", "Seiten dieses Bereichs"),
    "get": L("تنزيل Ultar OS", "Get Ultar OS", "Ultar OS holen"),
    "skip": L("انتقل إلى المحتوى", "Skip to content", "Zum Inhalt"),
    "by": L("تطوير", "developed by", "entwickelt von"),
    "privacy": L("خصوصية هذا الموقع", "Privacy of this site", "Datenschutz dieser Seite"),
    "totop": L("إلى الأعلى", "Back to top", "Nach oben"),
    "more": L("اعرف المزيد", "Learn more", "Mehr erfahren"),
    "desc": L("Ultar OS – نظام تشغيل مستقل بنواة خاصة مكتوبة بلغة Rust من KM Code Craft. العربية أولاً، خصوصية، حزم وتحديثات موقّعة.",
              "Ultar OS – an independent operating system with its own kernel written in Rust, by KM Code Craft. Arabic first, private, signed packages and updates.",
              "Ultar OS – ein unabhängiges Betriebssystem mit eigenem Kern in Rust von KM Code Craft. Arabisch zuerst, privat, signierte Pakete und Updates."),
    "latest_wait": L("جارٍ تحميل أحدث إصدار…", "Loading the newest release…", "Neueste Ausgabe wird geladen …"),
    "rel_wait": L("جارٍ تحميل قائمة الإصدارات… إذا لم تظهر، فالقائمة موجودة أيضاً في [releases.json](/downloads/releases.json).",
                  "Loading the list of releases… if it does not appear, the list is also in [releases.json](/downloads/releases.json).",
                  "Die Liste der Ausgaben wird geladen … erscheint sie nicht, steht sie auch in [releases.json](/downloads/releases.json)."),
    "shots_note": L("صور من برنامج واجهة Ultar OS الحقيقي (صور الاختبار الآلي)، وليست تصاميم.",
                    "Pictures rendered by the real Ultar OS interface software (its automatic test images), not designs.",
                    "Bilder aus der echten Oberflächen-Software von Ultar OS (ihre automatischen Prüfbilder), keine Entwürfe."),
    "st_ok": L("يعمل في الإصدار الحالي", "Works in the current release", "Funktioniert in der aktuellen Ausgabe"),
    "st_new": L("جديد قيد التطوير", "New in development", "Neu in der Entwicklung"),
    "st_no": L("لم يكتمل بعد", "Not there yet", "Noch nicht fertig"),
    "upd_k": L("أحدث تحديث للنظام عبر الشبكة", "Newest system update over the network", "Neueste Systemaktualisierung über das Netz"),
    "upd_wait": L("جارٍ السؤال…", "Asking the server…", "Wird abgefragt …"),
}

# ------------------------------------------------------------------ evidence marks ({{ci}} etc. in texts)
EV = {
    "dev": L("على الجهاز", "On the device", "Am Gerät"),
    "ci": L("في المحاكي (CI)", "In the emulator (CI)", "Im Emulator (CI)"),
    "lab": L("اختبارات على Linux", "Linux tests", "Linux-Tests"),
    "built": L("مبني، دون إثبات", "Built, unproven", "Gebaut, unbelegt"),
    "pub": L("منشور", "Published", "Veröffentlicht"),
    "goal": L("هدف", "Goal", "Ziel"),
}
EV_HELP = {
    "dev": L("جرى على Beelink GTi15 Ultra", "ran on the Beelink GTi15 Ultra", "lief am Beelink GTi15 Ultra"),
    "ci": L("جرى آلياً في QEMU عند كل تغيير", "ran automatically in QEMU on every change", "lief automatisch in QEMU bei jeder Änderung"),
    "lab": L("اختبارات آلية على Linux", "automatic tests on Linux", "automatische Tests unter Linux"),
    "built": L("الكود موجود ولم يُشغَّل بعد", "the code exists, no run yet", "Code vorhanden, noch kein Lauf"),
    "pub": L("يمكن التحقق منه على هذا الموقع", "checkable on this site", "auf dieser Seite nachprüfbar"),
    "goal": L("لم يتحقق بعد", "not reached yet", "noch nicht erreicht"),
}

# ------------------------------------------------------------------ navigation (like a product site: products, get, guides, help)
NAV = [
    {"label": L("المنتجات", "Products", "Produkte"), "group": "products", "cols": [
        {"h": L("النظام", "The system", "Das System"), "items": [
            {"l": "Ultar Desktop", "href": "/desktop/", "d": L("للحاسوب المكتبي والمحمول", "For desktop and laptop", "Für PC und Laptop")},
            {"l": "Ultar Server", "href": "/server/", "d": L("بلا شاشة، عبر SSH والويب", "Headless, over SSH and the web", "Ohne Bildschirm, per SSH und Web")},
            {"l": L("Ultar للهاتف", "Ultar Phone", "Ultar Handy"), "href": "/phone/", "d": L("واجهة خاصة بالهاتف", "Its own phone interface", "Eigene Oberfläche fürs Handy")},
            {"l": L("نواة Ultar", "Ultar kernel", "Ultar-Kern"), "href": "/kernel/", "d": L("نواتنا الخاصة بلغة Rust", "Our own kernel in Rust", "Der eigene Kern in Rust")},
        ]},
        {"h": L("المزايا", "Features", "Funktionen"), "items": [
            {"l": L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "href": "/mesh/", "d": L("اربط أجهزتك وتابع العمل بينها", "Pair your devices, carry work across", "Geräte koppeln, Arbeit weitergeben")},
            {"l": L("المساعد", "Helper", "Helfer"), "href": "/assistant/", "d": L("ذكاء اصطناعي على جهازك", "AI on your own device", "KI auf dem eigenen Gerät")},
            {"l": L("المتجر والتطبيقات", "Store and apps", "Store und Apps"), "href": "/apps/", "d": L("تطبيقات موقّعة في خلايا معزولة", "Signed apps in isolated cells", "Signierte Apps in eigenen Zellen")},
            {"l": L("الأمان والخصوصية", "Security and privacy", "Sicherheit und Datenschutz"), "href": "/security/", "d": L("تواقيع وتشفير من طرف إلى طرف", "Signatures, end-to-end encryption", "Signaturen, Ende-zu-Ende")},
        ]},
        {"h": L("المزيد", "More", "Mehr"), "items": [
            {"l": L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "href": "/hardware/", "d": L("الأجهزة وحالتها", "Devices and their status", "Geräte und ihr Stand")},
            {"l": L("للمطوّرين", "For developers", "Für Entwickler"), "href": "/developers/", "d": L("بناء التطبيقات ونشرها", "Build and publish apps", "Apps bauen und veröffentlichen")},
            {"l": L("حساب Ultar", "Ultar account", "Ultar-Konto"), "href": "/account/", "d": L("الرقم والمكالمات والمجموعة", "Number, calls, mesh", "Nummer, Anrufe, Verbund")},
            {"l": L("مستوى النضج", "Maturity", "Reifegrad"), "href": "/status/", "d": L("ما قبل الإنتاج: أين نقف بصدق", "Pre-production: where we honestly stand", "Pre-Production: wo wir ehrlich stehen")},
        ]},
    ]},
    {"label": L("لماذا Ultar", "Why Ultar", "Warum Ultar"), "href": "/why/"},
    {"label": L("التنزيل", "Get Ultar", "Ultar holen"), "group": "download", "cols": [
        {"items": [
            {"l": "Desktop", "href": "/download/desktop/", "d": L("صورة تثبيت USB", "USB installer image", "USB-Installationsabbild")},
            {"l": "Server", "href": "/download/server/", "d": L("نفس المثبّت، نوع «خادم»", "Same installer, kind “server”", "Gleicher Installer, Art „Server“")},
            {"l": L("الهاتف", "Phone", "Handy"), "href": "/download/phone/", "d": L("إصدار تجريبي للهاتف", "Experimental phone release", "Experimentelle Handy-Ausgabe")},
            {"l": L("آلة افتراضية", "Virtual machine", "Virtuelle Maschine"), "href": "/download/vm/", "d": L("للتجربة بأمان", "To try it safely", "Gefahrlos ausprobieren")},
            {"l": L("كل الإصدارات", "All releases", "Alle Ausgaben"), "href": "/releases/", "d": L("الملاحظات والحالة", "Notes and status", "Hinweise und Stand")},
        ]},
    ]},
    {"label": L("الأدلّة", "Guides", "Anleitungen"), "group": "install", "cols": [
        {"items": [
            {"l": L("التثبيت على حاسوب", "Install on a computer", "Auf einem Rechner installieren"), "href": "/install/desktop/", "d": L("Desktop وServer عبر USB", "Desktop and server via USB", "Desktop und Server per USB")},
            {"l": L("في آلة افتراضية", "In a virtual machine", "In einer virtuellen Maschine"), "href": "/install/vm/", "d": "QEMU · VMware"},
            {"l": L("على الهاتف", "On a phone", "Auf dem Handy"), "href": "/install/phone/", "d": "Samsung Galaxy A30"},
            {"l": L("التحقق من التنزيل", "Verify a download", "Download prüfen"), "href": "/install/verify/", "d": "SHA-256 · Ed25519"},
            {"l": L("تحديث النظام", "Update the system", "System aktualisieren"), "href": "/update/", "d": L("A/B مع رجوع تلقائي", "A/B with automatic fallback", "A/B mit automatischem Rückfall")},
        ]},
    ]},
    {"label": L("المساعدة", "Help", "Hilfe"), "group": "support", "cols": [
        {"items": [
            {"l": L("أسئلة شائعة", "Questions and answers", "Häufige Fragen"), "href": "/support/"},
            {"l": L("حساب Ultar", "Ultar account", "Ultar-Konto"), "href": "/account/"},
            {"l": L("الإبلاغ عن خطأ", "Report a problem", "Fehler melden"), "href": "/support/#contact"},
            {"l": L("الإبلاغ عن ثغرة أمنية", "Report a security issue", "Sicherheitslücke melden"), "href": "/security/#report"},
        ]},
    ]},
    {"label": L("الأخبار", "News", "Neuigkeiten"), "href": "/news/"},
    {"label": L("من نحن", "About", "Über uns"), "href": "/about/"},
]

SUBNAV = {
    "products": [
        ("Desktop", "/desktop/"), ("Server", "/server/"), (L("الهاتف", "Phone", "Handy"), "/phone/"),
        (L("النواة", "Kernel", "Kern"), "/kernel/"), (L("المجموعة", "Mesh", "Verbund"), "/mesh/"),
        (L("المساعد", "Helper", "Helfer"), "/assistant/"), (L("المتجر", "Store", "Store"), "/apps/"),
        (L("الأمان", "Security", "Sicherheit"), "/security/"), (L("العتاد", "Hardware", "Hardware"), "/hardware/"),
        (L("للمطوّرين", "Developers", "Entwickler"), "/developers/"), (L("النضج", "Maturity", "Reifegrad"), "/status/"),
    ],
    "download": [
        (L("نظرة عامة", "Overview", "Übersicht"), "/download/"), ("Desktop", "/download/desktop/"),
        ("Server", "/download/server/"), (L("الهاتف", "Phone", "Handy"), "/download/phone/"),
        (L("آلة افتراضية", "Virtual machine", "Virtuelle Maschine"), "/download/vm/"),
        (L("كل الإصدارات", "All releases", "Alle Ausgaben"), "/releases/"),
    ],
    "install": [
        (L("نظرة عامة", "Overview", "Übersicht"), "/install/"),
        (L("حاسوب", "Computer", "Rechner"), "/install/desktop/"),
        (L("آلة افتراضية", "Virtual machine", "Virtuelle Maschine"), "/install/vm/"),
        (L("الهاتف", "Phone", "Handy"), "/install/phone/"),
        (L("التحقق", "Verify", "Prüfen"), "/install/verify/"),
        (L("التحديث", "Update", "Aktualisieren"), "/update/"),
    ],
    "support": [
        (L("أسئلة شائعة", "Questions", "Fragen"), "/support/"), (L("حساب Ultar", "Ultar account", "Ultar-Konto"), "/account/"),
    ],
}

FOOTER = [
    {"h": L("المنتجات", "Products", "Produkte"), "items": [
        ("Ultar Desktop", "/desktop/"), ("Ultar Server", "/server/"), (L("Ultar للهاتف", "Ultar Phone", "Ultar Handy"), "/phone/"),
        (L("نواة Ultar", "Ultar kernel", "Ultar-Kern"), "/kernel/"), (L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "/mesh/"),
        (L("المساعد", "Helper", "Helfer"), "/assistant/"), (L("المتجر والتطبيقات", "Store and apps", "Store und Apps"), "/apps/"),
        (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/"),
        (L("لماذا Ultar", "Why Ultar", "Warum Ultar"), "/why/"), (L("مستوى النضج", "Maturity", "Reifegrad"), "/status/"),
    ]},
    {"h": L("التنزيل", "Get Ultar", "Ultar holen"), "items": [
        ("Desktop", "/download/desktop/"), ("Server", "/download/server/"), (L("الهاتف", "Phone", "Handy"), "/download/phone/"),
        (L("آلة افتراضية", "Virtual machine", "Virtuelle Maschine"), "/download/vm/"), (L("كل الإصدارات", "All releases", "Alle Ausgaben"), "/releases/"),
    ]},
    {"h": L("الأدلّة", "Guides", "Anleitungen"), "items": [
        (L("التثبيت على حاسوب", "Install on a computer", "Installieren"), "/install/desktop/"),
        (L("في آلة افتراضية", "In a virtual machine", "In einer VM"), "/install/vm/"),
        (L("على الهاتف", "On a phone", "Auf dem Handy"), "/install/phone/"),
        (L("التحقق من التنزيل", "Verify a download", "Download prüfen"), "/install/verify/"),
        (L("تحديث النظام", "Update the system", "Aktualisieren"), "/update/"),
    ]},
    {"h": L("المساعدة", "Help", "Hilfe"), "items": [
        (L("أسئلة شائعة", "Questions and answers", "Häufige Fragen"), "/support/"), (L("حساب Ultar", "Ultar account", "Ultar-Konto"), "/account/"),
        (L("الأمان والخصوصية", "Security and privacy", "Sicherheit"), "/security/"), (L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/"),
    ]},
    {"h": "KM Code Craft", "items": [
        (L("من نحن", "About", "Über uns"), "/about/"), (L("الأخبار", "News", "Neuigkeiten"), "/news/"),
        (L("خصوصية هذا الموقع", "Privacy of this site", "Datenschutz dieser Seite"), "/privacy/"), ("code-craft.tech", "https://code-craft.tech"),
    ]},
]

# ------------------------------------------------------------------ news (newest first)
NEWS = [
    {"date": "2026-12-10",
     "h": L("أول فحص للعتاد على Beelink", "The first hardware check on the Beelink", "Erste Hardware-Prüfung am Beelink"),
     "p": L("عمل Ultar OS 0.9.5 مباشرة على Beelink GTi15 Ultra: جاهز بعد 2.4–2.8 ثانية، وحماية DMA مع إعادة توجيه المقاطعات لـ31 جهازاً دون أي خطأ، والشبكة السلكية بسرعة 10 غيغابت/ث، ونواة الرسوميات وبرنامج Wi-Fi الثابت يعملان، والانضمام إلى Wi-Fi بـWPA2، وملفات حتى 2000 ميغابايت، و14 من 15 تطبيقاً للنظام. ما زال مفتوحاً: مرور البيانات عبر Wi-Fi، وTor في المتصفح، وSecure Boot مفعّلاً، والتثبيت، والتحديث، والإدخال، والصوت – [كل النتائج](/status/).",
            "Ultar OS 0.9.5 ran directly on the Beelink GTi15 Ultra: ready after 2.4–2.8 s, DMA protection with interrupt remapping for 31 devices without a single fault, the wired network at 10 Gbit/s, the graphics core and the Wi-Fi firmware run, Wi-Fi sign-in with WPA2, files up to 2000 MiB and 14 of 15 system apps. Still open: data over Wi-Fi, Tor in the browser, Secure Boot on, installation, update, input and sound – [all results](/status/).",
            "Ultar OS 0.9.5 lief direkt auf dem Beelink GTi15 Ultra: bereit nach 2,4–2,8 s, DMA-Schutz mit Unterbrechungs-Umleitung für 31 Geräte ohne einen Fehler, Kabelnetz mit 10 Gbit/s, Grafikkern und WLAN-Firmware laufen, Anmeldung im WLAN mit WPA2, Dateien bis 2000 MiB und 14 von 15 System-Apps. Offen sind der Datenverkehr über WLAN, Tor im Browser, Secure Boot an, Installation, Update, Eingabe und Ton – [alle Ergebnisse](/status/).")},
    {"date": "2026-12-10",
     "h": L("ما قبل الإنتاج: تحصين مُثبَت وتقييم صادق", "Pre-production: proven hardening and an honest score", "Pre-Production: belegte Härtung und ehrliche Bewertung"),
     "p": L("منذ 6 ديسمبر نعمل نحو هدف «جاهز لما قبل الإنتاج»: كل المتطلبات البرمجية مكتملة ومختبَرة آلياً قبل أن يبدأ فحص العتاد. أُثبت حديثاً في المحاكي (CI): كود النواة لا يكون قابلاً للكتابة والتنفيذ معاً (W^X)، وSMEP/SMAP إلزاميان، وتوقّف النواة له حالة محددة مع سجلّ للعطل، وسلسلة الإقلاع بمفاتيح Secure Boot خاصة بنا وشهادة مفتاح فرعي، وحماية من النسخ الأقدم عبر TPM، وبناء قابل للتكرار. تقييمنا: 6 من 10 – [أين نقف](/status/). وجديد في الموقع: [لماذا Ultar](/why/) مع المقارنة بالأنظمة الأخرى.",
            "Since 6 December we have been working towards PRE-PRODUCTION-READY: every software requirement done and tested automatically before the hardware check begins. Newly proven in the emulator (CI): kernel code is never writable and executable at once (W^X), SMEP/SMAP are required, a kernel stop ends in a defined state with a crash record, the start chain uses our own Secure Boot keys and a sub-key certificate, a TPM blocks older versions, and builds are reproducible. Our score: 6 of 10 – [where we stand](/status/). New on this site: [Why Ultar](/why/) with the comparison to other systems.",
            "Seit dem 06.12. arbeiten wir auf die Stufe „Pre-Production-reif“ hin: alle Software-Anforderungen erfüllt und automatisch geprüft, bevor die Hardware-Prüfung beginnt. Neu im Emulator (CI) belegt: Kern-Code ist nie zugleich beschreib- und ausführbar (W^X), SMEP/SMAP sind Pflicht, ein Kernstopp endet in einem festen Zustand mit Absturzprotokoll, die Startkette nutzt eigene Secure-Boot-Schlüssel und ein Unterschlüssel-Zertifikat, ein TPM sperrt ältere Fassungen, und die Bauten sind reproduzierbar. Unsere Bewertung: 6 von 10 – [wo wir stehen](/status/). Neu auf dieser Seite: [Warum Ultar](/why/) mit dem Vergleich zu anderen Systemen.")},
    {"date": "2026-12-05",
     "h": L("الإصدار 0.9.0 كتحديث للنظام، وجديد Beelink", "Release 0.9.0 as a system update, and news from the Beelink", "Ausgabe 0.9.0 als Systemaktualisierung und Neues vom Beelink"),
     "p": L("صدر Ultar OS 0.9.0 كتحديث موقّع للنظام: الإعدادات ← تحديث النظام (انظر [صفحة التحديث](/update/))؛ أما صورة التثبيت المتاحة للتنزيل فما زالت 0.8.3 حالياً. وما يلي هو حال التطوير اليوم ويصل مع إصدار لاحق. بالقياس على Beelink GTi15 Ultra: تبقى النواة في وضع الخمول ساكنة نحو 97% من الوقت على 16 نواة (وفي المحاكي نحو 99.8%، وكانت نحو 37%). وعلى الجهاز تعمل أقراص NVMe بالمقاطعات (MSI-X)، وحماية الذاكرة VT-d مفعّلة بوحدتيها، ووحدة رسوميات Intel تبدأ مباشرة على الجهاز، واختُبر عليه تسليم الملفات المفتوحة إلى التطبيقات وتشغيل مهام الحساب في خلية خاصة. بطاقة Wi-Fi ‏BE200: أُصلح خطأ في تبادل المفاتيح، وبُني تفضيل نطاق 5 جيجاهرتز و802.11ac بعرض 80 ميجاهرتز – والاختبار على الجهاز لم يُجرَ بعد. البلوتوث: يُحمَّل برنامجه، وبُنيت طبقته للوحة المفاتيح والفأرة، ونجح اقتران واحد على الجهاز؛ والإثبات بلوحة مفاتيح وفأرة حقيقيتين ما زال ناقصاً، والصوت عبر البلوتوث يأتي لاحقاً. الإعدادات تعرض Wi-Fi والشبكة السلكية منفصلتين (مبني ولم يُختبر بعد على الجهاز). والتثبيت صار عبر الواجهة الرسومية فقط: أُزيل برنامج التثبيت القديم من النواة (مختبَر في المحاكي). وحدة NPU: التعريف والواجهة البرمجية يعملان بعتاد حقيقي ممرَّر إلى المحاكي، والحساب عليها لم يعمل بعد. قيد التحضير: تسجيل الدخول إلى حساب Ultar بحساب عملاء KM برمز أو رمز QR (انظر [حساب Ultar](/account/)). ونعمل على مسار حساب خاص بنا لنماذج الذكاء الاصطناعي على معالج الرسوميات؛ اختُبر على حاسوب اختبار ولم يُدمج بعد في النظام. وبعد مراجعة أمنية أجريناها زِيد تحصين النظام. وبيئة تشغيل تطبيقات Android تعمل في المحاكي على نواة Ultar؛ والتجربة بتطبيق حقيقي لم تُجرَ بعد.",
            "Ultar OS 0.9.0 is published as a signed system update: Settings → System update (see the [update page](/update/)); the installer image for download stays 0.8.3 for now. What follows is the state of development today and arrives with a later release. Measured on the Beelink GTi15 Ultra: when idle, the kernel rests about 97 % of the time across 16 cores (in the emulator about 99.8 %, about 37 % before). On the device the NVMe disks work with interrupts (MSI-X), VT-d memory protection is on with both units, the Intel graphics core starts directly on the device, and handing open files to apps and running compute jobs in a cell of their own are tested there. Wi-Fi (BE200): a fault in the key exchange is fixed, and the preference for 5 GHz and 802.11ac with 80 MHz are built – the test on the device is still to come. Bluetooth: the firmware loads, the stack for keyboard and mouse is built and one pairing succeeded on the device; the proof with a real keyboard and mouse is still missing, and sound over Bluetooth comes later. Settings show Wi-Fi and cable separately (built, not yet tested on the device). Installation now goes through the graphical interface only: the old installer inside the kernel is removed (tested in the emulator). The NPU: driver and interface run with passed-through hardware in the emulator; computing on it does not work yet. In preparation: signing in to the Ultar account with the KM customer account by code or QR code (see [Ultar account](/account/)). We are also working on our own inference path for AI models on the graphics chip; it is tested on a test computer and not yet built into the system. After a security review of our own, the system was hardened further. The runtime for Android apps runs in the emulator on the Ultar kernel; the test with a real app is still to come.",
            "Ultar OS 0.9.0 ist als signierte Systemaktualisierung veröffentlicht: Einstellungen → Systemaktualisierung (siehe [Aktualisieren](/update/)); das Installationsabbild zum Herunterladen bleibt vorerst 0.8.3. Was folgt, ist der Stand der Entwicklung von heute und kommt mit einer späteren Ausgabe. Am Beelink GTi15 Ultra gemessen: im Leerlauf ruht der Kern rund 97 % der Zeit über 16 Kerne (im Emulator rund 99,8 %, vorher rund 37 %). Am Gerät arbeiten die NVMe-Platten mit Unterbrechungen (MSI-X), der Speicherschutz VT-d ist mit beiden Einheiten ein, der Intel-Grafikkern startet direkt am Gerät, und die Übergabe geöffneter Dateien an Apps sowie Rechenaufgaben in einer eigenen Zelle sind dort geprüft. WLAN (BE200): ein Fehler im Schlüsselaustausch ist behoben, die Bevorzugung von 5 GHz und 802.11ac mit 80 MHz sind gebaut – der Test am Gerät steht aus. Bluetooth: die Firmware wird geladen, der Stack für Tastatur und Maus ist gebaut, eine Kopplung ist am Gerät gelungen; der Beleg mit echter Tastatur und Maus fehlt noch, Ton über Bluetooth kommt später. Die Einstellungen zeigen WLAN und Kabel getrennt (gebaut, am Gerät noch nicht geprüft). Installiert wird nur noch über die grafische Oberfläche: der alte Installer im Kern ist entfernt (im Emulator geprüft). Die NPU: Treiber und Schnittstelle laufen über durchgereichte Hardware im Emulator, gerechnet wird darauf noch nicht. In Vorbereitung: die Anmeldung am Ultar-Konto mit dem KM-Kundenkonto über Code oder QR-Code (siehe [Ultar-Konto](/account/)). Außerdem arbeiten wir an einem eigenen Rechenweg für KI-Modelle auf dem Grafikchip; er ist auf einem Testrechner geprüft und noch nicht ins System eingebaut. Nach einer eigenen Sicherheitsprüfung wurde das System weiter gehärtet. Die Laufzeit für Android-Apps läuft im Emulator auf dem Ultar-Kern; der Test mit einer echten App steht noch aus.")},
    {"date": "2026-11-30",
     "h": L("شاشة ثانية ومحطة توصيل USB-C على Beelink", "Second screen and USB-C dock on the Beelink", "Zweiter Bildschirm und USB-C-Dock am Beelink"),
     "p": L("تعريف Intel الرسومي يعمل الآن افتراضياً مع حماية عند الإقلاع، ويشغّل شاشة ثانية عبر DisplayPort أو HDMI، حتى عند توصيلها أثناء التشغيل. يتعرّف Ultar على منفذ USB في محطة توصيل USB-C وعلى الكاميرا الموصولة بها. تعريف USB4/Thunderbolt الخاص بنا يقرأ موجّه المضيف؛ تسريع الرسوميات ووحدة NPU ما زالا قيد العمل.",
            "Our Intel graphics driver is now on by default, with a guard at start, and drives a second screen over DisplayPort or HDMI, also when it is plugged in while running. Ultar recognises the USB hub of a USB-C dock and the camera attached to it. Our own USB4/Thunderbolt driver reads the host router; graphics acceleration and the NPU are still in progress.",
            "Unser Intel-Grafiktreiber ist jetzt standardmäßig ein, mit einer Startwache, und betreibt einen zweiten Bildschirm über DisplayPort oder HDMI, auch wenn er im Betrieb eingesteckt wird. Ultar erkennt den USB-Hub eines USB-C-Docks und die Kamera daran. Unser eigener USB4/Thunderbolt-Treiber liest den Host-Router; Grafikbeschleunigung und NPU sind noch in Arbeit.")},
    {"date": "2026-11-30",
     "h": L("Ultar OS يقلع مباشرة على جهاز حقيقي", "Ultar OS starts directly on real hardware", "Ultar OS startet direkt auf echter Hardware"),
     "p": L("على Beelink GTi15 Ultra تصبح النواة جاهزة بعد أقل من أربع ثوانٍ، وتظهر شاشة القفل بعد نحو خمس ثوانٍ. تعريف Intel الرسومي الخاص بنا يتسلّم الشاشة، وبرنامج بطاقة Wi-Fi ‏(BE200) يعمل الآن عبر تعريفنا – الاتصال بالشبكات اللاسلكية هو الخطوة التالية. وتتحرك الفأرة كما في Windows، وتطلب قائمة التشغيل في شاشة الدخول تأكيداً قبل الإيقاف.",
            "On the Beelink GTi15 Ultra the kernel is ready in under four seconds and the lock screen appears after about five. Our own Intel graphics driver takes over the screen, and the firmware of the Wi-Fi card (BE200) now runs through our driver – connecting to wireless networks is the next step. The mouse moves as on Windows, and the power menu on the sign-in screen asks before switching off.",
            "Auf dem Beelink GTi15 Ultra ist der Kern nach weniger als vier Sekunden bereit, der Sperrbildschirm erscheint nach etwa fünf. Unser eigener Intel-Grafiktreiber übernimmt den Bildschirm, und die Firmware der WLAN-Karte (BE200) läuft jetzt über unseren Treiber – das Verbinden mit Funknetzen ist der nächste Schritt. Die Maus bewegt sich wie unter Windows, und das Ein/Aus-Menü der Anmeldung fragt vor dem Ausschalten nach.")},
    {"date": "2026-11-28",
     "h": L("تشفير البيانات وSSH وشبكة USB-C على نواة Ultar", "Data encryption, SSH and USB-C networking on the Ultar kernel", "Datenverschlüsselung, SSH und USB-C-Netz auf dem Ultar-Kern"),
     "p": L("برنامج التثبيت يشفّر قسم البيانات بعبارة مرور، ويطلبها النظام عند الإقلاع بشاشة فتح رسومية. خادم SSH مكتوب بلغة Rust يعمل مباشرة على نواتنا (مفاتيح فقط)، والاتصال بالشبكة عبر كابل USB-C يعمل. وتُطبَّق اللغة والمظهر وحجم النص فوراً دون إعادة تشغيل.",
            "The installer encrypts the data partition with a passphrase, and the system asks for it at start on a graphical unlock screen. An SSH server written in Rust runs directly on our kernel (keys only), and networking over a USB-C cable works. Language, theme and text size now apply at once, without a restart.",
            "Der Installer verschlüsselt die Datenpartition mit einer Passphrase, das System fragt sie beim Start auf einem grafischen Entsperr-Bildschirm ab. Ein SSH-Server in Rust läuft direkt auf unserem Kern (nur Schlüssel), und Netz über ein USB-C-Kabel funktioniert. Sprache, Thema und Textgröße wirken jetzt sofort, ohne Neustart.")},
    {"date": "2026-11-28",
     "h": L("الإصدار 0.8.1: تحديثات النظام عبر الشبكة", "Release 0.8.1: system updates over the network", "Ausgabe 0.8.1: Systemaktualisierungen über das Netz"),
     "p": L("الإعدادات ← تحديث النظام: بحث، تنزيل، تثبيت، ثم إعادة تشغيل. يُكتب التحديث في القسم الثاني (A/B) وتبقى النسخة السابقة جاهزة. الأجهزة المثبّت عليها 0.8.0 تحتاج إلى إعادة تثبيت مرة واحدة. التفاصيل في [صفحة التحديث](/update/).",
            "Settings → System update: check, download, install, restart. The update goes into the second slot (A/B) and the previous version stays ready. Computers with 0.8.0 need one reinstall. Details on the [update page](/update/).",
            "Einstellungen → Systemaktualisierung: suchen, herunterladen, installieren, neu starten. Die Aktualisierung landet im zweiten Bereich (A/B), die vorige Fassung bleibt bereit. Rechner mit 0.8.0 brauchen einmal eine Neuinstallation. Einzelheiten auf der [Update-Seite](/update/).")},
    {"date": "2026-11-26",
     "h": L("التثبيت الرسومي مكتمل ومختبَر", "The graphical installation, complete and tested", "Grafische Installation vollständig geprüft"),
     "p": L("الخطوات الست عشرة كلها تُختبر آلياً: من اللغة حتى إعادة التشغيل، ثم الإقلاع الأول من القرص المثبّت. ويأخذ الإقلاع الأول كل اختياراتك: اللغة ولوحة المفاتيح والمنطقة الزمنية والمكوّنات.",
            "All sixteen steps are tested automatically: from language to restart, then the first start from the installed disk. The first start takes over all your choices: language, keyboard, time zone and components.",
            "Alle sechzehn Schritte werden automatisch geprüft: von der Sprache bis zum Neustart, dann der erste Start von der installierten Platte. Der Erststart übernimmt alle Antworten: Sprache, Tastatur, Zeitzone und Komponenten.")},
    {"date": "2026-11-26",
     "h": L("إصدار الهاتف التجريبي 0.8.0-phone", "Experimental phone release 0.8.0-phone", "Experimentelle Handy-Ausgabe 0.8.0-phone"),
     "p": L("واجهة الهاتف الخاصة: شاشة القفل، الشاشة الرئيسية، الإعدادات السريعة، التطبيقات الأخيرة. صورة USB لأجهزة x86_64 وحزمة لهاتف Samsung Galaxy A30 للتجربة.",
            "The phone's own interface: lock screen, home screen, quick settings, recent apps. A USB image for x86_64 devices and a package for the Samsung Galaxy A30 to try.",
            "Die eigene Handy-Oberfläche: Sperrbildschirm, Startbildschirm, Schnelleinstellungen, zuletzt benutzte Apps. Ein USB-Abbild für x86_64-Geräte und ein Paket für das Samsung Galaxy A30 zum Ausprobieren.")},
    {"date": "2026-11-25",
     "h": L("Ultar OS 0.8.0 تجريبي متاح للتنزيل", "Ultar OS 0.8.0 beta available", "Ultar OS 0.8.0 Beta verfügbar"),
     "p": L("أول صورة تثبيت عامة بنواة Ultar الخاصة، مع مكالمات صوت وصورة مشفّرة من طرف إلى طرف عبر رقم Ultar. الخادم يوصل الطرفين فقط ولا يحفظ شيئاً عن المكالمة.",
            "The first public installer image with our own Ultar kernel, with end-to-end encrypted voice and video calls over the Ultar number. The server only connects the two sides and keeps nothing about the call.",
            "Das erste öffentliche Installationsabbild mit dem eigenen Ultar-Kern, mit Ende-zu-Ende verschlüsselten Sprach- und Videoanrufen über die Ultar-Nummer. Der Server verbindet nur und speichert nichts über den Anruf.")},
    {"date": "2026-11-24",
     "h": L("مجموعة الأجهزة والمساعد المحلي", "Device mesh and local helper", "Geräteverbund und lokaler Helfer"),
     "p": L("أجهزتك تتعرّف على بعضها، تُقرَن مرة واحدة برمز من ستة أرقام، وتتابع العمل من جهاز إلى آخر – والجهاز الهدف يسأل دائماً. والمساعد يعمل بنموذج على جهازك أو على جهاز مقترن.",
            "Your devices find each other, pair once with a six-digit code and carry work from one to another – the target device always asks. The helper works with a model on your device or on a paired one.",
            "Ihre Geräte finden sich, werden einmal mit einem sechsstelligen Code gekoppelt und geben Arbeit weiter – das Zielgerät fragt immer. Der Helfer arbeitet mit einem Modell auf Ihrem oder einem gekoppelten Gerät.")},
]

# ------------------------------------------------------------------ shared pieces
PROMISE = [
    {"h": L("سريع من أول لمسة", "Fast from the first touch", "Schnell ab der ersten Berührung"),
     "p": L("يقلع خلال ثوانٍ، ويستجيب فوراً، ويستهلك القليل من الذاكرة – فيبقى جهازك سريعاً بعد سنوات كما في يومه الأول.",
            "Starts in seconds, answers at once and uses little memory – so your device stays as fast years later as on its first day.",
            "Startet in Sekunden, reagiert sofort und braucht wenig Speicher – so bleibt Ihr Gerät nach Jahren so schnell wie am ersten Tag.")},
    {"h": L("جهازك ملكك", "Your device is yours", "Ihr Gerät gehört Ihnen"),
     "p": L("لا برامج مخفية، لا إعلانات، لا تتبّع. لا شيء يعمل على جهازك دون علمك.",
            "No hidden software, no ads, no tracking. Nothing runs on your device without you knowing.",
            "Keine versteckte Software, keine Werbung, kein Tracking. Nichts läuft ohne Ihr Wissen.")},
    {"h": L("خصوصية بلا تنازل", "Privacy without compromise", "Datenschutz ohne Kompromiss"),
     "p": L("مكالماتك مشفّرة من طرف إلى طرف، وبياناتك لا تغادر جهازك إلا بإذنك، والتشخيص والموقع مطفآن من البداية.",
            "Your calls are end-to-end encrypted, your data leaves your device only with your permission, diagnostics and location are off from the start.",
            "Anrufe sind Ende-zu-Ende verschlüsselt, Daten verlassen das Gerät nur mit Ihrer Erlaubnis, Diagnose und Standort sind von Anfang an aus.")},
    {"h": L("يعمل بلا إنترنت", "Works without internet", "Funktioniert ohne Internet"),
     "p": L("التثبيت والتعريفات تعمل دون اتصال، والمتجر يعمل بآخر فهرس موثوق – يكفي ذاكرة USB.",
            "Installation and drivers work offline, and the store keeps working with the last trusted catalogue – a USB stick is enough.",
            "Installation und Treiber gehen offline, der Store arbeitet mit dem letzten vertrauenswürdigen Katalog weiter – ein USB-Stick genügt.")},
    {"h": L("لا يتعطّل بعد التحديث", "Never broken by an update", "Kein Update legt Sie lahm"),
     "p": L("كل تحديث موقّع ويُثبَّت بجانب النسخة الحالية. إذا فشل شيء، يعود النظام تلقائياً إلى النسخة السابقة.",
            "Every update is signed and installed next to the current version. If anything fails, the system returns to the previous one by itself.",
            "Jedes Update ist signiert und wird neben der aktuellen Fassung installiert. Geht etwas schief, kehrt das System selbst zur vorigen zurück.")},
    {"h": L("يتكيّف مع جهازك", "Adapts to your device", "Passt sich Ihrem Gerät an"),
     "p": L("النظام يعرف عتاد جهازك ويضبط نفسه عليه. صِل هاتفك بشاشة ولوحة مفاتيح فيصبح حاسوباً كاملاً.",
            "The system knows your hardware and tunes itself to it. Connect your phone to a screen and keyboard and it becomes a full computer.",
            "Das System kennt Ihre Hardware und stellt sich darauf ein. Handy an Bildschirm und Tastatur – und es wird zum vollwertigen Computer.")},
    {"h": L("مساعد ذكي داخل جهازك", "A smart helper inside your device", "Ein kluger Helfer im Gerät"),
     "p": L("الذكاء الاصطناعي يعمل على جهازك نفسه، دون سحابة. وبعد اكتمال التحكم الصوتي: قل «Hey KM» وتحدّث بالعربية أو الإنجليزية.",
            "The AI runs on your device itself, without a cloud. Once voice control is finished: say “Hey KM” and talk in Arabic or English.",
            "Die KI läuft auf Ihrem Gerät selbst, ohne Cloud. Sobald die Sprachsteuerung fertig ist: „Hey KM“ sagen und Arabisch oder Englisch sprechen.")},
    {"h": L("برامجك تبقى معك", "Your programs stay with you", "Ihre Programme bleiben bei Ihnen"),
     "p": L("النظام صغير ويحتوي ما تحتاجه فقط. ما تريده تضيفه من المتجر وتزيله دون أثر.",
            "The system is small and holds only what you need. Add what you want from the store and remove it without a trace.",
            "Das System ist klein und enthält nur, was Sie brauchen. Was Sie wollen, holen Sie aus dem Store und entfernen es spurlos.")},
]

STRENGTHS = [
    {"h": L("نواة خاصة بلغة Rust", "Its own kernel in Rust", "Eigener Kern in Rust"), "ev": "ci",
     "p": L("ليست Linux ولا مشتقة منه: الذاكرة والعمليات وأنظمة الملفات والشبكة والتعريفات بلغة Rust. كل موضع `unsafe` في النواة مبرَّر (كان 230 دون تبرير، والآن 0)، وكود النواة لا يكون قابلاً للكتابة والتنفيذ معاً (W^X).",
            "Not Linux and not derived from it: memory, processes, file systems, network and drivers in Rust. Every `unsafe` place in the kernel is justified (230 were not, now 0), and kernel code is never writable and executable at once (W^X).",
            "Nicht Linux und nicht davon abgeleitet: Speicher, Prozesse, Dateisysteme, Netz und Treiber in Rust. Jede `unsafe`-Stelle im Kern ist begründet (vorher 230 ohne Begründung, jetzt 0), und Kern-Code ist nie zugleich beschreib- und ausführbar (W^X)."),
     "src": L("الإثبات: CI في المحاكي، 2026-12-09", "Proof: emulator CI, 2026-12-09", "Beleg: Emulator-CI, 09.12.2026")},
    {"h": L("كل تطبيق في خليته", "Every app in its own cell", "Jede App in eigener Zelle"), "ev": "ci",
     "p": L("مستخدم خاص، ورؤية خاصة لنظام الملفات، وشبكة خاصة، ومرشّح لاستدعاءات النظام. الشبكة والمجلدات والكاميرا فقط بعد إذنك.",
            "Its own user, its own view of the file system, its own network and a filter for system calls. Network, folders and camera only after your permission.",
            "Eigener Benutzer, eigene Sicht aufs Dateisystem, eigenes Netz und ein Filter für Systemaufrufe. Netz, Ordner und Kamera nur nach Ihrer Freigabe."),
     "src": L("الإثبات: اختبارات الصلاحيات والخلايا والشبكة في CI", "Proof: rights, cell and network tests in CI", "Beleg: Rechte-, Zellen- und Netztests in der CI")},
    {"h": L("برامج Ubuntu – معزولة", "Ubuntu programs – isolated", "Programme aus Ubuntu – abgeschottet"), "ev": "ci",
     "p": L("حزم `.deb` من Ubuntu 26.04 تُثبَّت وتعمل على نواة Ultar – كلٌّ في خليته، دون صلاحيات النظام، والشبكة مطفأة افتراضياً. وبرامج Windows تعمل عبر Wine في المحاكي؛ أما تطبيقات Android فبيئتها تبدأ، والتجربة بتطبيق حقيقي لم تُجرَ بعد.",
            "`.deb` packages from Ubuntu 26.04 install and run on the Ultar kernel – each in its own cell, without system rights, network off by default. Windows programs run through Wine in the emulator; for Android apps the runtime starts, the test with a real app is still to come.",
            "`.deb`-Pakete aus Ubuntu 26.04 lassen sich auf dem Ultar-Kern installieren und starten – jedes in eigener Zelle, ohne Systemrechte, Netz standardmäßig aus. Windows-Programme laufen über Wine im Emulator; für Android-Apps startet die Laufzeit, der Test mit einer echten App steht noch aus."),
     "src": L("الإثبات: تثبيت وتشغيل وصورة وإزالة في CI", "Proof: install, start, screenshot, removal in CI", "Beleg: Installieren, Starten, Bildschirmfoto, Entfernen in der CI")},
    {"h": L("مفحوص من أول أمر", "Checked from the first instruction", "Geprüft ab dem ersten Befehl"), "ev": "ci",
     "p": L("Secure Boot بمفاتيحنا الخاصة، ومحمِّل ونواة موقّعان، ونظام تُفحص كل كتلة منه، وشريحة TPM تمنع النسخ الأقدم.",
            "Secure Boot with our own keys, a signed loader and kernel, a system checked block by block, and a TPM that blocks older versions.",
            "Secure Boot mit eigenen Schlüsseln, signierter Lader und Kern, ein System, das blockweise geprüft wird, und ein TPM, das ältere Fassungen sperrt."),
     "src": L("الإثبات: Secure Boot ‏45 فحصاً، صورة الإقلاع 21 – CI", "Proof: Secure Boot 45 checks, boot image 21 – CI", "Beleg: Secure Boot 45 Prüfungen, Startabbild 21 – CI")},
    {"h": L("تحديثات لا تعطّل شيئاً", "Updates that break nothing", "Updates, die nichts kaputt machen"), "ev": "ci",
     "p": L("النظام الجديد يُكتب في النسخة الثانية (A/B) ويقلع تجريبياً. إن فشل، يعود الجهاز وحده إلى النسخة السابقة.",
            "The new system goes into the second copy (A/B) and starts on trial. If it fails, the device returns to the previous one by itself.",
            "Das neue System kommt in die zweite Kopie (A/B) und startet zur Probe. Scheitert es, kehrt das Gerät von selbst zur vorigen zurück."),
     "src": L("الإثبات: اختبار A/B بـ 58 فحصاً في CI", "Proof: A/B test with 58 checks in CI", "Beleg: A/B-Test mit 58 Prüfungen in der CI")},
    {"h": L("مساعد يسأل قبل أن يفعل", "A helper that asks first", "Ein Helfer, der zuerst fragt"), "ev": "lab",
     "p": L("محلي أولاً، مطفأ افتراضياً، وبالقدرات التي سمحت بها فقط. الإرسال والحذف والدفع يسأل عنها النظام في نافذته الخاصة.",
            "Local first, off by default, only with the abilities you allowed. Sending, deleting and paying are asked by the system in its own window.",
            "Zuerst lokal, standardmäßig aus, nur mit freigegebenen Fähigkeiten. Senden, Löschen und Zahlen fragt das System im eigenen Fenster."),
     "src": L("الإثبات: اختبارات الوحدات في CI؛ على الجهاز لم يُختبر بعد", "Proof: unit tests in CI; not yet on the device", "Beleg: Unit-Tests in der CI; am Gerät noch nicht")},
    {"h": L("صغير", "Small", "Klein"), "ev": "pub",
     "p": L("صورة التثبيت 0.8.3 حجمها 51 ميغابايت (مضغوطة). للمقارنة: Ubuntu 26.04.1 Desktop ‏6.5 غيغابايت. يأتي Ultar ببرامج أقل؛ والمزيد من المتجر.",
            "The 0.8.3 installer image is 51 MB (compressed). For comparison: Ubuntu 26.04.1 Desktop is 6.5 GB. Ultar brings fewer programs; more come from the store.",
            "Das Installationsabbild 0.8.3 ist 51 MB groß (komprimiert). Zum Vergleich: Ubuntu 26.04.1 Desktop 6,5 GB. Ultar bringt weniger Programme mit; weitere kommen aus dem Store."),
     "src": L("المصدر: [قائمة الإصدارات](/releases/)، وreleases.ubuntu.com ‏(2026-12-10)", "Source: [list of releases](/releases/), releases.ubuntu.com (2026-12-10)", "Quelle: [Liste der Ausgaben](/releases/), releases.ubuntu.com (10.12.2026)")},
    {"h": L("هادئ في وضع الخمول", "Calm when idle", "Ruhig im Leerlauf"), "ev": "dev",
     "p": L("على Beelink GTi15 Ultra تبقى النواة ساكنة 99.6% من الوقت عبر 16 نواة عندما لا يُطلب منها شيء – ما يعني طاقة أقل ومروحة أهدأ.",
            "On the Beelink GTi15 Ultra the kernel rests 99.6 % of the time across 16 cores when nothing is asked of it – less power, a quieter fan.",
            "Am Beelink GTi15 Ultra ruht der Kern 99,6 % der Zeit über 16 Kerne, wenn nichts zu tun ist – weniger Strom, leiserer Lüfter."),
     "src": L("الإثبات: قياس لمدة 10 ثوانٍ على الجهاز، 2026-12-10", "Proof: a 10-second measurement on the device, 2026-12-10", "Beleg: 10-s-Messung am Gerät, 10.12.2026")},
    {"h": L("العربية لغة الأصل", "Arabic as the source language", "Arabisch als Ausgangssprache"), "ev": "ci",
     "p": L("كل نص يُكتب أولاً بالعربية: صيغ الجمع الست، والتاريخ الهجري على شاشة القفل، وبحث يتجاوز الحركات. ثم الإنجليزية والألمانية.",
            "Every text is written in Arabic first: the six plural forms, the Hijri date on the lock screen, a search that skips vowel marks. English and German follow.",
            "Jeder Text entsteht zuerst auf Arabisch: sechs Mehrzahlformen, Hijri-Datum auf dem Sperrbildschirm, eine Suche, die Vokalzeichen übergeht. Englisch und Deutsch folgen."),
     "src": L("الإثبات: صور الشاشة من CI واختبارات اللغة", "Proof: CI screenshots and language tests", "Beleg: Bildschirmfotos der CI und Sprachtests")},
]

STATUS_NOW = {
    "ok": [
        L("الإقلاع عبر UEFI على حواسيب x86_64، في VMware وQEMU", "Start via UEFI on x86_64 computers, in VMware and QEMU", "Start über UEFI auf x86_64-Rechnern, in VMware und QEMU"),
        L("جلسة سطح المكتب: مركّب النوافذ، الشريط، شاشة القفل، حوارات النظام", "The desktop session: compositor, bar, lock screen, system dialogs", "Die Desktop-Sitzung: Compositor, Leiste, Sperrbildschirm, Systemdialoge"),
        L("المتجر والإعدادات والملفات كتطبيقات مستقلة، وحزم موقّعة من خادم المتجر", "Store, Settings and Files as separate apps, and signed packages from the store server", "Store, Einstellungen und Dateien als eigene Apps, signierte Pakete vom Store-Server"),
        L("تحديثات النظام الموقّعة على النسختين A/B مع الرجوع التلقائي (عبر الشبكة من 0.8.1؛ وصدر 0.9.0 كتحديث)", "Signed system updates on the two A/B copies with automatic fallback (over the network from 0.8.1; 0.9.0 is out as an update)", "Signierte System-Updates auf zwei A/B-Kopien mit automatischem Rückfall (über das Netz ab 0.8.1; 0.9.0 ist als Update veröffentlicht)"),
        L("الملفات ومحرّر النصوص والطرفية ومتصفح وضع القراءة، وقارئ PDF ومعالج النصوص والجداول", "Files, text editor, terminal and a reading-mode browser, plus PDF reader, word processor and spreadsheets", "Dateien, Texteditor, Terminal und ein Browser im Lesemodus, dazu PDF-Leser, Textverarbeitung und Tabellen"),
    ],
    "new": [
        L("تحصين ما قبل الإنتاج، مُثبَت في المحاكي: W^X في النواة، SMEP/SMAP، توقّف محدد للنواة، سلسلة إقلاع بمفاتيح Secure Boot خاصة، حدّ أدنى عبر TPM ضد النسخ الأقدم، بناء قابل للتكرار؛ وحماية النواة وحماية DMA على الجهاز أيضاً منذ 2026-12-10 – [أين نقف](/status/)",
          "Pre-production hardening, proven in the emulator: W^X in the kernel, SMEP/SMAP, a defined kernel stop, a start chain with our own Secure Boot keys, a TPM floor against older versions, reproducible builds; kernel and DMA protection also on the device since 2026-12-10 – [where we stand](/status/)",
          "Härtung für Pre-Production, im Emulator belegt: W^X im Kern, SMEP/SMAP, definierter Kernstopp, Startkette mit eigenen Secure-Boot-Schlüsseln, TPM-Untergrenze gegen ältere Fassungen, reproduzierbare Bauten; Kern- und DMA-Schutz seit 10.12. auch am Gerät – [wo wir stehen](/status/)"),
        L("برامج Ubuntu ‏(.deb) على نواة Ultar، كلٌّ في خليته: تثبيت وتشغيل وإزالة مختبَرة في المحاكي", "Ubuntu programs (.deb) on the Ultar kernel, each in its own cell: installing, starting and removing tested in the emulator", "Ubuntu-Programme (.deb) auf dem Ultar-Kern, jedes in eigener Zelle: Installieren, Starten und Entfernen im Emulator geprüft"),
        L("مكالمات صوت وصورة مشفّرة من طرف إلى طرف: مكتملة البناء، مع الصوت وكاميرات USB في النواة", "End-to-end encrypted voice and video calls: built and finished, with sound and USB cameras in the kernel", "Ende-zu-Ende verschlüsselte Sprach- und Videoanrufe: fertig gebaut, mit Ton und USB-Kameras im Kern"),
        L("الإقلاع مباشرة على جهاز حقيقي (Beelink GTi15 Ultra): النواة جاهزة بعد 2.4–2.8 ثانية، مع حماية DMA لكل جهاز", "Starting directly on real hardware (Beelink GTi15 Ultra): the kernel is ready after 2.4–2.8 seconds, with DMA protection for every device", "Direktstart auf echter Hardware (Beelink GTi15 Ultra): der Kern ist nach 2,4–2,8 Sekunden bereit, mit DMA-Schutz für jedes Gerät"),
        L("تعريف Intel الرسومي الخاص بنا مفعّل افتراضياً: يتسلّم الشاشة على الجهاز مع اختيار معدّل التحديث (60–144 هرتز)؛ أما HDMI والشاشة الثانية والتوصيل أثناء التشغيل فمبنية ولم تُختبر بعد على الجهاز", "Our own Intel graphics driver on by default: it takes over the screen on the device, with the choice of refresh rate (60–144 Hz); HDMI, a second screen and plugging in while running are built, not yet tested on the device", "Unser eigener Intel-Grafiktreiber standardmäßig ein: übernimmt den Bildschirm am Gerät, mit Wahl der Bildwiederholrate (60–144 Hz); HDMI, zweiter Bildschirm und Einstecken im Betrieb sind gebaut, am Gerät noch nicht geprüft"),
        L("محطة توصيل USB-C (منفذ USB والكاميرا) على الجهاز؛ وتعريف USB4/Thunderbolt الخاص بنا يقرأ موجّه المضيف ويضبطه – اختُبر بعتاد حقيقي ممرَّر إلى المحاكي، وعلى الجهاز يُتعرَّف عليه ولم يُشغَّل بعد", "USB-C docks (USB hub and camera) on the device; our own USB4/Thunderbolt driver reads and configures the host router – tested with passed-through hardware in the emulator; on the device it is recognised, not yet in use", "USB-C-Docks (USB-Hub und Kamera) am Gerät; unser eigener USB4/Thunderbolt-Treiber liest und konfiguriert den Host-Router – geprüft über durchgereichte Hardware im Emulator; am Gerät wird er erkannt, ist aber noch nicht in Betrieb"),
        L("مثبَت على Beelink: أقراص NVMe بالمقاطعات (MSI-X)، وحماية الذاكرة VT-d بوحدتيها مع إعادة توجيه المقاطعات، ونواة رسوميات Intel ‏(GuC) تعمل، وبطاقات صوت USB تشغيلاً وتسجيلاً؛ ويُحمَّل برنامج البلوتوث، وتنضم بطاقة Wi-Fi ‏BE200 إلى الشبكات بـWPA2 (دون مرور البيانات بعد)", "Shown on the Beelink: NVMe disks with interrupts (MSI-X), VT-d memory protection with both units and interrupt remapping, the Intel graphics core (GuC) runs, USB sound cards with playback and recording; the Bluetooth firmware loads, and the BE200 Wi-Fi card joins networks with WPA2 (no data flowing yet)", "Am Beelink belegt: NVMe-Platten mit Unterbrechungen (MSI-X), Speicherschutz VT-d mit beiden Einheiten und Unterbrechungs-Umleitung, der Intel-Grafikkern (GuC) läuft, USB-Tonkarten mit Wiedergabe und Aufnahme; die Bluetooth-Firmware wird geladen, und die WLAN-Karte BE200 meldet sich mit WPA2 an (Daten fließen noch nicht)"),
        L("نواة أهدأ في وضع الخمول: بالقياس على الجهاز ساكنة 99.6% من الوقت (على 16 نواة)، وفي المحاكي نحو 99.8%", "A calmer kernel when idle: measured on the device, at rest 99.6 % of the time (across 16 cores); in the emulator about 99.8 %", "Ruhigerer Kern im Leerlauf: am Gerät gemessen 99,6 % der Zeit in Ruhe (über 16 Kerne), im Emulator rund 99,8 %"),
        L("بيئة تشغيل تطبيقات Android على نواة Ultar: تعمل في المحاكي؛ والتجربة بتطبيق حقيقي لم تُجرَ بعد", "The runtime for Android apps on the Ultar kernel: runs in the emulator; the test with a real app is still to come", "Laufzeit für Android-Apps auf dem Ultar-Kern: läuft im Emulator; der Test mit einer echten App steht noch aus"),
        L("مختبَر على الجهاز: يسلّم النظام الملف إلى التطبيق مفتوحاً فقط، ومهام الحساب تعمل في خلية خاصة بها (واحدة تلو الأخرى)", "Tested on the device: apps are handed a file only as an open file by the system, and compute jobs run in a cell of their own (one after another)", "Am Gerät geprüft: Apps bekommen eine Datei nur als geöffnete Datei vom System gereicht, und Rechenaufgaben laufen in einer eigenen Zelle (nacheinander)"),
        L("الإعدادات: Wi-Fi والشبكة السلكية منفصلتان، لكل منهما بياناته – مبني ولم يُختبر بعد على الجهاز", "Settings: Wi-Fi and cable shown separately, each with its own details – built, not yet tested on the device", "Einstellungen: WLAN und Kabel getrennt, jedes mit eigenen Angaben – gebaut, am Gerät noch nicht geprüft"),
        L("حساب Ultar عبر حساب عملاء KM: تسجيل الدخول على الجهاز برمز أو رمز QR – قيد التحضير", "The Ultar account through the KM customer account: signing in on the device with a code or QR code – in preparation", "Ultar-Konto über das KM-Kundenkonto: Anmeldung am Gerät mit Code oder QR-Code – in Vorbereitung"),
        L("التثبيت الرسومي بخطواته الست عشرة مع إعادة التشغيل في النهاية – وهو الآن طريق التثبيت الوحيد: أُزيل برنامج التثبيت القديم من النواة (مختبَر في المحاكي)", "The graphical installation in sixteen steps, with a restart at the end – now the only way to install: the old installer inside the kernel is removed (tested in the emulator)", "Grafische Installation in sechzehn Schritten mit Neustart am Ende – jetzt der einzige Installationsweg: der alte Installer im Kern ist entfernt (im Emulator geprüft)"),
        L("تشفير قسم البيانات بعبارة مرور وشاشة فتح عند الإقلاع", "Encryption of the data partition with a passphrase and an unlock screen at start", "Verschlüsselung der Datenpartition mit Passphrase und Entsperr-Bildschirm beim Start"),
        L("خادم SSH على نواة Ultar، والشبكة عبر كابل USB-C", "SSH server on the Ultar kernel, and networking over a USB-C cable", "SSH-Server auf dem Ultar-Kern und Netz über ein USB-C-Kabel"),
        L("محرّك الويب Servo للمتصفح الكامل: يبدأ في المحاكي على نواة Ultar ويرسم صفحة؛ والفيديو والصوت لم يكتملا بعد", "The Servo web engine for the full browser: it starts in the emulator on the Ultar kernel and draws a page; video and sound are still missing", "Die Web-Engine Servo für den vollständigen Browser: startet im Emulator auf dem Ultar-Kern und zeichnet eine Seite; Video und Ton fehlen noch"),
    ],
    "no": [
        L("الاتصال بشبكات Wi-Fi: أُصلح خطأ في تبادل المفاتيح، وبُني تفضيل نطاق 5 جيجاهرتز و802.11ac بعرض 80 ميجاهرتز – والاختبار على الجهاز لم يُجرَ بعد (برنامج البطاقة يعمل، والبحث عن الشبكات يعمل)", "Connecting to Wi-Fi networks: a fault in the key exchange is fixed, and the preference for 5 GHz and 802.11ac with 80 MHz are built – the test on the device is still to come (the card's firmware runs and the network search works)", "Verbinden mit WLAN-Netzen: ein Fehler im Schlüsselaustausch ist behoben, die Bevorzugung von 5 GHz und 802.11ac mit 80 MHz sind gebaut – der Test am Gerät steht aus (die Firmware der Karte läuft, die Netzsuche arbeitet)"),
        L("البلوتوث في الاستعمال اليومي: بُنيت طبقة البلوتوث للوحة المفاتيح والفأرة، ونجح اقتران واحد على الجهاز – والإثبات بلوحة مفاتيح وفأرة حقيقيتين ما زال ناقصاً؛ والصوت عبر البلوتوث يأتي لاحقاً", "Bluetooth in daily use: the stack for keyboard and mouse is built and one pairing succeeded on the device – the proof with a real keyboard and mouse is still missing; sound over Bluetooth comes later", "Bluetooth im Alltag: der Stack für Tastatur und Maus ist gebaut, eine Kopplung ist am Gerät gelungen – der Beleg mit echter Tastatur und Maus fehlt noch; Ton über Bluetooth kommt später"),
        L("تسريع رسوميات الواجهة (وحدة رسوميات Intel تبدأ على الجهاز) والحساب على وحدة NPU: التعريف والواجهة البرمجية يعملان بعتاد حقيقي ممرَّر إلى المحاكي، وعلى الجهاز يُتعرَّف على الوحدة", "Graphics acceleration of the interface (the Intel graphics core starts on the device) and computing on the NPU: driver and interface run with passed-through hardware in the emulator; on the device the NPU is recognised", "Grafikbeschleunigung der Oberfläche (der Intel-Grafikkern startet am Gerät) und Rechnen auf der NPU: Treiber und Schnittstelle laufen über durchgereichte Hardware im Emulator, am Gerät wird die NPU erkannt"),
        L("فتح القرص بشريحة الجهاز (TPM)", "Unlocking the disk with the device chip (TPM)", "Entsperren der Platte mit dem Gerätechip (TPM)"),
        L("التحكم الصوتي «Hey KM»", "Voice control “Hey KM”", "Sprachsteuerung „Hey KM“"),
        L("نسخة الهاتف على هاتف حقيقي، ونواة Ultar لمعالجات ARM64", "The phone version on a real phone, and the Ultar kernel for ARM64", "Die Handy-Version auf einem echten Handy und der Ultar-Kern für ARM64"),
    ],
}

BETA_NOTE = L("Ultar OS حالياً إصدار تجريبي: للتجربة على آلة افتراضية أو جهاز اختبار، وليس لجهاز يحتوي بيانات مهمة.",
              "Ultar OS is a beta for now: to try in a virtual machine or on a test device, not on a computer with important data.",
              "Ultar OS ist vorerst eine Beta: zum Ausprobieren in einer virtuellen Maschine oder auf einem Testgerät, nicht auf einem Rechner mit wichtigen Daten.")

INSTALLER_STEPS = [
    (L("اللغة", "Language", "Sprache"), L("العربية أو الإنجليزية أو الألمانية – لبرنامج التثبيت وللنظام.", "Arabic, English or German – for the installer and the system.", "Arabisch, Englisch oder Deutsch – für Installer und System.")),
    (L("تسهيلات الاستخدام", "Accessibility", "Barrierefreiheit"), L("نص كبير وقارئ الشاشة.", "Large text and screen reader.", "Große Schrift und Bildschirmleser.")),
    (L("لوحة المفاتيح", "Keyboard", "Tastatur"), L("عربي+إنجليزي، إنجليزي، ألماني.", "Arabic+English, English, German.", "Arabisch+Englisch, Englisch, Deutsch.")),
    (L("الشبكة", "Network", "Netzwerk"), L("اختياري – التثبيت يعمل بلا إنترنت.", "Optional – the installation works without internet.", "Optional – die Installation geht ohne Internet.")),
    (L("تجربة أو تثبيت", "Try or install", "Testen oder installieren"), L("جرّب النظام من الذاكرة دون أن يتغيّر شيء على القرص.", "Try the system from the stick without changing anything on the disk.", "Das System vom Stick testen, ohne etwas auf der Platte zu ändern.")),
    (L("نوع التثبيت", "Kind of installation", "Art der Installation"), L("سطح مكتب أو خادم.", "Desktop or server.", "Desktop oder Server.")),
    (L("العتاد والتعريفات", "Hardware and drivers", "Hardware und Treiber"), L("التعريفات الموقّعة على وسيط التثبيت تُختار تلقائياً.", "The signed drivers on the installation medium are chosen by themselves.", "Die signierten Treiber auf dem Installationsmedium werden selbst gewählt.")),
    (L("المكوّنات", "Components", "Komponenten"), L("ما تريده الآن، والباقي لاحقاً من المتجر.", "What you want now; the rest later from the store.", "Was Sie jetzt wollen; den Rest später aus dem Store.")),
    (L("إضافات", "Extras", "Extras"), L("التحديثات أثناء التثبيت وبرامج ترميز الوسائط.", "Updates during installation and media codecs.", "Updates während der Installation und Medien-Codecs.")),
    (L("القرص", "Disk", "Datenträger"), L("القرص كاملاً، أو بجانب نظام موجود في المساحة الحرة فقط، أو يدوياً.", "The whole disk, beside an existing system in free space only, or manual.", "Ganze Platte, neben einem vorhandenen System nur im freien Platz, oder manuell.")),
    (L("التشفير", "Encryption", "Verschlüsselung"), L("بلا تشفير أو بعبارة مرور (12 حرفاً على الأقل).", "None or a passphrase (at least 12 characters).", "Keine oder Passphrase (mindestens 12 Zeichen).")),
    (L("الحساب", "Account", "Konto"), L("اسمك واسم المستخدم واسم الجهاز وكلمة مرور (8 أحرف على الأقل).", "Your name, user name, device name and a password (at least 8 characters).", "Ihr Name, Benutzername, Gerätename und ein Kennwort (mindestens 8 Zeichen).")),
    (L("المنطقة الزمنية", "Time zone", "Zeitzone"), L("دمشق أولاً، مع التوقيت الصيفي.", "Damascus first, with daylight saving time.", "Damaskus zuerst, mit Sommerzeit.")),
    (L("الملخّص", "Summary", "Zusammenfassung"), L("راجع كل شيء وأكّد المسح صراحةً.", "Check everything and confirm the erase explicitly.", "Alles prüfen und das Löschen ausdrücklich bestätigen.")),
    (L("التثبيت", "Installation", "Installation"), L("الكتابة على القرص مع شريط تقدّم.", "Writing to the disk with a progress bar.", "Schreiben auf die Platte mit Fortschritt.")),
    (L("اكتمل التثبيت", "Installation finished", "Installation abgeschlossen"), L("«إعادة التشغيل» – انزع ذاكرة USB عندما يُطلب منك.", "“Restart” – remove the USB stick when asked.", "„Neu starten“ – den USB-Stick entfernen, wenn danach gefragt wird.")),
]

# ------------------------------------------------------------------ pages
PAGES = []


def page(slug, group, title, blocks, lead=None, desc=None, hero=False):
    PAGES.append({"slug": slug, "group": group, "title": title, "blocks": blocks, "lead": lead, "desc": desc, "hero": hero})


# ---- home
page("", "home", L("الرئيسية", "Home", "Start"), hero=True, blocks=[
    ("hero", {
        "badge": L("Ultar OS 0.9 · ما قبل الإنتاج · نواة خاصة بلغة Rust", "Ultar OS 0.9 · pre-production · own kernel in Rust", "Ultar OS 0.9 · Pre-Production · eigener Kern in Rust"),
        "h1": L("نظام تشغيل مستقل، العربية أولاً.", "An independent operating system, Arabic first.", "Ein unabhängiges Betriebssystem, Arabisch zuerst."),
        "lead": L("Ultar OS نظام مبني من الأساس لدى KM Code Craft: نواة خاصة بلغة Rust، وواجهة لسطح المكتب وللخادم وللهاتف، ومتجر تطبيقات موقّع، وكل تطبيق في خلية معزولة بأقل الصلاحيات.",
                  "Ultar OS is built from the ground up by KM Code Craft: its own kernel in Rust, editions for desktop, server and phone, a signed app store, and every app in an isolated cell with the fewest rights.",
                  "Ultar OS entsteht bei KM Code Craft von Grund auf: ein eigener Kern in Rust, Ausgaben für Desktop, Server und Handy, ein signierter App-Store und jede App in einer abgeschotteten Zelle mit den wenigsten Rechten."),
        "btns": [(L("تنزيل Ultar OS", "Download Ultar OS", "Ultar OS herunterladen"), "/download/", "primary"),
                 (L("لماذا Ultar", "Why Ultar", "Warum Ultar"), "/why/", "")],
        "tags": [(L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "#mesh"), (L("ذكاء اصطناعي محلي", "Local AI", "Lokale KI"), "#ai"),
                 (L("التشفير والأمان", "Encryption and security", "Verschlüsselung und Sicherheit"), "#security"), (L("العربية أولاً", "Arabic first", "Arabisch zuerst"), "/about/")],
        "latest": True, "img": "qemu-settings",
        "alt": L("شاشة حقيقية: إعدادات Ultar OS بالعربية، في المحاكي", "A real screen: the Settings of Ultar OS in Arabic, in the emulator", "Echter Bildschirm: die Einstellungen von Ultar OS auf Arabisch, im Emulator"),
    }),
    ("sec", {"h": L("نظام واحد لكل جهاز", "One system for every device", "Ein System für jedes Gerät"),
             "lead": L("القاعدة نفسها والنواة نفسها والأمان نفسه – بواجهة تناسب كل جهاز.", "The same base, the same kernel and the same security – with an interface that fits each device.", "Dieselbe Basis, derselbe Kern, dieselbe Sicherheit – mit einer Oberfläche, die zum Gerät passt."),
             "body": [("cards", [
                 {"k": "Desktop", "h": L("لحاسوبك المكتبي والمحمول", "For your desktop and laptop", "Für PC und Laptop"),
                  "p": L("شريط وقائمة تطبيقات وبحث وإعدادات سريعة، فاتح وداكن، العربية من اليمين لليسار في كل مكان.", "Bar, app grid, search and quick settings, light and dark, Arabic right-to-left everywhere.", "Leiste, App-Raster, Suche und Schnelleinstellungen, hell und dunkel, Arabisch von rechts nach links überall."),
                  "href": "/desktop/"},
                 {"k": "Server", "h": L("لخادمك", "For your server", "Für Ihren Server"),
                  "p": L("بلا شاشة: إدارة عبر SSH بالمفاتيح فقط وواجهة ويب مشفّرة.", "Headless: managed over SSH with keys only and an encrypted web console.", "Ohne Bildschirm: verwaltet per SSH nur mit Schlüsseln und über eine verschlüsselte Web-Verwaltung."),
                  "href": "/server/"},
                 {"k": L("الهاتف", "Phone", "Handy"), "h": L("لهاتفك", "For your phone", "Für Ihr Handy"),
                  "p": L("واجهة خاصة باللمس: شاشة قفل، شاشة رئيسية، إعدادات سريعة. إصدار تجريبي.", "Its own touch interface: lock screen, home screen, quick settings. Experimental.", "Eigene Touch-Oberfläche: Sperrbildschirm, Startbildschirm, Schnelleinstellungen. Experimentell."),
                  "href": "/phone/"},
                 {"k": L("المجموعة", "Mesh", "Verbund"), "h": L("لكل أجهزتك معاً", "For all your devices together", "Für alle Geräte zusammen"),
                  "p": L("اقرن أجهزتك مرة واحدة وتابع ما تعمل عليه على جهاز آخر – مشفّر من طرف إلى طرف.", "Pair your devices once and continue your work on another one – end-to-end encrypted.", "Geräte einmal koppeln und die Arbeit auf einem anderen weiterführen – Ende-zu-Ende verschlüsselt."),
                  "href": "/mesh/"},
             ], 4)]}),
    ("sec", {"alt": True, "id": "why", "h": L("لماذا Ultar", "Why Ultar", "Warum Ultar"),
             "lead": L("ما يفعله Ultar بشكل مختلف – وإلى أي حدّ هو مثبَت. كل بطاقة تحمل علامة الإثبات.", "What Ultar does differently – and how far it is proven. Every card carries its evidence mark.", "Was Ultar anders macht – und wie weit es belegt ist. Jede Karte trägt ihr Beleg-Zeichen."),
             "body": [("proof", STRENGTHS[:6], 3),
                      ("btns", [(L("المقارنة مع الأنظمة الأخرى", "Comparison with other systems", "Vergleich mit anderen Systemen"), "/why/", "primary"),
                                (L("أين نقف", "Where we stand", "Wo wir stehen"), "/status/", "")])]}),
    ("sec", {"id": "mesh", "body": [("split", {
        "k": L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"),
        "h": L("أجهزتك فريق واحد", "Your devices, one team", "Ihre Geräte – ein Team"),
        "ps": [L("ابدأ على الهاتف وتابع على الحاسوب. أجهزتك تجد بعضها، تُقرَن مرة واحدة برمز من ستة أرقام، وتتبادل العمل والملفات والحافظة – مشفّرة من طرف إلى طرف، ولا شيء يصل دون سؤالك.",
                 "Start on the phone and carry on at the computer. Your devices find each other, pair once with a six-digit code and pass work, files and the clipboard between them – end-to-end encrypted, and nothing arrives without asking you.",
                 "Am Handy beginnen, am Rechner weitermachen. Ihre Geräte finden sich, werden einmal mit einem sechsstelligen Code gekoppelt und geben Arbeit, Dateien und die Zwischenablage weiter – Ende-zu-Ende verschlüsselt, und nichts kommt ungefragt an.")],
        "list": [L("«المتابعة على جهاز آخر» من قائمة أي تطبيق – والجهاز الهدف يسأل دائماً", "“Continue on another device” from any app's menu – the target device always asks", "„Auf anderem Gerät weitermachen“ aus dem Menü jeder App – das Zielgerät fragt immer"),
                 L("حافظة مشتركة بين الأجهزة المقترنة؛ ما هو سرّي لا يغادر الجهاز", "A shared clipboard between paired devices; confidential entries never leave", "Gemeinsame Zwischenablage zwischen gekoppelten Geräten; Vertrauliches verlässt das Gerät nie"),
                 L("جهاز ضعيف يستعير نموذج الذكاء الاصطناعي من جهاز أقوى – بإذنك", "A weak device borrows the AI model of a stronger one – with your permission", "Ein schwaches Gerät leiht sich das KI-Modell eines stärkeren – mit Ihrer Erlaubnis"),
                 L("في الشبكة نفسها مباشرة، وعبر الإنترنت من خلال مرحِّل لا يرى إلا نصاً مشفّراً", "Directly in the same network, across the internet through a relay that sees only ciphertext", "Im selben Netz direkt, über das Internet durch ein Relais, das nur Verschlüsseltes sieht")],
        "btns": [(L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "/mesh/", "")],
        "video": "verbund", "alt": L("رسم متحرك: الإقران، ثم التمرير، الجهاز الهدف يسأل، والمتابعة في الموضع نفسه", "Animation: pair, hand on, the target device asks, carry on at the same place", "Animation: koppeln, weitergeben, das Zielgerät fragt, an derselben Stelle weitermachen")})]}),
    ("sec", {"alt": True, "id": "ai", "body": [("split", {
        "rev": True,
        "k": L("الذكاء الاصطناعي المحلي", "Local AI", "Lokale KI"),
        "h": L("مساعد يفكّر على جهازك", "A helper that thinks on your device", "Ein Helfer, der auf Ihrem Gerät denkt"),
        "ps": [L("اطلب بكلماتك – «افتح الملفات»، «أطفئ البلوتوث»، «تابع هذا على الحاسوب» – والمساعد ينفّذ عبر النظام بصلاحيات ضيقة. كل خطوة مرئية، وما هو خطير يحتاج إلى تأكيدك. وهو مطفأ حتى تشغّله أنت.",
                 "Ask in your own words – “open Files”, “turn Bluetooth off”, “continue this on the computer” – and the helper acts through the system with narrow rights. Every step is visible, and anything dangerous needs your confirmation. It stays off until you switch it on.",
                 "Bitten Sie in eigenen Worten – „Dateien öffnen“, „Bluetooth aus“, „hier am Rechner weitermachen“ – und der Helfer handelt über das System mit engen Rechten. Jeder Schritt ist sichtbar, Gefährliches braucht Ihre Bestätigung. Er bleibt aus, bis Sie ihn einschalten."),
               L("ويبني أيضاً: من جملة واحدة إجراءً تلقائياً، ومن جدول مخططاً لتطبيق – [الورشة](/assistant/#werkstatt).",
                 "It builds, too: a flow from one sentence, the plan of an app from a spreadsheet – [the workshop](/assistant/#werkstatt).",
                 "Und er baut: aus einem Satz einen Ablauf, aus einer Tabelle den Plan einer App – [die Werkstatt](/assistant/#werkstatt).")],
        "aside": ("ladder", [
            (L("نموذج على جهازك", "A model on your device", "Ein Modell auf Ihrem Gerät"), L("أفضل خيار: لا شيء يغادر الجهاز.", "The best choice: nothing leaves the device.", "Die beste Wahl: nichts verlässt das Gerät.")),
            (L("نموذج من جهاز مقترن", "A model of a paired device", "Ein Modell eines gekoppelten Geräts"), L("عبر المجموعة المشفّرة، إن سمح الجهاز بذلك.", "Through the encrypted mesh, if that device allows it.", "Über den verschlüsselten Verbund, wenn das Gerät es erlaubt.")),
            (L("نموذج سحابي بمفتاحك", "A cloud model with your key", "Ein Cloud-Modell mit Ihrem Schlüssel"), L("آخر خيار فقط، وبمفتاحك الخاص لدى المزوّد.", "Only as the last way, with your own key at the provider.", "Nur als letzter Weg, mit Ihrem eigenen Schlüssel beim Anbieter.")),
            (L("أصغر مساعدة", "The smallest help", "Die kleinste Hilfe"), L("أوامر ثابتة وأجوبة عن النظام بثلاث لغات – دون أي نموذج.", "Fixed commands and answers about the system in three languages – without any model.", "Feste Befehle und Antworten zum System in drei Sprachen – ganz ohne Modell.")),
        ]),
        "btns": [(L("المساعد", "The helper", "Der Helfer"), "/assistant/", "")]})]}),
    ("sec", {"id": "security", "body": [("split", {
        "k": L("التشفير والأمان", "Encryption and security", "Verschlüsselung und Sicherheit"),
        "h": L("بياناتك مشفّرة، وجهازك لا يثق إلا بالتواقيع", "Your data encrypted, your device trusting only signatures", "Ihre Daten verschlüsselt, Ihr Gerät vertraut nur Signaturen"),
        "ps": [L("جهازك لا يثق بخادمنا: يفحص بنفسه توقيع كل ما يُثبَّت – النظام والتعريفات والتطبيقات – ويرفض ما ليس موقّعاً.",
                 "Your device does not trust our server: it checks the signature of everything it installs – system, drivers and apps – itself, and refuses what is not signed.",
                 "Ihr Gerät vertraut unserem Server nicht: Es prüft selbst die Signatur von allem, was es installiert – System, Treiber und Apps – und lehnt Unsigniertes ab.")],
        "list": [L("تشفير قسم البيانات (LUKS2، AES-XTS) بعبارة مرور وشاشة فتح عند الإقلاع؛ المفاتيح تُمسح عند الإطفاء – جديد، يأتي مع الإصدارات القادمة", "Data partition encryption (LUKS2, AES-XTS) with a passphrase and an unlock screen at start; keys are wiped at power-off – new, coming with the next releases", "Verschlüsselung der Datenpartition (LUKS2, AES-XTS) mit Passphrase und Entsperr-Bildschirm beim Start; Schlüssel werden beim Ausschalten gelöscht – neu, kommt mit den nächsten Ausgaben"),
                 L("مكالمات صوت وصورة مشفّرة من طرف إلى طرف مكتملة البناء – الخادم لا يعرف ولا يحفظ شيئاً عنها", "End-to-end encrypted voice and video calls are built and finished – the server neither knows nor keeps anything about them", "Ende-zu-Ende verschlüsselte Sprach- und Videoanrufe sind fertig gebaut – der Server weiß und speichert nichts darüber"),
                 L("كل تطبيق في خليته بأقل الصلاحيات، وحماية الذاكرة من الأجهزة (IOMMU) مفعّلة وما زالت قيد التوسيع", "Every app in its own cell with the fewest rights; memory protection against devices (IOMMU) is switched on and still being extended", "Jede App in ihrer Zelle mit den wenigsten Rechten; der Speicherschutz vor Geräten (IOMMU) ist eingeschaltet und wird noch ausgebaut"),
                 L("تحديثات موقّعة بنسختين A/B مع رجوع تلقائي وحماية من النسخ الأقدم", "Signed updates on two A/B copies with automatic fallback and protection against older versions", "Signierte Updates auf zwei A/B-Kopien mit automatischem Rückfall und Schutz vor älteren Fassungen")],
        "btns": [(L("الأمان والخصوصية", "Security and privacy", "Sicherheit und Datenschutz"), "/security/", "")],
        "img": "permission", "alt": L("حوار صلاحية من النظام", "A permission dialog of the system", "Ein Rechte-Dialog des Systems")})]}),
    ("sec", {"alt": True, "id": "status", "h": L("بصدق: ما قبل الإنتاج", "Honestly: pre-production", "Ehrlich: Pre-Production"),
             "body": [("big", "6", L("/ 10", "/ 10", "/ 10"),
                       L("البرمجيات تُحصَّن بشكل منهجي وتُفحص آلياً؛ وجرى أول فحص على عتاد حقيقي في 10 ديسمبر – الإقلاع وحماية DMA والشبكة و14 من 15 تطبيقاً مثبَتة على الجهاز، وكثير غيرها لم يُثبَت بعد. لذلك Ultar OS اليوم للتجربة، وليس لجهاز عليه بيانات مهمة.",
                         "The software is being hardened systematically and checked automatically; the first check on real hardware ran on 10 December – start, DMA protection, network and 14 of 15 apps are proven on the device, much else is not yet. So Ultar OS is for trying today, not for a computer with important data.",
                         "Die Software wird systematisch gehärtet und automatisch geprüft; die erste Prüfung auf echter Hardware lief am 10.12. – Start, DMA-Schutz, Netz und 14 von 15 Apps sind am Gerät belegt, vieles andere noch nicht. Ultar OS ist deshalb heute zum Ausprobieren da, nicht für einen Rechner mit wichtigen Daten.")),
                      ("svg", "road", None),
                      ("btns", [(L("أين نقف بالتفصيل", "Where we stand in detail", "Wo wir im Einzelnen stehen"), "/status/", "")])]}),
    ("sec", {"h": L("صور من النظام", "A look at the system", "Ein Blick ins System"),
             "lead": L("شاشات حقيقية من النظام وهو يعمل في المحاكي (CI، ‏2026-12-09، بالعربية)، وصور من برنامج الواجهة نفسه (صور الاختبار الآلي).",
                       "Real screens of the running system in the emulator (CI, 2026-12-09, in Arabic), and pictures from the interface software itself (its automatic test images).",
                       "Echte Bildschirme des laufenden Systems im Emulator (CI, 09.12.2026, auf Arabisch) und Bilder aus der Oberflächen-Software selbst (ihre automatischen Prüfbilder)."),
             "body": [("gal", [
                 ("qemu-lock", L("شاشة القفل مع التاريخ الهجري", "Lock screen with the Hijri date", "Sperrbildschirm mit Hijri-Datum"), "ci"),
                 ("qemu-settings", L("الإعدادات: الصفحة الرئيسية", "Settings: the start page", "Einstellungen: Startseite"), "ci"),
                 ("qemu-files", L("الملفات", "Files", "Dateien"), "ci"),
                 ("qemu-phone", L("الهاتف: سجلّ المكالمات ولوحة الأرقام", "Phone: call log and keypad", "Telefon: Anrufliste und Tastenfeld"), "ci"),
                 ("helper", L("المساعد: كل خطوة مرئية، والخطير ينتظر موافقتك", "The helper: every step visible, dangerous ones wait for you", "Der Helfer: jeder Schritt sichtbar, Gefährliches wartet auf Sie"), "lab"),
                 ("mesh-set", L("المجموعة في الإعدادات: الأجهزة المقترنة وصلاحياتها", "Mesh in Settings: paired devices and their rights", "Verbund in den Einstellungen: gekoppelte Geräte und ihre Rechte"), "lab"),
             ])]}),
    ("sec", {"alt": True, "h": L("وعدنا لك", "Our promise to you", "Unser Versprechen an Sie"),
             "lead": L("هذا ما نبني Ultar OS من أجله. كل قرار في النظام يُقاس بهذه الوعود.", "This is what we build Ultar OS for. Every decision in the system is measured against these promises.", "Dafür bauen wir Ultar OS. Jede Entscheidung im System wird an diesen Versprechen gemessen."),
             "body": [("cards", PROMISE[:4], 4), ("btns", [(L("كل الوعود", "All promises", "Alle Versprechen"), "/about/", "")])]}),
    ("sec", {"h": L("المتجر والعتاد", "Store and hardware", "Store und Hardware"), "body": [("cards", [
        {"h": L("متجر Ultar", "Ultar Store", "Ultar Store"),
         "p": L("فهرس موقّع عبر HTTPS أو من ذاكرة USB. يعمل دون حساب ودون إنترنت بآخر فهرس موثوق.", "A signed catalogue over HTTPS or from a USB stick. Works without an account and offline with the last trusted catalogue.", "Signierter Katalog über HTTPS oder vom USB-Stick. Geht ohne Konto und offline mit dem letzten vertrauenswürdigen Katalog."),
         "href": "/apps/"},
        {"h": L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"),
         "p": L("على أي أجهزة يعمل Ultar OS اليوم، وما الذي ما زال قيد الاختبار.", "Which devices Ultar OS runs on today, and what is still being tested.", "Auf welchen Geräten Ultar OS heute läuft und was noch geprüft wird."),
         "href": "/hardware/"},
        {"h": L("نواة Ultar", "The Ultar kernel", "Der Ultar-Kern"),
         "p": L("نواة خاصة بلغة Rust: جاهزة في المحاكي خلال نحو 0.6 ثانية، وعلى Beelink خلال 2.4–2.8 ثانية؛ ونحو 7 200 اختبار آلي للنظام كله.", "Our own kernel in Rust: ready in about 0.6 s in the emulator and in 2.4–2.8 s on the Beelink; about 7 200 automatic tests for the whole system.", "Eigener Kern in Rust: im Emulator nach rund 0,6 s bereit, am Beelink nach 2,4–2,8 s; rund 7 200 automatische Tests für das ganze System."),
         "href": "/kernel/"},
    ])]}),
    ("sec", {"alt": True, "h": L("آخر الأخبار", "Latest news", "Neuigkeiten"), "body": [("news", 3), ("btns", [(L("كل الأخبار", "All news", "Alle Neuigkeiten"), "/news/", "")])]}),
    ("sec", {"id": "contact", "h": L("أسئلة؟ نحن هنا.", "Questions? We are here.", "Fragen? Wir sind da."),
             "lead": L("اكتب لنا على [info@code-craft.tech](mailto:info@code-craft.tech) – بالعربية أو الإنجليزية أو الألمانية.", "Write to us at [info@code-craft.tech](mailto:info@code-craft.tech) – in Arabic, English or German.", "Schreiben Sie uns an [info@code-craft.tech](mailto:info@code-craft.tech) – auf Arabisch, Englisch oder Deutsch."),
             "body": [("btns", [(L("أسئلة شائعة", "Questions and answers", "Häufige Fragen"), "/support/", ""), (L("تنزيل Ultar OS", "Download Ultar OS", "Ultar OS herunterladen"), "/download/", "primary")])]}),
])

# ---- why Ultar: strengths with evidence, comparison, honest limits, goals (owner, 2026-12-10)
OTHERS = ["Ubuntu 26.04", "Windows 11", "macOS", "Android"]

page("why", "why", L("لماذا Ultar OS", "Why Ultar OS", "Warum Ultar OS"),
     lead=L("ما يفعله Ultar OS بشكل مختلف عن Ubuntu وWindows وmacOS وAndroid – وكم منه مثبَت اليوم. كل ادعاء يحمل علامة تبيّن إلى أي حدّ هو مثبَت، وما هو مخطط فقط يحمل علامة «هدف».",
            "What Ultar OS does differently from Ubuntu, Windows, macOS and Android – and how much of it is proven today. Every claim carries a mark that says how far it is proven; what is only planned is marked as a goal.",
            "Was Ultar OS anders macht als Ubuntu, Windows, macOS und Android – und wie viel davon heute belegt ist. Jede Aussage trägt ein Zeichen, wie weit sie nachgewiesen ist; was nur geplant ist, ist als Ziel markiert."),
     desc=L("لماذا Ultar OS: نواة خاصة بلغة Rust، كل تطبيق في خليته، برامج Ubuntu معزولة، سلسلة إقلاع موقّعة – مقارنة بـ Ubuntu وWindows وmacOS وAndroid مع الإثبات.",
            "Why Ultar OS: its own kernel in Rust, every app in its own cell, isolated Ubuntu programs, a signed start chain – compared with Ubuntu, Windows, macOS and Android, with the evidence.",
            "Warum Ultar OS: eigener Kern in Rust, jede App in eigener Zelle, abgeschottete Ubuntu-Programme, signierte Startkette – im Vergleich mit Ubuntu, Windows, macOS und Android, mit Belegen."),
     blocks=[
    ("sec", {"h": L("نقاط القوة", "Its strengths", "Seine Stärken"),
             "body": [("evlegend",), ("proof", STRENGTHS, 3),
                      ("p", L("وإضافةً إلى ذلك: البناء قابل للتكرار – النواة والمحمِّل و75 برنامجاً تخرج متطابقة بتاً بتاً أينما ومتى بُنيت، فيمكن التحقق من أن الإصدار جاء من مصدره بالضبط {{ci}}",
                              "Also: builds are reproducible – kernel, loader and 75 programs come out bit for bit the same wherever and whenever they are built, so a release can be checked to come from exactly its source {{ci}}",
                              "Dazu: Die Bauten sind reproduzierbar – Kern, Lader und 75 Programme entstehen bitgleich, wo und wann auch immer gebaut wird; so lässt sich prüfen, dass eine Ausgabe genau aus ihrem Quelltext stammt {{ci}}"))]}),
    ("sec", {"alt": True, "id": "compare", "h": L("بالمقارنة", "Side by side", "Im Vergleich"),
             "lead": L("حال ديسمبر 2026. أعمدة الأنظمة الأخرى تصف إصدارها المعتاد للمستخدمين؛ الإعدادات والبرامج الإضافية قد تغيّر الكثير. وحيث يتساوى نظام آخر مع Ultar، نقول ذلك.",
                       "As of December 2026. The columns of the other systems describe their usual edition for end users; settings and add-ons can change much. Where another system is equal to Ultar, we say so.",
                       "Stand Dezember 2026. Die Spalten der anderen Systeme beschreiben deren übliche Ausgabe für Endkunden; Einstellungen und Zusatzprogramme können vieles ändern. Wo ein anderes System gleichauf ist, sagen wir es."),
             "body": [("compare", [L("الجانب", "Aspect", "Aspekt"), "Ultar OS"] + OTHERS, [
                 [L("النواة", "Kernel", "Kern"),
                  (L("نواة خاصة بلغة Rust، لغة تحمي الذاكرة؛ كل موضع `unsafe` مبرَّر", "Its own kernel in Rust, a memory-safe language; every `unsafe` place justified", "Eigener Kern in Rust, einer speichersicheren Sprache; jede `unsafe`-Stelle begründet"), "ci"),
                  L("Linux، بلغة C في الغالب (Rust لبعض التعريفات)", "Linux, mostly C (Rust for some drivers)", "Linux, überwiegend C (Rust für einzelne Treiber)"),
                  L("نواة NT، بلغتي C/C++ في الغالب", "NT kernel, mostly C/C++", "NT-Kern, überwiegend C/C++"),
                  L("XNU، بلغتي C/C++ في الغالب", "XNU, mostly C/C++", "XNU, überwiegend C/C++"),
                  L("Linux، بلغة C في الغالب", "Linux, mostly C", "Linux, überwiegend C")],
                 [L("التطبيقات معزولة", "Apps isolated", "Apps abgeschottet"),
                  (L("كل تطبيق في خلية: مستخدم خاص، ومساحات أسماء، ومرشّح استدعاءات؛ الشبكة والمجلدات بعد إذنك فقط", "Every app in a cell: own user, namespaces, system call filter; network and folders only after your permission", "Jede App in einer Zelle: eigener Benutzer, Namensräume, Systemaufruf-Filter; Netz und Ordner nur nach Freigabe"), "ci"),
                  L("حزم Snap مقيّدة؛ برامج `.deb` تعمل بكل صلاحيات المستخدم", "Snaps confined; `.deb` programs run with all of the user's rights", "Snaps eingeschränkt; `.deb`-Programme laufen mit allen Rechten des Benutzers"),
                  L("البرامج التقليدية بكل صلاحيات المستخدم؛ بعض تطبيقات المتجر معزولة", "Classic programs with all of the user's rights; some store apps isolated", "Klassische Programme mit allen Rechten des Benutzers; Store-Apps teils abgeschottet"),
                  L("العزل إلزامي لتطبيقات App Store فقط", "Sandbox required only for App Store apps", "Sandbox nur für App-Store-Apps Pflicht"),
                  L("نعم – كل تطبيق في عزله الخاص (مثل Ultar)", "Yes – every app in its own sandbox (like Ultar)", "Ja – jede App in eigener Sandbox (wie Ultar)")],
                 [L("برامج Ubuntu ‏(.deb)", "Ubuntu programs (.deb)", "Ubuntu-Programme (.deb)"),
                  (L("قابلة للتثبيت من Ubuntu 26.04 – في خلية، دون صلاحيات النظام، والشبكة مطفأة افتراضياً", "Installable from Ubuntu 26.04 – in a cell, without system rights, network off by default", "Aus Ubuntu 26.04 installierbar – in einer Zelle, ohne Systemrechte, Netz standardmäßig aus"), "ci"),
                  L("أصلية، بكل صلاحيات المستخدم", "Native, with all of the user's rights", "Nativ, mit allen Rechten des Benutzers"),
                  L("عبر WSL ‏(Linux في آلة افتراضية)", "Through WSL (Linux in a virtual machine)", "Über WSL (Linux in einer virtuellen Maschine)"),
                  L("فقط عبر آلة افتراضية", "Only through a virtual machine", "Nur über eine virtuelle Maschine"),
                  L("فقط عبر آلة افتراضية", "Only through a virtual machine", "Nur über eine virtuelle Maschine")],
                 [L("الفحص عند الإقلاع", "Checked at start", "Prüfung beim Start"),
                  (L("Secure Boot بمفاتيح خاصة ← محمِّل ونواة موقّعان ← نظام تُفحص كل كتلة منه؛ قياس في TPM", "Secure Boot with own keys → signed loader and kernel → system checked block by block; measured into the TPM", "Secure Boot mit eigenen Schlüsseln → signierter Lader und Kern → System blockweise geprüft; Messung im TPM"), "ci"),
                  L("Secure Boot يفحص المحمِّل والنواة؛ ملفات النظام لا تُفحص", "Secure Boot checks loader and kernel; system files are not checked", "Secure Boot prüft Lader und Kern; Systemdateien ungeprüft"),
                  L("Secure Boot وTrusted Boot يفحصان المحمِّل والنواة والتعريفات", "Secure Boot and Trusted Boot check loader, kernel and drivers", "Secure Boot und Trusted Boot prüfen Lader, Kern und Treiber"),
                  L("قسم نظام مختوم وموقّع (مثل Ultar)", "A sealed, signed system volume (like Ultar)", "Versiegelter, signierter Systembereich (wie Ultar)"),
                  L("Verified Boot مع dm-verity ‏(مثل Ultar)", "Verified Boot with dm-verity (like Ultar)", "Verified Boot mit dm-verity (wie Ultar)")],
                 [L("التحديث والرجوع", "Update and fallback", "Update und Rückfall"),
                  (L("صورة موقّعة في النسخة الثانية (A/B)، إقلاع تجريبي، رجوع تلقائي؛ حماية من النسخ الأقدم عبر TPM", "Signed image into the second copy (A/B), trial start, automatic fallback; TPM protection against older versions", "Signiertes Abbild in die zweite Kopie (A/B), Probestart, automatischer Rückfall; TPM-Schutz vor älteren Fassungen"), "ci"),
                  L("الحزم تُستبدل في النظام العامل؛ لا A/B", "Packages replaced in the running system; no A/B", "Pakete werden im laufenden System ersetzt; kein A/B"),
                  L("الرجوع عن تحديث الميزات ممكن لمدة 10 أيام؛ لا A/B", "A feature update can be undone for 10 days; no A/B", "Funktionsupdate 10 Tage lang zurücknehmbar; kein A/B"),
                  L("التحديث كلقطة جديدة موقّعة للنظام", "Update as a new signed system snapshot", "Update als neuer signierter System-Snapshot"),
                  L("تحديثات A/B مع رجوع على كثير من الأجهزة (مثل Ultar)", "A/B updates with fallback on many devices (like Ultar)", "A/B-Updates mit Rückfall auf vielen Geräten (wie Ultar)")],
                 [L("مساعد الذكاء الاصطناعي", "AI helper", "KI-Helfer"),
                  (L("محلي أولاً، مطفأ افتراضياً، قدرات مسموحة فقط، والخطير يسأل عنه النظام", "Local first, off by default, only allowed abilities, the system asks before anything dangerous", "Zuerst lokal, standardmäßig aus, nur freigegebene Fähigkeiten, Gefährliches fragt das System"), "lab"),
                  L("لا مساعد مدمج", "No built-in helper", "Kein eingebauter Helfer"),
                  L("Copilot، في السحابة في الغالب", "Copilot, mostly in the cloud", "Copilot, überwiegend in der Cloud"),
                  L("Apple Intelligence، على الجهاز وفي سحابة Apple", "Apple Intelligence, on the device and in Apple's cloud", "Apple Intelligence, auf dem Gerät und in Apples Cloud"),
                  L("Gemini، في السحابة في الغالب", "Gemini, mostly in the cloud", "Gemini, überwiegend in der Cloud")],
                 [L("العربية", "Arabic", "Arabisch"),
                  (L("لغة الأصل لكل نص: صيغ الجمع الست، التاريخ الهجري، بحث يتجاوز الحركات", "Source language of every text: the six plural forms, Hijri date, search that skips vowel marks", "Ausgangssprache jedes Textes: sechs Mehrzahlformen, Hijri-Datum, Suche ohne Vokalzeichen"), "ci"),
                  L("العربية متاحة كترجمة إلى جانب لغات كثيرة", "Arabic available as a translation beside many languages", "Arabisch als Übersetzung neben vielen Sprachen")],
                 [L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"),
                  (L("مدمجة: اقتران برمز من 6 أرقام، تشفير من طرف إلى طرف، الجهاز الهدف يسأل دائماً", "Built in: pairing with a 6-digit code, end-to-end encrypted, the target device always asks", "Eingebaut: Kopplung mit 6-stelligem Code, Ende-zu-Ende verschlüsselt, das Zielgerät fragt immer"), "lab"),
                  L("غير مدمجة (برامج إضافية مثل KDE Connect)", "Not built in (add-ons such as KDE Connect)", "Nicht eingebaut (Zusätze wie KDE Connect)"),
                  L("Phone Link مع الهواتف", "Phone Link with phones", "Smartphone-Link mit Handys"),
                  L("Handoff، بين أجهزة Apple فقط", "Handoff, only between Apple devices", "Handoff, nur zwischen Apple-Geräten"),
                  L("Quick Share وخدمات بين الأجهزة", "Quick Share and cross-device services", "Quick Share und geräteübergreifende Dienste")],
                 [L("حجم التنزيل", "Download size", "Download-Größe"),
                  (L("51 ميغابايت – صورة التثبيت 0.8.3 (مضغوطة، ببرامج أقل)", "51 MB – installer image 0.8.3 (compressed, fewer programs)", "51 MB – Installationsabbild 0.8.3 (komprimiert, weniger Programme)"), "pub"),
                  L("6.5 غيغابايت – 26.04.1 Desktop ‏(ISO)", "6.5 GB – 26.04.1 Desktop (ISO)", "6,5 GB – 26.04.1 Desktop (ISO)"),
                  L("عدة غيغابايت", "Several GB", "Mehrere GB"),
                  L("عدة غيغابايت", "Several GB", "Mehrere GB"),
                  L("صورة لكل جهاز من صانعه", "One image per device from its maker", "Abbild je Gerät vom Hersteller")],
             ]),
             ("note", L("ما يميّز Ultar ليس بنداً واحداً بل اجتماعها معاً: نواة خاصة بلغة Rust، وعزل كل تطبيق، وبرامج Ubuntu في خلايا، وسلسلة إقلاع موقّعة بالكامل، وتحديثات A/B – في نظام واحد صغير، العربية فيه أولاً.",
                        "What sets Ultar apart is not one row but all of them together: its own kernel in Rust, every app isolated, Ubuntu programs in cells, a fully signed start chain and A/B updates – in one small system with Arabic first.",
                        "Was Ultar auszeichnet, ist nicht eine Zeile, sondern alle zusammen: eigener Kern in Rust, jede App abgeschottet, Ubuntu-Programme in Zellen, eine durchgehend signierte Startkette und A/B-Updates – in einem kleinen System, Arabisch zuerst."))]}),
    ("sec", {"h": L("مقاس، لا مُقدَّر", "Measured, not estimated", "Gemessen, nicht geschätzt"),
             "body": [("proof", [
                 {"h": L("‏0.6 ثانية", "0.6 s", "0,6 s"), "ev": "ci",
                  "p": L("حتى تصبح النواة جاهزة في المحاكي: الوسيط 582 ميلي ثانية من 19 إقلاعاً (QEMU/KVM).", "until the kernel is ready in the emulator: median 582 ms over 19 starts (QEMU/KVM).", "bis der Kern im Emulator bereit ist: Median 582 ms aus 19 Starts (QEMU/KVM)."),
                  "src": L("CI على main ‏00bd4a8a، ‏2026-12-09", "CI on main 00bd4a8a, 2026-12-09", "CI auf main 00bd4a8a, 09.12.2026")},
                 {"h": L("‏2.4–2.8 ثانية", "2.4–2.8 s", "2,4–2,8 s"), "ev": "dev",
                  "p": L("حتى تصبح النواة جاهزة على Beelink GTi15 Ultra – مع حماية DMA لكل جهاز؛ خمس عمليات إقلاع.", "until the kernel is ready on the Beelink GTi15 Ultra – with DMA protection for every device; five starts.", "bis der Kern am Beelink GTi15 Ultra bereit ist – mit DMA-Schutz für jedes Gerät; fünf Starts."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("‏99.6%", "99.6 %", "99,6 %"), "ev": "dev",
                  "p": L("من الوقت تبقى النواة ساكنة في وضع الخمول، عبر 16 نواة.", "of the time the kernel rests when idle, across 16 cores.", "der Zeit ruht der Kern im Leerlauf, über 16 Kerne."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("‏0 أخطاء DMA", "0 DMA faults", "0 DMA-Fehler"), "ev": "dev",
                  "p": L("‏31 جهازاً كلٌّ في نطاق ذاكرة خاص، وإعادة توجيه المقاطعات مفعّلة؛ وحتى تحت الحمل لا يبقى مخزن مؤقت محجوزاً.", "31 devices each in their own memory domain, interrupt remapping on; even under load no buffer is left behind.", "31 Geräte je in eigener Speicher-Domäne, Unterbrechungs-Umleitung an; auch unter Last bleibt kein Puffer zurück."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("‏2000 ميغابايت", "2000 MiB", "2000 MiB"), "ev": "dev",
                  "p": L("كُتبت في ملف واحد؛ وبقي ملف بحجم 1.1 غيغابايت دون تغيير بعد إعادة التشغيل.", "written to one file; a 1.1 GiB file stayed unchanged across restarts.", "in eine Datei geschrieben; eine 1,1-GiB-Datei blieb über Neustarts unverändert."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("14 من 15", "14 of 15", "14 von 15"), "ev": "dev",
                  "p": L("تطبيقاً للنظام تعمل على الجهاز؛ وتعثّر المتصفح عند تشغيل Tor – الإصلاح مبني ولم يُفحص على الجهاز بعد.", "system apps start on the device; the browser failed to start Tor – the fix is built, not yet checked on the device.", "System-Apps starten am Gerät; der Browser scheiterte am Start von Tor – die Behebung ist gebaut, am Gerät noch nicht geprüft."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("51 ميغابايت", "51 MB", "51 MB"), "ev": "pub",
                  "p": L("صورة التثبيت 0.8.3 للتنزيل (مضغوطة)؛ Ubuntu 26.04.1 Desktop: ‏6.5 غيغابايت.", "the 0.8.3 installer image to download (compressed); Ubuntu 26.04.1 Desktop: 6.5 GB.", "das Installationsabbild 0.8.3 zum Herunterladen (komprimiert); Ubuntu 26.04.1 Desktop: 6,5 GB."),
                  "src": L("[قائمة الإصدارات](/releases/)", "[List of releases](/releases/)", "[Liste der Ausgaben](/releases/)")},
                 {"h": "≈ 7 200", "ev": "ci",
                  "p": L("اختبار آلي للنظام كله، وعشر مهام CI تبني النظام وتشغّله في المحاكي عند كل تغيير: التعريفات، سلسلة الإقلاع، التثبيت، والاستعمال بفأرة ولوحة مفاتيح محاكاتين.", "automatic tests for the whole system, and ten CI jobs that build the system and run it in the emulator on every change: drivers, start chain, installation, and use with an emulated mouse and keyboard.", "automatische Tests für das ganze System und zehn CI-Jobs, die bei jeder Änderung das System bauen und im Emulator starten: Treiber, Startkette, Installation und Bedienung mit emulierter Maus und Tastatur."),
                  "src": L("CI، ديسمبر 2026", "CI, December 2026", "CI, Dezember 2026")},
                 {"h": L("‏18.1 رمزاً/ث", "18.1 tokens/s", "18,1 Token/s"), "ev": "lab",
                  "p": L("بطريق الحساب الخاص `ultar-infer` مع نموذج Qwen3.6 بحجم 35B، دون خسارة في الدقة؛ llama.cpp على الحاسوب نفسه: ‏14.7–16.1. ومع التوقّع المسبق (MTP): ‏22–32. لم يُدمج في النظام بعد.", "with our own compute path `ultar-infer` and the 35B Qwen3.6 model, without loss of accuracy; llama.cpp on the same computer: 14.7–16.1. With look-ahead (MTP): 22–32. Not yet built into the system.", "mit dem eigenen Rechenweg `ultar-infer` und dem 35B-Modell Qwen3.6, ohne Genauigkeitsverlust; llama.cpp am selben Rechner: 14,7–16,1. Mit Vorausschau (MTP): 22–32. Noch nicht im System eingebaut."),
                  "src": L("على Linux، حاسوب التطوير، 2026-12-05", "On Linux, development computer, 2026-12-05", "Unter Linux, Entwicklungsrechner, 05.12.2026")},
             ], 3)]}),
    ("sec", {"alt": True, "h": L("بصدق: أين تتقدّم الأنظمة الأخرى اليوم", "Honestly: where others are ahead today", "Ehrlich: wo andere heute noch vorne sind"),
             "body": [("checks", [
                 L("العتاد: يعمل Ultar اليوم على حاسوبَي اختبار (Beelink GTi15 Ultra) وفي الآلات الافتراضية. Ubuntu وWindows وmacOS تعمل على ملايين الأجهزة.", "Hardware: Ultar runs today on two test computers (Beelink GTi15 Ultra) and in virtual machines. Ubuntu, Windows and macOS run on millions of devices.", "Hardware: Ultar läuft heute auf zwei Testrechnern (Beelink GTi15 Ultra) und in virtuellen Maschinen. Ubuntu, Windows und macOS laufen auf Millionen Geräten."),
                 L("Wi-Fi: الانضمام بـWPA2 وDHCP مثبَتان على الجهاز، لكن البيانات لا تمرّ عبره بعد. لوحة المفاتيح والفأرة عبر البلوتوث وتسريع الرسوميات: مبنية، ولم تُثبَت على الجهاز بعد.", "Wi-Fi: sign-in with WPA2 and DHCP are proven on the device, but data does not flow over it yet. Bluetooth keyboard and mouse, and graphics acceleration: built, not yet proven on the device.", "WLAN: Anmeldung mit WPA2 und DHCP sind am Gerät belegt, Daten fließen darüber aber noch nicht. Bluetooth-Tastatur und -Maus und Grafikbeschleunigung: gebaut, am Gerät noch nicht nachgewiesen."),
                 L("التطبيقات: متجرنا ما زال صغيراً؛ برامج الأنظمة الأخرى تعمل في خلايا، وتطبيقات Android في المحاكي فقط حتى الآن.", "Apps: our store is still small; programs of other systems run in cells, Android apps only in the emulator so far.", "Apps: unser Store ist noch klein; Programme anderer Systeme laufen in Zellen, Android-Apps bisher nur im Emulator."),
                 L("التعريفات تعمل داخل النواة كما في Linux وWindows؛ يعزل Ultar حتى الآن وصولها إلى الذاكرة فقط (IOMMU).", "Drivers run inside the kernel as in Linux and Windows; so far Ultar isolates only their memory access (IOMMU).", "Treiber laufen wie bei Linux und Windows im Kern; Ultar isoliert bisher nur ihren Speicherzugriff (IOMMU)."),
                 L("النضج: ما قبل الإنتاج، 6 من 10؛ لا فحص أمني مستقل من الخارج بعد، وقبول العتاد بدأ للتو – [التفاصيل](/status/).", "Maturity: pre-production, 6 of 10; no independent security review from outside yet, and hardware acceptance has only just begun – [details](/status/).", "Reife: Pre-Production, 6 von 10; noch keine unabhängige Sicherheitsprüfung von außen, und die Hardware-Abnahme hat erst begonnen – [Einzelheiten](/status/)."),
             ], "no")]}),
    ("sec", {"h": L("أهدافنا", "Our goals", "Unsere Ziele"),
             "lead": L("ما نعمل عليه ولم نصل إليه بعد – ولن ندّعيه قبل أن نقيسه.", "What we are working on and have not reached yet – and will not claim before we have measured it.", "Woran wir arbeiten und was wir noch nicht erreicht haben – und erst behaupten, wenn wir es gemessen haben."),
             "body": [("checks", [
                 L("أسرع من الأنظمة المبنية على Linux على العتاد نفسه {{goal}} – سلسلة القياس مقابل Ubuntu على Beelink نفسه (الإقلاع، الخمول، الذاكرة، زمن الإطار) جزء من فحص العتاد. حتى ذلك الحين لا ندّعي ذلك.", "Faster than Linux-based systems on the same hardware {{goal}} – the measurement series against Ubuntu on the same Beelink (start, idle, memory, frame time) is part of the hardware check. Until then we do not claim it.", "Schneller als Linux-basierte Systeme auf derselben Hardware {{goal}} – die Messreihe gegen Ubuntu am selben Beelink (Start, Leerlauf, Speicher, Bildzeit) gehört zur Hardware-Prüfung. Bis dahin behaupten wir es nicht."),
                 L("‏100 رمز في الثانية بنموذج لغوي بحجم 35B على Beelink {{goal}} – اليوم 18.1 دون توقّع مسبق، وحتى 32 معه.", "100 tokens per second with a 35B language model on the Beelink {{goal}} – today 18.1 without look-ahead, up to 32 with it.", "100 Token/s mit einem 35B-Sprachmodell am Beelink {{goal}} – heute 18,1 ohne Vorausschau, bis 32 mit."),
                 L("التحكم الصوتي «Hey KM»، وإصدار الهاتف على هواتف حقيقية، ونواة Ultar لمعالجات ARM64 {{goal}}", "Voice control “Hey KM”, the phone edition on real phones, and the Ultar kernel for ARM64 {{goal}}", "Sprachsteuerung „Hey KM“, die Handy-Ausgabe auf echten Handys und der Ultar-Kern für ARM64 {{goal}}"),
                 L("فحص أمني مستقل، وإصدار بمفتاح جذر محفوظ دون اتصال {{goal}}", "An independent security review, and releases with a root key kept offline {{goal}}", "Unabhängige Sicherheitsprüfung und Ausgaben mit offline verwahrtem Wurzelschlüssel {{goal}}"),
             ], "dot"),
             ("btns", [(L("أين نقف", "Where we stand", "Wo wir stehen"), "/status/", "primary"), (L("الأمان", "Security", "Sicherheit"), "/security/", ""),
                       (L("جرّبه بنفسك", "Try it yourself", "Selbst ausprobieren"), "/download/vm/", "")])]}),
])

# ---- maturity (docs/PRE-PRODUCTION-READINESS.md, assessment 2026-12-10)
page("status", "products", L("أين يقف Ultar OS", "Where Ultar OS stands", "Wo Ultar OS steht"),
     lead=L("Ultar OS في مرحلة ما قبل الإنتاج: البرمجيات تُحصَّن بشكل منهجي وتُفحص آلياً، وجرى أول فحص على عتاد حقيقي في 10 ديسمبر 2026. هنا بصدق كم وصلنا.",
            "Ultar OS is in pre-production: the software is being hardened systematically and checked automatically, and the first check on real hardware ran on 10 December 2026. Here, honestly, is how far we are.",
            "Ultar OS ist im Stadium Pre-Production: Die Software wird systematisch gehärtet und automatisch geprüft, und die erste Prüfung auf echter Hardware lief am 10.12.2026. Hier steht ehrlich, wie weit wir sind."),
     blocks=[
    ("sec", {"body": [("big", "6", "/ 10",
                       L("النضج قبل الإنتاج (البرمجيات)، بتقييمنا في 2026-12-10: المرحلة 6 – تحصين منهجي مع تحقق آلي. لا يُحتسب ناجحاً إلا ما هو منفّذ ومثبَت باختبار آلي؛ ونتائج العتاد لا تدخل في هذه الدرجة؛ تجدها منفصلة أدناه.",
                         "Pre-production maturity (software), in our assessment of 2026-12-10: stage 6 – systematic hardening with automated verification. Only what is built and proven by an automatic test counts as passed; hardware results do not enter this score; you find them separately below.",
                         "Pre-Production-Reife (Software) nach unserer Bewertung vom 10.12.2026: Stufe 6 – systematische Härtung mit automatisierter Prüfung. Als bestanden gilt nur, was umgesetzt und durch einen automatischen Test belegt ist; Hardware-Ergebnisse zählen in diese Zahl nicht hinein; sie stehen getrennt darunter.")),
                      ("svg", "road", None)]}),
    ("sec", {"alt": True, "id": "device", "h": L("على الجهاز: أول فحص للعتاد", "On the device: the first hardware check", "Am Gerät: die erste Hardware-Prüfung"),
             "lead": L("في 10 ديسمبر 2026 عمل Ultar OS مباشرة على Beelink GTi15 Ultra ‏(Core Ultra 9 285H، ‏16 نواة) – الصورة 0.9.5 ونسخة لاحقة بإصلاحات، بنواتنا الخاصة، ومع إيقاف Secure Boot. هذا مقاس؛ وما ليس في الجدول غير مثبَت على الجهاز.",
                       "On 10 December 2026 Ultar OS ran directly on a Beelink GTi15 Ultra (Core Ultra 9 285H, 16 cores) – image 0.9.5 and a follow-up build with fixes, our own kernel, Secure Boot off. This is measured; what is not in the table is not proven on the device.",
                       "Am 10.12.2026 lief Ultar OS direkt auf einem Beelink GTi15 Ultra (Core Ultra 9 285H, 16 Kerne) – Abbild 0.9.5 und ein Folgestand mit Behebungen, eigener Kern, Secure Boot aus. Das ist gemessen; was nicht in der Tabelle steht, ist am Gerät nicht belegt."),
             "body": [("table", [L("المجال", "Area", "Bereich"), L("النتيجة على الجهاز", "Result on the device", "Ergebnis am Gerät")], [
                 [L("الإقلاع", "Start", "Start"), L("✓ جاهزة بعد 2.4–2.8 ثانية، خمس عمليات إقلاع متتالية، دون سجلّ عطل", "✓ ready after 2.4–2.8 s, five starts in a row, no crash record", "✓ bereit nach 2,4–2,8 s, fünf Starts nacheinander, kein Absturzprotokoll")],
                 [L("حماية DMA ‏(VT-d)", "DMA protection (VT-d)", "DMA-Schutz (VT-d)"), L("✓ الوحدتان تعملان مع إعادة توجيه المقاطعات، و31 جهازاً كلٌّ في نطاقه الخاص، و0 أخطاء DMA؛ وتحت الحمل (قراءة 6 غيغابايت، كتابة 200 ميغابايت، 15 تشغيلاً لتطبيقات) لم يبقَ أي مخزن مؤقت محجوزاً", "✓ both units on with interrupt remapping, 31 devices each in its own domain, 0 DMA faults; under load (6 GiB read, 200 MiB written, 15 app starts) no buffer left behind", "✓ beide Einheiten an, mit Unterbrechungs-Umleitung, 31 Geräte je in eigener Domäne, 0 DMA-Fehler; unter Last (6 GiB lesen, 200 MiB schreiben, 15 App-Starts) kein Puffer zurückgehalten")],
                 [L("حماية النواة", "Kernel protection", "Kern-Schutz"), L("✓ SMEP وSMAP وUMIP وNX وW^X – لا صفحة قابلة للكتابة والتنفيذ معاً", "✓ SMEP, SMAP, UMIP, NX, W^X – no page writable and executable at once", "✓ SMEP, SMAP, UMIP, NX, W^X – keine Seite zugleich beschreib- und ausführbar")],
                 [L("التعريفات", "Drivers", "Treiber"), L("✓ كلها مرتبطة: قرصا NVMe، وشبكتا 10G، وUSB، وUSB4، والصوت، وSD، والمعالج العصبي، والشاشة", "✓ all bound: 2 NVMe, 2 × 10G network, USB, USB4, sound, SD, NPU, display", "✓ alle gebunden: 2 NVMe, 2 × 10G-Netz, USB, USB4, Ton, SD, NPU, Anzeige")],
                 [L("الشاشة والرسوميات", "Display and graphics", "Anzeige und Grafik"), L("✓ ‏1920×1080 بأنماط حتى 165 هرتز؛ يعمل سطح المكتب وشاشة القفل وحوار النظام؛ ونواة الرسوميات (GuC 70.53.0) تعمل – دون حساب عليها بعد", "✓ 1920×1080, modes up to 165 Hz; desktop, lock screen and system dialog run; the graphics core (GuC 70.53.0) runs – no computing on it yet", "✓ 1920×1080, Modi bis 165 Hz; Desktop, Sperre und Systemdialog laufen; der Grafikkern (GuC 70.53.0) läuft – gerechnet wird darauf noch nicht")],
                 [L("الشبكة السلكية", "Wired network", "Kabelnetz"), L("✓ اتصال بسرعة 10 غيغابت/ث عبر بطاقة E610؛ وDHCP والتوجيه وتحليل الأسماء؛ لا يُفتح للخارج إلا منفذ المطوّرين", "✓ link at 10 Gbit/s over the E610 card; DHCP, route and name resolution; only the developer access is open to the outside", "✓ Verbindung mit 10 Gbit/s über die E610-Karte; DHCP, Route und Namensauflösung; nach außen nur der Entwicklerzugang offen")],
                 [L("Wi-Fi ‏(BE200)", "Wi-Fi (BE200)", "WLAN (BE200)"), L("◐ يُحمَّل البرنامج الثابت، ويجد البحث 5–8 شبكات (2.4 و5 غيغاهرتز)، والانضمام بـWPA2 بعد 2.5 ثانية، والعنوان عبر DHCP – لكن البيانات لا تمرّ عبر Wi-Fi بعد", "◐ the firmware loads, the search finds 5–8 networks (2.4 and 5 GHz), WPA2 sign-in after 2.5 s, address via DHCP – data does not flow over Wi-Fi yet", "◐ Firmware lädt, die Suche findet 5–8 Netze (2,4 und 5 GHz), Anmeldung mit WPA2 nach 2,5 s, Adresse per DHCP – Daten fließen über WLAN noch nicht")],
                 [L("الملفات", "Files", "Dateien"), L("✓ كُتب 2000 ميغابايت في ملف واحد؛ وبقي ملف بحجم 1.1 غيغابايت دون تغيير بعد إعادة التشغيل", "✓ 2000 MiB written to one file; a 1.1 GiB file stayed unchanged across restarts", "✓ 2000 MiB in eine Datei geschrieben; eine 1,1-GiB-Datei blieb über Neustarts unverändert")],
                 [L("التطبيقات", "Apps", "Apps"), L("◐ يعمل 14 من 15 تطبيقاً للنظام؛ وتعثّر المتصفح عند تشغيل Tor – الإصلاح مبني ولم يُفحص على الجهاز بعد", "◐ 14 of 15 system apps start; the browser failed to start Tor – the fix is built, not yet checked on the device", "◐ 14 von 15 System-Apps starten; der Browser scheiterte am Start von Tor – die Behebung ist gebaut, am Gerät noch nicht geprüft")],
                 [L("الخمول", "Idle", "Leerlauf"), L("✓ ساكنة 99.6% من الوقت (10 ثوانٍ، 16 نواة)", "✓ at rest 99.6 % of the time (10 s, 16 cores)", "✓ 99,6 % der Zeit in Ruhe (10 s, 16 Kerne)")],
                 [L("المساعد", "Helper", "Helfer"), L("✓ النموذج اللغوي المحلي يجيب على المعالج", "✓ the local language model answers on the processor", "✓ das lokale Sprachmodell antwortet auf dem Prozessor")],
                 [L("الاختبارات الذاتية", "Self-tests", "Selbsttests"), L("◐ اختبار واحد نجح الآن، واثنان ما زالا يفشلان على الجهاز (السبب محصور)", "◐ one now passes, two still fail on the device (cause narrowed down)", "◐ einer besteht jetzt, zwei schlagen am Gerät noch fehl (Ursache eingegrenzt)")],
             ]),
                      ("h3", L("لم يُفحص على الجهاز بعد", "Not yet checked on the device", "Am Gerät noch nicht geprüft")),
                      ("checks", [
                 L("Secure Boot مفعّلاً، والتثبيت من ذاكرة USB مع التشفير، والتحديث والاسترداد", "Secure Boot on, installing from a USB stick with encryption, update and recovery", "Secure Boot an, Installation vom USB-Stick mit Verschlüsselung, Update und Rettung"),
                 L("لوحة المفاتيح والفأرة، والصوت، والبلوتوث، والاستعمال بالنقر", "Keyboard and mouse, sound, Bluetooth, use by clicking", "Tastatur und Maus, Ton, Bluetooth, Bedienung per Klick"),
                 L("المجموعة بجهازين، والحساب على نواة الرسوميات وعلى المعالج العصبي", "The mesh with two devices, computing on the graphics core and on the NPU", "Verbund mit zwei Geräten, Rechnen auf Grafikkern und NPU"),
             ], "no")]}),
    ("sec", {"h": L("التقييم بالتفصيل", "The assessment in detail", "Die Bewertung im Einzelnen"),
             "body": [("svg", "maturity", L("السلّم: 1–3 تطوير أساسي · 4–5 البنية والوظائف الرئيسية · 6–7 تحصين منهجي وتحقق آلي · 8 مرشّح مكتمل تقنياً · 9 فحوص مستقلة وإثباتات موثّقة · 10 كل المعايير البرمجية مستوفاة، والعتاد منفصل.",
                                              "Scale: 1–3 groundwork · 4–5 architecture and main functions · 6–7 systematic hardening and automated verification · 8 technically complete candidate · 9 independent reviews and documented proof · 10 every software criterion met, hardware separate.",
                                              "Skala: 1–3 Grundentwicklung · 4–5 Architektur und Hauptfunktionen · 6–7 systematische Härtung und automatisierte Prüfung · 8 technisch vollständiger Kandidat · 9 unabhängige Prüfungen und dokumentierte Nachweise · 10 alle Software-Kriterien erfüllt, Hardware getrennt.")),
                      ("table", [L("المحور", "Axis", "Achse"), L("الدرجة", "Score", "Wert"), L("لماذا", "Why", "Warum")], [
                          [L("ما قبل الإنتاج (البرمجيات) – الإجمالي", "Pre-production (software) – overall", "Pre-Production (Software) – gesamt"), "**6**",
                           L("المراحل 0–4 من خطة المعالجة مثبَتة في CI، عدا أجزاء المالك (مراسم المفاتيح، مفاتيح Secure Boot الحقيقية) ودعم AMD‑Vi؛ لم ترتفع لأن المرحلتين 5–6 قيد العمل وكان main أحمر عدة مرات في 2026-12-10", "Phases 0–4 of the remediation plan proven in CI except the owner's parts (key ceremony, real Secure Boot keys) and AMD-Vi; not higher because phases 5–6 are still in progress and main was red several times on 2026-12-10", "Phasen 0–4 des Behebungsplans in der CI belegt bis auf die Teile des Inhabers (Schlüsselzeremonie, echte Secure-Boot-Schlüssel) und AMD-Vi; nicht höher, weil Phasen 5–6 noch in Arbeit sind und main am 10.12. mehrfach rot war")],
                          [L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), L("8.5", "8.5", "8,5"),
                           L("صلاحيات تتناقص فقط، خلايا، مرشّح استدعاءات، verity، ‏A/B، ‏IOMMU لكل جهاز مع إعادة توجيه المقاطعات؛ ودون VT-d تُحجب الأجهزة بدل تشغيلها دون حماية؛ ناقص: التعريفات في النواة، ولا دعم لـAMD‑Vi", "Rights that only shrink, cells, system call filter, verity, A/B, IOMMU per device with interrupt remapping; without VT-d devices are blocked, not left unprotected; missing: drivers in the kernel, no AMD-Vi", "Rechte nur abnehmend, Zellen, Systemaufruf-Filter, Verity, A/B, IOMMU je Gerät mit Unterbrechungs-Umleitung; ohne VT-d werden Geräte gesperrt statt ungeschützt betrieben; Abzug: Treiber im Kern, AMD-Vi fehlt")],
                          [L("النضج التقني", "Technical maturity", "Technische Reife"), L("7.5", "7.5", "7,5"),
                           L("نواة خاصة مع تعريفات، مثبّت، سطح مكتب، مجموعة؛ نحو 7 200 اختبار؛ نجح أول فحص للعتاد في الإقلاع وحماية DMA والشبكة والملفات و14 من 15 تطبيقاً؛ ناقص على الجهاز: بيانات Wi-Fi، والإدخال، والصوت، والتثبيت، والتحديث", "Own kernel with drivers, installer, desktop, mesh; about 7 200 tests; the first hardware check passed for start, DMA protection, network, files and 14 of 15 apps; missing on the device: Wi-Fi data, input, sound, installation, update", "Eigener Kern mit Treibern, Installer, Desktop, Verbund; rund 7 200 Tests; erste Hardware-Prüfung bestanden für Start, DMA-Schutz, Netz, Dateien und 14 von 15 Apps; Abzug: WLAN-Daten, Eingabe, Ton, Installation und Update am Gerät offen")],
                          [L("أمان مُثبَت", "Proven security", "Nachgewiesene Sicherheit"), "7",
                           L("تحصين النواة وسلسلة الإقلاع وحدّ TPM في CI؛ ومنذ 2026-12-10 أيضاً حقن أعطال IOMMU مع إعادة توجيه المقاطعات وفحص حلقات الأجهزة؛ ناقص: fuzzing موجّه بالتغطية، وAMD‑Vi", "Kernel hardening, start chain and TPM floor in CI; since 2026-12-10 also IOMMU fault injection with interrupt remapping and checks on device rings; missing: coverage-guided fuzzing, AMD-Vi", "Kern-Härtung, Startkette und TPM-Untergrenze in der CI; seit 10.12. auch IOMMU-Fehler-Injektion mit Unterbrechungs-Umleitung und Prüfung der Geräte-Ringe; Abzug: kein abdeckungsgesteuertes Fuzzing, AMD-Vi")],
                          [L("نضج المنتج", "Product maturity", "Produktreife"), L("5.5", "5.5", "5,5"),
                           L("وظائف كثيرة وأولى الإثباتات على الجهاز؛ ناقص: كان main أحمر عدة مرات في 2026-12-10، وإصدار موقّع عبر الوسم، وقبول الأجهزة", "Many features and first proof on the device; missing: main was red several times on 2026-12-10, a signed tagged release, device acceptance", "Viele Funktionen und erste Gerätebelege; Abzug: main am 10.12. mehrfach rot, signierte Ausgabe über ein Tag, Gerätefreigabe")],
                          [L("أمان جاهز للإنتاج", "Security ready for production", "Sicherheit für Produktion"), "5",
                           L("سلسلة الإصدار مبنية، وفحص CI إلزامي لـmain، وحماية النواة وDMA مثبتة على الجهاز؛ ناقص: مفتاح الجذر دون اتصال، ومفاتيح Secure Boot الحقيقية، والمراجعات الإلزامية، وSecure Boot على الجهاز", "Release chain built, CI check required for main, kernel and DMA protection proven on the device; missing: offline root key, real Secure Boot keys, required reviews, Secure Boot on the device", "Release-Kette gebaut, CI-Prüfung für main Pflicht, Kern- und DMA-Schutz am Gerät belegt; Abzug: Wurzelschlüssel offline, echte Secure-Boot-Schlüssel, Pflicht-Reviews, Secure Boot am Gerät")],
                      ])]}),
    ("sec", {"alt": True, "h": L("ما هو مثبَت وما هو مفتوح", "What is proven and what is open", "Was belegt ist und was offen ist"),
             "body": [("evlegend",), ("h3", L("مثبَت", "Proven", "Belegt")), ("checks", [
                     L("حماية ذاكرة النواة: W^X دون استثناء، وSMEP/SMAP إلزاميان، وKPTI مفحوص {{ci}}", "Kernel memory protection: W^X without exception, SMEP/SMAP required, KPTI checked {{ci}}", "Kern-Speicherschutz: W^X ohne Ausnahme, SMEP/SMAP Pflicht, KPTI geprüft {{ci}}"),
                     L("توقّف محدد للنواة: إيقاف الأنوية الأخرى، سجلّ العطل، إعادة التشغيل {{ci}}", "A defined kernel stop: other cores halted, crash record, restart {{ci}}", "Definierter Kernstopp: andere Kerne angehalten, Absturzprotokoll, Neustart {{ci}}"),
                     L("سلسلة إقلاع بمفاتيح Secure Boot خاصة، ومحمِّل ونواة موقّعان، وقياس في TPM {{ci}}", "Start chain with our own Secure Boot keys, signed loader and kernel, TPM measurement {{ci}}", "Startkette mit eigenen Secure-Boot-Schlüsseln, signiertem Lader und Kern, TPM-Messung {{ci}}"),
                     L("حماية من النسخ الأقدم (حدّ أدنى في UEFI وTPM)، وتحديث A/B مع رجوع (58 فحصاً) {{ci}}", "Protection against older versions (floor in UEFI and TPM), A/B update with fallback (58 checks) {{ci}}", "Schutz vor älteren Fassungen (Untergrenze in UEFI und TPM), A/B-Update mit Rückfall (58 Prüfungen) {{ci}}"),
                     L("خلايا وصلاحيات ومساحات أسماء ومرشّح استدعاءات؛ IOMMU لكل جهاز مع حقن أعطال وإعادة توجيه المقاطعات، وفحص حلقات الأجهزة {{ci}}", "Cells, rights, namespaces, system call filter; IOMMU per device with fault injection and interrupt remapping, checks on device rings {{ci}}", "Zellen, Rechte, Namensräume, Systemaufruf-Filter; IOMMU je Gerät mit Fehler-Injektion und Unterbrechungs-Umleitung, Prüfung der Geräte-Ringe {{ci}}"),
                     L("بناء قابل للتكرار للنواة والمحمِّل والبرامج {{ci}}", "Reproducible builds of kernel, loader and programs {{ci}}", "Reproduzierbare Bauten von Kern, Lader und Programmen {{ci}}"),
                     L("على Beelink: الإقلاع مع حماية DMA وإعادة توجيه المقاطعات، وحماية النواة، وأقراص NVMe، والشاشة، والشبكة السلكية، والانضمام إلى Wi-Fi، وملفات حتى 2000 ميغابايت، و14 من 15 تطبيقاً؛ وUSB والصوت منذ نهاية نوفمبر {{dev}}", "On the Beelink: start with DMA protection and interrupt remapping, kernel protection, NVMe disks, display, wired network, joining Wi-Fi, files up to 2000 MiB, 14 of 15 apps; USB and sound since the end of November {{dev}}", "Am Beelink: Start mit DMA-Schutz und Unterbrechungs-Umleitung, Kern-Schutz, NVMe-Platten, Anzeige, Kabelnetz, WLAN-Anmeldung, Dateien bis 2000 MiB, 14 von 15 Apps; USB und Ton seit Ende November {{dev}}"),
                 ]), ("h3", L("مفتوح", "Open", "Offen")), ("checks", [
                     L("التعريفات تعمل داخل النواة (Ring 0)؛ وصولها إلى الذاكرة فقط معزول", "Drivers run inside the kernel (ring 0); only their memory access is isolated", "Treiber laufen im Kern (Ring 0); nur ihr Speicherzugriff ist isoliert"),
                     L("دون VT-d يحجب النظام الأجهزة بدل تشغيلها دون حماية؛ وحواسيب AMD ‏(AMD-Vi) غير مدعومة بعد", "Without VT-d the system blocks devices instead of running them unprotected; AMD computers (AMD-Vi) are not supported yet", "Ohne VT-d sperrt das System Geräte, statt sie ungeschützt zu betreiben; AMD-Rechner (AMD-Vi) werden noch nicht unterstützt"),
                     L("مفتاح الجذر لسلسلة الإقلاع لم يُحفظ دون اتصال بعد؛ ومفاتيح Secure Boot الحقيقية لم تُنشأ", "The root key of the start chain is not yet kept offline; the real Secure Boot keys are not made yet", "Der Wurzelschlüssel der Startkette ist noch nicht offline verwahrt; echte Secure-Boot-Schlüssel fehlen"),
                     L("بعض نتائج فحصنا الأمني الذاتي ما زالت مفتوحة؛ ولا فحص مستقل بعد، ولا fuzzing موجّه بالتغطية", "Some findings of our own security review are still open; no independent review yet, no coverage-guided fuzzing", "Einzelne Befunde der eigenen Sicherheitsprüfung sind offen; keine unabhängige Prüfung, kein abdeckungsgesteuertes Fuzzing"),
                     L("قبول العتاد: جرى أول فحص على الجهاز (أعلاه)؛ وما زال مفتوحاً على الجهاز: Secure Boot مفعّلاً، والتثبيت، والتحديث، والإدخال، والصوت، والمجموعة", "Hardware acceptance: the first check on the device has run (above); Secure Boot on, installation, update, input, sound and the mesh are still open on the device", "Hardware-Abnahme: die erste Prüfung am Gerät ist gelaufen (oben); Secure Boot an, Installation, Update, Eingabe, Ton und Verbund sind am Gerät noch offen"),
                 ], "no")]}),
    ("sec", {"h": L("كيف نفحص", "How we check", "Wie wir prüfen"),
             "lead": L("عند كل تغيير تبني CI النظام كله وتشغّله في QEMU: التعريفات، سلسلة الإقلاع، المثبّت، ثم الاستعمال بفأرة ولوحة مفاتيح محاكاتين من شاشة القفل حتى التطبيقات. هذه شاشات من ذلك التشغيل.",
                       "On every change the CI builds the whole system and runs it in QEMU: drivers, start chain, installer, then use with an emulated mouse and keyboard from the lock screen to the apps. These are screens of that run.",
                       "Bei jeder Änderung baut die CI das ganze System und startet es in QEMU: Treiber, Startkette, Installer, dann die Bedienung mit emulierter Maus und Tastatur vom Sperrbildschirm bis zu den Apps. Das sind Bildschirme aus diesem Lauf."),
             "body": [("gal", [
                 ("qemu-signin", L("تسجيل الدخول", "Signing in", "Anmelden"), "ci"),
                 ("qemu-privacy", L("الإعدادات: الخصوصية والأمان", "Settings: privacy and security", "Einstellungen: Datenschutz und Sicherheit"), "ci"),
                 ("qemu-drivers", L("الإعدادات: العتاد والتعريفات", "Settings: hardware and drivers", "Einstellungen: Hardware und Treiber"), "ci"),
                 ("qemu-a11y", L("تسهيلات الاستخدام: نص كبير وتباين عالٍ", "Accessibility: large text and high contrast", "Barrierefreiheit: große Schrift und hoher Kontrast"), "ci"),
             ]), ("btns", [(L("لماذا Ultar", "Why Ultar", "Warum Ultar"), "/why/", "primary"), (L("الأمان", "Security", "Sicherheit"), "/security/", ""),
                           (L("الإصدارات", "Releases", "Ausgaben"), "/releases/", "")])]}),
])

# ---- products
page("desktop", "products", "Ultar Desktop",
     lead=L("سطح مكتب هادئ وسريع، بُني بالعربية أولاً – لحاسوبك المكتبي والمحمول.", "A calm and fast desktop, built Arabic first – for your desktop and laptop.", "Ein ruhiger, schneller Desktop, Arabisch zuerst gebaut – für PC und Laptop."),
     blocks=[
    ("sec", {"body": [("split", {
        "h": L("كل شيء في مكانه", "Everything in its place", "Alles an seinem Platz"),
        "ps": [L("مركّب نوافذ خاص (compositor)، شريط في الأسفل مع البحث والتطبيقات، قائمة بدء مع البحث والتطبيقات المثبّتة والأخيرة، نظرة عامة على النوافذ، إعدادات سريعة، شاشة قفل وحوارات نظام واضحة. أزرار النوافذ في نهاية شريط العنوان – وفي العربية على اليسار.",
               "Its own compositor, a bar at the bottom with search and apps, a Start menu with search, pinned and recent apps, a window overview, quick settings, a lock screen and clear system dialogs. Window buttons sit at the end of the title bar – on the left in Arabic.",
               "Eigener Compositor, eine Leiste unten mit Suche und Apps, ein Start-Menü mit Suche, angehefteten und zuletzt genutzten Apps, Fensterübersicht, Schnelleinstellungen, Sperrbildschirm und klare Systemdialoge. Fensterknöpfe am Ende der Titelleiste – im Arabischen links.")],
        "list": [L("فاتح وداكن، لون مميّز وحجم نص – يُطبَّق فوراً", "Light and dark, accent colour and text size – applied at once", "Hell und dunkel, Akzentfarbe und Textgröße – wirken sofort"),
                 L("ساعة بالمنطقة الزمنية والتوقيت الصيفي والتاريخ الهجري", "Clock with time zone, daylight saving and Hijri date", "Uhr mit Zeitzone, Sommerzeit und Hidschri-Datum"),
                 L("شاشة ثانية: تمديد أو نسخ أو اختيار الشاشة الرئيسية (مبني؛ لم يُختبر بعد على الجهاز)", "Second screen: extend, mirror or choose the main screen (built; not yet tested on the device)", "Zweiter Bildschirm: erweitern, spiegeln oder Hauptbildschirm wählen (gebaut; am Gerät noch nicht geprüft)")],
        "img": "desktop"})]}),
    ("sec", {"alt": True, "h": L("التطبيقات المرافقة", "Apps that come with it", "Apps, die dabei sind"), "body": [("cards", [
        {"h": L("الملفات", "Files", "Dateien"), "p": L("تصفّح ونسخ وسلة محذوفات ومحرّكات أقراص.", "Browse, copy, trash and drives.", "Durchsuchen, kopieren, Papierkorb und Laufwerke.")},
        {"h": L("محرّر النصوص", "Text editor", "Texteditor"), "p": L("العربية والشيفرة في ملف واحد.", "Arabic and code in one file.", "Arabisch und Code in einer Datei.")},
        {"h": L("الطرفية", "Terminal", "Terminal"), "p": L("أوامر بالعربية والإنجليزية.", "Commands in Arabic and English.", "Befehle auf Arabisch und Englisch.")},
        {"h": L("المتصفح", "Browser", "Browser"), "p": L("يعرض الصفحات اليوم في وضع القراءة؛ المحرّك الكامل Servo قيد التطوير.", "Shows pages in reading mode today; the full Servo engine is in development.", "Zeigt Seiten heute im Lesemodus; die volle Engine Servo ist in Arbeit.")},
        {"h": L("الهاتف", "Phone", "Telefon"), "p": L("مكالمات صوت وصورة مشفّرة عبر رقم Ultar – مكتملة البناء.", "Encrypted voice and video calls over the Ultar number – built and finished.", "Verschlüsselte Sprach- und Videoanrufe über die Ultar-Nummer – fertig gebaut.")},
        {"h": L("الإعدادات والمتجر", "Settings and Store", "Einstellungen und Store"), "p": L("كل إعداد في مكان واحد، وكل تطبيق من متجر موقّع.", "Every setting in one place, every app from a signed store.", "Jede Einstellung an einem Ort, jede App aus einem signierten Store.")},
    ], 3), ("shots", [("apps", L("قائمة البدء", "Start", "Start")), ("settings", L("الإعدادات", "Settings", "Einstellungen")), ("quick", L("الإعدادات السريعة", "Quick settings", "Schnelleinstellungen"))])]}),
    ("sec", {"h": L("تختار ما تريده", "You choose what you want", "Sie wählen, was Sie wollen"),
             "lead": L("أثناء التثبيت تختار المكوّنات، وتضيف الباقي لاحقاً من المتجر أو تزيله دون أثر: أدوات المكتب، أدوات المطوّرين، الوسائط، التواصل، مجموعة الأجهزة، المساعد، وبرامج من أنظمة أخرى في منطقة معزولة.",
                       "During installation you choose the components, and add the rest later from the store or remove it without a trace: office tools, developer tools, media, communication, device mesh, helper, and programs from other systems in an isolated area.",
                       "Bei der Installation wählen Sie die Komponenten und holen den Rest später aus dem Store oder entfernen ihn spurlos: Büro, Entwicklung, Medien, Kommunikation, Geräteverbund, Helfer und Programme anderer Systeme in einem abgeschotteten Bereich."),
             "body": [("note", L("بعض المكوّنات ما زالت قيد التطوير ولا تتوفر بعد كحزم؛ يُظهر المتجر ذلك بوضوح.", "Some components are still in development and not yet available as packages; the store shows that clearly.", "Einige Komponenten sind noch in Arbeit und noch nicht als Paket verfügbar; der Store zeigt das deutlich."))]}),
    ("sec", {"alt": True, "h": L("الحالة بصدق", "Honest status", "Ehrlicher Stand"), "body": [("status", STATUS_NOW), ("note", BETA_NOTE)]}),
    ("sec", {"body": [("btns", [(L("تنزيل Ultar Desktop", "Download Ultar Desktop", "Ultar Desktop herunterladen"), "/download/desktop/", "primary"), (L("دليل التثبيت", "Installation guide", "Installationsanleitung"), "/install/desktop/", "")])]}),
])

page("server", "products", "Ultar Server",
     lead=L("Ultar OS بلا شاشة: صغير، معزول، ويُدار عن بعد بأمان.", "Ultar OS without a screen: small, isolated and managed remotely in safety.", "Ultar OS ohne Bildschirm: klein, abgeschottet und sicher aus der Ferne verwaltet."),
     blocks=[
    ("sec", {"h": L("صورة واحدة، نوع «خادم»", "One image, kind “server”", "Ein Abbild, Art „Server“"),
             "lead": L("لا تحتاج إلى تنزيل منفصل: نزّل صورة التثبيت واختر في الخطوة 6 «نوع التثبيت» ← **خادم**.", "No separate download: get the installer image and choose **server** in step 6 “Kind of installation”.", "Kein eigener Download: das Installationsabbild holen und in Schritt 6 „Art der Installation“ **Server** wählen."),
             "body": [("cards", [
                 {"h": L("SSH بمفاتيح فقط", "SSH with keys only", "SSH nur mit Schlüsseln"),
                  "p": L("خادم SSH مكتوب بلغة Rust يعمل مباشرة على نواة Ultar: أوامر وscp وsftp. لا كلمات مرور – المفاتيح المسجّلة فقط. مفعّل في نوع الخادم.", "An SSH server written in Rust runs directly on the Ultar kernel: commands, scp and sftp. No passwords – registered keys only. On by default in the server kind.", "Ein SSH-Server in Rust läuft direkt auf dem Ultar-Kern: Befehle, scp und sftp. Keine Kennwörter – nur eingetragene Schlüssel. In der Server-Art standardmäßig an.")},
                 {"h": L("إدارة عبر الويب", "Web console", "Web-Verwaltung"),
                  "p": L("واجهة إدارة عبر HTTPS بشهادة خاصة يظهر بصمتها على الشاشة، مع قفل بعد محاولات فاشلة. ومنها تُضاف مفاتيح SSH.", "A management page over HTTPS with its own certificate whose fingerprint is shown on the console, locked after failed attempts. SSH keys are added there.", "Verwaltung über HTTPS mit eigenem Zertifikat, dessen Fingerabdruck auf der Konsole steht, Sperre nach Fehlversuchen. Dort werden SSH-Schlüssel eingetragen.")},
                 {"h": L("شبكة سريعة", "Fast networking", "Schnelles Netz"),
                  "p": L("تعريف 10 جيجابت (Intel E610) بمقاطعات MSI-X – على الجهاز باتصال 10 جيجابت/ث –، وحماية الذاكرة من الأجهزة عبر VT-d، والشبكة عبر USB-C.", "A 10-gigabit driver (Intel E610) with MSI-X interrupts – on the device connected at 10 Gbit/s –, memory protection against devices through VT-d, and networking over USB-C.", "10-Gigabit-Treiber (Intel E610) mit MSI-X-Unterbrechungen – am Gerät mit 10 Gbit/s verbunden –, Speicherschutz vor Geräten über VT-d und Netz über USB-C.")},
                 {"h": L("خدمات معزولة", "Isolated services", "Abgeschottete Dienste"),
                  "p": L("كل خدمة بمستخدم خاص وحدود ذاكرة وأقل الصلاحيات، وتشرح ملفاتها سبب كل صلاحية.", "Every service with its own user, memory limits and the fewest rights; its file explains every right it asks for.", "Jeder Dienst mit eigenem Benutzer, Speichergrenzen und den wenigsten Rechten; seine Datei begründet jedes Recht.")},
                 {"h": L("جزء من مجموعة الأجهزة", "Part of the device mesh", "Teil des Geräteverbunds"),
                  "p": L("يمكن للخادم أن يقرض قدرته الحسابية أو نموذج الذكاء الاصطناعي لأجهزتك الأخرى – بإذنك.", "The server can lend its computing power or its AI model to your other devices – with your permission.", "Der Server kann Rechenleistung oder sein KI-Modell an Ihre anderen Geräte verleihen – mit Ihrer Erlaubnis.")},
                 {"h": L("تحديثات بلا توقف", "Updates without standstill", "Updates ohne Stillstand"),
                  "p": L("التحديث يُكتب في النسخة الثانية A/B، والخادم يعود تلقائياً إن لم تعمل النسخة الجديدة.", "The update is written into the second A/B copy, and the server falls back by itself if the new one does not come up.", "Das Update geht in die zweite A/B-Kopie; startet die neue nicht, kehrt der Server selbst zurück.")},
             ], 3)]}),
    ("sec", {"alt": True, "h": L("الاتصال من حاسوبك", "Connect from your computer", "Vom eigenen Rechner verbinden"), "body": [
        ("code", "ssh -p 2222 root@<address>\nscp -P 2222 file root@<address>:/data/\nsftp -P 2222 root@<address>"),
        ("note", L("SSH على نواة Ultar والشبكة عبر USB-C ومقاطعات MSI-X جديدة قيد التطوير وتأتي مع الإصدارات القادمة؛ سرعة الاستقبال عبر SSH ما زالت قيد التحسين.", "SSH on the Ultar kernel, networking over USB-C and MSI-X interrupts are new in development and come with the next releases; the SSH receive speed is still being improved.", "SSH auf dem Ultar-Kern, Netz über USB-C und MSI-X-Unterbrechungen sind neu in der Entwicklung und kommen mit den nächsten Ausgaben; das SSH-Empfangstempo wird noch verbessert."))]}),
    ("sec", {"body": [("btns", [(L("تنزيل صورة التثبيت", "Download the installer image", "Installationsabbild herunterladen"), "/download/server/", "primary"), (L("دليل التثبيت", "Installation guide", "Installationsanleitung"), "/install/desktop/", ""), (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", "")])]}),
])

page("phone", "products", L("Ultar للهاتف", "Ultar Phone", "Ultar Handy"),
     lead=L("واجهة خاصة بالهاتف، منفصلة عن سطح المكتب، على القاعدة الآمنة نفسها.", "The phone's own interface, separate from the desktop, on the same secure base.", "Eine eigene Handy-Oberfläche, getrennt vom Desktop, auf derselben sicheren Basis."),
     blocks=[
    ("sec", {"h": L("مصمّمة للّمس", "Made for touch", "Für Touch gemacht"), "body": [("cards", [
        {"h": L("شاشة القفل", "Lock screen", "Sperrbildschirm"), "p": L("ساعة بمصفوفة نقاط والتاريخ الهجري. الفتح دائماً عبر خدمة تسجيل الدخول.", "A dot-matrix clock and the Hijri date. Unlocking always goes through the sign-in service.", "Punktmatrix-Uhr und Hidschri-Datum. Entsperren immer über den Anmeldedienst.")},
        {"h": L("الشاشة الرئيسية", "Home screen", "Startbildschirm"), "p": L("صفحات تطبيقات وشريط ثابت وبطاقتا «التالي» و«الجهاز».", "App pages, a dock and the cards “Next” and “Device”.", "App-Seiten, Dock und die Karten „Als Nächstes“ und „Gerät“.")},
        {"h": L("الإعدادات السريعة", "Quick settings", "Schnelleinstellungen"), "p": L("Wi-Fi وبيانات الهاتف وغيرها بلمسة.", "Wi-Fi, mobile data and more with one touch.", "WLAN, mobile Daten und mehr mit einer Berührung.")},
        {"h": L("التطبيقات الأخيرة والبحث", "Recent apps and search", "Zuletzt benutzt und Suche"), "p": L("انتقل بين التطبيقات وابحث في كل شيء.", "Switch between apps and search everything.", "Zwischen Apps wechseln und alles durchsuchen.")},
        {"h": L("مكالمات عبر رقم Ultar", "Calls over the Ultar number", "Anrufe über die Ultar-Nummer"), "p": L("صوت وصورة مشفّران من طرف إلى طرف – مكتملة البناء.", "Voice and video, end-to-end encrypted – built and finished.", "Sprache und Video, Ende-zu-Ende verschlüsselt – fertig gebaut.")},
        {"h": L("هاتف يصبح حاسوباً", "A phone that becomes a computer", "Ein Handy wird zum Computer"), "p": L("الهدف: صِل الهاتف بشاشة ولوحة مفاتيح فيظهر سطح المكتب.", "The goal: connect the phone to a screen and keyboard and the desktop appears.", "Ziel: Handy an Bildschirm und Tastatur – der Desktop erscheint.")},
    ], 3)]}),
    ("sec", {"alt": True, "h": L("الحالة بصدق", "Honest status", "Ehrlicher Stand"), "body": [("status", {
        "ok": [L("واجهة الهاتف مختبَرة آلياً بالعربية والإنجليزية والألمانية، فاتحة وداكنة، وكل زر مضغوط", "The phone interface is tested automatically in Arabic, English and German, light and dark, every button pressed", "Die Handy-Oberfläche ist automatisch geprüft auf Arabisch, Englisch und Deutsch, hell und dunkel, jeder Knopf gedrückt"),
               L("صورة USB لأجهزة x86_64 (هواتف وأجهزة لوحية x86، QEMU) – مختبَرة في QEMU", "USB image for x86_64 devices (x86 phones and tablets, QEMU) – tested in QEMU", "USB-Abbild für x86_64-Geräte (x86-Handys und -Tablets, QEMU) – in QEMU geprüft")],
        "no": [L("حزمة Samsung Galaxy A30 لم تُجرَّب بعد على هاتف حقيقي، والهاتف بلا حساب يُفتح دون قفل", "The Samsung Galaxy A30 package has not been started on a real phone yet, and a phone without an account opens without a lock", "Das Paket für das Samsung Galaxy A30 lief noch auf keinem echten Handy, und ein Handy ohne Konto öffnet ohne Sperre"),
               L("نواة Ultar لمعالجات ARM64 لم تكتمل؛ حزمة A30 تعمل على نواة Linux الأصلية من Samsung", "The Ultar kernel for ARM64 is not finished; the A30 package runs on Samsung's own Linux kernel", "Der Ultar-Kern für ARM64 ist nicht fertig; das A30-Paket läuft auf Samsungs eigenem Linux-Kernel"),
               L("الاتصال الخلوي والرسائل القصيرة وUSSD", "Cellular calls, SMS and USSD", "Mobilfunk-Anrufe, SMS und USSD")]})]}),
    ("sec", {"body": [("btns", [(L("تنزيل إصدار الهاتف", "Download the phone release", "Handy-Ausgabe herunterladen"), "/download/phone/", "primary"), (L("دليل الهاتف", "Phone guide", "Anleitung Handy"), "/install/phone/", "")])]}),
])

page("kernel", "products", L("نواة Ultar", "The Ultar kernel", "Der Ultar-Kern"),
     lead=L("نواة خاصة مكتوبة بلغة Rust – أساس كل إصدارات Ultar OS.", "Our own kernel written in Rust – the base of every Ultar OS edition.", "Ein eigener Kern in Rust – die Grundlage aller Ausgaben von Ultar OS."),
     blocks=[
    ("sec", {"body": [("kv", [
        (L("جاهزة خلال", "Ready in", "Bereit nach"), L("نحو 0.6 ثانية في المحاكي (الوسيط 582 ميلي ثانية، 19 إقلاعاً)؛ و2.4–2.8 ثانية على Beelink (خمس عمليات إقلاع)", "about 0.6 s in the emulator (median 582 ms, 19 starts); 2.4–2.8 s on the Beelink (five starts)", "rund 0,6 s im Emulator (Median 582 ms, 19 Starts); 2,4–2,8 s am Beelink (fünf Starts)")),
        (L("الاختبارات", "Tests", "Tests"), L("نحو 7 200 اختبار آلي للنظام كله، والنواة تُشغَّل في المحاكي عند كل تغيير", "about 7 200 automatic tests for the whole system; the kernel runs in the emulator on every change", "rund 7 200 automatische Tests für das ganze System; der Kern läuft bei jeder Änderung im Emulator")),
        (L("التحصين", "Hardening", "Härtung"), L("‏W^X وSMEP/SMAP وKPTI وتوقّف محدد – مثبَت في المحاكي، وW^X وSMEP/SMAP على الجهاز أيضاً", "W^X, SMEP/SMAP, KPTI and a defined stop – proven in the emulator; W^X and SMEP/SMAP also on the device", "W^X, SMEP/SMAP, KPTI und definierter Kernstopp – im Emulator belegt; W^X und SMEP/SMAP auch am Gerät")),
        (L("في وضع الخمول", "When idle", "Im Leerlauf"), L("ساكنة 99.6% من الوقت بالقياس على الجهاز (16 نواة)؛ ونحو 99.8% في المحاكي", "at rest 99.6 % of the time, measured on the device (16 cores); about 99.8 % in the emulator", "99,6 % der Zeit in Ruhe, am Gerät gemessen (16 Kerne); rund 99,8 % im Emulator")),
        (L("اللغة", "Language", "Sprache"), "Rust"),
        (L("المعمارية", "Architecture", "Architektur"), L("x86_64 اليوم؛ ARM64 قيد العمل", "x86_64 today; ARM64 in progress", "x86_64 heute; ARM64 in Arbeit")),
    ])]}),
    ("sec", {"alt": True, "h": L("ما تقدّمه النواة", "What the kernel gives you", "Was der Kern leistet"), "body": [("cards", [
        {"h": L("عزل حقيقي", "Real isolation", "Echte Abschottung"), "p": L("مستخدمون وصلاحيات حقيقية، مساحات أسماء للتركيب والعمليات، وحدود ذاكرة لكل مجموعة.", "Real users and rights, mount and process namespaces, and memory limits per group.", "Echte Benutzer und Rechte, Mount- und PID-Namensräume und Speichergrenzen je Gruppe.")},
        {"h": L("إقلاع A/B", "A/B start", "A/B-Start"), "p": L("محمّل UEFI خاص بنسختين للنواة والنظام، وعدّاد إقلاع يعود إلى النسخة السابقة عند الفشل.", "Its own UEFI loader with two copies of kernel and system, and a start counter that falls back to the previous copy.", "Eigener UEFI-Lader mit zwei Kopien von Kern und System und einem Startzähler, der auf die vorige Kopie zurückfällt.")},
        {"h": L("تعريفات في النواة", "Drivers in the kernel", "Treiber im Kern"), "p": L("USB (لوحة مفاتيح وفأرة وكاميرات وشبكة)، الصوت، الأقراص، شبكة 10 جيجابت، قارئ بطاقات SD، بلوتوث Intel – بعضها ما زال قيد الإكمال.", "USB (keyboard, mouse, cameras, network), sound, disks, 10-gigabit network, SD card reader, Intel Bluetooth – some are still being completed.", "USB (Tastatur, Maus, Kameras, Netz), Ton, Platten, 10-Gigabit-Netz, SD-Kartenleser, Intel-Bluetooth – manche werden noch vervollständigt.")},
        {"h": L("حماية من الأجهزة", "Protection against devices", "Schutz vor Geräten"), "p": L("وحدة IOMMU ‏(VT-d) مفعّلة على الجهاز بوحدتيها؛ والحماية لكل جهاز على حدة ما زالت قيد التوسيع.", "The IOMMU (VT-d) is switched on on the device with both units; protection per single device is still being extended.", "Die IOMMU (VT-d) ist am Gerät mit beiden Einheiten eingeschaltet; der Schutz je einzelnem Gerät wird noch ausgebaut.")},
        {"h": L("أقراص مشفّرة", "Encrypted disks", "Verschlüsselte Platten"), "p": L("النواة تفتح قسم البيانات المشفّر بـ LUKS2 ‏(aes-xts) وتمسح المفاتيح عند الإطفاء.", "The kernel opens the LUKS2 (aes-xts) encrypted data partition and wipes the keys at power-off.", "Der Kern öffnet die mit LUKS2 (aes-xts) verschlüsselte Datenpartition und löscht die Schlüssel beim Ausschalten.")},
        {"h": L("شبكة وSSH خاصّان", "Own network and SSH", "Eigenes Netz und SSH"), "p": L("مكدّس TCP/IP خاص، وخادم SSH بلغة Rust يعمل مباشرة فوق النواة.", "Its own TCP/IP stack, and an SSH server in Rust that runs right on the kernel.", "Eigener TCP/IP-Stapel und ein SSH-Server in Rust direkt auf dem Kern.")},
    ], 3)]}),
    ("sec", {"h": L("سبعة أقسام منفصلة بوضوح", "Seven clearly separated areas", "Sieben klar getrennte Bereiche"),
             "lead": L("النواة، التعريفات، قلب النظام، خدمات النظام، المنصّة، تطبيقات النظام، وتطبيقات الآخرين – لكل قسم حدوده وصلاحياته.", "Kernel, drivers, system core, system services, platform, system apps and third-party apps – each area with its own borders and rights.", "Kern, Treiber, Systemkern, Systemdienste, Plattform, System-Apps und Fremd-Apps – jeder Bereich mit eigenen Grenzen und Rechten."),
             "body": [("svg", "layers", L("الاعتماد نحو الأسفل فقط – تتحقق منه أداة `ultar-check` عند كل تغيير.", "Dependencies point only downwards – the tool `ultar-check` checks it on every change.", "Abhängigkeiten zeigen nur nach unten – das Werkzeug `ultar-check` prüft es bei jeder Änderung.")),
                      ("btns", [(L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", "primary"), (L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/", "")])]}),
])

page("mesh", "products", L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"),
     lead=L("هاتفك وحاسوبك وخادمك – فريق واحد. ابدأ على جهاز وتابع على آخر.", "Your phone, computer and server – one team. Start on one device and carry on with another.", "Handy, Rechner und Server – ein Team. Auf einem Gerät beginnen, auf dem anderen weitermachen."),
     blocks=[
    ("sec", {"body": [("video", "verbund", L("الخطوات كرسم متحرك: الإقران مرة واحدة، ثم التمرير، الجهاز الهدف يسأل، والمتابعة في الموضع نفسه. النصوص على الشاشات هي نصوص النظام؛ مبنيّ ومختبَر على Linux، ولم يُجرَّب بعد بجهازين حقيقيين.",
                                       "The steps as an animation: pair once, hand on, the target device asks, carry on at the same place. The screens show the system's own texts; built and tested under Linux, not yet tried with two real devices.",
                                       "Der Ablauf als Animation: einmal koppeln, weitergeben, das Zielgerät fragt, an derselben Stelle weitermachen. Die Bildschirme zeigen die Texte des Systems; gebaut und unter Linux geprüft, mit zwei echten Geräten noch nicht erprobt."), "lab"),
                      ("split", {
        "h": L("تابع من حيث توقفت", "Continue where you stopped", "Weitermachen, wo Sie aufgehört haben"),
        "ps": [L("ما هو مفتوح على جهاز ينتقل إلى جهاز آخر مقترن. لا شيء يصل دون سؤال: الجهاز الهدف يسألك دائماً، وإذا وُجدت عدة أجهزة يسألك المرسل إلى أيها. وما لم تقبله خلال دقيقة يُرفض.",
                 "What is open on one device moves to another paired one. Nothing arrives unasked: the target device always asks you, and with several possible devices the sender asks which one. What you do not accept within a minute is declined.",
                 "Was auf einem Gerät offen ist, geht auf ein anderes gekoppeltes über. Nichts kommt ungefragt an: Das Zielgerät fragt immer, und bei mehreren Geräten fragt der Sender, welches. Was nicht binnen einer Minute angenommen wird, wird abgelehnt.")],
        "img": "handoff", "alt": L("سؤال الجهاز الهدف قبل المتابعة", "The target device asks before continuing", "Das Zielgerät fragt vor dem Weitermachen")}),
                      ("svg", "mesh", None),
                      ("gal", [("mesh-set", L("الإعدادات ← المجموعة: الأجهزة المقترنة وصلاحياتها", "Settings → Mesh: paired devices and their rights", "Einstellungen → Verbund: gekoppelte Geräte und ihre Rechte"), "lab"),
                               ("handoff-dlg", L("الجهاز الهدف يسأل: ماذا، ومن أين، وهل هو مشفّر", "The target device asks: what, from where, and whether it is encrypted", "Das Zielgerät fragt: was, woher und ob verschlüsselt"), "lab")])]}),
    ("sec", {"alt": True, "h": L("ما تستطيع أجهزتك فعله معاً", "What your devices can do together", "Was Ihre Geräte zusammen können"), "body": [("cards", [
        {"h": L("المتابعة على جهاز آخر", "Continue on another device", "Auf anderem Gerät weitermachen"), "p": L("من قائمة التطبيق أو بـ Super+K، أو من بطاقة المجموعة في الإعدادات السريعة. الملف يُفتح في المكان نفسه.", "From the app menu or with Super+K, or from the mesh tile in quick settings. A file opens at the same place.", "Aus dem App-Menü oder mit Super+K, oder über die Verbund-Kachel in den Schnelleinstellungen. Eine Datei öffnet sich an derselben Stelle.")},
        {"h": L("إرسال الملفات", "Send files", "Dateien senden"), "p": L("أرسل ملفاً إلى جهاز مقترن؛ الجهاز الآخر يسأل قبل أن يحفظ أي شيء.", "Send a file to a paired device; the other device asks before it stores anything.", "Eine Datei an ein gekoppeltes Gerät senden; das andere Gerät fragt, bevor es etwas speichert.")},
        {"h": L("حافظة مشتركة", "Shared clipboard", "Gemeinsame Zwischenablage"), "p": L("انسخ هنا والصق هناك (نص حتى 16 KB). ما هو سرّي – مثل كلمات المرور – لا يغادر الجهاز أبداً. جديد قيد التطوير.", "Copy here, paste there (text up to 16 KB). Confidential entries – such as passwords – never leave the device. New in development.", "Hier kopieren, dort einfügen (Text bis 16 KB). Vertrauliches – etwa Kennwörter – verlässt das Gerät nie. Neu in der Entwicklung.")},
        {"h": L("إعارة نموذج الذكاء الاصطناعي", "Lending the AI model", "KI-Modell verleihen"), "p": L("الهاتف يفكّر بنموذج الحاسوب وينفّذ عنده؛ السؤال والجواب داخل القناة المشفّرة.", "The phone thinks with the computer's model and acts on itself; question and answer stay inside the encrypted channel.", "Das Handy denkt mit dem Modell des Rechners und handelt bei sich; Frage und Antwort bleiben im verschlüsselten Kanal.")},
        {"h": L("المساعد يتصرّف على جهاز آخر", "The helper acts on another device", "Der Helfer handelt auf einem anderen Gerät"), "p": L("اطلب من مساعد هاتفك أن يفتح تطبيقاً على حاسوبك – فقط إن منحه الحاسوب صلاحية «التحكم بهذا الجهاز»، والخطير يؤكّده الشخص هناك.", "Ask your phone's helper to open an app on your computer – only if the computer granted the right “Control this device”, and the person there confirms anything dangerous.", "Den Helfer des Handys bitten, am Rechner eine App zu öffnen – nur wenn der Rechner das Recht „Dieses Gerät steuern“ gab; Gefährliches bestätigt dort die Person.")},
        {"h": L("أجهزة في شبكات مختلفة", "Devices in different networks", "Geräte in verschiedenen Netzen"), "p": L("عبر مرحِّل خادمنا: يمرّر نصاً مشفّراً فقط، والقناة المشفّرة تبقى من طرف إلى طرف.", "Through our server's relay: it forwards ciphertext only, and the encrypted channel stays end to end.", "Über das Relais unseres Servers: es reicht nur Verschlüsseltes weiter, der verschlüsselte Kanal bleibt Ende-zu-Ende.")},
    ], 3)]}),
    ("sec", {"h": L("آمن من أول اقتران", "Secure from the first pairing", "Sicher ab der ersten Kopplung"), "body": [("checks", [
        L("الاقتران برمز من ستة أرقام عبر SPAKE2، مربوط بمفتاحي الجهازين: خمس محاولات وخمس دقائق كحد أقصى.", "Pairing with a six-digit code over SPAKE2, bound to both devices' keys: at most five attempts and five minutes.", "Koppeln mit sechsstelligem Code über SPAKE2, gebunden an die Schlüssel beider Geräte: höchstens fünf Versuche und fünf Minuten."),
        L("كل اتصال في قناة Noise ‏(X25519، ChaCha20-Poly1305) يُثبت فيها الطرفان مفتاحيهما.", "Every connection in a Noise channel (X25519, ChaCha20-Poly1305) in which both sides prove their keys.", "Jede Verbindung in einem Noise-Kanal (X25519, ChaCha20-Poly1305), in dem beide Seiten ihren Schlüssel beweisen."),
        L("صلاحيات لكل جهاز: الجهاز المقترن حديثاً يعرض الأنشطة والملفات والحافظة فقط؛ رؤية الشاشة والتحكم والصوت والحساب ونموذج الذكاء الاصطناعي مطفأة حتى تمنحها.", "Rights per device: a newly paired device may only offer activities, files and the clipboard; seeing the screen, control, sound, computing and the AI model stay off until you grant them.", "Rechte je Gerät: ein frisch gekoppeltes Gerät darf nur Aktivitäten, Dateien und die Zwischenablage anbieten; Bildschirm sehen, Steuern, Ton, Rechnen und KI-Modell bleiben aus, bis Sie sie erlauben."),
        L("مفتاح إيقاف على كل جهاز، حتى على مستوى النواة. خدمة المجموعة تعمل بمستخدم خاص ودون أي صلاحية في النواة.", "An off switch on every device, down to the kernel. The mesh service runs as its own user without any kernel right.", "Ein Aus-Schalter auf jedem Gerät, bis in den Kern. Der Verbund-Dienst läuft als eigener Benutzer ohne jedes Kern-Recht."),
    ])]}),
    ("sec", {"alt": True, "h": L("الحالة بصدق", "Honest status", "Ehrlicher Stand"), "body": [("status", {
        "ok": [L("الخدمة، صفحة «المجموعة» في الإعدادات مع الاقتران والصلاحيات، بطاقة الإعدادات السريعة، «المتابعة على جهاز آخر»، والسؤال على الجهاز الهدف", "The service, the “Mesh” page in Settings with pairing and rights, the quick-settings tile, “Continue on another device”, and the question on the target device", "Der Dienst, die Seite „Verbund“ in den Einstellungen mit Koppeln und Rechten, die Kachel in den Schnelleinstellungen, „Auf anderem Gerät weitermachen“ und die Frage am Zielgerät"),
               L("مختبَرة ضد خادمنا الحقيقي مع أعطال مفتعلة (انقطاع، تلف، تأخير، تعطّل)", "Tested against our real server with injected faults (drops, damage, delays, crashes)", "Geprüft gegen unseren echten Server mit eingebauten Fehlern (Abbruch, Beschädigung, Verzögerung, Absturz)")],
        "new": [L("الحافظة المشتركة بين الأجهزة المقترنة", "The shared clipboard between paired devices", "Die gemeinsame Zwischenablage zwischen gekoppelten Geräten"),
                L("مختبَر على الجهاز: مهام الحساب تعمل في خلية خاصة بها (واحدة تلو الأخرى)؛ ولم تُجرَّب بعد بجهازين", "Tested on the device: compute jobs run in a cell of their own (one after another); not yet with two devices", "Am Gerät geprüft: Rechenaufgaben laufen in einer eigenen Zelle (nacheinander); mit zwei Geräten noch nicht")],
        "no": [L("التجربة بجهازين حقيقيين، وإيماءة «المشاركة» على الهاتف", "Trying it with two real devices, and the “hand over” gesture on the phone", "Erprobung mit zwei echten Geräten und die Geste „Weitergeben“ am Handy"),
               L("المشاهدة والتحكم عن بعد، والصوت والمكالمات والإشعارات بين الأجهزة", "Remote view and control, sound, calls and notifications between devices", "Fernansicht und Fernsteuerung, Ton, Anrufe und Benachrichtigungen zwischen Geräten"),
               L("إرسال الملفات واستقبالها بين جهازين (تسليم الملفات داخل النظام مختبَر جزئياً على الجهاز)", "Sending and receiving files between two devices (the hand-over of files inside the system is partly tested on the device)", "Dateien senden und empfangen zwischen zwei Geräten (die Übergabe von Dateien im System ist am Gerät teilweise geprüft)"),
               L("التلفاز ومكبّرات الصوت كأجهزة في المجموعة", "TVs and speakers as mesh devices", "Fernseher und Lautsprecher als Verbund-Geräte")]})]}),
])

page("assistant", "products", L("المساعد", "The helper", "Der Helfer"),
     lead=L("مساعد يعمل على جهازك نفسه – يفهم كلامك وينفّذ عبر النظام، ولا يفعل شيئاً خطيراً دون موافقتك.", "A helper that runs on your own device – it understands your words and acts through the system, and does nothing dangerous without your consent.", "Ein Helfer auf Ihrem eigenen Gerät – er versteht Ihre Worte, handelt über das System und tut nichts Gefährliches ohne Ihre Zustimmung."),
     blocks=[
    ("sec", {"body": [("split", {
        "h": L("أين يفكّر المساعد", "Where the helper thinks", "Wo der Helfer denkt"),
        "ps": [L("المساعد يختار بنفسه أفضل «عقل» متاح، بهذا الترتيب. كيف يحسب النموذج (المعالج أو معالج الرسوميات أو المعالج العصبي) شأن خدمة النموذج؛ المساعد يرى فقط إن كان جاهزاً وما حجمه.",
               "The helper picks the best “brain” available by itself, in this order. How a model computes (processor, graphics chip or neural chip) is the model service's matter; the helper only sees whether it is ready and how big it is.",
               "Der Helfer wählt selbst das beste verfügbare „Gehirn“, in dieser Reihenfolge. Wie ein Modell rechnet (Prozessor, Grafikchip oder Neuralchip), ist Sache des Modelldienstes; der Helfer sieht nur, ob es bereit ist und wie groß.")],
        "aside": ("ladder", [
            (L("نموذج على جهازك", "A model on your device", "Ein Modell auf Ihrem Gerät"), L("أفضل خيار: لا شيء يغادر الجهاز.", "The best choice: nothing leaves the device.", "Die beste Wahl: nichts verlässt das Gerät.")),
            (L("نموذج من جهاز مقترن", "A model of a paired device", "Ein Modell eines gekoppelten Geräts"), L("يفكّر هناك، وينفّذ هنا – عبر المجموعة المشفّرة.", "It thinks there and acts here – through the encrypted mesh.", "Es denkt dort und handelt hier – über den verschlüsselten Verbund.")),
            (L("نموذج سحابي بمفتاحك", "A cloud model with your key", "Ein Cloud-Modell mit Ihrem Schlüssel"), L("آخر خيار فقط، وبمفتاحك الخاص لدى المزوّد (مثل Claude).", "Only as the last way, with your own key at the provider (for example Claude).", "Nur als letzter Weg, mit Ihrem eigenen Schlüssel beim Anbieter (etwa Claude).")),
            (L("أصغر مساعدة", "The smallest help", "Die kleinste Hilfe"), L("أوامر ثابتة وأجوبة عن النظام بالعربية والإنجليزية والألمانية – دون نموذج.", "Fixed commands and answers about the system in Arabic, English and German – without a model.", "Feste Befehle und Antworten zum System auf Arabisch, Englisch und Deutsch – ohne Modell.")),
        ])})]}),
    ("sec", {"alt": True, "h": L("ما يستطيع فعله", "What it can do", "Was er kann"), "body": [("cards", [
        {"h": L("التطبيقات والجهاز", "Apps and device", "Apps und Gerät"), "p": L("فتح التطبيقات، الصوت وكتمه، Wi-Fi وبلوتوث ووضع الطيران، صورة الشاشة، القفل والسكون.", "Open apps, volume and mute, Wi-Fi, Bluetooth and flight mode, screenshots, lock and sleep.", "Apps öffnen, Lautstärke und Stumm, WLAN, Bluetooth und Flugmodus, Bildschirmfoto, Sperren und Ruhezustand.")},
        {"h": L("الإعدادات", "Settings", "Einstellungen"), "p": L("يقرأ الإعدادات ويغيّرها – المجالات الحساسة بعد تأكيدك، ومفاتيحك ومفاتيح الإدارة أبداً.", "Reads and changes settings – sensitive areas after your confirmation, your own keys and admin keys never.", "Liest und ändert Einstellungen – heikle Bereiche nach Ihrer Bestätigung, Ihre Schlüssel und Verwalter-Schlüssel nie.")},
        {"h": L("المجموعة", "The mesh", "Der Verbund"), "p": L("«تابع هذا على الحاسوب»، «أرسل الملف إلى الهاتف» – والجهاز الآخر يسأل.", "“Continue this on the computer”, “send the file to the phone” – and the other device asks.", "„Hier am Rechner weitermachen“, „Datei ans Handy senden“ – und das andere Gerät fragt.")},
        {"h": L("المعرفة", "Knowledge", "Wissen"), "p": L("يشرح الاقتران والمتابعة والملفات والنموذج وWi-Fi والبلوتوث والتحديثات – حتى دون نموذج.", "Explains pairing, continuing, files, the model, Wi-Fi, Bluetooth and updates – even without a model.", "Erklärt Koppeln, Weitermachen, Dateien, Modell, WLAN, Bluetooth und Updates – auch ohne Modell.")},
    ], 4)]}),
    ("sec", {"h": L("كيف يتصرّف", "How it acts", "Wie er handelt"),
             "body": [("svg", "helper", None),
                      ("gal", [("helper", L("لوحة المساعد: كل خطوة بحالتها، والخطير ينتظر موافقتك", "The helper sheet: every step with its state, dangerous ones wait for you", "Das Helfer-Blatt: jeder Schritt mit seinem Zustand, Gefährliches wartet auf Sie"), "lab"),
                               ("assistant-set", L("الإعدادات ← المساعد: ما يُسمح للمساعد", "Settings → Assistant: what the helper may do", "Einstellungen → Helfer: was der Helfer darf"), "lab")])]}),
    ("sec", {"alt": True, "id": "werkstatt", "h": L("الورشة: المساعد يبني", "The workshop: the helper builds", "Die Werkstatt: der Helfer baut"),
             "lead": L("قل ما تحتاجه – فيركّبه المساعد مما يستطيعه النظام أصلاً، ويبقى كل شيء على جهازك.",
                       "Say what you need – the helper puts it together from what the system can already do, and everything stays on your device.",
                       "Sagen Sie, was Sie brauchen – der Helfer setzt es aus dem zusammen, was das System schon kann, und alles bleibt auf Ihrem Gerät."),
             "body": [("video", "werkstatt", L("كرسم متحرك: إجراء تلقائي من جملة واحدة، ثم يصبح جدول مخططاً لتطبيق. النصوص هي نصوص النظام وعُدّة البناء؛ الإجراءات التلقائية وعُدّة البناء عملت على الجهاز في 3 ديسمبر 2026، ونافذة التطبيق وعُدّة البناء داخل المساعد قيد العمل.",
                                                "As an animation: a flow from one sentence, then a spreadsheet becomes the plan of an app. The texts are those of the system and the kit; flows and the kit ran on the device on 3 December 2026, the app window and the kit inside the helper are in progress.",
                                                "Als Animation: ein Ablauf aus einem Satz, dann wird aus einer Tabelle der Plan einer App. Die Texte sind die des Systems und des Baukastens; Abläufe und Baukasten liefen am 03.12.2026 am Gerät, das App-Fenster und der Baukasten im Helfer sind in Arbeit."), "dev"),
                      ("cards", [
        {"h": L("إجراءات تلقائية من جملة", "Flows from one sentence", "Abläufe aus einem Satz"),
         "p": L("«كل صباح الساعة 7:30 …» يصبح إجراءً تلقائياً بخطوات ثابتة – يومياً في وقت محدد أو عند الطلب. يتكوّن فقط من أدوات المساعد، وما يحتاج إلى تأكيدك يُسأل عنه في كل تشغيل. {{dev}}",
                "“Every morning at 7:30 …” becomes a flow with fixed steps – daily at a set time or when you ask. It is made only of the helper's own tools, and whatever needs your confirmation is asked at every run. {{dev}}",
                "„Jeden Morgen um 7:30 …“ wird ein Ablauf mit festen Schritten – täglich zur Uhrzeit oder auf Zuruf. Er besteht nur aus Werkzeugen des Helfers, und was Sie bestätigen müssen, fragt das System bei jedem Lauf. {{dev}}")},
        {"h": L("تطبيقات من الجداول", "Apps from spreadsheets", "Apps aus Tabellen"),
         "p": L("تقرأ عُدّة البناء قائمة Excel أو CSV، وتتعرّف على أنواع الحقول وحقول المخزون بالعربية والإنجليزية والألمانية، وتخطّط النظرة العامة والإدخال والبحث – مع مستندات PDF وExcel. {{dev}}",
                "The kit reads an Excel or CSV list, recognises field types and stock fields in Arabic, English and German, and plans overview, entry and search – with PDF and Excel documents. {{dev}}",
                "Der Baukasten liest eine Excel- oder CSV-Liste, erkennt Feldarten und Lagerfelder auf Arabisch, Englisch und Deutsch und plant Übersicht, Erfassen und Suchen – mit PDF- und Excel-Dokumenten. {{dev}}")},
        {"h": L("قطع مختبرة بدل كود غريب", "Tested blocks, no foreign code", "Geprüfte Bausteine statt fremdem Code"),
         "p": L("التطبيق مخطط من 28 قطعة بناء، وليس برنامجاً جديداً. القطعة المجهولة أو الحقل غير المناسب يُرفض – مع السبب بالكلمات، ليصحّحه النموذج. {{lab}}",
                "An app is a plan made of 28 building blocks, not a new program. An unknown block or an unsuitable field is refused – with the reason in words, so the model can correct it. {{lab}}",
                "Eine App ist ein Plan aus 28 Bausteinen, kein neues Programm. Ein unbekannter Baustein oder ein unpassendes Feld wird abgelehnt – mit dem Grund in Worten, damit das Modell nachbessert. {{lab}}")},
    ], 3),
                      ("h3", L("التالي", "Next", "Als Nächstes")),
                      ("checks", [
        L("نافذة التطبيق: شاشات المخطط كتطبيق حقيقي، مثبَّت في خليته الخاصة {{goal}}", "The app window: the screens of the plan as a real app, installed in its own cell {{goal}}", "Das App-Fenster: die Bildschirme des Plans als echte App, installiert in ihrer eigenen Zelle {{goal}}"),
        L("عُدّة البناء كأداة للمساعد: «اصنع لي تطبيقاً من هذه القائمة» {{goal}}", "The kit as a tool of the helper: “make me an app from this list” {{goal}}", "Der Baukasten als Werkzeug des Helfers: „Mach mir aus dieser Liste eine App“ {{goal}}"),
        L("تطبيقات مبرمجة: منطق خاص بلغة Rust، يُبنى دون شبكة في خلية بناء {{goal}}", "Programmed apps: own logic in Rust, built without network in a build cell {{goal}}", "Programmierte Apps: eigene Logik in Rust, gebaut ohne Netz in einer Bau-Zelle {{goal}}"),
        L("إعادة البناء: يدرس المساعد تطبيق Windows ويعيد بناءه لـ Ultar {{goal}}", "Rebuilding: the helper studies a Windows app and rebuilds it for Ultar {{goal}}", "Nachbau: der Helfer studiert eine Windows-App und baut sie für Ultar nach {{goal}}"),
    ], "no")]}),
    ("sec", {"h": L("تحت سيطرتك دائماً", "Always under your control", "Immer unter Ihrer Kontrolle"), "body": [("checks", [
        L("مطفأ حتى تشغّله في الإعدادات ← المساعد؛ وخدمة النموذج لا تعمل إلا حينها.", "Off until you switch it on in Settings → Assistant; the model service runs only then.", "Aus, bis Sie ihn unter Einstellungen → Assistent einschalten; erst dann läuft der Modelldienst."),
        L("يتصرّف فقط عندما تطلب، وفقط بأدوات محددة؛ أداة يخترعها النموذج تُرفض ولا تُنفَّذ.", "It acts only when asked, and only with fixed tools; a tool a model invents is refused and never run.", "Er handelt nur auf Anfrage und nur mit festen Werkzeugen; ein vom Modell erfundenes Werkzeug wird abgelehnt und nie ausgeführt."),
        L("إعادة التشغيل والإطفاء وكل ما هو خطير يمرّ بحوار النظام ويحتاج إلى تأكيدك.", "Restart, power-off and anything dangerous goes through the system dialog and needs your confirmation.", "Neustart, Ausschalten und alles Gefährliche geht über den Systemdialog und braucht Ihre Bestätigung."),
        L("لوحة خاصة (Super+H) تعرض كل خطوة مع زر «توقف»، وصفحة «ما يُسمح للمساعد» مع سجلّ لكل ما فعله.", "Its own sheet (Super+H) shows every step with a “Stop” button, and the page “What the helper may do” has a log of everything it did.", "Ein eigenes Blatt (Super+H) zeigt jeden Schritt mit „Stopp“-Knopf, und die Seite „Was der Helfer darf“ führt ein Protokoll über alles."),
        L("يعمل بمستخدم خاص وبصلاحيات ضيقة عبر ناقل النظام فقط – دون صلاحيات المدير.", "It runs as its own user with narrow rights, through the system bus only – without administrator rights.", "Er läuft als eigener Benutzer mit engen Rechten, nur über den Systembus – ohne Administratorrechte."),
    ])]}),
    ("sec", {"alt": True, "h": L("الحالة بصدق", "Honest status", "Ehrlicher Stand"), "body": [("status", {
        "ok": [L("الخدمة ولوحة المساعد وصفحة الصلاحيات مبنية ومختبَرة، مع المجموعة كجهازين حقيقيين في الاختبار", "The service, the helper sheet and the rights page are built and tested, together with the mesh as two devices in the test", "Dienst, Helfer-Blatt und Rechte-Seite sind gebaut und geprüft, zusammen mit dem Verbund wie auf zwei Geräten")],
        "no": [L("التحكم الصوتي «Hey KM» والتعرّف على الصوت والنطق", "Voice control “Hey KM”, speech recognition and speech output", "Sprachsteuerung „Hey KM“, Spracherkennung und Sprachausgabe"),
               L("خدمة النموذج على معالج الرسوميات (على الجهاز لم يُقَس حتى الآن إلا ببرنامج قياس) والحساب على المعالج العصبي (التعريف والواجهة البرمجية يعملان، والاستدلال لم يعمل بعد)", "The model service on the graphics chip (on the device measured only with a benchmark program so far) and computing on the neural chip (driver and interface run, inference not yet)", "Der Modelldienst auf dem Grafikchip (am Gerät bisher nur mit einem Messprogramm gemessen) und Rechnen auf dem Neuralchip (Treiber und Schnittstelle laufen, Inferenz noch nicht)"),
               L("المساعد في الاستعمال اليومي للنظام المثبّت: عمل على الجهاز حتى الآن بنموذج كبير في اختبار؛ ولوحة المساعد ونموذج صغير افتراضي لم يُختبرا هناك بعد", "The helper in everyday use of the installed system: on the device it has run with a large model in a test so far; the helper sheet and a small default model are not yet tested there", "Der Helfer im Alltag des installierten Systems: am Gerät lief er bisher mit einem großen Modell im Test; Helfer-Blatt und ein kleines Modell als Vorgabe sind dort noch nicht geprüft")]})]}),
])

page("apps", "products", L("المتجر والتطبيقات", "Store and apps", "Store und Apps"),
     lead=L("كل تطبيق موقّع، وكل تطبيق في خليته الخاصة.", "Every app signed, every app in its own cell.", "Jede App signiert, jede App in ihrer eigenen Zelle."),
     blocks=[
    ("sec", {"h": L("متجر Ultar", "Ultar Store", "Ultar Store"), "body": [("cards", [
        {"h": L("موقّع من البداية إلى النهاية", "Signed from end to end", "Durchgehend signiert"), "p": L("الفهرس وكل حزمة موقّعان، وتُفحص كل حزمة مرتين قبل التثبيت – مرة في المتجر ومرة في النظام.", "The catalogue and every package are signed, and every package is checked twice before it is installed – once in the store and once in the system.", "Katalog und jedes Paket sind signiert; jedes Paket wird vor der Installation zweimal geprüft – im Store und im System.")},
        {"h": L("دون حساب ودون إنترنت", "Without account or internet", "Ohne Konto und ohne Internet"), "p": L("عبر HTTPS من خادمنا، أو من ذاكرة USB، أو من النظام نفسه. وإن انقطع الخادم فبآخر فهرس موثوق.", "Over HTTPS from our server, from a USB stick or from the system itself. If the server is unreachable, with the last trusted catalogue.", "Über HTTPS von unserem Server, vom USB-Stick oder aus dem System selbst. Ist der Server weg, mit dem letzten vertrauenswürdigen Katalog.")},
        {"h": L("صلاحيات تعرفها", "Rights you know", "Rechte, die Sie kennen"), "p": L("كل تطبيق عملية مستقلة بمستخدم ومجلد بيانات خاصّين، ولا يحصل إلا على الصلاحيات المذكورة في بيانه الموقّع والتي وافقت عليها.", "Every app is its own process with its own user and data folder, and gets only the rights its signed manifest names and you allowed.", "Jede App ist ein eigener Prozess mit eigenem Benutzer und Datenordner und bekommt nur die Rechte aus ihrem signierten Manifest, die Sie erlaubt haben.")},
    ], 3)]}),
    ("sec", {"alt": True, "h": L("التطبيقات اليوم", "Apps today", "Apps heute"), "body": [("table",
        [L("التطبيق", "App", "App"), L("الحالة", "Status", "Stand")],
        [[L("الإعدادات، المتجر، الملفات", "Settings, Store, Files", "Einstellungen, Store, Dateien"), L("في النظام ومتوفرة كحزم في المتجر", "In the system and available as store packages", "Im System und als Store-Pakete verfügbar")],
         [L("محرّر النصوص، الطرفية", "Text editor, terminal", "Texteditor, Terminal"), L("في النظام", "In the system", "Im System")],
         [L("الهاتف (مكالمات Ultar)", "Phone (Ultar calls)", "Telefon (Ultar-Anrufe)"), L("مكتمل البناء، مشفّر من طرف إلى طرف", "Built and finished, end-to-end encrypted", "Fertig gebaut, Ende-zu-Ende verschlüsselt")],
         [L("المتصفح", "Browser", "Browser"), L("وضع القراءة اليوم؛ محرّك Servo الكامل قيد التطوير", "Reading mode today; the full Servo engine in development", "Heute Lesemodus; volle Engine Servo in Arbeit")],
         [L("المساعد", "Helper", "Helfer"), L("في النظام، مطفأ حتى تشغّله", "In the system, off until you switch it on", "Im System, aus bis zum Einschalten")],
         [L("App-Builder للمطوّرين", "App-Builder for developers", "App-Builder für Entwickler"), L("في المتجر", "In the store", "Im Store")],
         [L("الصور (مع قراءة النص)، الوسائط، الأقراص، الكاميرا", "Images (with text recognition), Media, Disks, Camera", "Bilder (mit Texterkennung), Medien, Datenträger, Kamera"), L("مبنية؛ تعمل على الجهاز، ولم تُفحص وظائفها هناك بعد", "Built; they start on the device, their functions not yet checked there", "Gebaut; starten am Gerät, ihre Funktionen dort noch nicht geprüft")],
         [L("المكتب: PDF وWord وExcel", "Office: PDF, Word, Excel", "Büro: PDF, Word, Excel"), L("مكتمل", "Finished", "Fertig")]])]}),
    ("sec", {"body": [("btns", [(L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/", "primary"), (L("الأمان", "Security", "Sicherheit"), "/security/", "")])]}),
])

page("security", "products", L("الأمان والخصوصية", "Security and privacy", "Sicherheit und Datenschutz"),
     lead=L("جهازك لا يثق بخادمنا: كل ما يُثبَّت يفحصه الجهاز بنفسه.", "Your device does not trust our server: it checks everything it installs itself.", "Ihr Gerät vertraut unserem Server nicht: Es prüft alles, was es installiert, selbst."),
     blocks=[
    ("sec", {"h": L("سلسلة الثقة من أول أمر", "A chain of trust from the first instruction", "Eine Vertrauenskette ab dem ersten Befehl"),
             "lead": L("كل مرحلة تفحص التالية قبل أن تشغّلها – من البرنامج الثابت حتى التطبيق.", "Each stage checks the next before it runs it – from the firmware to the app.", "Jede Stufe prüft die nächste, bevor sie sie startet – von der Firmware bis zur App."),
             "body": [("svg", "chain", None),
                      ("h3", L("محصَّن في ديسمبر 2026", "Hardened in December 2026", "Gehärtet im Dezember 2026")),
                      ("checks", [
                          L("كود النواة لا يكون أبداً قابلاً للكتابة والتنفيذ معاً (W^X)، ودون NX لا إقلاع {{ci}} {{dev}}", "Kernel code is never writable and executable at once (W^X); without NX there is no start {{ci}} {{dev}}", "Kern-Code ist nie zugleich beschreib- und ausführbar (W^X); ohne NX kein Start {{ci}} {{dev}}"),
                          L("SMEP وSMAP إلزاميان: النواة لا تنفّذ ولا تقرأ ذاكرة البرامج دون قصد؛ ومحاولتان مفتعلتان تُلتقطان {{ci}}", "SMEP and SMAP required: the kernel neither runs nor reads program memory by accident; two provoked attempts are caught {{ci}}", "SMEP und SMAP Pflicht: der Kern führt Programmspeicher weder aus noch liest er ihn versehentlich; zwei provozierte Versuche werden gefangen {{ci}}"),
                          L("عند توقّف النواة تتوقف الأنوية الأخرى، ويُحفظ سجلّ قصير للعطل، ثم يعاد التشغيل {{ci}}", "When the kernel stops, the other cores halt, a short crash record is kept, then the device restarts {{ci}}", "Hält der Kern an, stoppen die anderen Kerne, ein kurzes Absturzprotokoll bleibt, dann startet das Gerät neu {{ci}}"),
                          L("مفتاح جذر ← مفاتيح فرعية بشهادة لكل دور ونطاق نسخ، مع قائمة إلغاء مدمجة {{ci}}", "A root key → sub-keys with a certificate per role and version range, with a built-in revocation list {{ci}}", "Wurzelschlüssel → Unterschlüssel mit Zertifikat je Rolle und Versionsbereich, mit eingebauter Widerrufsliste {{ci}}"),
                          L("حدّ أدنى للنسخة في UEFI وفي عدّاد TPM: النسخة الأقدم الموقّعة تُرفض أيضاً {{ci}}", "A version floor in UEFI and in a TPM counter: an older signed version is refused too {{ci}}", "Versions-Untergrenze in UEFI und im TPM-Zähler: auch eine ältere signierte Fassung wird abgelehnt {{ci}}"),
                      ]),
                      ("note", L("هذا مثبَت في المحاكي؛ وW^X وSMEP/SMAP وNX مفعّلة على الجهاز أيضاً منذ 2026-12-10، أما سلسلة الإقلاع مع Secure Boot فلم تُجرَّب هناك بعد. ما زال مفتوحاً: مفتاح الجذر دون اتصال، ومفاتيح Secure Boot الحقيقية، وعزل التعريفات – [أين نقف](/status/).",
                                 "This is proven in the emulator; W^X, SMEP/SMAP and NX are also active on the device since 2026-12-10, the start chain with Secure Boot not yet there. Still open: the root key offline, the real Secure Boot keys, and isolating drivers – [where we stand](/status/).",
                                 "Das ist im Emulator belegt; W^X, SMEP/SMAP und NX sind seit 10.12.2026 auch am Gerät aktiv, die Startkette mit Secure Boot dort noch nicht. Noch offen: Wurzelschlüssel offline, echte Secure-Boot-Schlüssel und abgeschottete Treiber – [wo wir stehen](/status/)."))]}),
    ("sec", {"alt": True, "h": L("تواقيع في كل مكان", "Signatures everywhere", "Signaturen überall"), "body": [("checks", [
        L("صور النظام وتطبيقات النظام والمتجر موقّعة بمفاتيح منفصلة. يحفظها على خادمنا برنامج توقيع مستقل بمستخدم خاص، لا يوقّع إلا بصمات بصيغة ثابتة، بحدّ لعدد التواقيع، ويسجّل كل توقيع.",
          "System images, system apps and the store are signed with separate keys. On our server they are held by a separate signing program with its own user that signs only digests in a fixed format, with a limit on the number of signatures, and logs every signature.",
          "Systemabbilder, System-Apps und Store sind mit getrennten Schlüsseln signiert. Auf unserem Server verwahrt sie ein eigenes Signierprogramm mit eigenem Benutzer, das nur Prüfsummen in festem Format signiert, die Anzahl begrenzt und jede Signatur protokolliert."),
        L("تحديثات النظام لها مفتاحها الخاص: مفتاح تطبيق لا يستطيع توقيع تحديث للنظام. وتمنع الحماية الرجوع إلى نسخة أقدم.",
          "System updates have their own key: an app key can never sign a system update. Rollback protection stops a return to older versions.",
          "System-Updates haben einen eigenen Schlüssel: ein App-Schlüssel kann nie ein System-Update signieren. Ein Rückfallschutz verhindert ältere Fassungen."),
        L("الجهاز يتحقق من كل توقيع بمفاتيح الثقة المدمجة ويرفض غير الموقّع أو الموقّع بمفتاح ملغى – مهما قال الخادم.",
          "The device checks every signature against the trusted keys built into the system and refuses anything unsigned or signed with a revoked key – whatever the server says.",
          "Das Gerät prüft jede Signatur gegen die eingebauten vertrauenswürdigen Schlüssel und lehnt Unsigniertes oder mit widerrufenem Schlüssel Signiertes ab – egal, was der Server sagt."),
        L("لا يوجد على الخادم أي وصول عن بعد إلى الأجهزة: لا أوامر، لا تحكم، لا تثبيت صامت.",
          "The server has no remote access to devices: no commands, no control, no silent installs.",
          "Der Server hat keinen Fernzugriff auf Geräte: keine Befehle, keine Steuerung, keine stillen Installationen."),
    ])]}),
    ("sec", {"id": "encryption", "h": L("تشفير بياناتك", "Encrypting your data", "Verschlüsselung Ihrer Daten"), "body": [("checks", [
        L("في برنامج التثبيت تختار «عبارة مرور» (12 حرفاً على الأقل): قسم البيانات يُشفَّر بـ LUKS2 ‏(AES-XTS، والمفتاح مشتق بـ Argon2id).", "In the installer you choose “passphrase” (at least 12 characters): the data partition is encrypted with LUKS2 (AES-XTS, key derived with Argon2id).", "Im Installer wählen Sie „Passphrase“ (mindestens 12 Zeichen): die Datenpartition wird mit LUKS2 verschlüsselt (AES-XTS, Schlüssel per Argon2id)."),
        L("عند الإقلاع تفتحه شاشة فتح رسومية، والنواة نفسها تفكّ التشفير. وعند الإطفاء تُمسح المفاتيح من الذاكرة.", "At start a graphical unlock screen opens it, and the kernel itself decrypts. At power-off the keys are wiped from memory.", "Beim Start öffnet ein grafischer Entsperr-Bildschirm die Platte, der Kern selbst entschlüsselt. Beim Ausschalten werden die Schlüssel aus dem Speicher gelöscht."),
        L("النظام نفسه في نسختين A/B منفصلتين عن بياناتك؛ والتحديثات لا تلمس البيانات.", "The system itself lives in two A/B copies separate from your data; updates never touch the data.", "Das System selbst liegt in zwei A/B-Kopien getrennt von Ihren Daten; Updates berühren die Daten nie."),
        L("قيد التطوير: يأتي مع الإصدارات القادمة. الفتح بشريحة الجهاز (TPM) لم يتوفر بعد.", "In development: it comes with the next releases. Unlocking with the device chip (TPM) is not available yet.", "In Entwicklung: kommt mit den nächsten Ausgaben. Entsperren mit dem Gerätechip (TPM) gibt es noch nicht."),
    ])]}),
    ("sec", {"alt": True, "h": L("مكالمات لا يعرف عنها الخادم شيئاً", "Calls the server knows nothing about", "Anrufe, von denen der Server nichts weiß"), "body": [("checks", [
        L("المفاتيح والصوت والصورة بين الجهازين فقط (X25519 وChaCha20-Poly1305)، موقّعة بمفتاح الجهاز.", "Keys, voice and picture stay between the two devices (X25519, ChaCha20-Poly1305), signed with the device key.", "Schlüssel, Stimme und Bild bleiben zwischen den beiden Geräten (X25519, ChaCha20-Poly1305), signiert mit dem Geräteschlüssel."),
        L("يرى الطرفان رقم أمان واحداً من 60 خانة للمقارنة، وتحذيراً إذا تغيّر المفتاح.", "Both sides see one 60-digit safety number to compare, and a warning if a key changes.", "Beide sehen dieselbe 60-stellige Sicherheitsnummer zum Vergleichen und eine Warnung, wenn sich ein Schlüssel ändert."),
        L("الخادم يوصل الطرفين فقط: لا يحفظ ولا يسجّل شيئاً عن المكالمة، ويمكن للطرفين إخفاء عنوانيهما عبر المرحِّل.", "The server only connects the two: it neither keeps nor logs anything about the call, and both sides can hide their addresses behind the relay.", "Der Server verbindet nur: Er speichert und protokolliert nichts über den Anruf, und beide Seiten können ihre Adressen hinter dem Relais verbergen."),
    ])]}),
    ("sec", {"h": L("على جهازك", "On your device", "Auf Ihrem Gerät"), "body": [("checks", [
        L("الخلايا: كل تطبيق عملية بمستخدم خاص ومساحات أسماء خاصة وحدود ذاكرة، والنواة تفرض الصلاحيات.", "Cells: every app is a process with its own user, its own namespaces and memory limits, and the kernel enforces the rights.", "Zellen: jede App ist ein Prozess mit eigenem Benutzer, eigenen Namensräumen und Speichergrenzen, der Kern setzt die Rechte durch."),
        L("حماية IOMMU ‏(VT-d): مفعّلة على الجهاز بوحدتيها؛ والحماية لكل جهاز على حدة ما زالت قيد التوسيع.", "IOMMU protection (VT-d): switched on on the device with both units; protection per single device is still being extended.", "IOMMU-Schutz (VT-d): am Gerät mit beiden Einheiten eingeschaltet; der Schutz je einzelnem Gerät wird noch ausgebaut."),
        L("زِيد تحصين النظام بعد مراجعة أمنية أجريناها بتاريخ 2026-12-05؛ وخدمات النظام تعمل بمستخدم خاص بكل منها، عدا استثناءات قليلة مبرَّرة – وتم التحقق من ذلك على الجهاز.", "Hardened further after our own security review of 2026-12-05; system services run under a user of their own, apart from a few justified exceptions – checked on the device.", "Nach einer eigenen Sicherheitsprüfung vom 05.12.2026 weiter gehärtet; Systemdienste laufen mit eigenem Benutzer, bis auf wenige begründete Ausnahmen – am Gerät nachgeprüft."),
        L("سجلّ النظام محمي بسلسلة تجزئة، وكلمات المرور تُحفظ بـ Argon2id فقط.", "The system log is protected by a hash chain, and passwords are kept only as Argon2id hashes.", "Das Systemprotokoll ist durch eine Hash-Kette geschützt, Kennwörter liegen nur als Argon2id-Hash vor."),
        L("كل تطبيق وكل خدمة بأقل الصلاحيات، والحوارات المهمة يصدرها النظام وتظهر بعلامة واضحة.", "Every app and every service with the fewest rights; important dialogs come from the system and are clearly marked.", "Jede App und jeder Dienst mit den wenigsten Rechten; wichtige Dialoge kommen vom System und sind deutlich gekennzeichnet."),
        L("التشخيص والموقع مطفآن من البداية.", "Diagnostics and location are off from the start.", "Diagnose und Standort sind von Anfang an aus."),
    ])]}),
    ("sec", {"alt": True, "h": L("تحقّق بنفسك", "Check it yourself", "Selbst prüfen"),
             "lead": L("كل ملف للتنزيل يأتي مع بصمة SHA-256 وتوقيع Ed25519. [هكذا تتحقق](/install/verify/).", "Every download comes with a SHA-256 fingerprint and an Ed25519 signature. [This is how you check](/install/verify/).", "Jeder Download kommt mit SHA-256-Fingerabdruck und Ed25519-Signatur. [So prüfen Sie](/install/verify/)."),
             "body": [("table", [L("المفتاح", "Key", "Schlüssel"), L("معرّف المفتاح", "Key id", "Schlüssel-ID")], [
                 [L("صور النظام (الإصدارات)", "System images (releases)", "Systemabbilder (Ausgaben)"), "`66a1912229841a19`"],
                 [L("تطبيقات النظام", "System apps", "System-Apps"), "`54d9f4ea441a5da2`"],
                 [L("المتجر", "Store", "Store"), "`68b4f13ebe621352`"]])]}),
    ("sec", {"id": "report", "h": L("الإبلاغ عن ثغرة أمنية", "Report a security issue", "Sicherheitslücke melden"),
             "lead": L("وجدت ثغرة؟ اكتب إلى [info@code-craft.tech](mailto:info@code-craft.tech) وضع في الموضوع «Security». صف الخطوات والإصدار والجهاز. لا تنشر التفاصيل قبل أن نصلحها.",
                       "Found a weakness? Write to [info@code-craft.tech](mailto:info@code-craft.tech) with “Security” in the subject. Describe the steps, the release and the device. Please do not publish details before we have fixed it.",
                       "Eine Lücke gefunden? Schreiben Sie an [info@code-craft.tech](mailto:info@code-craft.tech) mit „Security“ im Betreff. Beschreiben Sie Schritte, Ausgabe und Gerät. Bitte keine Einzelheiten veröffentlichen, bevor wir sie behoben haben.")}),
])

page("hardware", "products", L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"),
     lead=L("على أي أجهزة يعمل Ultar OS اليوم – بصدق.", "Which devices Ultar OS runs on today – honestly.", "Auf welchen Geräten Ultar OS heute läuft – ehrlich."),
     blocks=[
    ("sec", {"body": [("table", [L("الجهاز", "Device", "Gerät"), L("الحالة", "Status", "Stand"), L("ملاحظة", "Note", "Hinweis")], [
        [L("آلة افتراضية: QEMU وVMware ‏(x86_64، UEFI)", "Virtual machine: QEMU and VMware (x86_64, UEFI)", "Virtuelle Maschine: QEMU und VMware (x86_64, UEFI)"), L("✓ يعمل", "✓ Works", "✓ Läuft"),
         L("الطريقة الموصى بها للتجربة. الإقلاع وسطح المكتب والتثبيت مختبَرة آلياً.", "The recommended way to try it. Start, desktop and installation are tested automatically.", "Der empfohlene Weg zum Ausprobieren. Start, Desktop und Installation automatisch geprüft.")],
        ["Beelink GTi15 Ultra (Intel Core Ultra 9 285H)", L("◐ يقلع مباشرة", "◐ Starts directly", "◐ Startet direkt"),
         L("يقلع مباشرة على الجهاز (16 نواة): النواة جاهزة بعد 2.4–2.8 ثانية مع حماية DMA ‏(VT-d) وإعادة توجيه المقاطعات لكل جهاز، وتبقى في وضع الخمول ساكنة 99.6% من الوقت (بالقياس على الجهاز، 2026-12-10). تعمل أقراص NVMe بالمقاطعات (MSI-X) وملفات حتى 2000 ميغابايت وUSB والصوت (ومنه بطاقات صوت USB) ومراقب العتاد؛ والشبكة تعمل عبر بطاقة 10 غيغابت (E610) متصلة على الجهاز بـ10 غيغابت/ث. يُتعرَّف على قارئ SD ولم يُختبر ببطاقة بعد. تعريف Intel الرسومي الخاص بنا يشغّل الشاشة (1920×1080، أنماط حتى 165 هرتز)، ونواة رسوميات Intel ‏(GuC) تعمل؛ أما HDMI والشاشة الثانية والتوصيل أثناء التشغيل فمبنية ولم تُختبر على الجهاز بعد. يعمل منفذ USB والكاميرا في محطة توصيل USB-C. ‏Wi-Fi ‏(BE200): يبحث عن الشبكات في نطاقي 2.4 و5 غيغاهرتز، وينضم بـWPA2 ويحصل على عنوان عبر DHCP؛ لكن البيانات لا تمرّ عبر Wi-Fi بعد. البلوتوث: البرنامج الثابت محمَّل، ونجح اقتران واحد، ولوحة المفاتيح والفأرة لم تُثبتا بعد. يُتعرَّف على المعالج العصبي، ولا يُحسَب عليه بعد.",
           "Starts directly on the device (16 cores): the kernel is ready after 2.4–2.8 seconds with DMA protection (VT-d) and interrupt remapping for every device and, when idle, rests 99.6 % of the time (measured on the device, 2026-12-10). NVMe disks with interrupts (MSI-X), files up to 2000 MiB, USB, sound (also USB sound cards) and the hardware watchdog work; the network runs over the 10-gigabit card (E610), connected at 10 Gbit/s on the device. The SD reader is recognised, not yet tested with a card. Our own Intel graphics driver drives the screen (1920×1080, modes up to 165 Hz), and the Intel graphics core (GuC) runs; HDMI, a second screen and plugging in while running are built, not yet tested on the device. The USB hub and camera of a USB-C dock work. Wi-Fi (BE200): searches for networks in the 2.4 and 5 GHz bands, signs in with WPA2 and gets an address via DHCP; data does not flow over Wi-Fi yet. Bluetooth: firmware loaded, one pairing succeeded, keyboard and mouse not yet shown. The NPU is recognised; computing on it does not work yet.",
           "Startet direkt auf dem Gerät (16 Kerne): der Kern ist nach 2,4–2,8 Sekunden bereit, mit DMA-Schutz (VT-d) und Unterbrechungs-Umleitung für jedes Gerät, und ruht im Leerlauf 99,6 % der Zeit (am Gerät gemessen, 10.12.2026). NVMe-Platten mit Unterbrechungen (MSI-X), Dateien bis 2000 MiB, USB, Ton (auch USB-Tonkarten) und Hardware-Wachhund arbeiten; das Netz läuft über die 10-Gigabit-Karte (E610), am Gerät mit 10 Gbit/s verbunden. Der SD-Leser wird erkannt, mit Karte noch nicht geprüft. Unser eigener Intel-Grafiktreiber betreibt den Bildschirm (1920×1080, Modi bis 165 Hz), und der Intel-Grafikkern (GuC) läuft; HDMI, zweiter Bildschirm und Einstecken im Betrieb sind gebaut, am Gerät noch nicht geprüft. USB-Hub und Kamera eines USB-C-Docks arbeiten. WLAN (BE200): sucht Netze im 2,4- und 5-GHz-Band, meldet sich mit WPA2 an und bekommt per DHCP eine Adresse; Daten fließen über WLAN noch nicht. Bluetooth: Firmware geladen, eine Kopplung gelungen, Tastatur und Maus noch nicht belegt. Die NPU wird erkannt, gerechnet wird darauf noch nicht.")],
        ["Lenovo ThinkPad P1", L("○ مخطَّط", "○ Planned", "○ Geplant"), L("جهاز اختبار؛ لم يُختبر بعد.", "Test device; not tested yet.", "Testgerät; noch nicht geprüft.")],
        ["Samsung Galaxy A30 (SM-A305F)", L("◐ تجريبي", "◐ Experimental", "◐ Experimentell"),
         L("حزمة الهاتف على نواة Samsung؛ لم تُجرَّب بعد على الهاتف.", "Phone package on Samsung's kernel; not yet started on the phone.", "Handy-Paket auf Samsungs Kernel; noch nicht auf dem Handy gestartet.")],
        [L("كاميرات USB ‏(UVC، MJPEG)", "USB cameras (UVC, MJPEG)", "USB-Kameras (UVC, MJPEG)"), L("✓ يعمل", "✓ Works", "✓ Läuft"),
         L("للمكالمات بالصورة؛ مختبَرة بكاميرا Logitech C920.", "For video calls; tested with a Logitech C920.", "Für Videoanrufe; geprüft mit einer Logitech C920.")],
        [L("لوحة مفاتيح وفأرة USB", "USB keyboard and mouse", "USB-Tastatur und -Maus"), L("✓ يعمل", "✓ Works", "✓ Läuft"), L("مع التوصيل والفصل أثناء العمل.", "Including plugging in and out while running.", "Mit Ein- und Ausstecken im Betrieb.")],
        [L("شبكة عبر USB-C ‏(RNDIS، CDC-ECM)", "Network over USB-C (RNDIS, CDC-ECM)", "Netz über USB-C (RNDIS, CDC-ECM)"), L("◐ جديد", "◐ New", "◐ Neu"), L("مثلاً مشاركة الإنترنت من هاتف؛ RNDIS مختبَر في المحاكي، وCDC-ECM مبني ولم يُختبر بعد.", "For example tethering from a phone; RNDIS tested in the emulator, CDC-ECM built and not yet tested.", "Etwa Tethering vom Handy; RNDIS im Emulator geprüft, CDC-ECM gebaut und noch nicht geprüft.")],
    ])]}),
    ("sec", {"alt": True, "h": L("كل جهاز وتعريفه", "Every device and its driver", "Jedes Gerät und sein Treiber"),
             "lead": L("في الإعدادات ← التعريفات والعتاد ترى أي تعريف يخدم كل جهاز، وأين ينقص تعريف – بصدق، دون إخفاء.",
                       "In Settings → Drivers and hardware you see which driver serves each device, and where one is missing – honestly, nothing hidden.",
                       "In Einstellungen → Treiber und Hardware sehen Sie, welcher Treiber jedes Gerät bedient und wo einer fehlt – ehrlich, nichts versteckt."),
             "body": [("one", "drivers-set", L("صورة اختبار للواجهة مع أجهزة أمثلة", "Test image of the interface with example devices", "Testbild der Oberfläche mit Beispielgeräten"))]}),
    ("sec", {"h": L("المتطلبات", "Requirements", "Voraussetzungen"), "body": [("checks", [
        L("حاسوب x86_64 بنظام UEFI، مع إيقاف Secure Boot (المحمّل غير موقّع له بعد)", "An x86_64 computer with UEFI, Secure Boot turned off (the loader is not signed for it yet)", "Ein x86_64-Rechner mit UEFI, Secure Boot aus (der Lader ist dafür noch nicht signiert)"),
        L("ذاكرة USB بسعة 8 GB على الأقل للتثبيت", "A USB stick with at least 8 GB for the installation", "Ein USB-Stick mit mindestens 8 GB für die Installation"),
        L("قرص فارغ أو جهاز اختبار – أو مساحة حرة بجانب نظام موجود", "An empty disk or a test device – or free space beside an existing system", "Eine leere Platte oder ein Testgerät – oder freier Platz neben einem vorhandenen System"),
    ], "dot"), ("p", L("هل جرّبت Ultar OS على جهاز آخر؟ أخبرنا بالنتيجة على [info@code-craft.tech](mailto:info@code-craft.tech).", "Tried Ultar OS on another device? Tell us how it went at [info@code-craft.tech](mailto:info@code-craft.tech).", "Ultar OS auf einem anderen Gerät ausprobiert? Schreiben Sie uns das Ergebnis an [info@code-craft.tech](mailto:info@code-craft.tech)."))]}),
])

page("developers", "products", L("للمطوّرين", "For developers", "Für Entwickler"),
     lead=L("ابنِ تطبيقات لـ Ultar OS وانشرها موقّعة في المتجر.", "Build apps for Ultar OS and publish them signed in the store.", "Apps für Ultar OS bauen und signiert im Store veröffentlichen."),
     blocks=[
    ("sec", {"h": L("كيف يُبنى تطبيق", "How an app is built", "Wie eine App aufgebaut ist"), "body": [("cards", [
        {"h": L("الواجهة تطبيق، والقواعد خدمة", "Interface = app, rules = service", "Oberfläche = App, Regeln = Dienst"), "p": L("التطبيق يعرض ويستقبل الإدخال؛ كل ما يخص العتاد والشبكة والحسابات تفعله خدمات النظام عبر ناقل النظام.", "The app shows and takes input; everything about hardware, network and accounts is done by system services over the system bus.", "Die App zeigt an und nimmt Eingaben an; alles zu Hardware, Netz und Konten erledigen Systemdienste über den Systembus.")},
        {"h": L("بيان موقّع", "A signed manifest", "Ein signiertes Manifest"), "p": L("ملف `ultar-app.toml` يذكر كل صلاحية مع سببها؛ لا يحصل التطبيق على أكثر منها.", "The file `ultar-app.toml` names every right with its reason; the app never gets more.", "Die Datei `ultar-app.toml` nennt jedes Recht mit Begründung; mehr bekommt die App nie.")},
        {"h": L("حزمة ‎.uap", "A .uap package", "Ein .uap-Paket"), "p": L("حزمة موقّعة بمفتاح الناشر؛ النظام يرفض أي حزمة غير موقّعة أو معدّلة.", "A package signed with the publisher's key; the system refuses any unsigned or changed package.", "Ein mit dem Herausgeber-Schlüssel signiertes Paket; das System lehnt unsignierte oder veränderte Pakete ab.")},
        {"h": L("العربية أولاً", "Arabic first", "Arabisch zuerst"), "p": L("كل النصوص في ملفات الترجمة (ar وen وde)، والعربية هي المرجع، وكل تخطيط يفكّر في البداية والنهاية لا في اليمين واليسار.", "All texts in translation files (ar, en, de), Arabic is the reference, and every layout thinks in start and end, not left and right.", "Alle Texte in Übersetzungsdateien (ar, en, de), Arabisch ist die Referenz, jedes Layout denkt in Anfang und Ende statt links und rechts.")},
    ], 4)]}),
    ("sec", {"alt": True, "h": L("أدوات", "Tools", "Werkzeuge"), "body": [("cards", [
        {"h": "App-Builder", "p": L("تطبيق في المتجر: يفحص تطبيقك ويحزمه ويتحقق منه قبل التثبيت، ويعرض كل مشكلة.", "An app in the store: it checks, packages and verifies your app before it is installed, and lists every issue.", "Eine App im Store: prüft, verpackt und verifiziert Ihre App vor der Installation und zeigt jedes Problem.")},
        {"h": L("SSH إلى الجهاز", "SSH to the device", "SSH zum Gerät"), "p": L("الإعدادات ← النظام ← خيارات المطوّرين: ادخل إلى جهازك بمفتاحك عبر المنفذ 2222 (قيد التطوير).", "Settings → System → Developer options: reach your device with your key on port 2222 (in development).", "Einstellungen → System → Entwickleroptionen: mit Ihrem Schlüssel über Port 2222 aufs Gerät (in Arbeit).")},
        {"h": L("مفتاح ناشر", "A publisher key", "Ein Herausgeber-Schlüssel"), "p": L("لنشر تطبيقك في متجر Ultar، اكتب إلينا على [info@code-craft.tech](mailto:info@code-craft.tech).", "To publish your app in the Ultar Store, write to [info@code-craft.tech](mailto:info@code-craft.tech).", "Um Ihre App im Ultar Store zu veröffentlichen, schreiben Sie an [info@code-craft.tech](mailto:info@code-craft.tech).")},
    ], 3)]}),
])

page("account", "support", L("حساب Ultar", "Ultar account", "Ultar-Konto"),
     lead=L("حساب Ultar اختياري: الجهاز يعمل كاملاً بدونه.", "The Ultar account is optional: the device works fully without it.", "Das Ultar-Konto ist freiwillig: Das Gerät funktioniert auch ohne vollständig."),
     blocks=[
    ("sec", {"h": L("ما الذي يقدّمه الحساب", "What the account gives you", "Was das Konto bringt"), "body": [("cards", [
        {"h": L("رقم Ultar", "Ultar number", "Ultar-Nummer"), "p": L("رقم بصيغة `UOS-XXXX-XXXX` لمكالمات صوت وصورة مشفّرة من طرف إلى طرف – المكالمات مكتملة البناء.", "A number like `UOS-XXXX-XXXX` for end-to-end encrypted voice and video calls – the calls are built and finished.", "Eine Nummer wie `UOS-XXXX-XXXX` für Ende-zu-Ende verschlüsselte Sprach- und Videoanrufe – die Anrufe sind fertig gebaut.")},
        {"h": L("المجموعة عبر الإنترنت", "Mesh over the internet", "Verbund über das Internet"), "p": L("أجهزتك تجد بعضها حتى في شبكات مختلفة، عبر مرحِّل خادمنا.", "Your devices find each other even in different networks, through our server's relay.", "Ihre Geräte finden sich auch in verschiedenen Netzen, über das Relais unseres Servers.")},
        {"h": L("أجهزتك", "Your devices", "Ihre Geräte"), "p": L("لكل جهاز مفتاحه الخاص؛ الجهاز الجديد يحتاج إلى موافقتك، والاسترداد يأتي بمهلة انتظار وتحذير على كل أجهزتك.", "Every device has its own key; a new device needs your approval, and recovery comes with a waiting time and a warning on all your devices.", "Jedes Gerät hat einen eigenen Schlüssel; ein neues Gerät braucht Ihre Freigabe, und eine Wiederherstellung kommt mit Wartezeit und Warnung auf allen Geräten.")},
    ], 3), ("note", L("المتجر وتحديثات النظام لا تحتاج إلى حساب.", "The store and system updates need no account.", "Store und System-Updates brauchen kein Konto."))]}),
    ("sec", {"alt": True, "h": L("كيف تنشئ حساباً", "How to create an account", "So legen Sie ein Konto an"), "body": [("steps", [
        {"h": L("افتح الإعدادات", "Open Settings", "Einstellungen öffnen"), "p": L("الإعدادات ← الحسابات ← حساب Ultar.", "Settings → Accounts → Ultar account.", "Einstellungen → Konten → Ultar-Konto.")},
        {"h": L("سجّل الدخول بحساب عملاء KM – قيد التحضير", "Sign in with the KM customer account – in preparation", "Mit dem KM-Kundenkonto anmelden – in Vorbereitung"), "p": L("يعرض الجهاز رمزاً ورمز QR، وتؤكّد الجهاز من حساب العملاء لدى KM Code Craft؛ ولا تُكتب كلمة المرور على الجهاز أبداً. يُنشأ مفتاح الجهاز على جهازك ولا يغادره.", "The device shows a code and a QR code, and you confirm the device in your customer account at KM Code Craft; the password is never typed on the device. The device key is made on your device and never leaves it.", "Das Gerät zeigt einen Code und einen QR-Code, und Sie bestätigen das Gerät in Ihrem Kundenkonto bei KM Code Craft; das Kennwort wird nie am Gerät eingetippt. Der Geräteschlüssel entsteht auf Ihrem Gerät und verlässt es nie.")},
        {"h": L("فعّل ما تريده", "Switch on what you want", "Einschalten, was Sie wollen"), "p": L("استقبال مكالمات Ultar والمجموعة عبر الإنترنت – لكل خدمة مفتاح منفصل، واستقبال المكالمات مطفأ من البداية.", "Receiving Ultar calls and the mesh over the internet – each service has its own switch, and receiving calls is off from the start.", "Ultar-Anrufe annehmen und Verbund über das Internet – jeder Dienst hat einen eigenen Schalter, Anrufe annehmen ist anfangs aus.")},
    ]), ("note", L("حساب Ultar ينتقل إلى حساب العملاء لدى KM Code Craft: الخادم وبوابة العملاء جاهزان، وتسجيل الدخول الجديد على الجهاز يصل مع أحد تحديثات النظام القادمة. إدارة الحساب والأجهزة اليوم من إعدادات الجهاز؛ وعرض أجهزتك في بوابة العملاء جاهز للمرحلة التالية.", "The Ultar account is moving to the customer account at KM Code Craft: the server and the customer portal are prepared, and the new sign-in on the device arrives with one of the next system updates. Today you manage the account and devices in the device's Settings; an overview of your devices in the customer portal is prepared.", "Das Ultar-Konto wird auf das Kundenkonto bei KM Code Craft umgestellt: Server und Kundenportal sind vorbereitet, die neue Anmeldung am Gerät kommt mit einer der nächsten Systemaktualisierungen. Konto und Geräte verwalten Sie heute in den Einstellungen des Geräts; eine Geräteübersicht im Kundenportal ist vorbereitet."))]}),
])

# ---- get Ultar
page("download", "download", L("تنزيل Ultar OS", "Get Ultar OS", "Ultar OS holen"),
     lead=L("اختر الإصدار المناسب لجهازك. كل ملف موقّع ومعه بصمته.", "Choose the edition for your device. Every file is signed and comes with its fingerprint.", "Wählen Sie die Ausgabe für Ihr Gerät. Jede Datei ist signiert und kommt mit Fingerabdruck."),
     blocks=[
    ("sec", {"body": [("cards", [
        {"k": "Desktop", "h": L("للحاسوب المكتبي والمحمول", "For desktop and laptop", "Für PC und Laptop"), "p": L("صورة تثبيت USB لحواسيب x86_64 بنظام UEFI.", "USB installer image for x86_64 UEFI computers.", "USB-Installationsabbild für x86_64-UEFI-Rechner."), "href": "/download/desktop/", "more": L("تنزيل Desktop", "Download Desktop", "Desktop herunterladen")},
        {"k": "Server", "h": L("للخادم", "For servers", "Für Server"), "p": L("الصورة نفسها – اختر «خادم» أثناء التثبيت.", "The same image – choose “server” during installation.", "Dasselbe Abbild – bei der Installation „Server“ wählen."), "href": "/download/server/", "more": L("تنزيل Server", "Download Server", "Server herunterladen")},
        {"k": L("الهاتف", "Phone", "Handy"), "h": L("للهاتف – تجريبي", "For phones – experimental", "Fürs Handy – experimentell"), "p": L("صورة USB لأجهزة x86_64 وحزمة Galaxy A30.", "USB image for x86_64 devices and a Galaxy A30 package.", "USB-Abbild für x86_64-Geräte und ein Galaxy-A30-Paket."), "href": "/download/phone/", "more": L("تنزيل إصدار الهاتف", "Download phone release", "Handy-Ausgabe herunterladen")},
        {"k": L("آلة افتراضية", "Virtual machine", "Virtuelle Maschine"), "h": L("للتجربة بأمان", "To try it safely", "Gefahrlos ausprobieren"), "p": L("شغّل Ultar OS في QEMU أو VMware دون لمس قرصك.", "Run Ultar OS in QEMU or VMware without touching your disk.", "Ultar OS in QEMU oder VMware starten, ohne Ihre Platte anzufassen."), "href": "/download/vm/", "more": L("التجربة في آلة افتراضية", "Try in a virtual machine", "In einer VM ausprobieren")},
    ], 4)]}),
    ("sec", {"alt": True, "h": L("أحدث الإصدارات", "Newest releases", "Neueste Ausgaben"), "body": [("rel", "latest"), ("note", BETA_NOTE)]}),
    ("sec", {"h": L("بعد التنزيل", "After the download", "Nach dem Download"), "body": [("cards", [
        {"h": L("تحقّق من الملف", "Verify the file", "Datei prüfen"), "p": L("بصمة SHA-256 وتوقيع Ed25519.", "SHA-256 fingerprint and Ed25519 signature.", "SHA-256-Fingerabdruck und Ed25519-Signatur."), "href": "/install/verify/"},
        {"h": L("ثبّت النظام", "Install the system", "System installieren"), "p": L("خطوة بخطوة عبر ذاكرة USB.", "Step by step from a USB stick.", "Schritt für Schritt vom USB-Stick."), "href": "/install/desktop/"},
        {"h": L("حدّثه لاحقاً", "Update it later", "Später aktualisieren"), "p": L("من الإعدادات، بنسختين A/B.", "From Settings, on two A/B copies.", "Aus den Einstellungen, auf zwei A/B-Kopien."), "href": "/update/"},
    ], 3)]}),
])

page("download/desktop", "download", L("تنزيل Ultar Desktop", "Download Ultar Desktop", "Ultar Desktop herunterladen"),
     lead=L("صورة تثبيت USB لحواسيب x86_64 بنظام UEFI.", "USB installer image for x86_64 computers with UEFI.", "USB-Installationsabbild für x86_64-Rechner mit UEFI."),
     blocks=[
    ("sec", {"body": [("rel", "desktop"), ("note", BETA_NOTE)]}),
    ("sec", {"alt": True, "h": L("تحتاج إلى", "You need", "Sie brauchen"), "body": [("checks", [
        L("حاسوب x86_64 بنظام UEFI وSecure Boot مطفأ", "An x86_64 computer with UEFI and Secure Boot off", "Einen x86_64-Rechner mit UEFI und Secure Boot aus"),
        L("ذاكرة USB بسعة 8 GB على الأقل (سيُمسح كل ما عليها)", "A USB stick with at least 8 GB (everything on it is erased)", "Einen USB-Stick mit mindestens 8 GB (alles darauf wird gelöscht)"),
        L("قرص فارغ أو جهاز اختبار", "An empty disk or a test device", "Eine leere Platte oder ein Testgerät"),
    ], "dot"), ("btns", [(L("دليل التثبيت", "Installation guide", "Installationsanleitung"), "/install/desktop/", "primary"), (L("تحقّق من التنزيل", "Verify the download", "Download prüfen"), "/install/verify/", ""), (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", "")])]}),
])

page("download/server", "download", L("تنزيل Ultar Server", "Download Ultar Server", "Ultar Server herunterladen"),
     lead=L("صورة التثبيت نفسها – اختر «خادم» في الخطوة 6.", "The same installer image – choose “server” in step 6.", "Dasselbe Installationsabbild – in Schritt 6 „Server“ wählen."),
     blocks=[
    ("sec", {"body": [("rel", "server"), ("note", BETA_NOTE)]}),
    ("sec", {"alt": True, "h": L("التثبيت كخادم", "Installing as a server", "Als Server installieren"), "body": [("steps", [
        {"h": L("اكتب الصورة على ذاكرة USB وأقلع منها", "Write the image to a USB stick and start from it", "Abbild auf einen USB-Stick schreiben und davon starten"), "p": L("كما في [دليل التثبيت](/install/desktop/).", "As in the [installation guide](/install/desktop/).", "Wie in der [Installationsanleitung](/install/desktop/).")},
        {"h": L("اختر «خادم» في «نوع التثبيت»", "Choose “server” in “Kind of installation”", "In „Art der Installation“ „Server“ wählen"), "p": L("الخطوة 6 من 16.", "Step 6 of 16.", "Schritt 6 von 16.")},
        {"h": L("أضف مفتاح SSH", "Add an SSH key", "SSH-Schlüssel eintragen"), "p": L("بعد الإقلاع الأول، عبر إدارة الويب؛ ثم ادخل بالمفتاح عبر المنفذ 2222.", "After the first start, through the web console; then connect with the key on port 2222.", "Nach dem ersten Start über die Web-Verwaltung; dann mit dem Schlüssel über Port 2222 verbinden.")},
    ]), ("btns", [("Ultar Server", "/server/", "")])]}),
])

page("download/phone", "download", L("تنزيل إصدار الهاتف", "Download the phone release", "Handy-Ausgabe herunterladen"),
     lead=L("إصدار تجريبي لمن يريد التجربة على جهاز اختبار.", "An experimental release for anyone who wants to try it on a test device.", "Eine experimentelle Ausgabe zum Ausprobieren auf einem Testgerät."),
     blocks=[
    ("sec", {"body": [("rel", "phone"),
        ("note", L("حزمة Galaxy A30 لم تُجرَّب بعد على هاتف حقيقي. اكتبها فقط على هاتف اختبار وبعد نسخة احتياطية كاملة.", "The Galaxy A30 package has not been started on a real phone yet. Write it only to a test phone and after a full backup.", "Das Galaxy-A30-Paket lief noch auf keinem echten Handy. Nur auf ein Testhandy und nach einer Vollsicherung schreiben."))]}),
    ("sec", {"alt": True, "body": [("btns", [(L("دليل الهاتف", "Phone guide", "Anleitung Handy"), "/install/phone/", "primary"), (L("Ultar للهاتف", "Ultar Phone", "Ultar Handy"), "/phone/", "")])]}),
])

page("download/vm", "download", L("Ultar OS في آلة افتراضية", "Ultar OS in a virtual machine", "Ultar OS in einer virtuellen Maschine"),
     lead=L("أسهل طريقة وأكثرها أماناً للتجربة: لا شيء يتغيّر على قرصك.", "The easiest and safest way to try it: nothing changes on your disk.", "Der einfachste und sicherste Weg zum Ausprobieren: Auf Ihrer Platte ändert sich nichts."),
     blocks=[
    ("sec", {"body": [("rel", "vm"),
        ("p", L("إن لم يظهر هنا ملف خاص بـ VMware، فاستخدم صورة التثبيت العادية – [الدليل](/install/vm/) يشرح الطريقتين.", "If no VMware file is shown here, use the normal installer image – the [guide](/install/vm/) explains both ways.", "Steht hier keine eigene VMware-Datei, nehmen Sie das normale Installationsabbild – die [Anleitung](/install/vm/) erklärt beide Wege."))]}),
    ("sec", {"alt": True, "body": [("btns", [(L("دليل الآلة الافتراضية", "Virtual machine guide", "Anleitung VM"), "/install/vm/", "primary"), (L("صورة التثبيت", "Installer image", "Installationsabbild"), "/download/desktop/", "")])]}),
])

page("releases", "download", L("الإصدارات والحالة", "Releases and status", "Ausgaben und Stand"),
     lead=L("كل إصدار مع ملاحظاته وملفاته وتواقيعه، والحالة الصادقة للنظام.", "Every release with its notes, files and signatures, and the honest status of the system.", "Jede Ausgabe mit Hinweisen, Dateien und Signaturen, dazu der ehrliche Stand des Systems."),
     blocks=[
    ("sec", {"h": L("الحالة اليوم", "Status today", "Stand heute"), "body": [("status", STATUS_NOW)]}),
    ("sec", {"alt": True, "h": L("قنوات الإصدار", "Release channels", "Ausgabekanäle"), "body": [("table", [L("القناة", "Channel", "Kanal"), L("المعنى", "Meaning", "Bedeutung")], [
        ["stable", L("قناة التحديثات عبر الشبكة للأجهزة المثبّتة.", "The channel for network updates of installed devices.", "Kanal der Netz-Updates für installierte Geräte.")],
        ["beta", L("صورة التثبيت الحالية للحاسوب – للتجربة.", "The current installer image for computers – for testing.", "Das aktuelle Installationsabbild für Rechner – zum Testen.")],
        ["experimental", L("إصدارات مبكّرة مثل إصدار الهاتف – لأجهزة الاختبار فقط.", "Early releases such as the phone release – for test devices only.", "Frühe Ausgaben wie die Handy-Ausgabe – nur für Testgeräte.")]]),
        ("p", L("رقم الإصدار بصيغة `major.minor.patch`؛ لكل إصدار رقم أعلى، والجهاز لا يقبل نسخة أقدم من التي عليه.", "Versions are `major.minor.patch`; every release has a higher number, and a device never accepts an older version than it runs.", "Versionen haben die Form `major.minor.patch`; jede Ausgabe hat eine höhere Nummer, und ein Gerät nimmt nie eine ältere Fassung an."))]}),
    ("sec", {"h": L("كل الإصدارات", "All releases", "Alle Ausgaben"), "body": [("rel", "all")]}),
])

# ---- guides
page("install", "install", L("الأدلّة", "Guides", "Anleitungen"),
     lead=L("من التنزيل حتى التحديث – خطوة بخطوة.", "From download to update – step by step.", "Vom Download bis zum Update – Schritt für Schritt."),
     blocks=[
    ("sec", {"body": [("cards", [
        {"h": L("التثبيت على حاسوب", "Install on a computer", "Auf einem Rechner installieren"), "p": L("Desktop أو Server عبر ذاكرة USB – الخطوات الست عشرة كلها.", "Desktop or server from a USB stick – all sixteen steps.", "Desktop oder Server vom USB-Stick – alle sechzehn Schritte."), "href": "/install/desktop/"},
        {"h": L("في آلة افتراضية", "In a virtual machine", "In einer virtuellen Maschine"), "p": L("QEMU وVMware – للتجربة دون خطر.", "QEMU and VMware – to try without risk.", "QEMU und VMware – ohne Risiko ausprobieren."), "href": "/install/vm/"},
        {"h": L("على الهاتف", "On a phone", "Auf dem Handy"), "p": L("Samsung Galaxy A30 وأجهزة x86_64 – تجريبي.", "Samsung Galaxy A30 and x86_64 devices – experimental.", "Samsung Galaxy A30 und x86_64-Geräte – experimentell."), "href": "/install/phone/"},
        {"h": L("التحقق من التنزيل", "Verify a download", "Download prüfen"), "p": L("بصمة SHA-256 وتوقيع Ed25519.", "SHA-256 fingerprint and Ed25519 signature.", "SHA-256-Fingerabdruck und Ed25519-Signatur."), "href": "/install/verify/"},
        {"h": L("تحديث النظام", "Update the system", "System aktualisieren"), "p": L("عبر الشبكة مع رجوع تلقائي.", "Over the network with automatic fallback.", "Über das Netz mit automatischem Rückfall."), "href": "/update/"},
        {"h": L("حساب Ultar", "Ultar account", "Ultar-Konto"), "p": L("الرقم والمكالمات والمجموعة.", "Number, calls and mesh.", "Nummer, Anrufe und Verbund."), "href": "/account/"},
    ], 3)]}),
])

page("install/desktop", "install", L("تثبيت Ultar OS على حاسوب", "Install Ultar OS on a computer", "Ultar OS auf einem Rechner installieren"),
     lead=L("لـ Desktop وServer – عبر ذاكرة USB، في ست عشرة خطوة قصيرة.", "For desktop and server – from a USB stick, in sixteen short steps.", "Für Desktop und Server – vom USB-Stick, in sechzehn kurzen Schritten."),
     blocks=[
    ("sec", {"body": [("note", L("برنامج التثبيت يمسح القرص الذي تختاره كاملاً (إلا في وضع «بجانب نظام موجود»). استخدم جهاز اختبار أو قرصاً فارغاً واحفظ بياناتك أولاً.", "The installer erases the disk you choose completely (except in the “beside an existing system” mode). Use a test device or an empty disk and back up your data first.", "Der Installer löscht die gewählte Platte vollständig (außer im Modus „neben einem vorhandenen System“). Testgerät oder leere Platte nehmen und vorher Daten sichern.")),
        ("steps", [
        {"h": L("نزّل صورة التثبيت", "Download the installer image", "Installationsabbild herunterladen"), "p": L("من صفحة [التنزيل](/download/desktop/): الملف `ultar-os-…-installer-x86_64.img.xz` مع ملف التوقيع ‎.sig.", "From the [download page](/download/desktop/): the file `ultar-os-…-installer-x86_64.img.xz` with its .sig signature file.", "Von der [Download-Seite](/download/desktop/): die Datei `ultar-os-…-installer-x86_64.img.xz` mit der Signaturdatei .sig.")},
        {"h": L("تحقّق من الملف", "Verify the file", "Datei prüfen"), "p": L("قارن البصمة وتحقق من التوقيع كما في [دليل التحقق](/install/verify/).", "Compare the fingerprint and check the signature as in the [verification guide](/install/verify/).", "Fingerabdruck vergleichen und Signatur prüfen wie in der [Prüfanleitung](/install/verify/).")},
        {"h": L("فك الضغط واكتب الصورة على ذاكرة USB", "Unpack and write the image to a USB stick", "Entpacken und auf einen USB-Stick schreiben"),
         "p": L("في Linux أو macOS بالأوامر التالية (غيّر `/dev/sdX` إلى ذاكرتك – كل ما عليها سيُمسح). في Windows: فك الضغط بـ 7-Zip ثم اكتب ملف ‎.img بأداة لكتابة الصور الخام.",
                "On Linux or macOS with the commands below (change `/dev/sdX` to your stick – everything on it is erased). On Windows: unpack with 7-Zip, then write the .img file with a raw image writer.",
                "Unter Linux oder macOS mit den Befehlen unten (`/dev/sdX` durch Ihren Stick ersetzen – alles darauf wird gelöscht). Unter Windows: mit 7-Zip entpacken, dann die .img-Datei mit einem Programm für Rohabbilder schreiben."),
         "code": "xz -d ultar-os-<version>-installer-x86_64.img.xz\nsudo dd if=ultar-os-<version>-installer-x86_64.img of=/dev/sdX bs=4M status=progress conv=fsync"},
        {"h": L("أقلع من الذاكرة", "Start from the stick", "Vom Stick starten"), "p": L("افتح قائمة الإقلاع في UEFI (غالباً F12 أو F11 أو Esc عند التشغيل) واختر ذاكرة USB. أطفئ Secure Boot في إعدادات UEFI أولاً.", "Open the UEFI boot menu (often F12, F11 or Esc at power-on) and choose the USB stick. Turn Secure Boot off in the UEFI settings first.", "Das UEFI-Startmenü öffnen (oft F12, F11 oder Esc beim Einschalten) und den USB-Stick wählen. Vorher Secure Boot in den UEFI-Einstellungen ausschalten.")},
        {"h": L("اتبع برنامج التثبيت", "Follow the installer", "Dem Installer folgen"), "p": L("ست عشرة خطوة؛ يمكنك الرجوع وتعديل أي خطوة من الملخّص قبل الكتابة:", "Sixteen steps; you can go back and edit any step from the summary before anything is written:", "Sechzehn Schritte; vor dem Schreiben lässt sich jeder Schritt aus der Zusammenfassung ändern:"),
         "olist": [L(f"**{s[0]['ar']}** – {s[1]['ar']}", f"**{s[0]['en']}** – {s[1]['en']}", f"**{s[0]['de']}** – {s[1]['de']}") for s in INSTALLER_STEPS]},
        {"h": L("الإقلاع الأول", "The first start", "Der erste Start"), "p": L("سجّل الدخول بالحساب الذي أنشأته. النظام يأخذ لغتك ولوحة المفاتيح والمنطقة الزمنية، والمتجر يعرض المكوّنات التي اخترتها ولم تُثبَّت بعد.", "Sign in with the account you created. The system takes over your language, keyboard and time zone, and the store shows the components you chose that are not installed yet.", "Mit dem angelegten Konto anmelden. Das System übernimmt Sprache, Tastatur und Zeitzone, und der Store zeigt die gewählten, noch fehlenden Komponenten.")},
    ])]}),
    ("sec", {"alt": True, "h": L("إذا لم ينجح شيء", "If something does not work", "Wenn etwas nicht klappt"), "body": [("faq", [
        (L("الحاسوب لا يقلع من الذاكرة", "The computer does not start from the stick", "Der Rechner startet nicht vom Stick"), L("تأكد أن الحاسوب في وضع UEFI (وليس Legacy/CSM) وأن Secure Boot مطفأ، وأن الصورة كُتبت كصورة خام لا كملف.", "Make sure the computer is in UEFI mode (not Legacy/CSM), Secure Boot is off, and the image was written as a raw image, not copied as a file.", "Prüfen, dass der Rechner im UEFI-Modus ist (nicht Legacy/CSM), Secure Boot aus ist und das Abbild als Rohabbild geschrieben und nicht als Datei kopiert wurde.")),
        (L("الشاشة تبقى سوداء على جهاز حقيقي", "The screen stays black on a real computer", "Der Bildschirm bleibt auf echter Hardware schwarz"), L("الإقلاع المباشر مختبَر حتى الآن على Beelink GTi15 Ultra فقط؛ الأجهزة الأخرى ما زالت قيد الاختبار. جرّب في [آلة افتراضية](/install/vm/) وأخبرنا بطراز جهازك.", "Starting directly is tested so far only on the Beelink GTi15 Ultra; other devices are still being tested. Try a [virtual machine](/install/vm/) and tell us your device model.", "Der direkte Start ist bisher nur auf dem Beelink GTi15 Ultra geprüft; andere Geräte werden noch geprüft. Probieren Sie eine [virtuelle Maschine](/install/vm/) und nennen Sie uns Ihr Gerätemodell.")),
        (L("القرص صغير جداً", "The disk is too small", "Die Platte ist zu klein"), L("يعرض برنامج التثبيت الحد الأدنى المطلوب لكل قسم؛ اختر قرصاً أكبر أو حرّر مساحة.", "The installer shows the minimum each partition needs; choose a bigger disk or free up space.", "Der Installer zeigt das Minimum je Partition; eine größere Platte wählen oder Platz freimachen.")),
    ])]}),
])

page("install/vm", "install", L("Ultar OS في آلة افتراضية", "Ultar OS in a virtual machine", "Ultar OS in einer virtuellen Maschine"),
     lead=L("جرّب كل شيء دون أن يتغيّر شيء على حاسوبك.", "Try everything without changing anything on your computer.", "Alles ausprobieren, ohne am Rechner etwas zu ändern."),
     blocks=[
    ("sec", {"h": "QEMU", "body": [("steps", [
        {"h": L("فك ضغط الصورة وأنشئ قرصاً افتراضياً", "Unpack the image and create a virtual disk", "Abbild entpacken und eine virtuelle Platte anlegen"),
         "code": "xz -d ultar-os-<version>-installer-x86_64.img.xz\nqemu-img create -f qcow2 ultar-disk.qcow2 32G"},
        {"h": L("شغّل المثبّت بـ UEFI ‏(OVMF)", "Start the installer with UEFI (OVMF)", "Installer mit UEFI (OVMF) starten"),
         "p": L("مسار ملف OVMF يختلف حسب التوزيعة. أضف `-enable-kvm` إن توفر لسرعة أعلى.", "The path of the OVMF file differs between systems. Add `-enable-kvm` where available for more speed.", "Der Pfad der OVMF-Datei unterscheidet sich je nach System. Mit `-enable-kvm` wird es schneller, wo verfügbar."),
         "code": "qemu-system-x86_64 -machine q35 -m 4G -smp 2 \\\n  -bios /usr/share/ovmf/OVMF.fd \\\n  -drive file=ultar-os-<version>-installer-x86_64.img,format=raw,if=virtio \\\n  -drive file=ultar-disk.qcow2,if=virtio \\\n  -device qemu-xhci -device usb-kbd -device usb-tablet"},
        {"h": L("ثبّت ثم أقلع من القرص", "Install, then start from the disk", "Installieren, dann von der Platte starten"), "p": L("اختر `ultar-disk.qcow2` في خطوة «القرص». بعد الانتهاء، أزل سطر صورة التثبيت وشغّل مجدداً.", "Choose `ultar-disk.qcow2` in the “Disk” step. When it is done, remove the installer image line and start again.", "Im Schritt „Datenträger“ `ultar-disk.qcow2` wählen. Danach die Zeile mit dem Installationsabbild entfernen und neu starten.")},
    ])]}),
    ("sec", {"alt": True, "h": "VMware", "body": [("steps", [
        {"h": L("إن كان للإصدار ملف VMware", "If the release has a VMware file", "Hat die Ausgabe eine VMware-Datei"), "p": L("نزّله من [صفحة الآلة الافتراضية](/download/vm/)، فك الضغط، وافتح ملف ‎.vmx في VMware Workstation.", "Get it from the [virtual machine page](/download/vm/), unpack it and open the .vmx file in VMware Workstation.", "Von der [VM-Seite](/download/vm/) holen, entpacken und die .vmx-Datei in VMware Workstation öffnen.")},
        {"h": L("وإلا: حوّل صورة التثبيت", "Otherwise: convert the installer image", "Sonst: Installationsabbild umwandeln"), "p": L("حوّل الصورة إلى قرص VMware وأضفه إلى آلة جديدة مع قرص فارغ ثانٍ. اختر البرنامج الثابت UEFI وأطفئ Secure Boot.", "Convert the image into a VMware disk and add it to a new machine together with a second, empty disk. Choose UEFI firmware and turn Secure Boot off.", "Das Abbild in eine VMware-Platte umwandeln und zusammen mit einer zweiten, leeren Platte an eine neue Maschine hängen. UEFI-Firmware wählen und Secure Boot ausschalten."),
         "code": "qemu-img convert -O vmdk ultar-os-<version>-installer-x86_64.img ultar-installer.vmdk"},
    ]), ("note", L("نصيحة: VMware يلتقط أجهزة USB الحرة تلقائياً. افصل الكاميرا أو الذاكرة عن الآلة إن احتجتها على حاسوبك.", "Tip: VMware grabs free USB devices automatically. Disconnect a camera or stick from the machine if you need it on your computer.", "Tipp: VMware greift frei werdende USB-Geräte automatisch ab. Kamera oder Stick von der Maschine trennen, wenn Sie sie am Rechner brauchen."))]}),
])

page("install/phone", "install", L("Ultar OS على الهاتف", "Ultar OS on a phone", "Ultar OS auf dem Handy"),
     lead=L("إصدار تجريبي – لهواتف الاختبار فقط.", "Experimental – for test phones only.", "Experimentell – nur für Testhandys."),
     blocks=[
    ("sec", {"body": [("note", L("هذه الحزمة لم تُجرَّب بعد على هاتف حقيقي. قد يتوقف الهاتف عن الإقلاع. لا تستخدم هاتفاً تحتاجه يومياً.", "This package has not been started on a real phone yet. The phone may stop starting. Do not use a phone you need every day.", "Dieses Paket lief noch auf keinem echten Handy. Das Handy startet danach eventuell nicht mehr. Kein Handy verwenden, das Sie täglich brauchen.")),
        ("h3", "Samsung Galaxy A30 (SM-A305F)"),
        ("steps", [
            {"h": L("فعّل «إلغاء قفل OEM»", "Turn on “OEM unlocking”", "„OEM-Entsperrung“ einschalten"), "p": L("في خيارات المطوّر على الهاتف، ثم افتح محمّل الإقلاع.", "In the phone's developer options, then unlock the boot loader.", "In den Entwickleroptionen des Handys, dann den Bootloader entsperren.")},
            {"h": L("خذ نسخة احتياطية كاملة", "Make a full backup", "Vollsicherung machen"), "p": L("Ultar Flash يقرأ الأقسام ويحفظها قبل أي كتابة.", "Ultar Flash reads and saves the partitions before writing anything.", "Ultar Flash liest die Partitionen und sichert sie vor jedem Schreiben.")},
            {"h": L("اكتب الحزمة بـ Ultar Flash", "Write the package with Ultar Flash", "Paket mit Ultar Flash schreiben"), "p": L("الحزمة ‎`…-a30-linux.zip` تكتب قسمي system وvbmeta فقط – لا محمّل الإقلاع ولا المودم. Ultar Flash أداة Windows من KM Code Craft ولا يُقدَّم بعد للتنزيل هنا.", "The package `…-a30-linux.zip` writes only the system and vbmeta partitions – never the boot loader or the modem. Ultar Flash is a Windows tool by KM Code Craft and is not offered for download here yet.", "Das Paket `…-a30-linux.zip` schreibt nur die Partitionen system und vbmeta – nie Bootloader oder Modem. Ultar Flash ist ein Windows-Werkzeug von KM Code Craft und wird hier noch nicht zum Download angeboten.")},
        ]),
        ("h3", L("أجهزة x86_64 والمحاكي", "x86_64 devices and the emulator", "x86_64-Geräte und Emulator")),
        ("p", L("صورة ‎`…-phone-installer-x86_64.img.xz` تُثبَّت مثل [إصدار الحاسوب](/install/desktop/) أو في [آلة افتراضية](/install/vm/)، وتُظهر واجهة الهاتف.", "The image `…-phone-installer-x86_64.img.xz` installs like the [computer edition](/install/desktop/) or in a [virtual machine](/install/vm/), and shows the phone interface.", "Das Abbild `…-phone-installer-x86_64.img.xz` installiert sich wie die [Rechner-Ausgabe](/install/desktop/) oder in einer [virtuellen Maschine](/install/vm/) und zeigt die Handy-Oberfläche.")),
        ("btns", [(L("تنزيل إصدار الهاتف", "Download the phone release", "Handy-Ausgabe herunterladen"), "/download/phone/", "primary")])]}),
])

page("install/verify", "install", L("التحقق من التنزيل", "Verify a download", "Download prüfen"),
     lead=L("دقيقتان تضمنان أن الملف منّا ولم يتغيّر.", "Two minutes that make sure the file is ours and unchanged.", "Zwei Minuten, die sicherstellen, dass die Datei von uns ist und unverändert."),
     blocks=[
    ("sec", {"body": [("steps", [
        {"h": L("البصمة (SHA-256)", "Fingerprint (SHA-256)", "Fingerabdruck (SHA-256)"), "p": L("احسب البصمة وقارنها بالقيمة المعروضة في صفحة التنزيل.", "Compute the fingerprint and compare it with the value on the download page.", "Fingerabdruck berechnen und mit dem Wert auf der Download-Seite vergleichen."),
         "code": "sha256sum <file>                              # Linux\nshasum -a 256 <file>                           # macOS\nGet-FileHash <file> -Algorithm SHA256          # Windows PowerShell"},
        {"h": L("التوقيع (Ed25519)", "Signature (Ed25519)", "Signatur (Ed25519)"), "p": L("نزّل ملف ‎.sig وملف المفاتيح [ultar-allowed-signers](/downloads/ultar-allowed-signers)، ثم تحقّق بأداة ssh-keygen الموجودة في Linux وmacOS وWindows 10/11:", "Download the .sig file and the key file [ultar-allowed-signers](/downloads/ultar-allowed-signers), then check with ssh-keygen, which Linux, macOS and Windows 10/11 already have:", "Die .sig-Datei und die Schlüsseldatei [ultar-allowed-signers](/downloads/ultar-allowed-signers) herunterladen und mit ssh-keygen prüfen, das Linux, macOS und Windows 10/11 mitbringen:"),
         "code": "ssh-keygen -Y verify -f ultar-allowed-signers -I release@ultar.code-craft.tech \\\n  -n ultar-release -s <file>.sig < <file>"},
        {"h": L("النتيجة", "The result", "Das Ergebnis"), "p": L("يجب أن ترى `Good \"ultar-release\" signature`. أي نتيجة أخرى: لا تستخدم الملف واكتب إلينا.", "You must see `Good \"ultar-release\" signature`. Any other result: do not use the file and write to us.", "Sie müssen `Good \"ultar-release\" signature` sehen. Jedes andere Ergebnis: Datei nicht verwenden und uns schreiben.")},
    ])]}),
])

page("update", "install", L("تحديث Ultar OS", "Updating Ultar OS", "Ultar OS aktualisieren"),
     lead=L("تحديثات موقّعة تُثبَّت بجانب النسخة الحالية – وإن فشلت يعود الجهاز وحده.", "Signed updates installed next to the current version – if one fails, the device goes back by itself.", "Signierte Updates neben der aktuellen Fassung – schlägt eines fehl, kehrt das Gerät selbst zurück."),
     blocks=[
    ("sec", {"body": [("upd",)]}),
    ("sec", {"h": L("تحديث النظام (من 0.8.1)", "Updating the system (from 0.8.1)", "System aktualisieren (ab 0.8.1)"), "body": [("steps", [
        {"h": L("افتح الإعدادات ← تحديث النظام", "Open Settings → System update", "Einstellungen → Systemaktualisierung öffnen")},
        {"h": L("بحث ← تنزيل ← تثبيت", "Check → Download → Install", "Suchen → Herunterladen → Installieren"), "p": L("الجهاز يتحقق من التوقيع والبصمة والحجم قبل أي كتابة.", "The device checks signature, fingerprint and size before writing anything.", "Das Gerät prüft Signatur, Fingerabdruck und Größe, bevor es etwas schreibt.")},
        {"h": L("أعد التشغيل", "Restart", "Neu starten"), "p": L("من قائمة التشغيل/الإيقاف. يقلع الجهاز النسخة الجديدة على سبيل التجربة؛ إن لم تعمل يعود إلى السابقة تلقائياً.", "From the power menu. The device starts the new version on trial; if it does not come up, it goes back to the previous one by itself.", "Über das Ein/Aus-Menü. Das Gerät startet die neue Fassung zur Probe; kommt sie nicht hoch, kehrt es selbst zur vorigen zurück.")},
    ]), ("note", L("الأجهزة المثبّت عليها 0.8.0 ليس فيها برنامج التحديث: ثبّت 0.8.1 أو أحدث مرة واحدة، وبعدها تصل التحديثات عبر الشبكة.", "Devices with 0.8.0 have no updater: install 0.8.1 or newer once, after that updates arrive over the network.", "Geräte mit 0.8.0 haben keinen Updater: einmal 0.8.1 oder neuer installieren, danach kommen Updates über das Netz."))]}),
    ("sec", {"alt": True, "h": L("لماذا هو آمن", "Why it is safe", "Warum das sicher ist"), "body": [("cards", [
        {"h": L("نسختان A/B", "Two copies A/B", "Zwei Kopien A/B"), "p": L("النسخة العاملة لا تُكتب أبداً. التحديث يذهب إلى النسخة الثانية، وتبقى بياناتك في قسمها المنفصل.", "The running copy is never written. The update goes into the second copy, and your data stays in its own partition.", "Die laufende Kopie wird nie beschrieben. Das Update geht in die zweite Kopie, Ihre Daten bleiben in ihrer eigenen Partition.")},
        {"h": L("موقّع ومحمي من الرجوع", "Signed, no going back", "Signiert, kein Zurück"), "p": L("بيان موقّع بمفتاح التحديث، ورقم لا يقبل الجهاز أقل منه، وتاريخ انتهاء.", "A manifest signed with the update key, a number below which the device accepts nothing, and an expiry date.", "Ein mit dem Update-Schlüssel signiertes Manifest, eine Nummer, unter die das Gerät nichts annimmt, und ein Ablaufdatum.")},
        {"h": L("آمن عند انقطاع الكهرباء", "Safe at power loss", "Sicher bei Stromausfall"), "p": L("مختبَر عند 29 نقطة انقطاع: نسخة نصف مكتوبة لا يُقلع منها أبداً.", "Tested at 29 power-loss points: a half-written copy is never started.", "An 29 Stromausfall-Stellen geprüft: eine halb geschriebene Kopie wird nie gestartet.")},
    ], 3)]}),
    ("sec", {"h": L("التطبيقات والتعريفات", "Apps and drivers", "Apps und Treiber"), "body": [("checks", [
        L("التطبيقات يحدّثها متجر Ultar – بالتواقيع نفسها، ودون حساب.", "Apps are updated by the Ultar Store – with the same signatures, and without an account.", "Apps aktualisiert der Ultar Store – mit denselben Signaturen und ohne Konto."),
        L("التعريفات موقّعة وتأتي مع وسيط التثبيت ومع تحديثات النظام.", "Drivers are signed and come with the installation medium and with system updates.", "Treiber sind signiert und kommen mit dem Installationsmedium und den System-Updates."),
        L("التحديث التلقائي الليلي يأتي لاحقاً؛ اليوم تبدأ التحديث أنت من الإعدادات.", "Automatic updates at night come later; today you start the update yourself in Settings.", "Automatische Updates in der Nacht kommen später; heute starten Sie das Update selbst in den Einstellungen."),
    ], "dot")]}),
])

# ---- help, news, company
page("support", "support", L("المساعدة", "Help", "Hilfe"),
     lead=L("أجوبة سريعة، وطريقة الوصول إلينا.", "Quick answers, and how to reach us.", "Schnelle Antworten und wie Sie uns erreichen."),
     blocks=[
    ("sec", {"h": L("أسئلة شائعة", "Questions and answers", "Häufige Fragen"), "body": [("faq", [
        (L("هل أحتاج إلى حساب؟", "Do I need an account?", "Brauche ich ein Konto?"), L("لا. النظام والمتجر والتحديثات تعمل دون حساب. الحساب للمكالمات عبر رقم Ultar والمجموعة عبر الإنترنت. [المزيد](/account/).", "No. The system, the store and updates work without an account. The account is for calls over the Ultar number and the mesh over the internet. [More](/account/).", "Nein. System, Store und Updates gehen ohne Konto. Das Konto ist für Anrufe über die Ultar-Nummer und den Verbund über das Internet. [Mehr](/account/).")),
        (L("هل يعمل على حاسوبي؟", "Does it run on my computer?", "Läuft es auf meinem Rechner?"), L("يحتاج إلى حاسوب x86_64 بنظام UEFI. يقلع مباشرة على Beelink GTi15 Ultra؛ الأجهزة الأخرى ما زالت قيد الاختبار، والطريقة المضمونة عليها اليوم هي [آلة افتراضية](/install/vm/). انظر [العتاد المختبَر](/hardware/).", "It needs an x86_64 computer with UEFI. It starts directly on the Beelink GTi15 Ultra; other devices are still being tested, and the sure way on them today is a [virtual machine](/install/vm/). See [tested hardware](/hardware/).", "Es braucht einen x86_64-Rechner mit UEFI. Auf dem Beelink GTi15 Ultra startet es direkt; andere Geräte werden noch geprüft, sicher geht es dort heute in einer [virtuellen Maschine](/install/vm/). Siehe [geprüfte Hardware](/hardware/).")),
        (L("هل أستطيع تثبيته بجانب نظام آخر؟", "Can I install it beside another system?", "Kann ich es neben einem anderen System installieren?"), L("نعم: خيار «بجانب نظام موجود» يكتب في أكبر مساحة حرة فقط، ولا يصغّر أو ينقل شيئاً. لكنه إصدار تجريبي – احفظ بياناتك أولاً.", "Yes: the option “beside an existing system” writes only into the largest free region and shrinks or moves nothing. It is a beta, though – back up your data first.", "Ja: die Option „neben einem vorhandenen System“ schreibt nur in den größten freien Bereich und verkleinert oder verschiebt nichts. Es ist aber eine Beta – vorher Daten sichern.")),
        (L("لماذا يجب إطفاء Secure Boot؟", "Why must Secure Boot be off?", "Warum muss Secure Boot aus sein?"), L("لأن محمّل الإقلاع الخاص بنا غير موقّع بعد لـ Secure Boot. كل ما بعده يُتحقق من توقيعه بمفاتيحنا.", "Because our own boot loader is not signed for Secure Boot yet. Everything after it is checked against our keys.", "Weil unser eigener Lader noch nicht für Secure Boot signiert ist. Alles danach wird gegen unsere Schlüssel geprüft.")),
        (L("هل أفقد بياناتي عند التحديث؟", "Do I lose data in an update?", "Verliere ich bei einem Update Daten?"), L("لا: التحديث يكتب نسخة النظام الثانية فقط، والبيانات في قسم منفصل. [كيف يعمل التحديث](/update/).", "No: an update writes only the second system copy; your data is in a separate partition. [How updates work](/update/).", "Nein: ein Update schreibt nur die zweite Systemkopie; die Daten liegen in einer eigenen Partition. [So funktionieren Updates](/update/).")),
        (L("ما اللغات المتوفرة؟", "Which languages are there?", "Welche Sprachen gibt es?"), L("العربية والإنجليزية والألمانية – العربية من اليمين لليسار في كل مكان، والأرقام دائماً 0–9.", "Arabic, English and German – Arabic right-to-left everywhere, digits always 0–9.", "Arabisch, Englisch und Deutsch – Arabisch von rechts nach links überall, Ziffern immer 0–9.")),
        (L("هل يمكنني تشغيل برامجي الحالية؟", "Can I run my existing programs?", "Kann ich meine bisherigen Programme nutzen?"), L("هذا هدفنا: برامج من أنظمة أخرى تعمل في منطقة معزولة خاصة بها. هذه المكوّنات قيد التطوير.", "That is our goal: programs from other systems run in an isolated area of their own. These components are in development.", "Das ist unser Ziel: Programme anderer Systeme laufen in einem eigenen abgeschotteten Bereich. Diese Komponenten sind in Arbeit.")),
    ])]}),
    ("sec", {"alt": True, "id": "contact", "h": L("الإبلاغ عن خطأ أو طرح سؤال", "Report a problem or ask a question", "Fehler melden oder Frage stellen"),
             "lead": L("اكتب إلى [info@code-craft.tech](mailto:info@code-craft.tech) واذكر:", "Write to [info@code-craft.tech](mailto:info@code-craft.tech) and mention:", "Schreiben Sie an [info@code-craft.tech](mailto:info@code-craft.tech) und nennen Sie:"),
             "body": [("checks", [
                 L("رقم الإصدار (الإعدادات ← حول)", "The version (Settings → About)", "Die Version (Einstellungen → Info)"),
                 L("الجهاز أو الآلة الافتراضية", "The device or virtual machine", "Das Gerät oder die virtuelle Maschine"),
                 L("ما فعلته، وما توقعته، وما حدث – مع صورة شاشة إن أمكن", "What you did, what you expected and what happened – with a screenshot if possible", "Was Sie getan haben, was Sie erwartet haben und was passiert ist – wenn möglich mit Bildschirmfoto"),
             ], "dot"), ("p", L("للثغرات الأمنية: [الإبلاغ عن ثغرة](/security/#report).", "For security issues: [report a security issue](/security/#report).", "Für Sicherheitslücken: [Sicherheitslücke melden](/security/#report)."))]}),
])

page("news", "news", L("الأخبار", "News", "Neuigkeiten"),
     lead=L("ما الجديد في Ultar OS.", "What is new in Ultar OS.", "Was es Neues in Ultar OS gibt."),
     blocks=[("sec", {"body": [("news",)]})])

page("about", "about", L("من نحن", "About", "Über uns"),
     lead=L("Ultar OS من KM Code Craft – نظام نبنيه من الأساس، بالعربية أولاً.", "Ultar OS by KM Code Craft – a system we build from the ground up, Arabic first.", "Ultar OS von KM Code Craft – ein System, das wir von Grund auf bauen, Arabisch zuerst."),
     blocks=[
    ("sec", {"h": L("وعدنا لك", "Our promise to you", "Unser Versprechen an Sie"),
             "lead": L("هذه أهدافنا التي نعمل عليها كل يوم. ما يعمل منها اليوم تجده في [الحالة](/releases/).", "These are the goals we work on every day. What already works today is listed under [status](/releases/).", "Das sind die Ziele, an denen wir jeden Tag arbeiten. Was heute schon funktioniert, steht unter [Stand](/releases/)."),
             "body": [("cards", PROMISE, 4)]}),
    ("sec", {"alt": True, "h": L("كيف نعمل", "How we work", "Wie wir arbeiten"), "body": [("checks", [
        L("**العربية أولاً:** كل نص يُكتب بالعربية أولاً – صيغ الجمع الست، التقويم الهجري، وبحث يتجاهل التشكيل.", "**Arabic first:** every text is written in Arabic first – the six plural forms, the Hijri calendar, and search that ignores diacritics.", "**Arabisch zuerst:** jeder Text entsteht zuerst auf Arabisch – sechs Mehrzahlformen, Hidschri-Kalender und eine Suche, die Vokalzeichen übergeht."),
        L("**الصدق:** نكتب ما يعمل وما لا يعمل بعد، بلا تجميل.", "**Honesty:** we write what works and what does not yet, without polish.", "**Ehrlichkeit:** wir schreiben, was funktioniert und was noch nicht, ohne Schönfärberei."),
        L("**الاستقلال:** النواة والنظام والخدمات من صنعنا، وكل جزء قابل للفحص.", "**Independence:** kernel, system and services are our own, and every part can be checked.", "**Unabhängigkeit:** Kern, System und Dienste sind unsere eigenen, jedes Teil ist prüfbar."),
        L("**الاختبار:** آلاف الاختبارات الآلية، وكل نقرة يجب أن تعمل.", "**Testing:** thousands of automatic tests, and every click has to work.", "**Prüfen:** tausende automatische Tests, und jeder Klick muss funktionieren."),
    ])]}),
    ("sec", {"h": "KM Code Craft", "body": [("kv", [
        (L("التطوير", "Development", "Entwicklung"), "محمد أنس قرة محمد · Mohamad Anas Kara Mohamad"),
        (L("الشركة", "Company", "Unternehmen"), L("KM Code Craft، إدلب", "KM Code Craft, Idlib", "KM Code Craft, Idlib")),
        (L("الموقع", "Website", "Webseite"), "[code-craft.tech](https://code-craft.tech)"),
        (L("التواصل", "Contact", "Kontakt"), "[info@code-craft.tech](mailto:info@code-craft.tech)"),
    ])]}),
])

page("privacy", "about", L("خصوصية هذا الموقع", "Privacy of this site", "Datenschutz dieser Seite"),
     lead=L("هذا الموقع لا يتتبّعك.", "This site does not track you.", "Diese Seite verfolgt Sie nicht."),
     blocks=[
    ("sec", {"body": [("checks", [
        L("لا ملفات تعريف ارتباط، لا تتبّع، لا إحصاءات، ولا خطوط أو نصوص من جهات خارجية.", "No cookies, no tracking, no analytics, and no third-party fonts or scripts.", "Keine Cookies, kein Tracking, keine Statistik und keine fremden Schriften oder Skripte."),
        L("لا نحفظ عناوين IP للزوار.", "We do not store visitors' IP addresses.", "Wir speichern keine IP-Adressen der Besucher."),
        L("الصفحة تطلب من خادمنا فقط قائمة الإصدارات ورقم أحدث تحديث، دون أي معلومات عنك.", "The page asks our own server only for the list of releases and the newest update version, without any information about you.", "Die Seite fragt unseren eigenen Server nur nach der Liste der Ausgaben und der neuesten Update-Version, ohne Angaben über Sie."),
        L("اختيار اللغة لا يُحفظ؛ هو جزء من عنوان الصفحة فقط.", "Your language choice is not stored; it is only part of the page address.", "Die Sprachwahl wird nicht gespeichert; sie steckt nur in der Seitenadresse."),
    ])]}),
])
