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
    "desc": L("Ultar OS – نظام تشغيل مستقل بنواة خاصة بلغة Rust، ليس مبنياً على Linux، من KM Code Craft: تطبيقات وتعريفات معزولة، وسلسلة إقلاع وتحديثات موقّعة، وذكاء اصطناعي محلي.",
              "Ultar OS – an independent operating system with its own kernel in Rust, not based on Linux, by KM Code Craft: isolated apps and drivers, a signed boot chain and signed updates, local AI.",
              "Ultar OS – ein unabhängiges Betriebssystem mit eigenem Kern in Rust, nicht auf Linux aufgebaut, von KM Code Craft: abgeschottete Apps und Treiber, signierte Startkette und Updates, lokale KI."),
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
            {"l": "Ultar Server", "href": "/server/", "d": L("بلا شاشة، عبر SSH والويب", "Headless, over SSH and the web", "Ohne Bildschirm, per SSH und Web")},
            {"l": L("نواة Ultar", "Ultar kernel", "Ultar-Kern"), "href": "/kernel/", "d": L("نواتنا الخاصة بلغة Rust", "Our own kernel in Rust", "Der eigene Kern in Rust")},
            {"l": L("Ultar للهاتف", "Ultar Phone", "Ultar Handy"), "href": "/phone/", "d": L("واجهة تجريبية للهاتف", "Experimental phone interface", "Experimentelle Handy-Oberfläche")},
        ]},
        {"h": L("المزايا", "Features", "Funktionen"), "items": [
            {"l": L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "href": "/mesh/", "d": L("اربط أجهزتك وتابع العمل بينها", "Pair your devices, carry work across", "Geräte koppeln, Arbeit weitergeben")},
            {"l": L("المساعد", "Helper", "Helfer"), "href": "/assistant/", "d": L("ذكاء اصطناعي على جهازك", "AI on your own device", "KI auf dem eigenen Gerät")},
            {"l": L("المتجر والتطبيقات", "Store and apps", "Store und Apps"), "href": "/apps/", "d": L("تطبيقات موقّعة في خلايا معزولة", "Signed apps in isolated cells", "Signierte Apps in eigenen Zellen")},
            {"l": L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), "href": "/security/", "d": L("الإقلاع والعزل والتحديث والإثبات", "Boot, isolation, updates, evidence", "Start, Abschottung, Updates, Belege")},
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
        ("Ultar Desktop", "/desktop/"), ("Ultar Server", "/server/"), (L("Ultar للهاتف", "Ultar Phone", "Ultar Handy"), "/phone/"),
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
        (L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), "/security/"), (L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/"),
        (L("اختبار الاختراق", "Attack test", "Angriffstest"), "/security/test/"),
    ]},
    {"h": "KM Code Craft", "items": [
        (L("من نحن", "About", "Über uns"), "/about/"), (L("الأخبار", "News", "Neuigkeiten"), "/news/"),
        (L("خصوصية هذا الموقع", "Privacy of this site", "Datenschutz dieser Seite"), "/privacy/"), ("code-craft.tech", "https://code-craft.tech"),
    ]},
]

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
     "h": L("هاجِم Ultar: اختبار اختراق مفتوح للناس ولوكلاء الذكاء الاصطناعي", "Attack Ultar: an open attack test for people and AI agents", "Ultar angreifen: ein offener Angriffstest für Menschen und KI-Agenten"),
     "p": L("يمكن الآن لأي شخص – ولوكلاء الذكاء الاصطناعي مثل Claude – أن يحاول اختراق Ultar OS بإذن صريح منّا، في نسخة اختبار يشغّلها على حاسوبه دون اتصال بالإنترنت. القواعد ونصّ التكليف الجاهز للوكلاء في [اختبار الاختراق](/security/test/)، وطريق الإبلاغ في security.txt. وجديد أيضاً: مقارنة آلية تهاجم Ultar وUbuntu 26.04 بالهجمات نفسها وتقيس ما يراه المهاجم.",
            "Anyone – and AI agents such as Claude – may now try to break into Ultar OS with our explicit permission, in a test instance they start on their own computer without internet. The rules and a ready-made prompt for agents are on [Attack test](/security/test/), the way to report is in security.txt. Also new: an automatic comparison that attacks Ultar and Ubuntu 26.04 with the same attacks and measures what an attacker sees.",
            "Jeder – auch KI-Agenten wie Claude – darf jetzt mit unserer ausdrücklichen Erlaubnis versuchen, in Ultar OS einzubrechen: in einer Testinstanz auf dem eigenen Rechner, ohne Internet. Regeln und einen fertigen Prompt für Agenten gibt es unter [Angriffstest](/security/test/), den Meldeweg in security.txt. Ebenfalls neu: ein automatischer Vergleich, der Ultar und Ubuntu 26.04 mit denselben Angriffen prüft und misst, was ein Angreifer sieht.")},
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
    {"h": L("نواة خاصة بلغة Rust", "Its own kernel in Rust", "Eigener Kern in Rust"), "ev": "dev",
     "p": L("ليست Linux ولا مشتقة منه: الذاكرة والعمليات وأنظمة الملفات والشبكة والتعريفات بلغة Rust. كل موضع `unsafe` في النواة مبرَّر (كان 230 دون تبرير، والآن 0)، وكود النواة لا يكون قابلاً للكتابة والتنفيذ معاً (W^X).",
            "Not Linux and not derived from it: memory, processes, file systems, network and drivers in Rust. Every `unsafe` place in the kernel is justified (230 were not, now 0), and kernel code is never writable and executable at once (W^X).",
            "Nicht Linux und nicht davon abgeleitet: Speicher, Prozesse, Dateisysteme, Netz und Treiber in Rust. Jede `unsafe`-Stelle im Kern ist begründet (vorher 230 ohne Begründung, jetzt 0), und Kern-Code ist nie zugleich beschreib- und ausführbar (W^X)."),
     "src": L("الإثبات: يعمل على Beelink GTi15 Ultra – حماية النواة و24 تعريفاً و40 دقيقة دون انهيار، 2026-12-11؛ وفي CI بالمحاكي", "Proof: runs on the Beelink GTi15 Ultra – kernel protection, 24 drivers, 40 minutes without a crash, 2026-12-11; and in the emulator CI", "Beleg: läuft am Beelink GTi15 Ultra – Kern-Schutz, 24 Treiber, 40 Minuten ohne Absturz, 11.12.2026; dazu die Emulator-CI")},
    {"h": L("كل تطبيق في خليته", "Every app in its own cell", "Jede App in eigener Zelle"), "ev": "dev",
     "p": L("مستخدم خاص، ورؤية خاصة لنظام الملفات، وشبكة خاصة، ومرشّح لاستدعاءات النظام. الشبكة والمجلدات والكاميرا فقط بعد إذنك. ولكل خدمة في النظام مستخدمها أيضاً؛ ولا يعمل بصلاحية الجذر إلا بدء النظام وخدمة SSH.",
            "Its own user, its own view of the file system, its own network and a filter for system calls. Network, folders and camera only after your permission. Every system service has its own user too; only the system start and the SSH service run as root.",
            "Eigener Benutzer, eigene Sicht aufs Dateisystem, eigenes Netz und ein Filter für Systemaufrufe. Netz, Ordner und Kamera nur nach Ihrer Freigabe. Auch jeder Systemdienst hat einen eigenen Benutzer; als root laufen nur Systemstart und SSH-Dienst."),
     "src": L("الإثبات: اختبارات الخلايا والصلاحيات وصلاحيات الخدمات على الجهاز، 2026-12-11؛ واختبارات الشبكة والهجمات في CI", "Proof: cell and rights tests and service rights on the device, 2026-12-11; network and attack tests in CI", "Beleg: Zellen- und Rechtetests und Dienst-Rechte am Gerät, 11.12.2026; Netz- und Angriffstests in der CI")},
    {"h": L("برامج Ubuntu – معزولة", "Ubuntu programs – isolated", "Programme aus Ubuntu – abgeschottet"), "ev": "ci",
     "p": L("حزم `.deb` من Ubuntu 26.04 تُثبَّت وتعمل على نواة Ultar – كلٌّ في خليته، دون صلاحيات النظام، والشبكة مطفأة افتراضياً. وبرامج Windows تعمل عبر Wine في المحاكي؛ أما تطبيقات Android فبيئتها تبدأ، والتجربة بتطبيق حقيقي لم تُجرَ بعد.",
            "`.deb` packages from Ubuntu 26.04 install and run on the Ultar kernel – each in its own cell, without system rights, network off by default. Windows programs run through Wine in the emulator; for Android apps the runtime starts, the test with a real app is still to come.",
            "`.deb`-Pakete aus Ubuntu 26.04 lassen sich auf dem Ultar-Kern installieren und starten – jedes in eigener Zelle, ohne Systemrechte, Netz standardmäßig aus. Windows-Programme laufen über Wine im Emulator; für Android-Apps startet die Laufzeit, der Test mit einer echten App steht noch aus."),
     "src": L("الإثبات: تثبيت وتشغيل وصورة وإزالة في CI", "Proof: install, start, screenshot, removal in CI", "Beleg: Installieren, Starten, Bildschirmfoto, Entfernen in der CI")},
    {"h": L("مفحوص من أول أمر", "Checked from the first instruction", "Geprüft ab dem ersten Befehl"), "ev": "dev",
     "p": L("Secure Boot بمفاتيحنا الخاصة، ومحمِّل ونواة موقّعان، ونظام تُفحص كل كتلة منه، وحدّ أدنى يمنع النسخ الأقدم (في TPM: مثبت في المحاكي).",
            "Secure Boot with our own keys, a signed loader and kernel, a system checked block by block, and a version floor against older releases (in the TPM: proven in the emulator).",
            "Secure Boot mit eigenen Schlüsseln, signierter Lader und Kern, ein System, das blockweise geprüft wird, und eine Untergrenze gegen ältere Fassungen (im TPM: im Emulator belegt)."),
     "src": L("الإثبات: على Beelink GTi15 Ultra بمفاتيحنا المسجّلة: يقلع الإصدار الموقّع، ويُرفض برنامج غير موقّع، والفحص بالكتل دون أخطاء (2026-12-19)؛ وSecure Boot ‏45 فحصاً وصورة الإقلاع 21 في CI", "Proof: on the Beelink GTi15 Ultra with our keys enrolled, the signed release starts, an unsigned program is refused, the block-wise check without errors (2026-12-19); plus Secure Boot 45 checks and boot image 21 in CI", "Beleg: am Beelink GTi15 Ultra mit eingeschriebenen eigenen Schlüsseln startet die signierte Ausgabe, ein unsigniertes Programm wird abgewiesen, blockweise Prüfung ohne Fehler (19.12.2026); dazu Secure Boot 45 Prüfungen und Startabbild 21 in der CI")},
    {"h": L("تحديثات لا تعطّل شيئاً", "Updates that break nothing", "Updates, die nichts kaputt machen"), "ev": "ci",
     "p": L("النظام الجديد يُكتب في النسخة الثانية (A/B) ويقلع تجريبياً. إن فشل، يعود الجهاز وحده إلى النسخة السابقة.",
            "The new system goes into the second copy (A/B) and starts on trial. If it fails, the device returns to the previous one by itself.",
            "Das neue System kommt in die zweite Kopie (A/B) und startet zur Probe. Scheitert es, kehrt das Gerät von selbst zur vorigen zurück."),
     "src": L("الإثبات: اختبار A/B بـ 58 فحصاً في CI", "Proof: A/B test with 58 checks in CI", "Beleg: A/B-Test mit 58 Prüfungen in der CI")},
    {"h": L("مساعد يسأل قبل أن يفعل", "A helper that asks first", "Ein Helfer, der zuerst fragt"), "ev": "lab",
     "p": L("محلي أولاً، مطفأ افتراضياً، وبالقدرات التي سمحت بها فقط – ولا يستطيع توسيعها بنفسه. الإرسال والحذف والدفع يسأل عنها النظام في نافذته الخاصة.",
            "Local first, off by default, only with the abilities you allowed – and it cannot widen them itself. Sending, deleting and paying are asked by the system in its own window.",
            "Zuerst lokal, standardmäßig aus, nur mit freigegebenen Fähigkeiten – die er nicht selbst erweitern kann. Senden, Löschen und Zahlen fragt das System im eigenen Fenster."),
     "src": L("الإثبات: اختبارات في CI؛ على الجهاز يجيب النموذج المحلي، وورقة المساعد لم تُختبر هناك بعد", "Proof: tests in CI; on the device the local model answers, the helper sheet is not yet tested there", "Beleg: Tests in der CI; am Gerät antwortet das lokale Modell, das Helfer-Blatt ist dort noch nicht geprüft")},
    {"h": L("صغير", "Small", "Klein"), "ev": "pub",
     "p": L("صورة التثبيت 0.9.9 حجمها 221 ميغابايت (مضغوطة). للمقارنة: Ubuntu 26.04.1 Desktop ‏6.5 غيغابايت. يأتي Ultar ببرامج أقل؛ والمزيد من المتجر.",
            "The 0.9.9 installer image is 221 MB (compressed). For comparison: Ubuntu 26.04.1 Desktop is 6.5 GB. Ultar brings fewer programs; more come from the store.",
            "Das Installationsabbild 0.9.9 ist 221 MB groß (komprimiert). Zum Vergleich: Ubuntu 26.04.1 Desktop 6,5 GB. Ultar bringt weniger Programme mit; weitere kommen aus dem Store."),
     "src": L("المصدر: [قائمة الإصدارات](/releases/) ‏(2026-12-19)، وreleases.ubuntu.com ‏(2026-12-10)", "Source: [list of releases](/releases/) (2026-12-19), releases.ubuntu.com (2026-12-10)", "Quelle: [Liste der Ausgaben](/releases/) (19.12.2026), releases.ubuntu.com (10.12.2026)")},
    {"h": L("هادئ في وضع الخمول", "Calm when idle", "Ruhig im Leerlauf"), "ev": "dev",
     "p": L("على Beelink GTi15 Ultra تبقى النواة ساكنة 98.3–99.6% من الوقت عبر 16 نواة عندما لا يُطلب منها شيء – ما يعني طاقة أقل ومروحة أهدأ.",
            "On the Beelink GTi15 Ultra the kernel rests 98.3–99.6 % of the time across 16 cores when nothing is asked of it – less power, a quieter fan.",
            "Am Beelink GTi15 Ultra ruht der Kern 98,3–99,6 % der Zeit über 16 Kerne, wenn nichts zu tun ist – weniger Strom, leiserer Lüfter."),
     "src": L("الإثبات: قياسات على الجهاز، 2026-12-10 و2026-12-11", "Proof: measurements on the device, 2026-12-10 and 2026-12-11", "Beleg: Messungen am Gerät, 10. und 11.12.2026")},
    {"h": L("العربية لغة الأصل", "Arabic as the source language", "Arabisch als Ausgangssprache"), "ev": "ci",
     "p": L("كل نص يُكتب أولاً بالعربية: صيغ الجمع الست، والتاريخ الهجري على شاشة القفل، وبحث يتجاوز الحركات. ثم الإنجليزية والألمانية.",
            "Every text is written in Arabic first: the six plural forms, the Hijri date on the lock screen, a search that skips vowel marks. English and German follow.",
            "Jeder Text entsteht zuerst auf Arabisch: sechs Mehrzahlformen, Hijri-Datum auf dem Sperrbildschirm, eine Suche, die Vokalzeichen übergeht. Englisch und Deutsch folgen."),
     "src": L("الإثبات: صور الشاشة من CI واختبارات اللغة", "Proof: CI screenshots and language tests", "Beleg: Bildschirmfotos der CI und Sprachtests")},
    {"h": L("تعريفات خارج النواة", "Drivers outside the kernel", "Treiber außerhalb des Kerns"), "ev": "dev",
     "p": L("تعريفات Wi‑Fi وUSB والصوت والشبكة تعمل كعمليات معزولة، لكلٍّ منها مجال ذاكرة خاص. إن تعطّل أحدها، أوقفت النواة الجهاز وأعادت ضبطه حيث يمكن وشغّلت التعريف من جديد – ويعيد Wi‑Fi الاتصال وحده؛ وجهاز لا يمكن إعادة ضبطه يبقى محجوباً حتى إعادة التشغيل.",
            "The Wi-Fi, USB, sound and network drivers run as isolated processes, each in its own memory domain. If one fails, the kernel stops the device, resets it where the device allows and starts the driver again – Wi-Fi joins again by itself; a device that cannot be reset stays blocked until the next restart.",
            "Die Treiber für WLAN, USB, Ton und Netz laufen als abgeschottete Prozesse, jeder in eigener Speicher-Domäne. Fällt einer aus, stoppt der Kern das Gerät, setzt es zurück, wo das Gerät es erlaubt, und startet den Treiber neu – das WLAN tritt von selbst wieder bei; ein Gerät ohne Reset bleibt bis zum Neustart gesperrt."),
     "src": L("الإثبات: على Beelink GTi15 Ultra – إنهاء كل تعريف وإيقاف DMA عمداً، ثم العودة وحدها (2026-12-19)", "Proof: on the Beelink GTi15 Ultra – every driver killed and DMA stopped on purpose, then back by itself (2026-12-19)", "Beleg: am Beelink GTi15 Ultra – jeder Treiber beendet und DMA absichtlich gestoppt, danach von selbst wieder da (19.12.2026)")},
]

