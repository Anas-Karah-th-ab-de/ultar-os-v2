//! The words the smallest help understands, in Arabic, English and German. No model is
//! involved: a request is matched against these words and nothing else.

use ultar_bus::messages::mesh::DeviceKind;

/// Words that ask to open something, and the apps they can name: `(words, app id)`.
pub const OPEN: [&str; 7] = ["افتح", "شغّل", "شغل", "open", "start", "öffne", "starte"];

/// Apps by the words people use for them.
pub const APPS: [(&[&str], &str); 6] = [
    (&["الملفات", "ملفات", "files", "dateien"], "org.ultar.files"),
    (&["المتصفح", "متصفح", "browser"], "org.ultar.browser"),
    (
        &[
            "الإعدادات",
            "اعدادات",
            "إعدادات",
            "settings",
            "einstellungen",
        ],
        "org.ultar.settings",
    ),
    (&["الطرفية", "طرفية", "terminal"], "org.ultar.terminal"),
    (
        &["المحرر", "محرر", "editor", "texteditor"],
        "org.ultar.editor",
    ),
    (&["المتجر", "متجر", "store"], "org.ultar.store"),
];

/// Words that ask how full the battery is.
pub const BATTERY: [&str; 5] = ["البطارية", "بطارية", "battery", "akku", "batterie"];
/// Words that ask how full the storage is.
pub const STORAGE: [&str; 6] = [
    "التخزين",
    "المساحة",
    "storage",
    "disk space",
    "speicher",
    "speicherplatz",
];
/// Words for the sound volume (followed by a number).
pub const VOLUME: [&str; 6] = ["الصوت", "صوت", "volume", "lautstärke", "مستوى الصوت", "ton"];
/// Words that mute.
pub const MUTE: [&str; 5] = ["اكتم", "كتم", "mute", "stumm", "صامت"];
/// Words that unmute.
pub const UNMUTE: [&str; 3] = ["ألغ الكتم", "الغ الكتم", "unmute"];
/// The sound itself, as a whole word: "Mach den Ton aus", "turn off the sound".
pub const SOUND: [&str; 5] = ["ton", "sound", "audio", "الصوت", "صوت"];
/// What switches it off and on: at the end, behind "turn", or – in Arabic – at the beginning.
pub const SOUND_OFF: [&str; 7] = ["aus", "ab", "off", "أطفئ", "اطفئ", "أوقف", "اوقف"];
/// See [`SOUND_OFF`].
pub const SOUND_ON: [&str; 7] = ["an", "ein", "on", "شغّل", "شغل", "فعّل", "فعل"];
/// Words that change nothing about a command.
pub const POLITE: [&str; 7] = ["bitte", "wieder", "mal", "please", "again", "من", "فضلك"];
/// Words for Wi-Fi.
pub const WIFI: [&str; 6] = [
    "واي فاي",
    "الواي فاي",
    "wi-fi",
    "wifi",
    "wlan",
    "الشبكة اللاسلكية",
];
/// Words that switch something on.
pub const ON: [&str; 7] = ["شغّل", "شغل", "فعّل", "فعل", " on", "ein", " an"];
/// Words that switch something off.
pub const OFF: [&str; 6] = ["أطفئ", "اطفئ", "أوقف", "اوقف", "off", "aus"];
/// Words that ask to continue on another device.
pub const CONTINUE: [&str; 7] = [
    "أكمل",
    "اكمل",
    "تابع",
    "continue",
    "hand over",
    "fortsetzen",
    "weitergeben",
];
/// Words that ask for the paired devices.
pub const DEVICES: [&str; 5] = ["أجهزتي", "اجهزتي", "الأجهزة", "devices", "geräte"];

