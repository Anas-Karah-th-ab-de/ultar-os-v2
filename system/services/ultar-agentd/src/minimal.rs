//! The smallest help: fixed commands understood without any model. This is what a device
//! gets that cannot run a model and has no paired device that lends one – and what the
//! helper falls back to when a model fails.

use crate::msg;
use crate::tools::{Call, Limits, Toolbox};
use ultar_bus::Text;

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

fn number(text: &str) -> Option<u8> {
    let digits: String = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<u8>().ok().filter(|n| *n <= 100)
}

/// "stumm", "Mach den Ton aus", "turn on the sound", "أطفئ الصوت": the call. The sound and what
/// switches it are whole words in their place: a button that folds out, or a question about an
/// audio file, switches nothing.
fn sound(text: &str) -> Option<Call> {
    let mute = |on: &str| Some(Call::new("mute", &[("on", on)]));
    if has(text, &msg::UNMUTE) {
        return mute("false");
    }
    if has(text, &msg::MUTE) {
        return mute("true");
    }
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words
        .filter(|w| !w.is_empty() && !msg::POLITE.contains(w))
        .collect();
    if words.len() > 6 || !words.iter().any(|w| msg::SOUND.contains(w)) {
        return None;
    }
    let first = words.first().filter(|w| !w.is_ascii());
    let turned = words.get(1).filter(|w| ["on", "off"].contains(w));
    let said = |list: &[&str]| {
        let places = [words.last(), turned, first];
        places.iter().flatten().any(|w| list.contains(w))
    };
    match (said(&msg::SOUND_OFF), said(&msg::SOUND_ON)) {
        (true, _) => mute("true"),
        (false, true) => mute("false"),
        _ => None,
    }
}

/// Bluetooth or airplane mode, when the request names one: the call, or `None` inside
/// when on or off was not said.
fn radio(text: &str) -> Option<Option<Call>> {
    for (words, tool) in [
        (&msg::BLUETOOTH[..], "bluetooth"),
        (&msg::AIRPLANE[..], "airplane"),
    ] {
        if has(text, words) {
            let on = if has(text, &msg::OFF) {
                "false"
            } else if has(text, &msg::ON) {
                "true"
            } else {
                return Some(None);
            };
            return Some(Some(Call::new(tool, &[("on", on)])));
        }
    }
    None
}

/// What the helper is told to remember: the request begins with one of the words for it,
/// and what follows is kept as it was written. Looked for before anything else, so a note
/// that names Wi-Fi or the sound switches nothing.
fn remember(request: &str) -> Option<Call> {
    let request = request.trim();
    let rest = msg::REMEMBER.iter().find_map(|word| after(request, word))?;
    let rest = rest.trim_start_matches([' ', ':', ',', '،']).trim();
    (!rest.is_empty()).then(|| Call::new("remember", &[("text", rest)]))
}

/// Whether the request says outright what to keep ("Merk dir: …"): after the colon stands the
/// note, word for word, and no model has to find out what is meant.
pub fn outright(request: &str) -> bool {
    let request = request.trim();
    let rest = msg::REMEMBER.iter().find_map(|word| after(request, word));
    let note = rest.and_then(|rest| rest.trim_start().strip_prefix(':'));
    note.is_some_and(|note| !note.trim().is_empty())
}

/// Whether the request asks for the time or the day and nothing else: the clock answers, no model
/// has to be loaded for it. "Wie spät ist es in Tokio?" asks for more.
pub fn asks_the_time(request: &str) -> bool {
    let text = request.to_lowercase();
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|w| !w.is_empty() && !msg::BY_THE_WAY.contains(w));
    let asked = words.collect::<Vec<_>>().join(" ");
    msg::CLOCK.contains(&asked.as_str())
}

/// Whether something is to go to another device of the person although none is paired ("Schick
/// brief.docx an mein Handy"). How that is done is a question for the handbook.
pub fn nowhere_to_send(request: &str, limits: &Limits) -> bool {
    let text = request.to_lowercase();
    let mut words = text.split(|c: char| !c.is_alphanumeric());
    let asks_how = words.clone().find(|w| !w.is_empty()).is_some_and(|first| {
        let first = format!("{first} ");
        has(&first, &msg::HOW)
    });
    let sends = words.any(|word| msg::SEND.contains(&word)) && has(&text, &msg::MY_DEVICE);
    limits.missing.contains(&"send_file") && sends && !asks_how
}

