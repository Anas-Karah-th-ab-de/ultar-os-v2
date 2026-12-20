"""Diagrams of ultar.code-craft.tech as inline SVG, in Arabic (mirrored, right to left), English and German.

Inline, so the page's fonts and colours apply (classes in style.css; no style attributes – the site's CSP
allows only 'self'). Every diagram has a title and a description for screen readers; the page shows the
same facts as text next to it. Values come from docs/PRE-PRODUCTION-READINESS.md and docs/STAND.md.

    svg(name, lang) -> str
"""
import html


def L(ar, en, de):
    return {"ar": ar, "en": en, "de": de}


def tx(v, lang):
    return v.get(lang) or v.get("en") if isinstance(v, dict) else str(v)


class Canvas:
    """Coordinates are written left to right; in Arabic every x is mirrored."""

    def __init__(self, name, lang, w, h, title, desc):
        self.name, self.lang, self.w, self.h = name, lang, w, h
        self.rtl = lang == "ar"
        self.parts = []
        self.title, self.desc = tx(title, lang), tx(desc, lang)

    def x(self, x, w=0):
        return self.w - x - w if self.rtl else x

    def box(self, x, y, w, h, cls="", r=14):
        self.parts.append(f'<rect class="bx {cls}" x="{self.x(x, w):.1f}" y="{y}" width="{w}" height="{h}" rx="{r}"/>')

    def text(self, x, y, value, cls="t", anchor="middle", lh=None):
        """Centred by default; 'start' means the start side of the language (right in Arabic)."""
        s = tx(value, self.lang) if isinstance(value, dict) else str(value)
        lines = s.split("\n")
        xx = self.x(x)
        # the root <svg> carries direction="rtl" in Arabic, so "start" already means the right edge there
        a = anchor if anchor in ("start", "end") else "middle"
        lh = lh or (21 if cls.startswith("t") else 18)
        spans = "".join(f'<tspan x="{xx:.1f}" dy="{0 if i == 0 else lh}">{html.escape(t)}</tspan>' for i, t in enumerate(lines))
        self.parts.append(f'<text class="{cls}" x="{xx:.1f}" y="{y}" text-anchor="{a}">{spans}</text>')

    def line(self, x1, y1, x2, y2, cls="ln", arrow=True):
        m = f' marker-end="url(#{self.name}-{self.lang}-a)"' if arrow else ""
        self.parts.append(f'<line class="{cls}" x1="{self.x(x1):.1f}" y1="{y1}" x2="{self.x(x2):.1f}" y2="{y2}"{m}/>')

    def path(self, d_ltr, cls="ln", arrow=False):
        """A path given as a list of (cmd, x, y); x mirrored in Arabic."""
        d = " ".join(f"{c}{self.x(px):.1f} {py}" for c, px, py in d_ltr)
        m = f' marker-end="url(#{self.name}-{self.lang}-a)"' if arrow else ""
        self.parts.append(f'<path class="{cls}" d="{d}"{m}/>')

    def circle(self, x, y, r, cls="dot"):
        self.parts.append(f'<circle class="{cls}" cx="{self.x(x):.1f}" cy="{y}" r="{r}"/>')

    def svg(self):
        pid = f"{self.name}-{self.lang}"
        dirattr = ' direction="rtl"' if self.rtl else ""
        return (f'<svg class="dg" viewBox="0 0 {self.w} {self.h}" role="img" aria-labelledby="{pid}-t {pid}-d"{dirattr}>'
                f'<title id="{pid}-t">{html.escape(self.title)}</title><desc id="{pid}-d">{html.escape(self.desc)}</desc>'
                f'<defs><marker id="{pid}-a" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">'
                f'<path class="ah" d="M0 0L10 5L0 10z"/></marker></defs>'
                + "".join(self.parts) + "</svg>")