/// Words for Bluetooth.
pub const BLUETOOTH: [&str; 3] = ["بلوتوث", "البلوتوث", "bluetooth"];
/// Words for airplane mode.
pub const AIRPLANE: [&str; 5] = [
    "وضع الطيران",
    "الطيران",
    "airplane",
    "flight mode",
    "flugmodus",
];
/// Words that ask for a screenshot.
pub const SCREENSHOT: [&str; 5] = [
    "لقطة شاشة",
    "لقطة",
    "screenshot",
    "bildschirmfoto",
    "صوّر الشاشة",
];
/// Words that lock the screen.
pub const LOCK: [&str; 6] = ["اقفل", "أقفل", "قفل الشاشة", "lock", "sperre", "sperren"];
/// Words that ask to send something.
pub const SEND: [&str; 14] = [
    "schick",
    "schicke",
    "schicken",
    "sende",
    "senden",
    "übertrage",
    "übertragen",
    "send",
    "transfer",
    "أرسل",
    "ارسل",
    "ابعث",
    "انقل",
    "إرسال",
];
/// Another device of the person.
pub const MY_DEVICE: [&str; 13] = [
    "mein handy",
    "meinem handy",
    "mein telefon",
    "mein smartphone",
    "mein tablet",
    "mein anderes gerät",
    "my phone",
    "my tablet",
    "my other device",
    "هاتفي",
    "جوالي",
    "جهازي اللوحي",
    "جهازي الآخر",
];
/// Words a request begins with that tells the helper to remember what follows.
pub const REMEMBER: [&str; 10] = [
    "تذكّر أن",
    "تذكر أن",
    "تذكر ان",
    "تذكّر",
    "تذكر",
    "احفظ",
    "remember that",
    "remember",
    "merke dir",
    "merk dir",
];
/// Words that ask for the notes the helper keeps.
pub const NOTES: [&str; 8] = [
    "ملاحظاتي",
    "ماذا تتذكر",
    "my notes",
    "what do you remember",
    "meine notizen",
    "was hast du dir gemerkt",
    "was weißt du über mich",
    "what do you know about me",
];
/// Words that ask for the list of tasks.
pub const TASKS: [&str; 6] = [
    "مهامي",
    "قائمة المهام",
    "my tasks",
    "to-do list",
    "meine aufgaben",
    "aufgabenliste",
];
/// Questions for the time or the day and nothing else, in small letters and without the signs and
/// the words of [`BY_THE_WAY`]: `Wie spät ist es gerade?`, `What's today's date?`.
pub const CLOCK: [&str; 49] = [
    "كم الساعة",
    "كم الساعه",
    "ما الساعة",
    "الساعة كم",
    "كم الوقت",
    "ما الوقت",
    "ما هو الوقت",
    "ما التاريخ",
    "ما هو التاريخ",
    "ما تاريخ",
    "ما هو تاريخ",
    "كم التاريخ",
    "أي يوم",
    "أي يوم هو",
    "اي يوم",
    "ما هو يوم",
    "what time is it",
    "what is the time",
    "what s the time",
    "whats the time",
    "tell me the time",
    "what day is it",
    "what day is",
    "which day is it",
    "what is the day",
    "what is the date",
    "what s the date",
    "what is s date",
    "what s s date",
    "whats the date",
    "what date is it",
    "tell me the date",
    "wie spät ist es",
    "wie spät haben wir",
    "wie spät haben wir es",
    "wie viel uhr ist es",
    "wieviel uhr ist es",
    "wie viel uhr haben wir",
    "sag mir die uhrzeit",
    "sag mir wie spät es ist",
    "weißt du wie spät es ist",
    "welche uhrzeit haben wir",
    "welche uhrzeit ist es",
    "welcher tag ist",
    "welcher wochentag ist",
    "welchen tag haben wir",
    "welches datum ist",
    "welches datum haben wir",
    "der wievielte ist",
];
/// Words such a question may have besides.
pub const BY_THE_WAY: [&str; 20] = [
    "الآن",
    "الان",
    "اليوم",
    "من",
    "فضلك",
    "لو",
    "سمحت",
    "now",
    "right",
    "today",
    "please",
    "currently",
    "bitte",
    "mal",
    "gerade",
    "jetzt",
    "heute",
    "denn",
    "eigentlich",
    "aktuell",
];
/// What people say for a device instead of its name, by its kind, in small letters: "mein Handy".
pub const KINDS: [(DeviceKind, &[&str]); 4] = [
    (
        DeviceKind::Phone,
        &[
            "هاتف",
            "الهاتف",
            "هاتفي",
            "جوال",
            "الجوال",
            "جوالي",
            "موبايل",
            "الموبايل",
            "موبايلي",
            "phone",
            "mobile",
            "smartphone",
            "handy",
            "telefon",
            "mobiltelefon",
        ],
    ),
    (
        DeviceKind::Tablet,
        &["تابلت", "الجهاز اللوحي", "جهازي اللوحي", "tablet"],
    ),
    (
        DeviceKind::Desktop,
        &[
            "حاسوب",
            "الحاسوب",
            "حاسوبي",
            "كمبيوتر",
            "الكمبيوتر",
            "computer",
            "pc",
            "laptop",
            "notebook",
            "rechner",
        ],
    ),
    (
        DeviceKind::Tv,
        &["تلفاز", "التلفاز", "tv", "television", "fernseher"],
    ),
];
/// Words before it that say whose it is.
pub const WHOSE: [&str; 9] = [
    "my", "the", "mein", "meine", "meinem", "meinen", "das", "dem", "den",
];
/// Words that make a request a question about this system.
pub const HOW: [&str; 9] = [
    "كيف",
    "ما هو",
    "ماذا",
    "how",
    "what",
    "help",
    "wie",
    "was ",
    "hilfe",
];
/// Words that tell of a problem: such a request is answered from the handbook.
pub const PROBLEM: [&str; 34] = [
    "لا ",
    "لم ",
    "مشكلة",
    "خطأ",
    "عطل",
    "لماذا",
    "أين",
    "اين",
    "توقف",
    " not ",
    "n't",
    "error",
    "problem",
    "broken",
    "why",
    "where",
    "fails",
    "failed",
    "cannot",
    " nicht",
    " kein",
    "fehler",
    "kaputt",
    "hängt",
    "warum",
    " wo ",
    "geht nicht",
    "vergessen",
    " voll",
    "forgot",
    " full",
    "نسيت",
    "فشل",
    "ممتلئ",
];
/// Help topics by the words people use for them: `(words, topic)`. The first match counts.
pub const HELP_TOPICS: [(&[&str], &str); 8] = [
    (
        &[
            "أقرن",
            "اقرن",
            "إقران",
            "اقتران",
            "pair",
            "koppel",
            "kopple",
        ],
        "pairing",
    ),
    (
        &[
            "أكمل",
            "اكمل",
            "أتابع",
            "متابعة",
            "continue",
            "hand over",
            "weiter",
        ],
        "continue",
    ),
    (&["ملف", "ملفات", "file", "datei"], "files"),
    (&["النموذج", "نموذج", "model", "modell"], "model"),
    (&["واي فاي", "الواي فاي", "wi-fi", "wifi", "wlan"], "wifi"),
    (&["بلوتوث", "bluetooth"], "bluetooth"),
    (&["تحديث", "التحديث", "update", "aktualis"], "updates"),
    (
        &[
            "تستطيع",
            "تفعل",
            "can you",
            "help",
            "kannst du",
            "hilfe",
            "مساعدة",
        ],
        "helper",
    ),
];

/// What a model writes for a place in a letter when it means the end of it.
pub const AT_THE_END: [&str; 5] = ["النهاية", "end", "last", "after", "ende"];

/// The words of the handbook search.
pub mod manual;