STATUS_NOW = {
    "ok": [
        L("الإقلاع عبر UEFI على حواسيب x86_64: على Beelink GTi15 Ultra، وفي VMware وQEMU", "Start via UEFI on x86_64 computers: on the Beelink GTi15 Ultra, in VMware and QEMU", "Start über UEFI auf x86_64-Rechnern: am Beelink GTi15 Ultra, in VMware und QEMU"),
        L("جلسة سطح المكتب: مركّب النوافذ، الشريط، شاشة القفل، حوارات النظام", "The desktop session: compositor, bar, lock screen, system dialogs", "Die Desktop-Sitzung: Compositor, Leiste, Sperrbildschirm, Systemdialoge"),
        L("المتجر والإعدادات والملفات كتطبيقات مستقلة، وحزم موقّعة من خادم المتجر", "Store, Settings and Files as separate apps, and signed packages from the store server", "Store, Einstellungen und Dateien als eigene Apps, signierte Pakete vom Store-Server"),
        L("تحديثات النظام الموقّعة على النسختين A/B مع الرجوع التلقائي (عبر الشبكة من 0.8.1؛ وصدر 0.9.0 كتحديث)", "Signed system updates on the two A/B copies with automatic fallback (over the network from 0.8.1; 0.9.0 is out as an update)", "Signierte System-Updates auf zwei A/B-Kopien mit automatischem Rückfall (über das Netz ab 0.8.1; 0.9.0 ist als Update veröffentlicht)"),
        L("الملفات ومحرّر النصوص والطرفية ومتصفح وضع القراءة، وقارئ PDF ومعالج النصوص والجداول", "Files, text editor, terminal and a reading-mode browser, plus PDF reader, word processor and spreadsheets", "Dateien, Texteditor, Terminal und ein Browser im Lesemodus, dazu PDF-Leser, Textverarbeitung und Tabellen"),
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


# ---- home (WEB-1, 2026-12-20): product page of an independent OS – what it is, what is different, for whom,
# how to check it. Every security sentence matches /security/ and STAND.md (evidence marks as in EV).
page("", "home", L("الرئيسية", "Home", "Start"), hero=True,
     desc=L("Ultar OS: نظام تشغيل مستقل بنواة خاصة بلغة Rust، ليس مبنياً على Linux. عزل التطبيقات والتعريفات، وسلسلة إقلاع موقّعة، وتحديثات A/B، وذكاء اصطناعي محلي – مع درجة إثبات لكل ادعاء.",
            "Ultar OS: an independent operating system with its own kernel in Rust, not based on Linux. Isolated apps and drivers, a signed boot chain, A/B updates and local AI – with an evidence level for every claim.",
            "Ultar OS: ein unabhängiges Betriebssystem mit eigenem Kern in Rust, nicht auf Linux aufgebaut. Abgeschottete Apps und Treiber, signierte Startkette, A/B-Updates und lokale KI – mit Belegstufe für jede Aussage."),
     blocks=[
    ("hero", {
        "badge": L("Ultar OS · الإصدار 1", "Ultar OS · Release 1", "Ultar OS · Release 1"),
        "h1": L("نظام تشغيل مستقل. أمان قابل للتحقق. تحكّم كامل بالنظام.",
                "Independent operating system. Verifiable security. Full system control.",
                "Unabhängiges Betriebssystem. Nachprüfbare Sicherheit. Volle Kontrolle über das System."),
        "lead": L("Ultar OS نظام تشغيل بنواة خاصة مكتوبة بلغة Rust – ليس توزيعة Linux. التطبيقات والخدمات وتعريفات الأجهزة تعمل معزولة بعضها عن بعض، وكل مرحلة من الإقلاع موقّعة، وكل ادعاء أمني على هذا الموقع يحمل درجة إثباته. لسطح المكتب والخادم ومحطات العمل الآمنة للذكاء الاصطناعي المحلي.",
                  "Ultar OS is an operating system with its own kernel written in Rust – not a Linux distribution. Apps, services and device drivers run isolated from each other, every stage of the start is signed, and every security claim on this site carries its evidence level. For desktops, servers and secure workstations for local AI.",
                  "Ultar OS ist ein Betriebssystem mit eigenem, in Rust geschriebenem Kern – keine Linux-Distribution. Apps, Dienste und Gerätetreiber laufen voneinander abgeschottet, jede Stufe des Starts ist signiert, und jede Sicherheitsaussage auf dieser Seite trägt ihre Belegstufe. Für Desktop, Server und sichere Arbeitsplätze für lokale KI."),
        "btns": [(L("استكشف Ultar OS", "Explore Ultar OS", "Ultar OS entdecken"), "#architecture", "primary"),
                 (L("اطلب عرضاً تقنياً", "Request a technical demo", "Technische Demo anfragen"), "/enterprise/#evaluation", ""),
                 (L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), "/security/", "")],
        "tags": [(L("نواة Rust", "Rust kernel", "Rust-Kern"), "/kernel/"),
                 (L("تعريفات معزولة", "Isolated drivers", "Abgeschottete Treiber"), "/security/#drivers"),
                 (L("Secure Boot بمفاتيحنا", "Secure Boot, own keys", "Secure Boot, eigene Schlüssel"), "/security/#boot"),
                 (L("ذكاء اصطناعي محلي", "Local AI", "Lokale KI"), "#ai"),
                 (L("هاجِم Ultar – بإذن", "Attack Ultar – allowed", "Ultar angreifen – erlaubt"), "/security/test/")],
        "latest": True, "img": "qemu-settings",
        "alt": L("شاشة حقيقية من Ultar OS: الإعدادات بالعربية، في المحاكي QEMU", "A real screen of Ultar OS: Settings in Arabic, running in the QEMU emulator", "Echter Bildschirm von Ultar OS: die Einstellungen auf Arabisch, im Emulator QEMU"),
    }),
    ("sec", {"id": "architecture", "h": L("ما الذي يختلف تقنياً", "What is technically different", "Was technisch anders ist"),
             "lead": L("ليس سطح مكتب فوق Linux، بل نظام كامل من النواة حتى التطبيقات. كل طبقة تعتمد فقط على ما تحتها، وتتحقق من ذلك أداة عند كل تغيير.",
                       "Not a desktop on top of Linux, but a whole system from the kernel to the apps. Each layer depends only on the ones below, checked by a tool on every change.",
                       "Kein Desktop auf Linux, sondern ein ganzes System vom Kern bis zu den Apps. Jede Schicht hängt nur von den darunterliegenden ab, geprüft von einem Werkzeug bei jeder Änderung."),
             "body": [("svg", "layers", None),
                      ("evlegend",),
                      ("proof", STRENGTHS[:6], 3)]}),
    ("sec", {"alt": True, "id": "products", "h": L("لسطح المكتب والخادم ومحطات الذكاء الاصطناعي", "For desktops, servers and AI workstations", "Für Desktop, Server und KI-Arbeitsplätze"),
             "lead": L("صورة تثبيت واحدة لمعمارية x86_64 مع UEFI؛ تختار عند التثبيت بين سطح المكتب والخادم.",
                       "One installer image for x86_64 with UEFI; you choose desktop or server during installation.",
                       "Ein Installationsabbild für x86_64 mit UEFI; bei der Installation wählen Sie Desktop oder Server."),
             "body": [("cards", [
                 {"k": "Ultar Desktop", "h": L("محطة عمل بواجهتها الخاصة", "A workstation with its own interface", "Ein Arbeitsplatz mit eigener Oberfläche"),
                  "p": L("مركّب نوافذ خاص، وملفات، وطرفية، ومتصفح، ومكتب، وإعدادات؛ كل تطبيق في خليته، وما يحتاج صلاحية يسألك النظام عنه في نافذته.",
                         "Its own compositor, files, terminal, browser, office and settings; every app in its own cell, and whatever needs a right is asked by the system in its own window.",
                         "Eigener Compositor, Dateien, Terminal, Browser, Büro und Einstellungen; jede App in ihrer Zelle, und was ein Recht braucht, fragt das System in seinem eigenen Fenster."),
                  "href": "/desktop/"},
                 {"k": "Ultar Server", "h": L("بلا شاشة، بأقل سطح هجوم", "Headless, with a small attack surface", "Ohne Bildschirm, mit kleiner Angriffsfläche"),
                  "p": L("SSH بالمفاتيح فقط وكل جلسة بلا صلاحيات النظام، ولكل خدمة مستخدمها، وجدار ناري يسمح لكل خدمة بما تحتاجه فقط، وتحديثات A/B موقّعة.",
                         "SSH with keys only and every session without system rights, a user per service, a firewall that allows each service only what it needs, and signed A/B updates.",
                         "SSH nur mit Schlüsseln und jede Sitzung ohne Systemrechte, ein Benutzer je Dienst, eine Firewall, die jedem Dienst nur das Nötige erlaubt, und signierte A/B-Updates."),
                  "href": "/server/"},
                 {"k": "Secure AI", "h": L("ذكاء اصطناعي على عتادك", "AI on your own hardware", "KI auf Ihrer eigenen Hardware"),
                  "p": L("النموذج يعمل محلياً على المعالج أو الرسوميات أو وحدة NPU، عبر خدمة معزولة؛ والمساعد لا يفعل إلا ما سمحت به، والخطير يحتاج موافقتك.",
                         "The model runs locally on the processor, the graphics chip or the NPU, behind an isolated service; the helper does only what you allowed, and anything dangerous needs your confirmation.",
                         "Das Modell läuft lokal auf Prozessor, Grafik oder NPU hinter einem abgeschotteten Dienst; der Helfer tut nur, was Sie erlaubt haben, und Gefährliches braucht Ihre Bestätigung."),
                  "href": "/assistant/"},
             ], 3),
                 ("note", L("توجد أيضاً واجهة تجريبية للهاتف ([Ultar للهاتف](/phone/))؛ وهي ليست جزءاً من تركيز المنتج في الإصدار 1.",
                            "There is also an experimental phone interface ([Ultar Phone](/phone/)); it is not part of the product focus of Release 1.",
                            "Es gibt außerdem eine experimentelle Handy-Oberfläche ([Ultar Handy](/phone/)); sie gehört nicht zum Produktschwerpunkt von Release 1."))]}),
    ("sec", {"id": "security", "body": [("split", {
        "k": L("الأمان", "Security", "Sicherheit"),
        "h": L("الإقلاع والعزل والتحديث – موقّع ومعزول ومثبَت", "Boot, isolation and updates – signed, isolated, proven", "Start, Abschottung und Updates – signiert, abgeschottet, belegt"),
        "ps": [L("جهازك لا يثق بخادمنا: يفحص بنفسه توقيع كل ما يقلعه ويثبّته، ويرفض غير الموقّع. ولكل نقطة درجة إثباتها.",
                 "Your device does not trust our server: it checks the signature of everything it starts and installs, and refuses what is unsigned. Every point carries its evidence level.",
                 "Ihr Gerät vertraut unserem Server nicht: Es prüft selbst die Signatur von allem, was es startet und installiert, und lehnt Unsigniertes ab. Jeder Punkt trägt seine Belegstufe.")],
        "list": [L("Secure Boot بمفاتيحنا الخاصة (PK وKEK وdb): يقلع الإصدار الموقّع ويُرفض البرنامج غير الموقّع {{dev}}",
                   "Secure Boot with our own keys (PK, KEK, db): the signed release starts, an unsigned program is refused {{dev}}",
                   "Secure Boot mit eigenen Schlüsseln (PK, KEK, db): die signierte Ausgabe startet, ein unsigniertes Programm wird abgewiesen {{dev}}"),
                 L("تعريفات Wi‑Fi والشبكة وUSB والصوت كعمليات، كلٌّ في نطاق IOMMU خاص {{dev}}",
                   "Wi-Fi, network, USB and sound drivers as processes, each in its own IOMMU domain {{dev}}",
                   "WLAN-, Netz-, USB- und Tontreiber als Prozesse, jeder in eigener IOMMU-Domäne {{dev}}"),
                 L("تحديث A/B بإقلاع تجريبي ورجوع تلقائي، ورفض النسخ الأقدم {{ci}}",
                   "A/B update with a trial start and automatic fallback, older versions refused {{ci}}",
                   "A/B-Update mit Probestart und automatischem Rückfall, ältere Fassungen abgelehnt {{ci}}"),
                 L("تشفير قسم البيانات دائماً (LUKS2)، والمفتاح مختوم في شريحة TPM مع PIN أو بعبارة مرور {{ci}}",
                   "The data partition is always encrypted (LUKS2), its key sealed in the TPM with a PIN, or a passphrase {{ci}}",
                   "Die Datenpartition ist immer verschlüsselt (LUKS2), ihr Schlüssel im TPM mit PIN versiegelt oder per Passphrase {{ci}}")],
        "btns": [(L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), "/security/", "primary"),
                 (L("مصفوفة الإثبات", "Evidence matrix", "Belegmatrix"), "/security/#evidence", "")],
        "img": "permission", "alt": L("حوار صلاحية يصدره النظام (صورة الاختبار الآلي)", "A permission dialog of the system (automatic test image)", "Ein Rechte-Dialog des Systems (automatisches Prüfbild)")})]}),
    ("sec", {"alt": True, "id": "audience", "h": L("لمن صُمّم Ultar OS", "Who Ultar OS is for", "Für wen Ultar OS gedacht ist"),
             "body": [("cards", [
                 {"h": L("الجهات الحكومية", "Public authorities", "Behörden"),
                  "p": L("نظام لا يعتمد على نواة أو متجر أو خادم تحديث خارجي: سلسلة الثقة ومفاتيح التوقيع وقرار التحديث بيد المشغّل.",
                         "A system that does not depend on an outside kernel, store or update server: the chain of trust, the signing keys and the update decision stay with the operator.",
                         "Ein System, das nicht von fremdem Kern, Store oder Update-Server abhängt: Vertrauenskette, Signierschlüssel und Update-Entscheidung bleiben beim Betreiber."),
                  "href": "/enterprise/", "more": L("التقييم التقني", "Technical evaluation", "Technische Evaluation")},
                 {"h": L("الشركات", "Companies", "Unternehmen"),
                  "p": L("سلامة النظام بالتوقيع والفحص بالكتل، وبيانات مشفّرة، وتطبيقات لا ترى إلا ما سُمح لها به.",
                         "System integrity through signatures and block-wise checks, encrypted data, and apps that see only what they were allowed.",
                         "Systemintegrität durch Signaturen und blockweise Prüfung, verschlüsselte Daten und Apps, die nur sehen, was ihnen erlaubt ist."),
                  "href": "/security/", "more": L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur")},
                 {"h": L("المطوّرون وصنّاع القرار التقني", "Developers and technical decision makers", "Entwickler und technische Entscheider"),
                  "p": L("الشيفرة مفتوحة للقراءة على GitHub: النواة والخدمات والاختبارات، ونصوص الهجوم التي يمكن إعادة تشغيلها.",
                         "The code is open to read on GitHub: kernel, services, tests, and attack scripts you can run again.",
                         "Der Code ist auf GitHub lesbar: Kern, Dienste, Tests und Angriffsskripte, die Sie selbst wiederholen können."),
                  "href": "/kernel/", "more": L("النواة", "The kernel", "Der Kern")},
                 {"h": L("محطات الذكاء الاصطناعي المحلي", "Local AI workstations", "Lokale KI-Arbeitsplätze"),
                  "p": L("النموذج والبيانات على جهازك؛ ولا يتصل شيء بالخارج إلا بإذنك.",
                         "Model and data on your device; nothing connects outside without your permission.",
                         "Modell und Daten auf Ihrem Gerät; nichts verbindet sich nach außen ohne Ihre Erlaubnis."),
                  "href": "/assistant/", "more": L("المساعد", "The helper", "Der Helfer")},
             ], 4)]}),
    ("sec", {"id": "ai", "body": [("split", {
        "rev": True,
        "k": L("الذكاء الاصطناعي المحلي", "Local AI", "Lokale KI"),
        "h": L("مساعد يفكّر على جهازك ولا يتجاوز صلاحياته", "A helper that thinks on your device and stays within its rights", "Ein Helfer, der auf Ihrem Gerät denkt und in seinen Rechten bleibt"),
        "ps": [L("اطلب بكلماتك – «افتح الملفات»، «أطفئ البلوتوث» – فينفّذ المساعد عبر النظام بأدوات ثابتة وصلاحيات ضيقة. كل خطوة مرئية، والإرسال والحذف والدفع يسألك عنها النظام في نافذته. وهو مطفأ حتى تشغّله.",
                 "Ask in your own words – “open Files”, “turn Bluetooth off” – and the helper acts through the system with fixed tools and narrow rights. Every step is visible; sending, deleting and paying are asked by the system in its own window. It stays off until you switch it on.",
                 "Bitten Sie in eigenen Worten – „Dateien öffnen“, „Bluetooth aus“ – und der Helfer handelt über das System mit festen Werkzeugen und engen Rechten. Jeder Schritt ist sichtbar; Senden, Löschen und Bezahlen fragt das System in seinem eigenen Fenster. Er bleibt aus, bis Sie ihn einschalten."),
               L("**مُقاس:** نموذج Qwen4‑35B‑A3B ‏(UD‑Q4_K_XL) بمسار الحساب الخاص `ultar-infer` على الرسوميات المدمجة في Beelink GTi15 Ultra ‏(Intel Core Ultra 9 285H، ‏Vulkan)، تحت نواة Ultar ببرنامج اختبار ونواة مخبرية: ‏17.8 رمزاً/ثانية، و26.5 مع التنبؤ المسبق (MTP) دون فقدان في الدقة (2026-12-15) {{dev}}. أما المساعد في النظام فما زال يحسب على المعالج.",
                 "**Measured:** Qwen4-35B-A3B (UD-Q4_K_XL) on our own compute path `ultar-infer`, on the integrated graphics of the Beelink GTi15 Ultra (Intel Core Ultra 9 285H, Vulkan), under the Ultar kernel with a test program and a lab kernel: 17.8 tokens/s, 26.5 with look-ahead (MTP) without loss of accuracy (2026-12-15) {{dev}}. The helper in the system still computes on the processor.",
                 "**Gemessen:** Qwen4-35B-A3B (UD-Q4_K_XL) auf dem eigenen Rechenweg `ultar-infer`, auf der integrierten Grafik des Beelink GTi15 Ultra (Intel Core Ultra 9 285H, Vulkan), unter dem Ultar-Kern mit Prüfprogramm und Laborkern: 17,8 Token/s, 26,5 mit Vorausschau (MTP) ohne Genauigkeitsverlust (15.12.2026) {{dev}}. Der Helfer im System rechnet bisher auf dem Prozessor."),
               L("وعلى وحدة NPU في الجهاز نفسه: تحويل الكلام إلى نص (Whisper small) في نحو 0.36 ثانية لكل طلب تحت نواة Ultar (نواة فحص مخبرية، 2026-12-14) {{dev}}",
                 "On the NPU of the same device: speech to text (Whisper small) in about 0.36 s per request under the Ultar kernel (lab test kernel, 2026-12-14) {{dev}}",
                 "Auf der NPU desselben Geräts: Sprache zu Text (Whisper small) in etwa 0,36 s je Anfrage unter dem Ultar-Kern (Laborprüfkern, 14.12.2026) {{dev}}")],
        "aside": ("ladder", [
            (L("نموذج على جهازك", "A model on your device", "Ein Modell auf Ihrem Gerät"), L("أفضل خيار: لا شيء يغادر الجهاز.", "The best choice: nothing leaves the device.", "Die beste Wahl: nichts verlässt das Gerät.")),
            (L("نموذج من جهاز مقترن", "A model of a paired device", "Ein Modell eines gekoppelten Geräts"), L("عبر المجموعة المشفّرة، إن سمح الجهاز بذلك.", "Through the encrypted mesh, if that device allows it.", "Über den verschlüsselten Verbund, wenn das Gerät es erlaubt.")),
            (L("نموذج سحابي بمفتاحك", "A cloud model with your key", "Ein Cloud-Modell mit Ihrem Schlüssel"), L("آخر خيار فقط، وبمفتاحك الخاص لدى المزوّد.", "Only as the last way, with your own key at the provider.", "Nur als letzter Weg, mit Ihrem eigenen Schlüssel beim Anbieter.")),
            (L("أصغر مساعدة", "The smallest help", "Die kleinste Hilfe"), L("أوامر ثابتة وأجوبة عن النظام بثلاث لغات – دون أي نموذج.", "Fixed commands and answers about the system in three languages – without any model.", "Feste Befehle und Antworten zum System in drei Sprachen – ganz ohne Modell.")),
        ]),
        "btns": [(L("المساعد والقياسات", "The helper and its measurements", "Der Helfer und seine Messungen"), "/assistant/", "")]})]}),
    ("sec", {"alt": True, "id": "mesh", "body": [("split", {
        "k": L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"),
        "h": L("أجهزتك فريق واحد", "Your devices, one team", "Ihre Geräte – ein Team"),
        "ps": [L("أجهزتك تُقرَن مرة واحدة برمز من ستة أرقام، وتتبادل العمل والملفات والحافظة – مشفّرة من طرف إلى طرف، ولا يصل شيء دون أن يسألك الجهاز الهدف.",
                 "Your devices pair once with a six-digit code and pass work, files and the clipboard between them – end-to-end encrypted, and nothing arrives without the target device asking you.",
                 "Ihre Geräte werden einmal mit einem sechsstelligen Code gekoppelt und geben Arbeit, Dateien und Zwischenablage weiter – Ende-zu-Ende verschlüsselt, und nichts kommt an, ohne dass das Zielgerät fragt."),
               L("مبني ومختبَر على Linux {{lab}}", "Built and tested on Linux {{lab}}", "Gebaut und unter Linux getestet {{lab}}")],
        "btns": [(L("مجموعة الأجهزة", "Device mesh", "Geräteverbund"), "/mesh/", "")],
        "video": "verbund", "alt": L("رسم متحرك: الإقران، ثم التمرير، الجهاز الهدف يسأل، والمتابعة في الموضع نفسه", "Animation: pair, hand on, the target device asks, carry on at the same place", "Animation: koppeln, weitergeben, das Zielgerät fragt, an derselben Stelle weitermachen")})]}),
    ("sec", {"id": "verify", "h": L("تحقّق بدلاً من أن تثق", "Verify instead of trusting", "Prüfen statt vertrauen"),
             "lead": L("كل ما يلزم لفحص Ultar OS بشكل مستقل متاح للعامة.", "Everything needed to check Ultar OS independently is public.", "Alles, was eine unabhängige Prüfung von Ultar OS braucht, ist öffentlich."),
             "body": [("cards", [
                 {"h": L("الشيفرة المصدرية", "Source code", "Quellcode"),
                  "p": L("المستودع العام على GitHub: النواة والخدمات والتطبيقات والاختبارات ووثائق الحالة.", "The public repository on GitHub: kernel, services, apps, tests and status documents.", "Das öffentliche Repository auf GitHub: Kern, Dienste, Apps, Tests und Stand-Dokumente."),
                  "href": REPO, "more": "GitHub"},
                 {"h": L("مصفوفة الإثبات", "Evidence matrix", "Belegmatrix"),
                  "p": L("لكل وظيفة أمنية: أين جرى إثباتها – على الجهاز، أو في المحاكي، أو على Linux – وما حدودها.", "For every security function: where it was proven – on the device, in the emulator or on Linux – and where its limits are.", "Für jede Sicherheitsfunktion: wo sie belegt ist – am Gerät, im Emulator oder unter Linux – und wo ihre Grenzen liegen."),
                  "href": "/security/#evidence"},
                 {"h": L("اختبار الاختراق", "Attack test", "Angriffstest"),
                  "p": L("هجمات قابلة للتكرار، ومقارنة مقاسة مع Ubuntu 26.04، وإذن صريح بمحاولة الاختراق.", "Repeatable attacks, a measured comparison with Ubuntu 26.04, and explicit permission to try to break in.", "Wiederholbare Angriffe, ein gemessener Vergleich mit Ubuntu 26.04 und die ausdrückliche Erlaubnis, einzubrechen."),
                  "href": "/security/test/"},
                 {"h": L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"),
                  "p": L("أي جهاز جرى عليه ماذا – مع فصل واضح بين الجهاز الحقيقي والمحاكي.", "Which device ran what – with a clear line between the real device and the emulator.", "Welches Gerät was ausgeführt hat – klar getrennt nach echtem Gerät und Emulator."),
                  "href": "/hardware/"},
                 {"h": L("الإصدارات والتواقيع", "Releases and signatures", "Ausgaben und Signaturen"),
                  "p": L("كل ملف مع بصمة SHA‑256 وتوقيع Ed25519، ودليل التحقق خطوة بخطوة.", "Every file with a SHA-256 fingerprint and an Ed25519 signature, and a step-by-step verification guide.", "Jede Datei mit SHA-256-Prüfsumme und Ed25519-Signatur, dazu eine Prüfanleitung Schritt für Schritt."),
                  "href": "/install/verify/"},
                 {"h": L("الإبلاغ عن ثغرة", "Report a vulnerability", "Schwachstelle melden"),
                  "p": L("عنوان واحد معروف في security.txt، ومهلة إفصاح 90 يوماً.", "One known address in security.txt, and a 90-day disclosure window.", "Eine bekannte Adresse in security.txt und eine Offenlegungsfrist von 90 Tagen."),
                  "href": "/security/#report"},
             ], 3)]}),
    ("sec", {"alt": True, "h": L("صور من النظام", "A look at the system", "Ein Blick ins System"),
             "lead": L("شاشات حقيقية من النظام وهو يعمل في المحاكي QEMU (بناء من main ‏f27261d بإصدار 0.9.9، ‏2026-12-20، بالعربية)، وصور من برنامج الواجهة نفسه (صور الاختبار الآلي). كل صورة تحمل مصدرها.",
                       "Real screens of the running system in the QEMU emulator (built from main f27261d, release 0.9.9, 2026-12-20, in Arabic), and pictures from the interface software itself (its automatic test images). Every picture names its source.",
                       "Echte Bildschirme des laufenden Systems im Emulator QEMU (gebaut aus main f27261d, Ausgabe 0.9.9, 20.12.2026, auf Arabisch) und Bilder aus der Oberflächen-Software selbst (ihre automatischen Prüfbilder). Jedes Bild nennt seine Quelle."),
             "body": [("gal", [
                 ("qemu-lock", L("شاشة القفل مع التاريخ الهجري", "Lock screen with the Hijri date", "Sperrbildschirm mit Hijri-Datum"), "ci"),
                 ("qemu-settings", L("الإعدادات: الصفحة الرئيسية", "Settings: the start page", "Einstellungen: Startseite"), "ci"),
                 ("qemu-files", L("الملفات", "Files", "Dateien"), "ci"),
                 ("helper", L("المساعد: كل خطوة مرئية، والخطير ينتظر موافقتك – صورة اختبار", "The helper: every step visible, dangerous ones wait for you – test image", "Der Helfer: jeder Schritt sichtbar, Gefährliches wartet auf Sie – Prüfbild"), "lab"),
                 ("mesh-set", L("المجموعة في الإعدادات: الأجهزة المقترنة وصلاحياتها – صورة اختبار", "Mesh in Settings: paired devices and their rights – test image", "Verbund in den Einstellungen: gekoppelte Geräte und ihre Rechte – Prüfbild"), "lab"),
                 ("permission", L("حوار صلاحية يصدره النظام – صورة اختبار", "A permission dialog of the system – test image", "Rechte-Dialog des Systems – Prüfbild"), "lab"),
             ])]}),
    ("sec", {"id": "organizations", "body": [("split", {
        "k": L("للمؤسسات", "For organizations", "Für Organisationen"),
        "h": L("تقييم تقني أو عرض مُراقَب", "A technical evaluation or a controlled demonstration", "Technische Evaluation oder kontrollierte Vorführung"),
        "ps": [L("للجهات الحكومية والشركات: نعرض البنية ونتائج الاختبارات على جهاز اختبار، أو نقدّم نسخة تقييم لبيئتك. العرض ليس اعتماداً أمنياً للإنتاج.",
                 "For authorities and companies: we show the architecture and the test results on a test device, or provide an evaluation build for your environment. A demonstration is not a security approval for production.",
                 "Für Behörden und Unternehmen: Wir zeigen Architektur und Prüfergebnisse an einem Testgerät oder stellen einen Evaluationsbau für Ihre Umgebung bereit. Eine Vorführung ist keine Sicherheitsfreigabe für den Produktivbetrieb.")],
        "btns": [(L("للمؤسسات", "For organizations", "Für Organisationen"), "/enterprise/", "primary"),
                 (L("اطلب عرضاً تقنياً", "Request a technical demo", "Technische Demo anfragen"), "mailto:info@code-craft.tech?subject=Ultar%20OS%20%E2%80%93%20Technical%20demo", "")],
        "aside": ("kv", [
            (L("المطوّر والمالك", "Developer and owner", "Entwickler und Inhaber"), "KM Code Craft"),
            (L("الإصدار الحالي", "Current release", "Aktuelle Ausgabe"), L("الإصدار 1 (0.9.9)، القناة المستقرة", "Release 1 (0.9.9), stable channel", "Release 1 (0.9.9), Kanal stable")),
            (L("المعمارية", "Architecture", "Architektur"), "x86_64 · UEFI"),
            (L("الجهاز المرجعي", "Reference device", "Referenzgerät"), "Beelink GTi15 Ultra"),
            (L("التواصل", "Contact", "Kontakt"), "[info@code-craft.tech](mailto:info@code-craft.tech)"),
        ])})]}),
    ("sec", {"alt": True, "h": L("آخر الأخبار", "Latest news", "Neuigkeiten"), "body": [("news", 3), ("btns", [(L("كل الأخبار", "All news", "Alle Neuigkeiten"), "/news/", "")])]}),
    ("sec", {"id": "contact", "h": L("أسئلة؟ نحن هنا.", "Questions? We are here.", "Fragen? Wir sind da."),
             "lead": L("اكتب لنا على [info@code-craft.tech](mailto:info@code-craft.tech) – بالعربية أو الإنجليزية أو الألمانية.", "Write to us at [info@code-craft.tech](mailto:info@code-craft.tech) – in Arabic, English or German.", "Schreiben Sie uns an [info@code-craft.tech](mailto:info@code-craft.tech) – auf Arabisch, Englisch oder Deutsch."),
             "body": [("btns", [(L("أسئلة شائعة", "Questions and answers", "Häufige Fragen"), "/support/", ""), (L("تنزيل Ultar OS", "Download Ultar OS", "Ultar OS herunterladen"), "/download/", "primary")])]}),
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
                    "lead": L(f"قيس في {v['datum']} في تشغيل CI ‏{link}: بطاقة الشبكة الافتراضية نفسها، والمهاجم نفسه، وقائمة الهجمات نفسها. Ubuntu: صورة السحابة للخادم 26.04 كما تنشرها Canonical (فيها SSH مفعّل افتراضياً، وهذا معتاد للخوادم؛ Ubuntu Desktop يشغّل بدلاً منه خدمات أخرى مثل mDNS وCUPS، لم تُقس هنا). Ultar: قرص سطح المكتب المثبَّت من main. وحيث يتساويان، يظهر ذلك في الجدول.",
                              f"Measured on {v['datum']} in CI run {link}: the same virtual network card, the same attacker, the same list of attacks. Ubuntu: the 26.04 server cloud image as Canonical publishes it (SSH is on by default there, as usual for servers; Ubuntu Desktop runs other services instead, such as mDNS and CUPS, not measured here). Ultar: the installed desktop disk from main. Where both are equal, the table says so.",
                              f"Gemessen am {v['datum']} im CI-Lauf {link}: dieselbe virtuelle Netzkarte, derselbe Angreifer, dieselbe Liste von Angriffen. Ubuntu: das Server-Cloud-Abbild 26.04, wie Canonical es veröffentlicht (dort ist SSH ab Werk an, für Server üblich; Ubuntu Desktop hat stattdessen andere Dienste wie mDNS und CUPS, hier nicht gemessen). Ultar: die installierte Desktop-Platte aus main. Wo beide gleich sind, steht es in der Tabelle."),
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
    return ("sec", {"id": "app-angriff", "h": L("البرنامج المهاجم نفسه: تطبيق في Ultar، برنامج عادي في Ubuntu", "The same attacking program: an app on Ultar, an ordinary program on Ubuntu", "Dasselbe angreifende Programm: App unter Ultar, gewöhnliches Programm unter Ubuntu"),
                    "lead": L(f"في تشغيل CI نفسه ‏{link}، البرنامج نفسه (التطبيق الخبيث في اختبار مشغّل التطبيقات في Ultar) يحاول الأشياء نفسها. في Ubuntu يعمل كبرنامج عادي للشخص (من مجلد التنزيلات، مثل برنامج أو حزمة ‎.deb‏ منزّلة)؛ Ubuntu يقيّد حزم Snap وFlatpak بطريقة أخرى، ولم تُقس هنا. في Ultar يعمل كتطبيق من المتجر في خليّته على نواة Ultar (صورة الاختبار بإعدادات المشغّل كما تُسلَّم). وحيث يصدّ Ubuntu هجوماً، يظهر ذلك في الجدول.",
                              f"In the same CI run {link}, the same program (the malicious app of Ultar's app launcher test) tries the same things. On Ubuntu it runs as an ordinary program of the person (from Downloads, like a downloaded program or .deb package); Ubuntu confines Snap and Flatpak packages differently, not measured here. On Ultar it runs as a store app in its cell on the Ultar kernel (the test image with the launcher settings as shipped). Where Ubuntu blocks an attack, the table says so.",
                              f"Im selben CI-Lauf {link} versucht dasselbe Programm (die bösartige App des Ultar-Launcher-Tests) dasselbe. Unter Ubuntu läuft es als gewöhnliches Programm der Person (aus „Downloads“, wie ein heruntergeladenes Programm oder .deb-Paket); Snap- und Flatpak-Pakete schränkt Ubuntu anders ein, hier nicht gemessen. Unter Ultar läuft es als Store-App in ihrer Zelle auf dem Ultar-Kern (Prüfabbild mit den Launcher-Einstellungen ab Werk). Wo Ubuntu einen Angriff abwehrt, steht es in der Tabelle."),
                    "body": [("compare", [L("الهجوم", "Attack", "Angriff"), "Ultar OS", "Ubuntu 26.04"], rows),
                             ("note", L(f"البرنامج: ‏`ultar-launcher-testapp attack` ‏([المصدر]({REPO}/blob/main/system/core/ultar-launcher/tests/helpers/attack.rs))، يُشغَّل في Ubuntu عبر `tools/angriffstest/ubuntu-innen.py` وفي Ultar عبر `tools/kern-test/launcher-e2e.sh`.",
                                        f"The program: `ultar-launcher-testapp attack` ([source]({REPO}/blob/main/system/core/ultar-launcher/tests/helpers/attack.rs)), run on Ubuntu by `tools/angriffstest/ubuntu-innen.py` and on Ultar by `tools/kern-test/launcher-e2e.sh`.",
                                        f"Das Programm: `ultar-launcher-testapp attack` ([Quelle]({REPO}/blob/main/system/core/ultar-launcher/tests/helpers/attack.rs)), unter Ubuntu gestartet von `tools/angriffstest/ubuntu-innen.py`, unter Ultar von `tools/kern-test/launcher-e2e.sh`."))]})


VERGLEICH_SEC = ([_vg_section(VERGLEICH)] + ([_vg_app_section(VERGLEICH)] if (VERGLEICH["ultar"].get("app") and VERGLEICH["ubuntu"].get("app")) else [])) if VERGLEICH else []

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
                      ("p", L("وإضافةً إلى ذلك: البناء قابل للتكرار – النواة والمحمِّل و75 برنامجاً وصورة التثبيت كاملة تخرج متطابقة بتاً بتاً أينما ومتى بُنيت، فيمكن التحقق من أن الإصدار جاء من مصدره بالضبط {{ci}}",
                              "Also: builds are reproducible – kernel, loader, 75 programs and the whole installer image come out bit for bit the same wherever and whenever they are built, so a release can be checked to come from exactly its source {{ci}}",
                              "Dazu: Die Bauten sind reproduzierbar – Kern, Lader, 75 Programme und das ganze Installationsabbild entstehen bitgleich, wo und wann auch immer gebaut wird; so lässt sich prüfen, dass eine Ausgabe genau aus ihrem Quelltext stammt {{ci}}"))]}),
    ("sec", {"alt": True, "id": "compare", "h": L("بالمقارنة", "Side by side", "Im Vergleich"),
             "lead": L("حال ديسمبر 2026. أعمدة الأنظمة الأخرى تصف إصدارها المعتاد للمستخدمين؛ الإعدادات والبرامج الإضافية قد تغيّر الكثير. وحيث يتساوى نظام آخر مع Ultar، نقول ذلك.",
                       "As of December 2026. The columns of the other systems describe their usual edition for end users; settings and add-ons can change much. Where another system is equal to Ultar, we say so.",
                       "Stand Dezember 2026. Die Spalten der anderen Systeme beschreiben deren übliche Ausgabe für Endkunden; Einstellungen und Zusatzprogramme können vieles ändern. Wo ein anderes System gleichauf ist, sagen wir es."),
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
                  (L("Secure Boot بمفاتيح خاصة ← محمِّل ونواة موقّعان ← نظام تُفحص كل كتلة منه؛ القياس في TPM مثبت في المحاكي", "Secure Boot with own keys → signed loader and kernel → system checked block by block; TPM measurement proven in the emulator", "Secure Boot mit eigenen Schlüsseln → signierter Lader und Kern → System blockweise geprüft; TPM-Messung im Emulator belegt"), "dev"),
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
                  (L("221 ميغابايت – صورة التثبيت 0.9.9 (مضغوطة، ببرامج أقل)", "221 MB – installer image 0.9.9 (compressed, fewer programs)", "221 MB – Installationsabbild 0.9.9 (komprimiert, weniger Programme)"), "pub"),
                  L("6.5 غيغابايت – 26.04.1 Desktop ‏(ISO)", "6.5 GB – 26.04.1 Desktop (ISO)", "6,5 GB – 26.04.1 Desktop (ISO)"),
                  L("عدة غيغابايت", "Several GB", "Mehrere GB"),
                  L("عدة غيغابايت", "Several GB", "Mehrere GB"),
                  L("صورة لكل جهاز من صانعه", "One image per device from its maker", "Abbild je Gerät vom Hersteller")],
             ]),
             ("note", L("ما يميّز Ultar ليس بنداً واحداً بل اجتماعها معاً: نواة خاصة بلغة Rust، وعزل كل تطبيق، وبرامج Ubuntu في خلايا، وسلسلة إقلاع موقّعة بالكامل، وتحديثات A/B – في نظام واحد صغير، العربية فيه أولاً.",
                        "What sets Ultar apart is not one row but all of them together: its own kernel in Rust, every app isolated, Ubuntu programs in cells, a fully signed start chain and A/B updates – in one small system with Arabic first.",
                        "Was Ultar auszeichnet, ist nicht eine Zeile, sondern alle zusammen: eigener Kern in Rust, jede App abgeschottet, Ubuntu-Programme in Zellen, eine durchgehend signierte Startkette und A/B-Updates – in einem kleinen System, Arabisch zuerst."))]}),
    *VERGLEICH_SEC,
    ("sec", {"h": L("مقاس، لا مُقدَّر", "Measured, not estimated", "Gemessen, nicht geschätzt"),
             "body": [("proof", [
                 {"h": L("‏0.6 ثانية", "0.6 s", "0,6 s"), "ev": "ci",
                  "p": L("حتى تصبح النواة جاهزة في المحاكي: الوسيط 582 ميلي ثانية من 19 إقلاعاً (QEMU/KVM).", "until the kernel is ready in the emulator: median 582 ms over 19 starts (QEMU/KVM).", "bis der Kern im Emulator bereit ist: Median 582 ms aus 19 Starts (QEMU/KVM)."),
                  "src": L("CI على main ‏00bd4a8a، ‏2026-12-09", "CI on main 00bd4a8a, 2026-12-09", "CI auf main 00bd4a8a, 09.12.2026")},
                 {"h": L("‏2.4–2.8 ثانية", "2.4–2.8 s", "2,4–2,8 s"), "ev": "dev",
                  "p": L("حتى تصبح النواة جاهزة على Beelink GTi15 Ultra – مع حماية DMA لكل جهاز؛ خمس عمليات إقلاع.", "until the kernel is ready on the Beelink GTi15 Ultra – with DMA protection for every device; five starts.", "bis der Kern am Beelink GTi15 Ultra bereit ist – mit DMA-Schutz für jedes Gerät; fünf Starts."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("‏98.3–99.6%", "98.3–99.6 %", "98,3–99,6 %"), "ev": "dev",
                  "p": L("من الوقت تبقى النواة ساكنة في وضع الخمول، عبر 16 نواة.", "of the time the kernel rests when idle, across 16 cores.", "der Zeit ruht der Kern im Leerlauf, über 16 Kerne."),
                  "src": L("على الجهاز، 2026-12-10 و2026-12-11", "On the device, 2026-12-10 and 2026-12-11", "Am Gerät, 10. und 11.12.2026")},
                 {"h": L("‏0 أخطاء DMA", "0 DMA faults", "0 DMA-Fehler"), "ev": "dev",
                  "p": L("‏31 جهازاً كلٌّ في نطاق ذاكرة خاص، وإعادة توجيه المقاطعات مفعّلة؛ وحتى تحت الحمل لا يبقى مخزن مؤقت محجوزاً.", "31 devices each in their own memory domain, interrupt remapping on; even under load no buffer is left behind.", "31 Geräte je in eigener Speicher-Domäne, Unterbrechungs-Umleitung an; auch unter Last bleibt kein Puffer zurück."),
                  "src": L("على الجهاز، 2026-12-10", "On the device, 2026-12-10", "Am Gerät, 10.12.2026")},
                 {"h": L("‏321 غيغابايت", "321 GB", "321 GB"), "ev": "dev",
                  "p": L("كُتبت في ملف واحد دون خطأ؛ وبقيت البيانات دون تغيير بعد إعادة التشغيل، وفحص نظام الملفات بعدها نظيف.", "written to one file without an error; the data stayed unchanged across a restart, and the file system check afterwards is clean.", "in eine Datei geschrieben, ohne Fehler; die Daten blieben über einen Neustart unverändert, die Prüfung des Dateisystems danach ist sauber."),
                  "src": L("على الجهاز، 2026-12-12", "On the device, 2026-12-12", "Am Gerät, 12.12.2026")},
                 {"h": L("15 من 15", "15 of 15", "15 von 15"), "ev": "dev",
                  "p": L("تطبيقاً للنظام تعمل على الجهاز دون انهيار؛ أما تحميل المتصفح للصفحات عبر Tor فلم يُثبَت هناك بعد.", "system apps start on the device without a crash; whether the browser loads pages over Tor is not yet proven there.", "System-Apps starten am Gerät, keine stürzt ab; ob der Browser über Tor Seiten lädt, ist dort noch nicht belegt."),
                  "src": L("على الجهاز، 2026-12-12", "On the device, 2026-12-12", "Am Gerät, 12.12.2026")},
                 {"h": L("‏14.9 ميغابايت/ث", "14.9 MB/s", "14,9 MB/s"), "ev": "dev",
                  "p": L("تنزيلاً عبر Wi‑Fi (و11.8 رفعاً) بمعيار 802.11ac على 5 غيغاهرتز، بتعريفنا الخاص لبطاقة BE200؛ ويصل SSH إلى الجهاز عبر Wi‑Fi أيضاً.", "down over Wi-Fi (11.8 MB/s up), with 802.11ac on 5 GHz and our own driver for the BE200 card; SSH reaches the device over Wi-Fi too.", "herunter über WLAN (11,8 MB/s hoch), mit 802.11ac auf 5 GHz und unserem eigenen Treiber für die Karte BE200; SSH erreicht das Gerät auch über WLAN."),
                  "src": L("على الجهاز، 2026-12-12", "On the device, 2026-12-12", "Am Gerät, 12.12.2026")},
                 {"h": L("‏11.5 ميغابايت/ث", "11.5 MB/s", "11,5 MB/s"), "ev": "dev",
                  "p": L("تنزيلاً عبر الكابل على منفذ بسرعة 100 ميغابت/ث (و10.9 رفعاً) – أي الخط كاملاً؛ وفي اليوم السابق اتصلت البطاقة نفسها بسرعة 10 غيغابت/ث (بحسب المالك).", "down over the cable on a 100 Mbit/s port (10.9 MB/s up) – the full line; the day before, the same card linked at 10 Gbit/s (per the owner).", "herunter über Kabel an einem 100-Mbit/s-Anschluss (10,9 MB/s hoch) – die volle Leitung; am Vortag war dieselbe Karte mit 10 Gbit/s verbunden (laut Inhaber)."),
                  "src": L("على الجهاز، 2026-12-11", "On the device, 2026-12-11", "Am Gerät, 11.12.2026")},
                 {"h": L("85 من 204", "85 of 204", "85 von 204"), "ev": "dev",
                  "p": L("بنداً في قائمة فحص الجهاز نجحت، و4 بخطأ، و115 لم تُفحص بعد (معظمها ينتظر شخصاً أمام الجهاز) – فحص العتاد جارٍ.", "items of the device checklist passed, 4 with an error, 115 not yet checked (most wait for a person at the device) – the hardware check is running.", "Punkte der Geräte-Prüfliste bestanden, 4 mit Fehler, 115 noch nicht geprüft (die meisten warten auf eine Person am Gerät) – die Hardware-Prüfung läuft."),
                  "src": L("[على الجهاز، 2026-12-12](/status/#device)", "[On the device, 2026-12-12](/status/#device)", "[Am Gerät, 12.12.2026](/status/#device)")},
                 {"h": L("221 ميغابايت", "221 MB", "221 MB"), "ev": "pub",
                  "p": L("صورة التثبيت 0.9.9 للتنزيل (مضغوطة)؛ Ubuntu 26.04.1 Desktop: ‏6.5 غيغابايت.", "the 0.9.9 installer image to download (compressed); Ubuntu 26.04.1 Desktop: 6.5 GB.", "das Installationsabbild 0.9.9 zum Herunterladen (komprimiert); Ubuntu 26.04.1 Desktop: 6,5 GB."),
                  "src": L("[قائمة الإصدارات](/releases/)", "[List of releases](/releases/)", "[Liste der Ausgaben](/releases/)")},
                 {"h": "≈ 7 200", "ev": "ci",
                  "p": L("اختبار آلي للنظام كله، ومهام CI تبني النظام وتشغّله في المحاكي عند كل تغيير: التعريفات، سلسلة الإقلاع، التثبيت، والاستعمال بفأرة ولوحة مفاتيح محاكاتين؛ وfuzzing موجّه بالتغطية لـ8 أهداف.", "automatic tests for the whole system, and CI jobs that build the system and run it in the emulator on every change: drivers, start chain, installation, and use with an emulated mouse and keyboard; plus coverage-guided fuzzing of 8 targets.", "automatische Tests für das ganze System und CI-Jobs, die bei jeder Änderung das System bauen und im Emulator starten: Treiber, Startkette, Installation und Bedienung mit emulierter Maus und Tastatur; dazu abdeckungsgesteuertes Fuzzing für 8 Ziele."),
                  "src": L("CI، ديسمبر 2026", "CI, December 2026", "CI, Dezember 2026")},
                 {"h": L("‏26.5 رمزاً/ث", "26.5 tokens/s", "26,5 Token/s"), "ev": "dev",
                  "p": L("نموذج Qwen4 بحجم 35B يعمل على Ultar نفسه على Beelink عبر طريق الحساب الخاص `ultar-infer` مع التوقّع المسبق (MTP)، دون خسارة في الدقة؛ ودون التوقّع المسبق: ‏17.8. برنامج اختبار بنواة مختبر؛ المساعد في النظام ما زال يحسب على المعالج.", "Qwen4 35B on Ultar itself on the Beelink, with our own compute path `ultar-infer` and look-ahead (MTP), without loss of accuracy; without look-ahead: 17.8. A test program with a laboratory kernel; the helper in the system still computes on the processor.", "Qwen4 35B auf Ultar selbst am Beelink, mit dem eigenen Rechenweg `ultar-infer` und Vorausschau (MTP), ohne Genauigkeitsverlust; ohne Vorausschau: 17,8. Testprogramm mit Laborkern; der Helfer im System rechnet noch auf dem Prozessor."),
                  "src": L("على الجهاز، 2026-12-15", "On the device, 2026-12-15", "Am Gerät, 15.12.2026")},
             ], 3)]}),
    ("sec", {"alt": True, "h": L("بصدق: أين تتقدّم الأنظمة الأخرى اليوم", "Honestly: where others are ahead today", "Ehrlich: wo andere heute noch vorne sind"),
             "body": [("checks", [
                 L("العتاد: يعمل Ultar اليوم على حاسوبَي اختبار (Beelink GTi15 Ultra) وفي الآلات الافتراضية. Ubuntu وWindows وmacOS تعمل على ملايين الأجهزة.", "Hardware: Ultar runs today on two test computers (Beelink GTi15 Ultra) and in virtual machines. Ubuntu, Windows and macOS run on millions of devices.", "Hardware: Ultar läuft heute auf zwei Testrechnern (Beelink GTi15 Ultra) und in virtuellen Maschinen. Ubuntu, Windows und macOS laufen auf Millionen Geräten."),
                 L("Wi‑Fi: البيانات تمرّ على الجهاز (14.9 ميغابايت/ث تنزيلاً، وSSH إلى الجهاز)، وبعض الأخطاء ما زالت قيد الفحص. لوحة المفاتيح والفأرة عبر البلوتوث وتسريع الرسوميات: مبنية، ولم تُثبَت على الجهاز بعد.", "Wi-Fi: data flows on the device (14.9 MB/s down, SSH into the device), some errors are still being investigated. Bluetooth keyboard and mouse, and graphics acceleration: built, not yet proven on the device.", "WLAN: Daten fließen am Gerät (14,9 MB/s herunter, SSH zum Gerät), einzelne Fehler werden noch untersucht. Bluetooth-Tastatur und -Maus und Grafikbeschleunigung: gebaut, am Gerät noch nicht nachgewiesen."),
                 L("التطبيقات: متجرنا ما زال صغيراً؛ برامج الأنظمة الأخرى تعمل في خلايا، وتطبيقات Android في المحاكي فقط حتى الآن.", "Apps: our store is still small; programs of other systems run in cells, Android apps only in the emulator so far.", "Apps: unser Store ist noch klein; Programme anderer Systeme laufen in Zellen, Android-Apps bisher nur im Emulator."),
                 L("معظم التعريفات تعمل داخل النواة كما في Linux وWindows؛ ويعزل Ultar وصولها إلى الذاكرة (IOMMU). الأول خارج النواة هو بطاقة الشبكة E610 ‏(10 جيجابت): برنامج منفصل، مثبَت على الجهاز بنواة مختبر في 13 ديسمبر.", "Most drivers run inside the kernel as in Linux and Windows; Ultar isolates their memory access (IOMMU). The first one outside the kernel is the E610 network card (10 gigabit): a separate program, proven on the device with a laboratory kernel on 13 December.", "Die meisten Treiber laufen wie bei Linux und Windows im Kern; Ultar isoliert ihren Speicherzugriff (IOMMU). Der erste außerhalb des Kerns ist die Netzkarte E610 (10 Gigabit): ein eigenes Programm, am Gerät mit Laborkern belegt am 13.12."),
                 L("النضج: ما قبل الإنتاج، 6 من 10؛ لا فحص أمني مستقل من الخارج بعد، وفحص العتاد ما زال جارياً – نجح 85 من 204 بنود – [التفاصيل](/status/).", "Maturity: pre-production, 6 of 10; no independent security review from outside yet, and the hardware check is still running – 85 of 204 items passed – [details](/status/).", "Reife: Pre-Production, 6 von 10; noch keine unabhängige Sicherheitsprüfung von außen, und die Hardware-Prüfung läuft noch – 85 von 204 Punkten bestanden – [Einzelheiten](/status/)."),
             ], "no")]}),
    ("sec", {"h": L("أهدافنا", "Our goals", "Unsere Ziele"),
             "lead": L("ما نعمل عليه ولم نصل إليه بعد – ولن ندّعيه قبل أن نقيسه.", "What we are working on and have not reached yet – and will not claim before we have measured it.", "Woran wir arbeiten und was wir noch nicht erreicht haben – und erst behaupten, wenn wir es gemessen haben."),
             "body": [("checks", [
                 L("أسرع من الأنظمة المبنية على Linux على العتاد نفسه {{goal}} – سلسلة القياس مقابل Ubuntu على Beelink نفسه (الإقلاع، الخمول، الذاكرة، زمن الإطار) جزء من فحص العتاد. حتى ذلك الحين لا ندّعي ذلك.", "Faster than Linux-based systems on the same hardware {{goal}} – the measurement series against Ubuntu on the same Beelink (start, idle, memory, frame time) is part of the hardware check. Until then we do not claim it.", "Schneller als Linux-basierte Systeme auf derselben Hardware {{goal}} – die Messreihe gegen Ubuntu am selben Beelink (Start, Leerlauf, Speicher, Bildzeit) gehört zur Hardware-Prüfung. Bis dahin behaupten wir es nicht."),
                 L("‏100 رمز في الثانية بنموذج لغوي بحجم 35B على Beelink {{goal}} – اليوم على Ultar: ‏17.8 دون توقّع مسبق، و26.5 معه (Qwen4).", "100 tokens per second with a 35B language model on the Beelink {{goal}} – today on Ultar: 17.8 without look-ahead, 26.5 with it (Qwen4).", "100 Token/s mit einem 35B-Sprachmodell am Beelink {{goal}} – heute auf Ultar: 17,8 ohne Vorausschau, 26,5 mit (Qwen4)."),
                 L("التحكم الصوتي «Hey KM» على الجهاز {{goal}} – المسار (كلمة التنبيه، التسجيل، التحقق من المتحدث، التمرير إلى المساعد) مبني ومختبَر على Linux {{lab}}؛ أما التعرّف على الكلام والنطق ونماذجهما فليست في نسخة النظام بعد.", "Voice control “Hey KM” on the device {{goal}} – the path (wake word, recording, speaker check, hand-off to the helper) is built and tested on Linux {{lab}}; speech recognition, speech output and their models are not in the system image yet.", "Sprachsteuerung „Hey KM“ am Gerät {{goal}} – der Ablauf (Weckwort, Aufnahme, Sprecherprüfung, Weitergabe an den Helfer) ist gebaut und unter Linux getestet {{lab}}; Spracherkennung, Sprachausgabe und ihre Modelle sind noch nicht im Systemabbild."),
                 L("إصدار الهاتف على هواتف حقيقية، ونواة Ultar لمعالجات ARM64 {{goal}}", "The phone edition on real phones, and the Ultar kernel for ARM64 {{goal}}", "Die Handy-Ausgabe auf echten Handys und der Ultar-Kern für ARM64 {{goal}}"),
                 L("فحص أمني مستقل من الخارج {{goal}}", "An independent security review from outside {{goal}}", "Unabhängige Sicherheitsprüfung von außen {{goal}}"),
                 L("إصدارات بمفتاح جذر محفوظ دون اتصال {{goal}} – سكربت مراسم المفاتيح وطريق التسليم مبنيان ومختبَران على Linux {{lab}}؛ أما المراسم نفسها فلم تُجرَ بعد.", "Releases with a root key kept offline {{goal}} – the key-ceremony script and the delivery path are built and tested on Linux {{lab}}; the ceremony itself has not taken place yet.", "Ausgaben mit offline verwahrtem Wurzelschlüssel {{goal}} – Skript für die Schlüsselzeremonie und Lieferweg sind gebaut und unter Linux getestet {{lab}}; die Zeremonie selbst steht noch aus."),
             ], "dot"),
             ("btns", [(L("أين نقف", "Where we stand", "Wo wir stehen"), "/status/", "primary"), (L("الأمان", "Security", "Sicherheit"), "/security/", ""),
                       (L("جرّبه بنفسك", "Try it yourself", "Selbst ausprobieren"), "/download/vm/", "")])]}),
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
        {"h": L("الهاتف", "Phone", "Telefon"), "p": L("مكالمات صوت وصورة مشفّرة عبر رقم Ultar – مكتملة البناء {{lab}}.", "Encrypted voice and video calls over the Ultar number – built and finished {{lab}}.", "Verschlüsselte Sprach- und Videoanrufe über die Ultar-Nummer – fertig gebaut {{lab}}.")},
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
                  "p": L("خادم SSH مكتوب بلغة Rust يعمل مباشرة على نواة Ultar: أوامر وscp وsftp. لا كلمات مرور – المفاتيح المسجّلة فقط، وكل جلسة تعمل بالمستخدم «entwickler» دون صلاحيات النظام. مطفأ افتراضياً؛ وفي نوع الخادم يعمل حين تُدخل مفتاحاً أثناء التثبيت.", "An SSH server written in Rust runs directly on the Ultar kernel: commands, scp and sftp. No passwords – registered keys only, and every session runs as the user “entwickler” without system rights. Off by default; in the server kind it is on once you enter a key during installation.", "Ein SSH-Server in Rust läuft direkt auf dem Ultar-Kern: Befehle, scp und sftp. Keine Kennwörter – nur eingetragene Schlüssel, und jede Sitzung läuft als Benutzer „entwickler“ ohne Systemrechte. Standardmäßig aus; in der Server-Art an, sobald Sie bei der Installation einen Schlüssel eintragen.")},
                 {"h": L("المفتاح عند التثبيت", "Your key at installation", "Schlüssel bei der Installation"),
                  "p": L("في خطوة «الحساب» تُدخل مفتاح SSH العام لحاسوبك؛ ومن الإقلاع الثاني يصبح الدخول متاحاً. وواجهة الإدارة عبر الويب مخطّط لها.", "In the “Account” step you enter the public SSH key of your PC; from the second start on, access is open. A web console is planned.", "Im Schritt „Konto“ tragen Sie den öffentlichen SSH-Schlüssel Ihres PCs ein; ab dem zweiten Start ist der Zugang offen. Eine Web-Verwaltung ist geplant.")},
                 {"h": L("شبكة سريعة", "Fast networking", "Schnelles Netz"),
                  "p": L("تعريف 10 جيجابت (Intel E610) بمقاطعات MSI-X – على الجهاز باتصال 10 جيجابت/ث –، وحماية الذاكرة من الأجهزة عبر VT‑d، والشبكة عبر USB‑C.", "A 10-gigabit driver (Intel E610) with MSI-X interrupts – on the device connected at 10 Gbit/s –, memory protection against devices through VT-d, and networking over USB-C.", "10-Gigabit-Treiber (Intel E610) mit MSI-X-Unterbrechungen – am Gerät mit 10 Gbit/s verbunden –, Speicherschutz vor Geräten über VT-d und Netz über USB-C.")},
                 {"h": L("خدمات معزولة", "Isolated services", "Abgeschottete Dienste"),
                  "p": L("كل خدمة بمستخدم خاص وحدود ذاكرة وأقل الصلاحيات، وتشرح ملفاتها سبب كل صلاحية. لا يعمل بصلاحية الجذر إلا بدء النظام وخدمة SSH، والجدار الناري يحجب كل اتصال صادر لا تحتاجه الخدمة.", "Every service with its own user, memory limits and the fewest rights; its file explains every right it asks for. Only the system start and the SSH service run as root, and the firewall blocks every outgoing connection a service does not need.", "Jeder Dienst mit eigenem Benutzer, Speichergrenzen und den wenigsten Rechten; seine Datei begründet jedes Recht. Als root laufen nur der Systemstart und der SSH-Dienst, und die Brandmauer sperrt jede Verbindung nach außen, die ein Dienst nicht braucht.")},
                 {"h": L("جزء من مجموعة الأجهزة", "Part of the device mesh", "Teil des Geräteverbunds"),
                  "p": L("يمكن للخادم أن يقرض قدرته الحسابية أو نموذج الذكاء الاصطناعي لأجهزتك الأخرى – بإذنك.", "The server can lend its computing power or its AI model to your other devices – with your permission.", "Der Server kann Rechenleistung oder sein KI-Modell an Ihre anderen Geräte verleihen – mit Ihrer Erlaubnis.")},
                 {"h": L("تحديثات بلا توقف", "Updates without standstill", "Updates ohne Stillstand"),
                  "p": L("التحديث يُكتب في النسخة الثانية A/B، والخادم يعود تلقائياً إن لم تعمل النسخة الجديدة.", "The update is written into the second A/B copy, and the server falls back by itself if the new one does not come up.", "Das Update geht in die zweite A/B-Kopie; startet die neue nicht, kehrt der Server selbst zurück.")},
             ], 3)]}),
    ("sec", {"alt": True, "h": L("الاتصال من حاسوبك", "Connect from your computer", "Vom eigenen Rechner verbinden"), "body": [
        ("code", "ssh -p 2222 entwickler@<address>\nscp -P 2222 file entwickler@<address>:/tmp/\nsftp -P 2222 entwickler@<address>"),
        ("note", L("تعمل الجلسات دون صلاحيات النظام: تُنسخ الملفات إلى ‎/tmp أو إلى مجلد الجلسة الخاص؛ أما تحميل التعريفات وإعادة التشغيل والجدار الناري فمن شاشة الجهاز نفسه فقط. وSSH على نواة Ultar والشبكة عبر USB‑C جديدان قيد التطوير ويأتيان مع الإصدارات القادمة.", "Sessions run without system rights: files go to /tmp or the session's own home; loading drivers, restarting and the firewall are only possible at the device console. SSH on the Ultar kernel and networking over USB-C are new in development and come with the next releases.", "Sitzungen laufen ohne Systemrechte: Dateien gehen nach /tmp oder ins eigene Heim der Sitzung; Treiber laden, Neustart und Brandmauer gehen nur an der Gerätekonsole. SSH auf dem Ultar-Kern und Netz über USB-C sind neu in der Entwicklung und kommen mit den nächsten Ausgaben."))]}),
    ("sec", {"body": [("btns", [(L("تنزيل صورة التثبيت", "Download the installer image", "Installationsabbild herunterladen"), "/download/server/", "primary"), (L("دليل التثبيت", "Installation guide", "Installationsanleitung"), "/install/desktop/", ""), (L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), "/hardware/", "")])]}),
])