# ------------------------------------------------------------------ 1. seven areas
LAYERS = [
    (L("تطبيقات من أنظمة أخرى", "Apps from other systems", "Fremd-Apps"),
     L("برامج من Ubuntu ‏(.deb) وWindows وAndroid – كلٌّ في خليته", "Programs from Ubuntu (.deb), Windows and Android – each in its own cell", "Programme aus Ubuntu (.deb), Windows und Android – jedes in eigener Zelle")),
    (L("تطبيقات النظام", "System apps", "System-Apps"),
     L("الإعدادات، الملفات، المتجر، المتصفح، المكتب، الهاتف", "Settings, Files, Store, Browser, Office, Phone", "Einstellungen, Dateien, Store, Browser, Büro, Telefon")),
    (L("المنصّة", "Platform", "Plattform"),
     L("مركّب النوافذ، سطح المكتب، واجهة الهاتف، لوحة المفاتيح", "Compositor, desktop, phone interface, keyboard", "Compositor, Desktop, Handy-Oberfläche, Tastatur")),
    (L("خدمات النظام", "System services", "Systemdienste"),
     L("الشبكة، الصوت، المجموعة، الخلايا، المساعد – لكل خدمة مستخدمها", "Network, sound, mesh, cells, helper – each service with its own user", "Netz, Ton, Verbund, Zellen, Helfer – jeder Dienst mit eigenem Benutzer")),
    (L("قلب النظام", "System core", "Systemkern"),
     L("الإقلاع، ملف الجهاز، ناقل النظام، اللغة، الحزم، اختيار التعريف", "Start, device profile, system bus, language, packages, driver choice", "Start, Geräteprofil, Systembus, Sprache, Pakete, Treiberwahl")),
    (L("التعريفات", "Drivers", "Treiber"),
     L("حزم تعريفات موقّعة داخل وسيط التثبيت", "Signed driver packages inside the installation medium", "Signierte Treiberpakete im Installationsmedium")),
    (L("نواة Ultar", "Ultar kernel", "Ultar-Kern"),
     L("بلغة Rust: الذاكرة، العمليات، استدعاءات النظام، أنظمة الملفات، الشبكة، حماية IOMMU", "In Rust: memory, processes, system calls, file systems, network, IOMMU protection", "In Rust: Speicher, Prozesse, Systemaufrufe, Dateisysteme, Netz, IOMMU-Schutz")),
]


def d_layers(lang):
    W, top, bh, gap = 960, 16, 50, 8
    n = len(LAYERS)
    H = top + (n + 1) * (bh + gap) + 10
    c = Canvas("layers", lang, W, H,
               L("أقسام Ultar OS السبعة", "The seven areas of Ultar OS", "Die sieben Bereiche von Ultar OS"),
               L("سبع طبقات من تطبيقات الأنظمة الأخرى في الأعلى حتى نواة Ultar في الأسفل؛ كل طبقة تعتمد فقط على ما تحتها.",
                 "Seven layers from apps of other systems at the top down to the Ultar kernel; each layer depends only on the ones below.",
                 "Sieben Schichten von den Fremd-Apps oben bis zum Ultar-Kern unten; jede Schicht hängt nur von denen darunter ab."))
    bx, bw = 20, 760
    for i, (name, what) in enumerate(LAYERS):
        y = top + i * (bh + gap)
        num = n - i
        hi = "hi" if num == 1 else ""
        c.box(bx, y, bw, bh, hi, r=12)
        c.box(bx + 10, y + 10, 30, 30, "num " + hi, r=15)
        c.text(bx + 25, y + 31, str(num), "t n on" if hi else "t n")
        c.text(bx + 54, y + 23, name, "t", "start")
        c.text(bx + 54, y + 42, what, "s", "start")
    y = top + n * (bh + gap)
    c.box(bx, y, bw, bh, "mu", r=12)
    c.text(bx + bw / 2, y + 31, L("العتاد: x86_64 مع UEFI ‏(ARM64 قيد العمل)", "Hardware: x86_64 with UEFI (ARM64 in progress)", "Hardware: x86_64 mit UEFI (ARM64 in Arbeit)"), "s")
    ax = bx + bw + 60
    c.line(ax, top + 8, ax, top + n * (bh + gap) - 14, "ln gold")
    c.text(ax + 70, top + 150, L("الاعتماد\nنحو الأسفل فقط", "Depends only\ndownwards", "Abhängig nur\nnach unten"), "t g")
    c.text(ax + 70, top + 210, L("يتحقق منه\nultar-check\nعند كل تغيير", "checked by\nultar-check\non every change", "geprüft von\nultar-check\nbei jeder Änderung"), "s")
    return c.svg()


