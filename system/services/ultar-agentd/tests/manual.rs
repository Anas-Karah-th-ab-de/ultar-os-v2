//! The handbook (`rootfs/usr/share/ultar/handbuch/{de,en,ar}.md`): the three languages hold the
//! same sections, every app of the image has one, and typical questions – how to use the
//! system, what to do when something does not work – find the right section in each language.

use ultar_agentd::manual::{self, SOURCES};

/// The apps of the image (`SYSTEM_APPS`), one source with the image build.
const SYSTEM_APPS: &str = include_str!("../../../../tools/vm/system-apps.sh");

fn ids(lang: &str) -> Vec<&'static str> {
    manual::sections(lang).into_iter().map(|s| s.id).collect()
}

#[test]
fn the_three_handbooks_hold_the_same_sections_in_the_same_order() {
    let de = ids("de");
    assert!(de.len() >= 50, "{} sections", de.len());
    for (lang, _) in SOURCES {
        assert_eq!(ids(lang), de, "{lang}: same ids in the same order as de");
    }
    let mut unique = de.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), de.len(), "every id once");
    for id in &de {
        assert!(
            id.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{id}"
        );
    }
}

#[test]
fn every_section_has_a_title_search_words_and_a_short_answer_in_every_language() {
    for (lang, _) in SOURCES {
        for s in manual::sections(lang) {
            assert!(!s.title.is_empty(), "{lang} {}", s.id);
            assert!(!s.words.is_empty(), "{lang} {}: search words", s.id);
            let short = s.short();
            assert!(!short.is_empty(), "{lang} {}: short answer", s.id);
            assert!(
                short.chars().count() <= manual::SHORT_CHARS,
                "{lang} {}: the first paragraph is the short answer ({} characters)",
                s.id,
                short.chars().count()
            );
            assert!(
                !short.starts_with('>')
                    && !short.starts_with('-')
                    && !short.starts_with("1.")
                    && !short.ends_with(':'),
                "{lang} {}: the short answer is a sentence, not a list, its heading or a plan",
                s.id
            );
        }
    }
}

/// The handbook describes the running system: a number written into it is wrong with the next
/// update (G1 showed "0.9.5" on 0.9.10). Settings › About says the version.
#[test]
fn no_section_names_a_fixed_version_of_the_system() {
    let number = |word: &str| {
        let parts: Vec<&str> = word.trim_matches('.').split('.').collect();
        let small = |p: &&str| p.parse::<u16>().is_ok_and(|n| n < 1000);
        // (the last part of a date is a year, an address has four)
        parts.len() == 3 && parts.iter().all(small)
    };
    for (lang, text) in SOURCES {
        let mut words = text.split(|c: char| !c.is_ascii_digit() && c != '.');
        assert_eq!(words.find(|w| number(w)), None, "{lang}");
        for word in ["Vorabversion", "Testversion", "pre-release", "تجريبي:"] {
            assert!(!text.contains(word), "{lang}: {word}");
        }
    }
}

/// What is planned is marked in every language alike: a translation never turns a plan
/// into something the system does.
#[test]
fn planned_paragraphs_are_marked_alike_in_every_language() {
    let de = manual::sections("de");
    for (lang, _) in SOURCES {
        for (a, b) in de.iter().zip(manual::sections(lang)) {
            assert_eq!(
                a.planned_count(),
                b.planned_count(),
                "{lang} {}: planned paragraphs",
                a.id
            );
        }
    }
    // the marks are read at all; how many there are falls with every plan that is built
    assert!(de.iter().any(|s| s.has_planned()));
}

/// The handbook goes to a model as data between markers made of `<<<` and `>>>`
/// (`untrusted.rs`); it is the system's own text, but it never holds them.
#[test]
fn the_handbook_never_holds_the_markers_of_data() {
    for (lang, text) in SOURCES {
        assert!(
            !text.contains("<<<") && !text.contains(">>>"),
            "{lang}: no data markers"
        );
    }
}

