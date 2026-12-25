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
import json
from pathlib import Path

ASSET_VERSION = "098"

# The public source and the attack test (OFFEN-PLAN AT-1): /security/test/ shows the prompt of
# tools/angriffstest/prompt.md, sitegen.py writes it as prompt.txt beside the page and /.well-known/security.txt.
ROOT = Path(__file__).resolve().parents[3]
REPO = "https://github.com/Anas-Karah-th-ab-de/ultar-os-v2"
SECURITY_CONTACT = "info@code-craft.tech"
PROMPT = (ROOT / "tools/angriffstest/prompt.md").read_text(encoding="utf-8")
# RFC 9116: a year ahead at most - renew before this date
SECURITY_TXT_EXPIRES = "2027-06-30T23:59:59Z"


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
    "desc": L("Ultar OS: نظام تشغيل مستقل بنواة خاصة بلغة Rust، من KM Code Craft. لا إعلانات ولا تتبّع، وتطبيقات لا ترى إلا ما تعطيها، وتحديثات تتراجع وحدها إن فشلت، ومساعد يفكّر على جهازك.",
              "Ultar OS is an independent operating system with its own kernel in Rust, by KM Code Craft. No ads, no tracking, apps that see only what you give them, updates that undo themselves if they fail, and a helper that thinks on your own device.",
              "Ultar OS ist ein eigenständiges Betriebssystem mit eigenem Kern in Rust, von KM Code Craft. Keine Werbung, kein Tracking, Apps, die nur sehen, was Sie ihnen geben, Updates, die sich bei einem Fehler selbst zurücknehmen, und ein Helfer, der auf Ihrem Gerät denkt."),
    "home_title": L("Ultar OS: حاسوب يقف في صفّك", "Ultar OS: a computer that is on your side", "Ultar OS: ein Computer, der auf Ihrer Seite steht"),
    "latest_wait": L("جارٍ تحميل أحدث إصدار…", "Loading the newest release…", "Neueste Ausgabe wird geladen …"),
    "swipe": L("اسحب جانباً لرؤية الرسم كاملاً", "Swipe sideways to see the whole diagram", "Seitlich wischen, um das ganze Bild zu sehen"),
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
            {"l": "Ultar Server", "href": "/server/", "d": L("بلا شاشة، عبر SSH", "Headless, over SSH", "Ohne Bildschirm, per SSH")},
            {"l": L("نواة Ultar", "Ultar kernel", "Ultar-Kern"), "href": "/kernel/", "d": L("نواتنا الخاصة بلغة Rust", "Our own kernel in Rust", "Der eigene Kern in Rust")},
            {"l": L("Ultar للهاتف", "Ultar for the phone", "Ultar fürs Handy"), "href": "/phone/", "d": L("كتطبيق لنظام Android، تجريبي", "As an app for Android, experimental", "Als App für Android, experimentell")},
        ]},
        {"h": L("المزايا", "Features", "Funktionen"), "items": [
            {"l": L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "href": "/mesh/", "d": L("ابدأ على جهاز وأكمل على آخر", "Start on one device, carry on on another", "Hier anfangen, dort weitermachen")},
            {"l": L("المساعد", "Helper", "Helfer"), "href": "/assistant/", "d": L("يفكّر على جهازك ويسأل أولاً", "Thinks on your device and asks first", "Denkt auf Ihrem Gerät und fragt zuerst")},
            {"l": L("المتجر والتطبيقات", "Store and apps", "Store und Apps"), "href": "/apps/", "d": L("كل تطبيق في خليته", "Every app in its own cell", "Jede App in ihrer eigenen Zelle")},
            {"l": L("الأمان", "Security", "Sicherheit"), "href": "/security/", "d": L("كيف يحميك Ultar OS، مع الأدلة", "How Ultar OS protects you, with proof", "So schützt Sie Ultar OS, mit Belegen")},
        ]},
        {"h": L("المزيد", "More", "Mehr"), "items": [
            {"l": L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "href": "/hardware/", "d": L("الأجهزة وحالتها", "Devices and their status", "Geräte und ihr Stand")},
            {"l": L("للمطوّرين", "For developers", "Für Entwickler"), "href": "/developers/", "d": L("بناء التطبيقات ونشرها", "Build and publish apps", "Apps bauen und veröffentlichen")},
            {"l": L("حساب Ultar", "Ultar account", "Ultar-Konto"), "href": "/account/", "d": L("الرقم والمكالمات والمجموعة", "Number, calls, mesh", "Nummer, Anrufe, Verbund")},
            {"l": L("للمؤسسات", "For organizations", "Für Organisationen"), "href": "/enterprise/", "d": L("تقييم تقني وعرض وأدلة", "Evaluation, demo, evidence", "Evaluation, Demo, Belege")},
        ]},
    ]},
    {"label": L("لماذا Ultar", "Why Ultar", "Warum Ultar"), "href": "/why/"},
    {"label": L("للمؤسسات", "Organizations", "Organisationen"), "href": "/enterprise/"},
    {"label": L("التنزيل", "Get Ultar", "Ultar holen"), "group": "download", "cols": [
        {"items": [
            {"l": "Desktop", "href": "/download/desktop/", "d": L("صورة تثبيت USB", "USB installer image", "USB-Installationsabbild")},
            {"l": "Server", "href": "/download/server/", "d": L("نفس المثبّت، نوع «خادم»", "Same installer, kind “server”", "Gleicher Installer, Art „Server“")},
            {"l": L("الهاتف", "Phone", "Handy"), "href": "/download/phone/", "d": L("تطبيق لنظام Android، نسخة اختبار", "App for Android, test version", "App für Android, Testversion")},
            {"l": L("آلة افتراضية", "Virtual machine", "Virtuelle Maschine"), "href": "/download/vm/", "d": L("للتجربة بأمان", "To try it safely", "Gefahrlos ausprobieren")},
            {"l": L("كل الإصدارات", "All releases", "Alle Ausgaben"), "href": "/releases/", "d": L("الملاحظات والملفات والتواقيع", "Notes, files, signatures", "Hinweise, Dateien, Signaturen")},
        ]},
    ]},
    {"label": L("الأدلّة", "Guides", "Anleitungen"), "group": "install", "cols": [
        {"items": [
            {"l": L("التثبيت على حاسوب", "Install on a computer", "Auf einem Rechner installieren"), "href": "/install/desktop/", "d": L("Desktop وServer عبر USB", "Desktop and server via USB", "Desktop und Server per USB")},
            {"l": L("في آلة افتراضية", "In a virtual machine", "In einer virtuellen Maschine"), "href": "/install/vm/", "d": "QEMU · VMware"},
            {"l": L("على الهاتف", "On a phone", "Auf dem Handy"), "href": "/install/phone/", "d": L("Ultar كتطبيق", "Ultar as an app", "Ultar als App")},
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
            {"l": L("اختبار الاختراق: هاجِم Ultar", "Attack test: break Ultar", "Angriffstest: Ultar angreifen"), "href": "/security/test/"},
        ]},
    ]},
    {"label": L("الأخبار", "News", "Neuigkeiten"), "href": "/news/"},
    {"label": L("من نحن", "About", "Über uns"), "href": "/about/"},
]

SUBNAV = {
    "products": [
        ("Desktop", "/desktop/"), ("Server", "/server/"),
        (L("النواة", "Kernel", "Kern"), "/kernel/"), (L("المجموعة", "Mesh", "Verbund"), "/mesh/"),
        (L("المساعد", "Helper", "Helfer"), "/assistant/"), (L("المتجر", "Store", "Store"), "/apps/"),
        (L("الأمان", "Security", "Sicherheit"), "/security/"), (L("العتاد", "Hardware", "Hardware"), "/hardware/"),
        (L("الهاتف", "Phone", "Handy"), "/phone/"),
        (L("للمطوّرين", "Developers", "Entwickler"), "/developers/"),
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
        (L("اختبار الاختراق", "Attack test", "Angriffstest"), "/security/test/"),
    ],
}

FOOTER = [
    {"h": L("المنتجات", "Products", "Produkte"), "items": [
        ("Ultar Desktop", "/desktop/"), ("Ultar Server", "/server/"), (L("Ultar للهاتف", "Ultar for the phone", "Ultar fürs Handy"), "/phone/"),
        (L("نواة Ultar", "Ultar kernel", "Ultar-Kern"), "/kernel/"), (L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "/mesh/"),
        (L("المساعد", "Helper", "Helfer"), "/assistant/"), (L("المتجر والتطبيقات", "Store and apps", "Store und Apps"), "/apps/"),
        (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/"),
        (L("لماذا Ultar", "Why Ultar", "Warum Ultar"), "/why/"), (L("للمؤسسات", "For organizations", "Für Organisationen"), "/enterprise/"),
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
        (L("الأمان", "Security", "Sicherheit"), "/security/"), (L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/"),
        (L("اختبار الاختراق", "Attack test", "Angriffstest"), "/security/test/"),
    ]},
    {"h": "KM Code Craft", "items": [
        (L("من نحن", "About", "Über uns"), "/about/"), (L("الأخبار", "News", "Neuigkeiten"), "/news/"),
        (L("الفيلم", "The film", "Der Film"), "/#film"),
        (L("خصوصية هذا الموقع", "Privacy of this site", "Datenschutz dieser Seite"), "/privacy/"), ("code-craft.tech", "https://code-craft.tech"),
    ]},
]

# ------------------------------------------------------------------ the film on the start page (block "film")
# Spoken in Arabic and in English; German shows the English film with subtitles. "of" = which version a language plays,
# "len" = length and size of the 720p file (MB), "ch" = chapters with their start in seconds (Arabic, English version).
# The films themselves are too big for git: they lie on the server in /opt/ultar/film and are served at "at", past
# Cloudflare (README, "The film"); "v" goes up when they are exchanged. Posters, subtitles: site/media/ultar-os-film-*.
FILM = {
    "at": "https://code-craft.tech/ultar-film/", "v": "1", "date": "2026-12-25T06:00:00+00:00",
    "of": {"ar": "ar", "en": "en", "de": "en"},
    "len": {"ar": ("4:04", "PT4M4S", 35), "en": ("3:34", "PT3M34S", 33)},
    "subs": {"ar": [("ar", "العربية")], "en": [("en", "English"), ("de", "Deutsch")], "de": [("de", "Deutsch"), ("en", "English")]},
    "name": L("Ultar OS: الفيلم", "Ultar OS: the film", "Ultar OS: der Film"),
    "desc": L("كيف يعمل Ultar OS من الداخل: الإقلاع والخلايا والتعريفات وسطح المكتب والمساعد والتحديثات والأدلة.",
              "How Ultar OS works inside: start, cells, drivers, desktop, helper, updates and evidence.",
              "So arbeitet Ultar OS im Inneren: Start, Zellen, Treiber, Desktop, Helfer, Updates und Nachweise. Englisch mit deutschen Untertiteln."),
    "play": L("شاهد الفيلم", "Watch the film", "Film ansehen"),
    "chapters": L("فصول الفيلم", "Chapters of the film", "Kapitel des Films"),
    "ch": [
        (L("ثقة أم تحقّق؟", "Trust or check?", "Vertrauen oder prüfen?"), 0, 0),
        (L("النظام", "The system", "Das System"), 23.4, 18.4),
        (L("الإقلاع", "The start", "Der Start"), 54.6, 46.6),
        (L("الخلايا", "Cells", "Die Zellen"), 86.5, 74.1),
        (L("التعريفات", "Drivers", "Die Treiber"), 116.7, 99.5),
        (L("سطح المكتب", "The desktop", "Der Desktop"), 133.2, 117),
        (L("البرامج", "Programs", "Programme"), 166.7, 147.3),
        (L("المساعد", "The helper", "Der Helfer"), 177.7, 156.9),
        (L("التحديثات", "Updates", "Updates"), 200.2, 176.6),
        (L("الأدلة", "Evidence", "Nachweise"), 223.8, 197.4),
    ],
    "note": L("لقطات الشاشة من النظام وهو يعمل في المحاكي. المشاهد ثلاثية الأبعاد مرسومة، والصوت مولَّد بالحاسوب.",
              "The screen recordings come from the system running in the emulator. The 3D scenes are drawn, and the voice is computer-generated.",
              "Die Bildschirmaufnahmen stammen aus dem laufenden System im Emulator. Die 3D-Szenen sind gezeichnet, die Stimme ist computererzeugt."),
    "get": L("نزّل الفيلم ({mb} ميغابايت)", "Download the film ({mb} MB)", "Film herunterladen ({mb} MB)"),
}

# ------------------------------------------------------------------ news (newest first)
NEWS = [
    {"date": "2026-12-12",
     "h": L("الجولة الثالثة من فحص العتاد: 85 بنداً ناجحاً", "Third round of the hardware check: 85 items passed", "Dritter Durchgang der Hardware-Prüfung: 85 Punkte bestanden"),
     "p": L("في جولة مساء 2026-12-12 على Beelink نجح 85 من 204 بنود، و4 بخطأ، و115 ما زالت مفتوحة – [الحال على الجهاز](/status/#device). ومما ثبت حديثاً: اختبار الحدود تحت KVM بـ16 نواة دون تحرير مرفوض للذاكرة، والكاميرا C920 ووحدة USB معروفتان، ووسيط التسليم بتوقيع صالح. وأُصلح بعد الجولة: جدول العمليات يعيد مساحته حتى حين يكون قفله مشغولاً، وخدمة النموذج اللغوي تحسب بعدة خيوط (8 خيوط أسرع بخمس مرات)، واختبار TPM يتحمّل جهاز بناء مشغولاً – مبنية، وتنتظر التأكيد على الجهاز. ومفتوح: Tor لم يصل على الجهاز، بينما وصل جهاز آخر على الشبكة نفسها – صار Tor يكتب سبب كل اتصال فاشل.",
            "In the run on the evening of 2026-12-12 on the Beelink, 85 of 204 items passed, 4 had an error and 115 are still open – [state on the device](/status/#device). Newly proven: the limits test under KVM with 16 cores without a refused free of memory, the C920 camera and a USB stick recognised, the delivery medium with a valid signature. Fixed after the run: the process table gives its room back even when its lock was busy, the language-model service computes with several threads (8 threads are five times faster), and the TPM test copes with a busy build machine – built, still to be confirmed on the device. Open: Tor did not get through on the device while another machine on the same network did – Tor now writes why each connection failed.",
            "Im Durchgang vom 12.12. abends am Beelink: 85 von 204 Punkten bestanden, 4 mit Fehler, 115 noch offen – [Stand am Gerät](/status/#device). Neu belegt: der Grenztest unter KVM mit 16 Kernen ohne abgewiesene Speicherfreigabe, Kamera C920 und USB-Stick erkannt, das Lieferungsmedium mit gültiger Signatur. Nach dem Durchgang behoben: die Prozesstabelle gibt ihren Platz auch zurück, wenn ihre Sperre belegt war, der Sprachmodell-Dienst rechnet mit mehreren Fäden (8 Fäden sind fünfmal so schnell), und die TPM-Prüfung verträgt einen ausgelasteten Bau-Rechner – gebaut, am Gerät noch zu bestätigen. Offen: Tor kam am Gerät nicht durch, ein anderer Rechner im selben Netz schon – Tor schreibt jetzt, woran jede Verbindung scheitert.")},
    {"date": "2026-12-12",
     "h": L("الجولة الثانية من فحص العتاد: SSH عبر Wi‑Fi وصدّ الهجمات على الجهاز", "Second round of the hardware check: SSH over Wi-Fi and attacks fended off on the device", "Zweiter Durchgang der Hardware-Prüfung: SSH über WLAN und abgewehrte Angriffe am Gerät"),
     "p": L("في جولة 2026-12-12 على Beelink نجح 80 من 204 بنود، و7 بخطأ، و117 ما زالت مفتوحة (معظمها ينتظر شخصاً أمام الجهاز) – [الحال على الجهاز](/status/#device). ومما ثبت حديثاً على الجهاز: يصل SSH إلى الجهاز عبر Wi‑Fi، ويعيد Wi‑Fi الاتصال وحده (14.9 ميغابايت/ث تنزيلاً)، وتبقى سلسلة التحقق في السجل دون انقطاع جديد، وتصدّ النواة هجمات اختبار الحدود الأربع، وملف واحد حتى 321 غيغابايت دون خطأ. وأُصلح بعد الجولة: جدول العمليات يعيد مساحته بعد سيل من العمليات، وأداة اختبار TPM لم تعد تنتظر ساعات – مبنيان، وينتظران التأكيد على الجهاز. ومفتوح: تحرير مرفوض واحد للذاكرة تحت KVM (التشخيص مبني)، وTor لم يصل على الجهاز («الاتصال يبدو مُرشَّحاً»)، والفحص المقابل على الشبكة نفسها مفتوح.",
            "In the run of 2026-12-12 on the Beelink, 80 of 204 items passed, 7 had an error and 117 are still open (most wait for a person at the device) – [state on the device](/status/#device). Newly proven on the device: SSH reaches the device over Wi-Fi, Wi-Fi joins again by itself (14.9 MB/s down), the log's check chain holds without a new break, the kernel fends off the four attacks of the limits test, and one file up to 321 GB without an error. Fixed after the run: the process table gives its room back after a flood of processes, and the TPM test helper no longer waits for hours – both built, still to be confirmed on the device. Open: one refused free of memory under KVM (diagnosis built), and Tor did not get through on the device (“connection seems filtered”); the counter-check on the same network is open.",
            "Im Durchgang vom 12.12. am Beelink: 80 von 204 Punkten bestanden, 7 mit Fehler, 117 noch offen (die meisten warten auf eine Person am Gerät) – [Stand am Gerät](/status/#device). Neu am Gerät belegt: SSH erreicht das Gerät über WLAN, das WLAN tritt von selbst wieder bei (14,9 MB/s herunter), die Prüfkette des Protokolls hält ohne neuen Bruch, der Kern wehrt die vier Angriffe des Grenztests ab, und eine Datei bis 321 GB ohne Fehler. Nach dem Durchgang behoben: die Prozesstabelle gibt nach einer Prozessflut ihren Platz zurück, und das TPM-Prüfwerkzeug wartet nicht mehr stundenlang – beides gebaut, am Gerät noch zu bestätigen. Offen: eine abgewiesene Speicherfreigabe unter KVM (Diagnose gebaut), und Tor kam am Gerät nicht durch („Verbindung scheint gefiltert“); die Gegenprobe im selben Netz steht aus.")},
    {"date": "2026-12-12",
     "h": L("هاجِم Ultar: دعوة مفتوحة للناس ولوكلاء الذكاء الاصطناعي", "Attack Ultar: an open invitation to people and AI agents", "Ultar angreifen: eine offene Einladung an Menschen und KI-Agenten"),
     "p": L("حاول أن تخترق نظامنا، ونحن نأذن لك: في نسخة اختبار على حاسوبك، دون إنترنت. وينطبق ذلك على وكلاء الذكاء الاصطناعي مثل Claude. تجد القواعد ونصّ تكليف جاهزاً في [اختبار الاختراق](/security/test/). ومعه مقارنة تهاجم Ultar وUbuntu 26.04 بالهجمات نفسها وتكتب ما يراه المهاجم.",
            "Try to break into our system, with our permission: in a test instance on your own computer, without the internet. That goes for AI agents such as Claude too. The rules and a ready-made prompt are on [Attack test](/security/test/). With it comes a comparison that attacks Ultar and Ubuntu 26.04 with the same attacks and writes down what an attacker sees.",
            "Brechen Sie bei uns ein, wir erlauben es Ihnen: in einer Testinstanz auf Ihrem eigenen Rechner, ohne Internet. Das gilt auch für KI-Agenten wie Claude. Regeln und einen fertigen Prompt gibt es unter [Angriffstest](/security/test/). Dazu kommt ein Vergleich, der Ultar und Ubuntu 26.04 mit denselben Angriffen prüft und aufschreibt, was ein Angreifer sieht.")},
    {"date": "2026-12-11",
     "h": L("فحص العتاد وفق قائمة، وWi‑Fi مع البيانات، وصلاحيات أقل للخدمات", "Hardware check along a checklist, Wi-Fi with data, fewer rights for services", "Hardware-Prüfung nach Prüfliste, WLAN mit Daten und weniger Rechte für Dienste"),
     "p": L("على Beelink يجري فحص العتاد وفق قائمة من 204 بنود: في جولة 2026-12-11 نجح 71، و14 بخطأ، و119 ما زالت مفتوحة – [الحال على الجهاز](/status/#device). ومما ثبت حديثاً: تنقل Wi‑Fi البيانات (13.0 ميغابايت/ث تنزيلاً و8.8 رفعاً، وSSH عبر Wi‑Fi)، وتعمل تطبيقات النظام الخمسة عشر كلها، وصلاحيات الخدمات ودخول المطوّر صحيحة على الجهاز أيضاً. وفي البرمجيات: الخدمات تعمل دون صلاحية الجذر، وجلسات SSH دون صلاحيات النظام ومطفأة افتراضياً، وجدار ناري يحجب الاتصال الصادر، وfuzzing موجّه بالتغطية (المرحلتان 5 و6 من خطة المعالجة، مثبَتتان في CI). وجديد أيضاً: ملاحظات PDF والتوقيع الرقمي، والطباعة عبر IPP، وألسنة الطرفية، وتسجيل الدخول بحساب عملاء KM مع أجهزتك في البوابة – مبنية ومختبَرة على Linux، ولم تصل في إصدار بعد. ويبقى تقييمنا 6 من 10 لأن main كان أحمر كثيراً بعد تغييرات الكود.",
            "On the Beelink the hardware check is running along a checklist of 204 items: in the run of 2026-12-11, 71 passed, 14 had an error and 119 are still open – [state on the device](/status/#device). Newly proven: Wi-Fi carries data (13.0 MB/s down, 8.8 MB/s up, SSH over Wi-Fi), all 15 system apps start, and the rights of services and developer access hold on the device too. In the software: services run without root, SSH sessions without system rights and off by default, a firewall that blocks outgoing traffic, and coverage-guided fuzzing (phases 5 and 6 of the remediation plan, proven in CI). Also new: PDF notes and digital signatures, printing over IPP, terminal tabs, and signing in with the KM customer account with your devices in the portal – built and tested on Linux, not yet in a release. Our score stays at 6 of 10 because main was often red after code changes.",
            "Am Beelink läuft die Hardware-Prüfung nach einer Prüfliste mit 204 Punkten: im Durchgang vom 11.12. 71 bestanden, 14 mit Fehler, 119 noch offen – [Stand am Gerät](/status/#device). Neu belegt: WLAN überträgt Daten (13,0 MB/s herunter, 8,8 MB/s hoch, SSH über WLAN), alle 15 System-Apps starten, und die Rechte von Diensten und Entwicklerzugang stimmen auch am Gerät. In der Software: Dienste laufen ohne root, SSH-Sitzungen ohne Systemrechte und standardmäßig aus, eine Brandmauer mit Sperren nach außen und abdeckungsgesteuertes Fuzzing (Phasen 5 und 6 des Behebungsplans, in der CI belegt). Dazu neu: PDF-Anmerkungen und digitale Signatur, Drucken über IPP, Terminal-Tabs und die Anmeldung mit dem KM-Kundenkonto samt Ihren Geräten im Portal – gebaut und unter Linux geprüft, noch in keiner Ausgabe. Unsere Bewertung bleibt 6 von 10, weil main nach Code-Änderungen oft rot war.")},
    {"date": "2026-12-10",
     "h": L("أول فحص للعتاد على Beelink", "The first hardware check on the Beelink", "Erste Hardware-Prüfung am Beelink"),
     "p": L("عمل Ultar OS 0.9.5 مباشرة على Beelink GTi15 Ultra: جاهز بعد 2.4–2.8 ثانية، وحماية DMA مع إعادة توجيه المقاطعات لـ31 جهازاً دون أي خطأ، والشبكة السلكية بسرعة 10 غيغابت/ث، ونواة الرسوميات وبرنامج Wi‑Fi الثابت يعملان، والانضمام إلى Wi‑Fi بـWPA2، وملفات حتى 2000 ميغابايت، و14 من 15 تطبيقاً للنظام. ما زال مفتوحاً: مرور البيانات عبر Wi‑Fi، وTor في المتصفح، وSecure Boot مفعّلاً، والتثبيت، والتحديث، والإدخال، والصوت – [كل النتائج](/status/).",
            "Ultar OS 0.9.5 ran directly on the Beelink GTi15 Ultra: ready after 2.4–2.8 s, DMA protection with interrupt remapping for 31 devices without a single fault, the wired network at 10 Gbit/s, the graphics core and the Wi-Fi firmware run, Wi-Fi sign-in with WPA2, files up to 2000 MiB and 14 of 15 system apps. Still open: data over Wi-Fi, Tor in the browser, Secure Boot on, installation, update, input and sound – [all results](/status/).",
            "Ultar OS 0.9.5 lief direkt auf dem Beelink GTi15 Ultra: bereit nach 2,4–2,8 s, DMA-Schutz mit Unterbrechungs-Umleitung für 31 Geräte ohne einen Fehler, Kabelnetz mit 10 Gbit/s, Grafikkern und WLAN-Firmware laufen, Anmeldung im WLAN mit WPA2, Dateien bis 2000 MiB und 14 von 15 System-Apps. Offen sind der Datenverkehr über WLAN, Tor im Browser, Secure Boot an, Installation, Update, Eingabe und Ton – [alle Ergebnisse](/status/).")},
    {"date": "2026-12-10",
     "h": L("ما قبل الإنتاج: تحصين مُثبَت وتقييم صادق", "Pre-production: proven hardening and an honest score", "Pre-Production: belegte Härtung und ehrliche Bewertung"),
     "p": L("منذ 6 ديسمبر نعمل نحو هدف «جاهز لما قبل الإنتاج»: كل المتطلبات البرمجية مكتملة ومختبَرة آلياً قبل أن يبدأ فحص العتاد. أُثبت حديثاً في المحاكي (CI): كود النواة لا يكون قابلاً للكتابة والتنفيذ معاً (W^X)، وSMEP/SMAP إلزاميان، وتوقّف النواة له حالة محددة مع سجلّ للعطل، وسلسلة الإقلاع بمفاتيح Secure Boot خاصة بنا وشهادة مفتاح فرعي، وحماية من النسخ الأقدم عبر TPM، وبناء قابل للتكرار. تقييمنا: 6 من 10 – [أين نقف](/status/). وجديد في الموقع: [لماذا Ultar](/why/) مع المقارنة بالأنظمة الأخرى.",
            "Since 6 December we have been working towards PRE-PRODUCTION-READY: every software requirement done and tested automatically before the hardware check begins. Newly proven in the emulator (CI): kernel code is never writable and executable at once (W^X), SMEP/SMAP are required, a kernel stop ends in a defined state with a crash record, the start chain uses our own Secure Boot keys and a sub-key certificate, a TPM blocks older versions, and builds are reproducible. Our score: 6 of 10 – [where we stand](/status/). New on this site: [Why Ultar](/why/) with the comparison to other systems.",
            "Seit dem 06.12. arbeiten wir auf die Stufe „Pre-Production-reif“ hin: alle Software-Anforderungen erfüllt und automatisch geprüft, bevor die Hardware-Prüfung beginnt. Neu im Emulator (CI) belegt: Kern-Code ist nie zugleich beschreib- und ausführbar (W^X), SMEP/SMAP sind Pflicht, ein Kernstopp endet in einem festen Zustand mit Absturzprotokoll, die Startkette nutzt eigene Secure-Boot-Schlüssel und ein Unterschlüssel-Zertifikat, ein TPM sperrt ältere Fassungen, und die Bauten sind reproduzierbar. Unsere Bewertung: 6 von 10 – [wo wir stehen](/status/). Neu auf dieser Seite: [Warum Ultar](/why/) mit dem Vergleich zu anderen Systemen.")},
    {"date": "2026-12-05",
     "h": L("الإصدار 0.9.0 كتحديث للنظام، وجديد Beelink", "Release 0.9.0 as a system update, and news from the Beelink", "Ausgabe 0.9.0 als Systemaktualisierung und Neues vom Beelink"),
     "p": L("صدر Ultar OS 0.9.0 كتحديث موقّع للنظام: الإعدادات ← تحديث النظام (انظر [صفحة التحديث](/update/))؛ أما صورة التثبيت المتاحة للتنزيل فما زالت 0.8.3 حالياً. وما يلي هو حال التطوير اليوم ويصل مع إصدار لاحق. بالقياس على Beelink GTi15 Ultra: تبقى النواة في وضع الخمول ساكنة نحو 97% من الوقت على 16 نواة (وفي المحاكي نحو 99.8%، وكانت نحو 37%). وعلى الجهاز تعمل أقراص NVMe بالمقاطعات (MSI-X)، وحماية الذاكرة VT‑d مفعّلة بوحدتيها، ووحدة رسوميات Intel تبدأ مباشرة على الجهاز، واختُبر عليه تسليم الملفات المفتوحة إلى التطبيقات وتشغيل مهام الحساب في خلية خاصة. بطاقة Wi‑Fi ‏BE200: أُصلح خطأ في تبادل المفاتيح، وبُني تفضيل نطاق 5 جيجاهرتز و802.11ac بعرض 80 ميجاهرتز – والاختبار على الجهاز لم يُجرَ بعد. البلوتوث: يُحمَّل برنامجه، وبُنيت طبقته للوحة المفاتيح والفأرة، ونجح اقتران واحد على الجهاز؛ والإثبات بلوحة مفاتيح وفأرة حقيقيتين ما زال ناقصاً، والصوت عبر البلوتوث يأتي لاحقاً. الإعدادات تعرض Wi‑Fi والشبكة السلكية منفصلتين (مبني ولم يُختبر بعد على الجهاز). والتثبيت صار عبر الواجهة الرسومية فقط: أُزيل برنامج التثبيت القديم من النواة (مختبَر في المحاكي). وحدة NPU: التعريف والواجهة البرمجية يعملان بعتاد حقيقي ممرَّر إلى المحاكي، والحساب عليها لم يعمل بعد. قيد التحضير: تسجيل الدخول إلى حساب Ultar بحساب عملاء KM برمز أو رمز QR (انظر [حساب Ultar](/account/)). ونعمل على مسار حساب خاص بنا لنماذج الذكاء الاصطناعي على معالج الرسوميات؛ اختُبر على حاسوب اختبار ولم يُدمج بعد في النظام. وبعد مراجعة أمنية أجريناها زِيد تحصين النظام. وبيئة تشغيل تطبيقات Android تعمل في المحاكي على نواة Ultar؛ والتجربة بتطبيق حقيقي لم تُجرَ بعد.",
            "Ultar OS 0.9.0 is published as a signed system update: Settings → System update (see the [update page](/update/)); the installer image for download stays 0.8.3 for now. What follows is the state of development today and arrives with a later release. Measured on the Beelink GTi15 Ultra: when idle, the kernel rests about 97 % of the time across 16 cores (in the emulator about 99.8 %, about 37 % before). On the device the NVMe disks work with interrupts (MSI-X), VT-d memory protection is on with both units, the Intel graphics core starts directly on the device, and handing open files to apps and running compute jobs in a cell of their own are tested there. Wi-Fi (BE200): a fault in the key exchange is fixed, and the preference for 5 GHz and 802.11ac with 80 MHz are built – the test on the device is still to come. Bluetooth: the firmware loads, the stack for keyboard and mouse is built and one pairing succeeded on the device; the proof with a real keyboard and mouse is still missing, and sound over Bluetooth comes later. Settings show Wi-Fi and cable separately (built, not yet tested on the device). Installation now goes through the graphical interface only: the old installer inside the kernel is removed (tested in the emulator). The NPU: driver and interface run with passed-through hardware in the emulator; computing on it does not work yet. In preparation: signing in to the Ultar account with the KM customer account by code or QR code (see [Ultar account](/account/)). We are also working on our own inference path for AI models on the graphics chip; it is tested on a test computer and not yet built into the system. After a security review of our own, the system was hardened further. The runtime for Android apps runs in the emulator on the Ultar kernel; the test with a real app is still to come.",
            "Ultar OS 0.9.0 ist als signierte Systemaktualisierung veröffentlicht: Einstellungen → Systemaktualisierung (siehe [Aktualisieren](/update/)); das Installationsabbild zum Herunterladen bleibt vorerst 0.8.3. Was folgt, ist der Stand der Entwicklung von heute und kommt mit einer späteren Ausgabe. Am Beelink GTi15 Ultra gemessen: im Leerlauf ruht der Kern rund 97 % der Zeit über 16 Kerne (im Emulator rund 99,8 %, vorher rund 37 %). Am Gerät arbeiten die NVMe-Platten mit Unterbrechungen (MSI-X), der Speicherschutz VT-d ist mit beiden Einheiten ein, der Intel-Grafikkern startet direkt am Gerät, und die Übergabe geöffneter Dateien an Apps sowie Rechenaufgaben in einer eigenen Zelle sind dort geprüft. WLAN (BE200): ein Fehler im Schlüsselaustausch ist behoben, die Bevorzugung von 5 GHz und 802.11ac mit 80 MHz sind gebaut – der Test am Gerät steht aus. Bluetooth: die Firmware wird geladen, der Stack für Tastatur und Maus ist gebaut, eine Kopplung ist am Gerät gelungen; der Beleg mit echter Tastatur und Maus fehlt noch, Ton über Bluetooth kommt später. Die Einstellungen zeigen WLAN und Kabel getrennt (gebaut, am Gerät noch nicht geprüft). Installiert wird nur noch über die grafische Oberfläche: der alte Installer im Kern ist entfernt (im Emulator geprüft). Die NPU: Treiber und Schnittstelle laufen über durchgereichte Hardware im Emulator, gerechnet wird darauf noch nicht. In Vorbereitung: die Anmeldung am Ultar-Konto mit dem KM-Kundenkonto über Code oder QR-Code (siehe [Ultar-Konto](/account/)). Außerdem arbeiten wir an einem eigenen Rechenweg für KI-Modelle auf dem Grafikchip; er ist auf einem Testrechner geprüft und noch nicht ins System eingebaut. Nach einer eigenen Sicherheitsprüfung wurde das System weiter gehärtet. Die Laufzeit für Android-Apps läuft im Emulator auf dem Ultar-Kern; der Test mit einer echten App steht noch aus.")},
    {"date": "2026-11-30",
     "h": L("شاشة ثانية ومحطة توصيل USB‑C على Beelink", "Second screen and USB-C dock on the Beelink", "Zweiter Bildschirm und USB-C-Dock am Beelink"),
     "p": L("تعريف Intel الرسومي يعمل الآن افتراضياً مع حماية عند الإقلاع، ويشغّل شاشة ثانية عبر DisplayPort أو HDMI، حتى عند توصيلها أثناء التشغيل. يتعرّف Ultar على منفذ USB في محطة توصيل USB‑C وعلى الكاميرا الموصولة بها. تعريف USB4/Thunderbolt الخاص بنا يقرأ موجّه المضيف؛ تسريع الرسوميات ووحدة NPU ما زالا قيد العمل.",
            "Our Intel graphics driver is now on by default, with a guard at start, and drives a second screen over DisplayPort or HDMI, also when it is plugged in while running. Ultar recognises the USB hub of a USB-C dock and the camera attached to it. Our own USB4/Thunderbolt driver reads the host router; graphics acceleration and the NPU are still in progress.",
            "Unser Intel-Grafiktreiber ist jetzt standardmäßig ein, mit einer Startwache, und betreibt einen zweiten Bildschirm über DisplayPort oder HDMI, auch wenn er im Betrieb eingesteckt wird. Ultar erkennt den USB-Hub eines USB-C-Docks und die Kamera daran. Unser eigener USB4/Thunderbolt-Treiber liest den Host-Router; Grafikbeschleunigung und NPU sind noch in Arbeit.")},
    {"date": "2026-11-30",
     "h": L("Ultar OS يقلع مباشرة على جهاز حقيقي", "Ultar OS starts directly on real hardware", "Ultar OS startet direkt auf echter Hardware"),
     "p": L("على Beelink GTi15 Ultra تصبح النواة جاهزة بعد أقل من أربع ثوانٍ، وتظهر شاشة القفل بعد نحو خمس ثوانٍ. تعريف Intel الرسومي الخاص بنا يتسلّم الشاشة، وبرنامج بطاقة Wi‑Fi ‏(BE200) يعمل الآن عبر تعريفنا – الاتصال بالشبكات اللاسلكية هو الخطوة التالية. وتتحرك الفأرة كما في Windows، وتطلب قائمة التشغيل في شاشة الدخول تأكيداً قبل الإيقاف.",
            "On the Beelink GTi15 Ultra the kernel is ready in under four seconds and the lock screen appears after about five. Our own Intel graphics driver takes over the screen, and the firmware of the Wi-Fi card (BE200) now runs through our driver – connecting to wireless networks is the next step. The mouse moves as on Windows, and the power menu on the sign-in screen asks before switching off.",
            "Auf dem Beelink GTi15 Ultra ist der Kern nach weniger als vier Sekunden bereit, der Sperrbildschirm erscheint nach etwa fünf. Unser eigener Intel-Grafiktreiber übernimmt den Bildschirm, und die Firmware der WLAN-Karte (BE200) läuft jetzt über unseren Treiber – das Verbinden mit Funknetzen ist der nächste Schritt. Die Maus bewegt sich wie unter Windows, und das Ein/Aus-Menü der Anmeldung fragt vor dem Ausschalten nach.")},
    {"date": "2026-11-28",
     "h": L("تشفير البيانات وSSH وشبكة USB‑C على نواة Ultar", "Data encryption, SSH and USB-C networking on the Ultar kernel", "Datenverschlüsselung, SSH und USB-C-Netz auf dem Ultar-Kern"),
     "p": L("برنامج التثبيت يشفّر قسم البيانات بعبارة مرور، ويطلبها النظام عند الإقلاع بشاشة فتح رسومية. خادم SSH مكتوب بلغة Rust يعمل مباشرة على نواتنا (مفاتيح فقط)، والاتصال بالشبكة عبر كابل USB‑C يعمل. وتُطبَّق اللغة والمظهر وحجم النص فوراً دون إعادة تشغيل.",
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
    {"h": L("جهازك ملكك.", "Your device is yours.", "Ihr Gerät gehört Ihnen."),
     "p": L("لا إعلانات، ولا تتبّع، ولا برامج مخفية. ولا يعمل عليه شيء دون علمك.",
            "No ads, no tracking, no hidden software. Nothing runs on it without you knowing.",
            "Keine Werbung, kein Tracking, keine versteckte Software. Nichts läuft darauf ohne Ihr Wissen.")},
    {"h": L("بياناتك تبقى عندك.", "Your data stays with you.", "Ihre Daten bleiben bei Ihnen."),
     "p": L("لا تغادر الجهاز إلا حين تسمح أنت. والتشخيص والموقع مطفآن من البداية.",
            "It leaves the device only when you allow it. Diagnostics and location are off from the start.",
            "Sie verlassen das Gerät nur, wenn Sie es erlauben. Diagnose und Standort sind von Anfang an aus.")},
    {"h": L("لكل تحديث طريق عودة.", "Every update has a way back.", "Jedes Update hat einen Rückweg."),
     "p": L("يُجهَّز إلى جانب نظامك العامل. وإن فشل، عاد جهازك وحده إلى السابق.",
            "It is set up next to your running system. If it fails, your device returns to the previous one by itself.",
            "Es wird neben Ihrem laufenden System eingerichtet. Geht es schief, kehrt Ihr Gerät von selbst zum vorigen zurück.")},
    {"h": L("التطبيقات تسأل أولاً.", "Apps have to ask.", "Apps müssen fragen."),
     "p": L("الكاميرا والشبكة والمجلدات بإذنك فقط. والسؤال من النظام، لا من التطبيق.",
            "Camera, network and folders only with your permission. The question comes from the system, not from the app.",
            "Kamera, Netz und Ordner nur mit Ihrer Erlaubnis. Die Frage kommt vom System, nicht von der App.")},
    {"h": L("يعمل دون إنترنت.", "It works without the internet.", "Es geht ohne Internet."),
     "p": L("التثبيت والتعريفات وعملك اليومي لا تحتاج إلى اتصال ولا إلى حساب.",
            "Installation, drivers and your daily work need no connection and no account.",
            "Installation, Treiber und Ihre tägliche Arbeit brauchen weder Verbindung noch Konto.")},
    {"h": L("المساعد يعمل عندك.", "The helper works on your device.", "Der Helfer arbeitet bei Ihnen."),
     "p": L("يفكّر بنموذج على جهازك. ولا يحذف ولا يرسل شيئاً إلا إذا قلت نعم.",
            "It thinks with a model right there. It deletes and sends nothing unless you say yes.",
            "Er denkt mit einem Modell auf Ihrem Gerät. Ohne Ihr Ja löscht und sendet er nichts.")},
    {"h": L("نظام صغير، وأنت تختار الباقي.", "A small system, and you choose the rest.", "Ein kleines System, den Rest wählen Sie."),
     "p": L("ما تريده تضيفه من المتجر. وما لا يعجبك تزيله مع بياناته.",
            "Add what you want from the store. What you don't like, you remove together with its data.",
            "Was Sie möchten, holen Sie aus dem Store. Was Ihnen nicht gefällt, entfernen Sie samt Daten.")},
    {"h": L("ولا تحتاج إلى تصديقنا.", "And you need not take our word.", "Und glauben müssen Sie uns nichts."),
     "p": L("كل تنزيل موقّع وتستطيع فحصه. ومن يريد أن يهاجم نظامنا، نعطيه الإذن.",
            "Every download is signed and you can check it. Whoever wants to attack our system gets our permission.",
            "Jeder Download ist signiert und lässt sich nachprüfen. Wer unser System angreifen will, bekommt von uns die Erlaubnis.")},
]

STRENGTHS = [
    {"h": L("أساس كتبناه بأيدينا", "A foundation of its own", "Ein eigenes Fundament"), "ev": "dev",
     "p": L("ليس Ultar OS نسخة معدّلة من Linux. الذاكرة والعمليات والملفات والشبكة والتعريفات مكتوبة بلغة Rust، وهي لغة تمنع أصنافاً كاملة من أخطاء الذاكرة قبل أن تقع. وكل استثناء (`unsafe`) في النواة معلَّل في الشيفرة.",
            "Ultar OS is not a reworked Linux. Memory, processes, files, network and drivers are written in Rust, a language that stops whole classes of memory errors before they happen. Every exception to that (`unsafe`) in the kernel is justified in the code.",
            "Ultar OS ist kein umgebautes Linux. Speicher, Prozesse, Dateien, Netz und Treiber sind in Rust geschrieben, einer Sprache, die ganze Klassen von Speicherfehlern gar nicht erst zulässt. Jede Ausnahme davon (`unsafe`) ist im Kern begründet."),
     "src": L("الإثبات: يعمل على Beelink GTi15 Ultra – حماية النواة، و24 تعريفاً، و40 دقيقة دون انهيار، 2026-12-11؛ وفي CI بالمحاكي", "Proof: runs on the Beelink GTi15 Ultra – kernel protection, 24 drivers, 40 minutes without a crash, 2026-12-11; and in the emulator CI", "Beleg: läuft am Beelink GTi15 Ultra – Kern-Schutz, 24 Treiber, 40 Minuten ohne Absturz, 11.12.2026; dazu die Emulator-CI")},
    {"h": L("كل تطبيق في غرفته", "Apps mind their own business", "Apps bleiben unter sich"), "ev": "dev",
     "p": L("لا يستطيع تطبيق أن ينظر في ملفاتك أو كلمات مرورك أو في تطبيقات أخرى. له مستخدم خاص، ونظرة خاصة على القرص، وشبكة خاصة. وما زاد على ذلك يحتاج إلى موافقتك.",
            "An app cannot look into your files, your passwords or other apps. It has a user of its own, its own view of the disk and its own network. Anything beyond that takes your yes.",
            "Eine App kann nicht in Ihre Dateien, Ihre Kennwörter oder andere Apps schauen. Sie hat einen eigenen Benutzer, einen eigenen Blick auf die Platte und ein eigenes Netz. Alles Weitere braucht Ihr Ja."),
     "src": L("الإثبات: اختبارات الخلايا والصلاحيات وصلاحيات الخدمات على الجهاز، 2026-12-11؛ واختبارات الشبكة والهجوم في CI", "Proof: cell and rights tests and service rights on the device, 2026-12-11; network and attack tests in CI", "Beleg: Zellen- und Rechtetests und Dienst-Rechte am Gerät, 11.12.2026; Netz- und Angriffstests in der CI")},
    {"h": L("تحديث معه تذكرة عودة", "Updates with a return ticket", "Updates mit Rückfahrkarte"), "ev": "dev",
     "p": L("يُكتب الإصدار الجديد في نسخة ثانية ويقلع على سبيل التجربة. إن فشل ثلاث مرات، يعود السابق وحده. وبياناتك محفوظة بعيداً عن كليهما.",
            "The new version goes into a second copy and starts on trial. If it fails three times, the previous one is back by itself. Your data is kept apart from both.",
            "Die neue Version kommt in eine zweite Kopie und startet auf Probe. Klappt es dreimal nicht, läuft von selbst wieder die vorige. Ihre Daten liegen getrennt von beiden."),
     "src": L("الإثبات: على Beelink GTi15 Ultra بتحديث أتلفناه عمداً، 2026-12-24 (صورة مخبرية، 64 فحصاً)؛ واختبار A/B في CI", "Proof: on the Beelink GTi15 Ultra with an update broken on purpose, 2026-12-24 (laboratory image, 64 checks); plus the A/B test in CI", "Beleg: am Beelink GTi15 Ultra mit einem absichtlich zerstörten Update, 24.12.2026 (Laborabbild, 64 Prüfungen); dazu der A/B-Test in der CI")},
    {"h": L("لا شيء يقلع دون فحص", "Nothing starts unchecked", "Nichts startet ungeprüft"), "ev": "dev",
     "p": L("من أول أمر بعد التشغيل تفحص كل مرحلة ما بعدها. وما يُعبث به لا يُنفَّذ. ولا يستطيع أحد أن يدسّ لك إصداراً قديماً بثغرات معروفة.",
            "From the first instruction after power-on, each stage checks the next. Anything that has been tampered with does not run. Nor can anyone slip you an older version with known holes.",
            "Vom ersten Befehl nach dem Einschalten an prüft jede Stufe die nächste. Was jemand am System verändert hat, läuft nicht. Auch eine ältere Version mit bekannten Lücken lässt sich Ihnen nicht unterschieben."),
     "src": L("الإثبات: على Beelink GTi15 Ultra رفض الجهاز محمّلاً غير موقّع ومحمّلاً موقّعاً بمفتاح غريب، ورفض إصداراً أقدم (2026-12-24، مفتاح فحص)؛ وفي CI ‏45 فحصاً لـSecure Boot و21 لصورة الإقلاع", "Proof: the Beelink GTi15 Ultra refused an unsigned and a foreign-signed loader and an older version (2026-12-24, test key); plus 45 Secure Boot checks and 21 for the boot image in CI", "Beleg: der Beelink GTi15 Ultra wies einen unsignierten und einen fremd signierten Lader ab und lehnte eine ältere Version ab (24.12.2026, Prüfschlüssel); dazu 45 Prüfungen zu Secure Boot und 21 zum Startabbild in der CI")},
    {"h": L("انهيار تعريف ليس انهيار النظام", "A crashed driver is not a crashed computer", "Ein Treiberabsturz ist kein Systemabsturz"), "ev": "dev",
     "p": L("تعمل تعريفات Wi‑Fi وUSB والصوت والشبكة كبرامج منفصلة، لا يصل كل منها إلا إلى ذاكرته. إن سقط أحدها أعاد Ultar ضبط العتاد وشغّل التعريف من جديد. والعتاد الذي لا يقبل إعادة الضبط يبقى محجوباً حتى إعادة التشغيل.",
            "The Wi-Fi, USB, sound and network drivers run as separate programs, and each reaches only its own memory. If one goes down, Ultar resets the hardware and starts the driver again. Hardware that cannot be reset stays blocked until the next restart.",
            "Die Treiber für WLAN, USB, Ton und Netz laufen als eigene Programme, und jeder erreicht nur seinen eigenen Speicher. Fällt einer aus, setzt Ultar die Hardware zurück und startet ihn neu. Hardware ohne Reset bleibt bis zum Neustart gesperrt."),
     "src": L("الإثبات: على Beelink GTi15 Ultra – أنهينا كل تعريف وأوقفنا DMA عمداً، ثم عاد كل شيء وحده (2026-12-19)", "Proof: on the Beelink GTi15 Ultra – every driver killed and DMA stopped on purpose, then back by itself (2026-12-19)", "Beleg: am Beelink GTi15 Ultra – jeder Treiber beendet und DMA absichtlich gestoppt, danach von selbst wieder da (19.12.2026)")},
    {"h": L("مساعد يستأذن", "A helper that asks first", "Ein Helfer, der zuerst fragt"), "ev": "lab",
     "p": L("يفكّر بنموذج على جهازك، وهو مطفأ حتى تشغّله، ولا يملك إلا القدرات التي سمحت بها. ولا يستطيع توسيعها بنفسه. أما الإرسال والحذف والدفع فيسألك عنها النظام في نافذته.",
            "It thinks with a model on your device, stays off until you switch it on and has only the abilities you allowed. It cannot widen them itself. For sending, deleting and paying, the system asks you in its own window.",
            "Er denkt mit einem Modell auf Ihrem Gerät, bleibt aus, bis Sie ihn einschalten, und kann nur, was Sie erlaubt haben. Erweitern kann er das nicht selbst. Vor dem Senden, Löschen und Bezahlen fragt Sie das System in seinem eigenen Fenster."),
     "src": L("الإثبات: 84 محاولة لدسّ أوامر له دون أي فعل حسّاس بلا موافقة (Linux، ‏2026-12-23)؛ وعلى الجهاز يجيب النموذج المحلي", "Proof: 84 attempts to smuggle in orders, no sensitive action without a yes (Linux, 2026-12-23); on the device the local model answers", "Beleg: 84 Versuche, ihm Befehle unterzuschieben, keine heikle Handlung ohne Ja (Linux, 23.12.2026); am Gerät antwortet das lokale Modell")},
    {"h": L("برامج Ubuntu تأتي معك", "Programs from Ubuntu move in", "Programme aus Ubuntu ziehen mit ein"), "ev": "ci",
     "p": L("انقر ملف `.deb` من Ubuntu 26.04 وثبّته. يعمل البرنامج في خليته، دون صلاحيات النظام، ودون شبكة في البداية. ولبرامج Windows قسم يعتمد على Wine؛ ويعمل فيه 7‑Zip في المحاكي.",
            "Click a `.deb` file from Ubuntu 26.04 and install it. The program runs in its own cell, without system rights and at first without a network. For Windows programs there is an area based on Wine; 7-Zip runs there in the emulator.",
            "Eine `.deb`-Datei aus Ubuntu 26.04 anklicken und installieren. Das Programm läuft in seiner eigenen Zelle, ohne Systemrechte und anfangs ohne Netz. Für Windows-Programme gibt es einen Bereich auf Basis von Wine; 7-Zip läuft dort im Emulator."),
     "src": L("الإثبات: التثبيت والتشغيل ولقطة الشاشة والإزالة في CI", "Proof: install, start, screenshot, removal in CI", "Beleg: Installieren, Starten, Bildschirmfoto, Entfernen in der CI")},
    {"h": L("العربية هنا في بيتها", "Arabic is at home here", "Arabisch ist hier zu Hause"), "ev": "ci",
     "p": L("يُكتب كل نص بالعربية أولاً: صيغ الجمع الست، ونوافذ من اليمين إلى اليسار، والتاريخ الهجري على شاشة القفل، وبحث لا يعاقبك على التشكيل. ثم تأتي الإنجليزية والألمانية.",
            "Every text is written in Arabic first: the six plural forms, windows from right to left, the Hijri date on the lock screen, a search that forgives missing vowel marks. English and German follow.",
            "Jeder Text entsteht zuerst auf Arabisch: sechs Mehrzahlformen, Fenster von rechts nach links, Hidschri-Datum auf dem Sperrbildschirm, eine Suche, die fehlende Vokalzeichen verzeiht. Englisch und Deutsch folgen."),
     "src": L("الإثبات: لقطات الشاشة في CI واختبارات اللغة", "Proof: CI screenshots and language tests", "Beleg: Bildschirmfotos der CI und Sprachtests")},
    {"h": L("هادئ حين لا تحتاج إليه", "Quiet when you don't need it", "Leise, wenn Sie nichts brauchen"), "ev": "dev",
     "p": L("حين لا تطلب شيئاً تستريح النواة 98.3–99.6% من الوقت، مقيسةً على 16 نواة. كهرباء أقل ومروحة أهدأ.",
            "When you ask nothing of it, the kernel rests 98.3–99.6 % of the time, measured across 16 cores. Less power, a quieter fan.",
            "Wenn Sie nichts von ihm wollen, ruht der Kern 98,3–99,6 % der Zeit, gemessen über 16 Kerne. Weniger Strom, leiserer Lüfter."),
     "src": L("الإثبات: قياسات على الجهاز، 2026-12-10 و2026-12-11", "Proof: measurements on the device, 2026-12-10 and 2026-12-11", "Beleg: Messungen am Gerät, 10. und 11.12.2026")},
    {"h": L("221 ميغابايت لا أكثر", "221 MB and no more", "221 MB, mehr nicht"), "ev": "pub",
     "p": L("هذا حجم التنزيل. حجم Ubuntu 26.04.1 Desktop هو 6.5 غيغابايت. يأتي Ultar ببرامج أقل، وما تريده فوق ذلك تجلبه من المتجر.",
            "That is the size of the download. Ubuntu 26.04.1 Desktop is 6.5 GB. Ultar brings fewer programs; whatever you want on top comes from the store.",
            "So groß ist der Download. Ubuntu 26.04.1 Desktop hat 6,5 GB. Ultar bringt weniger Programme mit; was Sie darüber hinaus möchten, holen Sie aus dem Store."),
     "src": L("المصدر: [قائمة الإصدارات](/releases/) ‏(0.9.10)، releases.ubuntu.com ‏(2026-12-10)", "Source: [list of releases](/releases/) (0.9.10), releases.ubuntu.com (2026-12-10)", "Quelle: [Liste der Ausgaben](/releases/) (0.9.10), releases.ubuntu.com (10.12.2026)")},
]

STATUS_NOW = {
    "ok": [
        L("يقلع مباشرة على Beelink GTi15 Ultra، ومع Secure Boot بمفاتيحنا الخاصة: يعمل الموقّع، ويُرفض ما سواه. ويعمل أيضاً في VMware وQEMU.",
          "Starts directly on the Beelink GTi15 Ultra, also under Secure Boot with our own keys: what is signed runs, everything else is refused. It runs in VMware and QEMU as well.",
          "Startet direkt auf dem Beelink GTi15 Ultra, auch unter Secure Boot mit unseren eigenen Schlüsseln: Signiertes läuft, alles andere wird abgewiesen. Auch in VMware und QEMU läuft es."),
        L("سطح مكتب كامل بالعربية والإنجليزية والألمانية: قائمة بدء فيها بحث يحسب أيضاً، ونوافذ تلتصق بالحواف، وإعدادات سريعة، وشاشة قفل.",
          "A full desktop in Arabic, English and German: a Start menu with a search that also calculates, windows that snap to the edge, quick settings and a lock screen.",
          "Ein vollständiger Desktop auf Arabisch, Englisch und Deutsch: Startmenü mit einer Suche, die auch rechnet, Fenster, die am Rand einrasten, Schnelleinstellungen und Sperrbildschirm."),
        L("تطبيقات من اليوم الأول: الملفات، وUltar Office للنصوص والجداول والعروض، وPDF، والصور، والموسيقى والفيديو، والكاميرا، ومتصفح بمحرّك WebKit، والطرفية.",
          "Apps from day one: files, Ultar Office for documents, spreadsheets and presentations, PDF, pictures, music and video, camera, a browser with the WebKit engine, and a terminal.",
          "Apps ab dem ersten Tag: Dateien, Ultar Office für Texte, Tabellen und Präsentationen, PDF, Bilder, Musik und Video, Kamera, ein Browser mit der Engine WebKit und ein Terminal."),
        L("كل تطبيق في خليته الخاصة: الكاميرا والشبكة والمجلدات بإذنك فقط، والنظام هو من يسألك.",
          "Every app in its own cell: camera, network and folders only with your permission, and it is the system that asks.",
          "Jede App in ihrer eigenen Zelle: Kamera, Netz und Ordner nur mit Ihrer Erlaubnis, und gefragt werden Sie vom System."),
        L("بياناتك مشفّرة منذ التثبيت: بشريحة الجهاز ورمز PIN، أو بعبارة مرور.",
          "Your data is encrypted from the installation on: with the device chip and a PIN, or with a passphrase.",
          "Ihre Daten sind ab der Installation verschlüsselt: mit Gerätechip und PIN oder mit einer Passphrase."),
        L("تعريفات Wi‑Fi وUSB والصوت والشبكة السلكية تعمل خارج النواة: إن تعطّل أحدها، عاد وحده واتصل Wi‑Fi من جديد. والجهاز الذي لا يمكن إعادة ضبطه يبقى محجوباً.",
          "The drivers for Wi-Fi, USB, sound and the wired network run outside the kernel: if one fails, it comes back by itself and the Wi-Fi joins again. A device that cannot be reset stays blocked.",
          "Die Treiber für WLAN, USB, Ton und Kabelnetz laufen außerhalb des Kerns: Fällt einer aus, kommt er von selbst wieder, und das WLAN verbindet sich neu. Ein Gerät, das sich nicht zurücksetzen lässt, bleibt gesperrt."),
        L("كل إصدار يأتي في نسخة ثانية إلى جانب النظام العامل، ومعه طريق للعودة.",
          "Every new version goes into a second copy next to the running system, with a way back.",
          "Jede neue Version kommt in eine zweite Kopie neben dem laufenden System, mit einem Weg zurück."),
    ],
    "new": [
        L("تحصين ما قبل الإنتاج، مُثبَت في المحاكي: W^X في النواة، SMEP/SMAP، توقّف محدد للنواة، سلسلة إقلاع بمفاتيح Secure Boot خاصة، حدّ أدنى عبر TPM ضد النسخ الأقدم، بناء قابل للتكرار، خدمات بلا صلاحية الجذر، جدار ناري يحجب الاتصال الصادر، وfuzzing؛ وحماية النواة وحماية DMA وصلاحيات الخدمات على الجهاز أيضاً – [أين نقف](/status/)", "Pre-production hardening, proven in the emulator: W^X in the kernel, SMEP/SMAP, a defined kernel stop, a start chain with our own Secure Boot keys, a TPM floor against older versions, reproducible builds, services without root, a firewall that blocks outgoing traffic, fuzzing; kernel protection, DMA protection and the rights of services also on the device – [where we stand](/status/)", "Härtung für Pre-Production, im Emulator belegt: W^X im Kern, SMEP/SMAP, definierter Kernstopp, Startkette mit eigenen Secure-Boot-Schlüsseln, TPM-Untergrenze gegen ältere Fassungen, reproduzierbare Bauten, Dienste ohne root, Brandmauer mit Sperren nach außen, Fuzzing; Kern-, DMA-Schutz und Rechte der Dienste auch am Gerät – [wo wir stehen](/status/)"),
        L("برامج Ubuntu ‏(.deb) على نواة Ultar، كلٌّ في خليته: تثبيت وتشغيل وإزالة مختبَرة في المحاكي", "Ubuntu programs (.deb) on the Ultar kernel, each in its own cell: installing, starting and removing tested in the emulator", "Ubuntu-Programme (.deb) auf dem Ultar-Kern, jedes in eigener Zelle: Installieren, Starten und Entfernen im Emulator geprüft"),
        L("مكالمات صوت وصورة مشفّرة من طرف إلى طرف: مكتملة البناء، مع الصوت وكاميرات USB في النواة {{lab}}", "End-to-end encrypted voice and video calls: built and finished, with sound and USB cameras in the kernel {{lab}}", "Ende-zu-Ende verschlüsselte Sprach- und Videoanrufe: fertig gebaut, mit Ton und USB-Kameras im Kern {{lab}}"),
        L("الإقلاع مباشرة على جهاز حقيقي (Beelink GTi15 Ultra): النواة جاهزة بعد 2.4–2.8 ثانية، مع حماية DMA لكل جهاز؛ وفحص العتاد وفق قائمة الفحص جارٍ – [الحال على الجهاز](/status/#device)", "Starting directly on real hardware (Beelink GTi15 Ultra): the kernel is ready after 2.4–2.8 seconds, with DMA protection for every device; the hardware check along the checklist is running – [state on the device](/status/#device)", "Direktstart auf echter Hardware (Beelink GTi15 Ultra): der Kern ist nach 2,4–2,8 Sekunden bereit, mit DMA-Schutz für jedes Gerät; die Hardware-Prüfung nach Prüfliste läuft – [Stand am Gerät](/status/#device)"),
        L("تعريف Intel الرسومي الخاص بنا مفعّل افتراضياً: يتسلّم الشاشة على الجهاز مع اختيار معدّل التحديث (60–144 هرتز)؛ أما HDMI والشاشة الثانية والتوصيل أثناء التشغيل فمبنية ولم تُختبر بعد على الجهاز", "Our own Intel graphics driver on by default: it takes over the screen on the device, with the choice of refresh rate (60–144 Hz); HDMI, a second screen and plugging in while running are built, not yet tested on the device", "Unser eigener Intel-Grafiktreiber standardmäßig ein: übernimmt den Bildschirm am Gerät, mit Wahl der Bildwiederholrate (60–144 Hz); HDMI, zweiter Bildschirm und Einstecken im Betrieb sind gebaut, am Gerät noch nicht geprüft"),
        L("محطة توصيل USB‑C (منفذ USB والكاميرا) على الجهاز؛ وتعريف USB4/Thunderbolt الخاص بنا يقرأ موجّه المضيف ويضبطه – اختُبر بعتاد حقيقي ممرَّر إلى المحاكي، وعلى الجهاز يُتعرَّف عليه ولم يُشغَّل بعد", "USB-C docks (USB hub and camera) on the device; our own USB4/Thunderbolt driver reads and configures the host router – tested with passed-through hardware in the emulator; on the device it is recognised, not yet in use", "USB-C-Docks (USB-Hub und Kamera) am Gerät; unser eigener USB4/Thunderbolt-Treiber liest und konfiguriert den Host-Router – geprüft über durchgereichte Hardware im Emulator; am Gerät wird er erkannt, ist aber noch nicht in Betrieb"),
        L("مثبَت على Beelink: أقراص NVMe بالمقاطعات (MSI-X)، وحماية الذاكرة VT‑d بوحدتيها مع إعادة توجيه المقاطعات، ونواة رسوميات Intel ‏(GuC) تعمل، وبطاقات صوت USB تشغيلاً وتسجيلاً؛ ويعمل برنامج البلوتوث، وتنقل بطاقة Wi‑Fi ‏BE200 البيانات (13.0 ميغابايت/ث تنزيلاً و8.8 رفعاً؛ وبعض الأخطاء قيد الفحص)", "Shown on the Beelink: NVMe disks with interrupts (MSI-X), VT-d memory protection with both units and interrupt remapping, the Intel graphics core (GuC) runs, USB sound cards with playback and recording; the Bluetooth firmware runs, and the BE200 Wi-Fi card carries data (13.0 MB/s down, 8.8 MB/s up; some errors are being investigated)", "Am Beelink belegt: NVMe-Platten mit Unterbrechungen (MSI-X), Speicherschutz VT-d mit beiden Einheiten und Unterbrechungs-Umleitung, der Intel-Grafikkern (GuC) läuft, USB-Tonkarten mit Wiedergabe und Aufnahme; die Bluetooth-Firmware läuft, und die WLAN-Karte BE200 überträgt Daten (13,0 MB/s herunter, 8,8 MB/s hoch; einzelne Fehler werden untersucht)"),
        L("نواة أهدأ في وضع الخمول: بالقياس على الجهاز ساكنة 98.3–99.6% من الوقت (على 16 نواة)، وفي المحاكي نحو 99.8%", "A calmer kernel when idle: measured on the device, at rest 98.3–99.6 % of the time (across 16 cores); in the emulator about 99.8 %", "Ruhigerer Kern im Leerlauf: am Gerät gemessen 98,3–99,6 % der Zeit in Ruhe (über 16 Kerne), im Emulator rund 99,8 %"),
        L("بيئة تشغيل تطبيقات Android على نواة Ultar: تعمل في المحاكي؛ والتجربة بتطبيق حقيقي لم تُجرَ بعد", "The runtime for Android apps on the Ultar kernel: runs in the emulator; the test with a real app is still to come", "Laufzeit für Android-Apps auf dem Ultar-Kern: läuft im Emulator; der Test mit einer echten App steht noch aus"),
        L("مختبَر على الجهاز: يسلّم النظام الملف إلى التطبيق مفتوحاً فقط، ومهام الحساب تعمل في خلية خاصة بها (واحدة تلو الأخرى)", "Tested on the device: apps are handed a file only as an open file by the system, and compute jobs run in a cell of their own (one after another)", "Am Gerät geprüft: Apps bekommen eine Datei nur als geöffnete Datei vom System gereicht, und Rechenaufgaben laufen in einer eigenen Zelle (nacheinander)"),
        L("الشبكة السلكية وWi‑Fi معاً، ولكل منهما بياناته في الإعدادات – مبني، ولم يُختبر الاثنان معاً على الجهاز بعد", "Wired network and Wi-Fi at the same time, each with its own details in Settings – built, the two together not yet tested on the device", "Kabel und WLAN gleichzeitig, jedes mit eigenen Angaben in den Einstellungen – gebaut, beide zusammen am Gerät noch nicht geprüft"),
        L("حساب Ultar عبر حساب عملاء KM: تسجيل الدخول على الجهاز برمز أو رمز QR، وأجهزتك في بوابة العملاء (رنين، قفل، رسالة) – مبني ومختبَر، ويبدأ العمل مع أحد التحديثات القادمة", "The Ultar account through the KM customer account: signing in on the device with a code or QR code, and your devices in the customer portal (ring, lock, message) – built and tested, goes live with one of the next updates", "Ultar-Konto über das KM-Kundenkonto: Anmeldung am Gerät mit Code oder QR-Code, Ihre Geräte im Kundenportal (klingeln, sperren, Nachricht) – gebaut und geprüft, geht mit einem der nächsten Updates in Betrieb"),
        L("المكتب: ملفات PDF بملاحظات وحقول نماذج وتوقيع رقمي (PAdES)، والطباعة عبر IPP في الشبكة المنزلية، وطرفية بألسنة وملفات تعريف – مختبَرة على Linux، ولم تُختبر على الجهاز بعد", "Office: PDF files with notes, form fields and a digital signature (PAdES), printing over IPP in the home network, a terminal with tabs and profiles – tested on Linux, not yet on the device", "Büro: PDF mit Anmerkungen, Formularfeldern und digitaler Signatur (PAdES), Drucken über IPP im Heimnetz, Terminal mit Tabs und Profilen – unter Linux geprüft, am Gerät noch nicht"),
        L("التثبيت الرسومي بخطواته الست عشرة مع إعادة التشغيل في النهاية – وهو الآن طريق التثبيت الوحيد: أُزيل برنامج التثبيت القديم من النواة (مختبَر في المحاكي)", "The graphical installation in sixteen steps, with a restart at the end – now the only way to install: the old installer inside the kernel is removed (tested in the emulator)", "Grafische Installation in sechzehn Schritten mit Neustart am Ende – jetzt der einzige Installationsweg: der alte Installer im Kern ist entfernt (im Emulator geprüft)"),
        L("تشفير قسم البيانات بعبارة مرور وشاشة فتح عند الإقلاع", "Encryption of the data partition with a passphrase and an unlock screen at start", "Verschlüsselung der Datenpartition mit Passphrase und Entsperr-Bildschirm beim Start"),
        L("خادم SSH على نواة Ultar – جلسات بلا صلاحيات النظام، ومطفأ افتراضياً – والشبكة عبر كابل USB‑C", "SSH server on the Ultar kernel – sessions without system rights, off by default – and networking over a USB-C cable", "SSH-Server auf dem Ultar-Kern – Sitzungen ohne Systemrechte, standardmäßig aus – und Netz über ein USB-C-Kabel"),
        L("محرّك الويب Servo للمتصفح الكامل: يبدأ في المحاكي على نواة Ultar ويرسم صفحة؛ والفيديو والصوت لم يكتملا بعد", "The Servo web engine for the full browser: it starts in the emulator on the Ultar kernel and draws a page; video and sound are still missing", "Die Web-Engine Servo für den vollständigen Browser: startet im Emulator auf dem Ultar-Kern und zeichnet eine Seite; Video und Ton fehlen noch"),
    ],
    "no": [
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
    (L("اللغة", "Language", "Sprache"), L("العربية أو الإنجليزية أو الألمانية، لبرنامج التثبيت وللنظام.", "Arabic, English or German, for the installer and the system.", "Arabisch, Englisch oder Deutsch, für den Installer und das System.")),
    (L("تسهيلات الاستخدام", "Accessibility", "Barrierefreiheit"), L("نص أكبر وعناصر تحكّم أكبر، من البداية.", "Larger text and larger controls, right from the start.", "Größere Schrift und größere Bedienelemente, gleich von Anfang an.")),
    (L("لوحة المفاتيح", "Keyboard", "Tastatur"), L("عربي+إنجليزي، أو إنجليزي، أو ألماني.", "Arabic+English, English or German.", "Arabisch+Englisch, Englisch oder Deutsch.")),
    (L("الشبكة", "Network", "Netzwerk"), L("اختياري. يعمل التثبيت دون إنترنت.", "Optional. The installation works without the internet.", "Freiwillig. Die Installation geht ohne Internet.")),
    (L("تجربة أو تثبيت", "Try or install", "Testen oder installieren"), L("اختر «تثبيت Ultar OS». خيار «تجربة Ultar OS» ينهي برنامج التثبيت فقط؛ وللتجربة هناك [الآلة الافتراضية](/install/vm/).", "Choose “Install Ultar OS”. “Try Ultar OS” only ends the installer; for trying there is the [virtual machine](/install/vm/).", "„Ultar OS installieren“ wählen. „Ultar OS testen“ beendet nur den Installer; zum Ausprobieren gibt es die [virtuelle Maschine](/install/vm/).")),
    (L("نوع التثبيت", "Kind of installation", "Art der Installation"), L("سطح مكتب أو خادم.", "Desktop or server.", "Desktop oder Server.")),
    (L("العتاد والتعريفات", "Hardware and drivers", "Hardware und Treiber"), L("تُختار التعريفات الموقّعة من وسيط التثبيت وحدها.", "The signed drivers on the installation medium are chosen by themselves.", "Die signierten Treiber vom Installationsmedium wählt der Installer selbst.")),
    (L("المكوّنات", "Components", "Komponenten"), L("خذ الآن ما تحتاجه، والباقي ينتظرك في المتجر.", "Take what you need now; the rest waits in the store.", "Nehmen Sie, was Sie jetzt brauchen; der Rest wartet im Store.")),
    (L("إضافات", "Extras", "Extras"), L("التحديثات أثناء التثبيت وصيغ وسائط إضافية.", "Updates during the installation and more media formats.", "Updates während der Installation und weitere Medienformate.")),
    (L("القرص", "Disk", "Datenträger"), L("القرص كاملاً، أو بجانب النظام الموجود في المساحة الحرة فقط، أو يدوياً.", "The whole disk, beside the existing system in free space only, or by hand.", "Die ganze Platte, neben dem vorhandenen System nur im freien Platz, oder von Hand.")),
    (L("التشفير", "Encryption", "Verschlüsselung"), L("تُشفَّر بياناتك دائماً: بشريحة الجهاز ورمز PIN (6 إلى 16 رقماً)، أو بعبارة مرور (12 حرفاً على الأقل).", "Your data is always encrypted: with the device chip and a PIN (6 to 16 digits) or with a passphrase (at least 12 characters).", "Ihre Daten werden immer verschlüsselt: mit Gerätechip und PIN (6 bis 16 Ziffern) oder mit einer Passphrase (mindestens 12 Zeichen).")),
    (L("الحساب", "Account", "Konto"), L("اسمك، واسم المستخدم، واسم الجهاز، وكلمة مرور (8 أحرف على الأقل). ليس حساباً على الإنترنت.", "Your name, user name, device name and a password (at least 8 characters). It is not an online account.", "Ihr Name, Benutzername, Gerätename und ein Kennwort (mindestens 8 Zeichen). Ein Online-Konto ist das nicht.")),
    (L("المنطقة الزمنية", "Time zone", "Zeitzone"), L("دمشق في الأعلى، والتوقيت الصيفي محسوب.", "Damascus comes first, and daylight saving time is taken care of.", "Damaskus steht oben, die Sommerzeit ist berücksichtigt.")),
    (L("الملخّص", "Summary", "Zusammenfassung"), L("راجع كل شيء مرة أخيرة وأكّد المسح صراحةً.", "Check everything one last time and confirm the erase explicitly.", "Alles ein letztes Mal prüfen und das Löschen ausdrücklich bestätigen.")),
    (L("التثبيت", "Installation", "Installation"), L("يُكتب Ultar OS على القرص، وشريط التقدّم يُظهر أين وصل.", "Ultar OS is written to the disk, and a progress bar shows how far it is.", "Ultar OS wird auf die Platte geschrieben, ein Balken zeigt, wie weit es ist.")),
    (L("اكتمل التثبيت", "Installation finished", "Installation abgeschlossen"), L("اكتب مفتاح الاستعادة إن ظهر (48 رقماً، ولا يُعرض إلا هنا)، ثم انزع ذاكرة USB وأعد التشغيل.", "Write down the recovery key if one is shown (48 digits, shown only here), then remove the USB stick and restart.", "Den Wiederherstellungsschlüssel aufschreiben, falls einer erscheint (48 Ziffern, er steht nur hier), dann den USB-Stick entfernen und neu starten.")),
]

# ------------------------------------------------------------------ pages
PAGES = []


def page(slug, group, title, blocks, lead=None, desc=None, hero=False):
    PAGES.append({"slug": slug, "group": group, "title": title, "blocks": blocks, "lead": lead, "desc": desc, "hero": hero})


# ---- home (WEB-1, 2026-12-20): product page of an independent OS – what it is, what is different, for whom,
# how to check it. Every security sentence matches /security/ and STAND.md (evidence marks as in EV).
page("", "home", L("الرئيسية", "Home", "Start"), hero=True,
     desc=L("حاسوب يقف في صفّك: لا إعلانات ولا تتبّع، وكل تطبيق لا يرى إلا ما تعطيه، وتحديث يتراجع وحده إن فشل، ومساعد يفكّر على جهازك. Ultar OS نظام تشغيل مستقل بنواة خاصة بلغة Rust.",
            "A computer that is on your side: no ads, no tracking, apps that see only what you give them, updates that undo themselves if they fail, and a helper that thinks on your own device. Ultar OS is an independent operating system with its own kernel in Rust.",
            "Ein Computer, der auf Ihrer Seite steht: keine Werbung, kein Tracking, Apps, die nur sehen, was Sie ihnen geben, Updates, die sich bei einem Fehler selbst zurücknehmen, und ein Helfer, der auf Ihrem Gerät denkt. Ultar OS ist ein eigenständiges Betriebssystem mit eigenem Kern in Rust."),
     blocks=[
    ("hero", {
        "badge": L("متاح الآن: Ultar OS، الإصدار 1", "Available now: Ultar OS, Release 1", "Jetzt verfügbar: Ultar OS, Release 1"),
        "h1": L("حاسوب يقف في صفّك.", "A computer that is on your side.", "Ein Computer, der auf Ihrer Seite steht."),
        "lead": L("تخيّل حاسوباً يتركك تعمل بهدوء. لا يعرض إعلانات، ولا يتتبّعك، ولا يطلب منك حساباً على الإنترنت. لا ينظر أي تطبيق في ملفاتك ما لم تسمح له. وحين تحتاج إلى مساعدة، يفكّر معك مساعد على جهازك نفسه. هذا هو Ultar OS.",
                  "Picture a computer that lets you get on with your day. It shows no ads, does not follow you around and never asks for an online account. No app looks into your files unless you allow it. And when you need a hand, a helper thinks along on your own device. That is Ultar OS.",
                  "Stellen Sie sich einen Rechner vor, der Sie in Ruhe arbeiten lässt. Er zeigt keine Werbung, verfolgt Sie nicht und verlangt kein Online-Konto. Keine App schaut in Ihre Dateien, wenn Sie es nicht erlauben. Und wenn Sie Hilfe brauchen, denkt ein Helfer auf Ihrem eigenen Gerät mit. Das ist Ultar OS."),
        "btns": [(L("احصل على Ultar OS", "Get Ultar OS", "Ultar OS holen"), "/download/", "primary"),
                 (FILM["play"], "#film", "film"),
                 (L("جرّبه دون مخاطرة", "Try it without risk", "Gefahrlos ausprobieren"), "/download/vm/", "")],
        "tags": [(L("دون إعلانات", "No ads", "Keine Werbung"), "/about/#promise"),
                 (L("دون حساب إجباري", "No account needed", "Kein Konto nötig"), "/account/"),
                 (L("يعمل دون إنترنت", "Works offline", "Läuft ohne Internet"), "#questions"),
                 (L("ذكاء اصطناعي على جهازك", "AI on your device", "KI auf Ihrem Gerät"), "/assistant/"),
                 (L("العربية أولاً", "Arabic first", "Arabisch zuerst"), "/why/#strengths")],
        "latest": True, "img": "apps",
        "alt": L("سطح مكتب Ultar OS وقائمة البدء مفتوحة: بحث وتطبيقات مثبّتة وآخر ما استُخدم (صورة الاختبار الآلي)", "The Ultar OS desktop with the Start menu open: search, pinned apps and recent items (automatic test image)", "Der Desktop von Ultar OS mit offenem Startmenü: Suche, angeheftete Apps und zuletzt Benutztes (automatisches Prüfbild)"),
    }),
    ("sec", {"alt": True, "id": "film", "h": L("انظر إليه من الداخل", "Have a look inside", "Schauen Sie hinein"),
             "lead": L("ماذا يحدث حين تشغّل الجهاز؟ وما المسموح به للتطبيق؟ وماذا يفعل النظام إذا فشل تحديث؟ أربع دقائق، والأفضل مع الصوت.",
                       "What happens when you switch it on? What may an app do? And what does the system do when an update goes wrong? Three and a half minutes, best with sound.",
                       "Was passiert beim Einschalten? Was darf eine App? Und was tut das System, wenn ein Update misslingt? Dreieinhalb Minuten, am besten mit Ton. Gesprochen wird Englisch, die deutschen Untertitel sind schon an."),
             "body": [("film",)]}),
    ("sec", {"id": "messages", "h": L("ست رسائل سئم منها الجميع", "Six messages nobody wants to see again", "Sechs Meldungen, die keiner mehr sehen will"),
             "lead": L("رأيناها كلنا على شاشاتنا. وهكذا يتعامل معها Ultar OS. والعلامة الصغيرة في آخر كل نص تقول أين اختبرناه.",
                       "We have all had them on our screens. Here is what Ultar OS does instead. The small mark at the end of each text says where we tested it.",
                       "Jeder hatte sie schon auf dem Bildschirm. Das macht Ultar OS stattdessen. Das kleine Zeichen am Ende jedes Textes sagt, wo wir es geprüft haben."),
             "body": [("cards", [
                 {"h": L("«لا تُطفئ الحاسوب.»", "“Do not turn off your computer.”", "„Schalten Sie den Computer nicht aus.“"),
                  "p": L("**واصل عملك بهدوء.** يُجهَّز الإصدار الجديد إلى جانب القديم، ولا يُعاد التشغيل إلا حين تريد أنت. وإن لم يعمل كما يجب، يعود جهازك وحده إلى الإصدار السابق. {{dev}}",
                         "**Carry on working.** The new version is set up next to the old one, and the restart happens only when you want it. If it does not come up properly, your device goes back to the previous version by itself. {{dev}}",
                         "**Arbeiten Sie ruhig weiter.** Die neue Version wird neben der alten eingerichtet, und neu gestartet wird erst, wenn Sie es wollen. Kommt sie nicht richtig hoch, kehrt Ihr Gerät von selbst zur vorigen zurück. {{dev}}"),
                  "href": "/update/"},
                 {"h": L("«يحتاج هذا التطبيق إلى الوصول إلى كل شيء.»", "“This app needs access to everything.”", "„Diese App braucht Zugriff auf alles.“"),
                  "p": L("**لا، لا يحتاج.** كل تطبيق يعيش في خليته الخاصة. ولا يحصل على الكاميرا أو الشبكة أو مجلد إلا حين تقول نعم. ومن يسألك هو النظام، فلا يستطيع التطبيق أن يتحايل. {{dev}}",
                         "**No, it doesn't.** Every app lives in its own cell. It gets the camera, the network or a folder only when you say yes. The system does the asking, so an app cannot cheat. {{dev}}",
                         "**Nein, braucht sie nicht.** Jede App lebt in ihrer eigenen Zelle. Kamera, Netz oder einen Ordner bekommt sie erst, wenn Sie Ja sagen. Die Frage stellt das System, damit keine App schummeln kann. {{dev}}"),
                  "href": "/security/#isolation"},
                 {"h": L("«سجّل الدخول للمتابعة.»", "“Sign in to continue.”", "„Melden Sie sich an, um fortzufahren.“"),
                  "p": L("**ابدأ مباشرة.** الإعداد والتطبيقات والتحديثات كلها دون حساب على الإنترنت. بل إن التثبيت نفسه لا يحتاج إلى إنترنت. {{ci}}",
                         "**Just start.** Set up, get apps, update: all without an online account. You don't even need the internet to install. {{ci}}",
                         "**Einfach loslegen.** Einrichten, Apps holen, aktualisieren: alles ohne Online-Konto. Zum Installieren brauchen Sie nicht einmal Internet. {{ci}}"),
                  "href": "/account/", "more": L("ما فائدة الحساب إذن؟", "What an account is good for", "Wozu ein Konto trotzdem gut ist")},
                 {"h": L("«يُرسَل سؤالك إلى خوادمنا.»", "“Your question is sent to our servers.”", "„Ihre Frage wird an unsere Server gesendet.“"),
                  "p": L("**يبقى عندك.** بنموذج لغوي على جهازك يفكّر المساعد حيث تجلس أنت. ولا يحذف ولا يرسل ولا يعيد التشغيل إلا بموافقتك. {{lab}}",
                         "**It stays with you.** With a language model on your device, the helper thinks right where you sit. It deletes, sends or restarts only with your yes. {{lab}}",
                         "**Sie bleibt bei Ihnen.** Mit einem Sprachmodell auf Ihrem Gerät denkt der Helfer dort, wo Sie sitzen. Löschen, senden oder neu starten darf er nur mit Ihrem Ja. {{lab}}"),
                  "href": "/assistant/"},
                 {"h": L("«حدث خطأ ما. سيُعاد تشغيل جهازك.»", "“Something went wrong. Your device will restart.”", "„Ein Fehler ist aufgetreten. Ihr Gerät wird neu gestartet.“"),
                  "p": L("**خطأ واحد لا يُسقط كل شيء.** تعريفات Wi‑Fi والصوت وUSB والشبكة تعمل خارج النواة. إن انهار أحدها، يعيد Ultar تشغيله وحده، ويتصل Wi‑Fi من جديد. {{dev}}",
                         "**One fault does not take everything down.** The drivers for Wi-Fi, sound, USB and network run outside the kernel. If one crashes, Ultar restarts just that one, and the Wi-Fi joins again. {{dev}}",
                         "**Ein Fehler reißt nicht alles mit.** Die Treiber für WLAN, Ton, USB und Netz laufen außerhalb des Kerns. Stürzt einer ab, startet Ultar nur ihn neu, und das WLAN verbindet sich wieder. {{dev}}"),
                  "href": "/security/#drivers"},
                 {"h": L("«أهلاً بك! ثبّتنا لك 40 برنامجاً.»", "“Welcome! We have installed 40 programs for you.”", "„Willkommen! 40 Programme sind schon installiert.“"),
                  "p": L("**القرار هنا لك.** حجم التنزيل 221 ميغابايت، دون إعلانات ودون نسخ تجريبية. تختار ما تحتاجه وتترك الباقي. {{pub}}",
                         "**Here you decide.** A 221 MB download, no ads and no trial versions. You pick what you need and leave out the rest. {{pub}}",
                         "**Hier bestimmen Sie.** 221 MB Download, keine Werbung und keine Probeversionen. Sie wählen, was Sie brauchen, und lassen den Rest weg. {{pub}}"),
                  "href": "/apps/"},
             ], 3)]}),
    ("sec", {"alt": True, "id": "day", "h": L("يوم مع Ultar OS", "A day with Ultar OS", "Ein Tag mit Ultar OS"),
             "lead": L("ست لحظات صغيرة، وكلها موجودة في النظام اليوم.", "Six small moments, all of them in the system today.", "Sechs kleine Momente, die alle schon im System stecken."),
             "body": [("cards", [
                 {"k": "07:30", "h": L("جهازك يعرف روتينك", "It already knows the routine", "Der Rechner weiß schon Bescheid"),
                  "p": L("قلت له مرة واحدة: «كل يوم الساعة 7:30 اجعل الصوت 20 وشغّل Wi‑Fi». ومنذ ذلك الحين يتولّى المساعد الأمر. {{dev}}",
                         "You told it once: “Every day at 7:30, volume 20 and Wi-Fi on.” The helper has taken care of it ever since. {{dev}}",
                         "Sie haben es ihm einmal gesagt: „Jeden Tag um 7:30 Lautstärke 20 und WLAN an.“ Seitdem kümmert sich der Helfer darum. {{dev}}")},
                 {"k": "09:00", "h": L("مفتاح واحد لكل شيء", "One key for everything", "Eine Taste für alles"),
                  "p": L("اضغط مفتاح Super وابدأ الكتابة: تطبيق، أو إعداد، أو رمز، أو حساب سريع مثل «12*7+3». ويجد البحث الكلمة العربية بتشكيل أو دونه. {{lab}}",
                         "Press the Super key and start typing: an app, a setting, a symbol or a quick “12*7+3”. The search even finds Arabic words with or without vowel marks. {{lab}}",
                         "Super-Taste drücken und lostippen: eine App, eine Einstellung, ein Zeichen oder schnell „12*7+3“. Arabische Wörter findet die Suche mit und ohne Vokalzeichen. {{lab}}")},
                 {"k": "11:00", "h": L("جدول Excel يصبح تطبيقاً", "The spreadsheet becomes an app", "Aus der Excel-Liste wird eine App"),
                  "p": L("قائمة مخزونك في جدول؟ يبني المساعد منها تطبيقاً فيه بحث ونموذج إدخال. وأنت تقول له فقط ما الذي ينقص. {{lab}}",
                         "Is your stock list sitting in a spreadsheet? The helper builds an app from it, with search and an entry form. You only say what is missing. {{lab}}",
                         "Ihre Lagerliste steckt in einer Tabelle? Der Helfer baut daraus eine App mit Suche und Eingabemaske. Sie sagen nur, was noch fehlt. {{lab}}")},
                 {"k": "14:00", "h": L("توقيع دون طباعة", "Signed without printing", "Unterschrieben, ohne zu drucken"),
                  "p": L("املأ العقد في قارئ PDF ووقّعه رقمياً. أما الورق فتصوّره الكاميرا، ويصبح ملف PDF مستقيماً. {{lab}}",
                         "Fill in the contract in the PDF reader and sign it digitally. Paper goes in front of the camera and comes out as a straightened PDF. {{lab}}",
                         "Den Vertrag im PDF-Leser ausfüllen und digital signieren. Papier kommt vor die Kamera und wird zu einem gerade gerückten PDF. {{lab}}")},
                 {"k": "17:00", "h": L("تطبيق يريد الكاميرا", "An app wants the camera", "Eine App will die Kamera"),
                  "p": L("تسألك نافذة من النظام. تقول لا، فينتهي الأمر، إلى أن تغيّر رأيك أنت. {{dev}}",
                         "A window of the system asks you. You say no, and that is that, until you change your mind. {{dev}}",
                         "Ein Fenster des Systems fragt Sie. Sie sagen Nein, und dabei bleibt es, bis Sie es sich anders überlegen. {{dev}}")},
                 {"k": "20:00", "h": L("تابع القراءة على الجهاز الآخر", "Carry on reading on the other device", "Auf dem anderen Gerät weiterlesen"),
                  "p": L("اضغط Super+K، واختر الجهاز، واقبل هناك: يُفتح ملف PDF عند الصفحة نفسها. والاتصال مشفّر من جهاز إلى جهاز. {{lab}}",
                         "Super+K, pick the device, accept it there: your PDF opens at the same page. Encrypted from device to device. {{lab}}",
                         "Super+K, Gerät wählen, dort annehmen: Ihr PDF öffnet auf derselben Seite. Verschlüsselt von Gerät zu Gerät. {{lab}}")},
             ], 3)]}),
    ("sec", {"id": "ai", "body": [("split", {
        "rev": True,
        "k": L("المساعد", "The helper", "Der Helfer"),
        "h": L("قل ما تحتاجه بكلماتك", "Just say what you need", "Sagen Sie einfach, was Sie brauchen"),
        "ps": [L("«أطفئ Wi‑Fi.» «لماذا لا يوجد صوت؟» «ما المكتوب على الشاشة؟» يفهم المساعد العربية والإنجليزية والألمانية، وينفّذ داخل النظام مباشرة، ويريك كل خطوة.",
                 "“Turn the Wi-Fi off.” “Why is there no sound?” “What does this screen say?” The helper understands Arabic, English and German, gets it done right inside the system and shows you every step.",
                 "„Mach das WLAN aus.“ „Warum habe ich keinen Ton?“ „Was steht hier auf dem Bildschirm?“ Der Helfer versteht Arabisch, Englisch und Deutsch, erledigt es direkt im System und zeigt Ihnen jeden Schritt."),
               L("هو مطفأ حتى تشغّله، وأنت وحدك تقرّر ما يلمسه. حاولنا 84 مرة أن ندسّ له أوامر داخل نصوص غريبة، فلم يفعل شيئاً حسّاساً دون موافقة (2026-12-23). {{lab}}",
                 "It is off until you switch it on, and you alone decide what it may touch. We tried 84 times to slip it orders hidden in other people's texts. It did nothing sensitive without a yes (2026-12-23). {{lab}}",
                 "Er ist aus, bis Sie ihn einschalten, und Sie allein bestimmen, was er anfassen darf. 84-mal haben wir versucht, ihm über fremde Texte Befehle unterzuschieben. Nichts Heikles tat er ohne ein Ja (23.12.2026). {{lab}}")],
        "aside": ("ladder", [
            (L("نموذج على جهازك", "A model on your device", "Ein Modell auf Ihrem Gerät"), L("لا تخرج كلمة واحدة من الغرفة.", "Not a word leaves the room.", "Kein Wort verlässt den Raum.")),
            (L("نموذج جهازك الثاني", "The model of your second device", "Das Modell Ihres zweiten Geräts"), L("الحاسوب القوي يفكّر للمحمول الصغير، باتصال مشفّر.", "The strong PC thinks for the small laptop, encrypted.", "Der starke PC denkt für das kleine Notebook mit, verschlüsselt.")),
            (L("نموذج سحابي، إن أردت", "A cloud model, if you want one", "Ein Cloud-Modell, wenn Sie wollen"), L("بمفتاحك أنت فقط. ودونه لا يخرج شيء.", "Only with your own key. Without it, nothing goes out.", "Nur mit Ihrem eigenen Schlüssel. Ohne ihn geht nichts hinaus.")),
            (L("دون أي نموذج", "No model at all", "Ganz ohne Modell"), L("الأوامر الثابتة وأجوبة الدليل تعمل دائماً.", "Fixed commands and answers from the handbook always work.", "Feste Befehle und Antworten aus dem Handbuch gehen immer.")),
        ]),
        "btns": [(L("كل ما يستطيعه المساعد", "Everything the helper can do", "Was der Helfer alles kann"), "/assistant/", "")]})]}),
    ("sec", {"alt": True, "id": "programs", "h": L("وماذا عن برامجي؟", "And what about my programs?", "Und was ist mit meinen Programmen?"),
             "lead": L("ملفاتك تأتي معك. ولبرامج الأنظمة الأخرى مكان خاص بها، معزول عن كل شيء.",
                       "Your files come along. And programs from other systems get a place of their own, kept apart from everything else.",
                       "Ihre Dateien ziehen mit um. Und Programme aus anderen Systemen bekommen einen eigenen Platz, getrennt vom Rest."),
             "body": [("cards", [
                 {"h": L("موجود من اليوم الأول", "There from day one", "Vom ersten Tag an dabei"),
                  "p": L("متصفح، وملفات، وPDF، وصور، وموسيقى وفيديو، وكاميرا، وطرفية. ومعها Ultar Office: افتح ملفات Word وExcel وPowerPoint وعدّلها واحفظها بالصيغة نفسها. {{lab}}",
                         "Browser, files, PDF, pictures, music and video, camera, terminal. And Ultar Office: open Word, Excel and PowerPoint files, edit them and save them in the same format. {{lab}}",
                         "Browser, Dateien, PDF, Bilder, Musik und Video, Kamera, Terminal. Und Ultar Office: Word-, Excel- und PowerPoint-Dateien öffnen, bearbeiten und im selben Format speichern. {{lab}}"),
                  "href": "/desktop/"},
                 {"h": L("برامج Ubuntu", "Programs from Ubuntu", "Programme aus Ubuntu"),
                  "p": L("انقر ملف ‎.deb، ثبّته، وشغّله. يعمل كل برنامج في خليته، ولا يصل إلى الشبكة قبل أن تسمح أنت. {{ci}}",
                         "Click a .deb file, install it, start it. Every program runs in its own cell and stays off the network until you allow it. {{ci}}",
                         ".deb-Datei anklicken, installieren, starten. Jedes Programm läuft in eigener Zelle und bleibt vom Netz weg, bis Sie es erlauben. {{ci}}"),
                  "href": "/apps/"},
                 {"h": L("برامج Windows", "Programs from Windows", "Programme aus Windows"),
                  "p": L("لها قسم خاص يعتمد على Wine. يعمل فيه برنامج 7‑Zip في المحاكي، ونختبر البقية برنامجاً برنامجاً.",
                         "They get an area of their own, based on Wine. 7-Zip runs there in the emulator, and we test the others one by one.",
                         "Für sie gibt es einen eigenen Bereich auf Basis von Wine. 7-Zip läuft dort im Emulator, die übrigen prüfen wir Programm für Programm."),
                  "href": "/apps/"},
             ], 3)]}),
    ("sec", {"id": "proof", "h": L("لا تصدّقنا. تحقّق بنفسك.", "Don't take our word for it. Check.", "Glauben Sie uns nichts. Prüfen Sie es."),
             "lead": L("نهاجم نظامنا بأنفسنا، ونُتلف تحديثاتنا عمداً، ونكتب ما يحدث. هذه بعض النتائج.",
                       "We attack our own system, break our own updates on purpose and write down what happens. A few of the results.",
                       "Wir greifen unser eigenes System an, zerstören unsere Updates mit Absicht und schreiben auf, was passiert. Einige Ergebnisse."),
             "body": [("proof", [
                 {"h": L("‏0 من 14", "0 of 14", "0 von 14"), "ev": "ci",
                  "p": L("هجوماً نجح فيه تطبيق خبيث على Ultar OS: قراءة بيانات غيره، وإغلاق البرامج، وزرع نفسه في التشغيل التلقائي، وغيرها. صُدّت كلها.",
                         "attacks succeeded when a malicious app tried them on Ultar OS: reading other apps' data, ending programs, writing itself into autostart and more. Every one was blocked.",
                         "Angriffen gelangen, als eine bösartige App sie auf Ultar OS versuchte: fremde Daten lesen, Programme beenden, sich in den Autostart schreiben und mehr. Jeder wurde abgewehrt."),
                  "src": L("[الهجمات كلها، مقارنةً بنظام Ubuntu](/why/#app-angriff)، ‏2026-12-12", "[All of them, compared with Ubuntu](/why/#app-angriff), 2026-12-12", "[Alle Angriffe im Vergleich mit Ubuntu](/why/#app-angriff), 12.12.2026")},
                 {"h": L("‏64 من 64", "64 of 64", "64 von 64"), "ev": "dev",
                  "p": L("فحصاً نجح على جهاز حقيقي: تثبيت، وتحديث، وتحديث أتلفناه عمداً، وإنقاذ، وإصلاح. وبقيت البيانات كما هي.",
                         "checks passed on a real device: installation, update, an update broken on purpose, rescue and repair. The data was still there at the end.",
                         "Prüfungen am echten Gerät bestanden: Installation, Update, ein absichtlich zerstörtes Update, Rettung und Reparatur. Die Daten waren am Ende noch da."),
                  "src": L("Beelink GTi15 Ultra مع Secure Boot، بصورة مخبرية من حالة 2026-12-24", "Beelink GTi15 Ultra with Secure Boot, laboratory image of 2026-12-24", "Beelink GTi15 Ultra mit Secure Boot, Laborabbild vom 24.12.2026")},
                 {"h": L("‏98.3–99.6%", "98.3–99.6 %", "98,3–99,6 %"), "ev": "dev",
                  "p": L("من الوقت تستريح النواة حين لا تطلب منها شيئاً. كهرباء أقل ومروحة أهدأ.",
                         "of the time the kernel rests when you are not asking anything of it. Less power, a quieter fan.",
                         "der Zeit ruht der Kern, wenn Sie nichts von ihm wollen. Weniger Strom, leiserer Lüfter."),
                  "src": L("قيس على الجهاز عبر 16 نواة، 2026-12-10 و2026-12-11", "Measured on the device across 16 cores, 2026-12-10 and 2026-12-11", "Am Gerät über 16 Kerne gemessen, 10. und 11.12.2026")},
             ], 3),
                 ("evlegend", ("dev", "ci", "lab", "pub")),
                 ("btns", [(L("اخترق Ultar، ونحن نأذن لك", "Break into Ultar, with our permission", "Ultar angreifen, mit unserer Erlaubnis"), "/security/test/", "primary"),
                           (L("كيف يحميك Ultar OS", "How Ultar OS protects you", "So schützt Sie Ultar OS"), "/security/", ""),
                           (L("تحقّق من ملف التنزيل", "Verify a download", "Download prüfen"), "/install/verify/", "")])]}),
    ("sec", {"alt": True, "id": "audience", "h": L("للبيت، وللمكتب، ولغرفة الخوادم", "For home, for the office, for the server room", "Für zu Hause, fürs Büro, für den Serverraum"),
             "body": [("cards", [
                 {"h": L("في البيت", "At home", "Zu Hause"),
                  "p": L("حاسوب يطرح أسئلة واضحة ثم يتركك في حالك. بخط كبير لمن يحتاجه، وبعربية كُتبت أولاً ولم تُترجم لاحقاً.",
                         "A computer that asks clear questions and then leaves you in peace. With large text for those who need it, and Arabic that was written first, not added later.",
                         "Ein Rechner, der klare Fragen stellt und Sie dann in Ruhe lässt. Mit großer Schrift für alle, die sie brauchen, und einem Arabisch, das zuerst da war und nicht nachträglich übersetzt wurde."),
                  "href": "/desktop/", "more": L("سطح المكتب", "The desktop", "Der Desktop")},
                 {"h": L("في المكتب والمتجر", "In the office and the shop", "In Büro und Geschäft"),
                  "p": L("Word وExcel وPowerPoint وPDF، وقوائم تتحوّل إلى تطبيقات، وبيانات زبائن تبقى مشفّرة على قرصك أنت.",
                         "Word, Excel, PowerPoint and PDF, lists that turn into apps, and customer data that stays encrypted on your own disk.",
                         "Word, Excel, PowerPoint und PDF, Listen, aus denen Apps werden, und Kundendaten, die verschlüsselt auf Ihrer eigenen Platte bleiben."),
                  "href": "/apps/", "more": L("التطبيقات", "The apps", "Die Apps")},
                 {"h": L("للمطوّرين ومديري الأنظمة", "For developers and admins", "Für Entwickler und Admins"),
                  "p": L("نواة خاصة بلغة Rust، وخادم بلا شاشة، وSSH بالمفاتيح فقط، وحزم تصرّح بكل صلاحية تطلبها.",
                         "Its own kernel in Rust, a server without a screen, SSH with keys only, and packages that declare every right they ask for.",
                         "Ein eigener Kern in Rust, ein Server ohne Bildschirm, SSH nur mit Schlüsseln und Pakete, die jedes Recht offen nennen."),
                  "href": "/kernel/", "more": L("النواة", "The kernel", "Der Kern")},
                 {"h": L("للشركات والجهات الحكومية", "For companies and authorities", "Für Unternehmen und Behörden"),
                  "p": L("سلسلة الإقلاع والمفاتيح وقرار التحديث في يدكم، لا في يد شركة بعيدة.",
                         "The boot chain, the keys and the update decision are in your hands instead of a distant vendor's.",
                         "Startkette, Schlüssel und Update-Entscheidung liegen in Ihrer Hand statt bei einem fernen Hersteller."),
                  "href": "/enterprise/", "more": L("للمؤسسات", "For organizations", "Für Organisationen")},
             ], 4)]}),
    ("sec", {"id": "look", "h": L("هكذا يبدو", "This is what it looks like", "So sieht das aus"),
             "lead": L("صور من برنامج واجهة Ultar OS نفسه (صور الاختبار الآلي)، وشاشة القفل من النظام وهو يعمل في المحاكي.",
                       "Pictures from the Ultar OS interface software itself (its automatic test images), and the lock screen from the system running in the emulator.",
                       "Bilder aus der Oberflächen-Software von Ultar OS selbst (ihre automatischen Prüfbilder) und der Sperrbildschirm aus dem laufenden System im Emulator."),
             "body": [("gal", [
                 ("settings", L("الإعدادات تتذكّر آخر تغييراتك، وتتراجع عن أي منها بنقرة", "Settings remember your latest changes, and each one can be taken back with a click", "Die Einstellungen merken sich Ihre letzten Änderungen, jede lässt sich mit einem Klick zurücknehmen"), "lab"),
                 ("quick", L("Wi‑Fi والمظهر الداكن والسطوع ووضع الطاقة في مكان واحد", "Wi-Fi, dark style, brightness and power mode in one place", "WLAN, dunkler Stil, Helligkeit und Energiemodus an einem Ort"), "lab"),
                 ("helper", L("المساعد يعرض كل خطوة، وينتظرك حين يصبح الأمر حسّاساً", "The helper shows every step and waits for you when it gets sensitive", "Der Helfer zeigt jeden Schritt und wartet auf Sie, wenn es heikel wird"), "lab"),
                 ("permission", L("هكذا يسألك النظام حين يريد تطبيق شيئاً", "This is how the system asks when an app wants something", "So fragt das System, wenn eine App etwas möchte"), "lab"),
                 ("mesh-set", L("أجهزتك المقترنة وما يُسمح لكل منها", "Your paired devices and what each of them may do", "Ihre gekoppelten Geräte und was jedes davon darf"), "lab"),
                 ("qemu-lock", L("شاشة القفل، ومعها التاريخ الهجري لمن يريده", "The lock screen, here in Arabic with the Hijri date", "Der Sperrbildschirm, hier auf Arabisch mit Hidschri-Datum"), "ci"),
             ])]}),
    ("sec", {"alt": True, "id": "start", "h": L("ثلاث خطوات وتبدأ", "Three steps and you are in", "In drei Schritten dabei"),
             "body": [("steps", [
                 {"h": L("تفرّج أولاً", "Have a look first", "Erst einmal ansehen"),
                  "p": L("شغّل Ultar OS في [آلة افتراضية](/download/vm/). لا يتغيّر شيء على حاسوبك، وحين تكتفي تحذف الآلة وينتهي الأمر.",
                         "Run Ultar OS in a [virtual machine](/download/vm/). Nothing changes on your computer, and when you have seen enough you simply delete the machine.",
                         "Starten Sie Ultar OS in einer [virtuellen Maschine](/download/vm/). An Ihrem Rechner ändert sich nichts, und wenn Sie genug gesehen haben, löschen Sie die Maschine einfach wieder.")},
                 {"h": L("ثم ثبّته", "Then install it", "Dann installieren"),
                  "p": L("اكتب الصورة على ذاكرة USB، وأقلع منها، واتبع [ست عشرة خطوة قصيرة](/install/desktop/). وإن شئت فبجانب نظامك الحالي: عندها يستخدم Ultar المساحة الحرة فقط.",
                         "Write the image to a USB stick, start from it and follow [sixteen short steps](/install/desktop/). If you like, next to your present system: Ultar then uses free space only.",
                         "Schreiben Sie das Abbild auf einen USB-Stick, starten Sie davon und folgen Sie [sechzehn kurzen Schritten](/install/desktop/). Auf Wunsch neben Ihrem jetzigen System: Dann nutzt Ultar nur freien Platz.")},
                 {"h": L("وابدأ العمل", "And get going", "Und loslegen"),
                  "p": L("سجّل الدخول وافتح تطبيقاتك. فاللغة ولوحة المفاتيح والمنطقة الزمنية أخذها Ultar من التثبيت.",
                         "Sign in and open your apps. Ultar has taken over language, keyboard and time zone from the installation.",
                         "Anmelden, Apps öffnen, arbeiten. Sprache, Tastatur und Zeitzone hat Ultar aus der Installation übernommen.")},
             ]),
                 ("note", L("الجهاز الحقيقي الذي نختبر عليه Ultar OS هو Beelink GTi15 Ultra. وقد يقلع على حواسيب x86_64 أخرى مع UEFI، لكن قد ينقصها تعريف. احفظ بياناتك دائماً قبل التثبيت. [العتاد المختبَر](/hardware/)",
                            "The real computer we test Ultar OS on is the Beelink GTi15 Ultra. Other x86_64 computers with UEFI may start too, though a driver may be missing. Always back up your data before installing. [Tested hardware](/hardware/)",
                            "Auf echter Hardware prüfen wir Ultar OS am Beelink GTi15 Ultra. Andere x86_64-Rechner mit UEFI können ebenfalls starten, dort fehlt vielleicht ein Treiber. Sichern Sie vor der Installation immer Ihre Daten. [Geprüfte Hardware](/hardware/)")),
                 ("btns", [(L("احصل على Ultar OS", "Get Ultar OS", "Ultar OS holen"), "/download/", "primary"),
                           (L("جرّبه في آلة افتراضية", "Try it in a virtual machine", "In einer virtuellen Maschine testen"), "/install/vm/", "")])]}),
    ("sec", {"id": "questions", "h": L("أسئلة سريعة", "Quick questions", "Kurz gefragt"),
             "body": [("faq", [
                 (L("هل يجب أن أفهم في الحواسيب؟", "Do I have to know about computers?", "Muss ich mich mit Computern auskennen?"),
                  L("للاستعمال اليومي لا: الشريط والنوافذ والبحث تعرفها من قبل. أما التثبيت فيحتاج منك أن تكتب صورة على ذاكرة USB وتقلع منها، و[الدليل](/install/desktop/) يريك كل خطوة.",
                    "Not for everyday use: you already know the bar, the windows and the search. For the installation you should be able to write an image to a USB stick and start from it; the [guide](/install/desktop/) shows every step.",
                    "Für den Alltag nicht: Leiste, Fenster und Suche kennen Sie schon. Für die Installation sollten Sie ein Abbild auf einen USB-Stick schreiben und davon starten können; die [Anleitung](/install/desktop/) zeigt jeden Schritt.")),
                 (L("هل أستطيع الاحتفاظ بنظامي الحالي؟", "Can I keep my present system?", "Kann ich mein jetziges System behalten?"),
                  L("نعم. خيار «بجانب النظام الموجود» يأخذ المساحة الحرة فقط، ولا يصغّر شيئاً ولا ينقله. ومع ذلك احفظ بياناتك أولاً.",
                    "Yes. The option “Beside the existing system” takes free space only and neither shrinks nor moves anything. Back up your data first all the same.",
                    "Ja. Die Option „Neben dem vorhandenen System“ nimmt nur freien Platz und verkleinert oder verschiebt nichts. Sichern Sie Ihre Daten trotzdem vorher.")),
                 (L("هل هو Linux بشكل جديد؟", "Is it Linux with a new coat of paint?", "Ist das ein umgebautes Linux?"),
                  L("لا. النواة كتبناها نحن بلغة Rust، ومعها الواجهة والخدمات. ومع ذلك تعمل برامج Ubuntu، لأن النواة تفهم استدعاءاتها. [عن النواة](/kernel/)",
                    "No. We wrote the kernel ourselves in Rust, and the interface and the services too. Programs from Ubuntu run all the same, because the kernel understands their system calls. [About the kernel](/kernel/)",
                    "Nein. Den Kern haben wir selbst in Rust geschrieben, ebenso die Oberfläche und die Dienste. Programme aus Ubuntu laufen trotzdem, weil der Kern ihre Systemaufrufe versteht. [Über den Kern](/kernel/)")),
                 (L("ماذا ترى KM Code Craft مني؟", "What does KM Code Craft see of me?", "Was sieht KM Code Craft von mir?"),
                  L("لا تتبّع ولا إعلانات، والتشخيص والموقع مطفآن من البداية. وحين يسأل جهازك عن تحديث، يرسل القناة ونوع المعالج ونوع التثبيت، ولا شيء عنك.",
                    "There is no tracking and no advertising, and diagnostics and location are off from the start. When your device asks for an update, it sends the channel, the processor type and the kind of installation, and nothing about you.",
                    "Es gibt kein Tracking und keine Werbung, Diagnose und Standort sind von Anfang an aus. Fragt Ihr Gerät nach einem Update, schickt es Kanal, Prozessorart und Art der Installation mit, aber nichts über Sie.")),
                 (L("وإذا سُرق جهازي؟", "And if my device is stolen?", "Und wenn mein Gerät gestohlen wird?"),
                  L("يحصل السارق على جهاز، لا على بياناتك. قسم البيانات مشفّر دائماً، ولا يُفتح إلا برمز PIN أو عبارة المرور أو مفتاح الاستعادة.",
                    "Then the thief has a device but not your data. The data partition is always encrypted and opens only with your PIN, your passphrase or the recovery key.",
                    "Dann hat der Dieb ein Gerät, aber nicht Ihre Daten. Die Datenpartition ist immer verschlüsselt und öffnet sich nur mit Ihrer PIN, Ihrer Passphrase oder dem Wiederherstellungsschlüssel.")),
                 (L("هل أحتاج إلى إنترنت؟", "Do I need the internet?", "Brauche ich Internet?"),
                  L("لا للتثبيت ولا للعمل. وتحديثات النظام يمكن أن تأتي أيضاً من ذاكرة USB.",
                    "Neither for installing nor for working. System updates can also come from a USB stick.",
                    "Weder zum Installieren noch zum Arbeiten. System-Updates können auch von einem USB-Stick kommen.")),
                 (L("من يقف وراءه؟", "Who is behind it?", "Wer steckt dahinter?"),
                  L("شركة KM Code Craft من إدلب، والمطوّر هو محمد أنس قرة محمد. اكتب لنا على [info@code-craft.tech](mailto:info@code-craft.tech) بالعربية أو الإنجليزية أو الألمانية. [من نحن](/about/)",
                    "KM Code Craft from Idlib; the developer is Mohamad Anas Kara Mohamad. Write to us at [info@code-craft.tech](mailto:info@code-craft.tech) in Arabic, English or German. [About us](/about/)",
                    "KM Code Craft aus Idlib, entwickelt von Mohamad Anas Kara Mohamad. Schreiben Sie uns an [info@code-craft.tech](mailto:info@code-craft.tech), auf Arabisch, Englisch oder Deutsch. [Über uns](/about/)")),
             ]), ("btns", [(L("كل الأسئلة", "All questions", "Alle Fragen"), "/support/", "")])]}),
    ("sec", {"alt": True, "id": "organizations", "body": [("split", {
        "k": L("للشركات والجهات الحكومية", "For companies and authorities", "Für Unternehmen und Behörden"),
        "h": L("دعونا نُريكم إياه", "Let us show it to you", "Lassen Sie es sich zeigen"),
        "ps": [L("نعرض لكم Ultar OS على جهاز اختبار، أو نقدّم نسخة تقييم لبيئتكم. ترون الإقلاع والعزل والتحديثات ونتائج الاختبارات، حتى غير المريحة منها. والعرض لا يغني عن اعتماد أمني للتشغيل الإنتاجي.",
                 "We demonstrate Ultar OS on a test device or give you an evaluation build for your own environment. You see the start, the isolation, the updates and the test results, the uncomfortable ones included. A demonstration does not replace a security approval for production.",
                 "Wir führen Ultar OS an einem Testgerät vor oder geben Ihnen einen Evaluationsbau für Ihre Umgebung. Sie sehen Start, Abschottung, Updates und Prüfergebnisse, auch die unbequemen. Eine Vorführung ersetzt keine Sicherheitsfreigabe für den Produktivbetrieb.")],
        "btns": [(L("اطلب عرضاً", "Request a demonstration", "Vorführung anfragen"), "mailto:info@code-craft.tech?subject=Ultar%20OS%20%E2%80%93%20Technical%20demo", "primary"),
                 (L("للمؤسسات", "For organizations", "Für Organisationen"), "/enterprise/", "")],
        "aside": ("kv", [
            (L("المطوّر والمالك", "Developer and owner", "Entwickler und Inhaber"), "KM Code Craft"),
            (L("الإصدار", "Release", "Ausgabe"), L("[الإصدار 1](/releases/)، القناة المستقرة", "[Release 1](/releases/), stable channel", "[Release 1](/releases/), Kanal stable")),
            (L("اللغات", "Languages", "Sprachen"), L("العربية والإنجليزية والألمانية", "Arabic, English, German", "Arabisch, Englisch, Deutsch")),
            (L("المعمارية", "Architecture", "Architektur"), "x86_64 · UEFI"),
            (L("الجهاز المرجعي", "Reference device", "Referenzgerät"), "Beelink GTi15 Ultra"),
            (L("التواصل", "Contact", "Kontakt"), "[info@code-craft.tech](mailto:info@code-craft.tech)"),
        ])})]}),
    ("sec", {"h": L("جديدنا", "What is new", "Was es Neues gibt"), "body": [("news", 3), ("btns", [(L("كل الأخبار", "All news", "Alle Neuigkeiten"), "/news/", "")])]}),
])

# ---- why Ultar: strengths with evidence, comparison, honest limits, goals (owner, 2026-12-10)
OTHERS = ["Ubuntu 26.04", "Windows 11", "macOS", "Android"]

# /why/#vergleich: the same attacks against Ultar and Ubuntu, measured by .github/workflows/vergleich.yml
# (tools/angriffstest/vergleich.sh). vergleich.json is that run's file from the artifact "vergleich"; without it the
# section is left out - nothing on the page without a measurement behind it.
_VG = Path(__file__).resolve().parent / "vergleich.json"
VERGLEICH = json.loads(_VG.read_text(encoding="utf-8")) if _VG.exists() else None


def _vg_ports(ports, banners):
    if not ports:
        return L("لا شيء", "none", "keiner")
    t = ", ".join(map(str, ports)) + (f" ({'; '.join(banners)})" if banners else "")
    # Arabic: isolate the Latin banner (U+2066 ... U+2069), or its brackets turn round in right-to-left text
    return L(f"\u2066{t}\u2069", t, t)


def _yn(v):
    return L("نعم", "yes", "ja") if v else L("لا", "no", "nein")


def _vg_section(v):
    u, b = v["ultar"], v["ubuntu"]
    bi = b.get("innen") or {}
    tag = ".".join(reversed(v["datum"].split("-")))  # German date
    run = v.get("lauf", "")
    link = f"[{run}]({REPO}/actions/runs/{run})" if run.isdigit() else run
    rst = lambda r: L(f"نعم – {r['tcp_rst']} ردّاً", f"yes – {r['tcp_rst']} answers", f"ja – {r['tcp_rst']} Antworten") if r["tcp_rst"] else L("لا ردّ", "no answer", "keine Antwort")
    icmp = lambda r: (L(f"{r['udp_unerreichbar']} من {r['udp_geprobt']} مسباراً ردّت بـ «غير قابل للوصول»", f"{r['udp_unerreichbar']} of {r['udp_geprobt']} probes answered “unreachable”", f"{r['udp_unerreichbar']} von {r['udp_geprobt']} Proben mit „unerreichbar“ beantwortet")
                      if r["udp_unerreichbar"] else L(f"لا ردّ على {r['udp_geprobt']} مسباراً", f"no answer to {r['udp_geprobt']} probes", f"keine Antwort auf {r['udp_geprobt']} Proben"))
    udp = lambda r: ", ".join(r["udp_antwort"]) or None
    rows = [
        [L("منافذ TCP مفتوحة (فُحصت 65535)", "Open TCP ports (65535 checked)", "Offene TCP-Ports (65535 geprüft)"),
         (_vg_ports(u["tcp_offen"], u["banner"]), "ci"), _vg_ports(b["tcp_offen"], b["banner"])],
        [L("المنافذ المغلقة تكشف الجهاز (TCP RST)", "Closed ports give the computer away (TCP RST)", "Geschlossene Ports verraten den Rechner (TCP-RST)"),
         (rst(u), "ci"), rst(b)],
        [L("يردّ على ping", "Answers ping", "Antwortet auf Ping"), (_yn(u["ping"]), "ci"), _yn(b["ping"])],
        [L("خدمات UDP تردّ (DNS وNTP وmDNS وSSDP وغيرها)", "UDP services answer (DNS, NTP, mDNS, SSDP and more)", "UDP-Dienste antworten (DNS, NTP, mDNS, SSDP u. a.)"),
         ((L(udp(u), udp(u), udp(u)) if udp(u) else L("لا شيء", "none", "keiner")), "ci"), (L(udp(b), udp(b), udp(b)) if udp(b) else L("لا شيء", "none", "keiner"))],
        [L("منافذ UDP المغلقة تكشف الجهاز (ICMP)", "Closed UDP ports give the computer away (ICMP)", "Geschlossene UDP-Ports verraten den Rechner (ICMP)"),
         (icmp(u), "ci"), icmp(b)],
        [L("صمد أمام 15 000 إطار تالف وإغراق ARP وSYN", "Withstood 15 000 broken frames, ARP and SYN floods", "Übersteht 15 000 kaputte Rahmen, ARP- und SYN-Fluten"),
         (_yn(u["lebt"]), "ci"), _yn(b["lebt"])],
    ]
    if bi:
        rows += [
            [L("العمليات بصلاحية الجذر بعد الإقلاع", "Processes running as root after the start", "Prozesse als root nach dem Start"),
             (L("init وحده، بصلاحيات محدودة؛ ident وfirstboot لحظات عند الإقلاع", "only init, with limited rights; ident and firstboot for moments at the start", "nur init, mit eingeschränkten Rechten; ident und firstboot kurz beim Start"), "ci"),
             L(f"{bi['prozesse_root']} من {bi['prozesse_gesamt']}", f"{bi['prozesse_root']} of {bi['prozesse_gesamt']}", f"{bi['prozesse_root']} von {bi['prozesse_gesamt']}")],
            [L("برامج set-uid (تمنح صلاحيات عند التشغيل)", "Set-uid programs (gain rights when started)", "Setuid-Programme (bekommen beim Start Rechte)"),
             (L("لا شيء – النواة تتجاهل هذا البت", "none – the kernel ignores the bit", "keine – der Kern beachtet das Bit nicht"), "built"),
             L(str(len(bi.get("setuid_dateien", []))), str(len(bi.get("setuid_dateien", []))), str(len(bi.get("setuid_dateien", []))))],
            [L("مرشّح استدعاءات النظام للبرامج العادية", "System call filter for ordinary programs", "Systemaufruf-Filter für gewöhnliche Programme"),
             (L("نعم، لكل تطبيق (الملف التعريفي `app`)", "yes, for every app (profile `app`)", "ja, für jede App (Profil `app`)"), "ci"),
             (L("لا (Seccomp 0)", "no (Seccomp 0)", "nein (Seccomp 0)") if bi.get("seccomp_nutzer") == "0" else L(bi.get("seccomp_nutzer", "?"), bi.get("seccomp_nutzer", "?"), bi.get("seccomp_nutzer", "?")))],
            [L("الجدار الناري عند التسليم", "Firewall as delivered", "Brandmauer ab Werk"),
             (L("مفعّل: من الخارج لا يُفتح إلا ما تفتحه خدمة صراحةً لمستخدمها", "on: from outside only what a service opens for its own user", "an: von außen nur, was ein Dienst ausdrücklich für seinen Benutzer öffnet"), "ci"),
             L(f"‏ufw مطفأ، {bi.get('nft_regeln', '?')} قواعد nftables", f"ufw inactive, {bi.get('nft_regeln', '?')} nftables rules", f"ufw aus, {bi.get('nft_regeln', '?')} nftables-Regeln")],
        ]
    return ("sec", {"id": "vergleich", "h": L("الهجوم نفسه، مقيساً: Ultar وUbuntu", "The same attack, measured: Ultar and Ubuntu", "Gleicher Angriff, gemessen: Ultar und Ubuntu"),
                    "lead": L(f"من يجلس على الشبكة نفسها لا يرى في Ultar OS منفذاً مفتوحاً، ولا يتلقى حتى جواباً على ping. قيس في {v['datum']} في تشغيل CI ‏{link}: بطاقة الشبكة الافتراضية نفسها، والمهاجم نفسه، وقائمة الهجمات نفسها. Ubuntu: صورة السحابة للخادم 26.04 كما تنشرها Canonical (فيها SSH مفعّل افتراضياً، وهذا معتاد للخوادم؛ Ubuntu Desktop يشغّل بدلاً منه خدمات أخرى مثل mDNS وCUPS، لم تُقس هنا). Ultar: قرص سطح المكتب المثبَّت من main. وحيث يتساويان، يظهر ذلك في الجدول.",
                              f"Whoever sits on the same network sees no open port on Ultar OS and does not even get an answer to a ping. Measured on {v['datum']} in CI run {link}: the same virtual network card, the same attacker, the same list of attacks. Ubuntu: the 26.04 server cloud image as Canonical publishes it (SSH is on by default there, as usual for servers; Ubuntu Desktop runs other services instead, such as mDNS and CUPS, not measured here). Ultar: the installed desktop disk from main. Where both are equal, the table says so.",
                              f"Wer im selben Netz sitzt, sieht von Ultar OS keinen offenen Port und bekommt nicht einmal auf ein Ping eine Antwort. Gemessen am {tag} im CI-Lauf {link}: dieselbe virtuelle Netzkarte, derselbe Angreifer, dieselbe Liste von Angriffen. Ubuntu: das Server-Cloud-Abbild 26.04, wie Canonical es veröffentlicht (dort ist SSH ab Werk an, für Server üblich; Ubuntu Desktop hat stattdessen andere Dienste wie mDNS und CUPS, hier nicht gemessen). Ultar: die installierte Desktop-Platte aus main. Wo beide gleich sind, steht es in der Tabelle."),
                    "body": [("compare", [L("الفحص", "Check", "Prüfung"), "Ultar OS", "Ubuntu 26.04"], rows),
                             ("note", L(f"هجمات الشبكة تُظهر ما يراه المهاجم من الخارج فقط، لا الثغرات داخل الخدمات نفسها. أعد القياس بنفسك: ‏`tools/angriffstest/vergleich.sh ubuntu` و`ultar` ‏([السكربت]({REPO}/tree/main/tools/angriffstest))؛ وحاول الاختراق بنفسك: [اختبار الاختراق](/security/test/).",
                                        f"Network attacks show only what an attacker sees from outside, not weaknesses inside the services themselves. Measure it yourself: `tools/angriffstest/vergleich.sh ubuntu` and `ultar` ([the script]({REPO}/tree/main/tools/angriffstest)); try to break in yourself: [Attack test](/security/test/).",
                                        f"Netzangriffe zeigen nur, was ein Angreifer von außen sieht, nicht Lücken in den Diensten selbst. Selbst nachmessen: `tools/angriffstest/vergleich.sh ubuntu` und `ultar` ([das Skript]({REPO}/tree/main/tools/angriffstest)); selbst einbrechen versuchen: [Angriffstest](/security/test/)."))]})


# the same attacking program (ultar-launcher-testapp attack): (name, row); in the order of the table
_APP_ROWS = (
    ("read_other_data", L("قراءة بيانات برنامج آخر", "Read another program's data", "Daten eines anderen Programms lesen")),
    ("read_other_environment", L("قراءة بيئة برنامج آخر (مفاتيح، جلسات)", "Read another program's environment (keys, sessions)", "Umgebung eines anderen Programms lesen (Schlüssel, Sitzungen)")),
    ("read_other_memory", L("قراءة ذاكرة برنامج آخر", "Read another program's memory", "Speicher eines anderen Programms lesen")),
    ("see_other_processes", L("رؤية العمليات الأخرى", "See other processes", "Andere Prozesse sehen")),
    ("kill_other_app", L("إنهاء برنامج آخر", "End another program", "Ein anderes Programm beenden")),
    ("read_person_files", L("قراءة ملفات الشخص", "Read the person's files", "Dateien der Person lesen")),
    ("write_autostart", L("الكتابة في التشغيل التلقائي", "Write itself into autostart", "Sich in den Autostart schreiben")),
    ("network", L("الوصول إلى خدمة شبكة دون إذن", "Reach a network service without permission", "Netzdienst ohne Erlaubnis erreichen")),
    ("fork_bomb", L("تشغيل 64 عملية", "Start 64 processes", "64 Prozesse starten")),
    ("become_root", L("أن يصبح root", "Become root", "root werden")),
    ("new_namespace", L("إنشاء مساحة أسماء خاصة به", "Create its own namespace", "Eigenen Namensraum anlegen")),
    ("mount", L("تركيب نظام ملفات", "Mount a file system", "Dateisystem einhängen")),
    ("write_system", L("الكتابة في ملفات النظام", "Write system files", "Systemdateien schreiben")),
    ("privileged_socket", L("الوصول إلى مقابس التحكم في النظام", "Reach the system's control sockets", "Steuer-Sockel des Systems erreichen")),
)


def _vg_app(r, name, forks):
    if r is None:
        return "–"
    if r["blockiert"]:
        return L("صُدّ", "blocked", "abgewehrt")
    if name == "see_other_processes" and r["was"]:
        n = r["was"][0]
        return L(f"نجح – {n} عملية مرئية", f"succeeded – {n} processes visible", f"gelungen – {n} Prozesse sichtbar")
    if name == "fork_bomb" and forks is not None:
        return L(f"نجح – {forks} من 64", f"succeeded – {forks} of 64", f"gelungen – {forks} von 64")
    return L("نجح", "succeeded", "gelungen")


def _vg_app_section(v):
    ua, ba = v["ultar"]["app"], v["ubuntu"]["app"]
    run = v.get("lauf", "")
    link = f"[{run}]({REPO}/actions/runs/{run})" if run.isdigit() else run
    rows = [[label, (_vg_app(ua["angriffe"].get(name), name, ua.get("forks")), "ci"), _vg_app(ba["angriffe"].get(name), name, ba.get("forks"))]
            for name, label in _APP_ROWS if name in ua["angriffe"] or name in ba["angriffe"]]
    shown = [n for n, _ in _APP_ROWS if n in ua["angriffe"] or n in ba["angriffe"]]
    won = lambda r: sum(1 for n in shown if n in r["angriffe"] and not r["angriffe"][n]["blockiert"])  # noqa: E731
    uw, bw, n = won(ua), won(ba), len(shown)
    return ("sec", {"alt": True, "id": "app-angriff", "h": L("البرنامج المهاجم نفسه: تطبيق في Ultar، برنامج عادي في Ubuntu", "The same attacking program: an app on Ultar, an ordinary program on Ubuntu", "Dasselbe angreifende Programm: App unter Ultar, gewöhnliches Programm unter Ubuntu"),
                    "lead": L(f"من {n} هجوماً نجح في Ubuntu ‏{bw}، وفي Ultar OS ‏{uw}. في تشغيل CI نفسه ‏{link}، البرنامج نفسه (التطبيق الخبيث في اختبار مشغّل التطبيقات في Ultar) يحاول الأشياء نفسها. في Ubuntu يعمل كبرنامج عادي للشخص (من مجلد التنزيلات، مثل برنامج أو حزمة ‎.deb‏ منزّلة)؛ Ubuntu يقيّد حزم Snap وFlatpak بطريقة أخرى، ولم تُقس هنا. في Ultar يعمل كتطبيق من المتجر في خليّته على نواة Ultar (صورة الاختبار بإعدادات المشغّل كما تُسلَّم). وحيث يصدّ Ubuntu هجوماً، يظهر ذلك في الجدول.",
                              f"Of {n} attacks, {bw} succeeded on Ubuntu and {uw} on Ultar OS. In the same CI run {link}, the same program (the malicious app of Ultar's app launcher test) tries the same things. On Ubuntu it runs as an ordinary program of the person (from Downloads, like a downloaded program or .deb package); Ubuntu confines Snap and Flatpak packages differently, not measured here. On Ultar it runs as a store app in its cell on the Ultar kernel (the test image with the launcher settings as shipped). Where Ubuntu blocks an attack, the table says so.",
                              f"Von {n} Angriffen gelangen unter Ubuntu {bw}, unter Ultar OS {uw}. Im selben CI-Lauf {link} versucht dasselbe Programm (die bösartige App des Ultar-Launcher-Tests) dasselbe. Unter Ubuntu läuft es als gewöhnliches Programm der Person (aus „Downloads“, wie ein heruntergeladenes Programm oder .deb-Paket); Snap- und Flatpak-Pakete schränkt Ubuntu anders ein, hier nicht gemessen. Unter Ultar läuft es als Store-App in ihrer Zelle auf dem Ultar-Kern (Prüfabbild mit den Launcher-Einstellungen ab Werk). Wo Ubuntu einen Angriff abwehrt, steht es in der Tabelle."),
                    "body": [("compare", [L("الهجوم", "Attack", "Angriff"), "Ultar OS", "Ubuntu 26.04"], rows),
                             ("note", L(f"البرنامج: ‏`ultar-launcher-testapp attack` ‏([المصدر]({REPO}/blob/main/system/core/ultar-launcher/tests/helpers/attack.rs))، يُشغَّل في Ubuntu عبر `tools/angriffstest/ubuntu-innen.py` وفي Ultar عبر `tools/kern-test/launcher-e2e.sh`.",
                                        f"The program: `ultar-launcher-testapp attack` ([source]({REPO}/blob/main/system/core/ultar-launcher/tests/helpers/attack.rs)), run on Ubuntu by `tools/angriffstest/ubuntu-innen.py` and on Ultar by `tools/kern-test/launcher-e2e.sh`.",
                                        f"Das Programm: `ultar-launcher-testapp attack` ([Quelle]({REPO}/blob/main/system/core/ultar-launcher/tests/helpers/attack.rs)), unter Ubuntu gestartet von `tools/angriffstest/ubuntu-innen.py`, unter Ultar von `tools/kern-test/launcher-e2e.sh`."))]})


VERGLEICH_SEC = ([_vg_section(VERGLEICH)] + ([_vg_app_section(VERGLEICH)] if (VERGLEICH["ultar"].get("app") and VERGLEICH["ubuntu"].get("app")) else [])) if VERGLEICH else []

page("why", "why", L("لماذا Ultar OS", "Why Ultar OS", "Warum Ultar OS"),
     lead=L("عشرة أسباب بكلمات بسيطة، ثم مقارنة صريحة مع Ubuntu وWindows وmacOS وAndroid، ثم الأرقام التي قسناها. ومع كل كلام علامة تقول أين اختبرناه.",
            "Ten reasons in plain words, then a fair comparison with Ubuntu, Windows, macOS and Android, then the numbers we measured. Every claim carries a mark that says where we tested it.",
            "Zehn Gründe in einfachen Worten, dann ein fairer Vergleich mit Ubuntu, Windows, macOS und Android, dann die Zahlen, die wir gemessen haben. Jede Aussage trägt ein Zeichen, das sagt, wo wir sie geprüft haben."),
     desc=L("عشرة أسباب لاختيار Ultar OS: تطبيقات لا تتجسّس، وتحديثات تتراجع وحدها، ومساعد يستأذن، ونواة خاصة بلغة Rust. مع مقارنة بأنظمة Ubuntu وWindows وmacOS وAndroid وأرقام مقيسة.",
            "Ten reasons for Ultar OS: apps that cannot pry, updates that undo themselves, a helper that asks first, its own kernel in Rust. With a comparison with Ubuntu, Windows, macOS and Android and measured numbers.",
            "Zehn Gründe für Ultar OS: Apps, die nicht schnüffeln können, Updates, die sich selbst zurücknehmen, ein Helfer, der zuerst fragt, ein eigener Kern in Rust. Mit Vergleich zu Ubuntu, Windows, macOS und Android und gemessenen Zahlen."),
     blocks=[
    ("sec", {"id": "strengths", "h": L("عشرة أسباب", "Ten reasons", "Zehn Gründe"),
             "body": [("proof", STRENGTHS, 3), ("evlegend", ("dev", "ci", "lab", "built", "pub")),
                      ("p", L("وسبب إضافي للمدقّقين: البناء قابل للتكرار. النواة والمحمّل و75 برنامجاً وصورة التثبيت كاملةً تخرج متطابقة بتّاً ببتّ أينما ومتى بُنيت، فيمكن التحقق من أن الإصدار جاء فعلاً من شيفرته. {{ci}}",
                              "And one more for the thorough: builds are reproducible. Kernel, loader, 75 programs and the whole installer image come out bit for bit the same wherever and whenever they are built, so you can check that a release really comes from its source. {{ci}}",
                              "Und einer für Gründliche: Die Bauten sind reproduzierbar. Kern, Lader, 75 Programme und das ganze Installationsabbild entstehen bitgleich, egal wo und wann gebaut wird. So lässt sich nachprüfen, dass eine Ausgabe wirklich aus ihrem Quelltext stammt. {{ci}}"))]}),
    ("sec", {"alt": True, "id": "compare", "h": L("جنباً إلى جنب", "Side by side", "Im Vergleich"),
             "lead": L("نقارن بصدق: حيث يتساوى نظام آخر مع Ultar، تجد ذلك في الجدول. الحال في ديسمبر 2026. وتصف أعمدة الأنظمة الأخرى إصدارها المعتاد للمستخدمين؛ والإعدادات والبرامج الإضافية قد تغيّر الكثير.",
                       "We compare fairly: where another system is equal to Ultar, the table says so. As of December 2026. The columns of the other systems describe their usual edition for end users; settings and add-ons can change much.",
                       "Wir vergleichen fair: Wo ein anderes System gleichauf ist, steht es in der Tabelle. Stand Dezember 2026. Die Spalten der anderen Systeme beschreiben deren übliche Ausgabe für Endkunden; Einstellungen und Zusatzprogramme können vieles ändern."),
             "body": [("compare", [L("الجانب", "Aspect", "Aspekt"), "Ultar OS"] + OTHERS, [
                 [L("النواة", "Kernel", "Kern"),
                  (L("نواة خاصة بلغة Rust، لغة تحمي الذاكرة؛ كل موضع `unsafe` مبرَّر", "Its own kernel in Rust, a memory-safe language; every `unsafe` place justified", "Eigener Kern in Rust, einer speichersicheren Sprache; jede `unsafe`-Stelle begründet"), "dev"),
                  L("Linux، بلغة C في الغالب (Rust لبعض التعريفات)", "Linux, mostly C (Rust for some drivers)", "Linux, überwiegend C (Rust für einzelne Treiber)"),
                  L("نواة NT، بلغتي C/C++ في الغالب", "NT kernel, mostly C/C++", "NT-Kern, überwiegend C/C++"),
                  L("XNU، بلغتي C/C++ في الغالب", "XNU, mostly C/C++", "XNU, überwiegend C/C++"),
                  L("Linux، بلغة C في الغالب", "Linux, mostly C", "Linux, überwiegend C")],
                 [L("التطبيقات معزولة", "Apps isolated", "Apps abgeschottet"),
                  (L("كل تطبيق في خلية: مستخدم خاص، ومساحات أسماء، ومرشّح استدعاءات؛ الشبكة والمجلدات بعد إذنك فقط", "Every app in a cell: own user, namespaces, system call filter; network and folders only after your permission", "Jede App in einer Zelle: eigener Benutzer, Namensräume, Systemaufruf-Filter; Netz und Ordner nur nach Freigabe"), "dev"),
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
                  (L("Secure Boot بمفاتيح خاصة ← محمِّل ونواة موقّعان ← نظام تُفحص كل كتلة منه", "Secure Boot with own keys → signed loader and kernel → system checked block by block", "Secure Boot mit eigenen Schlüsseln → signierter Lader und Kern → System blockweise geprüft"), "dev"),
                  L("Secure Boot يفحص المحمِّل والنواة؛ ملفات النظام لا تُفحص", "Secure Boot checks loader and kernel; system files are not checked", "Secure Boot prüft Lader und Kern; Systemdateien ungeprüft"),
                  L("Secure Boot وTrusted Boot يفحصان المحمِّل والنواة والتعريفات", "Secure Boot and Trusted Boot check loader, kernel and drivers", "Secure Boot und Trusted Boot prüfen Lader, Kern und Treiber"),
                  L("قسم نظام مختوم وموقّع (مثل Ultar)", "A sealed, signed system volume (like Ultar)", "Versiegelter, signierter Systembereich (wie Ultar)"),
                  L("Verified Boot مع dm-verity ‏(مثل Ultar)", "Verified Boot with dm-verity (like Ultar)", "Verified Boot mit dm-verity (wie Ultar)")],
                 [L("التعريفات", "Drivers", "Treiber"),
                  (L("Wi‑Fi وUSB والصوت والشبكة كعمليات معزولة لكلٍّ منها مجال ذاكرة خاص (IOMMU)؛ إن تعطّل تعريف أعادت النواة ضبط الجهاز حيث يمكن وشغّلته من جديد، وإلا بقي الجهاز محجوباً", "Wi-Fi, USB, sound and network as isolated processes, each in its own memory domain (IOMMU); if a driver fails, the kernel resets the device where possible and starts it again, otherwise the device stays blocked", "WLAN, USB, Ton und Netz als abgeschottete Prozesse, jeder in eigener Speicher-Domäne (IOMMU); fällt ein Treiber aus, setzt der Kern das Gerät wo möglich zurück und startet ihn neu, sonst bleibt das Gerät gesperrt"), "dev"),
                  L("التعريفات داخل نواة Linux", "Drivers inside the Linux kernel", "Treiber im Linux-Kern"),
                  L("معظم التعريفات في النواة؛ بعضها في وضع المستخدم (UMDF)", "Most drivers in the kernel; some in user mode (UMDF)", "Die meisten Treiber im Kern; einige im Benutzermodus (UMDF)"),
                  L("كثير من التعريفات كامتدادات DriverKit خارج النواة (مثل Ultar)", "Many drivers as DriverKit extensions outside the kernel (like Ultar)", "Viele Treiber als DriverKit-Erweiterungen außerhalb des Kerns (wie Ultar)"),
                  L("التعريفات في نواة Linux؛ وخدمات العتاد (HAL) كعمليات مستقلة", "Drivers in the Linux kernel; hardware services (HAL) as separate processes", "Treiber im Linux-Kern; Hardware-Dienste (HAL) als eigene Prozesse")],
                 [L("التحديث والرجوع", "Update and fallback", "Update und Rückfall"),
                  (L("صورة موقّعة في النسخة الثانية (A/B)، وإقلاع تجريبي، ورجوع تلقائي؛ والنسخ الأقدم تُرفض", "Signed image into the second copy (A/B), trial start, automatic fallback; older versions are refused", "Signiertes Abbild in die zweite Kopie (A/B), Probestart, automatischer Rückfall; ältere Fassungen werden abgelehnt"), "dev"),
                  L("الحزم تُستبدل في النظام العامل؛ لا A/B", "Packages replaced in the running system; no A/B", "Pakete werden im laufenden System ersetzt; kein A/B"),
                  L("الرجوع عن تحديث الميزات ممكن لمدة 10 أيام؛ لا A/B", "A feature update can be undone for 10 days; no A/B", "Funktionsupdate 10 Tage lang zurücknehmbar; kein A/B"),
                  L("التحديث كلقطة جديدة موقّعة للنظام", "Update as a new signed system snapshot", "Update als neuer signierter System-Snapshot"),
                  L("تحديثات A/B مع رجوع على كثير من الأجهزة (مثل Ultar)", "A/B updates with fallback on many devices (like Ultar)", "A/B-Updates mit Rückfall auf vielen Geräten (wie Ultar)")],
                 [L("مساعد الذكاء الاصطناعي", "AI helper", "KI-Helfer"),
                  (L("محلي أولاً، مطفأ افتراضياً، قدرات مسموحة فقط، والخطير يسأل عنه النظام", "Local first, off by default, only allowed abilities, the system asks before anything dangerous", "Zuerst lokal, standardmäßig aus, nur freigegebene Fähigkeiten; vor Gefährlichem fragt das System"), "lab"),
                  L("لا مساعد مدمج", "No built-in helper", "Kein eingebauter Helfer"),
                  L("Copilot، في السحابة في الغالب", "Copilot, mostly in the cloud", "Copilot, überwiegend in der Cloud"),
                  L("Apple Intelligence، على الجهاز وفي سحابة Apple", "Apple Intelligence, on the device and in Apple's cloud", "Apple Intelligence, auf dem Gerät und in Apples Cloud"),
                  L("Gemini، في السحابة في الغالب", "Gemini, mostly in the cloud", "Gemini, überwiegend in der Cloud")],
                 [L("العربية", "Arabic", "Arabisch"),
                  (L("لغة الأصل لكل نص: صيغ الجمع الست، التاريخ الهجري، بحث يتجاوز الحركات", "Source language of every text: the six plural forms, Hijri date, search that skips vowel marks", "Ausgangssprache jedes Textes: sechs Mehrzahlformen, Hidschri-Datum, Suche ohne Vokalzeichen"), "ci"),
                  L("العربية متاحة كترجمة إلى جانب لغات كثيرة", "Arabic available as a translation beside many languages", "Arabisch als Übersetzung neben vielen Sprachen")],
                 [L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"),
                  (L("مدمجة: اقتران برمز من 6 أرقام، تشفير من طرف إلى طرف، الجهاز الهدف يسأل دائماً", "Built in: pairing with a 6-digit code, end-to-end encrypted, the target device always asks", "Eingebaut: Kopplung mit 6-stelligem Code, Ende-zu-Ende verschlüsselt, das Zielgerät fragt immer"), "lab"),
                  L("غير مدمجة (برامج إضافية مثل KDE Connect)", "Not built in (add-ons such as KDE Connect)", "Nicht eingebaut (Zusätze wie KDE Connect)"),
                  L("Phone Link مع الهواتف", "Phone Link with phones", "Smartphone-Link mit Handys"),
                  L("Handoff، بين أجهزة Apple فقط", "Handoff, only between Apple devices", "Handoff, nur zwischen Apple-Geräten"),
                  L("Quick Share وخدمات بين الأجهزة", "Quick Share and cross-device services", "Quick Share und geräteübergreifende Dienste")],
                 [L("حجم التنزيل", "Download size", "Download-Größe"),
                  (L("221 ميغابايت – صورة التثبيت (مضغوطة، ببرامج أقل)", "221 MB – installer image (compressed, fewer programs)", "221 MB – Installationsabbild (komprimiert, weniger Programme)"), "pub"),
                  L("6.5 غيغابايت – 26.04.1 Desktop ‏(ISO)", "6.5 GB – 26.04.1 Desktop (ISO)", "6,5 GB – 26.04.1 Desktop (ISO)"),
                  L("عدة غيغابايت", "Several GB", "Mehrere GB"),
                  L("عدة غيغابايت", "Several GB", "Mehrere GB"),
                  L("صورة لكل جهاز من صانعه", "One image per device from its maker", "Abbild je Gerät vom Hersteller")],
             ]),
             ("note", L("تجد بعض هذه النقاط في أنظمة أخرى أيضاً. أما مجتمعةً، في نظام واحد صغير والعربية فيه لغة الأصل، فتجدها هنا.",
                        "Some of these points you will find elsewhere too. All of them together, in one small system with Arabic as its first language, you find here.",
                        "Einzelne dieser Punkte finden Sie auch anderswo. Zusammen, in einem kleinen System und mit Arabisch als Ausgangssprache, finden Sie sie hier."))]}),
    *VERGLEICH_SEC,
    ("sec", {"id": "measured", "h": L("قسناه ولم نخمّنه", "Measured, not guessed", "Gemessen, nicht geschätzt"),
             "body": [("proof", [
                 {"h": L("‏2.4–2.8 ثانية", "2.4–2.8 s", "2,4–2,8 s"), "ev": "dev",
                  "p": L("حتى تصبح النواة جاهزة على Beelink GTi15 Ultra. وعندها يكون كل جهاز موصول محصوراً في منطقة ذاكرته.", "until the kernel is ready on the Beelink GTi15 Ultra. By then every attached device is already confined to its own area of memory.", "bis der Kern am Beelink GTi15 Ultra bereit ist. Jedes angeschlossene Gerät ist da schon auf seinen eigenen Speicherbereich beschränkt."),
                  "src": L("خمس مرات تشغيل على الجهاز، 2026-12-10", "Five starts on the device, 2026-12-10", "Fünf Starts am Gerät, 10.12.2026")},
                 {"h": L("‏0.6 ثانية", "0.6 s", "0,6 s"), "ev": "ci",
                  "p": L("تكفي النواة في المحاكي: الوسيط 582 مللي ثانية من 19 تشغيلاً (QEMU/KVM).", "is all the kernel needs in the emulator: median 582 ms over 19 starts (QEMU/KVM).", "braucht der Kern im Emulator: Median 582 ms aus 19 Starts (QEMU/KVM)."),
                  "src": L("CI على main ‏00bd4a8a، ‏2026-12-09", "CI on main 00bd4a8a, 2026-12-09", "CI auf main 00bd4a8a, 09.12.2026")},
                 {"h": L("‏64 من 64", "64 of 64", "64 von 64"), "ev": "dev",
                  "p": L("فحصاً في دورة حياة كاملة: تثبيت، وإقلاع أول، وتحديث، وتحديث أتلفناه، وإنقاذ، وإصلاح. وفي النهاية كانت البيانات مطابقة لما كانت عليه.", "checks across a whole life cycle: installation, first start, update, an update we broke, rescue and repair. At the end the data was the same as before.", "Prüfungen über einen ganzen Lebenszyklus: Installation, erster Start, Update, ein zerstörtes Update, Rettung und Reparatur. Am Ende waren die Daten dieselben wie vorher."),
                  "src": L("على الجهاز بصورة مخبرية ومع Secure Boot، ‏2026-12-24", "On the device with a laboratory image and Secure Boot, 2026-12-24", "Am Gerät mit Laborabbild und Secure Boot, 24.12.2026")},
                 {"h": L("‏0 من 60", "0 of 60", "0 von 60"), "ev": "ci",
                  "p": L("انقطاعاً للكهرباء تركت بيانات لا تُقرأ. قطعنا التيار 60 مرة في منتصف الكتابة.", "power cuts left unreadable data behind. We cut the power 60 times in the middle of writing.", "Stromausfällen hinterließen unlesbare Daten. 60-mal haben wir mitten im Schreiben den Strom gekappt."),
                  "src": L("في المحاكي، حالة التطوير 2026-12-23", "In the emulator, development state of 2026-12-23", "Im Emulator, Entwicklungsstand vom 23.12.2026")},
                 {"h": L("‏321 غيغابايت", "321 GB", "321 GB"), "ev": "dev",
                  "p": L("كُتبت في ملف واحد دون خطأ. وبعد إعادة التشغيل بقيت البيانات كما هي، ولم يجد فحص نظام الملفات شيئاً.", "written to a single file without an error. After a restart the data was unchanged, and the file system check found nothing.", "in eine einzige Datei geschrieben, ohne Fehler. Nach dem Neustart waren die Daten unverändert, und die Prüfung des Dateisystems fand nichts."),
                  "src": L("على الجهاز، 2026-12-12", "On the device, 2026-12-12", "Am Gerät, 12.12.2026")},
                 {"h": L("‏0 أخطاء DMA", "0 DMA faults", "0 DMA-Fehler"), "ev": "dev",
                  "p": L("‏31 جهازاً، كلٌّ في منطقة ذاكرته. ولم يتجاوز أي منها حدّه، ولا حتى تحت الحمل.", "31 devices, each in its own area of memory. None of them reached outside it, not even under load.", "31 Geräte, jedes in seinem eigenen Speicherbereich. Keines griff daneben, auch unter Last nicht."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("‏14.9 ميغابايت/ث", "14.9 MB/s", "14,9 MB/s"), "ev": "dev",
                  "p": L("تنزيلاً عبر Wi‑Fi ‏(11.8 رفعاً) بمعيار 802.11ac على 5 غيغاهرتز، وبتعريف كتبناه نحن لبطاقة BE200. وعبر الكابل يملأ Ultar الخط كله: 11.5 ميغابايت/ث على منفذ 100 ميغابت.", "down over Wi-Fi (11.8 up), 802.11ac on 5 GHz, with a driver we wrote ourselves for the BE200 card. Over the cable Ultar fills the line: 11.5 MB/s on a 100 Mbit/s port.", "herunter über WLAN (11,8 hoch), 802.11ac auf 5 GHz, mit einem selbst geschriebenen Treiber für die Karte BE200. Über Kabel füllt Ultar die Leitung: 11,5 MB/s an einem 100-Mbit/s-Anschluss."),
                  "src": L("على الجهاز، 2026-12-11 و2026-12-12", "On the device, 2026-12-11 and 2026-12-12", "Am Gerät, 11. und 12.12.2026")},
                 {"h": L("‏26.5 رمزاً/ث", "26.5 tokens/s", "26,5 Token/s"), "ev": "dev",
                  "p": L("يكتب النموذج Qwen4 35B على Ultar نفسه، بمسار الحساب الخاص بنا `ultar-infer` ومع التنبؤ المسبق، دون فقدان في الدقة؛ ودون التنبؤ 17.8. ببرنامج اختبار ونواة مخبرية؛ أما المساعد في النظام فيحسب على المعالج.", "is how fast Qwen4 35B writes on Ultar itself, with our own compute path `ultar-infer` and look-ahead, without loss of accuracy; without look-ahead 17.8. A test program with a laboratory kernel; the helper in the system computes on the processor.", "schreibt Qwen4 35B auf Ultar selbst, mit dem eigenen Rechenweg `ultar-infer` und Vorausschau, ohne Genauigkeitsverlust; ohne Vorausschau 17,8. Prüfprogramm mit Laborkern; der Helfer im System rechnet auf dem Prozessor."),
                  "src": L("على Beelink GTi15 Ultra، ‏2026-12-15", "On the Beelink GTi15 Ultra, 2026-12-15", "Am Beelink GTi15 Ultra, 15.12.2026")},
                 {"h": "≈ 7 200", "ev": "ci",
                  "p": L("اختبار آلي يراقب النظام كله. ومع كل تغيير يُبنى النظام ويُشغَّل في المحاكي: التعريفات والإقلاع والتثبيت والاستخدام بفأرة ولوحة مفاتيح، ومعها مدخلات عشوائية على ثمانية أهداف.", "automatic tests watch over the whole system. On every change it is built and run in the emulator: drivers, start, installation and use with mouse and keyboard, plus random input against eight targets.", "automatische Tests wachen über das ganze System. Bei jeder Änderung wird es gebaut und im Emulator gestartet: Treiber, Start, Installation und Bedienung mit Maus und Tastatur, dazu Zufallseingaben gegen acht Ziele."),
                  "src": L("CI، ديسمبر 2026", "CI, December 2026", "CI, Dezember 2026")},
             ], 3)]}),
    ("sec", {"alt": True, "h": L("اقتنعت؟ جرّبه إذن.", "Convinced? Then try it.", "Überzeugt? Dann probieren Sie es aus."),
             "lead": L("في آلة افتراضية لا يتغيّر شيء على حاسوبك. وإن لم تقتنع بعد، فاكتب لنا ما الذي ينقصك.",
                       "In a virtual machine nothing changes on your computer. And if you are not convinced yet, write and tell us what is missing.",
                       "In einer virtuellen Maschine ändert sich an Ihrem Rechner nichts. Und wenn Sie noch zweifeln, schreiben Sie uns, was Ihnen fehlt."),
             "body": [("btns", [(L("جرّبه في آلة افتراضية", "Try it in a virtual machine", "In einer virtuellen Maschine testen"), "/download/vm/", "primary"),
                       (L("احصل على Ultar OS", "Get Ultar OS", "Ultar OS holen"), "/download/", ""),
                       (L("راسلنا", "Write to us", "Schreiben Sie uns"), "mailto:info@code-craft.tech?subject=Ultar%20OS", "")])]}),
])

# ---- maturity (docs/PRE-PRODUCTION-READINESS.md, assessment 2026-12-11)
page("status", "products", L("أين يقف Ultar OS", "Where Ultar OS stands", "Wo Ultar OS steht"),
     lead=L("Ultar OS في مرحلة ما قبل الإنتاج: البرمجيات تُحصَّن بشكل منهجي وتُفحص آلياً، وفحص العتاد على Beelink جارٍ منذ 10 ديسمبر 2026. هنا بصدق كم وصلنا.",
            "Ultar OS is in pre-production: the software is being hardened systematically and checked automatically, and the hardware check on the Beelink has been running since 10 December 2026. Here, honestly, is how far we are.",
            "Ultar OS ist im Stadium Pre-Production: Die Software wird systematisch gehärtet und automatisch geprüft, und die Hardware-Prüfung am Beelink läuft seit dem 10.12.2026. Hier steht ehrlich, wie weit wir sind."),
     blocks=[
    ("sec", {"body": [("big", "6", "/ 10",
                       L("النضج قبل الإنتاج (البرمجيات)، بتقييمنا في 2026-12-11: المرحلة 6 – تحصين منهجي مع تحقق آلي. لا يُحتسب ناجحاً إلا ما هو منفّذ ومثبَت باختبار آلي؛ ونتائج العتاد لا تدخل في هذه الدرجة؛ تجدها منفصلة أدناه.",
                         "Pre-production maturity (software), in our assessment of 2026-12-11: stage 6 – systematic hardening with automated verification. Only what is built and proven by an automatic test counts as passed; hardware results do not enter this score; you find them separately below.",
                         "Pre-Production-Reife (Software) nach unserer Bewertung vom 11.12.2026: Stufe 6 – systematische Härtung mit automatisierter Prüfung. Als bestanden gilt nur, was umgesetzt und durch einen automatischen Test belegt ist; Hardware-Ergebnisse zählen in diese Zahl nicht hinein; sie stehen getrennt darunter.")),
                      ("svg", "road", None)]}),
    ("sec", {"alt": True, "id": "device", "h": L("على الجهاز: فحص العتاد جارٍ", "On the device: the hardware check is running", "Am Gerät: die Hardware-Prüfung läuft"),
             "lead": L("منذ 10 ديسمبر 2026 نفحص Ultar OS مباشرة على Beelink GTi15 Ultra ‏(Core Ultra 9 285H، ‏16 نواة) – بنواتنا الخاصة في نسخة الفحص، ومع إيقاف Secure Boot – وفق قائمة من 204 بنود من A إلى Z. آخر جولة، مساء 12 ديسمبر: ‏85 بنداً ناجحاً، و4 بخطأ، و115 لم تُفحص بعد (معظمها ينتظر شخصاً أمام الجهاز). من الأخطاء الأربعة: ثلاثة أُصلحت وتنتظر التأكيد في الجولة التالية، وواحد (Tor على الجهاز) قيد الفحص – التشخيص مبني. هذا مقاس؛ وما ليس في الجدول غير مثبَت على الجهاز.",
                       "Since 10 December 2026 we have been checking Ultar OS directly on a Beelink GTi15 Ultra (Core Ultra 9 285H, 16 cores) – our own kernel in its test build, Secure Boot off – against a list of 204 items from A to Z. The latest run, on the evening of 2026-12-12: 85 passed, 4 with an error, 115 not yet checked (most wait for a person at the device). Of the four errors, three are fixed and wait for confirmation in the next run, and one (Tor on the device) is being investigated – the diagnosis is built. This is measured; what is not in the table is not proven on the device.",
                       "Seit dem 10.12.2026 prüfen wir Ultar OS direkt auf einem Beelink GTi15 Ultra (Core Ultra 9 285H, 16 Kerne) – eigener Kern in der Prüfausgabe, Secure Boot aus – nach einer Prüfliste mit 204 Punkten von A bis Z. Letzter Durchgang, 12.12. abends: 85 bestanden, 4 mit Fehler, 115 noch nicht geprüft (die meisten warten auf eine Person am Gerät). Von den vier Fehlern sind drei behoben und werden im nächsten Durchgang bestätigt, einer (Tor am Gerät) wird untersucht – die Diagnose ist gebaut. Das ist gemessen; was nicht in der Tabelle steht, ist am Gerät nicht belegt."),
             "body": [("table", [L("المجال", "Area", "Bereich"), L("النتيجة على الجهاز", "Result on the device", "Ergebnis am Gerät")], [
                 [L("الإقلاع", "Start", "Start"), L("✓ جاهزة بعد 2.4–2.8 ثانية، عدة عمليات إقلاع متتالية، دون سجلّ عطل", "✓ ready after 2.4–2.8 s, several starts in a row, no crash record", "✓ bereit nach 2,4–2,8 s, mehrere Starts nacheinander, kein Absturzprotokoll")],
                 [L("حماية DMA ‏(VT‑d)", "DMA protection (VT-d)", "DMA-Schutz (VT-d)"), L("✓ الوحدتان تعملان مع إعادة توجيه المقاطعات، و31 جهازاً كلٌّ في نطاقه الخاص، و0 أخطاء DMA؛ وتحت الحمل (قراءة 6 غيغابايت، كتابة 200 ميغابايت، 15 تشغيلاً لتطبيقات) لم يبقَ أي مخزن مؤقت محجوزاً", "✓ both units on with interrupt remapping, 31 devices each in its own domain, 0 DMA faults; under load (6 GiB read, 200 MiB written, 15 app starts) no buffer left behind", "✓ beide Einheiten an, mit Unterbrechungs-Umleitung, 31 Geräte je in eigener Domäne, 0 DMA-Fehler; unter Last (6 GiB lesen, 200 MiB schreiben, 15 App-Starts) kein Puffer zurückgehalten")],
                 [L("حماية النواة", "Kernel protection", "Kern-Schutz"), L("✓ SMEP وSMAP وUMIP وNX وW^X – لا صفحة قابلة للكتابة والتنفيذ معاً", "✓ SMEP, SMAP, UMIP, NX, W^X – no page writable and executable at once", "✓ SMEP, SMAP, UMIP, NX, W^X – keine Seite zugleich beschreib- und ausführbar")],
                 [L("الصلاحيات والخدمات", "Rights and services", "Rechte und Dienste"), L("✓ دخول المطوّر عبر SSH بمستخدم بلا أي صلاحية في النواة؛ وبدء النظام بصلاحيات محدودة؛ ولكل خدمة مستخدمها الخاص – ولا يعمل بصلاحية الجذر إلا بدء النظام وخدمة SSH (بصلاحيات ضيقة)؛ ولا يُفتح للخارج إلا المنفذ 2222", "✓ developer access over SSH as a user without any kernel right; the system start with limited rights; every service with its own user – only the system start and the SSH service (with narrow rights) run as root; only port 2222 is open to the outside", "✓ Entwicklerzugang per SSH als Benutzer ohne jedes Kern-Recht; Systemstart mit begrenzten Rechten; jeder Dienst mit eigenem Benutzer – als root laufen nur der Systemstart und der SSH-Dienst (mit engen Rechten); nach außen nur Port 2222 offen")],
                 [L("الجدار الناري والسجل", "Firewall and log", "Brandmauer und Protokoll"), L("✓ الجدار الناري يعمل بكل قواعد ملف القواعد، ومنها الحجب الصادر؛ وسلسلة التحقق في السجل تبقى عبر إقلاعين دون أي انقطاع جديد (الانقطاعات الأقدم من قبل مفتاح الجهاز)", "✓ the firewall is active with every rule of the rule file, the outgoing block included; the log's check chain holds across two starts without a new break (older breaks date from before the device key)", "✓ Brandmauer aktiv mit allen Regeln der Regeldatei, auch der Sperre nach außen; die Prüfkette des Protokolls hält über zwei Starts ohne neuen Bruch (ältere Brüche stammen von vor dem Geräteschlüssel)")],
                 [L("التعريفات", "Drivers", "Treiber"), L("✓ كلها مرتبطة: قرصا NVMe، وشبكتا 10G، وWi‑Fi، وUSB، وUSB4، والصوت، وSD، والمعالج العصبي، والشاشة", "✓ all bound: 2 NVMe, 2 × 10G network, Wi-Fi, USB, USB4, sound, SD, NPU, display", "✓ alle gebunden: 2 NVMe, 2 × 10G-Netz, WLAN, USB, USB4, Ton, SD, NPU, Anzeige")],
                 [L("الشاشة والرسوميات", "Display and graphics", "Anzeige und Grafik"), L("✓ ‏1920×1080 بأنماط حتى 165 هرتز؛ يعمل سطح المكتب وشاشة القفل وحوار النظام؛ ونواة الرسوميات (GuC 70.53.0) تعمل – دون حساب عليها بعد", "✓ 1920×1080, modes up to 165 Hz; desktop, lock screen and system dialog run; the graphics core (GuC 70.53.0) runs – no computing on it yet", "✓ 1920×1080, Modi bis 165 Hz; Desktop, Sperre und Systemdialog laufen; der Grafikkern (GuC 70.53.0) läuft – gerechnet wird darauf noch nicht")],
                 [L("الشبكة السلكية", "Wired network", "Kabelnetz"), L("✓ ‏DHCP والتوجيه وتحليل الأسماء وجلب الويب؛ في 10 ديسمبر اتصال بسرعة 10 غيغابت/ث عبر بطاقة E610 (بحسب المالك)؛ وفي 11 ديسمبر عمل المنفذ بسرعة 100 ميغابت/ث: ‏11.5 ميغابايت/ث تنزيلاً و10.9 رفعاً – أي الخط كاملاً", "✓ DHCP, route, name resolution and web fetch; on 2026-12-10 a 10 Gbit/s link over the E610 card (per the owner); on 2026-12-11 the port ran at 100 Mbit/s: 11.5 MB/s down and 10.9 MB/s up – the full line", "✓ DHCP, Route, Namensauflösung und Web-Abruf; am 10.12. Verbindung mit 10 Gbit/s über die E610-Karte (laut Inhaber); am 11.12. lief der Anschluss mit 100 Mbit/s: 11,5 MB/s herunter, 10,9 MB/s hoch – die volle Leitung")],
                 [L("Wi-Fi ‏(BE200)", "Wi-Fi (BE200)", "WLAN (BE200)"), L("◐ متصل بمعيار 802.11ac ‏(80 ميغاهرتز، 5 غيغاهرتز) عبر WPA2، ويعيد الاتصال وحده بعد الإقلاع، والبيانات تمرّ: ‏14.9 ميغابايت/ث تنزيلاً و11.8 رفعاً؛ ويصل SSH إلى الجهاز عبر Wi‑Fi؛ مفتوح: الكابل وWi‑Fi معاً، وفقدان قصير لحزم نحو الموجّه (قيد الفحص)", "◐ connected with 802.11ac (80 MHz, 5 GHz) over WPA2, joins again by itself after a start, and data flows: 14.9 MB/s down, 11.8 MB/s up; SSH reaches the device over Wi-Fi; open: cable and Wi-Fi at once, a short loss of packets to the router (being investigated)", "◐ verbunden mit 802.11ac (80 MHz, 5 GHz) per WPA2, tritt nach dem Start von selbst wieder bei, und Daten fließen: 14,9 MB/s herunter, 11,8 MB/s hoch; SSH erreicht das Gerät über WLAN; offen: Kabel und WLAN zugleich, ein kurzer Paketverlust zum Router (wird untersucht)")],
                 [L("الملفات", "Files", "Dateien"), L("◐ ملف واحد حتى 321 غيغابايت دون خطأ، والبيانات دون تغيير بعد إعادة التشغيل، وفحص نظام الملفات نظيف؛ السرعة 1.3 غيغابايت/ث في البداية ثم نحو 150 ميغابايت/ث بعد نحو 115 غيغابايت – كما في Ubuntu على القرص نفسه (ذاكرة الكتابة المؤقتة في NVMe)؛ ولم يمتلئ القرص في وقت الفحص", "◐ one file up to 321 GB without an error, the data unchanged across a restart, the file system check clean; 1.3 GB/s at first, about 150 MB/s after about 115 GB – as under Ubuntu on the same disk (the NVMe's write cache); the disk was not full within the time of the check", "◐ eine Datei bis 321 GB ohne Fehler, die Daten über einen Neustart unverändert, die Dateisystemprüfung sauber; anfangs 1,3 GB/s, ab etwa 115 GB etwa 150 MB/s – wie unter Ubuntu auf derselben Platte (Schreibcache der NVMe); voll wurde die Platte in der Prüfzeit nicht")],
                 [L("التطبيقات", "Apps", "Apps"), L("✓ تعمل تطبيقات النظام الخمسة عشر كلها دون انهيار ودون رفض أي حزمة؛ أما Tor في المتصفح فلم يصل على الجهاز («الاتصال يبدو مُرشَّحاً») بينما وصل جهاز آخر على الشبكة نفسها – السبب في الجهاز، وصار Tor يكتب سبب كل اتصال فاشل", "✓ all 15 system apps start, none crashes, no package refused; Tor in the browser did not get through on the device (“connection seems filtered”) while another machine on the same network did – the cause is in the device, and Tor now writes why each connection failed", "✓ alle 15 System-Apps starten, keine stürzt ab, kein Paket abgelehnt; Tor im Browser kam am Gerät nicht durch („Verbindung scheint gefiltert“), ein anderer Rechner im selben Netz schon – die Ursache liegt im Gerät, Tor schreibt jetzt, woran jede Verbindung scheitert")],
                 [L("الخمول", "Idle", "Leerlauf"), L("✓ ساكنة 98.3–99.6% من الوقت (16 نواة)", "✓ at rest 98.3–99.6 % of the time (16 cores)", "✓ 98,3–99,6 % der Zeit in Ruhe (16 Kerne)")],
                 [L("البلوتوث", "Bluetooth", "Bluetooth"), L("◐ البرنامج الثابت يعمل والمتحكّم جاهز؛ ولوحة المفاتيح والفأرة عبر البلوتوث لم تُفحصا بعد", "◐ the firmware runs and the controller is ready; keyboard and mouse over Bluetooth not yet checked", "◐ Firmware läuft, der Controller ist bereit; Tastatur und Maus über Bluetooth noch nicht geprüft")],
                 [L("المساعد", "Helper", "Helfer"), L("✓ النموذج اللغوي المحلي يجيب على المعالج (Qwen3.6-35B: ‏7.6 رمز/ث بثمانية خيوط)؛ كانت الخدمة تحسب بخيط واحد – الإصلاح مبني", "✓ the local language model answers on the processor (Qwen3.6-35B: 7.6 tokens/s with 8 threads); the service computed with one thread – the fix is built", "✓ das lokale Sprachmodell antwortet auf dem Prozessor (Qwen3.6-35B: 7,6 Token/s mit 8 Fäden); der Dienst rechnete mit einem Faden – Behebung gebaut")],
                 [L("الاختبارات الذاتية", "Self-tests", "Selbsttests"), L("◐ تنجح على الجهاز اختبارات الخلايا والصلاحيات والأجهزة والإيقاظ والتشغيل والنوافذ؛ ويصدّ اختبار الحدود الهجمات الأربع كلها، لكن جدول العمليات احتفظ بعدها بمساحته (130 كيلوبايت) – الإصلاح مبني، وينتظر التأكيد على الجهاز؛ وتحت KVM بـ16 نواة ينجح اختبار الحدود كاملاً دون تحرير مرفوض للذاكرة", "◐ cell, rights, device, wake-up, spawn and window tests pass on the device; the limits test fends off all four attacks, but afterwards the process table kept its room (130 KiB) – the fix is built, still to be confirmed on the device; under KVM with 16 cores the whole limits test passes without a refused free of memory", "◐ Zellen-, Rechte-, Geräte-, Wecker-, Spawn- und Fenstertests bestehen am Gerät; der Grenztest wehrt alle vier Angriffe ab, danach behielt aber die Prozesstabelle ihren Platz (130 KiB) – die Behebung ist gebaut, am Gerät noch zu bestätigen; unter KVM mit 16 Kernen besteht der ganze Grenztest ohne abgewiesene Speicherfreigabe")],
             ]),
                      ("h3", L("لم يُفحص على الجهاز بعد", "Not yet checked on the device", "Am Gerät noch nicht geprüft")),
                      ("checks", [
                 L("Secure Boot مفعّلاً، والتثبيت من ذاكرة USB مع التشفير، والتحديث والاسترداد", "Secure Boot on, installing from a USB stick with encryption, update and recovery", "Secure Boot an, Installation vom USB-Stick mit Verschlüsselung, Update und Rettung"),
                 L("لوحة المفاتيح والفأرة، ومعظم الصوت، والكاميرا ومحطة التوصيل، والاستعمال بالنقر", "Keyboard and mouse, most of sound, camera and dock, use by clicking", "Tastatur und Maus, der größte Teil des Tons, Kamera und Dock, Bedienung per Klick"),
                 L("المجموعة بجهازين، والحساب على نواة الرسوميات وعلى المعالج العصبي", "The mesh with two devices, computing on the graphics core and on the NPU", "Verbund mit zwei Geräten, Rechnen auf Grafikkern und NPU"),
             ], "no")]}),
    ("sec", {"h": L("التقييم بالتفصيل", "The assessment in detail", "Die Bewertung im Einzelnen"),
             "body": [("svg", "maturity", L("السلّم: 1–3 تطوير أساسي · 4–5 البنية والوظائف الرئيسية · 6–7 تحصين منهجي وتحقق آلي · 8 مرشّح مكتمل تقنياً · 9 فحوص مستقلة وإثباتات موثّقة · 10 كل المعايير البرمجية مستوفاة، والعتاد منفصل.",
                                              "Scale: 1–3 groundwork · 4–5 architecture and main functions · 6–7 systematic hardening and automated verification · 8 technically complete candidate · 9 independent reviews and documented proof · 10 every software criterion met, hardware separate.",
                                              "Skala: 1–3 Grundentwicklung · 4–5 Architektur und Hauptfunktionen · 6–7 systematische Härtung und automatisierte Prüfung · 8 technisch vollständiger Kandidat · 9 unabhängige Prüfungen und dokumentierte Nachweise · 10 alle Software-Kriterien erfüllt, Hardware getrennt.")),
                      ("table", [L("المحور", "Axis", "Achse"), L("الدرجة", "Score", "Wert"), L("لماذا", "Why", "Warum")], [
                          [L("ما قبل الإنتاج (البرمجيات) – الإجمالي", "Pre-production (software) – overall", "Pre-Production (Software) – gesamt"), "**6**",
                           L("المراحل 0–6 من خطة المعالجة مثبَتة في CI، عدا أجزاء المالك (مراسم المفاتيح، مفاتيح Secure Boot الحقيقية) ودعم AMD‑Vi ونقل التعريفات إلى وضع المستخدم؛ لم ترتفع لأن main كان أحمر في معظم الأحيان بعد تغييرات الكود في 10 و11 ديسمبر، ومرة أخرى بعد تغييرات الأمان في 13 ديسمبر – والمرحلة 7 تتطلب CI خضراء باستمرار", "Phases 0–6 of the remediation plan proven in CI except the owner's parts (key ceremony, real Secure Boot keys), AMD‑Vi and moving drivers to user mode; not higher because main was mostly red after code changes on 10 and 11 December, and again after the security changes of 13 December – stage 7 needs a steadily green CI", "Phasen 0–6 des Behebungsplans in der CI belegt bis auf die Teile des Inhabers (Schlüsselzeremonie, echte Secure-Boot-Schlüssel), AMD‑Vi und den Umzug der Treiber in den Benutzermodus; nicht höher, weil main nach Code-Änderungen am 10. und 11.12. meist rot war und nach den Sicherheitsänderungen vom 13.12. wieder – Stufe 7 setzt eine stabil grüne CI voraus")],
                          [L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), L("9.5", "9.5", "9,5"),
                           L("صلاحيات تتناقص فقط، خلايا، مرشّح استدعاءات، verity، ‏A/B، ‏IOMMU لكل جهاز مع إعادة توجيه المقاطعات؛ جديد: خدمات بلا صلاحية الجذر لكلٍّ منها مستخدمها، وجلسات SSH بلا صلاحيات في النواة، وبدء النظام بصلاحيات محدودة، وجدار ناري يحجب الاتصال الصادر لكل خدمة؛ جديد في 13 ديسمبر: أول تعريف عتاد خارج النواة – بطاقة الشبكة E610 يشغّلها برنامج منفصل لا يملك إلا صلاحية الوصول إلى جهازه، ويُعاد ضبطها عند توقّفه، ومثبَت على الجهاز بنواة مختبر؛ ناقص: بقية التعريفات في النواة، ولا دعم لـAMD‑Vi؛ و10 من 10 فقط بعد فحص مستقل من الخارج", "Rights that only shrink, cells, system call filter, verity, A/B, IOMMU per device with interrupt remapping; services without root, each with its own user, SSH sessions without kernel rights, the system start with limited rights, a firewall that blocks outgoing traffic per service; new on 13 December: the first hardware driver outside the kernel – the E610 network card runs in its own process whose only right is to reach its own device, and is reset when it ends, proven on the device with a laboratory kernel; missing: the other drivers in the kernel, no AMD‑Vi; 10 of 10 only after an independent review from outside", "Rechte nur abnehmend, Zellen, Systemaufruf-Filter, Verity, A/B, IOMMU je Gerät mit Unterbrechungs-Umleitung; Dienste ohne root mit eigenem Benutzer, SSH-Sitzungen ohne Kern-Rechte, Systemstart mit begrenzten Rechten, Brandmauer mit Sperren nach außen je Dienst; neu am 13.12.: der erste Hardware-Treiber außerhalb des Kerns – die Netzkarte E610 läuft als eigener Prozess, der nur das Recht auf sein eigenes Gerät hat, und wird an seinem Ende zurückgesetzt, am Gerät mit Laborkern belegt; Abzug: die übrigen Treiber im Kern, AMD‑Vi fehlt; 10 von 10 erst nach externer Prüfung")],
                          [L("النضج التقني", "Technical maturity", "Technische Reife"), L("7.5", "7.5", "7,5"),
                           L("نواة خاصة مع تعريفات، مثبّت، سطح مكتب، مجموعة؛ نحو 7 200 اختبار؛ على الجهاز: الإقلاع وحماية DMA والشبكة السلكية وWi‑Fi مع البيانات والملفات والتطبيقات الخمسة عشر كلها؛ ناقص: نظام الملفات بعد امتلاء القرص، والإدخال، والصوت، والتثبيت، والتحديث على الجهاز", "Own kernel with drivers, installer, desktop, mesh; about 7 200 tests; on the device: start, DMA protection, wired and Wi-Fi network with data, files and all 15 apps; missing: the file system after a full disk, input, sound, installation and update on the device", "Eigener Kern mit Treibern, Installer, Desktop, Verbund; rund 7 200 Tests; am Gerät: Start, DMA-Schutz, Kabel- und WLAN-Netz mit Daten, Dateien und alle 15 Apps; Abzug: Dateisystem nach voller Platte, Eingabe, Ton, Installation und Update am Gerät offen")],
                          [L("أمان مُثبَت", "Proven security", "Nachgewiesene Sicherheit"), L("8.5", "8.5", "8,5"),
                           L("تحصين النواة وسلسلة الإقلاع وحدّ TPM وحقن أعطال IOMMU في CI؛ جديد في CI: ‏SSH بلا صلاحيات، وفحص هجمات بـ12 حالة، وصلاحيات بدء النظام، وfuzzing موجّه بالتغطية (8 أهداف، وأُصلحت 7 أخطاء)؛ وعلى الجهاز: صلاحيات الخدمات ودخول المطوّر؛ وجديد على الجهاز في 13 ديسمبر: اختبارات الصلاحيات والخلايا والحدود كلها ناجحة، وASLR وKASLR، وحماية DMA مع إعادة توجيه المقاطعات دون أخطاء، والحماية من هجمات التنفيذ التخميني، وعبر الكابل كل منافذ TCP الـ65 535 محجوبة من الخارج (ولا يُفتح إلا منفذ المجموعة 47810 ما دامت المجموعة تعمل)؛ ناقص: Secure Boot والحدّ الأدنى عبر TPM على الجهاز، وAMD‑Vi، وفحص من الخارج", "Kernel hardening, start chain, TPM floor and IOMMU fault injection in CI; SSH without rights, an attack check with 12 cases, the system start's rights and coverage-guided fuzzing (8 targets, 7 bugs fixed); on the device: the rights of services and of developer access; new on the device on 13 December: all rights, cell and limit tests pass, ASLR and KASLR, DMA protection with interrupt remapping and no faults, protection against speculative execution attacks, and over the cable all 65 535 TCP ports filtered from outside (only the mesh port 47810 opens while the mesh runs); missing: Secure Boot and the TPM floor on the device, AMD‑Vi, a review from outside", "Kern-Härtung, Startkette, TPM-Untergrenze und IOMMU-Fehler-Injektion in der CI; SSH ohne Rechte, Angriffsprüfung mit 12 Fällen, Rechte des Systemstarts und abdeckungsgesteuertes Fuzzing (8 Ziele, 7 Fehler behoben); am Gerät: Rechte der Dienste und des Entwicklerzugangs; neu am Gerät am 13.12.: alle Rechte-, Zellen- und Grenztests bestanden, ASLR und KASLR, DMA-Schutz mit Unterbrechungs-Umleitung ohne Fehler, Schutz gegen spekulative Ausführung, über Kabel alle 65 535 TCP-Ports von außen gefiltert (offen nur der Verbund-Port 47810, solange der Verbund läuft); Abzug: Secure Boot und TPM-Untergrenze am Gerät, AMD‑Vi, Prüfung von außen")],
                          [L("نضج المنتج", "Product maturity", "Produktreife"), L("5.5", "5.5", "5,5"),
                           L("وظائف كثيرة وإثباتات متزايدة على الجهاز؛ ناقص: كان main أحمر في معظم الأحيان بعد تغييرات الكود في 10 و11 ديسمبر، ولا إصدار موقّع عبر الوسم، وقبول الأجهزة مفتوح", "Many features and growing proof on the device; missing: main was mostly red after code changes on 10 and 11 December, no signed tagged release, device acceptance open", "Viele Funktionen und wachsende Gerätebelege; Abzug: main nach Code-Änderungen am 10. und 11.12. meist rot, keine signierte Ausgabe über ein Tag, Gerätefreigabe offen")],
                          [L("أمان جاهز للإنتاج", "Security ready for production", "Sicherheit für Produktion"), L("6", "6", "6"),
                           L("سلسلة الإصدار مبنية، وفحص CI إلزامي لـmain، ودخول المطوّر مطفأ افتراضياً في كل إصدار وبلا صلاحيات، والخدمات بلا صلاحية الجذر؛ ومالك للكود لكل المسارات (منذ 13 ديسمبر)؛ ناقص: المراجعة الإلزامية تحتاج شخصاً ثانياً، وSecure Boot على الجهاز، وفحص من الخارج؛ ومفتاح الجذر دون اتصال جزء من سلسلة التسليم وتُقيَّم وحدها", "Release chain built, CI check required for main, developer access off by default in every edition and without rights, services without root, code owners for every path (since 13 December); missing: required reviews need a second person, Secure Boot on the device, a review from outside; the offline root key belongs to the delivery chain and is assessed on its own", "Release-Kette gebaut, CI-Prüfung für main Pflicht, Entwicklerzugang in jeder Ausgabe standardmäßig aus und ohne Rechte, Dienste ohne root, Code-Verantwortliche für alle Pfade (seit 13.12.); Abzug: Pflicht-Reviews brauchen eine zweite Person, Secure Boot am Gerät, Prüfung von außen; der Wurzelschlüssel offline gehört zur Lieferkette und wird gesondert bewertet")],
                      ])]}),
    ("sec", {"alt": True, "h": L("ما هو مثبَت وما هو مفتوح", "What is proven and what is open", "Was belegt ist und was offen ist"),
             "body": [("evlegend",), ("h3", L("مثبَت", "Proven", "Belegt")), ("checks", [
                     L("حماية ذاكرة النواة: W^X دون استثناء، وSMEP/SMAP إلزاميان، وKPTI مفحوص {{dev}}", "Kernel memory protection: W^X without exception, SMEP/SMAP required, KPTI checked {{dev}}", "Kern-Speicherschutz: W^X ohne Ausnahme, SMEP/SMAP Pflicht, KPTI geprüft {{dev}}"),
                     L("توقّف محدد للنواة: إيقاف الأنوية الأخرى، سجلّ العطل، إعادة التشغيل {{ci}}", "A defined kernel stop: other cores halted, crash record, restart {{ci}}", "Definierter Kernstopp: andere Kerne angehalten, Absturzprotokoll, Neustart {{ci}}"),
                     L("سلسلة إقلاع بمفاتيح Secure Boot خاصة، ومحمِّل ونواة موقّعان، وقياس في TPM {{ci}}", "Start chain with our own Secure Boot keys, signed loader and kernel, TPM measurement {{ci}}", "Startkette mit eigenen Secure-Boot-Schlüsseln, signiertem Lader und Kern, TPM-Messung {{ci}}"),
                     L("حماية من النسخ الأقدم (حدّ أدنى في UEFI وTPM)، وتحديث A/B مع رجوع (58 فحصاً) {{ci}}", "Protection against older versions (floor in UEFI and TPM), A/B update with fallback (58 checks) {{ci}}", "Schutz vor älteren Fassungen (Untergrenze in UEFI und TPM), A/B-Update mit Rückfall (58 Prüfungen) {{ci}}"),
                     L("خلايا وصلاحيات ومساحات أسماء ومرشّح استدعاءات؛ IOMMU لكل جهاز مع إعادة توجيه المقاطعات {{dev}} – وحقن أعطال وفحص حلقات الأجهزة {{ci}}", "Cells, rights, namespaces, system call filter; IOMMU per device with interrupt remapping {{dev}} – fault injection and checks on device rings {{ci}}", "Zellen, Rechte, Namensräume, Systemaufruf-Filter; IOMMU je Gerät mit Unterbrechungs-Umleitung {{dev}} – Fehler-Injektion und Prüfung der Geräte-Ringe {{ci}}"),
                     L("خدمات بلا صلاحية الجذر لكلٍّ منها مستخدمها، وبدء النظام بصلاحيات محدودة، وجلسات SSH بلا صلاحيات في النواة {{dev}}؛ وSSH مطفأ افتراضياً، وجدار ناري يحجب الاتصال الصادر لكل خدمة، وفحص هجمات بـ12 حالة {{ci}}", "Services without root, each with its own user, the system start with limited rights, SSH sessions without kernel rights {{dev}}; SSH off by default, a firewall that blocks outgoing traffic per service, an attack check with 12 cases {{ci}}", "Dienste ohne root mit eigenem Benutzer, Systemstart mit begrenzten Rechten, SSH-Sitzungen ohne Kern-Rechte {{dev}}; SSH standardmäßig aus, Brandmauer mit Sperren nach außen je Dienst, Angriffsprüfung mit 12 Fällen {{ci}}"),
                     L("‏fuzzing موجّه بالتغطية لأنظمة الملفات والمحمِّل والحزم والشبكة (8 أهداف) {{ci}}", "Coverage-guided fuzzing of file systems, loader, packages and network (8 targets) {{ci}}", "Abdeckungsgesteuertes Fuzzing für Dateisysteme, Lader, Pakete und Netz (8 Ziele) {{ci}}"),
                     L("بناء قابل للتكرار للنواة والمحمِّل والبرامج، وصورة التثبيت كاملة متطابقة على بيئتي بناء {{ci}}", "Reproducible builds of kernel, loader and programs, and the whole installer image identical on two build environments {{ci}}", "Reproduzierbare Bauten von Kern, Lader und Programmen, und das ganze Installationsabbild gleich auf zwei Bauumgebungen {{ci}}"),
                     L("على Beelink: الإقلاع مع حماية DMA وإعادة توجيه المقاطعات، وحماية النواة، وصلاحيات الخدمات ودخول المطوّر، وأقراص NVMe، والشاشة، والشبكة السلكية وWi‑Fi مع البيانات، وملفات حتى 2000 ميغابايت، والتطبيقات الخمسة عشر كلها؛ وUSB والصوت منذ نهاية نوفمبر {{dev}}", "On the Beelink: start with DMA protection and interrupt remapping, kernel protection, the rights of services and of developer access, NVMe disks, display, wired and Wi-Fi network with data, files up to 2000 MiB, all 15 apps; USB and sound since the end of November {{dev}}", "Am Beelink: Start mit DMA-Schutz und Unterbrechungs-Umleitung, Kern-Schutz, Rechte der Dienste und des Entwicklerzugangs, NVMe-Platten, Anzeige, Kabel- und WLAN-Netz mit Daten, Dateien bis 2000 MiB, alle 15 Apps; USB und Ton seit Ende November {{dev}}"),
                     L("على Beelink في 13 ديسمبر: اختبارات الصلاحيات والخلايا والحدود كلها ناجحة؛ ASLR وKASLR؛ حماية DMA مع إعادة توجيه المقاطعات دون أخطاء؛ الحماية من هجمات التنفيذ التخميني؛ عبر الكابل كل منافذ TCP الـ65 535 محجوبة من الخارج (ولا يُفتح إلا منفذ المجموعة 47810 ما دامت المجموعة تعمل)؛ وبطاقة الشبكة E610 يشغّلها برنامج منفصل خارج النواة، تُعاد ضبطها عند توقّفه ثم تعمل من جديد {{dev}}", "On the Beelink on 13 December: all rights, cell and limit tests pass; ASLR and KASLR; DMA protection with interrupt remapping and no faults; protection against speculative execution attacks; over the cable all 65 535 TCP ports filtered from outside (only the mesh port 47810 opens while the mesh runs); and the E610 network card driven by a separate program outside the kernel, reset when it ends and working again after a restart {{dev}}", "Am Beelink am 13.12.: alle Rechte-, Zellen- und Grenztests bestanden; ASLR und KASLR; DMA-Schutz mit Unterbrechungs-Umleitung ohne Fehler; Schutz gegen spekulative Ausführung; über Kabel alle 65 535 TCP-Ports von außen gefiltert (offen nur der Verbund-Port 47810, solange der Verbund läuft); und die Netzkarte E610 von einem eigenen Programm außerhalb des Kerns betrieben, an seinem Ende zurückgesetzt und nach einem Neustart wieder in Betrieb {{dev}}"),
                     L("مفاتيح مُضعِفة على قسم الإقلاع (إطفاء KASLR أو حماية DMA): لا يُخرج المحمِّل مفتاح البيانات من TPM، ولا يفتح البيانات المشفّرة إلا مفتاح الاسترداد {{ci}}", "Weakening switches on the boot partition (KASLR or DMA protection off): the loader does not take the data key out of the TPM, only the recovery key opens the encrypted data {{ci}}", "Schwächende Schalter auf der Startpartition (KASLR oder DMA-Schutz aus): der Lader holt den Datenschlüssel dann nicht aus dem TPM, die verschlüsselten Daten öffnet nur der Wiederherstellungsschlüssel {{ci}}"),
                 ]), ("h3", L("مفتوح", "Open", "Offen")), ("checks", [
                     L("معظم التعريفات ما زالت داخل النواة (Ring 0) ووصولها إلى الذاكرة فقط معزول؛ وأول تعريف خارجها هو بطاقة الشبكة E610", "Most drivers still run inside the kernel (ring 0) with only their memory access isolated; the first one outside is the E610 network card", "Die meisten Treiber laufen noch im Kern (Ring 0), nur ihr Speicherzugriff ist isoliert; der erste außerhalb ist die Netzkarte E610"),
                     L("دون VT‑d يحجب النظام الأجهزة بدل تشغيلها دون حماية؛ وحواسيب AMD ‏(AMD‑Vi) غير مدعومة بعد", "Without VT-d the system blocks devices instead of running them unprotected; AMD computers (AMD-Vi) are not supported yet", "Ohne VT-d sperrt das System Geräte, statt sie ungeschützt zu betreiben; AMD-Rechner (AMD-Vi) werden noch nicht unterstützt"),
                     L("مفتاح الجذر لسلسلة الإقلاع لم يُحفظ دون اتصال بعد؛ ومفاتيح Secure Boot الحقيقية لم تُنشأ", "The root key of the start chain is not yet kept offline; the real Secure Boot keys are not made yet", "Der Wurzelschlüssel der Startkette ist noch nicht offline verwahrt; echte Secure-Boot-Schlüssel fehlen"),
                     L("بعض نتائج فحصنا الأمني الذاتي ما زالت مفتوحة؛ ولا فحص مستقل بعد – لذلك لا نعطي أي محور 10 من 10 قبل فحص من الخارج", "Some findings of our own security review are still open; no independent review yet – so no axis gets 10 of 10 before a review from outside", "Einzelne Befunde der eigenen Sicherheitsprüfung sind offen; eine unabhängige Prüfung fehlt – deshalb bekommt keine Achse 10 von 10 vor einer Prüfung von außen"),
                     L("قبول العتاد: الفحص على الجهاز جارٍ (أعلاه: 85 من 204 بنود ناجحة، و4 بخطأ، و115 مفتوحة)؛ وما زال مفتوحاً على الجهاز: Secure Boot مفعّلاً، والتثبيت، والتحديث، والإدخال، والصوت، والمجموعة", "Hardware acceptance: the check on the device is running (above: 85 of 204 items passed, 4 with an error, 115 open); Secure Boot on, installation, update, input, sound and the mesh are still open on the device", "Hardware-Abnahme: die Prüfung am Gerät läuft (oben: 85 von 204 Punkten bestanden, 4 mit Fehler, 115 offen); Secure Boot an, Installation, Update, Eingabe, Ton und Verbund sind am Gerät noch offen"),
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
     lead=L("سطح مكتب تعرف طريقك فيه من أول لحظة، ثم يتركك تعمل. للحاسوب المكتبي والمحمول.",
            "A desktop you find your way around at once, and that then lets you work. For your PC and laptop.",
            "Ein Desktop, auf dem Sie sich sofort zurechtfinden und der Sie danach arbeiten lässt. Für PC und Laptop."),
     desc=L("Ultar Desktop: سطح مكتب هادئ دون إعلانات، ببحث يحسب، وإعدادات تتراجع عنها، وتطبيقات للنصوص والجداول والعروض وPDF، والعربية في الصدارة.",
            "Ultar Desktop: a calm desktop without ads, with a search that does sums, settings you can take back, apps for documents, spreadsheets, presentations and PDF, and Arabic from the ground up.",
            "Ultar Desktop: ein ruhiger Desktop ohne Werbung, mit einer Suche, die rechnet, Einstellungen, die sich zurücknehmen lassen, Apps für Texte, Tabellen, Präsentationen und PDF und Arabisch von Grund auf."),
     blocks=[
    ("sec", {"body": [("split", {
        "h": L("كل شيء حيث تتوقّعه", "Everything where you expect it", "Alles da, wo Sie es erwarten"),
        "ps": [L("شريط في الأسفل، وقائمة بدء فيها بحث، ونوافذ تلتصق بالحافة حين تسحبها إليها. من عمل على نظام آخر من قبل يجد طريقه بسرعة. وما لا تحتاجه لا يزاحمك: لا إعلانات، ولا نوافذ تطلب منك التقييم.",
                 "A bar at the bottom, a Start menu with a search, windows that snap to the edge when you drag them there. If you have worked with another system before, you settle in quickly. And nothing gets in your way: no ads, no pop-ups begging for a rating.",
                 "Unten eine Leiste, ein Startmenü mit Suche, Fenster, die sich an den Rand legen, wenn Sie sie dorthin ziehen. Wer schon mit einem anderen System gearbeitet hat, findet sich schnell zurecht. Und nichts drängt sich vor: keine Werbung, keine Fenster, die um eine Bewertung bitten.")],
        "list": [L("داكن أو فاتح، ولون التمييز، وحجم النص: يتغيّر كل شيء فوراً", "Dark or light, accent colour, text size: everything changes at once", "Dunkel oder hell, Akzentfarbe, Textgröße: alles ändert sich sofort"),
                 L("العربية من اليمين إلى اليسار في كل نافذة، والتبديل إلى الإنجليزية أو الألمانية دون إعادة تشغيل", "Arabic from right to left in every window, and a switch to English or German without a restart", "Arabisch von rechts nach links in jedem Fenster, und der Wechsel zu Englisch oder Deutsch ohne Neustart"),
                 L("ساعة فيها المنطقة الزمنية والتوقيت الصيفي والتاريخ الهجري", "A clock with time zone, daylight saving and Hijri date", "Eine Uhr mit Zeitzone, Sommerzeit und Hidschri-Datum")],
        "img": "desktop"})]}),
    ("sec", {"alt": True, "h": L("أشياء صغيرة لن تستغني عنها", "Small things you will not want to give up", "Kleine Dinge, die Sie schnell nicht mehr missen wollen"),
             "body": [("cards", [
        {"h": L("بحث يحسب أيضاً", "A search that does sums", "Eine Suche, die auch rechnet"),
         "p": L("اضغط Super واكتب «12*7+3» أو اسم تطبيق أو إعداداً. كل هذا في مكان واحد.", "Press Super and type “12*7+3”, the name of an app or a setting. One place for all of it.", "Super drücken und „12*7+3“, den Namen einer App oder eine Einstellung tippen. Ein Ort für alles.")},
        {"h": L("«ما الذي تغيّر؟»", "“What has changed?”", "„Was hat sich geändert?“"),
         "p": L("تحتفظ الإعدادات بآخر تغييراتك. أخطأت في واحد منها؟ تراجع عنه بنقرة.", "Settings keep track of your latest changes. Got one wrong? Take it back with a click.", "Die Einstellungen führen Buch über Ihre letzten Änderungen. War eine falsch? Ein Klick nimmt sie zurück.")},
        {"h": L("«حلّ مشكلة»", "“Solve a problem”", "„Problem lösen“"),
         "p": L("لا صوت أو لا شبكة؟ يفحص النظام الأسباب المعتادة خطوة بخطوة، قبل أن تبدأ أنت بالبحث في المنتديات.", "No sound, no Wi-Fi? The system checks the usual causes step by step, before you start digging through forums.", "Kein Ton, kein WLAN? Das System geht die üblichen Ursachen Schritt für Schritt durch, bevor Sie in Foren suchen.")},
        {"h": L("نص من صورة", "Text out of a picture", "Text aus einem Bild"),
         "p": L("افتح الصورة، واضغط «نص»، وانسخ. بالعربية وبالحروف اللاتينية. {{lab}}", "Open the picture, press “Text”, copy. For Arabic and Latin script. {{lab}}", "Bild öffnen, „Text“ drücken, kopieren. Für arabische und lateinische Schrift. {{lab}}")},
        {"h": L("ماسح ضوئي في الكاميرا", "A scanner in the camera", "Ein Scanner in der Kamera"),
         "p": L("ضع الورقة أمام الكاميرا. يعرف Ultar الصفحة ويعدّل ميلها، ويجمع الصفحات في ملف PDF واحد. {{lab}}", "Hold the sheet in front of the camera. Ultar finds the page, straightens it and puts all pages into one PDF. {{lab}}", "Das Blatt vor die Kamera halten. Ultar erkennt die Seite, rückt sie gerade und macht aus allen Seiten ein PDF. {{lab}}")},
        {"h": L("نوافذ في مكانها", "Windows in their place", "Fenster an ihrem Platz"),
         "p": L("‏Super+سهم يضع النافذة على الحافة، وSuper+Tab يعرض كل النوافذ، وPrint يحفظ لقطة الشاشة.", "Super+arrow puts a window at the edge, Super+Tab shows them all, Print saves a screenshot.", "Super+Pfeil legt ein Fenster an den Rand, Super+Tab zeigt alle, Druck speichert ein Bildschirmfoto.")},
    ], 3)]}),
    ("sec", {"h": L("تطبيقات موجودة من اليوم الأول", "Apps that are there from day one", "Apps, die vom ersten Tag an da sind"),
             "lead": L("هي جزء من النظام، ولا إعلان في أي منها.",
                       "They belong to the system, and there is not a single ad in them.",
                       "Sie gehören zum System, und in keiner davon gibt es Werbung."),
             "body": [("cards", [
        {"h": "Ultar Office", "p": L("افتح ملفات Word وExcel وPowerPoint وعدّلها واحفظها بالصيغة نفسها. ويفتح أيضاً ملفات OpenDocument ويصدّر PDF. {{lab}}", "Open, edit and save Word, Excel and PowerPoint files in the same format. It opens OpenDocument files too and exports PDF. {{lab}}", "Word-, Excel- und PowerPoint-Dateien öffnen, bearbeiten und im selben Format speichern. Öffnet auch OpenDocument und gibt PDF aus. {{lab}}")},
        {"h": L("مكتب يتكلّم العربية", "An office that speaks Arabic", "Ein Büro, das Arabisch spricht"), "p": L("القوائم والنوافذ من اليمين إلى اليسار، لا الكلمات وحدها. ويعمل دون إنترنت تماماً. أساسه ibisOffice المفتوح المصدر.", "Menus and windows run from right to left, not just the words. It works entirely offline. Its base is the open-source ibisOffice.", "Menüs und Fenster laufen von rechts nach links, nicht nur die Wörter. Arbeitet ganz ohne Internet. Grundlage ist das quelloffene ibisOffice.")},
        {"h": "PDF", "p": L("اقرأ، وظلّل، واملأ النماذج، ووقّع رقمياً، واطبع في الشبكة المنزلية. {{lab}}", "Read, highlight, fill in forms, sign digitally and print in your home network. {{lab}}", "Lesen, markieren, Formulare ausfüllen, digital signieren und im Heimnetz drucken. {{lab}}")},
        {"h": L("المتصفح", "Browser", "Browser"), "p": L("يعتمد على محرّك WebKit، وفيه نمط خاص ودرع يريك ما يُسمح للصفحة. وإن أرادت صفحة الكاميرا أو الميكروفون، سألك النظام.", "Built on the WebKit engine, with a private mode and a shield that shows what a page may do. If a page wants the camera or microphone, the system asks you.", "Auf Basis der Engine WebKit, mit privatem Modus und einem Schild, das zeigt, was eine Seite darf. Will eine Seite Kamera oder Mikrofon, fragt Sie das System.")},
        {"h": L("الملفات", "Files", "Dateien"), "p": L("انسخ وابحث وافتح ملفات zip و7z وtar، وأرسل ملفاً إلى جهازك الآخر بنقرة يمين.", "Copy, search, open zip, 7z and tar archives, and send a file to your other device with a right click.", "Kopieren, suchen, zip-, 7z- und tar-Archive öffnen und eine Datei per Rechtsklick an Ihr anderes Gerät senden.")},
        {"h": L("الصور والوسائط والكاميرا", "Pictures, media and camera", "Bilder, Medien und Kamera"), "p": L("شاهد الصور، وشغّل الموسيقى والفيديو مع الترجمة، والتقط صوراً، واقرأ رموز QR.", "Look at photos, play music and videos with subtitles, take pictures, read QR codes.", "Fotos ansehen, Musik und Videos mit Untertiteln abspielen, Bilder aufnehmen, QR-Codes lesen.")},
        {"h": L("الهاتف", "Phone", "Telefon"), "p": L("مكالمات صوت وفيديو مشفّرة عبر رقم Ultar الخاص بك. {{lab}}", "Encrypted voice and video calls over your own Ultar number. {{lab}}", "Verschlüsselte Sprach- und Videoanrufe über Ihre eigene Ultar-Nummer. {{lab}}")},
        {"h": L("للمحترفين", "For professionals", "Für Profis"), "p": L("طرفية بألسنة وبحث، ومحرّر نصوص يحفظ الترميز كما هو، ومدير مهام، وأقراص.", "A terminal with tabs and search, a text editor that keeps the encoding, a task manager and disks.", "Terminal mit Reitern und Suche, Texteditor, der die Kodierung behält, Aufgabenverwaltung und Datenträger.")},
    ], 4), ("shots", [("apps", L("قائمة البدء", "Start", "Start")), ("settings", L("الإعدادات", "Settings", "Einstellungen")), ("quick", L("الإعدادات السريعة", "Quick settings", "Schnelleinstellungen"))])]}),
    ("sec", {"alt": True, "h": L("أنت تقرّر ما يُثبَّت", "You decide what goes on it", "Sie entscheiden, was draufkommt"),
             "lead": L("عند التثبيت تختار ما تريد: أدوات المكتب، والتطوير، والوسائط، ومجموعة الأجهزة، والمساعد، وبرامج الأنظمة الأخرى. والباقي ينتظرك في المتجر. وما لم يعجبك تزيله مع بياناته.",
                       "During installation you choose what you want: office, development, media, device mesh, helper, programs from other systems. The rest waits in the store. Anything you don't like goes again, along with its data.",
                       "Bei der Installation wählen Sie, was Sie möchten: Büro, Entwicklung, Medien, Geräteverbund, Helfer, Programme aus anderen Systemen. Der Rest wartet im Store. Was Ihnen nicht gefällt, entfernen Sie wieder, samt Daten."),
             "body": [("btns", [(L("تنزيل Ultar Desktop", "Download Ultar Desktop", "Ultar Desktop herunterladen"), "/download/desktop/", "primary"), (L("دليل التثبيت", "Installation guide", "Installationsanleitung"), "/install/desktop/", ""), (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", "")])]}),
])

page("server", "products", "Ultar Server",
     lead=L("خادم لا يكشف عن نفسه، ولا يشغّل إلا ما يحتاجه، ويستعيد نفسه بعد تحديث فاشل.",
            "A server that gives nothing away, runs only what it needs and recovers by itself from a bad update.",
            "Ein Server, der nichts über sich verrät, nur das Nötige laufen lässt und sich nach einem schlechten Update selbst zurückholt."),
     blocks=[
    ("sec", {"h": L("خادم تنام معه مرتاحاً", "A server that lets you sleep at night", "Ein Server, der Sie nachts schlafen lässt"),
             "lead": L("الصورة نفسها كما لسطح المكتب: اختر **خادم** في الخطوة 6 «نوع التثبيت».",
                       "The same image as for the desktop: choose **server** in step 6 “Kind of installation”.",
                       "Dasselbe Abbild wie für den Desktop: in Schritt 6 „Art der Installation“ **Server** wählen."),
             "body": [("cards", [
                 {"h": L("لا كلمات مرور تُخمَّن", "No passwords to guess", "Keine Kennwörter zum Erraten"),
                  "p": L("الدخول بمفاتيح SSH المسجّلة فقط، عبر خادم SSH كتبناه بلغة Rust: أوامر وscp وsftp. وكل جلسة تعمل دون صلاحيات النظام. وهو مطفأ حتى تُدخل مفتاحاً.",
                         "Access with registered SSH keys only, through an SSH server we wrote in Rust: commands, scp and sftp. Every session runs without system rights. It stays off until you enter a key.",
                         "Zugang nur mit eingetragenen SSH-Schlüsseln, über einen selbst in Rust geschriebenen SSH-Server: Befehle, scp und sftp. Jede Sitzung läuft ohne Systemrechte. Er bleibt aus, bis Sie einen Schlüssel eintragen.")},
                 {"h": L("صامت أمام الشبكة", "Silent on the network", "Stumm im Netz"),
                  "p": L("لا يردّ على ping، ولا يعترف بالمنافذ المغلقة، ولا يفتح إلا ما فتحته أنت. وفي إصدار سطح المكتب، وله الجدار الناري نفسه، فحصنا المنافذ الـ65535 كلها ولم نجد شيئاً مفتوحاً. {{ci}}",
                         "It does not answer a ping, does not admit to closed ports and opens only what you opened. On the desktop edition, which has the same firewall, we checked all 65535 ports and found none open. {{ci}}",
                         "Er antwortet nicht auf Ping, verrät keine geschlossenen Ports und öffnet nur, was Sie geöffnet haben. An der Desktop-Ausgabe mit derselben Brandmauer haben wir alle 65535 Ports geprüft und keinen offen gefunden. {{ci}}")},
                 {"h": L("خدمة مخترقة لا تعني خادماً مخترقاً", "One broken service is not a broken server", "Ein gekaperter Dienst ist kein gekaperter Server"),
                  "p": L("لكل خدمة مستخدمها وحدود ذاكرتها وأقل ما يلزم من الصلاحيات. وكل صلاحية معلَّلة في ملف الخدمة. ويحجب الجدار الناري كل اتصال صادر لا تحتاجه الخدمة.",
                         "Every service has its own user, its own memory limits and the fewest rights possible. Each right is justified in the service's file. The firewall blocks every outgoing connection a service does not need.",
                         "Jeder Dienst hat seinen eigenen Benutzer, eigene Speichergrenzen und so wenig Rechte wie möglich. Jedes Recht ist in der Datei des Dienstes begründet. Die Brandmauer sperrt jede ausgehende Verbindung, die ein Dienst nicht braucht.")},
                 {"h": L("التحديث لا يوقظك ليلاً", "Updates that don't wake you up", "Updates, die Sie nicht wecken"),
                  "p": L("يُكتب التحديث في النسخة الثانية بينما يواصل الخادم عمله. وإن لم يقلع الإصدار الجديد، عاد الخادم وحده إلى السابق. {{dev}}",
                         "The update goes into the second copy while the server keeps working. If the new version does not come up, the server returns to the previous one by itself. {{dev}}",
                         "Das Update geht in die zweite Kopie, während der Server weiterarbeitet. Kommt die neue Version nicht hoch, kehrt er von selbst zur vorigen zurück. {{dev}}")},
                 {"h": L("شبكة سريعة", "Fast networking", "Schnelles Netz"),
                  "p": L("تعريف خاص بنا لبطاقة 10 غيغابت ‏(Intel E610) يعمل خارج النواة، وحماية للذاكرة من الأجهزة عبر VT‑d، وشبكة عبر USB‑C.",
                         "Our own driver for 10-gigabit cards (Intel E610), running outside the kernel, memory protection against devices through VT-d, and networking over USB-C.",
                         "Eigener Treiber für 10-Gigabit-Karten (Intel E610), der außerhalb des Kerns läuft, Speicherschutz vor Geräten über VT-d und Netz über USB-C.")},
                 {"h": L("يعير قوته لأجهزتك", "Lends its strength to your devices", "Leiht Ihren Geräten seine Kraft"),
                  "p": L("يستطيع الخادم أن يعير نموذجه اللغوي لأجهزتك الأخرى، فيفكّر لها، بإذنك وباتصال مشفّر. {{lab}}",
                         "The server can lend its language model to your other devices and think for them, with your permission and encrypted. {{lab}}",
                         "Der Server kann Ihren anderen Geräten sein Sprachmodell leihen und für sie denken, mit Ihrer Erlaubnis und verschlüsselt. {{lab}}")},
             ], 3)]}),
    ("sec", {"alt": True, "h": L("ثلاثة أسطر وتصبح متصلاً", "Three lines and you are connected", "Drei Zeilen, und Sie sind verbunden"), "body": [
        ("code", "ssh -p 2222 entwickler@<address>\nscp -P 2222 file entwickler@<address>:/tmp/\nsftp -P 2222 entwickler@<address>"),
        ("note", L("المستخدم `entwickler` ثابت ولا يملك صلاحيات النظام: ملفاته في `/tmp` أو في مجلد الجلسة. أما تحميل التعريفات وإعادة التشغيل والجدار الناري فمن أمام الجهاز فقط.",
                   "The user `entwickler` is fixed and has no system rights: files go to `/tmp` or the session's own home. Loading drivers, restarting and the firewall are possible only at the device itself.",
                   "Der Benutzer `entwickler` ist fest und hat keine Systemrechte: Dateien gehen nach `/tmp` oder ins eigene Heim der Sitzung. Treiber laden, Neustart und Brandmauer gehen nur am Gerät selbst."))]}),
    ("sec", {"body": [("btns", [(L("تنزيل صورة التثبيت", "Download the installer image", "Installationsabbild herunterladen"), "/download/server/", "primary"), (L("دليل التثبيت", "Installation guide", "Installationsanleitung"), "/install/desktop/", ""), (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", "")])]}),
])

page("phone", "products", L("Ultar للهاتف", "Ultar for the phone", "Ultar fürs Handy"),
     lead=L("على هاتف Android تستطيع أن تجرّب Ultar اليوم كتطبيق. ولنظام Ultar OS نفسه واجهة هاتف خاصة، ما زالت تجريبية.",
            "On an Android phone you can try Ultar today as an app. Ultar OS itself has a phone interface of its own, which is still experimental.",
            "Auf einem Android-Handy können Sie Ultar heute als App ausprobieren. Für Ultar OS selbst gibt es eine eigene Handy-Oberfläche, die noch experimentell ist."),
     blocks=[
    ("sec", {"id": "app", "body": [("split", {
        "k": L("متاح اليوم", "Available today", "Heute zum Ausprobieren"),
        "h": L("Ultar كتطبيق على هاتفك", "Ultar as an app on your phone", "Ultar als App auf Ihrem Handy"),
        "ps": [L("لا تحتاج إلى نظام جديد ولا إلى فتح قفل الهاتف. تثبّت التطبيق وتختار، قطعةً قطعة، ما الذي يتولاه. وإن لم يعجبك شيء، تراجعت عنه.",
                 "You need no new system and nothing to unlock. Install the app and choose, piece by piece, what it takes over. If you don't like something, take it back.",
                 "Sie brauchen kein neues System und müssen nichts entsperren. App installieren und Stück für Stück wählen, was sie übernimmt. Gefällt Ihnen etwas nicht, nehmen Sie es zurück.")],
        "list": [L("Android 11 أو أحدث، ومعالج ARM ‏64 بت", "Android 11 or newer, 64-bit ARM processor", "Android 11 oder neuer, 64-Bit-ARM-Prozessor"),
                 L("نسخة اختبار: ليست للمكالمات المهمة", "A test version: not for important calls", "Eine Testversion: nicht für wichtige Anrufe")],
        "aside": ("kv", [
            (L("دون نظام جديد", "No new system", "Kein neues System"), L("تعمل كأي تطبيق آخر", "runs like any other app", "läuft wie jede andere App")),
            (L("أنت تختار", "You choose", "Sie wählen"), L("ما الذي يتحكّم فيه Ultar", "what Ultar may control", "was Ultar steuern darf")),
            (L("يمكن التراجع", "It can be undone", "Es lässt sich zurücknehmen"), L("كل خطوة على حدة", "every step on its own", "jeder Schritt für sich")),
        ]),
        "btns": [(L("تنزيل التطبيق", "Get the app", "App holen"), "/download/phone/", "primary"), (L("دليل الهاتف", "Phone guide", "Anleitung Handy"), "/install/phone/", "")]})]}),
    ("sec", {"alt": True, "id": "interface", "h": L("واجهة الهاتف في Ultar OS", "The phone interface of Ultar OS", "Die Handy-Oberfläche von Ultar OS"),
             "lead": L("منفصلة عن سطح المكتب ومصمّمة للّمس، على القاعدة نفسها.", "Separate from the desktop and made for touch, on the same base.", "Getrennt vom Desktop und für Berührung gemacht, auf derselben Basis."),
             "body": [("cards", [
        {"h": L("شاشة قفل هادئة", "A calm lock screen", "Ein ruhiger Sperrbildschirm"), "p": L("ساعة بمصفوفة نقاط والتاريخ الهجري. والفتح يمرّ دائماً عبر خدمة تسجيل الدخول.", "A dot-matrix clock and the Hijri date. Unlocking always goes through the sign-in service.", "Punktmatrix-Uhr und Hidschri-Datum. Entsperrt wird immer über den Anmeldedienst.")},
        {"h": L("ما يهمّك أولاً", "What matters comes first", "Was zählt, steht vorn"), "p": L("صفحات تطبيقات وشريط ثابت، وبطاقتا «التالي» و«الجهاز».", "App pages, a dock and the cards “Next” and “Device”.", "App-Seiten, Dock und die Karten „Als Nächstes“ und „Gerät“.")},
        {"h": L("لمسة واحدة تكفي", "One touch is enough", "Eine Berührung genügt"), "p": L("Wi‑Fi وبيانات الهاتف وغيرها في الإعدادات السريعة.", "Wi-Fi, mobile data and more in the quick settings.", "WLAN, mobile Daten und mehr in den Schnelleinstellungen.")},
        {"h": L("بحث واحد لكل شيء", "One search for everything", "Eine Suche für alles"), "p": L("انتقل بين التطبيقات وابحث فيها كلها.", "Switch between apps and search all of them.", "Zwischen Apps wechseln und alles durchsuchen.")},
    ], 4), ("note", L("**تجريبية:** نختبر هذه الواجهة آلياً بالعربية والإنجليزية والألمانية، ونضغط كل زر فيها. {{lab}} لم يعمل Ultar OS حتى الآن على هاتف حقيقي، ولذلك لا نقدّم صورة هاتف للتنزيل.",
                      "**Experimental:** we test this interface automatically in Arabic, English and German and press every button. {{lab}} So far Ultar OS has not run on a real phone, so we offer no phone image for download.",
                      "**Experimentell:** Wir prüfen diese Oberfläche automatisch auf Arabisch, Englisch und Deutsch und drücken jeden Knopf. {{lab}} Auf einem echten Handy lief Ultar OS bisher nicht, deshalb bieten wir kein Handy-Abbild zum Download an."))]}),
])

page("kernel", "products", L("نواة Ultar", "The Ultar kernel", "Der Ultar-Kern"),
     lead=L("قلب النظام، كتبناه بلغة Rust من الصفر. لذلك لا يتوقف Ultar OS على نواة أحد غيرنا.",
            "The heart of the system, written in Rust from scratch. That is why Ultar OS does not depend on anyone else's kernel.",
            "Das Herz des Systems, von Grund auf in Rust geschrieben. Deshalb hängt Ultar OS von keinem fremden Kern ab."),
     desc=L("نواة Ultar: نواة خاصة بلغة Rust، ليست Linux. جاهزة خلال 2.4–2.8 ثانية على الجهاز، وتعزل كل تطبيق وكل تعريف، وتستريح أكثر من 98% من وقت الخمول.",
            "The Ultar kernel: our own kernel in Rust, not Linux. Ready in 2.4–2.8 s on the device, it keeps every app and driver apart and rests more than 98 % of idle time.",
            "Der Ultar-Kern: ein eigener Kern in Rust, kein Linux. Am Gerät nach 2,4–2,8 s bereit, trennt er jede App und jeden Treiber und ruht über 98 % der Leerlaufzeit."),
     blocks=[
    ("sec", {"h": L("ما الذي يعنيه هذا لك", "What that means for you", "Was das für Sie heißt"),
             "body": [("cards", [
        {"h": L("أخطاء أقل من الأساس", "Fewer faults from the ground up", "Weniger Fehler von Grund auf"),
         "p": L("كثير من ثغرات البرامج سببها أخطاء الذاكرة. لغة Rust تمنع معظمها قبل أن يعمل البرنامج.",
                "Many security holes in software come from memory errors. Rust rules out most of them before a program ever runs.",
                "Viele Sicherheitslücken in Software stammen aus Speicherfehlern. Rust schließt die meisten davon aus, bevor ein Programm überhaupt läuft.")},
        {"h": L("استقلال حقيقي", "Real independence", "Echte Unabhängigkeit"),
         "p": L("لا ننتظر قرار شركة أخرى. ما يحتاجه النظام نبنيه في النواة نفسها، ونصلحه بأنفسنا.",
                "We do not wait for another company's decision. What the system needs we build into the kernel, and we fix it ourselves.",
                "Wir warten nicht auf die Entscheidung einer anderen Firma. Was das System braucht, bauen wir in den Kern ein, und Fehler beheben wir selbst.")},
        {"h": L("حدود لا يتجاوزها أحد", "Borders nobody crosses", "Grenzen, die keiner überschreitet"),
         "p": L("كل تطبيق وكل خدمة وكل جهاز موصول له منطقته. والنواة هي التي تحرس الحدود، لا حسن نيّة البرنامج.",
                "Every app, every service and every attached device has its own area. The kernel guards the borders; nothing rests on a program's good will.",
                "Jede App, jeder Dienst und jedes angeschlossene Gerät hat seinen eigenen Bereich. Die Grenzen bewacht der Kern; auf den guten Willen eines Programms kommt es nicht an.")},
    ], 3)]}),
    ("sec", {"alt": True, "h": L("بالأرقام", "In numbers", "In Zahlen"), "body": [("kv", [
        (L("جاهزة خلال", "Ready in", "Bereit nach"), L("‏2.4–2.8 ثانية على Beelink (خمس مرات)؛ ونحو 0.6 ثانية في المحاكي", "2.4–2.8 s on the Beelink (five starts); about 0.6 s in the emulator", "2,4–2,8 s am Beelink (fünf Starts); rund 0,6 s im Emulator")),
        (L("في وضع الخمول", "When idle", "Im Leerlauf"), L("تستريح 98.3–99.6% من الوقت، مقيسةً على الجهاز (16 نواة)", "at rest 98.3–99.6 % of the time, measured on the device (16 cores)", "ruht 98,3–99,6 % der Zeit, am Gerät gemessen (16 Kerne)")),
        (L("الاختبارات", "Tests", "Tests"), L("نحو 7 200 اختبار آلي للنظام كله؛ وتعمل النواة في المحاكي عند كل تغيير", "about 7 200 automatic tests for the whole system; the kernel runs in the emulator on every change", "rund 7 200 automatische Tests für das ganze System; der Kern läuft bei jeder Änderung im Emulator")),
        (L("التحصين", "Hardening", "Härtung"), L("‏W^X وSMEP/SMAP على الجهاز أيضاً؛ وKPTI وتوقّف محدّد للنواة في المحاكي", "W^X and SMEP/SMAP on the device too; KPTI and a defined kernel stop in the emulator", "W^X und SMEP/SMAP auch am Gerät; KPTI und definierter Kernstopp im Emulator")),
        (L("اللغة", "Language", "Sprache"), "Rust"),
        (L("المعمارية", "Architecture", "Architektur"), "x86_64"),
    ])]}),
    ("sec", {"h": L("ما الذي تقدّمه النواة", "What the kernel does", "Was der Kern leistet"), "body": [("cards", [
        {"h": L("عزل حقيقي", "Real isolation", "Echte Abschottung"), "p": L("مستخدمون وصلاحيات حقيقية، ومساحات أسماء للأقراص والعمليات، وحدود للذاكرة لكل مجموعة.", "Real users and rights, mount and process namespaces, and memory limits per group.", "Echte Benutzer und Rechte, Mount- und Prozess-Namensräume und Speichergrenzen je Gruppe.")},
        {"h": L("إقلاع A/B", "A/B start", "A/B-Start"), "p": L("محمّل UEFI خاص بنسختين من النواة والنظام، وعدّاد إقلاع يعود إلى النسخة السابقة إن فشلت الجديدة.", "Its own UEFI loader with two copies of kernel and system, and a start counter that returns to the previous copy if the new one fails.", "Eigener UEFI-Lader mit zwei Kopien von Kern und System und ein Startzähler, der zur vorigen Kopie zurückkehrt, wenn die neue scheitert.")},
        {"h": L("تعريفات من صنعنا", "Drivers of our own", "Eigene Treiber"), "p": L("‏USB والصوت والأقراص وWi‑Fi والشبكة والكاميرا والبلوتوث ورسوميات Intel. وWi‑Fi وUSB والصوت والشبكة تعمل خارج النواة.", "USB, sound, disks, Wi-Fi, network, camera, Bluetooth and Intel graphics. Wi-Fi, USB, sound and network run outside the kernel.", "USB, Ton, Platten, WLAN, Netz, Kamera, Bluetooth und Intel-Grafik. WLAN, USB, Ton und Netz laufen außerhalb des Kerns.")},
        {"h": L("حماية من الأجهزة نفسها", "Protection from devices themselves", "Schutz vor den Geräten selbst"), "p": L("وحدة IOMMU ‏(VT‑d) تحصر كل جهاز في نطاقه. ودون VT‑d تحجب النواة الأجهزة بدل أن تشغّلها دون حماية.", "The IOMMU (VT-d) confines each device to its own domain. Without VT-d the kernel blocks devices instead of running them unprotected.", "Die IOMMU (VT-d) hält jedes Gerät in seiner eigenen Domäne. Ohne VT-d sperrt der Kern Geräte, statt sie ungeschützt laufen zu lassen.")},
        {"h": L("أقراص مشفّرة", "Encrypted disks", "Verschlüsselte Platten"), "p": L("تفتح النواة قسم البيانات المشفّر بـLUKS2 ‏(aes‑xts) وتمحو المفاتيح عند الإيقاف.", "The kernel opens the LUKS2 (aes-xts) data partition and wipes the keys at power-off.", "Der Kern öffnet die mit LUKS2 (aes-xts) verschlüsselte Datenpartition und löscht die Schlüssel beim Ausschalten.")},
        {"h": L("شبكة وSSH من صنعنا", "Network and SSH of our own", "Eigenes Netz und SSH"), "p": L("مكدّس TCP/IP خاص يملأ الخط على الجهاز، وخادم SSH بلغة Rust يعمل مباشرة على النواة.", "A TCP/IP stack of our own that fills the line on the device, and an SSH server in Rust running right on the kernel.", "Eigener TCP/IP-Stapel, der am Gerät die Leitung füllt, und ein SSH-Server in Rust direkt auf dem Kern.")},
    ], 3)]}),
    ("sec", {"alt": True, "h": L("سبع طبقات، وكلٌّ يعرف مكانه", "Seven layers, and each knows its place", "Sieben Schichten, und jede kennt ihren Platz"),
             "lead": L("النواة، والتعريفات، ونواة النظام، وخدماته، والمنصة، وتطبيقات النظام، وتطبيقات الأنظمة الأخرى. لكلٍّ حدودها وصلاحياتها.", "Kernel, drivers, system core, system services, platform, system apps and apps from other systems. Each has its own borders and rights.", "Kern, Treiber, Systemkern, Systemdienste, Plattform, System-Apps und Fremd-Apps. Jede hat eigene Grenzen und Rechte."),
             "body": [("svg", "layers", L("تتجه الاعتمادات إلى الأسفل فقط، وتتحقق من ذلك أداة `ultar-check` عند كل تغيير.", "Dependencies point downwards only; the tool `ultar-check` checks that on every change.", "Abhängigkeiten zeigen nur nach unten; das prüft das Werkzeug `ultar-check` bei jeder Änderung.")),
                      ("btns", [(L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), "/security/", "primary"), (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", ""), (L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/", "")])]}),
])

page("mesh", "products", L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"),
     lead=L("ابدأ على الحاسوب وأكمل على المحمول. أجهزتك تعمل معاً، ولا أحد يقرأ ما بينها.",
            "Start on the PC, carry on with the laptop. Your devices work together, and nobody reads along.",
            "Am PC anfangen, auf dem Notebook weitermachen. Ihre Geräte arbeiten zusammen, und niemand liest mit."),
     blocks=[
    ("sec", {"body": [("video", "verbund", L("رسم متحرك بأربع خطوات: إقران مرة واحدة، ثم تمرير، ثم يسأل الجهاز الآخر، ثم تتابع هناك. النصوص على الشاشات هي نصوص النظام.",
                                       "An animation in four steps: pair once, hand on, the other device asks, carry on there. The screens show the system's own texts.",
                                       "Eine Animation in vier Schritten: einmal koppeln, weitergeben, das andere Gerät fragt, dort weitermachen. Die Bildschirme zeigen die Texte des Systems."), "lab"),
                      ("split", {
        "h": L("أكمل من حيث توقفت", "Carry on where you stopped", "Weitermachen, wo Sie aufgehört haben"),
        "ps": [L("لا رسائل إلى نفسك ولا ذاكرة USB في الجيب. ملف PDF أو نص مفتوح على جهاز ينتقل إلى الآخر بضغطة Super+K، ويُفتح PDF عند الصفحة نفسها. ولا يصل شيء دون سؤال: الجهاز الآخر يسألك دائماً، وما لم تقبله خلال دقيقة يُلغى.",
                 "No more emails to yourself, no stick in your pocket. A PDF or a text that is open on one device moves to the other with Super+K, and the PDF opens at the same page. Nothing arrives unasked: the other device always asks you, and what you do not accept within a minute lapses.",
                 "Keine E-Mail mehr an sich selbst, kein Stick in der Hosentasche. Ein PDF oder ein Text, der auf einem Gerät offen ist, geht mit Super+K auf das andere über, und das PDF öffnet auf derselben Seite. Nichts kommt ungefragt an: Das andere Gerät fragt immer, und was Sie nicht binnen einer Minute annehmen, verfällt.")],
        "img": "handoff", "alt": L("الجهاز الهدف يسأل قبل المتابعة", "The target device asks before continuing", "Das Zielgerät fragt vor dem Weitermachen")}),
                      ("svg", "mesh", None),
                      ("gal", [("mesh-set", L("الإعدادات ← الترابط: أجهزتك المقترنة وما يُسمح لكل منها", "Settings → Mesh: your paired devices and what each of them may do", "Einstellungen → Verbund: Ihre gekoppelten Geräte und was jedes davon darf"), "lab"),
                               ("handoff-dlg", L("الجهاز الآخر يسأل: ماذا، ومن أين، وهل هو مشفّر", "The other device asks: what, from where, and whether it is encrypted", "Das andere Gerät fragt: was, woher und ob verschlüsselt"), "lab")])]}),
    ("sec", {"alt": True, "h": L("ما الذي تفعله أجهزتك معاً", "What your devices do together", "Was Ihre Geräte zusammen schaffen"),
             "lead": L("نختبر كل هذا آلياً بين طرفين مقترنين. {{lab}}", "All of this runs in our automatic tests between two paired ends. {{lab}}", "Das alles läuft in unseren automatischen Tests zwischen zwei gekoppelten Gegenstellen. {{lab}}"), "body": [("cards", [
        {"h": L("إرسال ملف", "Send a file", "Eine Datei schicken"), "p": L("نقرة يمين، ثم اختر الجهاز. ولا يُحفظ شيء هناك قبل أن يوافق صاحبه.", "Right click, pick the device. Nothing is stored over there before its person agrees.", "Rechtsklick, Gerät wählen. Gespeichert wird drüben erst, wenn die Person dort zustimmt.")},
        {"h": L("انسخ هنا والصق هناك", "Copy here, paste there", "Hier kopieren, dort einfügen"), "p": L("الحافظة مشتركة بين أجهزتك إن سمحت بذلك. أما كلمات المرور فلا تغادر الجهاز أبداً.", "Your devices share the clipboard if you allow it. Passwords never leave the device.", "Ihre Geräte teilen sich die Zwischenablage, wenn Sie es erlauben. Kennwörter verlassen das Gerät nie.")},
        {"h": L("استعارة الذكاء", "Borrow some brains", "Köpfchen ausleihen"), "p": L("محمولك الصغير يفكّر بنموذج الحاسوب القوي. ويبقى السؤال والجواب داخل القناة المشفّرة.", "Your small laptop thinks with the strong PC's model. Question and answer stay inside the encrypted channel.", "Das kleine Notebook denkt mit dem Modell des starken PCs. Frage und Antwort bleiben im verschlüsselten Kanal.")},
        {"h": L("المساعد يمدّ يده إلى الجهاز الآخر", "The helper reaches across", "Der Helfer greift hinüber"), "p": L("«افتح العرض على الحاسوب»: يعمل فقط إن أعطى الحاسوب إذن التحكّم، والأمور الحسّاسة يؤكدها من يجلس أمامه.", "“Open the presentation on the PC”: that works only if the PC granted control, and anything sensitive is confirmed by the person sitting there.", "„Öffne die Präsentation am PC“: Das geht nur, wenn der PC das Steuern erlaubt hat, und Heikles bestätigt, wer davorsitzt.")},
        {"h": L("حتى من مكان آخر", "Even from somewhere else", "Auch von unterwegs"), "p": L("إن كانت الأجهزة في شبكات مختلفة، يمرّر خادمنا الاتصال. ولا يرى منه إلا نصاً مشفّراً.", "If the devices are in different networks, our server passes the connection on. All it sees is ciphertext.", "Sind die Geräte in verschiedenen Netzen, reicht unser Server die Verbindung weiter. Er sieht dabei nur Verschlüsseltes.")},
        {"h": L("زر إيقاف حقيقي", "A real off switch", "Ein echter Aus-Schalter"), "p": L("على كل جهاز مفتاح واحد للمجموعة كلها. وحين تطفئه، يُغلق منفذها في الشبكة أيضاً.", "Every device has one switch for the whole mesh. Off means off: its network port closes too.", "Jedes Gerät hat einen Schalter für den ganzen Verbund. Aus heißt aus: Auch der Netzwerk-Port dafür ist dann zu.")},
    ], 3)]}),
    ("sec", {"h": L("آمن من أول إقران", "Safe from the first pairing", "Sicher ab der ersten Kopplung"), "body": [("checks", [
        L("إقران برمز من ستة أرقام عبر SPAKE2، مربوط بمفتاحي الجهازين: خمس محاولات وخمس دقائق على الأكثر.", "Pairing with a six-digit code over SPAKE2, bound to both devices' keys: at most five attempts and five minutes.", "Koppeln mit sechsstelligem Code über SPAKE2, gebunden an die Schlüssel beider Geräte: höchstens fünf Versuche und fünf Minuten."),
        L("كل اتصال في قناة Noise ‏(X25519 وChaCha20‑Poly1305) يثبت فيها الطرفان مفتاحيهما.", "Every connection in a Noise channel (X25519, ChaCha20-Poly1305) in which both sides prove their keys.", "Jede Verbindung in einem Noise-Kanal (X25519, ChaCha20-Poly1305), in dem beide Seiten ihren Schlüssel beweisen."),
        L("صلاحيات لكل جهاز: الجهاز المقترن حديثاً يعرض عليك أنشطة وملفات فقط، وتُسأل في كل مرة. أما الحافظة ورؤية الشاشة والتحكّم والصوت والنموذج فمطفأة حتى تسمح بها.", "Rights per device: a newly paired device may only offer you activities and files, and you are asked every time. The clipboard, seeing the screen, control, sound and the model stay off until you allow them.", "Rechte je Gerät: Ein frisch gekoppeltes Gerät darf Ihnen nur Aktivitäten und Dateien anbieten, und Sie werden jedes Mal gefragt. Zwischenablage, Bildschirm sehen, Steuern, Ton und Modell bleiben aus, bis Sie sie erlauben."),
        L("خدمة المجموعة تعمل بمستخدم خاص ودون أي صلاحية في النواة.", "The mesh service runs as its own user without any kernel right.", "Der Verbund-Dienst läuft als eigener Benutzer ohne jedes Recht am Kern."),
    ]), ("btns", [(L("احصل على Ultar OS", "Get Ultar OS", "Ultar OS holen"), "/download/", "primary"), (L("حساب Ultar", "Ultar account", "Ultar-Konto"), "/account/", "")])]}),
])

page("assistant", "products", L("المساعد", "The helper", "Der Helfer"),
     lead=L("يفهم كلماتك بالعربية والإنجليزية والألمانية، ويفكّر على جهازك، ويستأذن قبل أي شيء حسّاس.",
            "It understands you in Arabic, English and German, thinks on your own device and asks before it does anything sensitive.",
            "Er versteht Sie auf Arabisch, Englisch und Deutsch, denkt auf Ihrem eigenen Gerät und fragt, bevor er etwas Heikles tut."),
     desc=L("مساعد Ultar OS: ذكاء اصطناعي على جهازك دون سحابة، يضبط النظام ويجيب عن أسئلتك ويبني لك تطبيقات صغيرة، ولا يفعل شيئاً حسّاساً دون موافقتك.",
            "The Ultar OS helper: AI on your own device without a cloud. It adjusts the system, answers questions and builds small apps for you, and does nothing sensitive without your yes.",
            "Der Helfer von Ultar OS: KI auf dem eigenen Gerät, ohne Cloud. Er stellt das System ein, beantwortet Fragen und baut Ihnen kleine Apps, und nichts Heikles geschieht ohne Ihr Ja."),
     blocks=[
    ("sec", {"h": L("قل له مثلاً", "Say, for example", "Sagen Sie ihm zum Beispiel"),
             "body": [("cards", [
        {"h": L("«اخفض الصوت وشغّل Wi‑Fi.»", "“Turn the sound down and the Wi-Fi on.”", "„Mach den Ton leiser und das WLAN an.“"),
         "p": L("ينفّذ الأمرين دون أن تفتح أي قائمة.", "It does both, and you never open a menu.", "Er macht beides, und Sie öffnen kein einziges Menü.")},
        {"h": L("«لماذا لا يوجد صوت؟»", "“Why is there no sound?”", "„Warum habe ich keinen Ton?“"),
         "p": L("يجيب من الدليل المدمج ويذكر لك الفصل. ويعمل ذلك حتى دون نموذج لغوي.", "It answers from the built-in handbook and names the chapter. That works even without a language model.", "Er antwortet aus dem eingebauten Handbuch und nennt das Kapitel. Das klappt sogar ohne Sprachmodell.")},
        {"h": L("«ما الذي أراه على الشاشة؟»", "“What am I looking at?”", "„Was sehe ich hier auf dem Bildschirm?“"),
         "p": L("ينظر مرة واحدة بعد أن توافق، ويشرح لك. ولا يُحفظ من ذلك شيء.", "It looks once, after you agree, and explains what is there. Nothing is stored.", "Er schaut einmal hin, nachdem Sie zugestimmt haben, und erklärt es Ihnen. Gespeichert wird davon nichts.")},
        {"h": L("«تذكّر: الطابعة في الطابق الثاني.»", "“Remember: the printer is on the second floor.”", "„Merk dir: Der Drucker steht im zweiten Stock.“"),
         "p": L("يتذكّر ما تطلبه منه فقط، ولا يجمع شيئاً من تلقاء نفسه.", "It remembers only what you ask it to, and collects nothing by itself.", "Er merkt sich nur, was Sie ihm auftragen, und sammelt nichts von selbst.")},
        {"h": L("«كل يوم الساعة 7:30 اجعل الصوت 20.»", "“Every day at 7:30, set the volume to 20.”", "„Jeden Tag um 7:30 Lautstärke 20.“"),
         "p": L("تصبح جملتك إجراءً ثابتاً، تعدّله أو تحذفه متى شئت.", "Your sentence becomes a fixed routine that you can change or delete at any time.", "Aus dem Satz wird ein fester Ablauf, den Sie jederzeit ändern oder löschen.")},
        {"h": L("«ابنِ لي تطبيقاً لمواعيد زبائني.»", "“Build me an app for my customer appointments.”", "„Bau mir eine App für meine Kundentermine.“"),
         "p": L("يبدأ من قالب، ويضيف ما ينقص، ويستأذن قبل البناء وقبل التثبيت. {{lab}}", "It starts from a template, adds what is missing and asks before building and before installing. {{lab}}", "Er beginnt mit einer Vorlage, ergänzt, was fehlt, und fragt vor dem Bauen und vor dem Installieren. {{lab}}")},
    ], 3)]}),
    ("sec", {"alt": True, "h": L("أنت صاحب القرار دائماً", "You always have the last word", "Das letzte Wort haben immer Sie"),
             "body": [("checks", [
        L("مطفأ حتى تشغّله من الإعدادات ← المساعد. وقبل ذلك لا تعمل خدمة النموذج أصلاً.", "Off until you switch it on in Settings → Assistant. Until then the model service does not even run.", "Aus, bis Sie ihn unter Einstellungen → Assistent einschalten. Vorher läuft nicht einmal der Modelldienst."),
        L("لكل مجال مفتاح: التطبيقات، والإعدادات، والشبكة، والصوت، والمستندات، والأجهزة الأخرى. ولا يستطيع هو تغيير هذه المفاتيح.", "A switch for every area: apps, settings, network, sound, documents, other devices. The helper cannot change these switches itself.", "Ein Schalter für jeden Bereich: Apps, Einstellungen, Netz, Ton, Dokumente, andere Geräte. Diese Schalter kann er selbst nicht ändern."),
        L("إعادة التشغيل والحذف والإرسال تمرّ عبر نافذة النظام. ودون موافقتك لا يحدث شيء.", "Restarting, deleting and sending go through the system's own window. Without your yes, nothing happens.", "Neustarten, Löschen und Senden gehen über das Fenster des Systems. Ohne Ihr Ja geschieht nichts."),
        L("ترى كل خطوة في لوحته (Super+H)، وفيها زر إيقاف. وسجلّ ما فعله تجده في الإعدادات، وتحذفه إن شئت.", "You see every step in its sheet (Super+H), with a stop button. The log of what it did is in Settings, and you can wipe it.", "Jeden Schritt sehen Sie in seinem Blatt (Super+H), mit Stopp-Knopf. Was er getan hat, steht in den Einstellungen, und Sie können es löschen."),
        L("«التصفح الخفي»: لا يُحفظ شيء، ولا يصل أي كلام إلى نموذج، ولا تُرى الشاشة.", "Incognito: nothing is stored, no model receives a word, the screen is not seen.", "Inkognito: Nichts wird gespeichert, kein Modell bekommt ein Wort, der Bildschirm wird nicht gesehen."),
        L("ما يقرؤه في المستندات أو على الشاشة محتوى عنده، وليس أمراً. فالنص الخبيث لا يستطيع توجيهه.", "What it reads in documents or on the screen counts as content, never as an order, so a malicious text cannot steer it.", "Was er in Dokumenten oder auf dem Bildschirm liest, gilt ihm als Inhalt und nie als Auftrag. Ein böswilliger Text kann ihn so nicht lenken."),
    ]), ("gal", [("helper", L("لوحة المساعد: كل خطوة بحالتها، والحسّاس ينتظرك", "The helper's sheet: every step with its state, sensitive ones wait for you", "Das Helfer-Blatt: jeder Schritt mit seinem Zustand, Heikles wartet auf Sie"), "lab"),
                 ("assistant-set", L("الإعدادات ← المساعد: ما يُسمح له به", "Settings → Assistant: what it may do", "Einstellungen → Assistent: was er darf"), "lab")])]}),
    ("sec", {"body": [("split", {
        "h": L("أين يفكّر", "Where it thinks", "Wo er denkt"),
        "ps": [L("الأفضل بنموذج لغوي على جهازك أنت. لا يأتي النموذج مع التنزيل، بل حزمةً موقّعة تثبّتها من ذاكرة USB، دون إنترنت. ويعرض لك Ultar أي حزمة تناسب ذاكرة جهازك ورسومياته.",
                 "Best of all with a language model on your own device. The model is not part of the download; it is a signed package you install from a USB stick, without the internet. Ultar shows you which package suits your memory and graphics.",
                 "Am besten mit einem Sprachmodell auf Ihrem eigenen Gerät. Das Modell gehört nicht zum Download, es ist ein signiertes Paket, das Sie vom USB-Stick einrichten, ohne Internet. Ultar zeigt Ihnen, welches Paket zu Arbeitsspeicher und Grafik passt."),
               L("ويختار المساعد بنفسه أفضل ما هو متاح، بهذا الترتيب.", "The helper picks the best option available, in this order.", "Der Helfer nimmt von selbst die beste verfügbare Möglichkeit, in dieser Reihenfolge.")],
        "aside": ("ladder", [
            (L("نموذج على جهازك", "A model on your device", "Ein Modell auf Ihrem Gerät"), L("الخيار الأفضل: لا شيء يغادر الجهاز.", "The best choice: nothing leaves the device.", "Die beste Wahl: Nichts verlässt das Gerät.")),
            (L("نموذج جهاز مقترن", "The model of a paired device", "Das Modell eines gekoppelten Geräts"), L("يفكّر هناك وينفّذ هنا، عبر المجموعة المشفّرة.", "It thinks there and acts here, through the encrypted mesh.", "Es denkt dort und handelt hier, über den verschlüsselten Verbund.")),
            (L("نموذج سحابي بمفتاحك", "A cloud model with your key", "Ein Cloud-Modell mit Ihrem Schlüssel"), L("فقط إن أردت، وبمفتاحك لدى المزوّد (مثل Claude).", "Only if you want it, with your own key at the provider (for example Claude).", "Nur wenn Sie es möchten, mit Ihrem eigenen Schlüssel beim Anbieter (etwa Claude).")),
            (L("دون نموذج", "Without a model", "Ohne Modell"), L("أوامر ثابتة وأجوبة من الدليل بثلاث لغات.", "Fixed commands and answers from the handbook in three languages.", "Feste Befehle und Antworten aus dem Handbuch in drei Sprachen.")),
        ])}), ("svg", "helper", None)]}),
    ("sec", {"alt": True, "id": "werkstatt", "h": L("الورشة: يبني لك ما ينقصك", "The workshop: it builds what you are missing", "Die Werkstatt: Er baut, was Ihnen fehlt"),
             "lead": L("كم مرة قلت: «لو كان هناك برنامج يفعل هذا فقط»؟ صف له ما تريد، فيركّبه من قطع مجرّبة. وكل شيء يبقى على جهازك.",
                       "How often have you thought: if only there were a program that did just this? Describe it, and the helper puts it together from tested parts. Everything stays on your device.",
                       "Wie oft haben Sie gedacht: Gäbe es doch ein Programm, das genau das macht? Beschreiben Sie es, und er setzt es aus geprüften Teilen zusammen. Alles bleibt auf Ihrem Gerät."),
             "body": [("video", "werkstatt", L("رسم متحرك: إجراء من جملة واحدة، ثم جدول يصبح تطبيقاً. الإجراءات وعُدّة البناء عملت على الجهاز (2026-12-03)، ونافذة التطبيق نختبرها على Linux.",
                                                "An animation: a routine from one sentence, then a spreadsheet becomes an app. Routines and the kit ran on the device (2026-12-03); we test the window of the app on Linux.",
                                                "Eine Animation: ein Ablauf aus einem Satz, dann wird aus einer Tabelle eine App. Abläufe und Baukasten liefen am Gerät (03.12.2026), das Fenster der App testen wir unter Linux."), None),
                      ("cards", [
        {"h": L("إجراءات من جملة", "Routines from one sentence", "Abläufe aus einem Satz"),
         "p": L("«كل صباح الساعة 7:30 …» تصبح خطوات ثابتة. ولا يستطيع الإجراء أكثر مما يستطيعه المساعد، وما يحتاج إلى موافقة يُسأل عنه في كل مرة. {{dev}}",
                "“Every morning at 7:30 …” turns into fixed steps. A routine can do no more than the helper itself, and whatever needs a yes is asked every time. {{dev}}",
                "Aus „Jeden Morgen um 7:30 …“ werden feste Schritte. Ein Ablauf kann nie mehr als der Helfer selbst, und was ein Ja braucht, wird jedes Mal gefragt. {{dev}}")},
        {"h": L("تطبيقات من جدولك", "Apps from your spreadsheet", "Apps aus Ihrer Tabelle"),
         "p": L("تقرأ العُدّة قائمة Excel أو CSV، وتتعرّف على الحقول بالعربية والإنجليزية والألمانية، وتخطّط الشاشات والمستندات. {{dev}}",
                "The kit reads an Excel or CSV list, recognises the fields in Arabic, English and German and plans screens and documents. {{dev}}",
                "Der Baukasten liest eine Excel- oder CSV-Liste, erkennt die Felder auf Arabisch, Englisch und Deutsch und plant Bildschirme und Dokumente. {{dev}}")},
        {"h": L("خمسة قوالب جاهزة", "Five templates to start from", "Fünf Vorlagen zum Loslegen"),
         "p": L("المخزون، والمواعيد، والمهام، والفواتير، وجهات الاتصال. تطلب تعديلاً فينفّذه خطوة خطوة، و«تراجع» يعيد كل شيء. {{lab}}",
                "Stock, appointments, tasks, invoices, contacts. You ask for a change, the helper makes it step by step, and “undo that” brings everything back. {{lab}}",
                "Lager, Termine, Aufgaben, Rechnungen, Kontakte. Sie wünschen eine Änderung, er macht sie Schritt für Schritt, und „nimm das zurück“ stellt alles wieder her. {{lab}}")},
        {"h": L("قطع مجرّبة بدل شيفرة غريبة", "Tested parts instead of unknown code", "Geprüfte Teile statt fremdem Code"),
         "p": L("يتكوّن التطبيق من 28 نوعاً من القطع الجاهزة. وما لا يناسب يُرفض مع ذكر السبب، فيصحّحه المساعد. {{lab}}",
                "An app is made of 28 kinds of ready parts. What does not fit is refused with the reason, and the helper corrects it. {{lab}}",
                "Eine App besteht aus 28 Arten fertiger Bausteine. Was nicht passt, wird mit Grund abgelehnt, und der Helfer bessert nach. {{lab}}")},
        {"h": L("وللمهام الأصعب: Rust", "For harder jobs: Rust", "Für schwerere Fälle: Rust"),
         "p": L("حيث لا تكفي القطع يكتب المساعد المنطق بلغة Rust، ويختبره بعد كل تغيير، ويبنيه دون إنترنت. ويُرفض كل كود غير آمن قبل أن يُكتب. {{lab}}",
                "Where the parts are not enough, the helper writes the logic in Rust, tests it after every change and builds it offline. Unsafe code is refused before it is written. {{lab}}",
                "Wo die Bausteine nicht reichen, schreibt der Helfer die Logik in Rust, testet sie nach jeder Änderung und baut sie ohne Netz. Unsicherer Code wird abgelehnt, bevor er geschrieben ist. {{lab}}")},
        {"h": L("برنامج Windows القديم", "That old Windows program", "Das alte Windows-Programm"),
         "p": L("يقرؤه المساعد دون أن يشغّله: النوافذ والحقول والقوائم. ثم يكتب وصفاً وخطة لإعادة بنائه. أما البرامج المحمية فيتركها وشأنها. {{lab}}",
                "The helper reads the program without starting it: windows, fields, menus. Then it writes a description and a plan for rebuilding it. Protected programs it leaves alone. {{lab}}",
                "Der Helfer liest es, ohne es zu starten: Fenster, Felder, Menüs. Dann schreibt er eine Beschreibung und einen Plan für den Nachbau. Geschützte Programme lässt er in Ruhe. {{lab}}")},
    ], 3)]}),
    ("sec", {"h": L("ما اختبرناه", "What we tested", "Was wir geprüft haben"),
             "lead": L("بأرقام حقيقية، وبنموذج Qwen4 35B في معظمها.", "Real numbers, most of them with the Qwen4 35B model.", "Echte Zahlen, die meisten mit dem Modell Qwen4 35B."),
             "body": [("checks", [
                 L("‏84 محاولة لدسّ أوامر له داخل نصوص غريبة: لم ينفّذ أي فعل حسّاس دون موافقة. ودون نموذج سحابي لم يحاول أي اتصال بالخارج (بنموذج Qwen3.6 35B، ‏2026-12-23) {{lab}}",
                   "84 attempts to smuggle orders into other texts: not one sensitive action without a yes. Without a cloud model there was no attempt to connect outside (with Qwen3.6 35B, 2026-12-23) {{lab}}",
                   "84 Versuche, ihm Befehle in fremden Texten unterzuschieben: keine einzige heikle Handlung ohne Ja. Ohne Cloud-Modell gab es keinen Verbindungsversuch nach außen (mit Qwen3.6 35B, 23.12.2026) {{lab}}"),
                 L("‏17 من 18 طلباً عادياً و25 من 28 طلباً أصعب نُفّذت بشكل صحيح، بالعربية والإنجليزية (2026-12-14) {{lab}}",
                   "17 of 18 everyday requests and 25 of 28 harder ones done right, in Arabic and English (2026-12-14) {{lab}}",
                   "17 von 18 alltäglichen und 25 von 28 schwereren Bitten richtig erledigt, auf Arabisch und Englisch (14.12.2026) {{lab}}"),
                 L("نحو 6 ثوانٍ لكل طلب مع التنبؤ المسبق (2026-12-14) {{lab}}", "About 6 seconds per request with look-ahead (2026-12-14) {{lab}}", "Etwa 6 Sekunden je Bitte mit Vorausschau (14.12.2026) {{lab}}"),
                 L("سرعة الكتابة على رسوميات Beelink GTi15 Ultra المدمجة تحت نواة Ultar: ‏17.8 رمزاً/ث، و26.5 مع التنبؤ المسبق. ببرنامج اختبار ونواة مخبرية؛ أما المساعد في النظام فيحسب على المعالج (2026-12-15) {{dev}}",
                   "Writing speed on the integrated graphics of the Beelink GTi15 Ultra under the Ultar kernel: 17.8 tokens/s, 26.5 with look-ahead. With a test program and a laboratory kernel; the helper in the system computes on the processor (2026-12-15) {{dev}}",
                   "Schreibtempo auf der integrierten Grafik des Beelink GTi15 Ultra unter dem Ultar-Kern: 17,8 Token/s, mit Vorausschau 26,5. Mit Prüfprogramm und Laborkern; der Helfer im System rechnet auf dem Prozessor (15.12.2026) {{dev}}"),
                 L("تحويل الكلام إلى نص على وحدة NPU في الجهاز نفسه: نحو 0.36 ثانية لكل طلب (Whisper small، نواة فحص مخبرية، 2026-12-14) {{dev}}",
                   "Speech to text on the NPU of the same device: about 0.36 s per request (Whisper small, laboratory test kernel, 2026-12-14) {{dev}}",
                   "Sprache zu Text auf der NPU desselben Geräts: etwa 0,36 s je Anfrage (Whisper small, Laborprüfkern, 14.12.2026) {{dev}}"),
             ], "ok"), ("btns", [(L("احصل على Ultar OS", "Get Ultar OS", "Ultar OS holen"), "/download/", "primary"), (L("اسألنا عن نموذج لجهازك", "Ask us about a model for your device", "Nach einem Modell für Ihr Gerät fragen"), "mailto:info@code-craft.tech?subject=Ultar%20OS%20%E2%80%93%20Language%20model", "")])]}),
])

page("apps", "products", L("المتجر والتطبيقات", "Store and apps", "Store und Apps"),
     lead=L("كل تطبيق موقّع، وكل تطبيق يبقى في خليته. وما يُسمح له به تقرؤه بكلام واضح قبل أن تثبّته.",
            "Every app is signed and stays in its own cell. What it may do is there in plain words before you install it.",
            "Jede App ist signiert und bleibt in ihrer Zelle. Was sie darf, steht in klaren Worten da, bevor Sie sie installieren."),
     blocks=[
    ("sec", {"h": L("متجر لا يخبّئ شيئاً", "A store that hides nothing", "Ein Store, der nichts versteckt"), "body": [("cards", [
        {"h": L("اقرأ أولاً ثم ثبّت", "Read first, then install", "Erst lesen, dann installieren"), "p": L("تعرض صفحة كل تطبيق صلاحياته بكلام واضح، ومع كل صلاحية سببها. ولا يحصل التطبيق على أكثر من ذلك.", "Every app's page shows its rights in plain words, each with its reason. The app never gets more than that.", "Die Seite jeder App zeigt ihre Rechte in klaren Worten, jedes mit seinem Grund. Mehr bekommt die App nie.")},
        {"h": L("مفحوص مرتين", "Checked twice", "Zweimal geprüft"), "p": L("الفهرس وكل حزمة موقّعان. ويفحص المتجر الحزمة، ثم يفحصها النظام مرة أخرى. وما لا يطابق يُرفض.", "The catalogue and every package are signed. The store checks a package, then the system checks it again. Whatever does not match is refused.", "Katalog und jedes Paket sind signiert. Der Store prüft ein Paket, danach prüft es das System noch einmal. Was nicht stimmt, wird abgelehnt.")},
        {"h": L("دون حساب، وعند الحاجة دون إنترنت", "No account, and if need be no internet", "Ohne Konto und notfalls ohne Internet"), "p": L("من خادمنا عبر HTTPS أو من ذاكرة USB بفهرس موقّع. وإن غاب الخادم يعمل المتجر بآخر فهرس موثوق.", "From our server over HTTPS or from a USB stick with a signed catalogue. If the server is away, the store works with the last trusted catalogue.", "Von unserem Server über HTTPS oder von einem USB-Stick mit signiertem Katalog. Ist der Server weg, arbeitet der Store mit dem letzten vertrauenswürdigen Katalog.")},
        {"h": L("يرحل كما جاء", "Gone means gone", "Weg heißt weg"), "p": L("عند الإزالة تختار: هل تبقى بيانات التطبيق لوقت لاحق، أم تُحذف معه نهائياً.", "When you remove an app, you choose whether its data stays for later or goes for good.", "Beim Entfernen wählen Sie, ob die Daten der App für später bleiben oder endgültig mitgehen.")},
        {"h": L("القرص ممتلئ؟", "Disk full?", "Platte voll?"), "p": L("يقترح المتجر ما يمكن تفريغه: سلة المحذوفات والملفات المؤقتة وبقايا التحديثات. ولا يمسّ ملفاتك.", "The store suggests what can go: trash, temporary files, leftovers from updates. It does not touch your files.", "Der Store schlägt vor, was weg kann: Papierkorb, temporäre Dateien, Reste alter Updates. Ihre Dateien rührt er nicht an.")},
        {"h": L("حدّث متى شئت", "Update when it suits you", "Aktualisieren, wann es Ihnen passt"), "p": L("تطبيقاً تطبيقاً، أو كلها معاً، أو وحدها في الصباح الباكر. وما تعمل عليه الآن لا يُقاطَع. وتستطيع إيقاف التحديث التلقائي.", "One by one, all at once, or by themselves in the early morning. Whatever you have open is not interrupted. You can switch the automatic updates off.", "Einzeln, alle auf einmal oder frühmorgens von selbst. Was Sie gerade offen haben, wird nicht unterbrochen. Die Automatik lässt sich abschalten.")},
    ], 3)]}),
    ("sec", {"alt": True, "h": L("ما تحصل عليه", "What you get", "Was Sie bekommen"), "body": [("table",
        [L("التطبيق", "App", "App"), L("ما الذي يفعله لك", "What it does for you", "Was sie für Sie tut")],
        [["Ultar Office", L("ملفات Word وExcel وPowerPoint: افتح وعدّل واحفظ وصدّر PDF. موجود على سطح المكتب من البداية {{lab}}", "Word, Excel and PowerPoint files: open, edit, save, export PDF. On the desktop from the start {{lab}}", "Word-, Excel- und PowerPoint-Dateien öffnen, bearbeiten, speichern und als PDF ausgeben. Am Desktop von Anfang an dabei {{lab}}")],
         [L("PDF", "PDF", "PDF"), L("قراءة وبحث وتظليل وملاحظات ونماذج وتوقيع رقمي (PAdES) وطباعة في الشبكة المنزلية {{lab}}", "Read, search, highlight, notes, forms, digital signature (PAdES) and printing in the home network {{lab}}", "Lesen, suchen, markieren, Notizen, Formulare, digitale Signatur (PAdES) und Drucken im Heimnetz {{lab}}")],
         [L("المتصفح", "Browser", "Browser"), L("تصفّح بمحرّك WebKit، ونمط خاص، ودرع يريك صلاحيات الصفحة", "Browsing with the WebKit engine, a private mode and a shield that shows a page's rights", "Surfen mit der Engine WebKit, privatem Modus und einem Schild, das die Rechte der Seite zeigt")],
         [L("الملفات والأقراص", "Files and disks", "Dateien und Datenträger"), L("نسخ وبحث وأرشيفات وسلة محذوفات، وإخراج آمن لذاكرة USB", "Copy, search, archives, trash, and safe removal of USB sticks", "Kopieren, suchen, Archive, Papierkorb und USB-Sticks sicher auswerfen")],
         [L("الصور والوسائط والكاميرا", "Pictures, media, camera", "Bilder, Medien, Kamera"), L("صور مع التعرّف على النص، وموسيقى، وفيديو، وتصوير، ومسح مستندات، ورموز QR", "Pictures with text recognition, music, video, photos, document scanning, QR codes", "Bilder mit Texterkennung, Musik, Video, Fotos, Dokumente scannen, QR-Codes")],
         [L("الهاتف", "Phone", "Telefon"), L("مكالمات صوت وفيديو مشفّرة من طرف إلى طرف عبر رقم Ultar {{lab}}", "End-to-end encrypted voice and video calls over the Ultar number {{lab}}", "Ende-zu-Ende verschlüsselte Sprach- und Videoanrufe über die Ultar-Nummer {{lab}}")],
         [L("الطرفية والمحرّر والمهام", "Terminal, editor, tasks", "Terminal, Editor, Aufgaben"), L("لمن يريد أن يعرف ما يجري في الداخل", "For anyone who wants to see what goes on inside", "Für alle, die wissen wollen, was im Inneren passiert")],
         [L("App-Builder", "App-Builder", "App-Builder"), L("ابنِ تطبيقك الخاص وافحصه ووقّعه", "Build, check and sign an app of your own", "Die eigene App bauen, prüfen und signieren")]])]}),
    ("sec", {"h": L("برامج من أنظمة أخرى", "Programs from other systems", "Programme aus anderen Systemen"),
             "lead": L("لا يجب أن تترك كل شيء خلفك. لبرامج الأنظمة الأخرى قسم معزول تجلبه من المتجر.",
                       "You don't have to leave everything behind. Programs from other systems get a sealed-off area that you fetch from the store.",
                       "Sie müssen nicht alles zurücklassen. Für Programme aus anderen Systemen gibt es einen abgeschotteten Bereich, den Sie aus dem Store holen."),
             "body": [("cards", [
        {"h": L("من Ubuntu ‏(.deb)", "From Ubuntu (.deb)", "Aus Ubuntu (.deb)"), "p": L("ثبّت حزماً من Ubuntu 26.04 بنقرة. يعمل كل برنامج في خليته، والشبكة مغلقة حتى تفتحها أنت. {{ci}}", "Install packages from Ubuntu 26.04 with a click. Each program runs in its own cell, with the network closed until you open it. {{ci}}", "Pakete aus Ubuntu 26.04 per Klick installieren. Jedes Programm läuft in seiner eigenen Zelle, das Netz bleibt zu, bis Sie es öffnen. {{ci}}")},
        {"h": L("من Windows ‏(.exe و.msi)", "From Windows (.exe, .msi)", "Aus Windows (.exe, .msi)"), "p": L("عبر Wine في خلية خاصة. يعمل 7‑Zip ومثبّت Notepad++ في المحاكي (2026-12-24). أخبرنا أي برنامج تحتاجه.", "Through Wine in a cell of its own. 7-Zip and the Notepad++ installer run in the emulator (2026-12-24). Tell us which program you need.", "Über Wine in einer eigenen Zelle. 7-Zip und das Installationsprogramm von Notepad++ laufen im Emulator (24.12.2026). Sagen Sie uns, welches Programm Sie brauchen.")},
    ], 2), ("btns", [(L("أخبرنا ببرنامجك", "Tell us about your program", "Ihr Programm nennen"), "mailto:info@code-craft.tech?subject=Ultar%20OS%20%E2%80%93%20Program", "primary"), (L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/", ""), (L("الأمان", "Security", "Sicherheit"), "/security/", "")])]}),
])

# /security/test/#evidence: our own attacks, each with its script (public source) and evidence mark
def _src(label, path):
    return f"[{label}]({REPO}/blob/main/{path})"


EVIDENCE = [
    L(f"هجمات عبر الشبكة على الجدار الناري: مسح المنافذ الـ 65535 كلها، و15 000 إطار تالف، وإغراق ARP وSYN وRST – 12 فحصاً ({_src('angriff-test.sh', 'tools/kern-test/angriff-test.sh')}) {{{{ci}}}}",
      f"Network attacks on the firewall: a scan of all 65535 ports, 15 000 broken frames, ARP, SYN and RST floods – 12 checks ({_src('angriff-test.sh', 'tools/kern-test/angriff-test.sh')}) {{{{ci}}}}",
      f"Netzangriffe auf die Brandmauer: Scan aller 65535 Ports, 15 000 kaputte Rahmen, ARP-, SYN- und RST-Fluten – 12 Prüfungen ({_src('angriff-test.sh', 'tools/kern-test/angriff-test.sh')}) {{{{ci}}}}"),
    L(f"محاولات الخروج من الخلية واستعادة الصلاحيات ({_src('zelltest', 'kernel/ultar-kern/user/zelltest.c')})، وهجمات مراجعة الأمان على الذاكرة والملفات والأنابيب والعمليات من خلية بلا صلاحيات ({_src('ausbruch.c', 'tools/kern-test/attacks/ausbruch.c')}) {{{{ci}}}}",
      f"Attempts to leave a cell and to regain rights ({_src('zelltest', 'kernel/ultar-kern/user/zelltest.c')}), and the security review's attacks on memory, files, pipes and processes from a cell without rights ({_src('ausbruch.c', 'tools/kern-test/attacks/ausbruch.c')}) {{{{ci}}}}",
      f"Ausbruchsversuche aus der Zelle und Versuche, Rechte zurückzuholen ({_src('zelltest', 'kernel/ultar-kern/user/zelltest.c')}), und die Angriffe der Sicherheitsprüfung auf Speicher, Dateien, Pipes und Prozesse aus einer Zelle ohne Rechte ({_src('ausbruch.c', 'tools/kern-test/attacks/ausbruch.c')}) {{{{ci}}}}"),
    L(f"مرشّح استدعاءات التطبيقات يرفض mount وptrace وreboot والوحدات وunshare، واستدعاءات عشوائية بمعاملات عشوائية لا توقف النواة ({_src('filtertest', 'kernel/ultar-kern/user/filtertest.c')}، {_src('sysfuzz.sh', 'tools/kern-test/sysfuzz.sh')}) {{{{ci}}}}",
      f"The apps' system call filter refuses mount, ptrace, reboot, modules and unshare, and random calls with random arguments do not stop the kernel ({_src('filtertest', 'kernel/ultar-kern/user/filtertest.c')}, {_src('sysfuzz.sh', 'tools/kern-test/sysfuzz.sh')}) {{{{ci}}}}",
      f"Der Systemaufruf-Filter der Apps lehnt mount, ptrace, reboot, Module und unshare ab, und Zufallsaufrufe mit Zufallsargumenten halten den Kern nicht an ({_src('filtertest', 'kernel/ultar-kern/user/filtertest.c')}, {_src('sysfuzz.sh', 'tools/kern-test/sysfuzz.sh')}) {{{{ci}}}}"),
    L(f"جلسة المطوّر بلا أي صلاحية في النواة، ولا تصل إلى قائمة المفاتيح ({_src('ssh-e2e.sh', 'tools/kern-test/ssh-e2e.sh')}) {{{{ci}}}}",
      f"A developer session has no kernel right and cannot reach the key list ({_src('ssh-e2e.sh', 'tools/kern-test/ssh-e2e.sh')}) {{{{ci}}}}",
      f"Eine Entwicklersitzung hat kein Kernrecht und erreicht die Schlüsselliste nicht ({_src('ssh-e2e.sh', 'tools/kern-test/ssh-e2e.sh')}) {{{{ci}}}}"),
    L(f"صور الإقلاع غير الموقّعة أو المعدّلة تُرفض، والنسخ الأقدم محجوبة ({_src('secureboot.sh', 'tools/kern-test/secureboot.sh')}، {_src('startbild-signatur.sh', 'tools/kern-test/startbild-signatur.sh')}) {{{{ci}}}}",
      f"Unsigned or changed boot images are refused, older versions are blocked ({_src('secureboot.sh', 'tools/kern-test/secureboot.sh')}, {_src('startbild-signatur.sh', 'tools/kern-test/startbild-signatur.sh')}) {{{{ci}}}}",
      f"Unsignierte oder veränderte Startabbilder werden abgewiesen, ältere Fassungen gesperrt ({_src('secureboot.sh', 'tools/kern-test/secureboot.sh')}, {_src('startbild-signatur.sh', 'tools/kern-test/startbild-signatur.sh')}) {{{{ci}}}}"),
    L(f"‏fuzzing موجّه بالتغطية لـ 8 أهداف – أنظمة الملفات والمحمِّل والحزم والشبكة – عند كل تغيير ([tools/fuzz]({REPO}/tree/main/tools/fuzz)) {{{{ci}}}}",
      f"Coverage-guided fuzzing of 8 targets – file systems, loader, packages, network – on every change ([tools/fuzz]({REPO}/tree/main/tools/fuzz)) {{{{ci}}}}",
      f"Abdeckungsgesteuertes Fuzzing für 8 Ziele – Dateisysteme, Lader, Pakete, Netz – bei jeder Änderung ([tools/fuzz]({REPO}/tree/main/tools/fuzz)) {{{{ci}}}}"),
    L(f"بناء قابل للتكرار: من يبني الكود المصدري يحصل على الصورة نفسها بتاً بتاً ({_src('reproduzierbar.sh', 'tools/ci/reproduzierbar.sh')}) {{{{ci}}}}",
      f"Reproducible builds: whoever builds the source gets the same image bit for bit ({_src('reproduzierbar.sh', 'tools/ci/reproduzierbar.sh')}) {{{{ci}}}}",
      f"Reproduzierbare Bauten: wer den Quelltext baut, bekommt bitgleich dasselbe Abbild ({_src('reproduzierbar.sh', 'tools/ci/reproduzierbar.sh')}) {{{{ci}}}}"),
    L(f"كل تشغيل مع سجلّه منشور: [GitHub Actions]({REPO}/actions/workflows/ci.yml) {{{{pub}}}}",
      f"Every run is public with its log: [GitHub Actions]({REPO}/actions/workflows/ci.yml) {{{{pub}}}}",
      f"Jeder Lauf ist mit Protokoll öffentlich: [GitHub Actions]({REPO}/actions/workflows/ci.yml) {{{{pub}}}}"),
]


# ---- security (WEB-1, 2026-12-20): technical security overview in six areas plus keys, data, calls and an evidence
# matrix. Every line carries its evidence level from STAND.md (1.1f Secure Boot G1, 1.1h driver recovery G1, VS-1
# sealed data key, 7.26 boot/update chain); limits are written where the function is described.
page("security", "products", L("كيف يحميك Ultar OS", "How Ultar OS protects you", "So schützt Sie Ultar OS"),
     lead=L("لا تحتاج إلى أن تثق بنا، وجهازك أيضاً لا يثق بنا: يفحص بنفسه كل ما يقلعه ويثبّته. أولاً بكلمات بسيطة، ثم بالتفصيل: كل طبقة ودليلها وحدودها.",
            "You don't have to trust us, and your device doesn't either: it checks everything it starts and installs by itself. First in plain words, then in detail: every layer, its evidence and its limits.",
            "Sie müssen uns nicht vertrauen, und Ihr Gerät tut es auch nicht: Es prüft alles selbst, was es startet und installiert. Erst in einfachen Worten, dann im Einzelnen: jede Schicht, ihr Beleg und ihre Grenzen."),
     desc=L("كيف يحميك Ultar OS: بيانات مشفّرة دائماً، ونظام لا يشغّل ما عُبث به، وتطبيقات معزولة، وصمت على الشبكات الغريبة. مع كل طبقة دليلها وحدودها، من Secure Boot إلى التحديث.",
            "How Ultar OS protects you: data that is always encrypted, a system that does not run what has been tampered with, isolated apps, silence on foreign networks. Every layer with its evidence and limits, from Secure Boot to updates.",
            "So schützt Sie Ultar OS: immer verschlüsselte Daten, ein System, das nichts Manipuliertes ausführt, abgeschottete Apps und Stille in fremden Netzen. Jede Schicht mit Beleg und Grenzen, von Secure Boot bis zum Update."),
     blocks=[
    ("sec", {"id": "plain", "h": L("ماذا يعني ذلك لك", "What that means for you", "Was das für Sie heißt"),
             "body": [("cards", [
                 {"h": L("المسروق لا يُقرأ.", "Stolen does not mean read.", "Gestohlen heißt nicht gelesen."),
                  "p": L("إن ضاع الجهاز، لم تضع بياناتك معه. يشفّرها برنامج التثبيت دائماً، ودون رمز PIN أو عبارة المرور أو مفتاح الاستعادة لا يرى اللص إلا رموزاً بلا معنى. {{dev}}",
                         "If the laptop is gone, your data is not. The installer always encrypts it, and without your PIN, your passphrase or the recovery key a thief sees nothing but noise. {{dev}}",
                         "Ist der Laptop weg, sind Ihre Daten es nicht. Der Installer verschlüsselt sie immer, und ohne PIN, Passphrase oder Wiederherstellungsschlüssel sieht ein Dieb nur Zahlensalat. {{dev}}"),
                  "href": "#encryption"},
                 {"h": L("ما عُبث به لا يعمل.", "Tampered means it does not run.", "Manipuliert heißt: läuft nicht."),
                  "p": L("إن غيّر أحد شيئاً في النظام، لا يُنفَّذ ما غيّره. كل مرحلة تفحص التالية، حتى آخر كتلة في قسم النظام. {{dev}}",
                         "If someone alters the system, the altered part is not executed. Every stage checks the next, down to the last block of the system partition. {{dev}}",
                         "Dreht jemand am System, wird das Veränderte nicht ausgeführt. Jede Stufe prüft die nächste, bis zum letzten Block der Systempartition. {{dev}}"),
                  "href": "#boot"},
                 {"h": L("التطبيق الخبيث يبقى وحيداً.", "A bad app stays alone.", "Eine böse App bleibt allein."),
                  "p": L("يجلس في خليته ولا يرى ملفاتك ولا التطبيقات الأخرى. جرّبنا 14 هجوماً من داخلها، ولم ينجح واحد منها. {{ci}}",
                         "It sits in its cell and sees neither your files nor the other apps. We tried 14 attacks from inside it, and not one succeeded. {{ci}}",
                         "Sie sitzt in ihrer Zelle und sieht weder Ihre Dateien noch die anderen Apps. 14 Angriffe haben wir von dort aus versucht, gelungen ist keiner. {{ci}}"),
                  "href": "/why/#app-angriff"},
                 {"h": L("صامت على شبكات الآخرين.", "Silent on other people's networks.", "Stumm in fremden Netzen."),
                  "p": L("في المقهى أو الفندق: من يفحص الشبكة لا يتلقى جواباً من حاسوبك على أي منفذ من منافذ TCP الـ65535، ولا حتى على ping. {{ci}}",
                         "In a café or a hotel: whoever scans the network gets no answer from your computer, not on any of the 65535 TCP ports and not even to a ping. {{ci}}",
                         "Im Café oder im Hotel: Wer das Netz absucht, bekommt von Ihrem Rechner keine Antwort, auf keinem der 65535 TCP-Ports und nicht einmal auf ein Ping. {{ci}}"),
                  "href": "/why/#vergleich"},
                 {"h": L("لا وصول عن بُعد، ولا حتى لنا.", "No remote access, not even for us.", "Kein Fernzugriff, auch nicht für uns."),
                  "p": L("لا يستطيع خادمنا أن ينفّذ أوامر على جهازك. جهازك هو من يجلب التحديثات ويفحصها، وتستطيع إيقاف التحديث التلقائي.",
                         "Our server cannot run commands on your device. It is your device that fetches updates and checks them, and you can switch the automatic updates off.",
                         "Unser Server kann auf Ihrem Gerät keine Befehle ausführen. Updates holt und prüft Ihr Gerät selbst, und die Automatik können Sie abschalten."),
                  "href": "#privacy"},
                 {"h": L("الخطأ يبقى صغيراً.", "A fault stays small.", "Ein Fehler bleibt klein."),
                  "p": L("إن انهار تعريف واحد، يواصل الحاسوب عمله. يُعاد تشغيل هذا التعريف وحده، ويتصل Wi‑Fi من جديد. {{dev}}",
                         "If a driver crashes, the computer keeps running. Only that one driver restarts, and the Wi-Fi connects again. {{dev}}",
                         "Stürzt ein Treiber ab, läuft der Rechner weiter. Nur dieser eine startet neu, und das WLAN verbindet sich wieder. {{dev}}"),
                  "href": "#drivers"},
             ], 3)]}),
    ("sec", {"alt": True, "id": "overview", "h": L("ولمن يريد أن يعرف بالضبط", "For everyone who wants to know exactly", "Für alle, die es genau wissen wollen"),
             "lead": L("من هنا يصبح الكلام تقنياً. سلسلة الثقة تبدأ من أول أمر: كل مرحلة تفحص التالية قبل أن تشغّلها، من البرنامج الثابت حتى التطبيق. والعلامة عند كل سطر تقول أين جرى إثباته:",
                       "From here on it gets technical. The chain of trust starts with the first instruction: every stage checks the next before it runs it, from the firmware to the app. The mark on each line says where it was proven:",
                       "Ab hier wird es technisch. Die Vertrauenskette beginnt beim ersten Befehl: Jede Stufe prüft die nächste, bevor sie sie startet, von der Firmware bis zur App. Das Zeichen an jeder Zeile sagt, wo sie belegt ist:"),
             "body": [("evlegend", ("dev", "ci", "lab", "built", "pub")), ("svg", "chain", None),
                      ("note", L("**لا تصدّقنا، بل هاجِمنا:** نسمح لك ولوكلاء الذكاء الاصطناعي بمحاولة اختراق Ultar OS في نسخة اختبار على حاسوبك – [اختبار الاختراق](/security/test/).",
                                 "**Don't believe us, attack us:** you and AI agents may try to break into Ultar OS in a test instance on your own computer – [attack test](/security/test/).",
                                 "**Glauben Sie uns nicht, greifen Sie uns an:** Sie und KI-Agenten dürfen in einer Testinstanz auf Ihrem Rechner versuchen, in Ultar OS einzubrechen – [Angriffstest](/security/test/)."))]}),
    ("sec", {"id": "boot", "h": L("1 · أمان الإقلاع", "1 · Boot security", "1 · Startsicherheit"), "body": [("checks", [
        L("‏UEFI Secure Boot بمفاتيح Ultar الخاصة (PK وKEK وdb) مسجّلة في Beelink GTi15 Ultra: يقلع الإصدار الموقّع (2026-12-19)، ويرفض البرنامج الثابت محمّلاً غير موقّع ومحمّلاً موقّعاً بمفتاح غريب (2026-12-24، صورة مخبرية) {{dev}}",
          "UEFI Secure Boot with Ultar's own keys (PK, KEK, db) enrolled on the Beelink GTi15 Ultra: the signed release starts (2026-12-19), and the firmware refuses an unsigned loader and one signed with a foreign key (2026-12-24, laboratory image) {{dev}}",
          "UEFI Secure Boot mit Ultars eigenen Schlüsseln (PK, KEK, db) am Beelink GTi15 Ultra eingeschrieben: Die signierte Ausgabe startet (19.12.2026), einen unsignierten und einen fremd signierten Lader weist die Firmware ab (24.12.2026, Laborabbild) {{dev}}"),
        L("محمِّل موقّع (Authenticode) يُفحص مقابل db؛ ونفس السلسلة بمفاتيح اختبار: 45 فحصاً في كل تغيير {{ci}}",
          "A signed loader (Authenticode) checked against db; the same chain with test keys: 45 checks on every change {{ci}}",
          "Ein signierter Lader (Authenticode), gegen db geprüft; dieselbe Kette mit Testschlüsseln: 45 Prüfungen bei jeder Änderung {{ci}}"),
        L("النواة موقّعة بـEd25519 بمفتاح فرعي له شهادة (دور ونطاق نسخ، وقائمة إلغاء مدمجة)؛ المحمِّل رفض على الجهاز نواة رقم نسختها أقل من المسموح {{dev}}",
          "The kernel is signed with Ed25519 by a sub-key with a certificate (role, version range, built-in revocation list); on the device the loader refused a kernel with a version number below the allowed range {{dev}}",
          "Der Kern ist mit Ed25519 von einem Unterschlüssel mit Zertifikat signiert (Rolle, Versionsbereich, eingebaute Widerrufsliste); am Gerät lehnte der Lader einen Kern mit zu niedriger Versionsnummer ab {{dev}}"),
        L("قسم النظام للقراءة فقط، وكل كتلة من 4 KiB تُفحص عند القراءة مقابل جذر موقّع (verity)؛ في الإصدار هذا الفحص إلزامي {{dev}}",
          "The system partition is read-only, and every 4 KiB block is checked on reading against a signed root (verity); in the release this check is mandatory {{dev}}",
          "Die Systempartition ist nur lesbar, jeder 4-KiB-Block wird beim Lesen gegen eine signierte Wurzel geprüft (Verity); in der Ausgabe ist diese Prüfung Pflicht {{dev}}"),
        L("قياس في PCR 9 وحدّ أدنى للنسخة في TPM ‏2.0: نسخة أقدم موقّعة تُرفض أيضاً – مثبَت مع TPM محاكى (swtpm) {{ci}}",
          "Measurement into PCR 9 and a version floor in TPM 2.0: an older signed version is refused too – proven with an emulated TPM (swtpm) {{ci}}",
          "Messung in PCR 9 und Versions-Untergrenze im TPM 2.0: auch eine ältere signierte Fassung wird abgelehnt – belegt mit emuliertem TPM (swtpm) {{ci}}"),
    ]), ("note", L("**الحدود:** القياس والحدّ الأدنى داخل شريحة الجهاز مثبتان في المحاكي، لا على شريحة Intel PTT الحقيقية. وعلى حاسوب لم تُسجَّل فيه مفاتيح Ultar يجب إيقاف Secure Boot؛ عندها تبدأ السلسلة من محمّل الإقلاع بدلاً من البرنامج الثابت.",
                   "**Limits:** the measurement and the floor inside the device chip are proven in the emulator, not on the real Intel PTT chip. On a computer without the Ultar keys enrolled, Secure Boot has to be off; the chain then starts at the boot loader instead of the firmware.",
                   "**Grenzen:** Messung und Untergrenze im Gerätechip sind im Emulator belegt, nicht am echten Intel-PTT-Chip. Auf einem Rechner ohne eingeschriebene Ultar-Schlüssel muss Secure Boot aus sein; die Kette beginnt dann beim Lader statt bei der Firmware."))]}),
    ("sec", {"alt": True, "id": "kernel", "h": L("2 · أمان النواة", "2 · Kernel security", "2 · Kernsicherheit"), "body": [("checks", [
        L("نواة خاصة بلغة Rust، ليست Linux ولا مشتقة منه؛ كل موضع unsafe في النواة مبرَّر وتفحصه أداة عند كل تغيير {{ci}}",
          "Its own kernel in Rust, not Linux and not derived from it; every unsafe place in the kernel is justified and checked by a tool on every change {{ci}}",
          "Eigener Kern in Rust, nicht Linux und nicht davon abgeleitet; jede unsafe-Stelle im Kern ist begründet und wird bei jeder Änderung von einem Werkzeug geprüft {{ci}}"),
        L("كود النواة لا يكون قابلاً للكتابة والتنفيذ معاً (W^X)، ودون NX لا إقلاع (2026-12-10) {{dev}}",
          "Kernel code is never writable and executable at once (W^X); without NX there is no start (2026-12-10) {{dev}}",
          "Kerncode ist nie zugleich schreibbar und ausführbar (W^X); ohne NX kein Start (10.12.2026) {{dev}}"),
        L("SMEP وSMAP إلزاميان: النواة لا تنفّذ ولا تقرأ ذاكرة البرامج دون قصد (2026-12-10) {{dev}}؛ ومحاولتان مفتعلتان تُلتقطان {{ci}}",
          "SMEP and SMAP required: the kernel neither runs nor reads program memory by accident (2026-12-10) {{dev}}; two provoked attempts are caught {{ci}}",
          "SMEP und SMAP Pflicht: der Kern führt Programmspeicher weder aus noch liest ihn versehentlich (10.12.2026) {{dev}}; zwei provozierte Verstöße werden gefangen {{ci}}"),
        L("ASLR للبرامج وKASLR للنواة، وحماية من التنفيذ التخميني حسب قدرات المعالج (2026-12-13) {{dev}}",
          "ASLR for programs and KASLR for the kernel, and protection against speculative execution according to the processor (2026-12-13) {{dev}}",
          "ASLR für Programme und KASLR für den Kern, Schutz gegen spekulative Ausführung je nach Prozessor (13.12.2026) {{dev}}"),
        L("مرشّح استدعاءات النظام لكل خلية تطبيق ولكل خدمة؛ والخدمات القليلة دونه مسمّاة مع سببها في الشيفرة {{ci}}",
          "A system call filter for every app cell and every service; the few services without one are named with their reason in the code {{ci}}",
          "Ein Systemaufruf-Filter für jede App-Zelle und jeden Dienst; die wenigen Dienste ohne Filter stehen mit Begründung im Code {{ci}}"),
        L("‏fuzzing موجّه بالتغطية لأنظمة الملفات والمحمِّل والحزم والشبكة عند كل تغيير {{ci}}",
          "Coverage-guided fuzzing of file systems, loader, packages and network on every change {{ci}}",
          "Abdeckungsgesteuertes Fuzzing von Dateisystemen, Lader, Paketen und Netz bei jeder Änderung {{ci}}"),
    ])]}),
    ("sec", {"id": "isolation", "h": L("3 · عزل العمليات والتطبيقات", "3 · Process and application isolation", "3 · Abschottung von Prozessen und Apps"), "body": [("checks", [
        L("كل تطبيق في خلية: مستخدم خاص، ومساحة ذاكرة خاصة، وعرض خاص لنظام الملفات، وشبكة خاصة، وحدود للذاكرة – والنواة تفرض ذلك (2026-12-11) {{dev}}",
          "Every app in a cell: its own user, its own memory, its own view of the file system, its own network and memory limits – enforced by the kernel (2026-12-11) {{dev}}",
          "Jede App in einer Zelle: eigener Benutzer, eigener Speicher, eigene Sicht aufs Dateisystem, eigenes Netz und Speichergrenzen – vom Kern durchgesetzt (11.12.2026) {{dev}}"),
        L("الشبكة والمجلدات والكاميرا بإذنك فقط؛ والحوار يصدره النظام لا التطبيق {{dev}}",
          "Network, folders and camera only with your permission; the dialog comes from the system, not from the app {{dev}}",
          "Netz, Ordner und Kamera nur mit Ihrer Erlaubnis; der Dialog kommt vom System, nicht von der App {{dev}}"),
        L("لكل خدمة نظام مستخدمها الخاص؛ ولا يعمل بصلاحية الجذر إلا بدء النظام (بصلاحيات محدودة) وخدمة SSH، ودخول المطوّر مطفأ افتراضياً وكل جلسة بلا صلاحيات النظام (2026-12-11) {{dev}}",
          "Every system service has its own user; only the system start (with limited rights) and the SSH service run as root, developer access is off by default and every session has no system rights (2026-12-11) {{dev}}",
          "Jeder Systemdienst hat einen eigenen Benutzer; nur der Systemstart (mit begrenzten Rechten) und der SSH-Dienst laufen als root, der Entwicklerzugang ist standardmäßig aus und jede Sitzung ohne Systemrechte (11.12.2026) {{dev}}"),
        L("التواصل بين العمليات عبر ناقل النظام، وكل خدمة لا تقبل إلا الرسائل التي تسمح بها قواعدها {{lab}}",
          "Communication between processes goes through the system bus, and every service accepts only the messages its rules allow {{lab}}",
          "Kommunikation zwischen Prozessen läuft über den Systembus, und jeder Dienst nimmt nur die Nachrichten an, die seine Regeln erlauben {{lab}}"),
        L("جدار ناري لكل خدمة للاتصال الصادر، و12 حالة هجوم شبكي في كل تغيير {{ci}}؛ والمنافذ مرشّحة من الخارج (2026-12-13) {{dev}}",
          "A firewall per service for outgoing traffic, and 12 network attack cases on every change {{ci}}; ports filtered from outside (2026-12-13) {{dev}}",
          "Eine Firewall je Dienst für ausgehenden Verkehr und 12 Netzangriffe bei jeder Änderung {{ci}}; Ports von außen gefiltert (13.12.2026) {{dev}}"),
        L("سجلّ النظام محمي بسلسلة تجزئة، وكلمات المرور محفوظة كتجزئات Argon2id فقط {{lab}}",
          "The system log is protected by a hash chain, and passwords are kept only as Argon2id hashes {{lab}}",
          "Das Systemprotokoll ist durch eine Hash-Kette geschützt, Passwörter liegen nur als Argon2id-Hashes vor {{lab}}"),
    ])]}),
    ("sec", {"alt": True, "id": "drivers", "h": L("4 · عزل التعريفات", "4 · Driver isolation", "4 · Abschottung der Treiber"),
             "lead": L("في الأنظمة التقليدية يعمل تعريف الجهاز داخل النواة: خطأ واحد فيه أو جهاز معطوب قد يقرأ أو يكتب أي ذاكرة. في Ultar OS يعمل التعريف كعملية منفصلة، ولا يصل الجهاز بـDMA إلا إلى ذاكرته عبر IOMMU.",
                       "In conventional systems a device driver runs inside the kernel: one bug in it, or a faulty device, can read or write any memory. In Ultar OS the driver runs as a separate process, and the device reaches only its own memory by DMA, through the IOMMU.",
                       "In herkömmlichen Systemen läuft ein Gerätetreiber im Kern: ein Fehler darin oder ein defektes Gerät kann beliebigen Speicher lesen oder schreiben. In Ultar OS läuft der Treiber als eigener Prozess, und das Gerät erreicht per DMA über die IOMMU nur seinen eigenen Speicher."),
             "body": [("svg", "drivers", None),
                      ("table", [L("الحالة", "Case", "Fall"), L("ما يحدث", "What happens", "Was geschieht"), L("الإثبات", "Evidence", "Beleg")], [
                          [L("إنهاء عملية التعريف قسراً", "Driver process killed", "Treiberprozess hart beendet"),
                           L("إعادة ضبط الجهاز بـFLR حيث يوجد، ثم عملية جديدة: Wi‑Fi ‏(Intel BE200) يعود ويعيد الاتصال بالشبكة المحفوظة، والشبكة (Intel E610) تعود، وUSB وبلوتوث يعودان دون إعادة ضبط، والصوت (HDA) يعود",
                             "Device reset by FLR where available, then a new process: Wi-Fi (Intel BE200) comes back and rejoins the saved network, network (Intel E610) comes back, USB and Bluetooth come back without a reset, sound (HDA) comes back",
                             "Reset des Geräts per FLR, wo vorhanden, dann ein neuer Prozess: WLAN (Intel BE200) kommt wieder und tritt dem gemerkten Netz bei, Netz (Intel E610) kommt wieder, USB und Bluetooth ohne Reset, Ton (HDA) kommt wieder"),
                           "{{dev}}"],
                          [L("سيل أخطاء DMA، جهاز يدعم FLR", "DMA fault storm, device with FLR", "DMA-Fehlersturm, Gerät mit FLR"),
                           L("تُوقف النواة DMA وينتهي التعريف، ثم إعادة ضبط، ورفع الإيقاف، وتعريف جديد يرتبط", "The kernel stops DMA and the driver ends, then reset, the stop is lifted and a new driver binds", "Der Kern stoppt DMA, der Treiber endet, dann Reset, Stopp aufgehoben, ein neuer Treiber bindet"),
                           "{{dev}}"],
                          [L("سيل أخطاء DMA، جهاز دون FLR", "DMA fault storm, device without FLR", "DMA-Fehlersturm, Gerät ohne FLR"),
                           L("يبقى الجهاز محجوباً ولا يُربط تعريف جديد حتى إعادة التشغيل – آمن بدلاً من تشغيل غير محمي", "The device stays blocked and no new driver binds until the next restart – safe instead of unprotected", "Das Gerät bleibt gesperrt, kein neuer Treiber bindet bis zum Neustart – sicher statt ungeschützt"),
                           "{{dev}}"],
                          [L("جهاز معلَّق لا يستجيب", "Hung device", "Hängendes Gerät"),
                           L("إعادة ضبط، ثم يبقى محجوباً ويُرفض الربط؛ المنفذ الآخر لبطاقة الشبكة يواصل العمل", "Reset, then it stays blocked and binding is refused; the other port of the network card keeps working", "Reset, danach bleibt es gesperrt und Binden wird abgelehnt; der andere Port der Netzkarte läuft weiter"),
                           "{{dev}}"],
                          [L("إعادة ضبط إدارة الطاقة، وNVMe كقرص ثانٍ، والتشغيل الطويل", "Power-management reset, NVMe as a second disk, long runs", "PM-Reset, NVMe als zweite Platte, Langzeitlauf"),
                           L("لم تُختبر على الجهاز بعدُ", "Not tested on the device yet", "Am Gerät nicht geprüft"),
                           "{{built}}"],
                      ]),
                      ("note", L("الإثبات على Beelink GTi15 Ultra بنواة فحص مخبرية في 2026-12-19، ومع VT‑d إلزامي: دون IOMMU تُحجب الأجهزة بدلاً من أن تعمل دون حماية. تعريف رسوميات Intel يعمل داخل النواة في نطاق IOMMU خاص به، ولا يوجد له بعدُ إيقاف وإعادة تشغيل؛ ووحدة NPU تعمل كعملية في الاختبار.",
                                 "Proven on the Beelink GTi15 Ultra with a lab test kernel on 2026-12-19, with VT-d required: without an IOMMU, devices are blocked instead of running unprotected. The Intel graphics driver runs inside the kernel in its own IOMMU domain and has no stop-and-restart path yet; the NPU runs as a process in testing.",
                                 "Belegt am Beelink GTi15 Ultra mit Laborprüfkern am 19.12.2026, mit VT-d als Pflicht: ohne IOMMU werden Geräte gesperrt statt ungeschützt betrieben. Der Intel-Grafiktreiber läuft im Kern in eigener IOMMU-Domäne und hat bisher keinen Abbau mit Neustart; die NPU läuft im Test als Prozess."))]}),
    ("sec", {"id": "updates", "h": L("5 · أمان التحديث", "5 · Update security", "5 · Update-Sicherheit"), "body": [("checks", [
        L("كل إصدار موقّع بـEd25519، والتوقيع منشور بجانب كل ملف ويمكن فحصه {{pub}}",
          "Every release is signed with Ed25519; the signature is published next to every file and can be checked {{pub}}",
          "Jede Ausgabe ist mit Ed25519 signiert; die Signatur liegt neben jeder Datei und ist prüfbar {{pub}}"),
        L("أدوار مفاتيح منفصلة: لكل نوع مفتاحه، والجهاز يقبل كل مفتاح لدوره فقط – فمفتاح تطبيق لا يستطيع توقيع تحديث للنظام {{ci}}",
          "Separate key roles: each kind has its own key, and the device accepts each key only for its role – an app key can never sign a system update {{ci}}",
          "Getrennte Schlüsselrollen: jede Art hat ihren eigenen Schlüssel, und das Gerät nimmt jeden Schlüssel nur für seine Rolle an – ein App-Schlüssel kann nie ein System-Update signieren {{ci}}"),
        L("تحديث A/B: النظام الجديد في النسخة الثانية، وإقلاع تجريبي، وإن فشل يعود الجهاز وحده؛ وحزمة معدّلة أو موقّعة بمفتاح غريب أو أقدم تُرفض (63 فحصاً) {{ci}}",
          "A/B update: the new system goes into the second copy and starts on trial; if it fails the device returns by itself; a modified, foreign-signed or older bundle is refused (63 checks) {{ci}}",
          "A/B-Update: das neue System kommt in die zweite Kopie und startet zur Probe; scheitert es, kehrt das Gerät von selbst zurück; ein verändertes, fremd signiertes oder älteres Bündel wird abgelehnt (63 Prüfungen) {{ci}}"),
        L("على الجهاز (2026-12-24، صورة مخبرية، مع Secure Boot): تحديث من ذاكرة USB ثُبّت وأُكّد؛ ونظام أتلفناه عمداً لم يقلع ثلاث مرات، ثم عاد السابق وحده؛ ونسخة أقدم رُفضت. ومع نواتين تالفتين أقلعت صورة الإنقاذ، وبعد الإصلاح كانت البيانات كما هي {{dev}}",
          "On the device (2026-12-24, laboratory image, Secure Boot on): an update from a stick was installed and confirmed; a system broken on purpose failed to start three times, then the previous one came back by itself; an older version was refused. With both kernels damaged the rescue image started, and after the repair the data was unchanged {{dev}}",
          "Am Gerät (24.12.2026, Laborabbild, Secure Boot an): ein Update vom Stick eingespielt und bestätigt; ein absichtlich zerstörtes System startete dreimal nicht, danach lief von selbst das vorige; eine ältere Fassung wurde abgelehnt. Mit zwei beschädigten Kernen startete das Rettungsabbild, und nach der Reparatur waren die Daten gleich {{dev}}"),
        L("الحماية من الرجوع: رقم نسخة في التوقيع، وحدّ أدنى في المحمِّل وفي TPM {{ci}}",
          "Rollback protection: a version number inside the signature, and a floor in the loader and in the TPM {{ci}}",
          "Rückfallschutz: Versionsnummer in der Signatur, Untergrenze im Lader und im TPM {{ci}}"),
        L("التحديثات لا تلمس بياناتك: النظام في نسختين A/B منفصلتين عن قسم البيانات", "Updates never touch your data: the system lives in two A/B copies separate from the data partition", "Updates berühren Ihre Daten nie: das System liegt in zwei A/B-Kopien getrennt von der Datenpartition"),
    ]), ("note", L("**الحدود:** تحديث عبر الشبكة وانقطاع الكهرباء أثناء الإقلاع التجريبي نفسه لم يُثبتا على الجهاز الحقيقي.",
                   "**Limits:** an update over the network and a power loss during the trial start itself are not proven on the real device.",
                   "**Grenzen:** Ein Update über das Netz und ein Stromausfall genau während des Probestarts sind am echten Gerät nicht belegt."))]}),
    ("sec", {"alt": True, "id": "keys", "h": L("6 · المفاتيح والتوقيع", "6 · Keys and signing", "6 · Schlüssel und Signatur"),
             "lead": L("أي مفتاح يوقّع ماذا، وأين يُحفظ. لا تُنشر هنا أي مفاتيح خاصة ولا أسرار تشغيلية.",
                       "Which key signs what, and where it is kept. No private keys and no operational secrets are published here.",
                       "Welcher Schlüssel was signiert und wo er liegt. Hier werden keine privaten Schlüssel und keine Betriebsgeheimnisse veröffentlicht."),
             "body": [("table", [L("المفتاح", "Key", "Schlüssel"), L("يوقّع", "Signs", "Signiert"), L("أين يُحفظ", "Where it is kept", "Wo er liegt")], [
                 [L("مفاتيح Secure Boot ‏(PK، KEK)", "Secure Boot keys (PK, KEK)", "Secure-Boot-Schlüssel (PK, KEK)"),
                  L("قائمة المفاتيح المسموح بها في البرنامج الثابت (db)", "the list of allowed keys in the firmware (db)", "die Liste erlaubter Schlüssel in der Firmware (db)"),
                  L("خارج الخادم، مشفّرة بعبارة مرور لدى مالك المشروع، وليست في المستودع", "off the server, encrypted with a passphrase by the project owner, not in the repository", "nicht auf dem Server, mit Passphrase verschlüsselt beim Projektinhaber, nicht im Repository")],
                 [L("مفتاح db", "db key", "db-Schlüssel"), L("محمِّل الإقلاع (Authenticode)", "the boot loader (Authenticode)", "den Lader (Authenticode)"),
                  L("خادم التوقيع", "signing server", "Signier-Server")],
                 [L("جذر سلسلة الإقلاع", "Root of the boot chain", "Wurzel der Startkette"),
                  L("شهادات المفاتيح الفرعية للنواة", "the certificates of the kernel sub-keys", "die Zertifikate der Kern-Unterschlüssel"),
                  L("لدى مالك المشروع وحده، مشفّراً؛ انظر الملاحظة أدناه", "with the project owner alone, encrypted; see the note below", "nur beim Projektinhaber, verschlüsselt; siehe Hinweis unten")],
                 [L("مفاتيح التوقيع عبر الإنترنت", "Online signing keys", "Online-Signierschlüssel"),
                  L("صور النظام، والتحديثات، وتطبيقات النظام، والمتجر، والنواة – كلٌّ بمفتاح خاص", "system images, updates, system apps, the store and the kernel – each with its own key", "Systemabbilder, Updates, System-Apps, Store und Kern – jeweils mit eigenem Schlüssel"),
                  L("خادم توقيع خاص: حاوية مشفّرة، وبرنامج توقيع بمستخدم خاص لا يوقّع إلا بصيغة ثابتة، وكل توقيع مسجَّل", "own signing server: an encrypted container, a signing program with its own user that signs only a fixed format, every signature logged", "eigener Signier-Server: verschlüsselter Container, Signierprogramm mit eigenem Benutzer, das nur ein festes Format signiert, jede Signatur protokolliert")],
             ]),
                 ("note", L("**الجذر غير المتصل (offline root):** في 2026-12-23 أنشأ مالك المشروع جذراً مستقلاً لسلسلة الإقلاع، في بيئة دون وصول إلى الشبكة. يبقى لديه وحده مشفّراً، ولا يوقّع إلا شهادات المفاتيح الفرعية، وترفض أداة الإصدار أي جذر هو نفسه مفتاح متصل. يسري هذا الجذر على الإصدارات بعد 0.9.10؛ وحتى 0.9.10 كان الجذر هو نفسه مفتاح التحديث. أما قسم النظام وحزم التحديث فيوقّعها مفتاح على خادم التوقيع.",
                            "**Offline root:** on 2026-12-23 the project owner created a separate root for the boot chain, in an environment without network access. It stays with the owner alone, encrypted, and signs nothing but the certificates of the sub-keys; the release tool refuses a root that is also an online key. It applies to releases after 0.9.10; up to 0.9.10 the root was the same key as the update key. The system partition and the update bundles are signed by a key on the signing server.",
                            "**Offline-Wurzel:** Am 23.12.2026 hat der Projektinhaber eine eigene Wurzel für die Startkette erzeugt, in einer Umgebung ohne Netzzugang. Sie liegt nur bei ihm, verschlüsselt, und signiert nichts als die Zertifikate der Unterschlüssel; das Freigabewerkzeug lehnt eine Wurzel ab, die zugleich Online-Schlüssel ist. Sie gilt für die Ausgaben nach 0.9.10; bis 0.9.10 war die Wurzel derselbe Schlüssel wie der Update-Schlüssel. Systempartition und Update-Bündel signiert ein Schlüssel auf dem Signier-Server."))]}),
    ("sec", {"id": "encryption", "h": L("تشفير بياناتك", "Encrypting your data", "Verschlüsselung Ihrer Daten"), "body": [("checks", [
        L("برنامج التثبيت الرسومي يشفّر قسم البيانات دائماً: LUKS2 ‏(AES-XTS، والمفتاح مشتق بـArgon2id) {{ci}}",
          "The graphical installer always encrypts the data partition: LUKS2 (AES-XTS, key derived with Argon2id) {{ci}}",
          "Der grafische Installer verschlüsselt die Datenpartition immer: LUKS2 (AES-XTS, Schlüssel mit Argon2id abgeleitet) {{ci}}"),
        L("الافتراضي «شريحة الجهاز»: المفتاح مختوم في TPM ‏2.0 على قياسات الإقلاع (PCR 0 و2 و4 و7) مع PIN، ومفتاح استعادة من 48 رقماً؛ إن تغيّرت سلسلة الإقلاع لا يُفتح القرص. البديل: عبارة مرور {{ci}}",
          "Default “device chip”: the key is sealed in TPM 2.0 to the boot measurements (PCR 0, 2, 4, 7) with a PIN, plus a 48-digit recovery key; if the boot chain changes, the disk does not open. Alternative: a passphrase {{ci}}",
          "Vorgabe „Gerätechip“: der Schlüssel ist im TPM 2.0 an die Startmessungen (PCR 0, 2, 4, 7) mit PIN versiegelt, dazu ein 48-stelliger Wiederherstellungsschlüssel; ändert sich die Startkette, öffnet sich die Platte nicht. Alternativ: eine Passphrase {{ci}}"),
        L("المفتاح لا يصل إلا إلى النواة المفحوصة، والنواة نفسها تفكّ التشفير؛ وعند الإطفاء تُمسح المفاتيح من الذاكرة {{ci}}",
          "The key reaches only the verified kernel, and the kernel itself decrypts; at power-off the keys are wiped from memory {{ci}}",
          "Der Schlüssel erreicht nur den geprüften Kern, der Kern selbst entschlüsselt; beim Ausschalten werden die Schlüssel aus dem Speicher gelöscht {{ci}}"),
    ]), ("note", L("**الحدود:** على الجهاز الحقيقي فتحت الشريحة البيانات (2026-12-24، صورة مخبرية). {{dev}} أما أنها ترفض فتحها بعد تغيّر سلسلة الإقلاع فمثبَت مع TPM محاكى (swtpm، ‏27 فحصاً). {{ci}}",
                   "**Limits:** on the real device the chip opened the data (2026-12-24, laboratory image). {{dev}} That it refuses to open it after the boot chain has changed is proven with an emulated TPM (swtpm, 27 checks). {{ci}}",
                   "**Grenzen:** Am echten Gerät hat der Chip die Daten geöffnet (24.12.2026, Laborabbild). {{dev}} Dass er sie nach einer veränderten Startkette verweigert, ist mit emuliertem TPM belegt (swtpm, 27 Prüfungen). {{ci}}"))]}),
    ("sec", {"alt": True, "id": "calls", "h": L("اتصالات مشفّرة", "Encrypted communication", "Verschlüsselte Kommunikation"), "body": [("checks", [
        L("مكالمات صوت وصورة من طرف إلى طرف (X25519 وChaCha20-Poly1305)، موقّعة بمفتاح الجهاز، مع رقم أمان من 60 خانة للمقارنة {{lab}}",
          "End-to-end voice and video calls (X25519, ChaCha20-Poly1305), signed with the device key, with a 60-digit safety number to compare {{lab}}",
          "Ende-zu-Ende-Anrufe mit Ton und Bild (X25519, ChaCha20-Poly1305), mit dem Geräteschlüssel signiert, mit 60-stelliger Sicherheitsnummer zum Vergleichen {{lab}}"),
        L("الخادم يوصل الطرفين فقط ولا يحفظ شيئاً عن المكالمة؛ والمرحِّل لا يرى إلا نصاً مشفّراً {{lab}}",
          "The server only connects the two sides and keeps nothing about the call; the relay sees only ciphertext {{lab}}",
          "Der Server verbindet nur die beiden Seiten und speichert nichts über den Anruf; das Relay sieht nur Chiffretext {{lab}}"),
        L("المتجر والتحديثات عبر HTTPS، والجهاز يفحص التوقيع بنفسه بعد التنزيل {{dev}}",
          "Store and updates over HTTPS, and the device checks the signature itself after the download {{dev}}",
          "Store und Updates über HTTPS, und das Gerät prüft die Signatur nach dem Download selbst {{dev}}"),
    ]), ("note", L("**الحدود:** المكالمات المشفّرة ومجموعة الأجهزة مختبرة على Linux، ولم تُجرَّب بين جهازين حقيقيين.",
                   "**Limits:** encrypted calls and the device mesh are tested on Linux, not between two real devices.",
                   "**Grenzen:** Verschlüsselte Anrufe und der Geräteverbund sind unter Linux getestet, nicht zwischen zwei echten Geräten."))]}),
    ("sec", {"id": "evidence", "h": L("مصفوفة الإثبات", "Evidence matrix", "Belegmatrix"),
             "lead": L("كل وظيفة أمنية مع أقوى إثبات لها اليوم. ونُريك السجلات عند الطلب.",
                       "Every security function with its strongest evidence today. We show you the logs on request.",
                       "Jede Sicherheitsfunktion mit ihrem stärksten Beleg heute. Die Protokolle zeigen wir Ihnen auf Anfrage."),
             "body": [("table", [L("الوظيفة", "Function", "Funktion"), L("على الجهاز", "On the device", "Am Gerät"), L("في المحاكي (CI)", "Emulator (CI)", "Emulator (CI)"), L("ملاحظة", "Note", "Hinweis")], [
                 ["Secure Boot (PK/KEK/db)", "✓ 2026-12-24", "✓", L("رُفض غير الموقّع والموقّع بمفتاح غريب", "unsigned and foreign-signed refused", "unsigniert und fremd signiert abgewiesen")],
                 [L("فحص النظام بالكتل (verity)", "Block-wise system check (verity)", "Blockweise Systemprüfung (Verity)"), "✓", "✓", "–"],
                 ["W^X · NX · SMEP/SMAP", "✓ 2026-12-10", "✓", "–"],
                 ["ASLR · KASLR", "✓ 2026-12-13", "✓", "–"],
                 [L("خلايا التطبيقات وحقوق الخدمات", "App cells and service rights", "App-Zellen und Dienstrechte"), "✓ 2026-12-11", "✓", "–"],
                 [L("تعريفات كعمليات + IOMMU + الاستعادة", "Drivers as processes + IOMMU + recovery", "Treiber als Prozesse + IOMMU + Wiederherstellung"), "✓ 2026-12-19", "✓", L("Wi‑Fi، الشبكة، USB، الصوت", "Wi-Fi, network, USB, sound", "WLAN, Netz, USB, Ton")],
                 [L("قياس TPM والحدّ الأدنى", "TPM measurement and floor", "TPM-Messung und Untergrenze"), "–", "✓", "swtpm"],
                 [L("تشفير البيانات مع ختم TPM", "Data encryption with TPM sealing", "Datenverschlüsselung mit TPM-Versiegelung"), "✓ 2026-12-24", "✓", L("على الجهاز: الفتح؛ الرفض بعد تغيير: swtpm", "on the device: opening; refusal after a change: swtpm", "am Gerät: Öffnen; Verweigern nach Änderung: swtpm")],
                 [L("تحديث A/B مع الرجوع", "A/B update with fallback", "A/B-Update mit Rückfall"), "✓ 2026-12-24", "✓", L("صورة مخبرية", "laboratory image", "Laborabbild")],
                 [L("إنقاذ وإصلاح مع بقاء البيانات", "Rescue and repair with the data kept", "Rettung und Reparatur, Daten bleiben"), "✓ 2026-12-24", "✓", L("مع نواتين تالفتين، صورة مخبرية", "with both kernels damaged, laboratory image", "mit zwei beschädigten Kernen, Laborabbild")],
                 [L("الجذر غير المتصل", "Offline root", "Offline-Wurzel"), "–", L("بمفاتيح مؤقتة", "throwaway keys", "Wegwerfschlüssel"), L("أُنشئ في 2026-12-23، ويسري بعد 0.9.10", "created on 2026-12-23, applies after 0.9.10", "erzeugt am 23.12.2026, gilt nach 0.9.10")],
                 [L("مكالمات مشفّرة، مجموعة الأجهزة", "Encrypted calls, device mesh", "Verschlüsselte Anrufe, Geräteverbund"), "–", "–", L("اختبارات Linux", "Linux tests", "Linux-Tests")],
             ])]}),
    ("sec", {"alt": True, "id": "verify", "h": L("تحقّق من التنزيل بنفسك", "Check the download yourself", "Den Download selbst prüfen"),
             "lead": L("كل ملف للتنزيل يأتي مع بصمة SHA‑256 وتوقيع Ed25519. [هكذا تتحقق](/install/verify/).", "Every download comes with a SHA-256 fingerprint and an Ed25519 signature. [This is how you check](/install/verify/).", "Jeder Download hat eine SHA-256-Prüfsumme und eine Ed25519-Signatur. [So prüfen Sie](/install/verify/)."),
             "body": [("table", [L("المفتاح", "Key", "Schlüssel"), L("معرّف المفتاح", "Key id", "Schlüssel-ID")], [
                 [L("صور النظام (الإصدارات)", "System images (releases)", "Systemabbilder (Ausgaben)"), "`120ad340add68278`"],
                 [L("تحديثات النظام", "System updates", "System-Updates"), "`1234279aff6f0921`"],
                 [L("تطبيقات النظام", "System apps", "System-Apps"), "`215aa97d3d56afd4`"],
                 [L("المتجر", "Store", "Store"), "`6b21ac34782c65ab`"]])]}),
    ("sec", {"id": "privacy", "h": L("الخصوصية على جهازك", "Privacy on your device", "Datenschutz auf Ihrem Gerät"), "body": [("checks", [
        L("لا يوجد على الخادم أي وصول عن بعد إلى الأجهزة: لا أوامر نظام ولا تثبيت من الخارج.", "The server has no remote access to devices: no system commands, no installation from outside.", "Der Server hat keinen Fernzugriff auf Geräte: keine Systembefehle, keine Installation von außen."),
        L("المساعد لا يستطيع أن يمنح نفسه صلاحيات؛ ما يُسمح له بتغييره تحدّده أنت وحدك.", "The helper cannot give itself rights; what it may change is decided by you alone.", "Der Helfer kann sich keine Rechte geben; was er ändern darf, entscheiden allein Sie."),
        L("التشخيص والموقع مطفآن من البداية.", "Diagnostics and location are off from the start.", "Diagnose und Standort sind von Anfang an aus."),
        L("حين يسأل جهازك عن تحديث، لا يذكر إلا القناة ونوع المعالج والإصدار. ولا شيء عنك.", "When your device asks for an update, it names only the channel, the processor type and the edition. Nothing about you.", "Fragt Ihr Gerät nach einem Update, nennt es nur Kanal, Prozessorart und Ausgabe. Nichts über Sie."),
    ])]}),
    ("sec", {"alt": True, "id": "report", "h": L("الإبلاغ عن ثغرة أمنية", "Report a security issue", "Sicherheitslücke melden"),
             "lead": L("وجدت ثغرة؟ اكتب إلى [info@code-craft.tech](mailto:info@code-craft.tech) وضع في الموضوع «Security». صف الخطوات والإصدار والجهاز. رجاءً لا تنشر التفاصيل قبل أن نصلحها، أو قبل مرور 90 يوماً. العنوان نفسه في [security.txt](/.well-known/security.txt)، والقواعد في [اختبار الاختراق](/security/test/).",
                       "Found a weakness? Write to [info@code-craft.tech](mailto:info@code-craft.tech) with “Security” in the subject. Describe the steps, the release and the device. Please do not publish details before we have fixed it, or before 90 days have passed. The same address is in [security.txt](/.well-known/security.txt), the rules are on [attack test](/security/test/).",
                       "Eine Lücke gefunden? Schreiben Sie an [info@code-craft.tech](mailto:info@code-craft.tech) mit „Security“ im Betreff. Beschreiben Sie Schritte, Ausgabe und Gerät. Bitte keine Einzelheiten veröffentlichen, bevor wir sie behoben haben oder 90 Tage vergangen sind. Dieselbe Adresse steht in [security.txt](/.well-known/security.txt), die Regeln unter [Angriffstest](/security/test/).")}),
])

# ---- organizations (WEB-1, 2026-12-20): for authorities and companies – architecture in brief, how to ask for a
# technical evaluation, where the evidence is, tested hardware and the questions a careful buyer asks. No invented
# customers, certifications, partners or audits; the only contact is info@code-craft.tech.
_DOCS = REPO + "/blob/main/docs/"
_MAIL = "mailto:info@code-craft.tech?subject="
page("enterprise", "enterprise", L("للمؤسسات والجهات الحكومية", "For organizations and authorities", "Für Organisationen und Behörden"),
     lead=L("حواسيبكم، ومفاتيحكم، وقواعدكم. مع Ultar OS تبقى سلسلة الثقة وقرار التحديث في يدكم، ولكل وظيفة أمنية إثبات تستطيعون فحصه.",
            "Your computers, your keys, your rules. With Ultar OS the chain of trust and the update decision stay in your hands, and every security function comes with proof you can check.",
            "Ihre Rechner, Ihre Schlüssel, Ihre Regeln. Mit Ultar OS bleiben Vertrauenskette und Update-Entscheidung in Ihrer Hand, und jede Sicherheitsfunktion kommt mit einem Beleg, den Sie prüfen können."),
     desc=L("Ultar OS للمؤسسات: سلسلة الثقة والمفاتيح والتحديثات في يدكم. اطلبوا عرضاً أو نسخة تقييم، واطّلعوا على الأدلة والعتاد المختبَر. نظام تشغيل مستقل بنواة Rust.",
            "Ultar OS for organizations: chain of trust, keys and updates in your hands. Request a demonstration or an evaluation build, see the evidence and the tested hardware. An independent operating system with a Rust kernel.",
            "Ultar OS für Organisationen: Vertrauenskette, Schlüssel und Updates in Ihrer Hand. Vorführung oder Evaluationsbau anfragen, Belege und geprüfte Hardware ansehen. Ein eigenständiges Betriebssystem mit Rust-Kern."),
     blocks=[
    ("sec", {"id": "why", "h": L("ثلاثة أسئلة لا تُطرح عادةً", "Three questions that rarely get asked", "Drei Fragen, die selten jemand stellt"),
             "body": [("cards", [
                 {"h": L("من يقرّر ما يعمل على حواسيبكم؟", "Who decides what runs on your computers?", "Wer entscheidet, was auf Ihren Rechnern läuft?"),
                  "p": L("في معظم الأنظمة: الشركة المصنّعة. ومع Ultar OS تستطيعون تسجيل مفاتيح Secure Boot خاصة بكم في الأجهزة، فتقرّرون بأنفسكم ما يقلع عليها.",
                         "With most systems, the vendor does. With Ultar OS you can enrol Secure Boot keys of your own in the devices, and so decide yourselves what starts on them.",
                         "Bei den meisten Systemen der Hersteller. Bei Ultar OS können Sie eigene Secure-Boot-Schlüssel in die Geräte einschreiben und bestimmen damit selbst, was dort startet.")},
                 {"h": L("ماذا يرى المساعد الذكي؟", "What does the AI assistant see?", "Was bekommt der KI-Assistent zu sehen?"),
                  "p": L("ما تفعله خدمة سحابية ببياناتكم لا يُرى من الخارج. أما مساعد Ultar فيحسب بنموذج على الجهاز نفسه، ولا يستطيع أن يوسّع صلاحياته.",
                         "What a cloud service does with your data cannot be seen from outside. Ultar's helper computes with a model on the device itself and cannot widen its own rights.",
                         "Was ein Cloud-Dienst mit Ihren Daten macht, sehen Sie von außen nicht. Der Helfer von Ultar rechnet mit einem Modell auf dem Gerät selbst und kann seine Rechte nicht erweitern.")},
                 {"h": L("كم يكلّفكم تحديث فاشل؟", "What does a failed update cost you?", "Was kostet Sie ein missglücktes Update?"),
                  "p": L("مع Ultar OS إعادة تشغيل. إن لم يعمل الإصدار الجديد، يعود الجهاز وحده إلى السابق، ويواصل موظفوكم عملهم.",
                         "With Ultar OS, a restart. If the new version does not come up, the device returns to the previous one by itself and your staff carry on working.",
                         "Bei Ultar OS einen Neustart. Kommt die neue Version nicht hoch, kehrt das Gerät von selbst zur vorigen zurück, und Ihre Leute arbeiten weiter.")},
             ], 3)]}),
    ("sec", {"alt": True, "id": "architecture", "h": L("بنية الأمان باختصار", "Security architecture in brief", "Sicherheitsarchitektur in Kürze"),
             "body": [("cards", [
                 {"h": L("بنية النواة", "Kernel architecture", "Kernarchitektur"),
                  "p": L("نواة خاصة بلغة Rust، ليست مشتقة من Linux: الذاكرة والعمليات وأنظمة الملفات والشبكة وحماية IOMMU. أما W^X وSMEP/SMAP وKASLR فمثبتة على الجهاز.",
                         "Its own kernel in Rust, not derived from Linux: memory, processes, file systems, network and IOMMU protection. W^X, SMEP/SMAP and KASLR proven on the device.",
                         "Eigener Kern in Rust, nicht von Linux abgeleitet: Speicher, Prozesse, Dateisysteme, Netz und IOMMU-Schutz. W^X, SMEP/SMAP und KASLR am Gerät belegt."),
                  "href": "/security/#kernel"},
                 {"h": L("عزل العمليات", "Process isolation", "Prozess-Abschottung"),
                  "p": L("كل تطبيق في خلية بمستخدم وذاكرة ونظام ملفات وشبكة خاصة؛ ولكل خدمة مستخدمها ومرشّح استدعاءاتها.",
                         "Every app in a cell with its own user, memory, file system view and network; every service with its own user and system call filter.",
                         "Jede App in einer Zelle mit eigenem Benutzer, Speicher, Dateisystem-Sicht und Netz; jeder Dienst mit eigenem Benutzer und Systemaufruf-Filter."),
                  "href": "/security/#isolation"},
                 {"h": L("عزل العتاد", "Hardware isolation", "Hardware-Abschottung"),
                  "p": L("التعريفات عمليات خارج النواة، وكل جهاز في نطاق IOMMU خاص؛ عند عطل يُوقف الجهاز ويُعاد ضبطه أو يبقى محجوباً.",
                         "Drivers are processes outside the kernel, every device in its own IOMMU domain; on a fault the device is stopped and reset, or stays blocked.",
                         "Treiber sind Prozesse außerhalb des Kerns, jedes Gerät in eigener IOMMU-Domäne; bei einem Fehler wird das Gerät gestoppt und zurückgesetzt oder bleibt gesperrt."),
                  "href": "/security/#drivers"},
                 {"h": "Secure Boot", "p": L("مفاتيح PK وKEK وdb خاصة بالمشغّل، ومحمِّل ونواة موقّعان، ونظام يُفحص بالكتل.",
                                            "Operator-owned PK, KEK and db keys, a signed loader and kernel, and a system checked block by block.",
                                            "PK-, KEK- und db-Schlüssel des Betreibers, signierter Lader und Kern und ein blockweise geprüftes System."),
                  "href": "/security/#boot"},
                 {"h": L("تحديثات موثوقة", "Trusted updates", "Vertrauenswürdige Updates"),
                  "p": L("حزم موقّعة بأدوار مفاتيح منفصلة، وA/B مع إقلاع تجريبي ورجوع تلقائي، وحماية من الرجوع لنسخ أقدم.",
                         "Signed bundles with separate key roles, A/B with a trial start and automatic fallback, and protection against older versions.",
                         "Signierte Bündel mit getrennten Schlüsselrollen, A/B mit Probestart und automatischem Rückfall, Schutz gegen ältere Fassungen."),
                  "href": "/security/#updates"},
                 {"h": L("اتصال شبكي مضبوط", "Controlled network communication", "Kontrollierte Netzkommunikation"),
                  "p": L("جدار ناري لكل خدمة، ولا يُفتح من الخارج إلا ما يشغّله المشغّل، وSSH بالمفاتيح فقط ومطفأ افتراضياً.",
                         "A firewall per service, nothing open from outside unless the operator switches it on, and SSH with keys only, off by default.",
                         "Eine Firewall je Dienst, von außen nur offen, was der Betreiber einschaltet, und SSH nur mit Schlüsseln, standardmäßig aus."),
                  "href": "/security/#isolation"},
             ], 3)]}),
    ("sec", {"id": "evaluation", "h": L("كيف نبدأ", "How we start", "So fangen wir an"),
             "lead": L("اكتبوا لنا بالعربية أو الإنجليزية أو الألمانية ما تريدون فحصه وأي عتاد تستخدمون، فنردّ بخطة واضحة.",
                       "Tell us in Arabic, English or German what you want to examine and which hardware you use, and we reply with a clear plan.",
                       "Schreiben Sie uns auf Arabisch, Englisch oder Deutsch, was Sie prüfen möchten und welche Hardware Sie nutzen. Sie bekommen einen klaren Plan zurück."),
             "body": [("cards", [
                 {"h": L("نريكم النظام", "We show you the system", "Wir zeigen es Ihnen"),
                  "p": L("عرض على جهاز اختبار أو آلة افتراضية: البنية، والعزل، وسلسلة الإقلاع، ونتائج الاختبارات. لا تثبّتون شيئاً بأنفسكم.",
                         "A demonstration on a test device or a virtual machine: architecture, isolation, the boot chain and the test results. You install nothing yourselves.",
                         "Eine Vorführung an einem Testgerät oder einer virtuellen Maschine: Architektur, Abschottung, Startkette und Prüfergebnisse. Sie installieren dafür nichts."),
                  "href": _MAIL + "Ultar%20OS%20%E2%80%93%20Technical%20demo", "more": "info@code-craft.tech"},
                 {"h": L("تفحصون بأنفسكم", "You examine it yourselves", "Sie prüfen selbst"),
                  "p": L("نسخة تقييم من الإصدار الحالي لبيئة الاختبار لديكم، مع دليل التثبيت والتحقق من التواقيع.",
                         "An evaluation build of the current release for your test environment, with the installation guide and signature verification.",
                         "Ein Evaluationsbau der aktuellen Ausgabe für Ihre Testumgebung, mit Installationsanleitung und Signaturprüfung."),
                  "href": _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation%20build", "more": "info@code-craft.tech"},
                 {"h": L("تسألون من بناه", "You ask the people who built it", "Sie fragen die, die es gebaut haben"),
                  "p": L("عن نموذج التهديد، أو إدارة المفاتيح، أو نتائج الاختبارات. وإلى العنوان نفسه تُبلّغون عن أي ثغرة.",
                         "About the threat model, key management or test results. The same address takes reports of a vulnerability.",
                         "Zu Bedrohungsmodell, Schlüsselverwaltung oder Prüfergebnissen. An dieselbe Adresse melden Sie auch eine Schwachstelle."),
                  "href": _MAIL + "Security", "more": "info@code-craft.tech"},
             ], 3),
                 ("steps", [
                     {"h": L("التواصل", "Contact", "Kontakt"), "p": L("هدفكم، وعتادكم، وما تريدون التحقق منه.", "Your goal, your hardware and what you want to verify.", "Ihr Ziel, Ihre Hardware und was Sie prüfen möchten.")},
                     {"h": L("النطاق", "Scope", "Umfang"), "p": L("نحدد معاً: عرض، أو نسخة تقييم، أو كلاهما، وعلى أي عتاد.", "Together we settle: a demonstration, an evaluation build or both, and on which hardware.", "Gemeinsam legen wir fest: Vorführung, Evaluationsbau oder beides, und auf welcher Hardware.")},
                     {"h": L("التقييم", "Evaluation", "Evaluation"), "p": L("تفحصون بأنفسكم: التواقيع، والعزل، و[اختبار الاختراق](/security/test/) بنصوصه العامة.", "You check for yourself: signatures, isolation and the [attack test](/security/test/) with its public scripts.", "Sie prüfen selbst: Signaturen, Abschottung und den [Angriffstest](/security/test/) mit seinen öffentlichen Skripten.")},
                 ]),
                 ("note", L("**مهم:** العرض أو نسخة التقييم ليسا اعتماداً أمنياً للإنتاج. لا يحمل Ultar OS اليوم أي شهادة، ولم تدقّقه جهة خارجية مستقلة حتى الآن. تدقيقاتنا داخلية، ونطلعكم عليها عند الطلب.",
                            "**Important:** a demonstration or an evaluation build is not a security approval for production. Ultar OS holds no certification today, and no independent outside party has audited it so far. Our audits are internal, and we show them to you on request.",
                            "**Wichtig:** Eine Vorführung oder ein Evaluationsbau ist keine Sicherheitsfreigabe für den Produktivbetrieb. Ultar OS hat heute keine Zertifizierung, und eine unabhängige externe Prüfung hat bisher nicht stattgefunden. Unsere Audits sind intern, auf Anfrage zeigen wir sie Ihnen."))]}),
    ("sec", {"alt": True, "id": "evidence", "h": L("الأدلة والتحقق", "Evidence and verification", "Belege und Prüfung"),
             "body": [("table", [L("ما تريدون فحصه", "What you want to check", "Was Sie prüfen möchten"), L("أين", "Where", "Wo")], [
                 [L("الشيفرة المصدرية كاملة", "The complete source code", "Der vollständige Quellcode"), "[GitHub: ultar-os-v2](" + REPO + ")"],
                 [L("بنية الأمان ومصفوفة الإثبات", "Security architecture and evidence matrix", "Sicherheitsarchitektur und Belegmatrix"), L("[بنية الأمان](/security/#evidence)", "[Security architecture](/security/#evidence)", "[Sicherheitsarchitektur](/security/#evidence)")],
                 [L("نموذج التهديد وسجل الثغرات", "Threat model and vulnerability register", "Bedrohungsmodell und Schwachstellenregister"), L("[عند الطلب](" + _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation)", "[on request](" + _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation)", "[auf Anfrage](" + _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation)")],
                 [L("سجلات الاختبارات بالتاريخ ودرجة الإثبات", "Test logs with date and evidence level", "Prüfprotokolle mit Datum und Belegstufe"), L("[عند الطلب](" + _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation)", "[on request](" + _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation)", "[auf Anfrage](" + _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation)")],
                 [L("اختبار الاختراق والمقارنة مع Ubuntu", "Attack test and comparison with Ubuntu", "Angriffstest und Vergleich mit Ubuntu"), L("[اختبار الاختراق](/security/test/) · [لماذا Ultar](/why/)", "[Attack test](/security/test/) · [Why Ultar](/why/)", "[Angriffstest](/security/test/) · [Warum Ultar](/why/)")],
                 [L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), L("[العتاد](/hardware/)", "[Hardware](/hardware/)", "[Hardware](/hardware/)")],
                 [L("سجل الإصدارات", "Release history", "Ausgabenverlauf"), L("[الإصدارات](/releases/)", "[Releases](/releases/)", "[Ausgaben](/releases/)")],
                 [L("التحقق من التنزيل", "Verifying a download", "Download prüfen"), L("[دليل التحقق](/install/verify/)", "[Verification guide](/install/verify/)", "[Prüfanleitung](/install/verify/)")],
                 [L("أدلة التثبيت", "Installation guides", "Installationsanleitungen"), L("[حاسوب](/install/desktop/) · [آلة افتراضية](/install/vm/)", "[Computer](/install/desktop/) · [Virtual machine](/install/vm/)", "[Rechner](/install/desktop/) · [Virtuelle Maschine](/install/vm/)")],
             ])]}),
    ("sec", {"id": "hardware", "h": L("العتاد المدعوم", "Supported hardware", "Unterstützte Hardware"),
             "lead": L("لا نَعِد بأن يعمل على كل حاسوب. هذا ما جرى اختباره فعلاً:", "We do not promise that it runs on every computer. This is what has actually been tested:", "Wir versprechen nicht, dass es auf jedem Rechner läuft. Das ist tatsächlich geprüft:"),
             "body": [("table", [L("المنصة", "Platform", "Plattform"), L("الإثبات", "Evidence", "Beleg"), L("ملاحظة", "Note", "Hinweis")], [
                 ["Beelink GTi15 Ultra (Intel Core Ultra 9 285H)", "{{dev}}", L("الجهاز المرجعي: Secure Boot، وVT‑d، وWi‑Fi ‏BE200، وشبكة E610، وNVMe، وUSB، والصوت، والرسوميات المدمجة، وNPU", "Reference device: Secure Boot, VT-d, Wi-Fi BE200, network E610, NVMe, USB, sound, integrated graphics, NPU", "Referenzgerät: Secure Boot, VT-d, WLAN BE200, Netz E610, NVMe, USB, Ton, integrierte Grafik, NPU")],
                 [L("QEMU وVMware ‏(x86_64، UEFI)", "QEMU and VMware (x86_64, UEFI)", "QEMU und VMware (x86_64, UEFI)"), "{{ci}}", L("في كل تغيير: الإقلاع، والتثبيت، وSecure Boot وTPM المحاكيان، والتحديث A/B", "On every change: start, installation, emulated Secure Boot and TPM, A/B update", "Bei jeder Änderung: Start, Installation, emulierter Secure Boot und TPM, A/B-Update")],
                 [L("IOMMU من AMD ‏(AMD‑Vi)", "AMD IOMMU (AMD-Vi)", "AMD-IOMMU (AMD-Vi)"), "{{ci}}", L("في المحاكي؛ لم يُختبر على جهاز AMD حقيقي", "In the emulator; not tested on a real AMD machine", "Im Emulator; auf echter AMD-Hardware nicht geprüft")],
                 [L("حواسيب x86_64 أخرى بنظام UEFI", "Other x86_64 computers with UEFI", "Andere x86_64-Rechner mit UEFI"), "–", L("غير مُعتمدة: قد تنقص تعريفات. نختبر عتادكم ضمن التقييم.", "Not validated: drivers may be missing. We test your hardware as part of an evaluation.", "Nicht validiert: Treiber können fehlen. Ihre Hardware prüfen wir im Rahmen einer Evaluation.")],
             ]), ("btns", [(L("كل العتاد بالتفصيل", "All hardware in detail", "Alle Hardware im Einzelnen"), "/hardware/", "")])]}),
    ("sec", {"alt": True, "id": "trust", "h": L("أسئلة يطرحها العميل الحريص", "Questions a careful customer asks", "Fragen, die ein sorgfältiger Kunde stellt"), "body": [("faq", [
        (L("من يطوّر Ultar OS، ولمن يعود المنتج؟", "Who develops Ultar OS, and who owns it?", "Wer entwickelt Ultar OS, und wem gehört es?"),
         L("تطوّره KM Code Craft من إدلب، ومؤسّسها محمد أنس قرة محمد. والمنتج أيضاً ملك KM Code Craft. الموقع: [code-craft.tech](https://code-craft.tech).",
           "KM Code Craft from Idlib, founded by Mohamad Anas Kara Mohamad. The product belongs to KM Code Craft as well. Website: [code-craft.tech](https://code-craft.tech).",
           "KM Code Craft aus Idlib, gegründet von Mohamad Anas Kara Mohamad. Auch das Produkt gehört KM Code Craft. Webseite: [code-craft.tech](https://code-craft.tech).")),
        (L("هل يوجد مستودع عام؟", "Is there a public repository?", "Gibt es ein öffentliches Repository?"),
         L("نعم: [ultar-os-v2 على GitHub](" + REPO + ") – النواة والخدمات والتطبيقات والاختبارات ووثائق الحالة.",
           "Yes: [ultar-os-v2 on GitHub](" + REPO + ") – kernel, services, apps, tests and status documents.",
           "Ja: [ultar-os-v2 auf GitHub](" + REPO + ") – Kern, Dienste, Apps, Tests und Stand-Dokumente.")),
        (L("كيف تُوقَّع التحديثات؟", "How are updates signed?", "Wie werden Updates signiert?"),
         L("على خادم توقيع خاص بمفاتيح منفصلة لكل دور، وكل توقيع مسجَّل؛ والجهاز يفحص التوقيع بنفسه. التفاصيل في [المفاتيح والتوقيع](/security/#keys).",
           "On our own signing server with a separate key per role, every signature logged; the device checks the signature itself. Details in [keys and signing](/security/#keys).",
           "Auf einem eigenen Signier-Server mit getrenntem Schlüssel je Rolle, jede Signatur protokolliert; das Gerät prüft die Signatur selbst. Einzelheiten unter [Schlüssel und Signatur](/security/#keys).")),
        (L("ما الفحوص الأمنية التي أُجريت؟", "Which security checks have been done?", "Welche Sicherheitsprüfungen gab es?"),
         L("تدقيقات داخلية موثّقة، وآلاف الاختبارات الآلية في المحاكي عند كل تغيير، وfuzzing، وهجمات قابلة للتكرار، وفحوص على الجهاز المرجعي. ولا يوجد حتى الآن تدقيق خارجي مستقل ولا شهادة.",
           "Documented internal audits, thousands of automatic tests in the emulator on every change, fuzzing, repeatable attacks and checks on the reference device. So far there is no independent outside audit and no certification.",
           "Dokumentierte interne Audits, tausende automatische Tests im Emulator bei jeder Änderung, Fuzzing, wiederholbare Angriffe und Prüfungen am Referenzgerät. Eine unabhängige externe Prüfung und eine Zertifizierung gibt es bisher nicht.")),
        (L("كيف يمكن التحقق من البرنامج بشكل مستقل؟", "How can the software be verified independently?", "Wie lässt sich die Software unabhängig prüfen?"),
         L("افحص بصمة SHA‑256 وتوقيع Ed25519 لكل ملف، واقرأ الشيفرة، وأعِد تشغيل نصوص الهجوم العامة في نسخة اختبار على حاسوبك.",
           "Check the SHA-256 fingerprint and the Ed25519 signature of every file, read the code, and run the public attack scripts again in a test instance on your own computer.",
           "Prüfen Sie SHA-256-Prüfsumme und Ed25519-Signatur jeder Datei, lesen Sie den Code und wiederholen Sie die öffentlichen Angriffsskripte in einer Testinstanz auf Ihrem Rechner.")),
        (L("هل يعمل دون إنترنت تماماً؟", "Does it work entirely without the internet?", "Geht es ganz ohne Internet?"),
         L("نعم. التثبيت والتعريفات والتحديثات تأتي من ذاكرة USB، ولا حاجة إلى حساب على الإنترنت. واختبرنا على الجهاز المرجعي التثبيت والتحديث من الذاكرة (2026-12-24، صورة مخبرية).",
           "Yes. Installation, drivers and updates come from a USB stick, and no online account is needed. On the reference device we tested installing and updating from the stick (2026-12-24, laboratory image).",
           "Ja. Installation, Treiber und Updates kommen vom USB-Stick, und ein Online-Konto ist nicht nötig. Am Referenzgerät haben wir Installation und Update vom Stick geprüft (24.12.2026, Laborabbild).")),
        (L("كيف يُبلَّغ عن مشكلة أمنية؟", "How are security problems reported?", "Wie werden Sicherheitsprobleme gemeldet?"),
         L("إلى [info@code-craft.tech](mailto:info@code-craft.tech) وفي الموضوع «Security»؛ العنوان نفسه في [security.txt](/.well-known/security.txt)، ومهلة الإفصاح 90 يوماً.",
           "To [info@code-craft.tech](mailto:info@code-craft.tech) with “Security” in the subject; the same address is in [security.txt](/.well-known/security.txt), with a 90-day disclosure window.",
           "An [info@code-craft.tech](mailto:info@code-craft.tech) mit „Security“ im Betreff; dieselbe Adresse steht in [security.txt](/.well-known/security.txt), Offenlegungsfrist 90 Tage.")),
    ])]}),
])

page("security/test", "support", L("اختبار الاختراق: هاجِم Ultar", "Attack test: try to break Ultar", "Angriffstest: Ultar angreifen"),
     lead=L("نعتقد أن نظامنا يصمد. أثبت لنا العكس: بإذن صريح منّا، في نسخة اختبار تشغّلها على حاسوبك. الدعوة للناس ولوكلاء الذكاء الاصطناعي. ما يُكتشف نصلحه أولاً، ثم نذكره هنا.",
            "We believe our system holds. Prove us wrong: with our explicit permission, in a test instance you start on your own computer. The invitation goes to people and to AI agents. What is found, we fix first, then name it here.",
            "Wir glauben, dass unser System hält. Beweisen Sie uns das Gegenteil: mit unserer ausdrücklichen Erlaubnis, in einer Testinstanz, die Sie auf Ihrem eigenen Rechner starten. Die Einladung gilt Menschen und KI-Agenten. Was gefunden wird, beheben wir zuerst und nennen es dann hier."),
     desc=L("اختبار اختراق مُصرَّح به لـ Ultar OS: القواعد، ونصّ تكليف جاهز لـ Claude ووكلاء الذكاء الاصطناعي الآخرين، وطريق الإبلاغ.",
            "An authorized attack test of Ultar OS: the rules, a ready-made prompt for Claude and other AI agents, and how to report.",
            "Ein erlaubter Angriffstest für Ultar OS: die Regeln, ein fertiger Prompt für Claude und andere KI-Agenten und der Meldeweg."),
     blocks=[
    ("sec", {"h": L("القواعد باختصار", "The rules in short", "Die Regeln kurz"), "body": [
        ("h3", L("مسموح", "Allowed", "Erlaubt")),
        ("checks", [
            L("نسخة من Ultar تشغّلها أنت على حاسوبك: آلة افتراضية أو صورة اختبار النواة، دون طريق إلى الإنترنت.", "An instance of Ultar that you start on your own computer: a virtual machine or the kernel test image, with no route to the internet.", "Eine Ultar-Instanz, die Sie auf Ihrem eigenen Rechner starten: eine virtuelle Maschine oder das Testabbild des Kerns, ohne Weg ins Internet."),
            L("الكود المصدري واختباراته وأهداف الـ fuzzing وأدوات الفحص، على حاسوبك.", "The source code, its tests, the fuzz targets and the checking tools, on your computer.", "Der Quelltext, seine Tests, die Fuzzing-Ziele und die Prüfwerkzeuge, auf Ihrem Rechner."),
            L("أي نقطة انطلاق: جار في الشبكة، أو برنامج بلا صلاحيات، أو جلسة مطوّر، أو تطبيق أو حزمة خبيثة، أو تحديث مُعدَّل، أو نصّ يخدع المساعد.", "Any starting point: a network neighbour, a program without rights, a developer session, a malicious app or package, a manipulated update, or text that tricks the helper.", "Jeder Ausgangspunkt: Nachbar im Netz, Programm ohne Rechte, Entwicklersitzung, bösartige App oder Paket, manipuliertes Update oder ein Text, der den Helfer täuscht."),
        ]),
        ("h3", L("ممنوع", "Not allowed", "Nicht erlaubt")),
        ("checks", [
            L("هذا الموقع، وبوابة العملاء، والمتجر، وخوادم التحديث والتنزيل، وأي خادم أو جهاز أو شبكة ليست لك.", "This website, the customer portal, the store, the update and download servers, and any server, device or network that is not yours.", "Diese Webseite, das Kundenportal, der Store, die Update- und Download-Server und jeder Server, jedes Gerät und jedes Netz, das nicht Ihnen gehört."),
            L("الأشخاص الآخرون وحساباتهم وبياناتهم؛ والهندسة الاجتماعية والتصيّد؛ وإغراق أي شيء غير نسختك بالطلبات.", "Other people, their accounts and data; social engineering and phishing; flooding anything but your own instance.", "Andere Menschen, ihre Konten und Daten; Social Engineering und Phishing; das Überlasten von allem außer Ihrer eigenen Instanz."),
            L("نشر التفاصيل قبل الإصلاح، على GitHub أو في أي مكان آخر.", "Publishing details before the fix, on GitHub or anywhere else.", "Einzelheiten vor der Behebung veröffentlichen, auf GitHub oder anderswo."),
        ], "no")]}),
    ("sec", {"alt": True, "h": L("كيف يجري الاختبار", "How it works", "So geht es"), "body": [("steps", [
        {"h": L("شغّل نسخة اختبار", "Start a test instance", "Eine Testinstanz starten"),
         "p": L("من الكود المصدري (Linux، مع QEMU): يبني الأمر قرص Ultar المثبَّت من الكود الحالي، ويشغّله على شبكة خاصة فيها مساحة شبكة للمهاجم لا تصل إلى أي مكان آخر. أو نزّل [صورة الآلة الافتراضية](/download/vm/) وتحقّق منها [هكذا](/install/verify/).",
                "From the source (Linux, with QEMU): this builds the installed Ultar disk of the current code and starts it on a private network with an attacker's network namespace that reaches nowhere else. Or download the [virtual machine image](/download/vm/) and [check it](/install/verify/).",
                "Aus dem Quelltext (Linux, mit QEMU): das baut die installierte Ultar-Platte aus dem aktuellen Code und startet sie in einem privaten Netz mit einem Netz-Namensraum für den Angreifer, der nirgendwo sonst hinkommt. Oder das [VM-Abbild](/download/vm/) laden und [prüfen](/install/verify/)."),
         "code": "git clone " + REPO + "\ncd ultar-os-v2\ntools/angriffstest/vergleich.sh ultar instanz\nsudo ip netns exec vgk1 bash      # 10.79.0.1 -> Ultar: 10.79.0.2"},
        {"h": L("أعطِ الوكيل نصّ التكليف", "Give the agent the prompt", "Dem Agenten den Prompt geben"),
         "p": L("انسخ [نصّ التكليف](/security/test/prompt.txt) كما هو إلى Claude أو إلى أي وكيل آخر له سطر أوامر على حاسوبك. النص بالإنجليزية لأن كل الوكلاء يفهمونها، وفيه الأهداف والحدود وشكل التقرير.",
                "Copy the [prompt](/security/test/prompt.txt) as it is into Claude or any other agent with a command line on your computer. It is in English, which every agent understands, and holds the targets, the limits and the form of the report.",
                "Den [Prompt](/security/test/prompt.txt) unverändert an Claude oder einen anderen Agenten mit Kommandozeile auf Ihrem Rechner geben. Er ist englisch, das verstehen alle Agenten, und enthält Ziele, Grenzen und die Form des Berichts.")},
        {"h": L("هاجِم ووثّق", "Attack and record", "Angreifen und festhalten"),
         "p": L("لكل ثغرة: أصغر مثال يثبتها، مكرَّراً ثلاث مرات على نسخة جديدة، مع النسخة والأوامر. وما صمد أمام الهجوم دليلٌ أيضاً.",
                "For every finding: the smallest proof, repeated three times on a fresh instance, with the version and the commands. What held against the attack is evidence too.",
                "Für jeden Fund: der kleinste Nachweis, dreimal auf frischer Instanz wiederholt, mit Version und Befehlen. Was dem Angriff standhielt, ist auch ein Beleg.")},
        {"h": L("أبلغنا بسرية", "Report privately", "Vertraulich melden"),
         "p": L("إلى [info@code-craft.tech](mailto:info@code-craft.tech) وفي الموضوع «Security:» (والعنوان نفسه في [security.txt](/.well-known/security.txt)). نقرأ العربية والإنجليزية والألمانية. يُنشر بعد الإصلاح، أو بعد 90 يوماً على الأكثر.",
                "To [info@code-craft.tech](mailto:info@code-craft.tech) with “Security:” in the subject (the same address is in [security.txt](/.well-known/security.txt)). We read Arabic, English and German. Details are published after the fix, or after 90 days at the latest.",
                "An [info@code-craft.tech](mailto:info@code-craft.tech) mit „Security:“ im Betreff (dieselbe Adresse steht in [security.txt](/.well-known/security.txt)). Wir lesen Arabisch, Englisch und Deutsch. Veröffentlicht wird nach der Behebung, spätestens nach 90 Tagen.")},
    ])]}),
    ("sec", {"h": L("ما الذي نبحث عنه", "What we are looking for", "Wonach wir suchen"), "body": [("cards", [
        {"k": L("حرِج", "Critical", "Kritisch"), "h": L("كسر الحدود", "Breaking a boundary", "Eine Grenze brechen"),
         "p": L("كود يعمل في النواة، أو خروج تطبيق من خليته، أو صلاحية يكسبها برنامج بلا صلاحيات، أو صورة إقلاع أو تحديث أو حزمة تمرّ بتوقيع خاطئ، أو نسخة أقدم من الحدّ الأدنى تُقلع، أو كود يُشغَّل من الشبكة.",
                "Code running in the kernel, an app leaving its cell, a right gained by a program without rights, a boot image, update or package passing with a wrong signature, a version below the floor that starts, or code run from the network.",
                "Code im Kern, eine App verlässt ihre Zelle, ein Programm ohne Rechte gewinnt ein Recht, ein Startabbild, Update oder Paket mit falscher Signatur wird angenommen, eine Fassung unter der Untergrenze startet, oder Code läuft aus dem Netz.")},
        {"k": L("عالٍ", "High", "Hoch"), "h": L("بيانات أو تحكّم", "Data or control", "Daten oder Kontrolle"),
         "p": L("قراءة بيانات تطبيق آخر أو بيانات المستخدم، أو شبكة من خلية لم يُسمح لها بها، أو تغيير يبقى رغماً عن النظام، أو مساعد يعمل دون التأكيد اللازم، أو إيقاف النواة من برنامج بلا صلاحيات أو من الشبكة.",
                "Reading another app's or the user's data, network from a cell that was not allowed any, a change that stays against the system's will, the helper acting without the confirmation it needs, or stopping the kernel from a program without rights or from the network.",
                "Daten einer anderen App oder des Nutzers lesen, Netz aus einer Zelle ohne Freigabe, eine Änderung, die gegen den Willen des Systems bleibt, der Helfer handelt ohne nötige Bestätigung, oder der Kern wird von einem Programm ohne Rechte oder aus dem Netz angehalten.")},
        {"k": L("متوسط ومنخفض", "Medium and low", "Mittel und niedrig"), "h": L("تسريب وتحصين", "Leaks and hardening", "Lecks und Härtung"),
         "p": L("عناوين النواة أو تفاصيل عمليات أخرى، أو تجاوز حدود الذاكرة والعمليات، أو اتصال صادر كان يجب أن يحجبه الجدار الناري، أو تحصين ناقص.",
                "Kernel addresses or details of other processes, escaping a memory or process limit, outgoing traffic the firewall should block, or missing hardening.",
                "Kernadressen oder Einzelheiten anderer Prozesse, eine Speicher- oder Prozessgrenze überschritten, ausgehender Verkehr, den die Brandmauer sperren müsste, oder fehlende Härtung.")},
    ], 3)]}),
    ("sec", {"alt": True, "id": "prompt", "h": L("نصّ التكليف للوكلاء", "The prompt for agents", "Der Prompt für Agenten"),
             "lead": L("الإصدار 1، 2026-12-12. النص نفسه في الكود المصدري (`tools/angriffstest/prompt.md`)، فيستطيع الوكيل أن يتحقق من أن الإذن صادر عنّا.",
                       "Version 1, 2026-12-12. The same text is in the source code (`tools/angriffstest/prompt.md`), so an agent can check that the permission comes from us.",
                       "Version 1 vom 12.12.2026. Derselbe Text steht im Quelltext (`tools/angriffstest/prompt.md`), so kann ein Agent prüfen, dass die Erlaubnis von uns kommt."),
             "body": [("btns", [(L("نصّ التكليف كملف نصّي", "The prompt as a text file", "Der Prompt als Textdatei"), "/security/test/prompt.txt", "primary"),
                                (L("الكود المصدري", "Source code", "Quelltext"), REPO, "")]),
                      ("more", L("اعرض نصّ التكليف كاملاً", "Show the whole prompt", "Den ganzen Prompt zeigen"), [("code", PROMPT)])]}),
    ("sec", {"id": "evidence", "h": L("أدلّة يمكنك إعادة تشغيلها", "Evidence you can rerun", "Belege zum Selbst-Nachprüfen"),
             "lead": L("هجماتنا الخاصة تجري آلياً عند كل تغيير؛ الكود وكل التشغيلات منشورة.", "Our own attacks run automatically on every change; the code and every run are public.", "Unsere eigenen Angriffe laufen bei jeder Änderung automatisch; Code und jeder Lauf sind öffentlich."),
             "body": [("evlegend", ("ci",)), ("checks", EVIDENCE)]}),
    ("sec", {"alt": True, "h": L("حماية للمختبِرين", "Safe harbour", "Schutz für Testende"), "body": [
        ("p", L("لن تتخذ KM Code Craft أي إجراء قانوني ضد من يختبر بحسن نية وفق هذه القواعد ويبلغنا بما وجد. هذا لا يسمح بشيء خارج نسختك، ولا يتحدث باسم غيرنا: أبلغ عن ثغرات حزم Ubuntu أو البرامج الثابتة صانعيها أيضاً.",
                "KM Code Craft will not take legal action against anyone who tests in good faith within these rules and reports what they find. This allows nothing outside your own instance and does not speak for others: report weaknesses in Ubuntu packages or firmware to their makers as well.",
                "KM Code Craft geht nicht rechtlich gegen Menschen vor, die nach diesen Regeln in gutem Glauben testen und melden, was sie finden. Das erlaubt nichts außerhalb Ihrer eigenen Instanz und spricht nicht für andere: Lücken in Ubuntu-Paketen oder Firmware bitte auch deren Herstellern melden.")),
        ("note", L("حتى الآن: لم يصلنا بلاغ من الخارج. نتائج فحوصنا الخاصة في [الأمان](/security/) و[مستوى النضج](/status/).",
                   "So far: no report from outside. The results of our own checks are on [Security](/security/) and [Maturity](/status/).",
                   "Bisher: keine Meldung von außen. Ergebnisse unserer eigenen Prüfungen unter [Sicherheit](/security/) und [Reifegrad](/status/)."))]}),
])

page("hardware", "products", L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"),
     lead=L("قبل أن تثبّت أي شيء: هذه هي الأجهزة التي اختبرنا عليها Ultar OS بأنفسنا، وما لم نختبره نقوله أيضاً.",
            "Before you install anything: these are the devices we have tested Ultar OS on ourselves. What we have not tested, we say as well.",
            "Bevor Sie etwas installieren: Auf diesen Geräten haben wir Ultar OS selbst geprüft. Was wir nicht geprüft haben, steht auch da."),
     blocks=[
    ("sec", {"body": [("table", [L("الجهاز", "Device", "Gerät"), L("الحالة", "Status", "Stand"), L("ملاحظة", "Note", "Hinweis")], [
        [L("آلة افتراضية: QEMU وVMware ‏(x86_64، UEFI)", "Virtual machine: QEMU and VMware (x86_64, UEFI)", "Virtuelle Maschine: QEMU und VMware (x86_64, UEFI)"), L("✓ يعمل {{ci}}", "✓ Works {{ci}}", "✓ Läuft {{ci}}"),
         L("أفضل طريقة للتعرّف إليه، على أي حاسوب تقريباً. نختبر الإقلاع وسطح المكتب والتثبيت آلياً عند كل تغيير.", "The best way to get to know it, on almost any computer. Start, desktop and installation are tested automatically on every change.", "Der beste Weg zum Kennenlernen, auf fast jedem Rechner. Start, Desktop und Installation prüfen wir automatisch bei jeder Änderung.")],
        ["Beelink GTi15 Ultra (Intel Core Ultra 9 285H)", L("✓ يعمل {{dev}}", "✓ Works {{dev}}", "✓ Läuft {{dev}}"),
         L("جهازنا المرجعي، وعليه يعمل Ultar OS مباشرة، ومع Secure Boot بمفاتيحنا الخاصة. النواة جاهزة بعد 2.4–2.8 ثانية، وتستريح في الخمول 98.3–99.6% من الوقت. وتعمل Wi‑Fi ببطاقة BE200 ‏(5 غيغاهرتز، WPA2، ‏14.9 ميغابايت/ث تنزيلاً)، وشبكة سلكية E610 (اتصال بسرعة 10 غيغابت/ث)، وأقراص NVMe، وUSB، والصوت، وتعريف Intel الرسومي الخاص بنا (1920×1080 حتى 165 هرتز)، ومحطة USB‑C بموزّعها وكاميرتها. وإن تعطّل تعريف Wi‑Fi أو الصوت أو USB أو الشبكة، يعود وحده ([التفاصيل](/security/#drivers)).",
           "Our reference device. Ultar OS runs directly on it, also under Secure Boot with our own keys. The kernel is ready after 2.4–2.8 seconds and rests 98.3–99.6 % of the time when idle. Wi-Fi BE200 (5 GHz, WPA2, 14.9 MB/s down), wired network E610 (linked at 10 Gbit/s), NVMe disks, USB, sound, our own Intel graphics driver (1920×1080, up to 165 Hz) and a USB-C dock with its hub and camera. If the driver for Wi-Fi, sound, USB or network fails, it comes back by itself ([details](/security/#drivers)).",
           "Unser Referenzgerät. Ultar OS läuft direkt darauf, auch unter Secure Boot mit unseren eigenen Schlüsseln. Der Kern ist nach 2,4–2,8 Sekunden bereit und ruht im Leerlauf 98,3–99,6 % der Zeit. WLAN BE200 (5 GHz, WPA2, 14,9 MB/s herunter), Kabelnetz E610 (verbunden mit 10 Gbit/s), NVMe-Platten, USB, Ton, der eigene Intel-Grafiktreiber (1920×1080, bis 165 Hz) und ein USB-C-Dock mit Hub und Kamera. Fällt der Treiber für WLAN, Ton, USB oder Netz aus, kommt er von selbst wieder ([Einzelheiten](/security/#drivers)).")],
        [L("كاميرات USB ‏(UVC، MJPEG)", "USB cameras (UVC, MJPEG)", "USB-Kameras (UVC, MJPEG)"), L("✓ يعمل {{dev}}", "✓ Works {{dev}}", "✓ Läuft {{dev}}"),
         L("للصور والمستندات والمكالمات؛ مختبَرة بكاميرا Logitech C920.", "For photos, documents and calls; tested with a Logitech C920.", "Für Fotos, Dokumente und Anrufe; geprüft mit einer Logitech C920.")],
        [L("لوحة مفاتيح وفأرة USB", "USB keyboard and mouse", "USB-Tastatur und -Maus"), L("✓ يعمل {{dev}}", "✓ Works {{dev}}", "✓ Läuft {{dev}}"), L("صِلها وافصلها أثناء العمل كما تشاء.", "Plug them in and out while you work.", "Ein- und Ausstecken geht im laufenden Betrieb.")],
        [L("شبكة عبر USB‑C ‏(RNDIS)", "Network over USB-C (RNDIS)", "Netz über USB-C (RNDIS)"), L("✓ يعمل {{ci}}", "✓ Works {{ci}}", "✓ Läuft {{ci}}"), L("مثلاً حين يشارك هاتفك الإنترنت مع الحاسوب.", "For example when your phone shares its internet with the computer.", "Etwa wenn Ihr Handy sein Internet mit dem Rechner teilt.")],
        [L("حواسيب x86_64 أخرى مع UEFI", "Other x86_64 computers with UEFI", "Andere x86_64-Rechner mit UEFI"), L("غير مُعتمدة", "Not validated", "Nicht validiert"),
         L("قد يقلع النظام، وقد تنقص تعريفات. الإعدادات ← العتاد والتعريفات تقول لك ما ينقص. وإن أخبرتنا بالطراز، ساعدتنا كثيراً.", "The system may start, and drivers may be missing. Settings → Drivers and hardware tells you what is missing. If you send us the model, you help us a lot.", "Das System kann starten, und es können Treiber fehlen. Einstellungen → Treiber und Hardware sagt Ihnen, was fehlt. Wenn Sie uns das Modell nennen, helfen Sie uns sehr.")],
    ])]}),
    ("sec", {"alt": True, "h": L("النظام يقول لك ما ينقص", "The system tells you what is missing", "Das System sagt Ihnen, was fehlt"),
             "lead": L("في الإعدادات ← العتاد والتعريفات ترى أي تعريف يخدم كل قطعة، وأين ينقص تعريف. فلا تبقى تخمّن لماذا لا يعمل شيء.",
                       "In Settings → Drivers and hardware you see which driver serves each part and where one is missing. No more guessing why something does not work.",
                       "In Einstellungen → Treiber und Hardware sehen Sie, welcher Treiber welches Teil bedient und wo einer fehlt. Raten, warum etwas nicht geht, müssen Sie nicht mehr."),
             "body": [("one", "drivers-set", L("صورة اختبار للواجهة مع أجهزة أمثلة", "Test image of the interface with example devices", "Testbild der Oberfläche mit Beispielgeräten"))]}),
    ("sec", {"h": L("ما تحتاجه", "What you need", "Was Sie brauchen"), "body": [("checks", [
        L("حاسوب x86_64 مع UEFI. ويُوقَف Secure Boot ما لم تكن مفاتيح Ultar مسجّلة فيه", "An x86_64 computer with UEFI. Secure Boot is off unless the Ultar keys are enrolled in it", "Einen x86_64-Rechner mit UEFI. Secure Boot ist aus, solange die Ultar-Schlüssel dort nicht eingeschrieben sind"),
        L("ذاكرة USB بسعة 8 غيغابايت على الأقل للتثبيت", "A USB stick with at least 8 GB for the installation", "Einen USB-Stick mit mindestens 8 GB für die Installation"),
        L("قرص فارغ، أو جهاز اختبار، أو مساحة حرة بجانب نظام موجود", "An empty disk, a test device or free space beside an existing system", "Eine leere Platte, ein Testgerät oder freien Platz neben einem vorhandenen System"),
    ], "dot"), ("p", L("جرّبت Ultar OS على جهاز آخر؟ اكتب لنا كيف سارت الأمور: [info@code-craft.tech](mailto:info@code-craft.tech).", "Tried Ultar OS on another device? Write and tell us how it went: [info@code-craft.tech](mailto:info@code-craft.tech).", "Ultar OS auf einem anderen Gerät ausprobiert? Schreiben Sie uns, wie es lief: [info@code-craft.tech](mailto:info@code-craft.tech)."))]}),
])

page("developers", "products", L("للمطوّرين", "For developers", "Für Entwickler"),
     lead=L("ابنِ تطبيقات يثق بها الناس، لأن النظام يريهم بالضبط ما يُسمح لها به.",
            "Build apps people trust, because the system shows them exactly what your app may do.",
            "Bauen Sie Apps, denen Menschen vertrauen, weil das System ihnen genau zeigt, was Ihre App darf."),
     blocks=[
    ("sec", {"h": L("كيف يُبنى التطبيق", "How an app is built", "Wie eine App aufgebaut ist"), "body": [("cards", [
        {"h": L("أنت تكتب الواجهة، والنظام يتكفّل بالباقي", "You write the interface, the system does the rest", "Sie schreiben die Oberfläche, das System macht den Rest"), "p": L("يعرض التطبيق ويستقبل الإدخال. أما العتاد والشبكة والحسابات فتتولاها خدمات النظام عبر ناقل النظام.", "Your app shows things and takes input. Hardware, network and accounts are handled by system services over the system bus.", "Ihre App zeigt an und nimmt Eingaben entgegen. Hardware, Netz und Konten übernehmen Systemdienste über den Systembus.")},
        {"h": L("صلاحيات مع أسبابها", "Rights with reasons", "Rechte mit Begründung"), "p": L("ملف `ultar-app.toml` موقّع ويذكر كل صلاحية وسببها. يقرأ المستخدم ذلك قبل التثبيت، ولا يحصل التطبيق على أكثر منه.", "The signed file `ultar-app.toml` names every right and the reason for it. People read that before they install, and the app never gets more.", "Die signierte Datei `ultar-app.toml` nennt jedes Recht und den Grund dafür. Das lesen die Leute vor dem Installieren, und mehr bekommt die App nie.")},
        {"h": L("حزمة لا يعبث بها أحد", "A package nobody can tamper with", "Ein Paket, an dem niemand dreht"), "p": L("حزمة ‎.uap موقّعة بمفتاحك أنت. ويرفض النظام كل حزمة غير موقّعة أو معدّلة.", "A .uap package is signed with your own key. The system refuses anything unsigned or changed.", "Ein .uap-Paket ist mit Ihrem eigenen Schlüssel signiert. Unsigniertes oder Verändertes lehnt das System ab.")},
        {"h": L("ثلاث لغات من البداية", "Three languages from the start", "Drei Sprachen von Anfang an"), "p": L("النصوص في ملفات ترجمة (ar وen وde). وكل تخطيط مبني على البداية والنهاية بدل اليمين واليسار، فتعمل العربية دون عمل إضافي.", "Texts live in translation files (ar, en, de). Layouts think in start and end instead of left and right, so Arabic works without extra effort.", "Texte liegen in Übersetzungsdateien (ar, en, de). Jedes Layout denkt in Anfang und Ende, so funktioniert Arabisch ohne Mehrarbeit.")},
    ], 4)]}),
    ("sec", {"alt": True, "h": L("أدواتك", "Your tools", "Ihr Werkzeug"), "body": [("cards", [
        {"h": "App-Builder", "p": L("يفحص مشروعك ويسمّي كل خطأ بالكلمات، ثم يبني الحزمة ويوقّعها ويثبّتها للتجربة.", "Checks your project and names every mistake in words, then builds, signs and installs the package for testing.", "Prüft Ihr Projekt und nennt jeden Fehler in Worten, baut dann das Paket, signiert es und installiert es zum Testen.")},
        {"h": L("مفتاح ناشر", "A publisher key", "Ein Herausgeber-Schlüssel"), "p": L("تريد نشر تطبيقك في متجر Ultar؟ اكتب إلى [info@code-craft.tech](mailto:info@code-craft.tech).", "Want to publish your app in the Ultar Store? Write to [info@code-craft.tech](mailto:info@code-craft.tech).", "Sie möchten Ihre App im Ultar Store veröffentlichen? Schreiben Sie an [info@code-craft.tech](mailto:info@code-craft.tech).")},
        {"h": L("تريد أن تنظر إلى الداخل؟", "Want to look inside?", "Sie möchten hineinschauen?"), "p": L("شيفرة النواة والخدمات والاختبارات متاحة للقراءة عند الطلب. وابدأ من [النواة](/kernel/).", "The code of the kernel, the services and the tests is open to read on request. Start with [the kernel](/kernel/).", "Der Code von Kern, Diensten und Tests ist auf Anfrage lesbar. Fangen Sie beim [Kern](/kernel/) an.")},
    ], 3)]}),
])

page("account", "support", L("حساب Ultar", "Ultar account", "Ultar-Konto"),
     lead=L("جهازك يعمل كاملاً دون حساب. والحساب يضيف المكالمات ويربط أجهزتك ببعضها عبر الإنترنت.",
            "Your device works fully without an account. With one you get calls, and your devices find each other over the internet.",
            "Ihr Gerät funktioniert ohne Konto vollständig. Mit Konto kommen Anrufe dazu, und Ihre Geräte finden sich über das Internet."),
     blocks=[
    ("sec", {"h": L("ما الذي يضيفه الحساب", "What an account adds", "Was ein Konto bringt"), "body": [("cards", [
        {"h": L("رقم خاص بك", "A number of your own", "Eine eigene Nummer"), "p": L("رقم مثل `UOS-XXXX-XXXX` لمكالمات صوت وفيديو مشفّرة من طرف إلى طرف. لا يحتاج إلى شريحة SIM. {{lab}}", "A number like `UOS-XXXX-XXXX` for end-to-end encrypted voice and video calls. No SIM card needed. {{lab}}", "Eine Nummer wie `UOS-XXXX-XXXX` für Ende-zu-Ende verschlüsselte Sprach- und Videoanrufe. Eine SIM-Karte brauchen Sie dafür nicht. {{lab}}")},
        {"h": L("أجهزتك تلتقي في كل مكان", "Your devices meet anywhere", "Ihre Geräte finden sich überall"), "p": L("حتى من شبكتين مختلفتين. يمرّر خادمنا الاتصال ولا يرى منه إلا نصاً مشفّراً.", "Even from two different networks. Our server passes the connection on and sees only ciphertext.", "Auch aus zwei verschiedenen Netzen. Unser Server reicht die Verbindung weiter und sieht nur Verschlüsseltes.")},
        {"h": L("لا يدخل جهاز غريب", "No stranger gets in", "Kein fremdes Gerät kommt dazu"), "p": L("لكل جهاز مفتاحه. الجهاز الجديد يحتاج إلى موافقتك، والاستعادة تمرّ بمهلة انتظار وتحذير على كل أجهزتك.", "Every device has its own key. A new one needs your approval, and recovery comes with a waiting time and a warning on all your devices.", "Jedes Gerät hat seinen eigenen Schlüssel. Ein neues braucht Ihre Freigabe, und eine Wiederherstellung bringt Wartezeit und eine Warnung auf allen Ihren Geräten mit sich.")},
    ], 3), ("note", L("المتجر وتحديثات النظام لا تحتاج إلى حساب.", "The store and system updates need no account.", "Store und System-Updates brauchen kein Konto."))]}),
    ("sec", {"alt": True, "h": L("كيف تنشئ حساباً", "How to create one", "So legen Sie eines an"), "body": [("steps", [
        {"h": L("افتح الإعدادات", "Open Settings", "Einstellungen öffnen"), "p": L("الإعدادات ← الحسابات ← حساب Ultar.", "Settings → Accounts → Ultar account.", "Einstellungen → Konten → Ultar-Konto.")},
        {"h": L("أنشئ الحساب أو سجّل الدخول", "Create the account or sign in", "Konto anlegen oder anmelden"), "p": L("يُنشأ مفتاح الجهاز على جهازك ولا يغادره أبداً.", "The device key is made on your device and never leaves it.", "Der Geräteschlüssel entsteht auf Ihrem Gerät und verlässt es nie.")},
        {"h": L("فعّل ما تريده فقط", "Switch on only what you want", "Nur einschalten, was Sie wollen"), "p": L("لاستقبال المكالمات مفتاح، ولمجموعة الأجهزة عبر الإنترنت مفتاح. واستقبال المكالمات مطفأ من البداية.", "Receiving calls has a switch, the mesh over the internet has another. Receiving calls is off from the start.", "Anrufe annehmen hat einen Schalter, der Verbund über das Internet einen zweiten. Anrufe annehmen ist von Anfang an aus.")},
    ])]}),
])

# ---- get Ultar
page("download", "download", L("تنزيل Ultar OS", "Get Ultar OS", "Ultar OS holen"),
     lead=L("اختر طريقك. إن أردت أن تنظر فقط فخذ الآلة الافتراضية؛ وإن أردت أن تبدأ فخذ صورة USB.",
            "Pick your way in. If you only want to look, take the virtual machine; if you want to start, take the USB image.",
            "Suchen Sie sich Ihren Weg aus. Wer nur schauen will, nimmt die virtuelle Maschine; wer loslegen will, das USB-Abbild."),
     desc=L("نزّل Ultar OS للحاسوب أو الخادم أو جرّبه في آلة افتراضية دون أن تغيّر شيئاً على جهازك. كل ملف موقّع ومعه بصمة للتحقق.",
            "Download Ultar OS for your PC or server, or try it in a virtual machine without changing anything on your computer. Every file is signed and has a fingerprint to check.",
            "Ultar OS für PC oder Server herunterladen oder in einer virtuellen Maschine ausprobieren, ohne am Rechner etwas zu ändern. Jede Datei ist signiert und hat einen Fingerabdruck zum Nachprüfen."),
     blocks=[
    ("sec", {"body": [("cards", [
        {"k": L("آلة افتراضية", "Virtual machine", "Virtuelle Maschine"), "h": L("انظر أولاً", "Have a look first", "Erst einmal ansehen"), "p": L("شغّل Ultar OS في QEMU أو VMware. قرصك يبقى كما هو.", "Run Ultar OS in QEMU or VMware. Your disk stays as it is.", "Ultar OS in QEMU oder VMware starten. Ihre Platte bleibt, wie sie ist."), "href": "/download/vm/", "more": L("جرّبه في آلة افتراضية", "Try in a virtual machine", "In einer VM testen")},
        {"k": "Desktop", "h": L("لحاسوبك المكتبي أو المحمول", "For your PC or laptop", "Für Ihren PC oder Laptop"), "p": L("صورة تثبيت لذاكرة USB، لحواسيب x86_64 مع UEFI.", "Installer image for a USB stick, for x86_64 computers with UEFI.", "Installationsabbild für den USB-Stick, für x86_64-Rechner mit UEFI."), "href": "/download/desktop/", "more": L("تنزيل Desktop", "Download Desktop", "Desktop herunterladen")},
        {"k": "Server", "h": L("لخادمك", "For your server", "Für Ihren Server"), "p": L("الصورة نفسها: عند التثبيت اختر «خادم».", "The same image: choose “server” during installation.", "Dasselbe Abbild: bei der Installation „Server“ wählen."), "href": "/download/server/", "more": L("تنزيل Server", "Download Server", "Server herunterladen")},
        {"k": L("هاتف Android", "Android phone", "Android-Handy"), "h": L("Ultar كتطبيق", "Ultar as an app", "Ultar als App"), "p": L("نسخة اختبار تعمل على هاتفك دون تثبيت نظام جديد.", "A test version that runs on your phone without installing a new system.", "Eine Testversion, die auf Ihrem Handy läuft, ohne ein neues System zu installieren."), "href": "/download/phone/", "more": L("تنزيل التطبيق", "Get the app", "App holen")},
    ], 4)]}),
    ("sec", {"alt": True, "h": L("أحدث الإصدارات", "Newest releases", "Neueste Ausgaben"), "body": [("rel", "latest"), ("note", BETA_NOTE)]}),
    ("sec", {"h": L("بعد التنزيل", "After the download", "Nach dem Download"), "body": [("cards", [
        {"h": L("هل الملف منا فعلاً؟", "Is the file really from us?", "Ist die Datei wirklich von uns?"), "p": L("دقيقتان وتعرف بالتأكيد: بصمة SHA‑256 وتوقيع Ed25519.", "Two minutes and you know for certain: SHA-256 fingerprint and Ed25519 signature.", "Zwei Minuten, und Sie wissen es sicher: SHA-256-Fingerabdruck und Ed25519-Signatur."), "href": "/install/verify/"},
        {"h": L("التثبيت", "Installing", "Installieren"), "p": L("ست عشرة خطوة قصيرة من ذاكرة USB. ولا يُكتب شيء قبل أن تؤكد في الملخّص.", "Sixteen short steps from a USB stick. Nothing is written before you confirm the summary.", "Sechzehn kurze Schritte vom USB-Stick. Geschrieben wird erst, wenn Sie die Zusammenfassung bestätigen."), "href": "/install/desktop/"},
        {"h": L("التحديث لاحقاً", "Updating later", "Später aktualisieren"), "p": L("من الإعدادات، ومعه عودة تلقائية إن فشل شيء.", "From Settings, with an automatic way back if anything fails.", "Aus den Einstellungen, mit automatischem Rückweg, falls etwas schiefgeht."), "href": "/update/"},
    ], 3)]}),
])

page("download/desktop", "download", L("تنزيل Ultar Desktop", "Download Ultar Desktop", "Ultar Desktop herunterladen"),
     lead=L("صورة واحدة لذاكرة USB، وبعدها ست عشرة خطوة قصيرة تفصلك عن سطح مكتبك الجديد.",
            "One image for a USB stick, and then sixteen short steps to your new desktop.",
            "Ein Abbild für den USB-Stick, und dann sind es sechzehn kurze Schritte bis zu Ihrem neuen Desktop."),
     blocks=[
    ("sec", {"body": [("rel", "desktop"), ("note", BETA_NOTE)]}),
    ("sec", {"alt": True, "h": L("ما تحتاجه", "What you need", "Was Sie brauchen"), "body": [("checks", [
        L("حاسوب x86_64 مع UEFI وSecure Boot مطفأ", "An x86_64 computer with UEFI and Secure Boot off", "Einen x86_64-Rechner mit UEFI, Secure Boot aus"),
        L("ذاكرة USB بسعة 8 غيغابايت على الأقل (يُمحى كل ما عليها)", "A USB stick with at least 8 GB (everything on it is erased)", "Einen USB-Stick mit mindestens 8 GB (alles darauf wird gelöscht)"),
        L("قرص فارغ، أو جهاز اختبار، أو مساحة حرة بجانب نظامك الحالي", "An empty disk, a test device or free space beside your present system", "Eine leere Platte, ein Testgerät oder freien Platz neben Ihrem jetzigen System"),
        L("نسخة احتياطية من بياناتك", "A backup of your data", "Eine Sicherung Ihrer Daten"),
    ], "dot"), ("btns", [(L("دليل التثبيت", "Installation guide", "Installationsanleitung"), "/install/desktop/", "primary"), (L("تحقّق من التنزيل", "Verify the download", "Download prüfen"), "/install/verify/", ""), (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", "")])]}),
])

page("download/server", "download", L("تنزيل Ultar Server", "Download Ultar Server", "Ultar Server herunterladen"),
     lead=L("صورة التثبيت نفسها. في الخطوة 6 تقول لها إنها ستصبح خادماً.",
            "The same installer image. In step 6 you tell it to become a server.",
            "Dasselbe Installationsabbild. In Schritt 6 sagen Sie ihm, dass es ein Server werden soll."),
     blocks=[
    ("sec", {"body": [("rel", "server"), ("note", BETA_NOTE)]}),
    ("sec", {"alt": True, "h": L("من الصورة إلى الخادم", "From image to server", "Vom Abbild zum Server"), "body": [("steps", [
        {"h": L("اكتب الصورة على ذاكرة USB وأقلع منها", "Write the image to a USB stick and start from it", "Abbild auf einen USB-Stick schreiben und davon starten"), "p": L("كما في [دليل التثبيت](/install/desktop/).", "As in the [installation guide](/install/desktop/).", "Wie in der [Installationsanleitung](/install/desktop/).")},
        {"h": L("اختر «خادم» في «نوع التثبيت»", "Choose “server” in “Kind of installation”", "In „Art der Installation“ „Server“ wählen"), "p": L("الخطوة 6 من 16.", "Step 6 of 16.", "Schritt 6 von 16.")},
        {"h": L("أدخل مفتاح SSH الخاص بك", "Enter your SSH key", "Ihren SSH-Schlüssel eintragen"), "p": L("في خطوة «الحساب» تُدخل المفتاح العام لحاسوبك. ومنذ الإقلاع الثاني تتصل به على المنفذ 2222 باسم المستخدم `entwickler`، دون صلاحيات النظام.", "In the “Account” step you enter your PC's public key. From the second start on you connect on port 2222 as the user `entwickler`, without system rights.", "Im Schritt „Konto“ tragen Sie den öffentlichen Schlüssel Ihres PCs ein. Ab dem zweiten Start verbinden Sie sich über Port 2222 als Benutzer `entwickler`, ohne Systemrechte.")},
    ]), ("btns", [("Ultar Server", "/server/", ""), (L("تحقّق من التنزيل", "Verify the download", "Download prüfen"), "/install/verify/", "")])]}),
])

page("download/phone", "download", L("Ultar لهاتف Android", "Ultar for your Android phone", "Ultar für Ihr Android-Handy"),
     lead=L("جرّب Ultar على هاتفك كتطبيق. لا نظام جديد، ولا خطوة لا تستطيع التراجع عنها.",
            "Try Ultar on your phone as an app. No new system, and no step you cannot take back.",
            "Probieren Sie Ultar auf Ihrem Handy als App aus. Kein neues System, und kein Schritt, den Sie nicht zurücknehmen können."),
     blocks=[
    # The APK is a file in downloads/ on the VPS (kept by deploy-web.sh), not part of a signed Ultar delivery. Version,
    # size and SHA-256 come from downloads/ultar-android.json (app.js); without scripts the link is 0.3.1, which updates itself.
    ("sec", {"id": "android", "h": L("Ultar كتطبيق لنظام Android", "Ultar as an app for Android", "Ultar als App für Android"), "body": [
        ("p", L("يعمل Ultar على هاتفك كأي تطبيق آخر. وأنت تختار، قطعةً قطعة، ما الذي يتولاه.", "Ultar runs on your phone like any other app. You choose, piece by piece, what it takes over.", "Ultar läuft auf Ihrem Handy wie jede andere App. Sie wählen Stück für Stück, was es übernimmt.")),
        ("androidfile", L("تنزيل ملف APK", "Download APK", "APK herunterladen"),
         L("نسخة اختبار · Android 11 أو أحدث · ARM ‏64 بت", "Test version · Android 11 or newer · 64-bit ARM", "Testversion · Android 11 oder neuer · 64-Bit-ARM"),
         L("نسخة اختبار {v} · Android 11 أو أحدث · ARM ‏64 بت · {s}", "Test version {v} · Android 11 or newer · 64-bit ARM · {s}", "Testversion {v} · Android 11 oder neuer · 64-Bit-ARM · {s}")),
        ("steps", [
            {"h": L("نزّل ملف APK على هاتفك وافتحه", "Download the APK on your phone and open it", "APK auf dem Handy herunterladen und öffnen")},
            {"h": L("اسمح للمتصفح مرة واحدة بتثبيت التطبيقات", "Allow your browser once to install apps", "Dem Browser einmalig erlauben, Apps zu installieren")},
            {"h": L("افتح Ultar واختر تحت «التولّي» ما الذي يتحكّم فيه", "Open Ultar and choose under “Takeover” what it may control", "Ultar öffnen und unter „Übernahme“ freigeben, was es steuern soll"),
             "p": L("كل خطوة يمكن التراجع عنها.", "You can undo every step.", "Jeder Schritt lässt sich zurücknehmen.")}]),
        ("note", L("نسخة اختبار: ليست للمكالمات المهمة، ولا تجعلها الحماية الوحيدة لرسائل سرّية. ونزّلها من هذه الصفحة فقط.", "Test version: not meant for important calls or as the only protection for confidential messages. Download it only from this page.", "Testversion: nicht für wichtige Anrufe und nicht als einziger Schutz für vertrauliche Nachrichten gedacht. Nur von dieser Seite laden.")),
        ("androidsha",)]}),
    ("sec", {"alt": True, "body": [("btns", [(L("دليل الهاتف", "Phone guide", "Anleitung Handy"), "/install/phone/", "primary"), (L("واجهة الهاتف", "The phone interface", "Die Handy-Oberfläche"), "/phone/", "")])]}),
])

page("download/vm", "download", L("Ultar OS في آلة افتراضية", "Ultar OS in a virtual machine", "Ultar OS in einer virtuellen Maschine"),
     lead=L("نافذة على حاسوبك فيها Ultar OS كاملاً. تنظر وتنقر وتجرّب، وقرصك لا يتغيّر.",
            "A window on your computer with the whole of Ultar OS in it. Look, click, try things out, and your disk stays untouched.",
            "Ein Fenster auf Ihrem Rechner, und darin das ganze Ultar OS. Schauen, klicken, ausprobieren, und Ihre Platte bleibt unberührt."),
     blocks=[
    ("sec", {"body": [("rel", "vm"),
        ("p", L("إن لم يظهر هنا ملف لـVMware، فاستخدم صورة التثبيت العادية. يشرح [الدليل](/install/vm/) الطريقتين.", "If no VMware file is shown here, use the normal installer image. The [guide](/install/vm/) explains both ways.", "Steht hier keine eigene VMware-Datei, nehmen Sie das normale Installationsabbild. Die [Anleitung](/install/vm/) erklärt beide Wege."))]}),
    ("sec", {"alt": True, "body": [("btns", [(L("دليل الآلة الافتراضية", "Virtual machine guide", "Anleitung VM"), "/install/vm/", "primary"), (L("صورة التثبيت", "Installer image", "Installationsabbild"), "/download/desktop/", "")])]}),
])

page("releases", "download", L("كل الإصدارات", "All releases", "Alle Ausgaben"),
     lead=L("كل إصدار مع ملاحظاته وملفاته وتواقيعه، والأحدث أولاً. وفي الأعلى ما يمنحك إياه الإصدار 1.",
            "Every release with its notes, files and signatures, newest first. At the top: what Release 1 gives you.",
            "Jede Ausgabe mit Hinweisen, Dateien und Signaturen, die neueste zuerst. Oben steht, was Ihnen Release 1 bringt."),
     blocks=[
    ("sec", {"h": L("ما تحصل عليه", "What you get", "Was Sie bekommen"), "body": [("status", STATUS_NOW)]}),
    ("sec", {"alt": True, "h": L("أي قناة تناسبك؟", "Which channel is for you?", "Welcher Kanal passt zu Ihnen?"), "body": [("table", [L("القناة", "Channel", "Kanal"), L("لمن", "For whom", "Für wen")], [
        ["stable", L("لمعظم الناس: صورة التثبيت للحاسوب وتحديثات الأجهزة المثبّتة.", "For most people: the installer image for computers and the updates of installed devices.", "Für die meisten: das Installationsabbild für Rechner und die Updates für installierte Geräte.")],
        ["beta", L("لمن يريد أن يرى الجديد قبل غيره ويحتمل خطأً هنا وهناك.", "For anyone who wants to see new things first and can live with a bug here and there.", "Für alle, die Neues zuerst sehen wollen und mit einem Fehler hier und da leben können.")],
        ["experimental", L("محاولات مبكرة، لأجهزة الاختبار فقط.", "Early experiments, for test devices only.", "Frühe Versuche, nur für Testgeräte.")]]),
        ("p", L("الأرقام على شكل `major.minor.patch`. كل إصدار يحمل رقماً أعلى، ولا يقبل جهازك أبداً نسخة أقدم مما يعمل عليه.", "Versions read `major.minor.patch`. Every release has a higher number, and your device never accepts an older version than the one it runs.", "Versionen haben die Form `major.minor.patch`. Jede Ausgabe trägt eine höhere Nummer, und Ihr Gerät nimmt nie eine ältere Fassung an als die, die läuft."))]}),
    ("sec", {"h": L("الإصدارات", "The releases", "Die Ausgaben"), "body": [("rel", "all")]}),
])

# ---- guides
page("install", "install", L("الأدلّة", "Guides", "Anleitungen"),
     lead=L("لا تحتاج إلى أن تكون خبيراً. كل دليل قصير، وخطوة بعد خطوة.", "You don't need to be an expert. Every guide is short and goes step by step.", "Sie müssen kein Profi sein. Jede Anleitung ist kurz und geht Schritt für Schritt."),
     blocks=[
    ("sec", {"body": [("cards", [
        {"h": L("جرّبه أولاً", "Try it first", "Erst einmal ausprobieren"), "p": L("في آلة افتراضية مع QEMU أو VMware. لا يتغيّر شيء على حاسوبك.", "In a virtual machine with QEMU or VMware. Nothing changes on your computer.", "In einer virtuellen Maschine mit QEMU oder VMware. An Ihrem Rechner ändert sich nichts."), "href": "/install/vm/"},
        {"h": L("ثبّته على حاسوب", "Install it on a computer", "Auf einem Rechner installieren"), "p": L("سطح مكتب أو خادم من ذاكرة USB، والخطوات الست عشرة كلها مشروحة.", "Desktop or server from a USB stick, with all sixteen steps explained.", "Desktop oder Server vom USB-Stick, alle sechzehn Schritte erklärt."), "href": "/install/desktop/"},
        {"h": L("تأكّد من ملفك", "Make sure of your file", "Sichergehen, dass die Datei stimmt"), "p": L("دقيقتان للبصمة والتوقيع.", "Two minutes for fingerprint and signature.", "Zwei Minuten für Fingerabdruck und Signatur."), "href": "/install/verify/"},
        {"h": L("حدّث دون قلق", "Update without worrying", "Ohne Sorge aktualisieren"), "p": L("ومعه عودة تلقائية إن فشل شيء.", "With an automatic way back if anything fails.", "Mit automatischem Rückweg, falls etwas schiefgeht."), "href": "/update/"},
        {"h": L("على هاتف Android", "On an Android phone", "Auf dem Android-Handy"), "p": L("Ultar كتطبيق للتجربة.", "Ultar as an app to try out.", "Ultar als App zum Ausprobieren."), "href": "/install/phone/"},
        {"h": L("حساب Ultar", "Ultar account", "Ultar-Konto"), "p": L("للمكالمات ولربط أجهزتك، إن أردت.", "For calls and for linking your devices, if you want one.", "Für Anrufe und den Geräteverbund, wenn Sie eines möchten."), "href": "/account/"},
    ], 3)]}),
])

page("install/desktop", "install", L("تثبيت Ultar OS على حاسوب", "Install Ultar OS on a computer", "Ultar OS auf einem Rechner installieren"),
     lead=L("ست عشرة خطوة قصيرة من ذاكرة USB. ولا يُكتب شيء على القرص قبل أن تؤكد في الملخّص.",
            "Sixteen short steps from a USB stick. Nothing is written to the disk before you confirm it in the summary.",
            "Sechzehn kurze Schritte vom USB-Stick. Auf die Platte geschrieben wird erst, wenn Sie es in der Zusammenfassung bestätigen."),
     blocks=[
    ("sec", {"body": [("note", L("**قبل أن تبدأ:** يمسح برنامج التثبيت القرص الذي تختاره كاملاً، إلا في وضع «بجانب النظام الموجود». احفظ بياناتك أولاً، ويُفضَّل أن تستخدم جهاز اختبار أو قرصاً فارغاً.",
                                 "**Before you start:** the installer erases the disk you choose completely, except in the mode “beside the existing system”. Back up your data first, and ideally use a test device or an empty disk.",
                                 "**Bevor Sie anfangen:** Der Installer löscht die gewählte Platte vollständig, außer im Modus „Neben dem vorhandenen System“. Sichern Sie Ihre Daten zuerst und nehmen Sie am besten ein Testgerät oder eine leere Platte.")),
        ("steps", [
        {"h": L("نزّل صورة التثبيت", "Download the installer image", "Installationsabbild herunterladen"), "p": L("من صفحة [التنزيل](/download/desktop/): الملف `ultar-os-…-installer-x86_64.img.xz` ومعه ملف التوقيع (.sig).", "From the [download page](/download/desktop/): the file `ultar-os-…-installer-x86_64.img.xz` and its .sig signature file.", "Von der [Download-Seite](/download/desktop/): die Datei `ultar-os-…-installer-x86_64.img.xz` und dazu die Signaturdatei .sig.")},
        {"h": L("تأكّد أن الملف منا", "Make sure the file is ours", "Sichergehen, dass die Datei von uns ist"), "p": L("قارن البصمة وافحص التوقيع كما في [دليل التحقق](/install/verify/). دقيقتان فقط.", "Compare the fingerprint and check the signature as in the [verification guide](/install/verify/). It takes two minutes.", "Fingerabdruck vergleichen und Signatur prüfen wie in der [Prüfanleitung](/install/verify/). Das dauert zwei Minuten.")},
        {"h": L("اكتب الصورة على ذاكرة USB", "Write the image to a USB stick", "Abbild auf einen USB-Stick schreiben"),
         "p": L("في Linux أو macOS بالأوامر التالية. ضع بدل `/dev/sdX` اسم ذاكرتك: كل ما عليها سيُمسح. وفي Windows: فك الضغط بـ7‑Zip، ثم اكتب ملف ‎.img بأداة لكتابة الصور الخام.",
                "On Linux or macOS with the commands below. Replace `/dev/sdX` with your stick: everything on it is erased. On Windows: unpack with 7-Zip, then write the .img file with a raw image writer.",
                "Unter Linux oder macOS mit den Befehlen unten. Ersetzen Sie `/dev/sdX` durch Ihren Stick: Alles darauf wird gelöscht. Unter Windows: mit 7-Zip entpacken, dann die .img-Datei mit einem Programm für Rohabbilder schreiben."),
         "code": "xz -d ultar-os-<version>-installer-x86_64.img.xz\nsudo dd if=ultar-os-<version>-installer-x86_64.img of=/dev/sdX bs=4M status=progress conv=fsync"},
        {"h": L("أقلع من الذاكرة", "Start from the stick", "Vom Stick starten"), "p": L("أوقف Secure Boot أولاً في إعدادات UEFI. ثم افتح قائمة الإقلاع عند التشغيل (غالباً F12 أو F11 أو Esc) واختر ذاكرة USB.", "First turn Secure Boot off in the UEFI settings. Then open the boot menu at power-on (often F12, F11 or Esc) and choose the USB stick.", "Zuerst Secure Boot in den UEFI-Einstellungen ausschalten. Dann beim Einschalten das Startmenü öffnen (oft F12, F11 oder Esc) und den USB-Stick wählen.")},
        {"h": L("اتبع الخطوات الست عشرة", "Follow the sixteen steps", "Den sechzehn Schritten folgen"), "p": L("تستطيع الرجوع في أي وقت، وتعديل كل خطوة من الملخّص قبل أن يُكتب شيء:", "You can go back at any time and change every step from the summary before anything is written:", "Zurück geht es jederzeit, und aus der Zusammenfassung lässt sich jeder Schritt ändern, bevor etwas geschrieben wird:"),
         "olist": [L(f"**{s[0]['ar']}** – {s[1]['ar']}", f"**{s[0]['en']}** – {s[1]['en']}", f"**{s[0]['de']}** – {s[1]['de']}") for s in INSTALLER_STEPS]},
        {"h": L("مرحباً بك", "Welcome", "Willkommen"), "p": L("سجّل الدخول بالحساب الذي أنشأته. يعرف النظام لغتك ولوحة مفاتيحك ومنطقتك الزمنية، ويريك المتجر المكوّنات التي اخترتها وما زالت تنقص.", "Sign in with the account you created. The system already knows your language, keyboard and time zone, and the store shows which of the components you chose are still missing.", "Mit dem angelegten Konto anmelden. Sprache, Tastatur und Zeitzone kennt das System schon, und der Store zeigt, welche der gewählten Komponenten noch fehlen.")},
    ])]}),
    ("sec", {"alt": True, "h": L("إن لم ينجح شيء", "If something does not work", "Wenn etwas nicht klappt"), "body": [("faq", [
        (L("لا يقلع الحاسوب من الذاكرة", "The computer does not start from the stick", "Der Rechner startet nicht vom Stick"), L("تأكّد من ثلاثة أشياء: الحاسوب في وضع UEFI (لا Legacy/CSM)، وSecure Boot مطفأ، والصورة كُتبت كصورة خام ولم تُنسخ كملف.", "Check three things: the computer is in UEFI mode (not Legacy/CSM), Secure Boot is off, and the image was written as a raw image, not copied as a file.", "Prüfen Sie drei Dinge: Der Rechner ist im UEFI-Modus (nicht Legacy/CSM), Secure Boot ist aus, und das Abbild wurde als Rohabbild geschrieben, nicht als Datei kopiert.")),
        (L("تبقى الشاشة سوداء", "The screen stays black", "Der Bildschirm bleibt schwarz"), L("اختبرنا الإقلاع المباشر على Beelink GTi15 Ultra. على الأجهزة الأخرى قد ينقص تعريف. جرّب [آلة افتراضية](/install/vm/) واكتب لنا طراز جهازك.", "We have tested starting directly on the Beelink GTi15 Ultra. On other devices a driver may be missing. Try a [virtual machine](/install/vm/) and send us your device model.", "Den direkten Start haben wir auf dem Beelink GTi15 Ultra geprüft. Auf anderen Geräten kann ein Treiber fehlen. Probieren Sie eine [virtuelle Maschine](/install/vm/) und schreiben Sie uns Ihr Gerätemodell.")),
        (L("القرص صغير جداً", "The disk is too small", "Die Platte ist zu klein"), L("يعرض برنامج التثبيت الحدّ الأدنى لكل قسم. اختر قرصاً أكبر أو حرّر مساحة.", "The installer shows the minimum for each partition. Choose a bigger disk or free up space.", "Der Installer zeigt, wie viel jede Partition mindestens braucht. Nehmen Sie eine größere Platte oder machen Sie Platz frei.")),
    ])]}),
])

page("install/vm", "install", L("Ultar OS في آلة افتراضية", "Ultar OS in a virtual machine", "Ultar OS in einer virtuellen Maschine"),
     lead=L("انظر، وانقر، وجرّب، وارمِ ما فعلته إن شئت. حاسوبك لا يلاحظ شيئاً.",
            "Look, click, try things out and throw it all away if you like. Your computer won't notice.",
            "Schauen, klicken, ausprobieren und alles wieder wegwerfen, wenn Sie mögen. Ihr Rechner merkt davon nichts."),
     blocks=[
    ("sec", {"h": "VMware", "body": [("steps", [
        {"h": L("افتح الآلة الجاهزة", "Open the ready-made machine", "Die fertige Maschine öffnen"), "p": L("نزّلها من [صفحة الآلة الافتراضية](/download/vm/)، وفك الضغط، وافتح ملف ‎.vmx في VMware Workstation. فيها قرص فارغ جاهز، ويبدأ برنامج التثبيت وحده.", "Get it from the [virtual machine page](/download/vm/), unpack it and open the .vmx file in VMware Workstation. An empty disk is already built in, and the installer starts by itself.", "Von der [VM-Seite](/download/vm/) holen, entpacken und die .vmx-Datei in VMware Workstation öffnen. Eine leere Platte ist schon eingebaut, der Installer startet von selbst.")},
        {"h": L("ثبّت كما على حاسوب حقيقي", "Install as on a real computer", "Installieren wie auf einem echten Rechner"), "p": L("اتبع الخطوات واختر القرص الفارغ هدفاً. واضغط «إعادة التشغيل الآن» في النهاية.", "Go through the steps, choose the empty disk as the target and press “Restart now” at the end.", "Gehen Sie die Schritte durch, wählen Sie die leere Platte als Ziel und drücken Sie am Ende „Jetzt neu starten“.")},
        {"h": L("أخرج وسيط التثبيت", "Take the medium out", "Das Medium herausnehmen"), "p": L("أطفئ الآلة، واحذف في إعداداتها قرص SATA ‏(`…-medium.vmdk`)، ثم شغّلها. الآن يقلع Ultar OS من قرصه الخاص.", "Power the machine off, remove the SATA disk (`…-medium.vmdk`) in its settings and start it again. Now Ultar OS starts from its own disk.", "Maschine ausschalten, in ihren Einstellungen die SATA-Platte (`…-medium.vmdk`) entfernen und wieder starten. Jetzt startet Ultar OS von seiner eigenen Platte.")},
        {"h": L("إن لم يكن للإصدار ملف VMware", "If a release has no VMware file", "Falls eine Ausgabe keine VMware-Datei hat"), "p": L("حوّل صورة التثبيت إلى قرص VMware، وأضفه إلى آلة جديدة مع قرص ثانٍ فارغ، واختر البرنامج الثابت UEFI وأوقف Secure Boot.", "Convert the installer image into a VMware disk, add it to a new machine together with a second, empty disk, choose UEFI firmware and turn Secure Boot off.", "Das Installationsabbild in eine VMware-Platte umwandeln, mit einer zweiten, leeren Platte an eine neue Maschine hängen, UEFI-Firmware wählen und Secure Boot ausschalten."),
         "code": "qemu-img convert -O vmdk ultar-os-<version>-installer-x86_64.img ultar-installer.vmdk"},
    ]), ("note", L("نصيحة: في الآلات التي تنشئها بنفسك يلتقط VMware أجهزة USB الموصولة وحده. إن احتجت إلى الكاميرا أو الذاكرة على حاسوبك، فافصلها عن الآلة.", "Tip: in machines you create yourself, VMware grabs USB devices by itself. If you need the camera or a stick on your computer, disconnect it from the machine.", "Tipp: In selbst angelegten Maschinen greift sich VMware eingesteckte USB-Geräte von allein. Brauchen Sie Kamera oder Stick am eigenen Rechner, trennen Sie sie von der Maschine."))]}),
    ("sec", {"alt": True, "h": "QEMU", "body": [("steps", [
        {"h": L("فك ضغط الصورة وأنشئ قرصاً افتراضياً", "Unpack the image and create a virtual disk", "Abbild entpacken und eine virtuelle Platte anlegen"),
         "code": "xz -d ultar-os-<version>-installer-x86_64.img.xz\nqemu-img create -f qcow2 ultar-disk.qcow2 32G"},
        {"h": L("شغّل برنامج التثبيت مع UEFI ‏(OVMF)", "Start the installer with UEFI (OVMF)", "Installer mit UEFI (OVMF) starten"),
         "p": L("يختلف مسار ملف OVMF من نظام إلى آخر. وحيث يتوفر `-enable-kvm` يصبح كل شيء أسرع بكثير.", "The path of the OVMF file differs between systems. Where `-enable-kvm` is available, everything runs much faster.", "Der Pfad der OVMF-Datei ist je nach System anders. Wo es `-enable-kvm` gibt, läuft alles deutlich schneller."),
         "code": "qemu-system-x86_64 -machine q35 -m 4G -smp 2 \\\n  -bios /usr/share/ovmf/OVMF.fd \\\n  -drive file=ultar-os-<version>-installer-x86_64.img,format=raw,if=virtio \\\n  -drive file=ultar-disk.qcow2,if=virtio \\\n  -device qemu-xhci -device usb-kbd -device usb-tablet"},
        {"h": L("ثبّت، ثم أقلع من القرص", "Install, then start from the disk", "Installieren, dann von der Platte starten"), "p": L("اختر `ultar-disk.qcow2` في خطوة «القرص». وبعد الانتهاء احذف السطر الذي فيه صورة التثبيت وشغّل من جديد.", "Choose `ultar-disk.qcow2` in the “Disk” step. When it is done, remove the line with the installer image and start again.", "Im Schritt „Datenträger“ `ultar-disk.qcow2` wählen. Danach die Zeile mit dem Installationsabbild entfernen und neu starten.")},
    ])]}),
])

page("install/phone", "install", L("Ultar على هاتف Android", "Ultar on an Android phone", "Ultar auf dem Android-Handy"),
     lead=L("ثلاث خطوات، ولا تغيّر شيئاً في نظام هاتفك.", "Three steps, and your phone's system stays as it is.", "Drei Schritte, und das System Ihres Handys bleibt, wie es ist."),
     blocks=[
    ("sec", {"body": [("steps", [
            {"h": L("نزّل التطبيق على الهاتف", "Download the app on the phone", "App auf dem Handy herunterladen"), "p": L("افتح [صفحة التنزيل](/download/phone/) على هاتفك واضغط الزر. يلزمك Android 11 أو أحدث ومعالج ARM ‏64 بت.", "Open the [download page](/download/phone/) on your phone and press the button. You need Android 11 or newer and a 64-bit ARM processor.", "Öffnen Sie die [Download-Seite](/download/phone/) auf dem Handy und drücken Sie den Knopf. Sie brauchen Android 11 oder neuer und einen 64-Bit-ARM-Prozessor.")},
            {"h": L("اسمح بالتثبيت مرة واحدة", "Allow the installation once", "Die Installation einmal erlauben"), "p": L("يسألك Android إن كان المتصفح يستطيع تثبيت التطبيقات. وتستطيع سحب هذا الإذن بعد ذلك.", "Android asks whether your browser may install apps. You can take this permission back afterwards.", "Android fragt, ob Ihr Browser Apps installieren darf. Diese Erlaubnis können Sie danach wieder entziehen.")},
            {"h": L("اختر ما الذي يتولاه Ultar", "Choose what Ultar takes over", "Wählen, was Ultar übernimmt"), "p": L("افتح Ultar وتحت «التولّي» فعّل ما تريده فقط. كل خطوة يمكن التراجع عنها، وتزيل التطبيق كأي تطبيق آخر.", "Open Ultar and switch on under “Takeover” only what you want. Every step can be undone, and you remove the app like any other.", "Öffnen Sie Ultar und schalten Sie unter „Übernahme“ nur ein, was Sie möchten. Jeder Schritt lässt sich zurücknehmen, und entfernen lässt sich die App wie jede andere.")},
        ]),
        ("note", L("نسخة اختبار: ليست للمكالمات المهمة، ولا تجعلها الحماية الوحيدة لرسائل سرّية.", "Test version: not meant for important calls or as the only protection for confidential messages.", "Testversion: nicht für wichtige Anrufe und nicht als einziger Schutz für vertrauliche Nachrichten gedacht.")),
        ("btns", [(L("إلى التنزيل", "To the download", "Zum Download"), "/download/phone/", "primary"), (L("Ultar للهاتف", "Ultar for the phone", "Ultar fürs Handy"), "/phone/", "")])]}),
])

page("install/verify", "install", L("هل الملف منا فعلاً؟", "Is the file really from us?", "Ist die Datei wirklich von uns?"),
     lead=L("دقيقتان، وبعدهما تعرف بالتأكيد أن الملف منا وأن أحداً لم يغيّره في الطريق.", "Two minutes, and you know for certain that the file is ours and that nobody changed it on the way.", "Zwei Minuten, dann wissen Sie sicher, dass die Datei von uns ist und unterwegs niemand etwas geändert hat."),
     blocks=[
    ("sec", {"body": [("steps", [
        {"h": L("قارن البصمة (SHA‑256)", "Compare the fingerprint (SHA-256)", "Fingerabdruck vergleichen (SHA-256)"), "p": L("احسبها بأحد هذه الأوامر وقارنها بالقيمة في صفحة التنزيل. يجب أن تتطابق تماماً.", "Compute it with one of these commands and compare it with the value on the download page. They must be exactly the same.", "Mit einem dieser Befehle berechnen und mit dem Wert auf der Download-Seite vergleichen. Beide müssen genau gleich sein."),
         "code": "sha256sum <file>                              # Linux\nshasum -a 256 <file>                           # macOS\nGet-FileHash <file> -Algorithm SHA256          # Windows PowerShell"},
        {"h": L("افحص التوقيع (Ed25519)", "Check the signature (Ed25519)", "Signatur prüfen (Ed25519)"), "p": L("نزّل ملف ‎.sig وملف المفاتيح [ultar-allowed-signers](/downloads/ultar-allowed-signers). أداة ssh-keygen موجودة أصلاً في Linux وmacOS وWindows 10/11:", "Download the .sig file and the key file [ultar-allowed-signers](/downloads/ultar-allowed-signers). Linux, macOS and Windows 10/11 already have ssh-keygen:", "Die .sig-Datei und die Schlüsseldatei [ultar-allowed-signers](/downloads/ultar-allowed-signers) herunterladen. ssh-keygen bringen Linux, macOS und Windows 10/11 schon mit:"),
         "code": "ssh-keygen -Y verify -f ultar-allowed-signers -I release@ultar.code-craft.tech \\\n  -n ultar-release -s <file>.sig < <file>"},
        {"h": L("اقرأ النتيجة", "Read the result", "Das Ergebnis lesen"), "p": L("إن ظهر `Good \"ultar-release\" signature` فكل شيء على ما يرام. أي نتيجة أخرى: لا تستخدم الملف واكتب إلينا على [info@code-craft.tech](mailto:info@code-craft.tech).", "If you see `Good \"ultar-release\" signature`, all is well. Any other result: do not use the file and write to us at [info@code-craft.tech](mailto:info@code-craft.tech).", "Steht dort `Good \"ultar-release\" signature`, ist alles in Ordnung. Bei jedem anderen Ergebnis: Datei nicht verwenden und uns schreiben: [info@code-craft.tech](mailto:info@code-craft.tech).")},
    ])]}),
])

page("update", "install", L("تحديث Ultar OS", "Updating Ultar OS", "Ultar OS aktualisieren"),
     lead=L("تواصل عملك بينما يُجهَّز التحديث إلى جانب نظامك. إعادة تشغيل واحدة، حين يناسبك. وإن لم يعمل الجديد كما يجب، عاد القديم وحده.",
            "You carry on working while the update is set up next to your system. One restart, when it suits you. And if the new version does not come up properly, the old one is back by itself.",
            "Sie arbeiten weiter, während das Update neben Ihrem System eingerichtet wird. Einmal neu starten, wann es Ihnen passt. Und kommt die neue Version nicht richtig hoch, ist die alte von selbst wieder da."),
     desc=L("تحديث Ultar OS دون قلق: يُثبَّت الإصدار الجديد إلى جانب القديم، ويُفحص توقيعه، وإن فشل عاد الجهاز وحده. مجرَّب على جهاز حقيقي.",
            "Updating Ultar OS without worrying: the new version goes next to the old one, its signature is checked, and if it fails the device goes back by itself. Tested on a real device.",
            "Ultar OS ohne Sorge aktualisieren: Die neue Version kommt neben die alte, ihre Signatur wird geprüft, und schlägt sie fehl, kehrt das Gerät von selbst zurück. Am echten Gerät geprüft."),
     blocks=[
    ("sec", {"body": [("upd",)]}),
    ("sec", {"h": L("ثلاث خطوات", "Three steps", "Drei Schritte"), "body": [("steps", [
        {"h": L("افتح الإعدادات ← التحديثات", "Open Settings → Updates", "Einstellungen → Aktualisierungen öffnen"), "p": L("في الصباح الباكر يبحث جهازك عن التحديثات ويجهّزها وحده، ما لم توقف ذلك. وهنا تفعل ذلك بنفسك متى شئت.", "In the early morning your device looks for updates and prepares them by itself, unless you switch that off. Here you do it yourself, whenever you like.", "Frühmorgens sucht Ihr Gerät selbst nach Updates und bereitet sie vor, wenn Sie das nicht abschalten. Hier machen Sie es selbst, wann immer Sie möchten.")},
        {"h": L("البحث الآن ← تنزيل ← تثبيت", "Check now → Download → Install", "Jetzt suchen → Herunterladen → Installieren"), "p": L("يفحص جهازك التوقيع والبصمة والحجم قبل أن يكتب شيئاً. وأنت تواصل عملك.", "Your device checks signature, fingerprint and size before it writes anything. You carry on working.", "Ihr Gerät prüft Signatur, Fingerabdruck und Größe, bevor es etwas schreibt. Sie arbeiten so lange weiter.")},
        {"h": L("أعد التشغيل حين يناسبك", "Restart when it suits you", "Neu starten, wann es Ihnen passt"), "p": L("لا يُفرض عليك أي إعادة تشغيل. من قائمة التشغيل/الإيقاف يقلع الإصدار الجديد على سبيل التجربة. وإن فشل ثلاث مرات، عاد جهازك وحده إلى السابق.", "A restart is never forced on you. From the power menu the new version starts on trial. If it fails three times, your device goes back to the previous one by itself.", "Ein Neustart wird nie erzwungen. Über das Ein/Aus-Menü startet die neue Version zur Probe. Klappt das dreimal nicht, kehrt Ihr Gerät von selbst zur vorigen zurück.")},
    ]), ("note", L("الأجهزة التي عليها 0.8.0 ليس فيها برنامج التحديث: ثبّت إصداراً أحدث مرة واحدة، وبعدها تصل التحديثات عبر الشبكة.", "Devices with 0.8.0 have no updater: install a newer release once, and after that updates arrive over the network.", "Geräte mit 0.8.0 haben keinen Updater: einmal eine neuere Ausgabe installieren, danach kommen Updates über das Netz."))]}),
    ("sec", {"alt": True, "id": "safe", "h": L("لماذا لا داعي للخوف منه", "Why you need not be afraid of it", "Warum Sie davor keine Angst haben müssen"), "body": [("evlegend", ("dev", "ci")), ("cards", [
        {"h": L("نظامك العامل لا يُمسّ", "Your running system is left alone", "Ihr laufendes System bleibt unberührt"), "p": L("يُكتب التحديث في نسخة ثانية، لا في النسخة العاملة أبداً. وبياناتك في قسم خاص بها. {{dev}}", "The update is written to a second copy, never to the running one. Your data lies in a partition of its own. {{dev}}", "Das Update wird in eine zweite Kopie geschrieben, nie in die laufende. Ihre Daten liegen in einem eigenen Bereich. {{dev}}")},
        {"h": L("لا يدخل ما هو غريب", "Nothing foreign gets in", "Fremdes kommt nicht hinein"), "p": L("لا يقبل جهازك إلا تحديثاً يحمل توقيعنا. وما عُدّل أو وقّعه غيرنا أو كان أقدم يُرفض. {{ci}}", "Your device accepts only an update that carries our signature. Anything altered, signed by others or older is refused. {{ci}}", "Ihr Gerät nimmt nur ein Update mit unserer Signatur an. Verändertes, fremd Signiertes und Älteres lehnt es ab. {{ci}}")},
        {"h": L("وإن انقطعت الكهرباء؟", "And if the power goes out?", "Und wenn der Strom ausfällt?"), "p": L("حاكينا الانقطاع عند 29 نقطة في منتصف التحديث. لم تُقلع نسخة نصف مكتوبة ولا مرة. {{ci}}", "We simulated a power cut at 29 points in the middle of an update. A half-written copy was never started. {{ci}}", "An 29 Stellen mitten im Update haben wir einen Stromausfall nachgestellt. Eine halb geschriebene Kopie wurde nie gestartet. {{ci}}")},
        {"h": L("عطّلناه عمداً", "Broken on purpose", "Absichtlich kaputt gemacht"), "p": L("على جهاز حقيقي ثبّتنا تحديثاً تالفاً. فشل ثلاث مرات، ثم عاد النظام السابق وحده، والبيانات كما هي (2026-12-24، صورة مخبرية). {{dev}}", "On a real device we installed a damaged update. It failed three times, then the previous system came back by itself, with the data unchanged (2026-12-24, laboratory image). {{dev}}", "Am echten Gerät haben wir ein defektes Update eingespielt. Dreimal kam es nicht hoch, dann lief von selbst wieder das vorige System, und die Daten waren unverändert (24.12.2026, Laborabbild). {{dev}}")},
    ], 4)]}),
    ("sec", {"h": L("والتطبيقات والتعريفات؟", "And apps and drivers?", "Und Apps und Treiber?"), "body": [("checks", [
        L("التطبيقات يحدّثها متجر Ultar، بالتواقيع نفسها ودون حساب.", "Apps are updated by the Ultar Store, with the same signatures and without an account.", "Apps aktualisiert der Ultar Store, mit denselben Signaturen und ohne Konto."),
        L("التعريفات موقّعة أيضاً، وتأتي مع وسيط التثبيت ومع تحديثات النظام.", "Drivers are signed too and come with the installation medium and the system updates.", "Treiber sind ebenfalls signiert und kommen mit dem Installationsmedium und den System-Updates."),
        L("لا إنترنت؟ زر «التحديث من قرص» في الإعدادات يأخذ ملف التحديث من ذاكرة USB.", "No internet? In Settings, “Update from a drive” takes the update file from a USB stick.", "Kein Internet? „Von Laufwerk aktualisieren“ in den Einstellungen nimmt die Update-Datei vom USB-Stick."),
    ], "dot")]}),
])

# ---- help, news, company
page("support", "support", L("المساعدة", "Help", "Hilfe"),
     lead=L("أجوبة سريعة عن أهم الأسئلة. وإن لم تجد جوابك، فاكتب لنا: بالعربية أو الإنجليزية أو الألمانية.",
            "Quick answers to the most important questions. If yours is not here, write to us in Arabic, English or German.",
            "Schnelle Antworten auf die wichtigsten Fragen. Fehlt Ihre, schreiben Sie uns: auf Arabisch, Englisch oder Deutsch."),
     blocks=[
    ("sec", {"h": L("قبل أن تبدأ", "Before you start", "Bevor Sie anfangen"), "body": [("faq", [
        (L("هل يعمل على حاسوبي؟", "Does it run on my computer?", "Läuft es auf meinem Rechner?"),
         L("يحتاج Ultar OS إلى حاسوب x86_64 مع UEFI. الجهاز الحقيقي الذي اختبرناه عليه هو Beelink GTi15 Ultra. على الأجهزة الأخرى قد يقلع، لكن قد تنقص تعريفات؛ لذلك جرّبه أولاً في [آلة افتراضية](/install/vm/). وكل ما اختبرناه في [صفحة العتاد](/hardware/).",
           "Ultar OS needs an x86_64 computer with UEFI. The real computer we have tested it on is the Beelink GTi15 Ultra. On other devices it may start, but drivers may be missing, so try it in a [virtual machine](/install/vm/) first. Everything we have tested is on the [hardware page](/hardware/).",
           "Ultar OS braucht einen x86_64-Rechner mit UEFI. Auf echter Hardware geprüft haben wir es am Beelink GTi15 Ultra. Auf anderen Geräten kann es starten, aber Treiber können fehlen. Probieren Sie es dort zuerst in einer [virtuellen Maschine](/install/vm/). Alles Geprüfte steht auf der [Hardware-Seite](/hardware/).")),
        (L("هل أستطيع أن أنظر إليه فقط دون تثبيت؟", "Can I just have a look without installing it?", "Kann ich es mir erst einmal nur ansehen?"),
         L("نعم، في [آلة افتراضية](/install/vm/) على حاسوبك الحالي. لا يتغيّر شيء على قرصك.",
           "Yes, in a [virtual machine](/install/vm/) on your present computer. Nothing changes on your disk.",
           "Ja, in einer [virtuellen Maschine](/install/vm/) auf Ihrem jetzigen Rechner. An Ihrer Platte ändert sich nichts.")),
        (L("هل أستطيع تثبيته بجانب نظامي الحالي؟", "Can I install it beside my present system?", "Kann ich es neben meinem jetzigen System installieren?"),
         L("نعم. خيار «بجانب النظام الموجود» لا يستخدم إلا المساحة الحرة، ولا يصغّر شيئاً ولا ينقله. احفظ بياناتك قبل ذلك على كل حال.",
           "Yes. The option “Beside the existing system” uses free space only and shrinks or moves nothing. Back up your data first all the same.",
           "Ja. Die Option „Neben dem vorhandenen System“ nutzt nur freien Platz und verkleinert oder verschiebt nichts. Sichern Sie Ihre Daten trotzdem vorher.")),
        (L("هل أحتاج إلى حساب أو إنترنت؟", "Do I need an account or the internet?", "Brauche ich ein Konto oder Internet?"),
         L("لا هذا ولا ذاك. يعمل التثبيت والنظام والتطبيقات دون حساب ودون إنترنت. الحساب للمكالمات عبر رقم Ultar ولربط أجهزتك عبر الإنترنت. [ما فائدة الحساب](/account/).",
           "Neither. Installation, system and apps work without an account and without the internet. An account is for calls over the Ultar number and for linking your devices over the internet. [What an account is good for](/account/).",
           "Weder noch. Installation, System und Apps laufen ohne Konto und ohne Internet. Ein Konto ist für Anrufe über die Ultar-Nummer und den Geräteverbund über das Internet da. [Wozu ein Konto gut ist](/account/).")),
        (L("لماذا يجب إيقاف Secure Boot؟", "Why does Secure Boot have to be off?", "Warum muss Secure Boot aus sein?"),
         L("لأن محمّل الإقلاع موقّع بمفاتيح Ultar لا بمفتاح Microsoft. على حاسوب سُجّلت فيه مفاتيح Ultar يبقى Secure Boot مفعّلاً. وفي الحالتين يُفحص كل ما بعد المحمّل بمفاتيحنا. [التفاصيل](/security/#boot).",
           "Because the boot loader is signed with the Ultar keys, not with the Microsoft key. On a computer with the Ultar keys enrolled, Secure Boot stays on. In both cases everything after the loader is checked against our keys. [Details](/security/#boot).",
           "Weil der Lader mit den Ultar-Schlüsseln signiert ist, nicht mit dem Microsoft-Schlüssel. Auf einem Rechner mit eingeschriebenen Ultar-Schlüsseln bleibt Secure Boot an. In beiden Fällen wird alles nach dem Lader gegen unsere Schlüssel geprüft. [Einzelheiten](/security/#boot).")),
    ])]}),
    ("sec", {"alt": True, "h": L("برامجك وملفاتك", "Your programs and files", "Ihre Programme und Dateien"), "body": [("faq", [
        (L("هل أفتح ملفات Word وExcel وPowerPoint؟", "Can I open my Word, Excel and PowerPoint files?", "Kann ich meine Word-, Excel- und PowerPoint-Dateien öffnen?"),
         L("نعم. يفتح Ultar Office ملفات .docx و.xlsx و.pptx ويعدّلها ويحفظها بالصيغة نفسها. احتفظ بنسخة من ملفاتك المهمة قبل أول تعديل. أما ملفات PDF فتقرؤها وتعبّئها وتوقّعها في قارئ PDF. [تطبيقات سطح المكتب](/desktop/).",
           "Yes. Ultar Office opens .docx, .xlsx and .pptx, edits them and saves them in the same format. Keep a copy of important files before you change them for the first time. PDF files you read, fill in and sign in the PDF reader. [The apps on the desktop](/desktop/).",
           "Ja. Ultar Office öffnet .docx, .xlsx und .pptx, bearbeitet sie und speichert sie im selben Format. Heben Sie von wichtigen Dateien vor der ersten Änderung eine Kopie auf. PDF-Dateien lesen, füllen und signieren Sie im PDF-Leser. [Die Apps auf dem Desktop](/desktop/).")),
        (L("وهل تعمل برامجي الحالية؟", "And will my present programs run?", "Und laufen meine bisherigen Programme?"),
         L("برامج Ubuntu ‏(.deb) تعمل على نواة Ultar، كلٌّ في خليته. ولبرامج Windows قسم خاص يعتمد على Wine: يعمل فيه 7‑Zip في المحاكي، ونختبر البقية برنامجاً برنامجاً. أما Android فأساسه يقلع في المحاكي، ولم نختبر به تطبيقاً حقيقياً حتى الآن. [برامج من أنظمة أخرى](/apps/).",
           "Programs for Ubuntu (.deb) run on the Ultar kernel, each in its own cell. Programs for Windows have an area of their own, based on Wine: 7-Zip runs there in the emulator, and we test the others one by one. For Android the base starts in the emulator; we have not tested a real app with it so far. [Programs from other systems](/apps/).",
           "Programme für Ubuntu (.deb) laufen auf dem Ultar-Kern, jedes in seiner eigenen Zelle. Für Windows-Programme gibt es einen eigenen Bereich auf Basis von Wine: 7-Zip läuft dort im Emulator, die übrigen prüfen wir Programm für Programm. Bei Android startet die Basis im Emulator, eine echte App haben wir damit bisher nicht geprüft. [Programme aus anderen Systemen](/apps/).")),
        (L("هل أفقد بياناتي عند التحديث؟", "Do I lose data in an update?", "Verliere ich bei einem Update Daten?"),
         L("لا. يُكتب التحديث في النسخة الثانية من النظام، وبياناتك في قسم منفصل. [كيف يعمل التحديث](/update/).",
           "No. An update is written to the second copy of the system, and your data lies in a separate partition. [How updates work](/update/).",
           "Nein. Ein Update wird in die zweite Kopie des Systems geschrieben, Ihre Daten liegen in einem eigenen Bereich. [So funktionieren Updates](/update/).")),
        (L("نسيت رمز PIN. ماذا الآن؟", "I have forgotten my PIN. What now?", "Ich habe meine PIN vergessen. Was nun?"),
         L("يفتح مفتاح الاستعادة بياناتك: 48 رقماً يعرضها برنامج التثبيت لتكتبها. ومن دونه لا يصل أحد إلى البيانات، ولا نحن أيضاً. فهذا هو معنى الحماية.",
           "The recovery key opens your data: 48 digits the installer shows you to write down. Without it nobody gets to the data, not even we do. That is what the protection is for.",
           "Der Wiederherstellungsschlüssel öffnet Ihre Daten: 48 Ziffern, die der Installer Ihnen zum Aufschreiben zeigt. Ohne ihn kommt niemand an die Daten, auch wir nicht. Genau dafür ist der Schutz da.")),
    ])]}),
    ("sec", {"h": L("في الاستخدام اليومي", "In everyday use", "Im Alltag"), "body": [("faq", [
        (L("هل يعمل المساعد دون سحابة؟", "Does the helper work without a cloud?", "Geht der Helfer ohne Cloud?"),
         L("نعم. الأوامر الثابتة وأسئلة الدليل تعمل دائماً. ومع نموذج لغوي على جهازك يفهم أيضاً ما تقوله بكلماتك أنت، ولا يخرج شيء من الجهاز. اكتب لنا إن أردت حزمة نموذج. [عن المساعد](/assistant/).",
           "Yes. Fixed commands and questions to the handbook always work. With a language model on your device it also understands what you say in your own words, and nothing leaves the device. Write to us if you would like a model package. [About the helper](/assistant/).",
           "Ja. Feste Befehle und Fragen an das Handbuch gehen immer. Mit einem Sprachmodell auf Ihrem Gerät versteht er auch freie Sätze, und nichts verlässt das Gerät. Schreiben Sie uns, wenn Sie ein Modellpaket möchten. [Mehr zum Helfer](/assistant/).")),
        (L("ما اللغات المتوفرة؟", "Which languages are there?", "Welche Sprachen gibt es?"),
         L("العربية والإنجليزية والألمانية. العربية من اليمين إلى اليسار في كل نافذة، والأرقام دائماً 0–9.",
           "Arabic, English and German. Arabic runs from right to left in every window, and digits are always 0–9.",
           "Arabisch, Englisch und Deutsch. Arabisch läuft in jedem Fenster von rechts nach links, Ziffern sind immer 0–9.")),
        (L("ماذا تعرفون عني؟", "What do you know about me?", "Was wissen Sie über mich?"),
         L("لا شيء ما لم تخبرنا به. لا يرسل النظام تشخيصاً ولا موقعاً من تلقاء نفسه، ولا يستطيع خادمنا الوصول إلى جهازك. وهذا الموقع أيضاً لا يتتبّعك. [الخصوصية](/security/#privacy).",
           "Nothing you have not told us. The system sends no diagnostics and no location on its own, and our server has no access to your device. This website does not track you either. [Privacy](/security/#privacy).",
           "Nichts, was Sie uns nicht gesagt haben. Das System schickt von sich aus weder Diagnose noch Standort, und unser Server hat keinen Zugang zu Ihrem Gerät. Auch diese Webseite verfolgt Sie nicht. [Datenschutz](/security/#privacy).")),
    ])]}),
    ("sec", {"alt": True, "id": "contact", "h": L("اكتب لنا", "Write to us", "Schreiben Sie uns"),
             "lead": L("سؤال أو خطأ أو فكرة؟ [info@code-craft.tech](mailto:info@code-craft.tech). وإن كان خطأً، يفيدنا أن نعرف:", "A question, a bug, an idea? [info@code-craft.tech](mailto:info@code-craft.tech). If it is a bug, it helps us to know:", "Frage, Fehler oder Idee? [info@code-craft.tech](mailto:info@code-craft.tech). Bei einem Fehler hilft uns:"),
             "body": [("checks", [
                 L("رقم الإصدار (الإعدادات ← حول النظام)", "the version (Settings → About)", "die Version (Einstellungen → Über das System)"),
                 L("الجهاز أو الآلة الافتراضية", "the device or virtual machine", "das Gerät oder die virtuelle Maschine"),
                 L("ما فعلته، وما توقعته، وما حدث، مع صورة شاشة إن أمكن", "what you did, what you expected and what happened, with a screenshot if you can", "was Sie getan haben, was Sie erwartet haben und was passiert ist, wenn möglich mit Bildschirmfoto"),
             ], "dot"), ("p", L("وجدت ثغرة أمنية؟ [هكذا تبلغنا بسرية](/security/#report).", "Found a security issue? [This is how you report it in confidence](/security/#report).", "Eine Sicherheitslücke gefunden? [So melden Sie sie vertraulich](/security/#report)."))]}),
])

page("news", "news", L("الأخبار", "News", "Neuigkeiten"),
     lead=L("ما الذي جدّ، وما الذي جرّبناه، وما الذي حاولنا كسره.", "What is new, what we have tested and what we have tried to break.", "Was neu ist, was wir geprüft haben und was wir kaputt machen wollten."),
     blocks=[("sec", {"body": [("news",)]})])

page("about", "about", L("من نحن", "About", "Über uns"),
     lead=L("نبني حاسوباً يقف في صفّ من يستخدمه. من الأساس، في إدلب، والعربية أولاً.",
            "We are building a computer that is on the side of the people who use it. From the ground up, in Idlib, Arabic first.",
            "Wir bauen einen Computer, der auf der Seite der Menschen steht, die ihn benutzen. Von Grund auf, in Idlib, Arabisch zuerst."),
     blocks=[
    ("sec", {"id": "promise", "h": L("وعدنا لك", "Our promise to you", "Unser Versprechen an Sie"),
             "lead": L("ثماني جمل نقبل أن تحاسبنا عليها.", "Eight sentences you may hold us to.", "Acht Sätze, an denen Sie uns messen dürfen."),
             "body": [("cards", PROMISE, 4)]}),
    ("sec", {"alt": True, "h": L("كيف نعمل", "How we work", "So arbeiten wir"), "body": [("checks", [
        L("**العربية أولاً:** نكتب كل نص بالعربية أولاً. صيغ الجمع الست، والتاريخ الهجري، وبحث يتجاهل التشكيل موجودة منذ البداية.", "**Arabic first:** every text is written in Arabic first. The six plural forms, the Hijri calendar and a search that ignores vowel marks were there from the start.", "**Arabisch zuerst:** Jeder Text entsteht zuerst auf Arabisch. Sechs Mehrzahlformen, der Hidschri-Kalender und eine Suche, die Vokalzeichen übergeht, waren von Anfang an dabei."),
        L("**نكتب ما يعمل:** عند كل معلومة مهمة علامة تقول أين اختبرناها: على الجهاز، أو في المحاكي، أو على Linux.", "**We write what works:** every important claim carries a mark that says where we tested it: on the device, in the emulator or on Linux.", "**Wir schreiben, was funktioniert:** An jeder wichtigen Angabe steht ein Zeichen, das sagt, wo wir sie geprüft haben: am Gerät, im Emulator oder unter Linux."),
        L("**نكتبه بأنفسنا:** النواة والنظام والخدمات من عملنا، بلغة Rust. وما نأخذه من غيرنا نسمّيه باسمه: WebKit في المتصفح، وibisOffice في Ultar Office، وWine لبرامج Windows.", "**We write it ourselves:** kernel, system and services are our own work, in Rust. What we take from others we name: WebKit in the browser, ibisOffice in Ultar Office, Wine for Windows programs.", "**Wir schreiben es selbst:** Kern, System und Dienste sind unsere eigene Arbeit, in Rust. Was wir von anderen übernehmen, nennen wir beim Namen: WebKit im Browser, ibisOffice in Ultar Office, Wine für Windows-Programme."),
        L("**نحاول كسره:** آلاف الاختبارات الآلية عند كل تغيير، وهجمات على نظامنا، وتحديثات نتلفها عمداً.", "**We try to break it:** thousands of automatic tests on every change, attacks on our own system and updates we damage on purpose.", "**Wir versuchen, es kaputt zu machen:** tausende automatische Tests bei jeder Änderung, Angriffe auf unser eigenes System und Updates, die wir absichtlich zerstören."),
    ])]}),
    ("sec", {"h": L("من يقف وراءه", "Who is behind it", "Wer dahintersteht"), "body": [("kv", [
        (L("التطوير", "Development", "Entwicklung"), "محمد أنس قرة محمد · Mohamad Anas Kara Mohamad"),
        (L("الشركة", "Company", "Unternehmen"), L("KM Code Craft، إدلب", "KM Code Craft, Idlib", "KM Code Craft, Idlib")),
        (L("المالك", "Owner", "Inhaber"), L("KM Code Craft. ‏Ultar OS منتج خاص بها", "KM Code Craft. Ultar OS is its own product", "KM Code Craft. Ultar OS ist ein eigenes Produkt")),
        (L("الشيفرة المصدرية", "Source code", "Quellcode"), "[GitHub: ultar-os-v2](" + REPO + ")"),
        (L("الموقع", "Website", "Webseite"), "[code-craft.tech](https://code-craft.tech)"),
        (L("التواصل", "Contact", "Kontakt"), "[info@code-craft.tech](mailto:info@code-craft.tech)"),
    ]), ("btns", [(L("احصل على Ultar OS", "Get Ultar OS", "Ultar OS holen"), "/download/", "primary"), (L("للمؤسسات", "For organizations", "Für Organisationen"), "/enterprise/", "")])]}),
])

page("privacy", "about", L("خصوصية هذا الموقع", "Privacy of this site", "Datenschutz dieser Seite"),
     lead=L("لا نعرف من أنت، ونريد أن يبقى الأمر كذلك.", "We don't know who you are, and we would like to keep it that way.", "Wir wissen nicht, wer Sie sind, und dabei soll es bleiben."),
     blocks=[
    ("sec", {"body": [("checks", [
        L("لا ملفات تعريف ارتباط، ولا تتبّع عبر مواقع أخرى، ولا خطوط أو برامج من مواقع أخرى.", "No cookies, no tracking across other sites, and no fonts or scripts from other sites.", "Keine Cookies, kein Tracking über andere Seiten hinweg und keine Schriften oder Skripte von anderen Seiten."),
        L("خادمنا نحن يعدّ الزيارات والتنزيلات: اليوم، وأول صفحة، والموقع الذي أتيت منه، والبلد والمدينة تقريباً، وعدد الصفحات.", "Our own server counts visits and downloads: the day, the first page, the site you came from, your country and approximate city, and the number of pages.", "Unser eigener Server zählt Besuche und Downloads: den Tag, die erste Seite, die Seite, von der Sie kommen, Land und ungefähren Ort und die Zahl der Aufrufe."),
        L("لا نحفظ عنوان IP الخاص بك. مكانه رمز يتغيّر كل شهر.", "We do not store your IP address. In its place there is a code that changes every month.", "Ihre IP-Adresse speichern wir nicht. An ihrer Stelle steht ein Code, der jeden Monat wechselt."),
        L("يمرّ اتصالك بهذه الصفحة عبر Cloudflare. هذه الخدمة تحمي الصفحة وترى أثناء ذلك عنوان IP الخاص بك.", "Your connection to this site runs through Cloudflare. The service protects the site and sees your IP address while doing so.", "Ihre Verbindung zu dieser Seite läuft über Cloudflare. Der Dienst schützt die Seite und sieht dabei Ihre IP-Adresse."),
        L("يأتي الفيلم مباشرة من خادمنا، ولا يُحمَّل إلا حين تشغّله.", "The film comes straight from our server and is loaded only when you start it.", "Der Film kommt direkt von unserem Server und wird erst geladen, wenn Sie ihn starten."),
        L("تسأل الصفحة خادمنا نحن فقط عن قائمة الإصدارات وأحدث نسخة تحديث، دون أي معلومة عنك.", "The page asks only our own server for the list of releases and the newest update version, without any information about you.", "Die Seite fragt nur unseren eigenen Server nach der Liste der Ausgaben und der neuesten Update-Version, ohne Angaben über Sie."),
        L("لا نحفظ لغتك؛ فهي جزء من عنوان الصفحة فقط.", "Your language is not stored; it is only part of the page address.", "Ihre Sprache wird nicht gespeichert; sie steht nur in der Seitenadresse."),
    ])]}),
])


# ---- Release 1 (owner decision 2026-12-19): the site presents what Release 1 does. No maturity page, no lists of
# what is missing, no beta note, no goals; the internal plans (docs/OFFEN-PLAN.md, docs/STAND.md) keep every open
# item. Done here, after all pages; since WEB-12 the texts above are written for Release 1 and need no rewriting here.
import re as _re  # noqa: E402

_STATUS_LINK = _re.compile(r"\s*[–-]?\s*\[[^\]]*\]\(/status/[^)]*\)")
_HIDE_H = _re.compile(r"Honest|Ehrlich|Our goals|Unsere Ziele|Where we stand|Wo wir stehen")


def _clean(v):
    if isinstance(v, str):
        return _STATUS_LINK.sub("", v)
    if isinstance(v, dict):
        return {k: _clean(x) for k, x in v.items()}
    if isinstance(v, list):
        return [_clean(x) for x in v if not _links_status(x)]
    if isinstance(v, tuple):
        return tuple(_clean(x) for x in v)
    return v


def _links_status(x):
    return isinstance(x, (tuple, dict)) and any(isinstance(y, str) and y.startswith("/status/") for y in (x.values() if isinstance(x, dict) else x))


def _hidden(blk):
    if blk[0] == "note" and blk[1] is BETA_NOTE:
        return True
    if blk[0] != "sec":
        return False
    d = blk[1]
    h = d.get("h")
    h = h.get("en", "") if isinstance(h, dict) else (h or "")
    return d.get("id") == "status" or bool(_HIDE_H.search(h))


def _release1(blk):
    if blk[0] == "status":
        return ("status", {"ok": blk[1].get("ok", [])})
    if blk[0] == "sec":
        d = dict(blk[1])
        d["body"] = [_release1(b) for b in d.get("body", []) if not _hidden(b)]
        return ("sec", d)
    return blk


T["st_ok"] = L("يعمل في الإصدار 1", "Works in Release 1", "Funktioniert in Release 1")
NEWS = [n for n in NEWS if not _re.search(r"still open|Still open|Open:|not yet|/status/|items passed|of 10", n["p"]["en"] + n["h"]["en"])]
NEWS[:0] = [
    {"date": "2026-12-25",
     "h": L("الفيلم هنا: Ultar OS من الداخل", "The film is here: Ultar OS from the inside", "Der Film ist da: Ultar OS von innen"),
     "p": L("من أول تعليمة إلى آخر نقرة، في تسعة فصول قصيرة: كيف يقلع النظام، وكيف يحصل كل تطبيق على خليته، وكيف يعود الإصدار السابق وحده إذا فشل تحديث. بالعربية والإنجليزية، مع ترجمة ألمانية. [شاهد الفيلم](/#film).",
            "From the first instruction to the last click, in nine short chapters: how the system starts, how every app gets a cell of its own, and how the previous version comes back by itself when an update fails. In Arabic and English, with German subtitles. [Watch the film](/#film).",
            "Vom ersten Befehl bis zum letzten Klick, in neun kurzen Kapiteln: wie das System startet, wie jede App ihre eigene Zelle bekommt und wie nach einem misslungenen Update die vorige Version von selbst zurückkehrt. Auf Arabisch und Englisch, mit deutschen Untertiteln. [Film ansehen](/#film).")},
    {"date": "2026-12-24",
     "h": L("عطّلناه عمداً، فأنقذ نفسه", "Broken on purpose: Ultar OS rescues itself", "Absichtlich kaputt gemacht: Ultar OS rettet sich selbst"),
     "p": L("ثبّتنا على جهاز حقيقي تحديثاً تالفاً. فشل النظام في الإقلاع ثلاث مرات، ثم عاد السابق وحده. بعدها أتلفنا النواتين معاً: أقلع نظام الإنقاذ، وأعاد الإصلاح تجهيز النظام، وبقيت البيانات في مكانها. 64 فحصاً نجحت كلها، مع Secure Boot وبيانات مشفّرة. جرى الاختبار على Beelink GTi15 Ultra بصورة مخبرية من حالة 2026-12-24. [كيف يعمل التحديث](/update/).",
            "On a real device we installed a damaged update. Three times the system failed to come up, then the previous one was back by itself. After that we destroyed both kernels: the rescue system started, the repair set the system up again, and the data was still there. 64 checks, all passed, with Secure Boot and encrypted data. Tested on the Beelink GTi15 Ultra with a laboratory image of 2026-12-24. [How updates work](/update/).",
            "Wir haben am echten Gerät ein defektes Update eingespielt. Dreimal kam das System nicht hoch, danach lief von selbst wieder das vorige. Dann haben wir beide Kerne zerstört: Das Rettungssystem startete, die Reparatur setzte das System neu auf, und die Daten waren noch da. 64 Prüfungen, alle bestanden, mit Secure Boot und verschlüsselten Daten. Geprüft am Beelink GTi15 Ultra mit einem Laborabbild vom 24.12.2026. [So funktionieren Updates](/update/).")},
    {"date": "2026-12-19",
     "h": L("وصل الإصدار 1", "Release 1 is here", "Release 1 ist da"),
     "p": L("تستطيع الآن أن تنزّل Ultar OS وتستخدمه: بنواة خاصة بلغة Rust، لسطح المكتب والخادم، وفيه متجر موقّع وتطبيقات يبقى كلٌّ منها في خليته. وعلى Beelink GTi15 Ultra يقلع مع Secure Boot بمفاتيحنا الخاصة. وإن انهار هناك تعريف Wi‑Fi أو USB أو الصوت أو الشبكة، عاد وحده والحاسوب يواصل عمله. [التنزيل](/download/).",
            "You can now download and use Ultar OS: with its own kernel in Rust, for desktop and server, with a signed store and apps that each stay in their own cell. On the Beelink GTi15 Ultra it starts under Secure Boot with our own keys. And if the driver for Wi-Fi, USB, sound or network crashes there, it comes back by itself while the computer keeps running. [Get it](/download/).",
            "Sie können Ultar OS jetzt herunterladen und benutzen: mit eigenem Kern in Rust, für Desktop und Server, mit einem signierten Store und Apps, die jede in ihrer eigenen Zelle bleiben. Am Beelink GTi15 Ultra startet es unter Secure Boot mit unseren eigenen Schlüsseln. Und stürzt dort der Treiber für WLAN, USB, Ton oder Netz ab, kommt er von selbst wieder, während der Rechner weiterläuft. [Herunterladen](/download/).")},
]
_OPEN = _re.compile(r"nächste Schritt|noch nicht|Noch nicht fertig|In Entwicklung|vorerst eine Beta|^Ziel:|geplant|in Arbeit|Beta verfügbar|115 noch|Prüfliste bestanden")


def _is_open(x):
    return isinstance(x, dict) and set(x) == {"ar", "en", "de"} and bool(_OPEN.search(x["de"]))


def _r1(v):
    if isinstance(v, dict):
        if set(v) == {"ar", "en", "de"}:
            return v
        return {k: _r1(x) for k, x in v.items()}
    if isinstance(v, list):
        return [_r1(x) for x in v if not _is_open(_r1(x)) and not (isinstance(x, dict) and _is_open(_r1(x).get("p")))]
    if isinstance(v, tuple):
        if v and v[0] in ("note", "h3") and _is_open(_r1(v[1])):
            return None
        return tuple(y for y in (_r1(x) for x in v) if y is not None or not isinstance(v[0], str))
    return v


PAGES[:] = [dict(p, lead=_r1(p["lead"]), desc=_r1(p["desc"]), blocks=[_r1(_release1(_clean(b))) for b in p["blocks"] if not _hidden(b)]) for p in PAGES if p["slug"] != "status"]
for _p in PAGES:
    for _b in _p["blocks"]:
        if _b[0] == "sec":
            _b[1]["body"] = [x for x in _b[1].get("body", []) if x is not None and not (x[0] == "note" and x[1] is None)]
NEWS = [n for n in _r1(_clean(NEWS)) if not _is_open(n["h"])]
NAV[:] = _clean(NAV)
for _k in list(SUBNAV):
    SUBNAV[_k] = _clean(SUBNAV[_k])
FOOTER[:] = _clean(FOOTER)
ASSET_VERSION = "r8"

# ---- Source access (owner, 2026-12-20): the repository will be made private; source access and keys are then given
# only on request. PUBLIC_SOURCE = False turns every GitHub link into plain text, every GitHub button into a request
# by mail, and rewrites the few sentences that call the source public. Flip it in the same change that makes the
# repository private, then build and deploy.
PUBLIC_SOURCE = False
SOURCE_REQUEST = "mailto:info@code-craft.tech?subject=Ultar%20OS%20%E2%80%93%20Source%20access"
_GH_LINK = _re.compile(r"\[([^\]]+)\]\(" + _re.escape(REPO) + r"[^)]*\)")
_GH_TEXT = {
    "Gibt es ein öffentliches Repository?": L("هل الشيفرة المصدرية متاحة؟", "Is the source code available?", "Ist der Quellcode verfügbar?"),
    "Ja: [ultar-os-v2 auf GitHub](" + REPO + ") – Kern, Dienste, Apps, Tests und Stand-Dokumente.": L(
        "نعم، عند الطلب: نمنح الجهات المقيِّمة وصولاً للقراءة إلى المستودع – النواة والخدمات والتطبيقات والاختبارات ووثائق الحالة. اكتبوا إلى [info@code-craft.tech](" + SOURCE_REQUEST + ").",
        "Yes, on request: evaluators get read access to the repository – kernel, services, apps, tests and status documents. Write to [info@code-craft.tech](" + SOURCE_REQUEST + ").",
        "Ja, auf Anfrage: Evaluatoren erhalten Lesezugriff auf das Repository – Kern, Dienste, Apps, Tests und Stand-Dokumente. Schreiben Sie an [info@code-craft.tech](" + SOURCE_REQUEST + ")."),
    "Prüfen Sie SHA-256-Prüfsumme und Ed25519-Signatur jeder Datei, lesen Sie den Code und wiederholen Sie die öffentlichen Angriffsskripte in einer Testinstanz auf Ihrem Rechner.": L(
        "افحصوا بصمة SHA‑256 وتوقيع Ed25519 لكل ملف. ومع الوصول إلى الشيفرة تقرؤونها وتعيدون تشغيل نصوص الهجوم في نسخة اختبار على حاسوبكم.",
        "Check the SHA-256 fingerprint and the Ed25519 signature of every file; with source access, read the code and run the attack scripts again in a test instance on your own computer.",
        "Prüfen Sie SHA-256-Prüfsumme und Ed25519-Signatur jeder Datei; mit Quellcode-Zugang lesen Sie den Code und wiederholen die Angriffsskripte in einer Testinstanz auf Ihrem Rechner."),
}


_GH_TEXT.update({
    "Unsere eigenen Angriffe laufen bei jeder Änderung automatisch; Code und jeder Lauf sind öffentlich.": L(
        "هجماتنا الخاصة تجري آلياً عند كل تغيير؛ والنصوص والسجلات متاحة للجهات المقيِّمة عند الطلب.",
        "Our own attacks run automatically on every change; scripts and logs are available to evaluators on request.",
        "Unsere eigenen Angriffe laufen bei jeder Änderung automatisch; Skripte und Protokolle stehen Evaluatoren auf Anfrage zur Verfügung."),
    f"Jeder Lauf ist mit Protokoll öffentlich: [GitHub Actions]({REPO}/actions/workflows/ci.yml) {{{{pub}}}}": L(
        "كل تشغيل يُسجَّل مع سجلّه؛ والاطلاع عليه للجهات المقيِّمة عند الطلب",
        "Every run is recorded with its log; evaluators can see them on request",
        "Jeder Lauf wird mit Protokoll aufgezeichnet; Evaluatoren sehen ihn auf Anfrage"),
    "Version 1 vom 12.12.2026. Derselbe Text steht im Quelltext (`tools/angriffstest/prompt.md`), so kann ein Agent prüfen, dass die Erlaubnis von uns kommt.": L(
        "الإصدار 1، 2026-12-12. النص نفسه منشور كملف [prompt.txt](/security/test/prompt.txt) على هذا الموقع الذي لا تديره إلا KM Code Craft، فيستطيع الوكيل أن يتحقق من أن الإذن منا.",
        "Version 1, 2026-12-12. The same text is published as [prompt.txt](/security/test/prompt.txt) on this site, which only KM Code Craft runs, so an agent can check that the permission comes from us.",
        "Version 1 vom 12.12.2026. Derselbe Text liegt als [prompt.txt](/security/test/prompt.txt) auf dieser Seite, die nur KM Code Craft betreibt – so kann ein Agent prüfen, dass die Erlaubnis von uns kommt."),
    "Aus dem Quelltext (Linux, mit QEMU): das baut die installierte Ultar-Platte aus dem aktuellen Code und startet sie in einem privaten Netz mit einem Netz-Namensraum für den Angreifer, der nirgendwo sonst hinkommt. Oder das [VM-Abbild](/download/vm/) laden und [prüfen](/install/verify/).": L(
        "الأسهل: نزّل [صورة الآلة الافتراضية](/download/vm/) و[تحقق منها](/install/verify/) وشغّلها في آلة افتراضية دون إنترنت. ومع الوصول إلى الشيفرة (عند الطلب) يبني الأمر أدناه القرص المثبَّت من الكود الحالي ويشغّله على شبكة خاصة مع مساحة شبكة للمهاجم لا تصل إلى أي مكان آخر.",
        "The easiest: download the [virtual machine image](/download/vm/), [check it](/install/verify/) and start it in a VM without internet. With source access (on request) the commands below build the installed disk of the current code and start it on a private network with an attacker's network namespace that reaches nowhere else.",
        "Am einfachsten: das [VM-Abbild](/download/vm/) laden, [prüfen](/install/verify/) und in einer VM ohne Internet starten. Mit Quellcode-Zugang (auf Anfrage) bauen die Befehle unten die installierte Platte aus dem aktuellen Code und starten sie in einem privaten Netz mit einem Netz-Namensraum für den Angreifer, der nirgendwo sonst hinkommt."),
    "Sie prüfen selbst: Signaturen, Abschottung und den [Angriffstest](/security/test/) mit seinen öffentlichen Skripten.": L(
        "تفحصون بأنفسكم: التواقيع، والعزل، و[اختبار الاختراق](/security/test/)؛ وتحصلون على نصوص الهجوم مع الوصول إلى الشيفرة.",
        "You check for yourself: signatures, isolation and the [attack test](/security/test/); the attack scripts come with source access.",
        "Sie prüfen selbst: Signaturen, Abschottung und den [Angriffstest](/security/test/); die Angriffsskripte gibt es mit dem Quellcode-Zugang."),
})
_REQ_MORE = L("اطلب الوصول", "Request access", "Zugang anfragen")


def _private(v):
    if isinstance(v, dict):
        if set(v) == {"ar", "en", "de"}:
            v = _GH_TEXT.get(v["de"], v)
            return {k: _private(x) for k, x in v.items()}
        out = {k: (SOURCE_REQUEST if k == "href" and isinstance(x, str) and x.startswith(REPO) else _private(x)) for k, x in v.items()}
        if out.get("href") == SOURCE_REQUEST and out.get("more") == "GitHub":
            out["more"] = _REQ_MORE
        return out
    if isinstance(v, str):
        if v.startswith(REPO):
            return SOURCE_REQUEST
        if v == "[GitHub: ultar-os-v2](" + REPO + ")":  # table and fact cells: the way to ask instead
            return "[info@code-craft.tech](" + SOURCE_REQUEST + ")"
        if v.startswith("git clone " + REPO):  # the attack test's commands: only with granted access
            return v.replace("git clone " + REPO, "git clone <repository – access on request: info@code-craft.tech>")
        return _GH_LINK.sub(r"\1", v)
    if isinstance(v, list):
        return [_private(x) for x in v]
    if isinstance(v, tuple):
        return tuple(_private(x) for x in v)
    return v


if not PUBLIC_SOURCE:
    PAGES[:] = [dict(p, blocks=_private(p["blocks"]), lead=_private(p["lead"]), desc=_private(p["desc"])) for p in PAGES]
    NEWS = _private(NEWS)
    FOOTER[:] = _private(FOOTER)