# ------------------------------------------------------------------ 2. chain of trust at start
CHAIN = [
    (L("البرنامج الثابت", "Firmware", "Firmware"), L("UEFI Secure Boot\nبمفاتيحنا الخاصة", "UEFI Secure Boot\nwith our own keys", "UEFI Secure Boot\nmit eigenen Schlüsseln")),
    (L("المحمِّل", "Loader", "Lader"), L("موقّع (Authenticode)\nيفحص النواة والحد الأدنى", "signed (Authenticode)\nchecks kernel and floor", "signiert (Authenticode)\nprüft Kern und Untergrenze")),
    (L("النواة", "Kernel", "Kern"), L("توقيع Ed25519\nبشهادة مفتاح فرعي", "Ed25519 signature\nwith a sub-key certificate", "Ed25519-Signatur\nmit Unterschlüssel-Zertifikat")),
    (L("النظام", "System", "System"), L("للقراءة فقط\nكل كتلة تُفحص (verity)", "read-only\nevery block checked (verity)", "nur lesbar\njeder Block geprüft (Verity)")),
    (L("التطبيقات", "Apps", "Apps"), L("فهرس موقّع\nكلٌّ في خليته", "signed catalogue\neach in its own cell", "signierter Katalog\njede in eigener Zelle")),
]


def d_chain(lang):
    W, H = 960, 360
    c = Canvas("chain", lang, W, H,
               L("سلسلة الثقة عند الإقلاع", "The chain of trust at start", "Die Vertrauenskette beim Start"),
               L("كل مرحلة تفحص توقيع المرحلة التالية قبل تشغيلها: البرنامج الثابت، المحمِّل، النواة، النظام، التطبيقات. شريحة TPM تسجّل القياسات وتمنع الرجوع إلى نسخ أقدم، والتحديث يُكتب في النسخة الثانية A/B مع رجوع تلقائي.",
                 "Each stage checks the signature of the next before running it: firmware, loader, kernel, system, apps. The TPM records measurements and blocks older versions; an update goes to the second A/B copy with automatic fallback.",
                 "Jede Stufe prüft die Signatur der nächsten, bevor sie sie startet: Firmware, Lader, Kern, System, Apps. Der TPM zeichnet Messungen auf und sperrt ältere Fassungen; ein Update kommt in die zweite A/B-Kopie mit automatischem Rückfall."))
    bw, gap, y, bh = 162, 30, 24, 118
    for i, (h, s) in enumerate(CHAIN):
        x = 12 + i * (bw + gap)
        c.box(x, y, bw, bh, "hi" if i == 2 else "")
        c.text(x + bw / 2, y + 34, h, "t")
        c.text(x + bw / 2, y + 66, s, "s")
        if i < len(CHAIN) - 1:
            c.line(x + bw + 3, y + bh / 2, x + bw + gap - 3, y + bh / 2, "ln gold")
    c.text(12 + 2 * (bw + gap) + bw / 2, y + bh + 22, L("يفحص كل مرحلة قبل تشغيلها", "each stage checked before it runs", "jede Stufe geprüft, bevor sie läuft"), "s g")
    # TPM band
    ty = 196
    c.box(12, ty, 3 * bw + 2 * gap, 56, "mu", r=12)
    c.text(12 + (3 * bw + 2 * gap) / 2, ty + 24, L("شريحة TPM 2.0", "TPM 2.0 chip", "TPM-2.0-Chip"), "t")
    c.text(12 + (3 * bw + 2 * gap) / 2, ty + 44, L("قياس في PCR 9 · حد أدنى ضد النسخ الأقدم", "measured into PCR 9 · floor against older versions", "Messung in PCR 9 · Untergrenze gegen ältere Fassungen"), "s")
    # A/B band
    ax = 12 + 3 * (bw + gap)
    aw = 2 * bw + gap
    c.box(ax, ty, aw / 2 - 6, 56, "", r=12)
    c.box(ax + aw / 2 + 6, ty, aw / 2 - 6, 56, "", r=12)
    c.text(ax + aw / 4, ty + 24, L("النسخة A", "Copy A", "Kopie A"), "t")
    c.text(ax + aw / 4, ty + 44, L("تعمل الآن", "running now", "läuft jetzt"), "s")
    c.text(ax + 3 * aw / 4, ty + 24, L("النسخة B", "Copy B", "Kopie B"), "t")
    c.text(ax + 3 * aw / 4, ty + 44, L("التحديث + إقلاع تجريبي", "update + trial start", "Update + Probestart"), "s")
    c.text(ax + aw / 2, ty + 82, L("إن فشل الإقلاع التجريبي ← عودة تلقائية إلى A", "trial start fails → back to A by itself", "Probestart scheitert → von selbst zurück zu A"), "s g")
    c.text(W / 2, H - 22, L("مثبَت في المحاكي (CI، ‏2026-12-09): Secure Boot ‏45 فحصاً · صورة الإقلاع 21 · تحديث A/B ‏58 · على الجهاز: Secure Boot بمفاتيحنا (2026-12-19)",
                           "Proven in the emulator (CI, 2026-12-09): Secure Boot 45 checks · boot image 21 · A/B update 58 · on the device: Secure Boot with our keys (2026-12-19)",
                           "In QEMU-CI belegt (09.12.2026): Secure Boot 45 Prüfungen · Startabbild 21 · A/B-Update 58 · am Gerät: Secure Boot mit eigenen Schlüsseln (19.12.2026)"), "s")
    return c.svg()