#[test]
fn every_app_of_the_image_has_its_section() {
    let line = SYSTEM_APPS
        .lines()
        .find(|l| l.trim_start().starts_with("SYSTEM_APPS="))
        .expect("SYSTEM_APPS in tools/vm/system-apps.sh");
    let list = line.split_once('=').unwrap().1.trim_matches('"');
    let apps: Vec<&str> = list
        .split('|')
        .filter_map(|entry| entry.split(':').next())
        .collect();
    // doc and sheet left the image with Ultar Office (OF-1); office comes with its own delivery
    assert_eq!(apps.len(), 17, "{apps:?}");
    let de = ids("de");
    for app in apps {
        let id = format!("app-{app}");
        assert!(de.contains(&id.as_str()), "no section {id}");
    }
}

/// Typical questions of people, in their words, and the section that answers them.
const GERMAN: [(&str, &str); 22] = [
    ("Wie lege ich einen zweiten Benutzer an?", "people"),
    (
        "Kannst du mir eine App für meine Kundentermine bauen?",
        "workshop-wish",
    ),
    ("Warum habe ich keinen Ton?", "fix-sound"),
    ("Mein WLAN verbindet nicht", "fix-wifi"),
    ("kein internet", "fix-wifi"),
    ("Wie installiere ich eine App?", "app-store"),
    ("Wie lösche ich eine App?", "app-store"),
    ("Wie kopple ich mein Handy?", "mesh"),
    ("Das Video von der Kamera spielt nicht", "fix-media"),
    ("Wie mache ich ein Bildschirmfoto?", "shortcuts"),
    ("Festplatte voll, was tun?", "fix-storage"),
    ("Update ist fehlgeschlagen", "fix-update"),
    ("System startet nicht mehr", "recovery"),
    ("Wie installiere ich ein deb Paket?", "foreign"),
    ("Passwort vergessen", "fix-password"),
    ("Bluetooth Kopfhörer verbinden nicht", "fix-bluetooth"),
    ("Der Helfer tut nichts", "fix-helper"),
    ("Bildschirm schwarz", "fix-display"),
    ("Was ist gerade auf meinem Bildschirm?", "helper-screen"),
    ("Wie ändere ich das Hintergrundbild?", "app-images"),
    ("Wie kann ich ein Foto zuschneiden?", "app-images"),
    ("Wie schalte ich Untertitel ein?", "app-media"),
];
const ENGLISH: [(&str, &str); 22] = [
    ("how do I switch to another user", "people"),
    (
        "Can you build me an app for my customer appointments?",
        "workshop-wish",
    ),
    ("Why is there no sound?", "fix-sound"),
    ("My wifi does not connect", "fix-wifi"),
    ("How do I install an app?", "app-store"),
    ("How do I pair my phone?", "mesh"),
    ("the camera video does not play", "fix-media"),
    ("How do I take a screenshot?", "shortcuts"),
    ("disk full", "fix-storage"),
    ("the update failed", "fix-update"),
    ("the system does not boot anymore", "recovery"),
    ("how to install a deb package", "foreign"),
    ("I forgot my password", "fix-password"),
    ("bluetooth headphones won't connect", "fix-bluetooth"),
    ("the helper does nothing", "fix-helper"),
    ("black screen", "fix-display"),
    ("how do I change the language to Arabic", "language"),
    ("can I print a pdf", "app-pdf"),
    ("explain what is on my screen", "helper-screen"),
    ("how do I change the wallpaper", "app-images"),
    ("crop a photo", "app-images"),
    ("the film has no subtitles", "app-media"),
];
const ARABIC: [(&str, &str); 22] = [
    ("كيف أضيف مستخدمًا آخر", "people"),
    ("هل يمكنك بناء تطبيق لمواعيد عملائي؟", "workshop-wish"),
    ("لماذا لا يوجد صوت؟", "fix-sound"),
    ("الواي فاي لا يتصل", "fix-wifi"),
    ("ما في نت", "fix-wifi"),
    ("كيف أثبت تطبيق؟", "app-store"),
    ("كيف أحذف تطبيق", "app-store"),
    ("كيف أقرن هاتفي؟", "mesh"),
    ("فيديو الكاميرا لا يعمل", "fix-media"),
    ("كيف آخذ لقطة شاشة", "shortcuts"),
    ("التخزين ممتلئ", "fix-storage"),
    ("فشل التحديث", "fix-update"),
    ("النظام لا يقلع", "recovery"),
    ("كيف أثبت حزمة deb", "foreign"),
    ("نسيت كلمة المرور", "fix-password"),
    ("سماعات البلوتوث لا تتصل", "fix-bluetooth"),
    ("المساعد لا يفعل شيئًا", "fix-helper"),
    ("الشاشة سوداء", "fix-display"),
    ("ماذا يوجد على شاشتي؟", "helper-screen"),
    ("كيف أغير الخلفية", "app-images"),
    ("كيف أقتص صورة", "app-images"),
    ("كيف أظهر ترجمة الفيلم", "app-media"),
];