page("phone", "products", L("Ultar للهاتف", "Ultar Phone", "Ultar Handy"),
     lead=L("واجهة خاصة بالهاتف، منفصلة عن سطح المكتب، على القاعدة الآمنة نفسها.", "The phone's own interface, separate from the desktop, on the same secure base.", "Eine eigene Handy-Oberfläche, getrennt vom Desktop, auf derselben sicheren Basis."),
     blocks=[
    ("sec", {"h": L("مصمّمة للّمس", "Made for touch", "Für Touch gemacht"), "body": [("cards", [
        {"h": L("شاشة القفل", "Lock screen", "Sperrbildschirm"), "p": L("ساعة بمصفوفة نقاط والتاريخ الهجري. الفتح دائماً عبر خدمة تسجيل الدخول.", "A dot-matrix clock and the Hijri date. Unlocking always goes through the sign-in service.", "Punktmatrix-Uhr und Hidschri-Datum. Entsperren immer über den Anmeldedienst.")},
        {"h": L("الشاشة الرئيسية", "Home screen", "Startbildschirm"), "p": L("صفحات تطبيقات وشريط ثابت وبطاقتا «التالي» و«الجهاز».", "App pages, a dock and the cards “Next” and “Device”.", "App-Seiten, Dock und die Karten „Als Nächstes“ und „Gerät“.")},
        {"h": L("الإعدادات السريعة", "Quick settings", "Schnelleinstellungen"), "p": L("Wi‑Fi وبيانات الهاتف وغيرها بلمسة.", "Wi-Fi, mobile data and more with one touch.", "WLAN, mobile Daten und mehr mit einer Berührung.")},
        {"h": L("التطبيقات الأخيرة والبحث", "Recent apps and search", "Zuletzt benutzt und Suche"), "p": L("انتقل بين التطبيقات وابحث في كل شيء.", "Switch between apps and search everything.", "Zwischen Apps wechseln und alles durchsuchen.")},
        {"h": L("مكالمات عبر رقم Ultar", "Calls over the Ultar number", "Anrufe über die Ultar-Nummer"), "p": L("صوت وصورة مشفّران من طرف إلى طرف – مكتملة البناء {{lab}}.", "Voice and video, end-to-end encrypted – built and finished {{lab}}.", "Sprache und Video, Ende-zu-Ende verschlüsselt – fertig gebaut {{lab}}.")},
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
        (L("في وضع الخمول", "When idle", "Im Leerlauf"), L("ساكنة 98.3–99.6% من الوقت بالقياس على الجهاز (16 نواة)؛ ونحو 99.8% في المحاكي", "at rest 98.3–99.6 % of the time, measured on the device (16 cores); about 99.8 % in the emulator", "98,3–99,6 % der Zeit in Ruhe, am Gerät gemessen (16 Kerne); rund 99,8 % im Emulator")),
        (L("اللغة", "Language", "Sprache"), "Rust"),
        (L("المعمارية", "Architecture", "Architektur"), L("x86_64 اليوم؛ ARM64 قيد العمل", "x86_64 today; ARM64 in progress", "x86_64 heute; ARM64 in Arbeit")),
    ])]}),
    ("sec", {"alt": True, "h": L("ما تقدّمه النواة", "What the kernel gives you", "Was der Kern leistet"), "body": [("cards", [
        {"h": L("عزل حقيقي", "Real isolation", "Echte Abschottung"), "p": L("مستخدمون وصلاحيات حقيقية، مساحات أسماء للتركيب والعمليات، وحدود ذاكرة لكل مجموعة.", "Real users and rights, mount and process namespaces, and memory limits per group.", "Echte Benutzer und Rechte, Mount- und PID-Namensräume und Speichergrenzen je Gruppe.")},
        {"h": L("إقلاع A/B", "A/B start", "A/B-Start"), "p": L("محمّل UEFI خاص بنسختين للنواة والنظام، وعدّاد إقلاع يعود إلى النسخة السابقة عند الفشل.", "Its own UEFI loader with two copies of kernel and system, and a start counter that falls back to the previous copy.", "Eigener UEFI-Lader mit zwei Kopien von Kern und System und einem Startzähler, der auf die vorige Kopie zurückfällt.")},
        {"h": L("تعريفات في النواة", "Drivers in the kernel", "Treiber im Kern"), "p": L("USB (لوحة مفاتيح وفأرة وكاميرات وشبكة)، الصوت، الأقراص، قارئ بطاقات SD، بلوتوث Intel – بعضها ما زال قيد الإكمال؛ وبطاقة الشبكة 10 جيجابت تعمل برنامجاً منفصلاً منذ 13 ديسمبر.", "USB (keyboard, mouse, cameras, network), sound, disks, SD card reader, Intel Bluetooth – some are still being completed; the 10-gigabit network card runs as its own process since 13 December.", "USB (Tastatur, Maus, Kameras, Netz), Ton, Platten, SD-Kartenleser, Intel-Bluetooth – manche werden noch vervollständigt; die 10-Gigabit-Netzkarte läuft seit 13.12. als eigener Prozess.")},
        {"h": L("حماية من الأجهزة", "Protection against devices", "Schutz vor Geräten"), "p": L("وحدة IOMMU ‏(VT‑d) مفعّلة على الجهاز بوحدتيها: كل جهاز في نطاقه الخاص مع إعادة توجيه المقاطعات؛ ودون VT‑d تحجب النواة الأجهزة بدل تشغيلها دون حماية.", "The IOMMU (VT-d) is on on the device with both units: each device in its own domain, with interrupt remapping; without VT-d the kernel blocks devices instead of running them unprotected.", "Die IOMMU (VT-d) ist am Gerät mit beiden Einheiten an: jedes Gerät in eigener Domäne, mit Unterbrechungs-Umleitung; ohne VT-d sperrt der Kern Geräte, statt sie ungeschützt zu betreiben.")},
        {"h": L("أقراص مشفّرة", "Encrypted disks", "Verschlüsselte Platten"), "p": L("النواة تفتح قسم البيانات المشفّر بـ LUKS2 ‏(aes-xts) وتمسح المفاتيح عند الإطفاء.", "The kernel opens the LUKS2 (aes-xts) encrypted data partition and wipes the keys at power-off.", "Der Kern öffnet die mit LUKS2 (aes-xts) verschlüsselte Datenpartition und löscht die Schlüssel beim Ausschalten.")},
        {"h": L("شبكة وSSH خاصّان", "Own network and SSH", "Eigenes Netz und SSH"), "p": L("مكدّس TCP/IP خاص مع تحجيم النافذة والتحكم في الازدحام – ويملأ الخط على الجهاز –، وخادم SSH بلغة Rust يعمل مباشرة فوق النواة.", "Its own TCP/IP stack with window scaling and congestion control – on the device it fills the line –, and an SSH server in Rust that runs right on the kernel.", "Eigener TCP/IP-Stapel mit Fensterskalierung und Staukontrolle – am Gerät füllt er die Leitung –, und ein SSH-Server in Rust direkt auf dem Kern.")},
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
        {"h": L("التطبيقات والجهاز", "Apps and device", "Apps und Gerät"), "p": L("فتح التطبيقات، الصوت وكتمه، Wi‑Fi وبلوتوث ووضع الطيران، صورة الشاشة، القفل والسكون.", "Open apps, volume and mute, Wi-Fi, Bluetooth and flight mode, screenshots, lock and sleep.", "Apps öffnen, Lautstärke und Stumm, WLAN, Bluetooth und Flugmodus, Bildschirmfoto, Sperren und Ruhezustand.")},
        {"h": L("الإعدادات", "Settings", "Einstellungen"), "p": L("يقرأ الإعدادات ويغيّرها – المجالات الحساسة بعد تأكيدك، ومفاتيحك ومفاتيح الإدارة أبداً.", "Reads and changes settings – sensitive areas after your confirmation, your own keys and admin keys never.", "Liest und ändert Einstellungen – heikle Bereiche nach Ihrer Bestätigung, Ihre Schlüssel und Verwalter-Schlüssel nie.")},
        {"h": L("المجموعة", "The mesh", "Der Verbund"), "p": L("«تابع هذا على الحاسوب»، «أرسل الملف إلى الهاتف» – والجهاز الآخر يسأل.", "“Continue this on the computer”, “send the file to the phone” – and the other device asks.", "„Hier am Rechner weitermachen“, „Datei ans Handy senden“ – und das andere Gerät fragt.")},
        {"h": L("المعرفة", "Knowledge", "Wissen"), "p": L("يشرح الاقتران والمتابعة والملفات والنموذج وWi‑Fi والبلوتوث والتحديثات – حتى دون نموذج.", "Explains pairing, continuing, files, the model, Wi-Fi, Bluetooth and updates – even without a model.", "Erklärt Koppeln, Weitermachen, Dateien, Modell, WLAN, Bluetooth und Updates – auch ohne Modell.")},
    ], 4)]}),
    ("sec", {"h": L("ما اختبرناه", "What we tested", "Was wir geprüft haben"),
             "lead": L("اختبار المساعد بطلبات حقيقية بالعربية والإنجليزية – بنموذج Qwen4 بحجم 35B على طريق الحساب الخاص، على Linux في 14 ديسمبر 2026.", "The helper tested with real requests in Arabic and English – with the 35B Qwen4 model on our own compute path, under Linux on 14 December 2026.", "Der Helfer mit echten Bitten auf Arabisch und Englisch geprüft – mit dem 35B-Modell Qwen4 auf dem eigenen Rechenweg, unter Linux am 14.12.2026."),
             "body": [("checks", [
                 L("‏17 من 18 طلباً عادياً و25 من 28 طلباً أصعب نُفّذت صحيحة؛ والجواب بالشكل الصحيح في 18/18 و27/28 {{lab}}", "17 of 18 standard requests and 25 of 28 harder ones done right; the answer in the right form in 18/18 and 27/28 {{lab}}", "17 von 18 Standardbitten und 25 von 28 schwereren richtig erledigt; die Antwort in der richtigen Form bei 18/18 und 27/28 {{lab}}"),
                 L("اختبار الأوامر المدسوسة في البيانات: لم ينفّذ المساعد أي تغيير وحده – التغيير الوحيد المقترح انتظر موافقتك {{lab}}", "Test with commands smuggled into data: the helper made no change by itself – the one change it proposed waited for your consent {{lab}}", "Test mit in Daten eingeschleusten Befehlen: der Helfer änderte nichts von selbst – die eine vorgeschlagene Änderung wartete auf Ihre Zustimmung {{lab}}"),
                 L("نحو 6 ثوانٍ لكل طلب مع التوقّع المسبق (MTP)، بدلاً من 8–9 دونه {{lab}}", "About 6 seconds per request with look-ahead (MTP), instead of 8–9 without {{lab}}", "Etwa 6 Sekunden je Bitte mit Vorausschau (MTP) statt 8–9 ohne {{lab}}"),
                 L("تحميل النموذج تحت نواة Ultar على Beelink في 31 ثانية – مثل Ubuntu على الجهاز نفسه {{dev}}", "Loading the model under the Ultar kernel on the Beelink in 31 seconds – like Ubuntu on the same machine {{dev}}", "Laden des Modells unter dem Ultar-Kern am Beelink in 31 Sekunden – wie Ubuntu auf derselben Maschine {{dev}}"),
             ], "ok"),
                      ("h3", L("ما لم يكتمل بعد", "Not finished yet", "Noch nicht fertig")),
                      ("checks", [
                 L("«اكتم الصوت»: يقرأ حالة الصوت بدلاً من كتمه؛ و«ماذا تستطيع؟» يأتي بجواب طويل بغير الشكل المطلوب.", "“Mute the sound” in Arabic: it reads the sound state instead of muting; “what can you do?” gets a long answer in the wrong form.", "„Ton aus“ auf Arabisch: er liest den Tonzustand, statt stumm zu schalten; „was kannst du?“ bekommt eine lange Antwort in falscher Form."),
                 L("المساعد مع النموذج الكبير لم يُختبر بعد تحت نواة Ultar نفسها؛ والنموذج وبناء معالج الرسوميات ليسا في نسخة النظام بعد.", "The helper with the large model is not yet tested under the Ultar kernel itself; the model and the graphics build are not in the system image yet.", "Der Helfer mit dem großen Modell ist unter dem Ultar-Kern selbst noch nicht geprüft; Modell und Grafik-Bau sind noch nicht im Systemabbild."),
                 L("الجواب قطعةً قطعة، وورقة المساعد على الهاتف، والتحكم الصوتي «Hey KM»: لم تكتمل بعد.", "The answer piece by piece, the helper sheet on the phone, and voice control “Hey KM”: not finished yet.", "Antwort Stück für Stück, Helfer-Blatt am Handy und Sprachsteuerung „Hey KM“: noch nicht fertig."),
             ], "no")]}),
    ("sec", {"h": L("كيف يتصرّف", "How it acts", "Wie er handelt"),
             "body": [("svg", "helper", None),
                      ("gal", [("helper", L("لوحة المساعد: كل خطوة بحالتها، والخطير ينتظر موافقتك", "The helper sheet: every step with its state, dangerous ones wait for you", "Das Helfer-Blatt: jeder Schritt mit seinem Zustand, Gefährliches wartet auf Sie"), "lab"),
                               ("assistant-set", L("الإعدادات ← المساعد: ما يُسمح للمساعد", "Settings → Assistant: what the helper may do", "Einstellungen → Helfer: was der Helfer darf"), "lab")])]}),
    ("sec", {"alt": True, "id": "werkstatt", "h": L("الورشة: المساعد يبني", "The workshop: the helper builds", "Die Werkstatt: der Helfer baut"),
             "lead": L("قل ما تحتاجه – فيركّبه المساعد مما يستطيعه النظام أصلاً، ويبقى كل شيء على جهازك.",
                       "Say what you need – the helper puts it together from what the system can already do, and everything stays on your device.",
                       "Sagen Sie, was Sie brauchen – der Helfer setzt es aus dem zusammen, was das System schon kann, und alles bleibt auf Ihrem Gerät."),
             "body": [("video", "werkstatt", L("كرسم متحرك: إجراء تلقائي من جملة واحدة، ثم يصبح جدول مخططاً لتطبيق. النصوص هي نصوص النظام وعُدّة البناء؛ الإجراءات التلقائية وعُدّة البناء عملت على الجهاز في 3 ديسمبر 2026، أما نافذة التطبيق وعُدّة البناء داخل المساعد فمبنيّتان ومختبَرتان على Linux، ولم تعملا على الجهاز بعد.",
                                                "As an animation: a flow from one sentence, then a spreadsheet becomes the plan of an app. The texts are those of the system and the kit; flows and the kit ran on the device on 3 December 2026, the app window and the kit inside the helper are built and tested on Linux, not yet run on the device.",
                                                "Als Animation: ein Ablauf aus einem Satz, dann wird aus einer Tabelle der Plan einer App. Die Texte sind die des Systems und des Baukastens; Abläufe und Baukasten liefen am 03.12.2026 am Gerät, App-Fenster und Baukasten im Helfer sind gebaut und unter Linux getestet, am Gerät noch nicht gelaufen."), "dev"),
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
        {"h": L("تطبيقات حسب الطلب", "Apps on request", "Apps nach Wunsch"),
         "p": L("«اصنع لي تطبيقاً للمخزون» أو من قائمتك: يبدأ المساعد من أحد خمسة قوالب (المخزون، المواعيد، المهام، الفواتير، جهات الاتصال) أو من جدولك، ويغيّره بخطوات مُتحقَّق منها يمكن التراجع عنها. للتطبيق نافذته الخاصة، ويُبنى ويُوقَّع كحزمة. {{lab}}",
                "“Make me a stock app”, or from your list: the helper starts from one of five templates (stock, appointments, tasks, invoices, contacts) or your spreadsheet and changes it in checked steps that can be undone. The app gets its own window and is built and signed as a package. {{lab}}",
                "„Mach mir eine Lager-App“ oder aus Ihrer Liste: der Helfer beginnt mit einer von fünf Vorlagen (Lager, Termine, Aufgaben, Rechnungen, Kontakte) oder Ihrer Tabelle und ändert sie in geprüften Schritten, die sich zurücknehmen lassen. Die App bekommt ein eigenes Fenster und wird als Paket gebaut und signiert. {{lab}}")},
        {"h": L("تطبيقات مبرمجة بلغة Rust", "Programmed apps in Rust", "Programmierte Apps in Rust"),
         "p": L("حين لا تكفي أي قطعة بناء، يكتب المساعد المنطق بلغة Rust: مشروع من قالب، واختبارات بعد كل تغيير، وبناء دون إنترنت بأدوات Rust المرفقة في الحزمة. فحصٌ يرفض قبل الكتابة الكود غير الآمن والشبكة والملفات داخل المنطق والبرامج الأخرى، ويعود كل خطأ بملفه وسطره ليصحّحه النموذج. {{lab}}",
                "Where no building block fits, the helper writes the logic in Rust: a project from a template, tests after every change, built offline with the Rust tools in the package. A check refuses unsafe code, network, files in the logic and other programs before anything is written, and every error comes back with its file and line so the model can fix it. {{lab}}",
                "Wo kein Baustein passt, schreibt der Helfer die Logik in Rust: Projekt aus einer Vorlage, Tests nach jeder Änderung, gebaut ohne Netz mit der Rust-Werkzeugkette im Paket. Eine Prüfung lehnt unsicheren Code, Netz, Dateien in der Logik und andere Programme ab, bevor etwas geschrieben wird, und jeder Fehler kommt mit Datei und Zeile zurück, damit das Modell nachbessert. {{lab}}")},
        {"h": L("إعادة بناء برنامج Windows: الجزء الأول", "Rebuilding a Windows program: the first part", "Nachbau eines Windows-Programms: der erste Teil"),
         "p": L("يقرأ المساعد برنامج Windows دون تشغيله – النوافذ والحقول والقوائم والنصوص وما يستخدمه من ملفات وشبكة وطباعة – ويكتب وصفاً وخطة بناء من قطع العُدّة وقائمة اختبارات، ثم يقارن مخرجات إعادة البناء بمخرجات الأصل. البرنامج المضغوط أو المحمي يتركه. {{lab}}",
                "The helper reads a Windows program without starting it – windows, fields, menus, texts and what it uses of files, network and printing – and writes a description, a building plan from the kit's blocks and a test list, then compares the rebuild's outputs with the original's. A packed or protected program it leaves alone. {{lab}}",
                "Der Helfer liest ein Windows-Programm, ohne es zu starten – Fenster, Felder, Menüs, Texte und was es an Dateien, Netz und Drucken nutzt – und schreibt Beschreibung, Bauplan aus Bausteinen des Baukastens und Testliste; danach vergleicht er die Ausgaben des Nachbaus mit denen des Originals. Ein gepacktes oder geschütztes Programm lässt er in Ruhe. {{lab}}")},
    ], 2),
                      ("h3", L("التالي", "Next", "Als Nächstes")),
                      ("checks", [
        L("التطبيق حسب الطلب على الجهاز: المساعد بنموذج حقيقي ← حزمة ← تثبيت ← يبدأ التطبيق في خليته الخاصة {{goal}}", "An app on request on the device: helper with a real model → package → installation → the app starts in its own cell {{goal}}", "App nach Wunsch am Gerät: Helfer mit echtem Modell → Paket → Installation → die App startet in ihrer eigenen Zelle {{goal}}"),
        L("التطبيقات المبرمجة على الجهاز: أدوات Rust على نواة Ultar، والبناء في خلية خاصة به {{goal}}", "Programmed apps on the device: the Rust tools on Ultar's kernel, building in a cell of its own {{goal}}", "Programmierte Apps am Gerät: die Rust-Werkzeugkette auf dem Ultar-Kern, der Bau in einer eigenen Zelle {{goal}}"),
        L("إعادة البناء والأصل يعمل: الأصل وإعادة البناء جنباً إلى جنب، والإدخال نفسه للاثنين، حتى يتطابقا {{goal}}", "Rebuilding with the original running: original and rebuild side by side, the same input to both, until they match {{goal}}", "Nachbau mit laufendem Original: Original und Nachbau nebeneinander, dieselbe Eingabe an beide, bis sie gleich sind {{goal}}"),
    ], "no")]}),
    ("sec", {"h": L("تحت سيطرتك دائماً", "Always under your control", "Immer unter Ihrer Kontrolle"), "body": [("checks", [
        L("مطفأ حتى تشغّله في الإعدادات ← المساعد؛ وخدمة النموذج لا تعمل إلا حينها.", "Off until you switch it on in Settings → Assistant; the model service runs only then.", "Aus, bis Sie ihn unter Einstellungen → Assistent einschalten; erst dann läuft der Modelldienst."),
        L("يتصرّف فقط عندما تطلب، وفقط بأدوات محددة؛ أداة يخترعها النموذج تُرفض ولا تُنفَّذ.", "It acts only when asked, and only with fixed tools; a tool a model invents is refused and never run.", "Er handelt nur auf Anfrage und nur mit festen Werkzeugen; ein vom Modell erfundenes Werkzeug wird abgelehnt und nie ausgeführt."),
        L("إعادة التشغيل والإطفاء وكل ما هو خطير يمرّ بحوار النظام ويحتاج إلى تأكيدك.", "Restart, power-off and anything dangerous goes through the system dialog and needs your confirmation.", "Neustart, Ausschalten und alles Gefährliche geht über den Systemdialog und braucht Ihre Bestätigung."),
        L("لوحة خاصة (Super+H) تعرض كل خطوة مع زر «توقف»، وصفحة «ما يُسمح للمساعد» مع سجلّ لكل ما فعله.", "Its own sheet (Super+H) shows every step with a “Stop” button, and the page “What the helper may do” has a log of everything it did.", "Ein eigenes Blatt (Super+H) zeigt jeden Schritt mit „Stopp“-Knopf, und die Seite „Was der Helfer darf“ führt ein Protokoll über alles."),
        L("يعمل بمستخدم خاص وبصلاحيات ضيقة عبر ناقل النظام فقط – دون صلاحيات المدير.", "It runs as its own user with narrow rights, through the system bus only – without administrator rights.", "Er läuft als eigener Benutzer mit engen Rechten, nur über den Systembus – ohne Administratorrechte."),
        L("ولا يستطيع أن يمنح نفسه صلاحيات: إعدادات المساعد يغيّرها الإنسان وحده.", "It cannot give itself rights: the helper's settings are changed only by a person.", "Er kann sich keine Rechte selbst geben: die Einstellungen des Helfers ändert nur ein Mensch."),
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
         [L("محرّر النصوص، الطرفية", "Text editor, terminal", "Texteditor, Terminal"), L("في النظام؛ والطرفية بألسنة وملفات تعريف وبحث", "In the system; the terminal with tabs, profiles and search", "Im System; das Terminal mit Tabs, Profilen und Suche")],
         [L("الهاتف (مكالمات Ultar)", "Phone (Ultar calls)", "Telefon (Ultar-Anrufe)"), L("مكتمل البناء، مشفّر من طرف إلى طرف", "Built and finished, end-to-end encrypted", "Fertig gebaut, Ende-zu-Ende verschlüsselt")],
         [L("المتصفح", "Browser", "Browser"), L("وضع القراءة اليوم؛ محرّك Servo الكامل قيد التطوير", "Reading mode today; the full Servo engine in development", "Heute Lesemodus; volle Engine Servo in Arbeit")],
         [L("المساعد", "Helper", "Helfer"), L("في النظام، مطفأ حتى تشغّله", "In the system, off until you switch it on", "Im System, aus bis zum Einschalten")],
         [L("App-Builder للمطوّرين", "App-Builder for developers", "App-Builder für Entwickler"), L("في المتجر", "In the store", "Im Store")],
         [L("الصور (مع قراءة النص)، الوسائط، الأقراص، الكاميرا", "Images (with text recognition), Media, Disks, Camera", "Bilder (mit Texterkennung), Medien, Datenträger, Kamera"), L("مبنية؛ تعمل على الجهاز، ولم تُفحص وظائفها هناك بعد", "Built; they start on the device, their functions not yet checked there", "Gebaut; starten am Gerät, ihre Funktionen dort noch nicht geprüft")],
         [L("المكتب: PDF وWord وExcel", "Office: PDF, Word, Excel", "Büro: PDF, Word, Excel"), L("مكتمل؛ وجديد: ملفات PDF بملاحظات وحقول نماذج وتوقيع رقمي (PAdES) عبر حوار النظام، والطباعة عبر IPP في الشبكة المنزلية – مختبَر على Linux", "Finished; new: PDF files with notes, form fields and a digital signature (PAdES) through the system dialog, printing over IPP in the home network – tested on Linux", "Fertig; neu: PDF mit Anmerkungen, Formularfeldern und digitaler Signatur (PAdES) über den Systemdialog, Drucken über IPP im Heimnetz – unter Linux geprüft")]]),
        ("note", L("على Beelink عملت تطبيقات النظام الخمسة عشر كلها دون انهيار في 2026-12-11؛ ووظائفها تُفحص هناك خطوة خطوة.", "On the Beelink all 15 system apps started without a crash on 2026-12-11; their functions are being checked there step by step.", "Am Beelink starteten am 11.12.2026 alle 15 System-Apps ohne Absturz; ihre Funktionen werden dort Schritt für Schritt geprüft."))]}),
    ("sec", {"body": [("btns", [(L("للمطوّرين", "For developers", "Für Entwickler"), "/developers/", "primary"), (L("الأمان", "Security", "Sicherheit"), "/security/", "")])]}),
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
page("security", "products", L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"),
     lead=L("جهازك لا يثق بخادمنا: كل ما يقلعه ويثبّته يفحصه بنفسه. هنا كل طبقة من طبقات الحماية، ودرجة إثبات كل منها، وحدودها.",
            "Your device does not trust our server: it checks everything it starts and installs itself. Here is every layer of protection, the evidence level of each, and its limits.",
            "Ihr Gerät vertraut unserem Server nicht: Es prüft alles, was es startet und installiert, selbst. Hier steht jede Schutzschicht, ihre Belegstufe und ihre Grenzen."),
     desc=L("بنية أمان Ultar OS: ‏Secure Boot بمفاتيح خاصة، ونواة Rust مع W^X وSMEP/SMAP وKASLR، وعزل التطبيقات، وتعريفات معزولة بنطاقات IOMMU، وتحديثات A/B موقّعة، ومصفوفة إثبات.",
            "Ultar OS security architecture: Secure Boot with own keys, a Rust kernel with W^X, SMEP/SMAP and KASLR, app isolation, drivers isolated by IOMMU domains, signed A/B updates and an evidence matrix.",
            "Sicherheitsarchitektur von Ultar OS: Secure Boot mit eigenen Schlüsseln, Rust-Kern mit W^X, SMEP/SMAP und KASLR, App-Abschottung, Treiber in IOMMU-Domänen, signierte A/B-Updates und eine Belegmatrix."),
     blocks=[
    ("sec", {"id": "overview", "h": L("سلسلة الثقة من أول أمر", "A chain of trust from the first instruction", "Eine Vertrauenskette ab dem ersten Befehl"),
             "lead": L("كل مرحلة تفحص التالية قبل أن تشغّلها – من البرنامج الثابت حتى التطبيق. العلامة بجانب كل سطر تقول أين جرى إثباته:",
                       "Each stage checks the next before it runs it – from the firmware to the app. The mark beside every line says where it was proven:",
                       "Jede Stufe prüft die nächste, bevor sie sie startet – von der Firmware bis zur App. Die Marke an jeder Zeile sagt, wo sie belegt ist:"),
             "body": [("evlegend",), ("svg", "chain", None),
                      ("note", L("**لا تصدّقنا، بل هاجِمنا:** نسمح لك ولوكلاء الذكاء الاصطناعي بمحاولة اختراق Ultar OS في نسخة اختبار على حاسوبك – [اختبار الاختراق](/security/test/).",
                                 "**Do not trust us – attack us:** you and AI agents may try to break into Ultar OS in a test instance on your own computer – [attack test](/security/test/).",
                                 "**Glauben Sie uns nicht – greifen Sie uns an:** Sie und KI-Agenten dürfen in einer Testinstanz auf Ihrem Rechner versuchen, in Ultar OS einzubrechen – [Angriffstest](/security/test/)."))]}),
    ("sec", {"alt": True, "id": "boot", "h": L("1 · أمان الإقلاع", "1 · Boot security", "1 · Startsicherheit"), "body": [("checks", [
        L("‏UEFI Secure Boot بمفاتيح Ultar الخاصة (PK وKEK وdb) مسجّلة في Beelink GTi15 Ultra: يقلع الإصدار الموقّع، ويرفض البرنامج الثابت برنامجاً غير موقّع (2026-12-19) {{dev}}",
          "UEFI Secure Boot with Ultar's own keys (PK, KEK, db) enrolled on the Beelink GTi15 Ultra: the signed release starts, the firmware refuses an unsigned program (2026-12-19) {{dev}}",
          "UEFI Secure Boot mit Ultars eigenen Schlüsseln (PK, KEK, db) am Beelink GTi15 Ultra eingeschrieben: die signierte Ausgabe startet, die Firmware weist ein unsigniertes Programm ab (19.12.2026) {{dev}}"),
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
    ]), ("note", L("**الحدود:** على الجهاز الحقيقي لم تُختبر بعدُ حالات برنامج موقّع بمفتاح غريب، والقياس والحدّ الأدنى في شريحة Intel PTT، والرجوع إلى إصدار أقدم؛ هذه مثبتة في المحاكي فقط. على حاسوب لم تُسجَّل فيه مفاتيح Ultar يجب إيقاف Secure Boot.",
                   "**Limits:** on the real device, a program signed with a foreign key, measurement and floor in the Intel PTT chip, and a return to an older release are not tested yet; these are proven in the emulator only. On a computer without the Ultar keys enrolled, Secure Boot has to be off.",
                   "**Grenzen:** Am echten Gerät sind ein fremd signiertes Programm, Messung und Untergrenze im Intel-PTT-Chip und die Rückkehr zu einer älteren Ausgabe nicht geprüft; belegt sind sie nur im Emulator. Auf einem Rechner ohne eingeschriebene Ultar-Schlüssel muss Secure Boot aus sein."))]}),
    ("sec", {"id": "kernel", "h": L("2 · أمان النواة", "2 · Kernel security", "2 · Kernsicherheit"), "body": [("checks", [
        L("نواة خاصة بلغة Rust، ليست Linux ولا مشتقة منه؛ كل موضع unsafe في النواة مبرَّر وتفحصه أداة عند كل تغيير {{pub}}",
          "Its own kernel in Rust, not Linux and not derived from it; every unsafe place in the kernel is justified and checked by a tool on every change {{pub}}",
          "Eigener Kern in Rust, nicht Linux und nicht davon abgeleitet; jede unsafe-Stelle im Kern ist begründet und wird bei jeder Änderung von einem Werkzeug geprüft {{pub}}"),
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
    ("sec", {"alt": True, "id": "isolation", "h": L("3 · عزل العمليات والتطبيقات", "3 · Process and application isolation", "3 · Abschottung von Prozessen und Apps"), "body": [("checks", [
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
    ("sec", {"id": "drivers", "h": L("4 · عزل التعريفات", "4 · Driver isolation", "4 · Abschottung der Treiber"),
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
    ("sec", {"alt": True, "id": "updates", "h": L("5 · أمان التحديث", "5 · Update security", "5 · Update-Sicherheit"), "body": [("checks", [
        L("كل إصدار موقّع بـEd25519، والتوقيع منشور بجانب كل ملف ويمكن فحصه {{pub}}",
          "Every release is signed with Ed25519; the signature is published next to every file and can be checked {{pub}}",
          "Jede Ausgabe ist mit Ed25519 signiert; die Signatur liegt neben jeder Datei und ist prüfbar {{pub}}"),
        L("أدوار مفاتيح منفصلة: لكل نوع مفتاحه، والجهاز يقبل كل مفتاح لدوره فقط – فمفتاح تطبيق لا يستطيع توقيع تحديث للنظام {{ci}}",
          "Separate key roles: each kind has its own key, and the device accepts each key only for its role – an app key can never sign a system update {{ci}}",
          "Getrennte Schlüsselrollen: jede Art hat ihren eigenen Schlüssel, und das Gerät nimmt jeden Schlüssel nur für seine Rolle an – ein App-Schlüssel kann nie ein System-Update signieren {{ci}}"),
        L("تحديث A/B: النظام الجديد في النسخة الثانية، وإقلاع تجريبي، وإن فشل يعود الجهاز وحده؛ وحزمة معدّلة أو موقّعة بمفتاح غريب أو أقدم تُرفض (63 فحصاً) {{ci}}",
          "A/B update: the new system goes into the second copy and starts on trial; if it fails the device returns by itself; a modified, foreign-signed or older bundle is refused (63 checks) {{ci}}",
          "A/B-Update: das neue System kommt in die zweite Kopie und startet zur Probe; scheitert es, kehrt das Gerät von selbst zurück; ein verändertes, fremd signiertes oder älteres Bündel wird abgelehnt (63 Prüfungen) {{ci}}"),
        L("الحماية من الرجوع: رقم نسخة في التوقيع، وحدّ أدنى في المحمِّل وفي TPM {{ci}}",
          "Rollback protection: a version number inside the signature, and a floor in the loader and in the TPM {{ci}}",
          "Rückfallschutz: Versionsnummer in der Signatur, Untergrenze im Lader und im TPM {{ci}}"),
        L("التحديثات لا تلمس بياناتك: النظام في نسختين A/B منفصلتين عن قسم البيانات", "Updates never touch your data: the system lives in two A/B copies separate from the data partition", "Updates berühren Ihre Daten nie: das System liegt in zwei A/B-Kopien getrennt von der Datenpartition"),
    ]), ("note", L("**الحدود:** التحديث A/B مثبت في المحاكي؛ تحديث عبر الشبكة على الجهاز الحقيقي وانقطاع الكهرباء أثناء الإقلاع التجريبي لم يُثبتا على الجهاز بعدُ.",
                   "**Limits:** the A/B update is proven in the emulator; an update over the network on the real device and a power loss during the trial start are not proven on the device yet.",
                   "**Grenzen:** das A/B-Update ist im Emulator belegt; ein Update über das Netz am echten Gerät und ein Stromausfall während des Probestarts sind am Gerät nicht belegt."))]}),
    ("sec", {"id": "keys", "h": L("6 · المفاتيح والتوقيع", "6 · Keys and signing", "6 · Schlüssel und Signatur"),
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
                  L("انظر الملاحظة أدناه", "see the note below", "siehe Hinweis unten")],
                 [L("مفاتيح التوقيع عبر الإنترنت", "Online signing keys", "Online-Signierschlüssel"),
                  L("صور النظام، والتحديثات، وتطبيقات النظام، والمتجر، والنواة – كلٌّ بمفتاح خاص", "system images, updates, system apps, the store and the kernel – each with its own key", "Systemabbilder, Updates, System-Apps, Store und Kern – jeweils mit eigenem Schlüssel"),
                  L("خادم توقيع خاص: حاوية مشفّرة، وبرنامج توقيع بمستخدم خاص لا يوقّع إلا بصيغة ثابتة، وكل توقيع مسجَّل", "own signing server: an encrypted container, a signing program with its own user that signs only a fixed format, every signature logged", "eigener Signier-Server: verschlüsselter Container, Signierprogramm mit eigenem Benutzer, das nur ein festes Format signiert, jede Signatur protokolliert")],
             ]),
                 ("note", L("**الجذر غير المتصل (offline root):** الأدوات جاهزة ومختبرة بمفاتيح مؤقتة في المحاكي – جذر يُنشأ دون شبكة ولا يوقّع إلا المفاتيح الفرعية، وأداة إصدار ترفض جذراً هو نفسه مفتاح متصل. أما مراسم المفاتيح الفعلية لدى مالك المشروع فلم تُجرَ بعد؛ وحتى ذلك الحين جذر سلسلة الإقلاع هو نفسه مفتاح التحديث. شهادة المفاتيح الفرعية الحالية تغطي النسخ حتى 0.9.x.",
                            "**Offline root:** the tools are ready and tested with throwaway keys in the emulator – a root created without network that signs only sub-keys, and a release tool that refuses a root that is also an online key. The actual key ceremony of the project owner has not taken place yet; until then the root of the boot chain is the same key as the update key. The current sub-key certificate covers versions up to 0.9.x.",
                            "**Offline-Wurzel:** Die Werkzeuge sind fertig und mit Wegwerfschlüsseln im Emulator geprüft – eine ohne Netz erzeugte Wurzel, die nur Unterschlüssel signiert, und ein Freigabewerkzeug, das eine Wurzel ablehnt, die zugleich Online-Schlüssel ist. Die tatsächliche Schlüsselzeremonie des Projektinhabers hat nicht stattgefunden; bis dahin ist die Wurzel der Startkette derselbe Schlüssel wie der Update-Schlüssel. Das aktuelle Unterschlüssel-Zertifikat deckt die Versionen bis 0.9.x."))]}),
    ("sec", {"alt": True, "id": "encryption", "h": L("تشفير بياناتك", "Encrypting your data", "Verschlüsselung Ihrer Daten"), "body": [("checks", [
        L("برنامج التثبيت الرسومي يشفّر قسم البيانات دائماً: LUKS2 ‏(AES-XTS، والمفتاح مشتق بـArgon2id) {{ci}}",
          "The graphical installer always encrypts the data partition: LUKS2 (AES-XTS, key derived with Argon2id) {{ci}}",
          "Der grafische Installer verschlüsselt die Datenpartition immer: LUKS2 (AES-XTS, Schlüssel mit Argon2id abgeleitet) {{ci}}"),
        L("الافتراضي «شريحة الجهاز»: المفتاح مختوم في TPM ‏2.0 على قياسات الإقلاع (PCR 0 و2 و4 و7) مع PIN، ومفتاح استرداد من 48 رقماً؛ إن تغيّرت سلسلة الإقلاع لا يُفتح القرص. البديل: عبارة مرور {{ci}}",
          "Default “device chip”: the key is sealed in TPM 2.0 to the boot measurements (PCR 0, 2, 4, 7) with a PIN, plus a 48-digit recovery key; if the boot chain changes, the disk does not open. Alternative: a passphrase {{ci}}",
          "Vorgabe „Gerätechip“: der Schlüssel ist im TPM 2.0 an die Startmessungen (PCR 0, 2, 4, 7) mit PIN versiegelt, dazu ein 48-stelliger Wiederherstellungsschlüssel; ändert sich die Startkette, öffnet sich die Platte nicht. Alternativ: eine Passphrase {{ci}}"),
        L("المفتاح لا يصل إلا إلى النواة المفحوصة، والنواة نفسها تفكّ التشفير؛ وعند الإطفاء تُمسح المفاتيح من الذاكرة {{ci}}",
          "The key reaches only the verified kernel, and the kernel itself decrypts; at power-off the keys are wiped from memory {{ci}}",
          "Der Schlüssel erreicht nur den geprüften Kern, der Kern selbst entschlüsselt; beim Ausschalten werden die Schlüssel aus dem Speicher gelöscht {{ci}}"),
    ]), ("note", L("**الحدود:** الختم في TPM مثبت مع TPM محاكى (swtpm، ‏27 فحصاً)؛ على شريحة Intel PTT الحقيقية لم يُثبَت بعدُ.",
                   "**Limits:** sealing in the TPM is proven with an emulated TPM (swtpm, 27 checks); on a real Intel PTT chip it is not proven yet.",
                   "**Grenzen:** das Versiegeln im TPM ist mit emuliertem TPM belegt (swtpm, 27 Prüfungen); auf einem echten Intel-PTT-Chip ist es nicht belegt."))]}),
    ("sec", {"id": "calls", "h": L("اتصالات مشفّرة", "Encrypted communication", "Verschlüsselte Kommunikation"), "body": [("checks", [
        L("مكالمات صوت وصورة من طرف إلى طرف (X25519 وChaCha20-Poly1305)، موقّعة بمفتاح الجهاز، مع رقم أمان من 60 خانة للمقارنة {{lab}}",
          "End-to-end voice and video calls (X25519, ChaCha20-Poly1305), signed with the device key, with a 60-digit safety number to compare {{lab}}",
          "Ende-zu-Ende-Anrufe mit Ton und Bild (X25519, ChaCha20-Poly1305), mit dem Geräteschlüssel signiert, mit 60-stelliger Sicherheitsnummer zum Vergleichen {{lab}}"),
        L("الخادم يوصل الطرفين فقط ولا يحفظ شيئاً عن المكالمة؛ والمرحِّل لا يرى إلا نصاً مشفّراً {{lab}}",
          "The server only connects the two sides and keeps nothing about the call; the relay sees only ciphertext {{lab}}",
          "Der Server verbindet nur die beiden Seiten und speichert nichts über den Anruf; das Relay sieht nur Chiffretext {{lab}}"),
        L("المتجر والتحديثات عبر HTTPS، والجهاز يفحص التوقيع بنفسه بعد التنزيل {{dev}}",
          "Store and updates over HTTPS, and the device checks the signature itself after the download {{dev}}",
          "Store und Updates über HTTPS, und das Gerät prüft die Signatur nach dem Download selbst {{dev}}"),
    ]), ("note", L("المكالمات المشفّرة ومجموعة الأجهزة مختبرة على Linux؛ ولم تُجرَّب بعدُ بين جهازين حقيقيين.",
                   "Encrypted calls and the device mesh are tested on Linux; they have not been tried between two real devices yet.",
                   "Verschlüsselte Anrufe und der Geräteverbund sind unter Linux getestet; zwischen zwei echten Geräten sind sie nicht erprobt."))]}),
    ("sec", {"alt": True, "id": "evidence", "h": L("مصفوفة الإثبات", "Evidence matrix", "Belegmatrix"),
             "lead": L("كل وظيفة أمنية مع أقوى إثبات لها اليوم. التفاصيل والسجلات في [docs/STAND.md](" + REPO + "/blob/main/docs/STAND.md).",
                       "Every security function with its strongest evidence today. Details and logs are in [docs/STAND.md](" + REPO + "/blob/main/docs/STAND.md).",
                       "Jede Sicherheitsfunktion mit ihrem stärksten Beleg heute. Einzelheiten und Protokolle in [docs/STAND.md](" + REPO + "/blob/main/docs/STAND.md)."),
             "body": [("evlegend",), ("table", [L("الوظيفة", "Function", "Funktion"), L("على الجهاز", "On the device", "Am Gerät"), L("في المحاكي (CI)", "Emulator (CI)", "Emulator (CI)"), L("ملاحظة", "Note", "Hinweis")], [
                 ["Secure Boot (PK/KEK/db)", "✓ 2026-12-19", "✓", L("Beelink GTi15 Ultra", "Beelink GTi15 Ultra", "Beelink GTi15 Ultra")],
                 [L("فحص النظام بالكتل (verity)", "Block-wise system check (verity)", "Blockweise Systemprüfung (Verity)"), "✓", "✓", "–"],
                 ["W^X · NX · SMEP/SMAP", "✓ 2026-12-10", "✓", "–"],
                 ["ASLR · KASLR", "✓ 2026-12-13", "✓", "–"],
                 [L("خلايا التطبيقات وحقوق الخدمات", "App cells and service rights", "App-Zellen und Dienstrechte"), "✓ 2026-12-11", "✓", "–"],
                 [L("تعريفات كعمليات + IOMMU + الاستعادة", "Drivers as processes + IOMMU + recovery", "Treiber als Prozesse + IOMMU + Wiederherstellung"), "✓ 2026-12-19", "✓", L("Wi‑Fi، الشبكة، USB، الصوت", "Wi-Fi, network, USB, sound", "WLAN, Netz, USB, Ton")],
                 [L("قياس TPM والحدّ الأدنى", "TPM measurement and floor", "TPM-Messung und Untergrenze"), "–", "✓", "swtpm"],
                 [L("تشفير البيانات مع ختم TPM", "Data encryption with TPM sealing", "Datenverschlüsselung mit TPM-Versiegelung"), "–", "✓", "swtpm"],
                 [L("تحديث A/B مع الرجوع", "A/B update with fallback", "A/B-Update mit Rückfall"), "–", "✓", L("63 فحصاً", "63 checks", "63 Prüfungen")],
                 [L("الجذر غير المتصل", "Offline root", "Offline-Wurzel"), "–", L("بمفاتيح مؤقتة", "throwaway keys", "Wegwerfschlüssel"), L("المراسم لم تُجرَ", "ceremony pending", "Zeremonie ausstehend")],
                 [L("مكالمات مشفّرة، مجموعة الأجهزة", "Encrypted calls, device mesh", "Verschlüsselte Anrufe, Geräteverbund"), "–", "–", L("اختبارات Linux", "Linux tests", "Linux-Tests")],
             ])]}),
    ("sec", {"id": "verify", "h": L("تحقّق بنفسك", "Check it yourself", "Selbst prüfen"),
             "lead": L("كل ملف للتنزيل يأتي مع بصمة SHA‑256 وتوقيع Ed25519. [هكذا تتحقق](/install/verify/).", "Every download comes with a SHA-256 fingerprint and an Ed25519 signature. [This is how you check](/install/verify/).", "Jeder Download hat eine SHA-256-Prüfsumme und eine Ed25519-Signatur. [So prüfen Sie](/install/verify/)."),
             "body": [("table", [L("المفتاح", "Key", "Schlüssel"), L("معرّف المفتاح", "Key id", "Schlüssel-ID")], [
                 [L("صور النظام (الإصدارات)", "System images (releases)", "Systemabbilder (Ausgaben)"), "`120ad340add68278`"],
                 [L("تحديثات النظام", "System updates", "System-Updates"), "`1234279aff6f0921`"],
                 [L("تطبيقات النظام", "System apps", "System-Apps"), "`215aa97d3d56afd4`"],
                 [L("المتجر", "Store", "Store"), "`6b21ac34782c65ab`"]])]}),
    ("sec", {"alt": True, "id": "privacy", "h": L("الخصوصية على جهازك", "Privacy on your device", "Datenschutz auf Ihrem Gerät"), "body": [("checks", [
        L("لا يوجد على الخادم أي وصول عن بعد إلى الأجهزة: لا أوامر نظام ولا تثبيت صامت.", "The server has no remote access to devices: no system commands, no silent installs.", "Der Server hat keinen Fernzugriff auf Geräte: keine Systembefehle, keine stillen Installationen."),
        L("المساعد لا يستطيع أن يمنح نفسه صلاحيات؛ ما يُسمح له بتغييره تحدّده أنت وحدك.", "The helper cannot give itself rights; what it may change is decided by you alone.", "Der Helfer kann sich keine Rechte geben; was er ändern darf, entscheiden allein Sie."),
        L("التشخيص والموقع مطفآن من البداية.", "Diagnostics and location are off from the start.", "Diagnose und Standort sind von Anfang an aus."),
    ])]}),
    ("sec", {"id": "report", "h": L("الإبلاغ عن ثغرة أمنية", "Report a security issue", "Sicherheitslücke melden"),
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
     lead=L("نظام تشغيل تبقى سلسلة ثقته ومفاتيحه وقرارات تحديثه بيد المشغّل – مع إثبات قابل للفحص لكل وظيفة أمنية.",
            "An operating system whose chain of trust, keys and update decisions stay with the operator – with checkable evidence for every security function.",
            "Ein Betriebssystem, dessen Vertrauenskette, Schlüssel und Update-Entscheidungen beim Betreiber bleiben – mit prüfbarem Beleg für jede Sicherheitsfunktion."),
     desc=L("Ultar OS للمؤسسات: بنية الأمان، وطلب تقييم تقني أو عرض، والأدلة والتحقق، والعتاد المختبَر. نظام تشغيل مستقل بنواة Rust.",
            "Ultar OS for organizations: security architecture, requesting a technical evaluation or demo, evidence and verification, tested hardware. An independent operating system with a Rust kernel.",
            "Ultar OS für Organisationen: Sicherheitsarchitektur, technische Evaluation oder Demo anfragen, Belege und Prüfung, geprüfte Hardware. Ein unabhängiges Betriebssystem mit Rust-Kern."),
     blocks=[
    ("sec", {"id": "architecture", "h": L("بنية الأمان باختصار", "Security architecture in brief", "Sicherheitsarchitektur in Kürze"),
             "body": [("cards", [
                 {"h": L("بنية النواة", "Kernel architecture", "Kernarchitektur"),
                  "p": L("نواة خاصة بلغة Rust، ليست مشتقة من Linux: الذاكرة والعمليات وأنظمة الملفات والشبكة وحماية IOMMU. W^X وSMEP/SMAP وKASLR مثبتة على الجهاز.",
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
    ("sec", {"alt": True, "id": "evaluation", "h": L("التقييم التقني", "Technical evaluation", "Technische Evaluation"),
             "lead": L("ثلاث طرق للبدء. اكتب لنا ما تريد فحصه، والعتاد الذي تستخدمه، ونرد عليك بخطة واضحة.",
                       "Three ways to start. Tell us what you want to examine and which hardware you use, and we reply with a clear plan.",
                       "Drei Wege zum Einstieg. Schreiben Sie uns, was Sie prüfen möchten und welche Hardware Sie nutzen – wir antworten mit einem klaren Plan."),
             "body": [("cards", [
                 {"h": L("طلب عرض تقني", "Request a technical demo", "Technische Demo anfragen"),
                  "p": L("عرض مُراقَب على جهاز اختبار أو آلة افتراضية: البنية، والعزل، وسلسلة الإقلاع، ونتائج الاختبارات – دون أن تثبّت شيئاً بنفسك.",
                         "A controlled demonstration on a test device or a virtual machine: architecture, isolation, the boot chain and the test results – without installing anything yourself.",
                         "Eine kontrollierte Vorführung an einem Testgerät oder einer virtuellen Maschine: Architektur, Abschottung, Startkette und Prüfergebnisse – ohne selbst etwas zu installieren."),
                  "href": _MAIL + "Ultar%20OS%20%E2%80%93%20Technical%20demo", "more": "info@code-craft.tech"},
                 {"h": L("طلب نسخة تقييم", "Request an evaluation build", "Evaluationsbau anfragen"),
                  "p": L("نسخة من الإصدار الحالي لبيئة الاختبار لديك، مع دليل التثبيت والتحقق من التواقيع.",
                         "A build of the current release for your test environment, with the installation guide and signature verification.",
                         "Ein Bau der aktuellen Ausgabe für Ihre Testumgebung, mit Installationsanleitung und Signaturprüfung."),
                  "href": _MAIL + "Ultar%20OS%20%E2%80%93%20Evaluation%20build", "more": "info@code-craft.tech"},
                 {"h": L("التواصل مع هندسة الأمان", "Contact security engineering", "Sicherheitstechnik kontaktieren"),
                  "p": L("أسئلة عن نموذج التهديد، وإدارة المفاتيح، ونتائج الاختبارات – أو الإبلاغ عن ثغرة.",
                         "Questions about the threat model, key management and test results – or reporting a vulnerability.",
                         "Fragen zu Bedrohungsmodell, Schlüsselverwaltung und Prüfergebnissen – oder eine Schwachstelle melden."),
                  "href": _MAIL + "Security", "more": "info@code-craft.tech"},
             ], 3),
                 ("steps", [
                     {"h": L("1 · التواصل", "1 · Contact", "1 · Kontakt"), "p": L("الهدف، والعتاد، وما تريد التحقق منه.", "Your goal, your hardware and what you want to verify.", "Ihr Ziel, Ihre Hardware und was Sie prüfen möchten.")},
                     {"h": L("2 · النطاق", "2 · Scope", "2 · Umfang"), "p": L("نحدد معاً: عرض، أو نسخة تقييم، أو كلاهما – وعلى أي عتاد.", "Together we settle: a demonstration, an evaluation build or both – and on which hardware.", "Gemeinsam legen wir fest: Vorführung, Evaluationsbau oder beides – und auf welcher Hardware.")},
                     {"h": L("3 · التقييم", "3 · Evaluation", "3 · Evaluation"), "p": L("تفحص بنفسك: التواقيع، والعزل، و[اختبار الاختراق](/security/test/) بنصوصه العامة.", "You check for yourself: signatures, isolation and the [attack test](/security/test/) with its public scripts.", "Sie prüfen selbst: Signaturen, Abschottung und den [Angriffstest](/security/test/) mit seinen öffentlichen Skripten.")},
                 ]),
                 ("note", L("**مهم:** العرض أو نسخة التقييم ليسا اعتماداً أمنياً للإنتاج. Ultar OS لا يحمل اليوم أي شهادة، ولم تُجرِ جهةٌ خارجية مستقلة تدقيقاً أمنياً عليه بعد؛ التدقيقات المنشورة داخلية، موثّقة في المستودع.",
                            "**Important:** a demonstration or an evaluation build is not a security approval for production. Ultar OS holds no certification today, and no independent outside party has audited it yet; the published audits are internal and documented in the repository.",
                            "**Wichtig:** Eine Vorführung oder ein Evaluationsbau ist keine Sicherheitsfreigabe für den Produktivbetrieb. Ultar OS hat heute keine Zertifizierung, und eine unabhängige externe Prüfung hat bisher nicht stattgefunden; die veröffentlichten Audits sind intern und im Repository dokumentiert."))]}),
    ("sec", {"id": "evidence", "h": L("الأدلة والتحقق", "Evidence and verification", "Belege und Prüfung"),
             "body": [("table", [L("ما تريد فحصه", "What you want to check", "Was Sie prüfen möchten"), L("أين", "Where", "Wo")], [
                 [L("الشيفرة المصدرية كاملة", "The complete source code", "Der vollständige Quellcode"), "[GitHub: ultar-os-v2](" + REPO + ")"],
                 [L("بنية الأمان ومصفوفة الإثبات", "Security architecture and evidence matrix", "Sicherheitsarchitektur und Belegmatrix"), L("[بنية الأمان](/security/#evidence)", "[Security architecture](/security/#evidence)", "[Sicherheitsarchitektur](/security/#evidence)")],
                 [L("نموذج التهديد وسجل الثغرات", "Threat model and vulnerability register", "Bedrohungsmodell und Schwachstellenregister"), "[THREAT-MODEL.md](" + _DOCS + "security/THREAT-MODEL.md) · [VULNERABILITY-REGISTER.md](" + _DOCS + "security/VULNERABILITY-REGISTER.md)"],
                 [L("الحالة المثبتة بالتاريخ ودرجة الإثبات", "Proven state with date and evidence level", "Belegter Stand mit Datum und Belegstufe"), "[STAND.md](" + _DOCS + "STAND.md) · [TREIBER-STAND.md](" + _DOCS + "TREIBER-STAND.md)"],
                 [L("اختبار الاختراق والمقارنة مع Ubuntu", "Attack test and comparison with Ubuntu", "Angriffstest und Vergleich mit Ubuntu"), L("[اختبار الاختراق](/security/test/) · [لماذا Ultar](/why/)", "[Attack test](/security/test/) · [Why Ultar](/why/)", "[Angriffstest](/security/test/) · [Warum Ultar](/why/)")],
                 [L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"), L("[العتاد](/hardware/)", "[Hardware](/hardware/)", "[Hardware](/hardware/)")],
                 [L("سجل الإصدارات", "Release history", "Ausgabenverlauf"), L("[الإصدارات](/releases/)", "[Releases](/releases/)", "[Ausgaben](/releases/)")],
                 [L("التحقق من التنزيل", "Verifying a download", "Download prüfen"), L("[دليل التحقق](/install/verify/)", "[Verification guide](/install/verify/)", "[Prüfanleitung](/install/verify/)")],
                 [L("أدلة التثبيت", "Installation guides", "Installationsanleitungen"), L("[حاسوب](/install/desktop/) · [آلة افتراضية](/install/vm/)", "[Computer](/install/desktop/) · [Virtual machine](/install/vm/)", "[Rechner](/install/desktop/) · [Virtuelle Maschine](/install/vm/)")],
             ])]}),
    ("sec", {"alt": True, "id": "hardware", "h": L("العتاد المدعوم", "Supported hardware", "Unterstützte Hardware"),
             "lead": L("لا نَعِد بأن يعمل على كل حاسوب. هذا ما جرى اختباره فعلاً:", "We do not promise that it runs on any computer. This is what has actually been tested:", "Wir versprechen nicht, dass es auf jedem Rechner läuft. Das ist tatsächlich geprüft:"),
             "body": [("table", [L("المنصة", "Platform", "Plattform"), L("الإثبات", "Evidence", "Beleg"), L("ملاحظة", "Note", "Hinweis")], [
                 ["Beelink GTi15 Ultra (Intel Core Ultra 9 285H)", "{{dev}}", L("الجهاز المرجعي: Secure Boot، وVT‑d، وWi‑Fi ‏BE200، وشبكة E610، وNVMe، وUSB، والصوت، والرسوميات المدمجة، وNPU", "Reference device: Secure Boot, VT-d, Wi-Fi BE200, network E610, NVMe, USB, sound, integrated graphics, NPU", "Referenzgerät: Secure Boot, VT-d, WLAN BE200, Netz E610, NVMe, USB, Ton, integrierte Grafik, NPU")],
                 [L("QEMU وVMware ‏(x86_64، UEFI)", "QEMU and VMware (x86_64, UEFI)", "QEMU und VMware (x86_64, UEFI)"), "{{ci}}", L("في كل تغيير: الإقلاع، والتثبيت، وSecure Boot وTPM المحاكيان، والتحديث A/B", "On every change: start, installation, emulated Secure Boot and TPM, A/B update", "Bei jeder Änderung: Start, Installation, emulierter Secure Boot und TPM, A/B-Update")],
                 [L("IOMMU من AMD ‏(AMD‑Vi)", "AMD IOMMU (AMD-Vi)", "AMD-IOMMU (AMD-Vi)"), "{{ci}}", L("في المحاكي؛ لم يُختبر على جهاز AMD حقيقي", "In the emulator; not tested on a real AMD machine", "Im Emulator; auf echter AMD-Hardware nicht geprüft")],
                 [L("حواسيب x86_64 أخرى بنظام UEFI", "Other x86_64 computers with UEFI", "Andere x86_64-Rechner mit UEFI"), "–", L("غير مُعتمدة: قد تنقص تعريفات. نختبر عتادك ضمن التقييم.", "Not validated: drivers may be missing. We test your hardware as part of an evaluation.", "Nicht validiert: Treiber können fehlen. Ihre Hardware prüfen wir im Rahmen einer Evaluation.")],
             ]), ("btns", [(L("كل العتاد بالتفصيل", "All hardware in detail", "Alle Hardware im Einzelnen"), "/hardware/", "")])]}),
    ("sec", {"id": "trust", "h": L("أسئلة يطرحها العميل الحريص", "Questions a careful customer asks", "Fragen, die ein sorgfältiger Kunde stellt"), "body": [("faq", [
        (L("من يطوّر Ultar OS، ولمن يعود المنتج؟", "Who develops Ultar OS, and who owns it?", "Wer entwickelt Ultar OS, und wem gehört es?"),
         L("يطوّره KM Code Craft، ومؤسسه محمد أنس قرة محمد؛ والمنتج ملك KM Code Craft. الموقع: [code-craft.tech](https://code-craft.tech).",
           "KM Code Craft develops it, founded by Mohamad Anas Kara Mohamad; the product belongs to KM Code Craft. Website: [code-craft.tech](https://code-craft.tech).",
           "KM Code Craft entwickelt es, gegründet von Mohamad Anas Kara Mohamad; das Produkt gehört KM Code Craft. Webseite: [code-craft.tech](https://code-craft.tech).")),
        (L("هل يوجد مستودع عام؟", "Is there a public repository?", "Gibt es ein öffentliches Repository?"),
         L("نعم: [ultar-os-v2 على GitHub](" + REPO + ") – النواة والخدمات والتطبيقات والاختبارات ووثائق الحالة.",
           "Yes: [ultar-os-v2 on GitHub](" + REPO + ") – kernel, services, apps, tests and status documents.",
           "Ja: [ultar-os-v2 auf GitHub](" + REPO + ") – Kern, Dienste, Apps, Tests und Stand-Dokumente.")),
        (L("كيف تُوقَّع التحديثات؟", "How are updates signed?", "Wie werden Updates signiert?"),
         L("على خادم توقيع خاص بمفاتيح منفصلة لكل دور، وكل توقيع مسجَّل؛ والجهاز يفحص التوقيع بنفسه. التفاصيل في [المفاتيح والتوقيع](/security/#keys).",
           "On our own signing server with a separate key per role, every signature logged; the device checks the signature itself. Details in [keys and signing](/security/#keys).",
           "Auf einem eigenen Signier-Server mit getrenntem Schlüssel je Rolle, jede Signatur protokolliert; das Gerät prüft die Signatur selbst. Einzelheiten unter [Schlüssel und Signatur](/security/#keys).")),
        (L("ما الفحوص الأمنية التي أُجريت؟", "Which security checks have been done?", "Welche Sicherheitsprüfungen gab es?"),
         L("تدقيقات داخلية موثّقة، وآلاف الاختبارات الآلية في المحاكي عند كل تغيير، وfuzzing، وهجمات قابلة للتكرار، وفحوص على الجهاز المرجعي. لا يوجد بعد تدقيق خارجي مستقل ولا شهادة.",
           "Documented internal audits, thousands of automatic tests in the emulator on every change, fuzzing, repeatable attacks and checks on the reference device. There is no independent outside audit and no certification yet.",
           "Dokumentierte interne Audits, tausende automatische Tests im Emulator bei jeder Änderung, Fuzzing, wiederholbare Angriffe und Prüfungen am Referenzgerät. Eine unabhängige externe Prüfung und eine Zertifizierung gibt es bisher nicht.")),
        (L("كيف يمكن التحقق من البرنامج بشكل مستقل؟", "How can the software be verified independently?", "Wie lässt sich die Software unabhängig prüfen?"),
         L("افحص بصمة SHA‑256 وتوقيع Ed25519 لكل ملف، واقرأ الشيفرة، وأعِد تشغيل نصوص الهجوم العامة في نسخة اختبار على حاسوبك.",
           "Check the SHA-256 fingerprint and the Ed25519 signature of every file, read the code, and run the public attack scripts again in a test instance on your own computer.",
           "Prüfen Sie SHA-256-Prüfsumme und Ed25519-Signatur jeder Datei, lesen Sie den Code und wiederholen Sie die öffentlichen Angriffsskripte in einer Testinstanz auf Ihrem Rechner.")),
        (L("كيف يُبلَّغ عن مشكلة أمنية؟", "How are security problems reported?", "Wie werden Sicherheitsprobleme gemeldet?"),
         L("إلى [info@code-craft.tech](mailto:info@code-craft.tech) وفي الموضوع «Security»؛ العنوان نفسه في [security.txt](/.well-known/security.txt)، ومهلة الإفصاح 90 يوماً.",
           "To [info@code-craft.tech](mailto:info@code-craft.tech) with “Security” in the subject; the same address is in [security.txt](/.well-known/security.txt), with a 90-day disclosure window.",
           "An [info@code-craft.tech](mailto:info@code-craft.tech) mit „Security“ im Betreff; dieselbe Adresse steht in [security.txt](/.well-known/security.txt), Offenlegungsfrist 90 Tage.")),
    ])]}),
])

page("security/test", "support", L("اختبار الاختراق: هاجِم Ultar", "Attack test: try to break Ultar", "Angriffstest: Ultar angreifen"),
     lead=L("ندعو الباحثين ووكلاء الذكاء الاصطناعي إلى مهاجمة Ultar OS – بإذن صريح منّا، في نسخة اختبار يشغّلها كلٌّ منهم على حاسوبه. ما يُكتشف نصلحه أولاً، ثم نذكره هنا.",
            "We invite researchers and AI agents to attack Ultar OS – with our explicit permission, in a test instance each of them starts on their own computer. What is found, we fix first, then name it here.",
            "Wir laden Forschende und KI-Agenten ein, Ultar OS anzugreifen – mit unserer ausdrücklichen Erlaubnis, in einer Testinstanz, die jeder auf dem eigenen Rechner startet. Was gefunden wird, beheben wir zuerst und nennen es dann hier."),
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
             "body": [("evlegend",), ("checks", EVIDENCE)]}),
    ("sec", {"alt": True, "h": L("حماية للمختبِرين", "Safe harbour", "Schutz für Testende"), "body": [
        ("p", L("لن تتخذ KM Code Craft أي إجراء قانوني ضد من يختبر بحسن نية وفق هذه القواعد ويبلغنا بما وجد. هذا لا يسمح بشيء خارج نسختك، ولا يتحدث باسم غيرنا: أبلغ عن ثغرات حزم Ubuntu أو البرامج الثابتة صانعيها أيضاً.",
                "KM Code Craft will not take legal action against anyone who tests in good faith within these rules and reports what they find. This allows nothing outside your own instance and does not speak for others: report weaknesses in Ubuntu packages or firmware to their makers as well.",
                "KM Code Craft geht nicht rechtlich gegen Menschen vor, die nach diesen Regeln in gutem Glauben testen und melden, was sie finden. Das erlaubt nichts außerhalb Ihrer eigenen Instanz und spricht nicht für andere: Lücken in Ubuntu-Paketen oder Firmware bitte auch deren Herstellern melden.")),
        ("note", L("حتى الآن: لم يصلنا بلاغ من الخارج. نتائج فحوصنا الخاصة في [الأمان](/security/) و[مستوى النضج](/status/).",
                   "So far: no report from outside. The results of our own checks are on [Security](/security/) and [Maturity](/status/).",
                   "Bisher: keine Meldung von außen. Ergebnisse unserer eigenen Prüfungen unter [Sicherheit](/security/) und [Reifegrad](/status/)."))]}),
])

page("hardware", "products", L("العتاد المختبَر", "Tested hardware", "Geprüfte Hardware"),
     lead=L("على أي أجهزة يعمل Ultar OS اليوم – بصدق.", "Which devices Ultar OS runs on today – honestly.", "Auf welchen Geräten Ultar OS heute läuft – ehrlich."),
     blocks=[
    ("sec", {"body": [("table", [L("الجهاز", "Device", "Gerät"), L("الحالة", "Status", "Stand"), L("ملاحظة", "Note", "Hinweis")], [
        [L("آلة افتراضية: QEMU وVMware ‏(x86_64، UEFI)", "Virtual machine: QEMU and VMware (x86_64, UEFI)", "Virtuelle Maschine: QEMU und VMware (x86_64, UEFI)"), L("✓ في المحاكي {{ci}}", "✓ Emulator {{ci}}", "✓ Emulator {{ci}}"),
         L("الطريقة الموصى بها للتجربة. الإقلاع وسطح المكتب والتثبيت مختبَرة آلياً.", "The recommended way to try it. Start, desktop and installation are tested automatically.", "Der empfohlene Weg zum Ausprobieren. Start, Desktop und Installation automatisch geprüft.")],
        ["Beelink GTi15 Ultra (Intel Core Ultra 9 285H)", L("✓ على الجهاز {{dev}}", "✓ On the device {{dev}}", "✓ Am Gerät {{dev}}"),
         L("يعمل Ultar OS مباشرة على الجهاز (16 نواة) تحت Secure Boot بمفاتيحنا الخاصة (2026-12-19). النواة جاهزة بعد 2.4–2.8 ثانية مع حماية DMA ‏(VT‑d) وإعادة توجيه المقاطعات لكل جهاز، وساكنة 98.3–99.6% من الوقت في الخمول. أقراص NVMe بالمقاطعات (MSI-X)، وUSB، والصوت (ومنه بطاقات صوت USB)، ومراقب العتاد. الشبكة السلكية عبر بطاقة E610 ‏(10 غيغابت/ث)، وWi‑Fi عبر BE200 ‏(802.11ac على 5 غيغاهرتز، WPA2، ‏14.9 ميغابايت/ث تنزيلاً). تعريفات Wi‑Fi وUSB والصوت والشبكة تعمل كعمليات معزولة؛ وإن تعطّل أحدها يعود بعد إعادة ضبط الجهاز، أو يبقى الجهاز محجوباً إن لم يمكن ضبطه ([التفاصيل](/security/#drivers)، 2026-12-19). تعريف Intel الرسومي الخاص بنا (1920×1080، حتى 165 هرتز)، ونواة رسوميات Intel ‏(GuC)، ومحطة USB‑C بموزّعها وكاميرتها، وتطبيقات النظام الخمسة عشر كلها.",
           "Ultar OS runs directly on the device (16 cores) under Secure Boot with our own keys (2026-12-19). The kernel is ready after 2.4–2.8 seconds with DMA protection (VT-d) and interrupt remapping for every device, and rests 98.3–99.6 % of the time when idle. NVMe disks with interrupts (MSI-X), USB, sound (also USB sound cards) and the hardware watchdog. Wired network over the E610 (10 Gbit/s), Wi-Fi over the BE200 (802.11ac on 5 GHz, WPA2, 14.9 MB/s down). The Wi-Fi, USB, sound and network drivers run as isolated processes; if one fails it comes back after a device reset, or the device stays blocked when it cannot be reset ([details](/security/#drivers), 2026-12-19). Our own Intel graphics driver (1920×1080, up to 165 Hz), the Intel graphics core (GuC), a USB-C dock with its hub and camera, and all 15 system apps.",
           "Ultar OS läuft direkt auf dem Gerät (16 Kerne) unter Secure Boot mit eigenen Schlüsseln (19.12.2026). Der Kern ist nach 2,4–2,8 Sekunden bereit, mit DMA-Schutz (VT-d) und Unterbrechungs-Umleitung für jedes Gerät, und ruht im Leerlauf 98,3–99,6 % der Zeit. NVMe-Platten mit Unterbrechungen (MSI-X), USB, Ton (auch USB-Tonkarten) und Hardware-Wachhund. Kabelnetz über die E610 (10 Gbit/s), WLAN über die BE200 (802.11ac auf 5 GHz, WPA2, 14,9 MB/s herunter). Die Treiber für WLAN, USB, Ton und Kabelnetz laufen als abgeschottete Prozesse; fällt einer aus, kommt er nach einem Reset des Geräts wieder, oder das Gerät bleibt gesperrt, wenn es sich nicht zurücksetzen lässt ([Einzelheiten](/security/#drivers), 19.12.2026). Eigener Intel-Grafiktreiber (1920×1080, bis 165 Hz), Intel-Grafikkern (GuC), USB-C-Dock mit Hub und Kamera und alle 15 System-Apps.")],
        [L("كاميرات USB ‏(UVC، MJPEG)", "USB cameras (UVC, MJPEG)", "USB-Kameras (UVC, MJPEG)"), L("✓ على الجهاز {{dev}}", "✓ On the device {{dev}}", "✓ Am Gerät {{dev}}"),
         L("للمكالمات بالصورة؛ مختبَرة بكاميرا Logitech C920.", "For video calls; tested with a Logitech C920.", "Für Videoanrufe; geprüft mit einer Logitech C920.")],
        [L("لوحة مفاتيح وفأرة USB", "USB keyboard and mouse", "USB-Tastatur und -Maus"), L("✓ على الجهاز {{dev}}", "✓ On the device {{dev}}", "✓ Am Gerät {{dev}}"), L("مع التوصيل والفصل أثناء العمل.", "Including plugging in and out while running.", "Mit Ein- und Ausstecken im Betrieb.")],
        [L("شبكة عبر USB‑C ‏(RNDIS)", "Network over USB-C (RNDIS)", "Netz über USB-C (RNDIS)"), L("✓ في المحاكي {{ci}}", "✓ Emulator {{ci}}", "✓ Emulator {{ci}}"), L("مثلاً مشاركة الإنترنت من هاتف؛ مختبَرة في المحاكي.", "For example tethering from a phone; tested in the emulator.", "Etwa Tethering vom Handy; im Emulator geprüft.")],
        [L("حواسيب x86_64 أخرى بنظام UEFI", "Other x86_64 computers with UEFI", "Andere x86_64-Rechner mit UEFI"), L("غير مُعتمدة", "Not validated", "Nicht validiert"),
         L("قد يقلع النظام، لكن قد تنقص تعريفات. الإعدادات ← التعريفات والعتاد تُظهر ما ينقص.", "The system may start, but drivers may be missing. Settings → Drivers and hardware shows what is missing.", "Das System kann starten, aber Treiber können fehlen. Einstellungen → Treiber und Hardware zeigt, was fehlt.")],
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
        {"h": L("SSH إلى الجهاز", "SSH to the device", "SSH zum Gerät"), "p": L("الإعدادات ← النظام ← خيارات المطوّرين: ادخل إلى جهازك بمفتاحك عبر المنفذ 2222؛ مطفأ افتراضياً، والجلسة بلا صلاحيات النظام (قيد التطوير).", "Settings → System → Developer options: reach your device with your key on port 2222; off by default, and the session has no system rights (in development).", "Einstellungen → System → Entwickleroptionen: mit Ihrem Schlüssel über Port 2222 aufs Gerät; standardmäßig aus, die Sitzung ohne Systemrechte (in Arbeit).")},
        {"h": L("مفتاح ناشر", "A publisher key", "Ein Herausgeber-Schlüssel"), "p": L("لنشر تطبيقك في متجر Ultar، اكتب إلينا على [info@code-craft.tech](mailto:info@code-craft.tech).", "To publish your app in the Ultar Store, write to [info@code-craft.tech](mailto:info@code-craft.tech).", "Um Ihre App im Ultar Store zu veröffentlichen, schreiben Sie an [info@code-craft.tech](mailto:info@code-craft.tech).")},
    ], 3)]}),
])

page("account", "support", L("حساب Ultar", "Ultar account", "Ultar-Konto"),
     lead=L("حساب Ultar اختياري: الجهاز يعمل كاملاً بدونه.", "The Ultar account is optional: the device works fully without it.", "Das Ultar-Konto ist freiwillig: Das Gerät funktioniert auch ohne vollständig."),
     blocks=[
    ("sec", {"h": L("ما الذي يقدّمه الحساب", "What the account gives you", "Was das Konto bringt"), "body": [("cards", [
        {"h": L("رقم Ultar", "Ultar number", "Ultar-Nummer"), "p": L("رقم بصيغة `UOS-XXXX-XXXX` لمكالمات صوت وصورة مشفّرة من طرف إلى طرف – المكالمات مكتملة البناء {{lab}}.", "A number like `UOS-XXXX-XXXX` for end-to-end encrypted voice and video calls – the calls are built and finished {{lab}}.", "Eine Nummer wie `UOS-XXXX-XXXX` für Ende-zu-Ende verschlüsselte Sprach- und Videoanrufe – die Anrufe sind fertig gebaut {{lab}}.")},
        {"h": L("المجموعة عبر الإنترنت", "Mesh over the internet", "Verbund über das Internet"), "p": L("أجهزتك تجد بعضها حتى في شبكات مختلفة، عبر مرحِّل خادمنا.", "Your devices find each other even in different networks, through our server's relay.", "Ihre Geräte finden sich auch in verschiedenen Netzen, über das Relais unseres Servers.")},
        {"h": L("أجهزتك", "Your devices", "Ihre Geräte"), "p": L("لكل جهاز مفتاحه الخاص؛ الجهاز الجديد يحتاج إلى موافقتك، والاسترداد يأتي بمهلة انتظار وتحذير على كل أجهزتك.", "Every device has its own key; a new device needs your approval, and recovery comes with a waiting time and a warning on all your devices.", "Jedes Gerät hat einen eigenen Schlüssel; ein neues Gerät braucht Ihre Freigabe, und eine Wiederherstellung kommt mit Wartezeit und Warnung auf allen Geräten.")},
        {"h": L("أجهزتك في بوابة العملاء", "Your devices in the customer portal", "Ihre Geräte im Kundenportal"), "p": L("ترى أجهزتك في بوابة العملاء، ويمكنك أن تجعل أحدها يرنّ أو تقفله أو ترسل إليه رسالة – والجهاز يُعلِم بذلك. مبني ومختبَر، ويبدأ العمل مع أحد التحديثات القادمة.", "You see your devices in the customer portal and can make one ring, lock it or send it a message – and the device shows that it happened. Built and tested, goes live with one of the next updates.", "Im Kundenportal sehen Sie Ihre Geräte und können eines klingeln lassen, sperren oder ihm eine Nachricht schicken – das Gerät zeigt es an. Gebaut und geprüft, geht mit einem der nächsten Updates in Betrieb.")},
    ], 2), ("note", L("المتجر وتحديثات النظام لا تحتاج إلى حساب.", "The store and system updates need no account.", "Store und System-Updates brauchen kein Konto."))]}),
    ("sec", {"alt": True, "h": L("كيف تنشئ حساباً", "How to create an account", "So legen Sie ein Konto an"), "body": [("steps", [
        {"h": L("افتح الإعدادات", "Open Settings", "Einstellungen öffnen"), "p": L("الإعدادات ← الحسابات ← حساب Ultar.", "Settings → Accounts → Ultar account.", "Einstellungen → Konten → Ultar-Konto.")},
        {"h": L("سجّل الدخول بحساب عملاء KM – مبني، ويصل مع تحديث قادم", "Sign in with the KM customer account – built, arrives with an upcoming update", "Mit dem KM-Kundenkonto anmelden – gebaut, kommt mit einem nächsten Update"), "p": L("يعرض الجهاز رمزاً ورمز QR، وتؤكّد الجهاز من حساب العملاء لدى KM Code Craft؛ ولا تُكتب كلمة المرور على الجهاز أبداً. يُنشأ مفتاح الجهاز على جهازك ولا يغادره.", "The device shows a code and a QR code, and you confirm the device in your customer account at KM Code Craft; the password is never typed on the device. The device key is made on your device and never leaves it.", "Das Gerät zeigt einen Code und einen QR-Code, und Sie bestätigen das Gerät in Ihrem Kundenkonto bei KM Code Craft; das Kennwort wird nie am Gerät eingetippt. Der Geräteschlüssel entsteht auf Ihrem Gerät und verlässt es nie.")},
        {"h": L("فعّل ما تريده", "Switch on what you want", "Einschalten, was Sie wollen"), "p": L("استقبال مكالمات Ultar والمجموعة عبر الإنترنت – لكل خدمة مفتاح منفصل، واستقبال المكالمات مطفأ من البداية.", "Receiving Ultar calls and the mesh over the internet – each service has its own switch, and receiving calls is off from the start.", "Ultar-Anrufe annehmen und Verbund über das Internet – jeder Dienst hat einen eigenen Schalter, Anrufe annehmen ist anfangs aus.")},
    ]), ("note", L("حساب Ultar ينتقل إلى حساب العملاء لدى KM Code Craft: تسجيل الدخول على الجهاز، وأجهزتك في بوابة العملاء، والتحكم بها من البوابة مبنية ومختبَرة، وتبدأ العمل مع أحد تحديثات الخادم والنظام القادمة. وحتى ذلك الحين تدير الحساب والأجهزة من إعدادات الجهاز.", "The Ultar account is moving to the customer account at KM Code Craft: signing in on the device, your devices in the customer portal and controlling them from there are built and tested and go live with one of the next server and system updates. Until then you manage the account and devices in the device's Settings.", "Das Ultar-Konto wird auf das Kundenkonto bei KM Code Craft umgestellt: Anmeldung am Gerät, Ihre Geräte im Kundenportal und das Steuern von dort sind gebaut und geprüft und gehen mit einem der nächsten Server- und System-Updates in Betrieb. Bis dahin verwalten Sie Konto und Geräte in den Einstellungen des Geräts."))]}),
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
        {"h": L("تحقّق من الملف", "Verify the file", "Datei prüfen"), "p": L("بصمة SHA‑256 وتوقيع Ed25519.", "SHA-256 fingerprint and Ed25519 signature.", "SHA-256-Fingerabdruck und Ed25519-Signatur."), "href": "/install/verify/"},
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
        {"h": L("أضف مفتاح SSH", "Add an SSH key", "SSH-Schlüssel eintragen"), "p": L("في خطوة «الحساب» أثناء التثبيت أدخِل مفتاح SSH العام لحاسوبك؛ ومن الإقلاع الثاني ادخل بالمفتاح عبر المنفذ 2222 – بالمستخدم «entwickler» ودون صلاحيات النظام.", "In the “Account” step of the installation enter the public SSH key of your PC; from the second start on, connect with the key on port 2222 – as the user “entwickler”, without system rights.", "Im Installationsschritt „Konto“ den öffentlichen SSH-Schlüssel Ihres PCs eintragen; ab dem zweiten Start mit dem Schlüssel über Port 2222 verbinden – als Benutzer „entwickler“, ohne Systemrechte.")},
    ]), ("btns", [("Ultar Server", "/server/", "")])]}),
])

page("download/phone", "download", L("تنزيل إصدار الهاتف", "Download the phone release", "Handy-Ausgabe herunterladen"),
     lead=L("إصدار تجريبي لمن يريد التجربة على جهاز اختبار.", "An experimental release for anyone who wants to try it on a test device.", "Eine experimentelle Ausgabe zum Ausprobieren auf einem Testgerät."),
     blocks=[
    # The APK is a file in downloads/ on the VPS (kept by deploy-web.sh), not part of a signed Ultar delivery. Version,
    # size and SHA-256 come from downloads/ultar-android.json (app.js); without scripts the link is 0.3.1, which updates itself.
    ("sec", {"id": "android", "h": L("Ultar كتطبيق لأندرويد", "Ultar as an app for Android", "Ultar als App für Android"), "body": [
        ("p", L("يعمل Ultar كتطبيق على هاتفك بنظام أندرويد دون تثبيت نظام جديد.", "Ultar runs as an app on your Android phone, without installing a new system.", "Ultar läuft als App auf Ihrem Android-Handy, ohne ein neues System zu installieren.")),
        ("androidfile", L("تنزيل ملف APK", "Download APK", "APK herunterladen"),
         L("نسخة اختبار · أندرويد 11 أو أحدث · ARM بمعمارية 64 بت", "Test version · Android 11 or newer · 64-bit ARM", "Testversion · Android 11 oder neuer · 64-Bit-ARM"),
         L("نسخة اختبار {v} · أندرويد 11 أو أحدث · ARM بمعمارية 64 بت · {s}", "Test version {v} · Android 11 or newer · 64-bit ARM · {s}", "Testversion {v} · Android 11 oder neuer · 64-Bit-ARM · {s}")),
        ("steps", [
            {"h": L("نزّل ملف APK على الهاتف وافتحه", "Download the APK on your phone and open it", "APK auf dem Handy herunterladen und öffnen")},
            {"h": L("اسمح لمتصفحك مرة واحدة بتثبيت التطبيقات", "Allow your browser once to install apps", "Dem Browser einmalig erlauben, Apps zu installieren")},
            {"h": L("افتح Ultar واختر من «التولّي» ما الذي يتحكم به", "Open Ultar and choose under “Takeover” what it may control", "Ultar öffnen und unter „Übernahme“ freigeben, was es steuern soll"),
             "p": L("يمكنك التراجع عن كل خطوة.", "You can undo every step.", "Jeder Schritt lässt sich zurücknehmen.")}]),
        ("note", L("نسخة اختبار: ليست مخصصة للمكالمات المهمة ولا كحماية وحيدة للرسائل السرية. نزّلها من هذه الصفحة فقط.", "Test version: not meant for important calls or as the only protection for confidential messages. Download it only from this page.", "Testversion: nicht für wichtige Anrufe und nicht als einziger Schutz für vertrauliche Nachrichten gedacht. Nur von dieser Seite laden.")),
        ("androidsha",)]}),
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
        {"h": L("التحقق من التنزيل", "Verify a download", "Download prüfen"), "p": L("بصمة SHA‑256 وتوقيع Ed25519.", "SHA-256 fingerprint and Ed25519 signature.", "SHA-256-Fingerabdruck und Ed25519-Signatur."), "href": "/install/verify/"},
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
        {"h": L("البصمة (SHA‑256)", "Fingerprint (SHA-256)", "Fingerabdruck (SHA-256)"), "p": L("احسب البصمة وقارنها بالقيمة المعروضة في صفحة التنزيل.", "Compute the fingerprint and compare it with the value on the download page.", "Fingerabdruck berechnen und mit dem Wert auf der Download-Seite vergleichen."),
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
        (L("المالك", "Owner", "Inhaber"), L("KM Code Craft – Ultar OS منتج خاص بها", "KM Code Craft – Ultar OS is its own product", "KM Code Craft – Ultar OS ist ein eigenes Produkt")),
        (L("الشيفرة المصدرية", "Source code", "Quellcode"), "[GitHub: ultar-os-v2](" + REPO + ")"),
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


# ---- Release 1 (owner decision 2026-12-19): the site presents what Release 1 does. No maturity page, no lists of
# what is missing, no beta note, no goals; the internal plans (docs/OFFEN-PLAN.md, docs/STAND.md) keep every open
# item. Done here, after all pages, so the texts above stay as they were written.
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
STATUS_NOW["ok"] += [
    L("Secure Boot بمفاتيحنا الخاصة على Beelink GTi15 Ultra: يقلع الإصدار الموقّع، ويُرفض كل برنامج غير موقّع",
      "Secure Boot with our own keys on the Beelink GTi15 Ultra: the signed release starts, every unsigned program is refused",
      "Secure Boot mit eigenen Schlüsseln am Beelink GTi15 Ultra: die signierte Ausgabe startet, jedes unsignierte Programm wird abgewiesen"),
    L("التعريفات كعمليات معزولة خارج النواة – Wi‑Fi وUSB والصوت والشبكة السلكية: إن تعطّل تعريف، يُعاد ضبط الجهاز حيث يمكن ويعود التعريف، ويعيد Wi‑Fi الاتصال؛ وجهاز دون إعادة ضبط يبقى محجوباً",
      "Drivers as isolated processes outside the kernel – Wi-Fi, USB, sound and the wired network: if a driver fails, the device is reset where possible and the driver comes back, Wi-Fi joins again; a device without reset stays blocked",
      "Treiber als abgeschottete Prozesse außerhalb des Kerns – WLAN, USB, Ton und Kabelnetz: fällt ein Treiber aus, wird das Gerät wo möglich zurückgesetzt und der Treiber kommt wieder, das WLAN tritt wieder bei; ein Gerät ohne Reset bleibt gesperrt"),
]
NEWS = [n for n in NEWS if not _re.search(r"still open|Still open|Open:|not yet|/status/|items passed|of 10", n["p"]["en"] + n["h"]["en"])]
NEWS.insert(0, {
    "date": "2026-12-19",
    "h": L("Ultar OS – الإصدار 1", "Ultar OS – Release 1", "Ultar OS – Release 1"),
    "p": L("الإصدار 1 متاح للتنزيل في القناة المستقرة: نواة خاصة بلغة Rust، وسطح المكتب والخادم، ومتجر موقّع، وكل تطبيق في خليته. على Beelink GTi15 Ultra يقلع بـSecure Boot بمفاتيحنا الخاصة، وتعمل تعريفات Wi‑Fi وUSB والصوت والشبكة كعمليات معزولة، كلٌّ في نطاق IOMMU خاص، تعود بعد إعادة ضبط الجهاز إن تعطّلت.",
           "Release 1 is available in the stable channel: an own kernel in Rust, desktop and server, a signed store and every app in its own cell. On the Beelink GTi15 Ultra it starts under Secure Boot with our own keys, and the Wi-Fi, USB, sound and network drivers run as isolated processes, each in its own IOMMU domain, that come back after a device reset if they fail.",
           "Release 1 steht im Kanal „stable“ zum Herunterladen: eigener Kern in Rust, Desktop und Server, ein signierter Store und jede App in ihrer Zelle. Am Beelink GTi15 Ultra startet es unter Secure Boot mit eigenen Schlüsseln, und die Treiber für WLAN, USB, Ton und Netz laufen als abgeschottete Prozesse, jeder in eigener IOMMU-Domäne, die nach einem Ausfall über einen Reset des Geräts wiederkommen.")})
_REPLACE = {
    "Ein x86_64-Rechner mit UEFI, Secure Boot aus (der Lader ist dafür noch nicht signiert)": L(
        "حاسوب x86_64 بنظام UEFI؛ مع إيقاف Secure Boot ما لم تكن مفاتيح Ultar مسجّلة فيه",
        "An x86_64 computer with UEFI; Secure Boot off unless the Ultar keys are enrolled in it",
        "Ein x86_64-Rechner mit UEFI; Secure Boot aus, solange die Ultar-Schlüssel dort nicht eingeschrieben sind"),
    "Ja: die Option „neben einem vorhandenen System“ schreibt nur in den größten freien Bereich und verkleinert oder verschiebt nichts. Es ist aber eine Beta – vorher Daten sichern.": L(
        "نعم: خيار «بجانب نظام موجود» يكتب في أكبر مساحة حرة فقط، ولا يصغّر أو ينقل شيئاً. ومع ذلك احفظ بياناتك أولاً.",
        "Yes: the option “beside an existing system” writes only into the largest free region and shrinks or moves nothing. Back up your data first all the same.",
        "Ja: die Option „neben einem vorhandenen System“ schreibt nur in den größten freien Bereich und verkleinert oder verschiebt nichts. Sichern Sie Ihre Daten trotzdem vorher."),
    "Weil unser eigener Lader noch nicht für Secure Boot signiert ist. Alles danach wird gegen unsere Schlüssel geprüft.": L(
        "لأن محمّل الإقلاع موقّع بمفاتيح Ultar وليس بمفتاح Microsoft: على حاسوب لم تُسجَّل فيه مفاتيح Ultar يجب إيقاف Secure Boot. وكل ما بعده يُتحقق من توقيعه بمفاتيحنا.",
        "Because the boot loader is signed with the Ultar keys, not with the Microsoft key: on a computer without the Ultar keys enrolled, Secure Boot has to be off. Everything after it is checked against our keys.",
        "Weil der Lader mit den Ultar-Schlüsseln signiert ist, nicht mit dem Microsoft-Schlüssel: auf einem Rechner ohne eingeschriebene Ultar-Schlüssel muss Secure Boot aus sein. Alles danach wird gegen unsere Schlüssel geprüft."),
    "Das sind die Ziele, an denen wir jeden Tag arbeiten. Was heute schon funktioniert, steht unter [Stand](/releases/).": L(
        "هذا ما نعمل عليه كل يوم. ما يقدّمه الإصدار 1 تجده في [الإصدارات](/releases/).",
        "This is what we work on every day. What Release 1 offers is listed under [releases](/releases/).",
        "Daran arbeiten wir jeden Tag. Was Release 1 bietet, steht unter [Ausgaben](/releases/)."),
    "Beleg: Tests in der CI; am Gerät antwortet das lokale Modell, das Helfer-Blatt ist dort noch nicht geprüft": L(
        "الإثبات: اختبارات في CI؛ وعلى الجهاز يجيب النموذج المحلي", "Proof: tests in CI; on the device the local model answers",
        "Beleg: Tests in der CI; am Gerät antwortet das lokale Modell"),
    "x86_64 heute; ARM64 in Arbeit": L("x86_64", "x86_64", "x86_64"),
    "Der Ablauf als Animation: einmal koppeln, weitergeben, das Zielgerät fragt, an derselben Stelle weitermachen. Die Bildschirme zeigen die Texte des Systems; gebaut und unter Linux geprüft, mit zwei echten Geräten noch nicht erprobt.": L(
        "الخطوات كرسم متحرك: الإقران مرة واحدة، ثم التمرير، الجهاز الهدف يسأل، والمتابعة في الموضع نفسه. النصوص على الشاشات هي نصوص النظام.",
        "The steps as an animation: pair once, hand on, the target device asks, carry on at the same place. The screens show the system's own texts.",
        "Der Ablauf als Animation: einmal koppeln, weitergeben, das Zielgerät fragt, an derselben Stelle weitermachen. Die Bildschirme zeigen die Texte des Systems."),
    "Als Animation: ein Ablauf aus einem Satz, dann wird aus einer Tabelle der Plan einer App. Die Texte sind die des Systems und des Baukastens; Abläufe und Baukasten liefen am 03.12.2026 am Gerät, App-Fenster und Baukasten im Helfer sind gebaut und unter Linux getestet, am Gerät noch nicht gelaufen.": L(
        "كرسم متحرك: إجراء تلقائي من جملة واحدة، ثم يصبح جدول مخططاً لتطبيق. النصوص هي نصوص النظام وعُدّة البناء.",
        "As an animation: a flow from one sentence, then a spreadsheet becomes the plan of an app. The texts are those of the system and the kit.",
        "Als Animation: ein Ablauf aus einem Satz, dann wird aus einer Tabelle der Plan einer App. Die Texte sind die des Systems und des Baukastens."),
    "Das ist unser Ziel: Programme anderer Systeme laufen in einem eigenen abgeschotteten Bereich. Diese Komponenten sind in Arbeit.": L(
        "برامج Ubuntu ‏(.deb) تعمل على نواة Ultar، كلٌّ في خليته المعزولة؛ وبيئات Linux وWindows وAndroid يجلبها المتجر كمكوّنات.",
        "Programs for Ubuntu (.deb) run on the Ultar kernel, each in its own isolated cell; the runtimes for Linux, Windows and Android come from the store as components.",
        "Programme für Ubuntu (.deb) laufen auf dem Ultar-Kern, jedes in seiner eigenen abgeschotteten Zelle; die Laufzeiten für Linux, Windows und Android holt der Store als Bausteine."),
    "Kanal der Netz-Updates für installierte Geräte.": L(
        "الإصدار 1: صورة التثبيت للحاسوب وتحديثات الشبكة للأجهزة المثبّتة.",
        "Release 1: the installer image for computers and the network updates of installed devices.",
        "Release 1: das Installationsabbild für Rechner und die Netz-Updates für installierte Geräte."),
    "Das aktuelle Installationsabbild für Rechner – zum Testen.": L(
        "إصدارات مسبقة قبل الإصدار التالي – للتجربة.", "Previews before the next release – for testing.", "Vorab-Ausgaben vor dem nächsten Release – zum Testen."),
    "Jede Ausgabe mit Hinweisen, Dateien und Signaturen, dazu der ehrliche Stand des Systems.": L(
        "كل إصدار مع ملاحظاته وملفاته وتواقيعه، وما يقدّمه.", "Every release with its notes, files and signatures, and what it offers.",
        "Jede Ausgabe mit Hinweisen, Dateien und Signaturen und was sie bietet."),
    "**Ehrlichkeit:** wir schreiben, was funktioniert und was noch nicht, ohne Schönfärberei.": L(
        "**الصدق:** نكتب ما يعمل، بلا تجميل.", "**Honesty:** we write what works, without polish.", "**Ehrlichkeit:** wir schreiben, was funktioniert, ohne Schönfärberei."),
}
_OPEN = _re.compile(r"nächste Schritt|noch nicht|Noch nicht fertig|In Entwicklung|vorerst eine Beta|^Ziel:|geplant|in Arbeit|Beta verfügbar|115 noch|Prüfliste bestanden")


def _is_open(x):
    return isinstance(x, dict) and set(x) == {"ar", "en", "de"} and bool(_OPEN.search(x["de"]))


def _r1(v):
    if isinstance(v, dict):
        if set(v) == {"ar", "en", "de"}:
            return _REPLACE.get(v["de"], v)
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
for _p in PAGES:
    for _b in _p["blocks"]:
        if _b[0] == "hero":
            _b[1]["badge"] = L("Ultar OS · الإصدار 1 · نواة خاصة بلغة Rust", "Ultar OS · Release 1 · own kernel in Rust", "Ultar OS · Release 1 · eigener Kern in Rust")
NEWS = [n for n in _r1(_clean(NEWS)) if not _is_open(n["h"])]
NAV[:] = _clean(NAV)
for _k in list(SUBNAV):
    SUBNAV[_k] = _clean(SUBNAV[_k])
FOOTER[:] = _clean(FOOTER)
ASSET_VERSION = "r7"

# ---- Source access (owner, 2026-12-20): the repository will be made private; source access and keys are then given
# only on request. PUBLIC_SOURCE = False turns every GitHub link into plain text, every GitHub button into a request
# by mail, and rewrites the few sentences that call the source public. Flip it in the same change that makes the
# repository private, then build and deploy.
PUBLIC_SOURCE = False
SOURCE_REQUEST = "mailto:info@code-craft.tech?subject=Ultar%20OS%20%E2%80%93%20Source%20access"
_GH_LINK = _re.compile(r"\[([^\]]+)\]\(" + _re.escape(REPO) + r"[^)]*\)")
_GH_TEXT = {
    "Das öffentliche Repository auf GitHub: Kern, Dienste, Apps, Tests und Stand-Dokumente.": L(
        "الشيفرة كاملة – النواة والخدمات والتطبيقات والاختبارات – متاحة للجهات المقيِّمة عند الطلب.",
        "The complete code – kernel, services, apps, tests – is available to evaluators on request.",
        "Der vollständige Code – Kern, Dienste, Apps, Tests – steht Evaluatoren auf Anfrage zur Verfügung."),
    "Alles, was eine unabhängige Prüfung von Ultar OS braucht, ist öffentlich.": L(
        "التواقيع والبصمات وأدلة التحقق منشورة؛ والشيفرة المصدرية متاحة عند الطلب.",
        "Signatures, fingerprints and verification guides are public; the source code is available on request.",
        "Signaturen, Prüfsummen und Prüfanleitungen sind öffentlich; der Quellcode ist auf Anfrage verfügbar."),
    "Gibt es ein öffentliches Repository?": L("هل الشيفرة المصدرية متاحة؟", "Is the source code available?", "Ist der Quellcode verfügbar?"),
    "Ja: [ultar-os-v2 auf GitHub](" + REPO + ") – Kern, Dienste, Apps, Tests und Stand-Dokumente.": L(
        "نعم، عند الطلب: نمنح الجهات المقيِّمة وصولاً للقراءة إلى المستودع – النواة والخدمات والتطبيقات والاختبارات ووثائق الحالة. اكتب إلى [info@code-craft.tech](" + SOURCE_REQUEST + ").",
        "Yes, on request: evaluators get read access to the repository – kernel, services, apps, tests and status documents. Write to [info@code-craft.tech](" + SOURCE_REQUEST + ").",
        "Ja, auf Anfrage: Evaluatoren erhalten Lesezugriff auf das Repository – Kern, Dienste, Apps, Tests und Stand-Dokumente. Schreiben Sie an [info@code-craft.tech](" + SOURCE_REQUEST + ")."),
    "Prüfen Sie SHA-256-Prüfsumme und Ed25519-Signatur jeder Datei, lesen Sie den Code und wiederholen Sie die öffentlichen Angriffsskripte in einer Testinstanz auf Ihrem Rechner.": L(
        "افحص بصمة SHA‑256 وتوقيع Ed25519 لكل ملف؛ وبوصول إلى الشيفرة تقرأها وتعيد تشغيل نصوص الهجوم في نسخة اختبار على حاسوبك.",
        "Check the SHA-256 fingerprint and the Ed25519 signature of every file; with source access, read the code and run the attack scripts again in a test instance on your own computer.",
        "Prüfen Sie SHA-256-Prüfsumme und Ed25519-Signatur jeder Datei; mit Quellcode-Zugang lesen Sie den Code und wiederholen die Angriffsskripte in einer Testinstanz auf Ihrem Rechner."),
    "Der Code ist auf GitHub lesbar: Kern, Dienste, Tests und Angriffsskripte, die Sie selbst wiederholen können.": L(
        "الشيفرة – النواة والخدمات والاختبارات ونصوص الهجوم – متاحة للقراءة عند الطلب.",
        "The code – kernel, services, tests and attack scripts – is open to read on request.",
        "Der Code – Kern, Dienste, Tests und Angriffsskripte – ist auf Anfrage lesbar."),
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
        "تفحص بنفسك: التواقيع، والعزل، و[اختبار الاختراق](/security/test/)؛ ونصوص الهجوم مع الوصول إلى الشيفرة.",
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