# ------------------------------------------------------------------ 3. mesh
def d_mesh(lang):
    W, H = 960, 380
    c = Canvas("mesh", lang, W, H,
               L("مجموعة الأجهزة", "The device mesh", "Der Geräteverbund"),
               L("حاسوب وحاسوب محمول وهاتف مقترنة برمز من ستة أرقام؛ الاتصال بينها مشفّر من طرف إلى طرف، وعبر الإنترنت يمر بمرحِّل لا يرى إلا نصاً مشفّراً. الجهاز الهدف يسأل دائماً.",
                 "A computer, a laptop and a phone paired with a six-digit code; their connection is end-to-end encrypted, and across the internet it passes a relay that sees only ciphertext. The target device always asks.",
                 "Rechner, Laptop und Handy, gekoppelt mit einem sechsstelligen Code; die Verbindung ist Ende-zu-Ende verschlüsselt, über das Internet läuft sie durch ein Relais, das nur Verschlüsseltes sieht. Das Zielgerät fragt immer."))
    devs = [(80, 60, L("حاسوب", "Computer", "Rechner"), L("المكتب", "office", "Büro")),
            (80, 250, L("حاسوب محمول", "Laptop", "Laptop"), L("نفس الشبكة", "same network", "selbes Netz")),
            (700, 150, L("هاتف", "Phone", "Handy"), L("في الطريق", "on the way", "unterwegs"))]
    bw, bh = 180, 76
    for i, (x, y, h, s) in enumerate(devs):
        c.box(x, y, bw, bh, "hi" if i == 0 else "")
        c.text(x + bw / 2, y + 32, h, "t")
        c.text(x + bw / 2, y + 54, s, "s")
    # direct link computer <-> laptop
    c.line(170, 60 + bh + 4, 170, 250 - 6, "ln gold", arrow=True)
    c.line(170, 250 - 4, 170, 60 + bh + 6, "ln gold", arrow=True)
    c.text(300, 196, L("مباشرة، مشفّرة\nمن طرف إلى طرف", "direct, end-to-end\nencrypted", "direkt, Ende-zu-Ende\nverschlüsselt"), "s g")
    # relay
    rx, ry, rw, rh = 410, 150, 190, 76
    c.box(rx, ry, rw, rh, "mu")
    c.text(rx + rw / 2, ry + 32, L("مرحِّل", "Relay", "Relais"), "t")
    c.text(rx + rw / 2, ry + 54, L("يرى نصاً مشفّراً فقط", "sees only ciphertext", "sieht nur Verschlüsseltes"), "s")
    c.path([("M", 260, 98), ("L", 380, 98), ("L", 380, 175), ("L", rx - 4, 175)], "ln dash", arrow=True)
    c.line(rx + rw + 4, 188, 700 - 6, 188, "ln dash", arrow=True)
    c.text(650, 140, L("عبر الإنترنت", "across the internet", "über das Internet"), "s")
    # callouts
    c.text(480, 290, L("① الاقتران مرة واحدة برمز من 6 أرقام", "① pair once with a 6-digit code", "① einmal koppeln mit 6-stelligem Code"), "s", "start")
    c.text(480, 316, L("② «تابع على جهاز آخر» – الجهاز الهدف يسأل", "② “continue on another device” – the target asks", "② „Auf anderem Gerät weitermachen“ – das Ziel fragt"), "s", "start")
    c.text(480, 342, L("③ لكل جهاز صلاحياته: ملفات، حافظة، تحكّم، نموذج المساعد", "③ rights per device: files, clipboard, control, helper model", "③ Rechte je Gerät: Dateien, Zwischenablage, Steuerung, Helfer-Modell"), "s", "start")
    c.text(W / 2, H - 6, L("مبني ومختبَر على Linux", "Built and tested on Linux", "Gebaut und unter Linux getestet"), "s mu")
    return c.svg()