#[test]
fn typical_questions_find_their_section_in_their_language() {
    let mut wrong = Vec::new();
    let asked = GERMAN
        .iter()
        .map(|q| ("de", q))
        .chain(ENGLISH.iter().map(|q| ("en", q)))
        .chain(ARABIC.iter().map(|q| ("ar", q)));
    for (lang, &(question, want)) in asked {
        let hits = manual::search(question, 3);
        let first = hits.first();
        let ok = first.is_some_and(|h| h.strong && h.section.id == want && h.section.lang == lang);
        if !ok {
            let got: Vec<String> = hits
                .iter()
                .map(|h| format!("{}/{} {:.1}", h.section.lang, h.section.id, h.score))
                .collect();
            wrong.push(format!("{question:?} ({lang}) → {got:?}, wanted {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_language_of_a_question_is_its_script_or_its_words() {
    assert_eq!(manual::language_of("لماذا لا يوجد صوت؟"), "ar");
    assert_eq!(manual::language_of("Warum habe ich keinen Ton?"), "de");
    assert_eq!(manual::language_of("Lautstärke"), "de");
    assert_eq!(manual::language_of("Why is there no sound?"), "en");
    assert_eq!(manual::language_of("bluetooth"), "en");
}

#[test]
fn what_a_model_is_told_names_the_section_and_its_plans() {
    let told = manual::for_model("Kann ich ein PDF drucken?").expect("a section");
    assert!(told.contains("[app-pdf]"), "{told}");
    assert!(
        told.contains("PDF-Leser"),
        "in the question's language: {told}"
    );
    assert!(told.contains("Drucken"), "{told}");
    assert!(told.contains("name it"), "{told}");
    for (question, id, plan) in [
        ("Wie koppele ich Bluetooth?", "bluetooth", "Ein/Aus-"),
        // so long that it is cut before its plan
        (
            "Wie richte ich eine Datensicherung ein?",
            "app-backup",
            "auf eine Netzfreigabe",
        ),
    ] {
        let told = manual::for_model(question).expect("a section");
        assert!(told.contains(&format!("[{id}]")), "{told}");
        assert_eq!(told.matches(plan).count(), 1, "with its plan: {told}");
        assert!(
            told.contains("\"Ziel:\" are planned, not built yet"),
            "a plan is said to be a plan: {told}"
        );
    }
    // a section id is answered in English; the model says it in the person's language
    let by_id = manual::for_model("fix-sound").expect("by id");
    assert!(by_id.contains("\"No sound\" [fix-sound]"), "{by_id}");
    // long sections are cut at a paragraph and say so
    let long = manual::for_model("shortcuts").expect("shortcuts");
    assert!(long.chars().count() < manual::MODEL_CHARS + 600, "{long}");
    // nothing that fits: nothing is made up
    assert_eq!(manual::for_model("xqzv wurble"), None);
}

#[test]
fn the_short_answer_is_the_first_paragraph_of_the_best_section() {
    let (title, short) = manual::short_answer("Warum habe ich keinen Ton?").unwrap();
    assert_eq!(title, "Kein Ton");
    assert!(
        short.starts_with("Öffne Einstellungen › Ton › „Problem lösen“"),
        "{short}"
    );
    let (title, _) = manual::short_answer("لماذا لا يوجد صوت؟").unwrap();
    assert_eq!(title, "لا يوجد صوت");
    let (title, _) = manual::short_answer("Why is there no sound?").unwrap();
    assert_eq!(title, "No sound");
    assert_eq!(manual::short_answer("tell me a story"), None);
}
