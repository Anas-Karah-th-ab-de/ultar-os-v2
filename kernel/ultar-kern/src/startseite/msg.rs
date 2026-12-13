//! Texte des Startbilds und der Startseite in den drei Systemsprachen (das Meldungsmodul von
//! `startseite.rs`, wie `msg.rs` des Kerns). Je Schlüssel eine Zeile `[Deutsch, Arabisch, Englisch]` –
//! dieselbe Reihenfolge wie die Sprachnummern in `sprache.rs` (`DE` = 0, `AR` = 1, `EN` = 2).

use super::Lang;

/// Texte, die der Systemsprache folgen (`s`): Startschritte, Kacheln, Übersicht, Konsole.
const SYSTEM: &[(&str, [&str; 3])] = &[
    (
        "starte",
        [
            concat!(ultar_brand::product!(), " startet"),
            concat!("جارٍ تشغيل ", ultar_brand::product!()),
            concat!("Starting ", ultar_brand::product!()),
        ],
    ),
    (
        "p_kern",
        [
            "Kern wird vorbereitet",
            "تهيئة النواة",
            "Preparing the kernel",
        ],
    ),
    (
        "p_hw",
        [
            "Geräte werden erkannt",
            "التعرف على الأجهزة",
            "Detecting devices",
        ],
    ),
    (
        "p_net",
        [
            "Netzwerk wird verbunden",
            "الاتصال بالشبكة",
            "Connecting to the network",
        ],
    ),
    (
        "p_disk",
        [
            "Laufwerke werden eingebunden",
            "تجهيز الأقراص",
            "Mounting drives",
        ],
    ),
    ("p_fertig", ["Bereit", "جاهز", "Ready"]),
    ("terminal", ["Terminal", "الطرفية", "Terminal"]),
    ("geraete", ["Geräte", "الأجهزة", "Devices"]),
    ("netz", ["Netzwerk", "الشبكة", "Network"]),
    (
        "sprache",
        ["Sprache: Deutsch", "اللغة: العربية", "Language: English"],
    ),
    ("neustart", ["Neu starten", "إعادة التشغيل", "Restart"]),
    ("aus", ["Ausschalten", "إيقاف التشغيل", "Shut down"]),
    ("zurueck", ["Zurück", "رجوع", "Back"]),
    ("weiter", ["Weiter", "التالي", "Next"]),
    ("prozessor", ["Prozessor", "المعالج", "Processor"]),
    ("speicher", ["Arbeitsspeicher", "الذاكرة", "Memory"]),
    ("kerne", ["Kerne", "أنوية", "cores"]),
    ("laufwerke", ["Laufwerke", "الأقراص", "Drives"]),
    ("frei", ["frei", "متاح", "free"]),
    ("mit_treiber", ["mit Treiber", "بتعريف", "with driver"]),
    ("seite", ["Seite", "صفحة", "page"]),
    (
        "wlan",
        [
            "WLAN-Karte erkannt – WLAN gibt es im installierten System, hier bitte Kabel nutzen",
            "بطاقة WLAN موجودة – الشبكة اللاسلكية تعمل في النظام المثبت، استخدم الكابل هنا",
            "Wi-Fi card found – Wi-Fi works in the installed system, please use a cable here",
        ],
    ),
    (
        "term_hinweis",
        [
            "`oberflaeche` = zurück zur Oberfläche, `hilfe` = Befehle",
            "اكتب «واجهة» للعودة إلى الواجهة و«مساعدة» لقائمة الأوامر",
            "type `ui` to return to the interface, `help` for commands",
        ],
    ),
];

/// Texte, die der beim Zeichnen gewählten Sprache folgen (`t`): Gruß, Gerätegruppen, Netzzustand.
const SEITE: &[(&str, [&str; 3])] = &[
    (
        "welcome",
        [
            concat!("Willkommen bei ", ultar_brand::product!()),
            concat!("مرحباً بك في ", ultar_brand::product!()),
            concat!("Welcome to ", ultar_brand::product!()),
        ],
    ),
    (
        "cat_net",
        ["Netzwerk (Kabel)", "شبكة سلكية", "Network (wired)"],
    ),
    ("cat_wlan", ["WLAN", "شبكة لاسلكية WLAN", "Wi-Fi"]),
    ("cat_disk", ["Speicher", "التخزين", "Storage"]),
    ("cat_usb", ["USB", "USB", "USB"]),
    ("cat_gpu", ["Grafik", "الرسوميات", "Graphics"]),
    ("cat_audio", ["Ton", "الصوت", "Audio"]),
    (
        "cat_bridge",
        ["Chipsatz/Brücken", "الشرائح والجسور", "Chipset/bridges"],
    ),
    (
        "cat_other",
        ["Weitere Geräte", "أجهزة أخرى", "Other devices"],
    ),
    (
        "net_no",
        ["Nicht verbunden", "غير متصل بالشبكة", "Not connected"],
    ),
    (
        "net_dev_no",
        [
            "Keine Netzwerkkarte mit Treiber",
            "لا توجد بطاقة شبكة بتعريف",
            "No network card with driver",
        ],
    ),
    (
        "inet_ok",
        ["Internet erreichbar", "الإنترنت متاح", "Internet reachable"],
    ),
    ("inet_no", ["kein Internet", "لا يوجد إنترنت", "no Internet"]),
];

/// Spalte einer Sprache in den Tabellen.
fn spalte(l: Lang) -> usize {
    match l {
        Lang::De => 0,
        Lang::Ar => 1,
        Lang::En => 2,
    }
}

fn suchen(tabelle: &[(&str, [&'static str; 3])], k: &str, l: Lang) -> &'static str {
    tabelle
        .iter()
        .find(|(key, _)| *key == k)
        .map_or("", |(_, texte)| texte[spalte(l)])
}

/// Text zum Schlüssel in der Systemsprache; unbekannte Schlüssel ergeben "".
pub(super) fn s(k: &str) -> &'static str {
    if k == "unter" {
        return crate::sprache::marke("brand.boot.subline");
    }
    suchen(SYSTEM, k, super::lang())
}

/// Text zum Schlüssel in der Sprache `l`; unbekannte Schlüssel ergeben "".
pub(super) fn t(l: Lang, k: &str) -> &'static str {
    suchen(SEITE, k, l)
}