# ------------------------------------------------------------------ 4. helper
def d_helper(lang):
    W, H = 960, 330
    c = Canvas("helper", lang, W, H,
               L("كيف يتصرّف المساعد", "How the helper acts", "Wie der Helfer handelt"),
               L("طلبك بكلماتك ← المساعد يخطط للخطوات ← النظام يفحص الصلاحيات ← الخطوات العادية تُنفَّذ عبر ناقل النظام، والخطيرة يسأل عنها النظام في نافذته الخاصة؛ دون موافقتك لا يحدث شيء. كل خطوة تظهر في السجل.",
                 "Your request in your words → the helper plans steps → the system checks the rights → ordinary steps run over the system bus, dangerous ones are asked by the system in its own window; without your yes nothing happens. Every step shows in the log.",
                 "Ihre Bitte in eigenen Worten → der Helfer plant Schritte → das System prüft die Rechte → gewöhnliche Schritte laufen über den Systembus, gefährliche fragt das System im eigenen Fenster; ohne Ihr Ja passiert nichts. Jeder Schritt steht im Protokoll."))
    bw, bh, y, gp = 172, 86, 30, 40
    steps = [
        (L("طلبك", "Your request", "Ihre Bitte"), L("«رتّب الملفات\nوأخبر سامي أنني سأتأخر»", "“tidy up and tell\nSami I am late”", "„räum auf und sag\nSami, ich bin spät“")),
        (L("المساعد", "Helper", "Helfer"), L("يفهم ويخطط\nللخطوات", "understands and\nplans the steps", "versteht und\nplant die Schritte")),
        (L("فحص الصلاحيات", "Rights check", "Rechte-Prüfung"), L("فقط ما سمحت به\nمطفأ افتراضياً", "only what you allowed\noff by default", "nur Freigegebenes\nstandardmäßig aus")),
    ]
    for i, (h, s) in enumerate(steps):
        x = 12 + i * (bw + gp)
        c.box(x, y, bw, bh, "hi" if i == 2 else "")
        c.text(x + bw / 2, y + 30, h, "t")
        c.text(x + bw / 2, y + 54, s, "s")
        if i < 2:
            c.line(x + bw + 4, y + bh / 2, x + bw + gp - 4, y + bh / 2, "ln gold")
    ox = 12 + 3 * (bw + gp) + 10
    ow = W - ox - 12
    c.box(ox, 10, ow, 72, "")
    c.text(ox + ow / 2, 38, L("خطوة عادية", "Ordinary step", "Gewöhnlicher Schritt"), "t")
    c.text(ox + ow / 2, 60, L("تُنفَّذ عبر ناقل النظام", "runs over the system bus", "läuft über den Systembus"), "s")
    c.box(ox, 100, ow, 92, "warn")
    c.text(ox + ow / 2, 128, L("إرسال، حذف، دفع، تغيير", "Send, delete, pay, change", "Senden, löschen, zahlen, ändern"), "t")
    c.text(ox + ow / 2, 150, L("النظام يسأل في نافذته\nدون «نعم» لا يحدث شيء", "the system asks in its window\nno yes – nothing happens", "das System fragt im eigenen Fenster\nohne Ja passiert nichts"), "s")
    sx = 12 + 2 * (bw + gp) + bw
    c.path([("M", sx + 4, y + bh / 2), ("L", ox - 24, y + bh / 2), ("L", ox - 24, 46), ("L", ox - 4, 46)], "ln gold", arrow=True)
    c.path([("M", ox - 24, y + bh / 2), ("L", ox - 24, 146), ("L", ox - 4, 146)], "ln gold", arrow=True)
    # log band
    c.box(12, 222, W - 24, 56, "mu", r=12)
    c.text(W / 2, 246, L("كل خطوة مرئية: تمّ · لم تؤكَّد · فشلت · غير مسموح · بانتظارك", "Every step visible: done · not confirmed · failed · not allowed · waiting for you", "Jeder Schritt sichtbar: erledigt · nicht bestätigt · gescheitert · nicht erlaubt · wartet auf Sie"), "t")
    c.text(W / 2, 268, L("وضع «خفيّ» لا يحفظ شيئاً · زر «إيقاف» في كل لحظة", "Incognito keeps nothing · “Stop” at any moment", "Inkognito speichert nichts · „Stopp“ jederzeit"), "s")
    c.text(W / 2, H - 14, L("مبني ومختبَر آلياً (اختبارات الوحدات في CI)", "Built and tested automatically (unit tests in CI)", "Gebaut und automatisch getestet (Unit-Tests in der CI)"), "s mu")
    return c.svg()