/// The answer to a request no model has to think about, however good it is: the clock knows the
/// time, and without a paired device nothing goes to one.
pub fn at_once(request: &str, toolbox: &dyn Toolbox, limits: &Limits) -> Option<Text> {
    let now = toolbox.now().filter(|_| asks_the_time(request));
    let nowhere = nowhere_to_send(request, limits);
    let nowhere = nowhere.then(|| Text::key("agent.tells.no_devices"));
    now.map(|now| now.said()).or(nowhere)
}

/// What follows `word` when `request` begins with it (in any case) and the word ends
/// there: "remembering" does not begin with "remember".
fn after<'a>(request: &'a str, word: &str) -> Option<&'a str> {
    let cuts = request
        .char_indices()
        .map(|(i, _)| i)
        .chain([request.len()]);
    let mut near = cuts.take_while(|i| *i <= word.len() + 8);
    let at = near.find(|i| request[..*i].to_lowercase() == word)?;
    let rest = &request[at..];
    (!rest.starts_with(char::is_alphanumeric)).then_some(rest)
}

/// The one call a request means, or `None` when the smallest help does not understand it.
pub fn understand(request: &str) -> Option<Call> {
    if let Some(call) = remember(request) {
        return Some(call);
    }
    let text = format!(" {} ", request.to_lowercase());
    let text = text.as_str();
    if has(text, &msg::NOTES) {
        return Some(Call::new("recall", &[("about", "")]));
    }
    if has(text, &msg::TASKS) {
        return Some(Call::new("tasks", &[]));
    }
    if let Some(call) = sound(text) {
        return Some(call);
    }
    if let Some(found) = radio(text) {
        return found;
    }
    if has(text, &msg::SCREENSHOT) {
        return Some(Call::new("screenshot", &[]));
    }
    if has(text, &msg::LOCK) {
        return Some(Call::new("lock", &[]));
    }
    if has(text, &msg::WIFI) {
        // "Off" is looked for first: nobody loses the network by a misread word.
        let on = if has(text, &msg::OFF) {
            "false"
        } else if has(text, &msg::ON) {
            "true"
        } else {
            return None;
        };
        return Some(Call::new("wifi", &[("on", on)]));
    }
    if has(text, &msg::VOLUME) {
        let percent = number(text)?.to_string();
        return Some(Call::new("set_volume", &[("percent", &percent)]));
    }
    if has(text, &msg::CONTINUE) {
        return Some(Call::new("continue_on", &[("device", "")]));
    }
    let looks = [
        (&msg::DEVICES[..], "devices"),
        (&msg::BATTERY[..], "battery"),
        (&msg::STORAGE[..], "storage"),
    ];
    if let Some((_, tool)) = looks.iter().find(|(words, _)| has(text, words)) {
        return Some(Call::new(tool, &[]));
    }
    if has(text, &msg::OPEN) {
        let app = msg::APPS.iter().find(|(words, _)| has(text, words))?;
        return Some(Call::new("open_app", &[("app", app.1)]));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(request: &str) -> Option<(String, String)> {
        let call = understand(request)?;
        let first = call.args.values().next().cloned().unwrap_or_default();
        Some((call.tool, first))
    }

    #[test]
    fn fixed_commands_are_understood_in_three_languages() {
        let wanted = |tool: &str, arg: &str| Some((tool.to_owned(), arg.to_owned()));
        assert_eq!(
            call("افتح الإعدادات"),
            wanted("open_app", "org.ultar.settings")
        );
        assert_eq!(
            call("Open the browser"),
            wanted("open_app", "org.ultar.browser")
        );
        assert_eq!(call("Öffne Dateien"), wanted("open_app", "org.ultar.files"));
        assert_eq!(call("الصوت 40"), wanted("set_volume", "40"));
        assert_eq!(call("Lautstärke auf 15"), wanted("set_volume", "15"));
        assert_eq!(call("mute"), wanted("mute", "true"));
        assert_eq!(call("unmute please"), wanted("mute", "false"));
        for off in [
            "Mach den Ton aus.",
            "turn the sound off, please",
            "Ton aus",
            "أطفئ الصوت",
        ] {
            assert_eq!(call(off), wanted("mute", "true"), "{off}");
        }
        for on in [
            "Ton an",
            "Mach den Ton wieder an.",
            "Turn on the sound",
            "شغّل الصوت من فضلك",
        ] {
            assert_eq!(call(on), wanted("mute", "false"), "{on}");
        }
        assert_eq!(call("أطفئ الواي فاي"), wanted("wifi", "false"));
        assert_eq!(call("turn wifi on"), wanted("wifi", "true"));
        assert_eq!(call("أكمل على جهاز آخر"), wanted("continue_on", ""));
        assert_eq!(call("أجهزتي"), wanted("devices", ""));
        assert_eq!(call("كم البطارية؟"), wanted("battery", ""));
        assert_eq!(call("Wie voll ist der Speicher?"), wanted("storage", ""));
    }

    #[test]
    fn remembering_and_the_lists_are_understood_in_three_languages() {
        let wanted = |tool: &str, arg: &str| Some((tool.to_owned(), arg.to_owned()));
        // what follows the word is kept as written, capitals and all
        assert_eq!(
            call("Merk dir: Der Türcode ist 4711"),
            wanted("remember", "Der Türcode ist 4711")
        );
        assert_eq!(
            call("remember that Mona's birthday is in May"),
            wanted("remember", "Mona's birthday is in May")
        );
        assert_eq!(
            call("تذكّر أن موعد الطبيب يوم الأحد"),
            wanted("remember", "موعد الطبيب يوم الأحد")
        );
        // a note that names a switch switches nothing
        assert_eq!(
            call("merke dir, WLAN aus und stumm bei Oma"),
            wanted("remember", "WLAN aus und stumm bei Oma")
        );
        assert_eq!(call("what do you remember?"), wanted("recall", ""));
        assert_eq!(call("ملاحظاتي"), wanted("recall", ""));
        assert_eq!(call("Zeig meine Notizen"), wanted("recall", ""));
        assert_eq!(call("my tasks"), wanted("tasks", ""));
        assert_eq!(call("مهامي"), wanted("tasks", ""));
        assert_eq!(call("Was sind meine Aufgaben?"), wanted("tasks", ""));
        // nothing to remember, or the word is only the start of another one
        assert_eq!(call("remember"), None);
        assert_eq!(call("remembering is hard"), None);
        assert_eq!(call("do you remember the wifi?"), None);
    }

    /// "I have no access to the current time" (test device, 26.12.2026): the clock has.
    #[test]
    fn the_time_and_the_day_are_asked_for_in_three_languages() {
        for request in [
            "Wie spät ist es?",
            "wie viel Uhr ist es gerade",
            "Welcher Tag ist heute?",
            "Der Wievielte ist heute?",
            "Weißt du, wie spät es ist?",
            "What time is it?",
            "What's the time, please?",
            "What is today's date?",
            "what day is it today",
            "كم الساعة؟",
            "كم الساعة الآن من فضلك؟",
            "ما هو تاريخ اليوم؟",
            "أي يوم اليوم؟",
        ] {
            assert!(asks_the_time(request), "{request}");
        }
        for request in [
            "",
            "Wie spät ist es in Tokio?",
            "Wann ist heute mein Termin?",
            "Stell die Uhrzeit um",
            "What time is it in Cairo?",
            "What day is my birthday?",
            "كم الساعة في برلين؟",
            "كم المسافة اليوم؟",
        ] {
            assert!(!asks_the_time(request), "{request}");
        }
    }

    /// Without a paired device a small model opened the letter instead and did not say why
    /// (test VM, 25.12.2026).
    #[test]
    fn what_goes_to_an_own_device_needs_one() {
        let none = Limits {
            missing: vec!["send_file"],
            ..Limits::default()
        };
        for request in [
            "Schick brief.docx an mein Handy.",
            "Kannst du brief.docx an mein Tablet schicken?",
            "Please send brief.docx to my phone",
            "أرسل brief.docx إلى هاتفي",
        ] {
            assert!(nowhere_to_send(request, &none), "{request}");
            assert!(!nowhere_to_send(request, &Limits::default()), "{request}");
        }
        for other in [
            "Wie schicke ich eine Datei an mein Handy?",
            "How do I send a file to my phone?",
            "كيف أرسل ملفًا إلى هاتفي؟",
            "Schick brief.docx an Mona.",
            "Mein Handy ist leer",
        ] {
            assert!(!nowhere_to_send(other, &none), "{other}");
        }
    }

    #[test]
    fn what_is_not_a_fixed_command_is_not_guessed() {
        assert_eq!(call("write a poem"), None);
        assert_eq!(call("volume 300"), None, "out of range");
        for other in [
            "Ist der Ton an der Tür aus einem Film?",
            "Is there an audio file?",
            "Klapp den Button aus",
            "Gib mir ein Ton-Signal",
        ] {
            assert_eq!(call(other), None, "{other}");
        }
        assert_eq!(call("wifi"), None, "on or off was not said");
        assert_eq!(call("open the pod bay doors"), None, "no such app");
        assert_eq!(
            call("switch off"),
            None,
            "the smallest help never powers off"
        );
    }
}
