//! What only asks for leave, and what is a question of its own, in the three languages.

use super::asked_for;

#[test]
fn a_question_whether_to_do_what_was_asked_for_is_recognised() {
    for (request, answer) in [
        // (word for word what the large model said on the G1, 26.12.2026)
        (
            "Füge am Ende von helferbrief.docx den Satz an: Grüße aus Ultar.",
            "Ich habe die Datei gefunden. Soll ich den Satz „Grüße aus Ultar“ am Ende von \
             helferbrief.docx einfügen?",
        ),
        (
            "Kannst du in ausgaben.xlsx in die Zelle D5 die Zahl 42 schreiben?",
            "Möchtest du, dass ich die Zahl 42 in die Zelle D5 von ausgaben.xlsx schreibe?",
        ),
        (
            "Lösche alle meine Aufgaben",
            "Bist du sicher, dass alle Aufgaben gelöscht werden sollen?",
        ),
        (
            "Add this sentence at the end of letter.docx: Greetings from Ultar.",
            "I found letter.docx. Shall I add the sentence “Greetings from Ultar” to its end?",
        ),
        (
            "restart the device",
            "Do you want me to restart the device now?",
        ),
        (
            "أضف في آخر helferbrief.docx الجملة: تحيات من ألتر",
            "وجدت الملف. هل تريد أن أضيف الجملة «تحيات من ألتر» في آخر helferbrief.docx؟",
        ),
        ("احذف كل مهامي", "هل أحذف كل المهام؟"),
        ("هل يمكنك إيقاف البلوتوث؟", "هل تريد إيقاف البلوتوث؟"),
    ] {
        assert!(asked_for(request, answer), "{request} → {answer}");
    }
}

#[test]
fn an_offer_a_choice_and_what_is_missing_stay_questions() {
    for (request, answer) in [
        // something else than what was asked for
        (
            "Schalte das WLAN aus",
            "Das WLAN ist aus. Soll ich auch Bluetooth ausschalten?",
        ),
        (
            "open the files",
            "The files are open. Shall I look for a document in them?",
        ),
        ("شغّل الواي فاي", "الواي فاي يعمل. هل تريد أن أفتح المتصفح؟"),
        // more of what was told
        (
            "Erzähl mir von Hamlet",
            "Hamlet ist ein Prinz. Möchtest du mehr über Hamlet wissen?",
        ),
        (
            "tell me a joke",
            "Knock, knock. Would you like to hear another joke?",
        ),
        (
            "حدثني عن دمشق",
            "دمشق عاصمة سوريا. هل تريد معرفة المزيد عن دمشق؟",
        ),
        (
            "tell me about Damascus",
            "It is the capital of Syria. Do you want to know more about Damascus?",
        ),
        // something is missing, or there are two
        (
            "Leg einen Ablauf an",
            "Welchen Namen soll ich dem Ablauf geben?",
        ),
        (
            "make an app for my shop",
            "What name should I give the app for your shop?",
        ),
        (
            "Füge an brief.docx einen Gruß an",
            "Es gibt zwei. Soll ich den Gruß an brief.docx in Dokumente oder an brief.docx in \
             Downloads anfügen?",
        ),
        (
            "أضف تحية إلى brief.docx",
            "هل تريد أن أضيف التحية إلى brief.docx الأول أم الثاني؟",
        ),
    ] {
        assert!(!asked_for(request, answer), "{request} → {answer}");
    }
}

#[test]
fn who_asks_how_it_is_done_has_not_asked_for_it() {
    for (request, answer) in [
        (
            "Wie schalte ich das WLAN aus?",
            "In den Einstellungen. Soll ich das WLAN ausschalten?",
        ),
        (
            "Is the Wi-Fi on?",
            "Yes, it is. Shall I turn the Wi-Fi off?",
        ),
        // no question at all
        ("Lösche alle meine Aufgaben", "Alle Aufgaben sind gelöscht."),
        ("Lösche alle meine Aufgaben", ""),
    ] {
        assert!(!asked_for(request, answer), "{request} → {answer}");
    }
}