# ------------------------------------------------------------------ 5. maturity (bar chart, one series)
AXES = [
    (L("ما قبل الإنتاج (البرمجيات) – الإجمالي", "Pre-production (software) – overall", "Pre-Production (Software) – gesamt"), 6.0, True),
    (L("بنية الأمان", "Security architecture", "Sicherheitsarchitektur"), 9.5, False),
    (L("النضج التقني", "Technical maturity", "Technische Reife"), 7.5, False),
    (L("أمان مُثبَت", "Proven security", "Nachgewiesene Sicherheit"), 8.5, False),
    (L("نضج المنتج", "Product maturity", "Produktreife"), 5.5, False),
    (L("أمان جاهز للإنتاج", "Security ready for production", "Sicherheit für Produktion"), 6.0, False),
]


def num(v, lang):
    s = f"{v:g}"
    return s.replace(".", ",") if lang == "de" else s


def d_maturity(lang):
    W, top, rh = 960, 34, 46
    H = top + len(AXES) * rh + 40
    c = Canvas("maturity", lang, W, H,
               L("درجات النضج من 10 (2026-12-13)", "Maturity scores out of 10 (2026-12-13)", "Reifegrade von 10 (13.12.2026)"),
               L("الإجمالي 6؛ بنية الأمان 9.5؛ النضج التقني 7.5؛ أمان مُثبَت 8.5؛ نضج المنتج 5.5؛ أمان جاهز للإنتاج 6.",
                 "Overall 6; security architecture 9.5; technical maturity 7.5; proven security 8.5; product maturity 5.5; security ready for production 6.",
                 "Gesamt 6; Sicherheitsarchitektur 9,5; technische Reife 7,5; nachgewiesene Sicherheit 8,5; Produktreife 5,5; Sicherheit für Produktion 6."))
    lx, bx, bw = 12, 330, 560
    for t in range(0, 11, 1):
        x = bx + bw * t / 10
        cls = "grid strong" if t in (0, 10) else "grid"
        c.parts.append(f'<line class="{cls}" x1="{c.x(x):.1f}" y1="{top - 8}" x2="{c.x(x):.1f}" y2="{top + len(AXES) * rh - 8}"/>')
        if t % 2 == 0:
            c.text(x, top + len(AXES) * rh + 12, str(t), "s")
    for i, (name, v, hi) in enumerate(AXES):
        y = top + i * rh
        c.text(lx, y + 21, name, "t" if hi else "s lab", "start")
        w = bw * v / 10
        cls = "bar hi" if hi else "bar"
        c.parts.append(f'<rect class="{cls}" x="{c.x(bx, w):.1f}" y="{y + 4}" width="{w:.1f}" height="24" rx="4"><title>{html.escape(tx(name, lang))}: {num(v, lang)}/10</title></rect>')
        c.text(bx + w + 10, y + 22, f"{num(v, lang)}", "t" if hi else "s val", "start")
    return c.svg()


# ------------------------------------------------------------------ 6. road to production
def d_road(lang):
    W, H = 960, 250
    c = Canvas("road", lang, W, H,
               L("الطريق إلى الإنتاج", "The road to production", "Der Weg zur Produktion"),
               L("ثلاث مراحل: ما قبل الإنتاج (البرمجيات، الآن 6 من 10)، ثم فحص العتاد على جهازين Beelink، ثم الجاهزية للإنتاج.",
                 "Three stages: pre-production (software, now 6 of 10), then the hardware check on two Beelink computers, then production readiness.",
                 "Drei Stufen: Pre-Production (Software, jetzt 6 von 10), dann die Hardware-Prüfung an zwei Beelink-Rechnern, dann die Produktionsreife."))
    bw, gap, y, bh = 280, 44, 40, 150
    st = [
        (L("جاهز لما قبل الإنتاج", "PRE-PRODUCTION-READY", "Pre-Production-reif"), L("كل المتطلبات البرمجية\nواختبارات آلية ناجحة\nدون اختبارات عتاد", "all software requirements\nautomated tests passed\nno hardware tests", "alle Software-Anforderungen\nautomatische Prüfungen bestanden\nohne Hardware-Tests")),
        (L("فحص العتاد", "HARDWARE-VALIDATION", "Hardware-Prüfung"), L("على جهازَي Beelink GTi15 Ultra:\nالإقلاع، VT-d، الرسوميات وNPU،\nالحرارة، السكون، التشغيل الطويل", "on two Beelink GTi15 Ultra:\nstart, VT-d, graphics and NPU,\nheat, sleep, long runs", "an zwei Beelink GTi15 Ultra:\nStart, VT-d, Grafik und NPU,\nWärme, Ruhezustand, Dauerlauf")),
        (L("جاهز للإنتاج", "PRODUCTION-READY", "Produktionsreif"), L("جاهز للاستعمال اليومي", "ready for daily use", "bereit für den Alltag")),
    ]
    for i, (h, s) in enumerate(st):
        x = 12 + i * (bw + gap)
        c.box(x, y, bw, bh, "hi" if i == 0 else "mu")
        c.text(x + bw / 2, y + 30, h, "t" + (" g" if i == 0 else ""))
        c.text(x + bw / 2, y + 60, s, "s")
        if i < 2:
            c.line(x + bw + 4, y + bh / 2, x + bw + gap - 4, y + bh / 2, "ln")
    # progress inside stage 1
    px, pw, py = 32, bw - 40, y + bh - 22
    c.parts.append(f'<rect class="track" x="{c.x(px, pw):.1f}" y="{py}" width="{pw}" height="10" rx="5"/>')
    c.parts.append(f'<rect class="bar hi" x="{c.x(px, pw * 0.6):.1f}" y="{py}" width="{pw * 0.6:.1f}" height="10" rx="5"/>')
    c.text(px, py - 9, L("نحن هنا: 6 من 10", "We are here: 6 of 10", "Wir sind hier: 6 von 10"), "s g", "start")
    c.text(12 + bw + gap + 20, py - 9, L("جارٍ منذ 2026-12-10", "Running since 2026-12-10", "Läuft seit 10.12.2026"), "s", "start")
    c.text(W / 2, H - 14, L("تقييم 2026-12-11 مقابل main ‏(eaf94e2a)، ومحاور الأمان 13 ديسمبر؛ فحص العتاد جارٍ منذ 2026-12-10 ولا يدخل في هذه الدرجة",
                           "Assessment 2026-12-11 against main (eaf94e2a), security axes 2026-12-13; the hardware check has been running since 2026-12-10 and does not count here",
                           "Bewertung 11.12.2026 gegen main (eaf94e2a), Sicherheitsachsen 13.12.2026; die Hardware-Prüfung läuft seit 10.12.2026 und zählt hier nicht mit"), "s mu")
    return c.svg()

# ------------------------------------------------------------------ 7. drivers outside the kernel (security page)
def d_drivers(lang):
    """Driver isolation: driver processes above the kernel, each device behind its own IOMMU domain, and what the
    kernel does on a fault (STAND 1.1h, device G1, 2026-12-19)."""
    W, H = 960, 470
    c = Canvas("drivers", lang, W, H,
               L("تعريفات خارج النواة", "Drivers outside the kernel", "Treiber außerhalb des Kerns"),
               L("التطبيقات وتعريفات الأجهزة عمليات منفصلة فوق النواة. كل جهاز خلف نطاق IOMMU خاص به، فلا يصل بـDMA إلا إلى ذاكرته. عند عطل توقف النواة الجهاز، وتعيد ضبطه إن أمكن (FLR)، وتبدأ التعريف من جديد؛ وجهاز لا يمكن إعادة ضبطه يبقى محجوباً حتى إعادة التشغيل.",
                 "Apps and device drivers are separate processes above the kernel. Every device sits behind its own IOMMU domain and can reach only its own memory by DMA. On a fault the kernel stops the device, resets it where possible (FLR) and starts the driver again; a device that cannot be reset stays blocked until the next restart.",
                 "Apps und Gerätetreiber sind eigene Prozesse über dem Kern. Jedes Gerät liegt hinter einer eigenen IOMMU-Domäne und erreicht per DMA nur seinen eigenen Speicher. Bei einem Fehler stoppt der Kern das Gerät, setzt es wenn möglich zurück (FLR) und startet den Treiber neu; ein Gerät ohne Reset bleibt bis zum Neustart gesperrt."))
    # row 1: processes
    procs = [(L("تطبيق", "App", "App"), L("خلية خاصة", "own cell", "eigene Zelle")),
             (L("تعريف Wi‑Fi", "Wi-Fi driver", "WLAN-Treiber"), L("عملية خاصة", "own process", "eigener Prozess")),
             (L("تعريف الشبكة", "Network driver", "Netztreiber"), L("عملية خاصة", "own process", "eigener Prozess")),
             (L("تعريف USB", "USB driver", "USB-Treiber"), L("عملية خاصة", "own process", "eigener Prozess")),
             (L("تعريف الصوت", "Sound driver", "Tontreiber"), L("عملية خاصة", "own process", "eigener Prozess"))]
    bw, gap, y = 168, 18, 18
    for i, (h, s) in enumerate(procs):
        x = 12 + i * (bw + gap)
        c.box(x, y, bw, 70, "" if i == 0 else "hi")
        c.text(x + bw / 2, y + 30, h, "t")
        c.text(x + bw / 2, y + 52, s, "s")
        c.line(x + bw / 2, y + 74, x + bw / 2, y + 108, "ln")
    # kernel band
    ky = 114
    c.box(12, ky, W - 24, 66, "mu", r=12)
    c.text(W / 2, ky + 28, L("نواة Ultar ‏(Rust)", "Ultar kernel (Rust)", "Ultar-Kern (Rust)"), "t")
    c.text(W / 2, ky + 50, L("صلاحيات · مقبض الجهاز · المقاطعات · إيقاف DMA عند العطل", "rights · device handle · interrupts · DMA stop on faults", "Rechte · Gerätegriff · Unterbrechungen · DMA-Stopp bei Fehlern"), "s")
    # IOMMU domains
    dy = 214
    for i in range(1, 5):
        x = 12 + i * (bw + gap)
        c.line(x + bw / 2, ky + 70, x + bw / 2, dy - 4, "ln gold")
        c.box(x, dy, bw, 56, "")
        c.text(x + bw / 2, dy + 24, L("نطاق IOMMU", "IOMMU domain", "IOMMU-Domäne"), "t")
        c.text(x + bw / 2, dy + 44, L("ذاكرته فقط", "its memory only", "nur eigener Speicher"), "s")
        c.line(x + bw / 2, dy + 60, x + bw / 2, dy + 88, "ln")
        c.box(x, dy + 92, bw, 46, "mu", r=10)
        c.text(x + bw / 2, dy + 121, L("الجهاز", "Device", "Gerät"), "s")
    c.box(12, dy, bw, 138, "mu", r=12)
    c.text(12 + bw / 2, dy + 50, L("VT‑d / AMD‑Vi\nإلزامي", "VT-d / AMD-Vi\nrequired", "VT-d / AMD-Vi\nPflicht"), "t")
    c.text(12 + bw / 2, dy + 104, L("بدونه تُحجب\nالأجهزة", "without it devices\nare blocked", "ohne sie werden\nGeräte gesperrt"), "s")
    # fault path
    fy = 378
    steps = [L("عطل أو سيل أخطاء DMA", "fault or DMA fault storm", "Fehler oder DMA-Fehlersturm"),
             L("إيقاف DMA للجهاز", "device DMA stopped", "DMA des Geräts gestoppt"),
             L("إعادة ضبط (FLR) إن وُجدت", "reset (FLR) if available", "Reset (FLR), falls vorhanden"),
             L("تعريف جديد يرتبط", "new driver binds", "neuer Treiber bindet")]
    sw, sg = 214, 18
    for i, s in enumerate(steps):
        x = 12 + i * (sw + sg)
        c.box(x, fy, sw, 46, "hi" if i == 3 else "", r=10)
        c.text(x + sw / 2, fy + 29, s, "s")
        if i < 3:
            c.line(x + sw + 2, fy + 23, x + sw + sg - 2, fy + 23, "ln gold")
    c.text(W / 2, H - 10, L("دون FLR: يبقى الجهاز محجوباً حتى إعادة التشغيل · على Beelink GTi15 Ultra في 2026-12-19",
                           "without FLR: the device stays blocked until restart · on the Beelink GTi15 Ultra, 2026-12-19",
                           "ohne FLR: Gerät bleibt bis zum Neustart gesperrt · am Beelink GTi15 Ultra, 19.12.2026"), "s g")
    return c.svg()


DIAGRAMS = {"layers": d_layers, "chain": d_chain, "mesh": d_mesh, "helper": d_helper, "maturity": d_maturity, "road": d_road, "drivers": d_drivers}


def svg(name, lang):
    return DIAGRAMS[name](lang)
