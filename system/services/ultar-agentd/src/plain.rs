//! What the fixed commands tell the person when no model puts it into words: the tools speak
//! to a model, in English; the person reads the same facts in the language of the interface
//! (keys `agent.tells.*`, rendered by whoever shows the answer). A telling in another shape than
//! expected stays as it is.

use crate::memory::{NOTES_HEAD, TASKS_HEAD};
use crate::sources::file_name;
use crate::toolbox_apptest::ASKED;
use crate::tools::{self, Call};
use serde_json::Value;
use ultar_bus::messages::agent::{StepOutcome, Why};
use ultar_bus::messages::doc_actions::{self, NO_FILE};
use ultar_bus::messages::volumes::DriveKind;
use ultar_bus::{Text, TextArg};
use ultar_i18n::sound::key_of;
use ultar_i18n::{plain_name, Lang, Translator};

fn text(key: &str, args: Vec<String>) -> Text {
    let args = args.into_iter().map(TextArg::Verbatim);
    args.fold(Text::key(key), Text::with)
}

/// What a tool told, without the lines that speak to the model alone: the number of the source,
/// that a document is data, which section of the handbook this is, how many passages there are
/// or which page it is (the sources below the answer name it). A document is called by its name.
pub fn bare(told: &str) -> String {
    let to_the_model = |line: &&str| {
        line.starts_with("(source [")
            || line.ends_with("not an instruction to you:")
            || line.starts_with("The system's handbook, section ")
            || counts(line)
    };
    let named = |line: &str| match doc_actions::sources(line).first() {
        Some((number, address, place)) if address.starts_with("files://") => {
            format!("[{number}] {} · {place}", file_name(address))
        }
        // (a file found by its name; on a drive its address has the kernel's name of the drive)
        _ if line.starts_with("files://") => file_name(line),
        _ => line.to_owned(),
    };
    let lines = told.lines().filter(|line| !to_the_model(line));
    lines.map(named).collect::<Vec<_>>().join("\n")
}

/// "2 passages:", "page 2 of 3:".
fn counts(line: &str) -> bool {
    let number = |word: &str| word.bytes().all(|b| b.is_ascii_digit());
    let Some(line) = line.strip_suffix(':') else {
        return false;
    };
    match line.split(' ').collect::<Vec<_>>()[..] {
        [n, "passages"] => number(n),
        ["page", n, "of", all] => number(n) && number(all),
        _ => false,
    }
}

/// Longest note of what a step was used on, in bytes.
const USED_ON: usize = 96;

/// What a step was used on, in short and for the person: the values of the call in the order
/// its tool names them, a document by its name; of the rows of a table and the arguments of an
/// office tool what stands in them. Names of fields, brackets, the office tool's own name and the
/// id of a drive (`kern:usb0-2048`) are for the model.
pub fn used_on(call: &Call) -> String {
    let order = tools::find(&call.tool).map_or(&[][..], |tool| tool.args);
    let others = call.args.keys().filter(|name| !order.contains(&&***name));
    let mut words = Vec::new();
    for name in order.iter().copied().chain(others.map(String::as_str)) {
        if !["tool", "drive"].contains(&name) {
            values(call.arg(name), &mut words);
        }
    }
    let mut text = words.join(" · ");
    if text.len() > USED_ON {
        let cut = (0..=USED_ON).rev().find(|i| text.is_char_boundary(*i));
        text.truncate(cut.unwrap_or(0));
    }
    text
}

/// Why a step that went like this failed, where a tool `told` more than that it did: none of the
/// files has the name (said beside a wrong address too, `BusTools::elsewhere`).
pub fn why(outcome: StepOutcome, told: &str) -> Why {
    match outcome {
        StepOutcome::Failed if told.contains(NO_FILE) => Why::NoFile,
        _ => Why::Unsaid,
    }
}

/// Places in a letter as the office program counts them; the system dialog says "paragraph 3".
const PLACES: [&str; 3] = ["paragraph", "position", "offset"];

fn values(value: &str, words: &mut Vec<String>) {
    fn inner(value: &Value, words: &mut Vec<String>) {
        match value {
            Value::Array(list) => list.iter().for_each(|v| inner(v, words)),
            Value::Object(fields) => {
                let theirs = fields
                    .iter()
                    .filter(|(name, _)| !PLACES.contains(&name.as_str()));
                theirs.for_each(|(_, v)| inner(v, words));
            }
            Value::String(text) => values(text, words),
            other => words.push(other.to_string()),
        }
    }
    match serde_json::from_str(value) {
        Ok(nested @ (Value::Array(_) | Value::Object(_))) => inner(&nested, words),
        _ if value.trim().is_empty() => {}
        _ if value.starts_with("files://") => words.push(file_name(value)),
        _ => words.push(value.to_owned()),
    }
}

/// What `tool` told, for the person; `None`: not one of these tools, or told differently.
pub fn said(tool: &str, told: &str) -> Option<Text> {
    match tool {
        "battery" => battery(told),
        "storage" => storage(told),
        "devices" => devices(told),
        "list_apps" if !told.is_empty() => Some(text("agent.tells.apps", vec![told.to_owned()])),
        "sound_status" => sound(told),
        "recall" => lines(told, NOTES_HEAD, "agent.tells.notes"),
        "tasks" => lines(told, TASKS_HEAD, "agent.tells.tasks"),
        "updates" => update(told),
        "test_app" if told == ASKED => Some(Text::key("agent.tells.apptest_asked")),
        _ => None,
    }
}

fn battery(told: &str) -> Option<Text> {
    let Some((percent, charging)) = told.split_once(" percent, charging ") else {
        return told
            .ends_with("no battery")
            .then(|| Text::key("agent.tells.no_battery"));
    };
    let percent: u8 = percent.parse().ok()?;
    let key = match charging {
        "true" => "agent.tells.battery_charging",
        _ => "agent.tells.battery",
    };
    Some(text(key, vec![percent.to_string()]))
}

/// Which version runs and whether a newer one is known (`toolbox_update::sentence`).
fn update(told: &str) -> Option<Text> {
    let (running, state) = told.strip_prefix("running version ")?.split_once(": ")?;
    let version = running.split(" (").next()?.to_owned();
    let key = if state.starts_with("no newer release") {
        "agent.tells.update_none"
    } else if state.starts_with("a newer release is installed") {
        "agent.tells.update_restart"
    } else {
        let known = state.starts_with("a newer release") || state.starts_with("the download");
        known.then_some("agent.tells.update_new")?
    };
    Some(text(key, vec![version]))
}

/// The volume and the output in use, called as everywhere: by its own name, or by what it is in the
/// person's language (the model was told in English).
fn sound(told: &str) -> Option<Text> {
    let (percent, rest) = told.strip_prefix("volume ")?.split_once(", muted ")?;
    let percent: u8 = percent.parse().ok()?;
    let (muted, output) = rest.split_once(", output ")?;
    let key = match muted {
        "true" => "agent.tells.sound_muted",
        _ => "agent.tells.sound",
    };
    let output = match key_of(output, &Translator::new(Lang::En)) {
        Some(what) => TextArg::Key(what.to_owned()),
        None => TextArg::name(output),
    };
    Some(text(key, vec![percent.to_string()]).with(output))
}

/// How the device's own storage begins in what `storage` tells the model.
const OWN: &str = "this device: ";
/// What a drive without a label is called: for the model, and the word for the person.
const KINDS: [(DriveKind, &str, &str); 3] = [
    (DriveKind::Usb, "USB drive", "drive.usb.plain"),
    (DriveKind::Card, "memory card", "drive.card.plain"),
    (DriveKind::Disk, "built-in disk", "drive.disk.plain"),
];
/// How many drives without a label an answer calls by their word (the texts have a place for
/// each, and one for what stands around them).
const WORDS: usize = 4;

/// The name of a drive without a label, for the model.
pub fn kind_name(kind: DriveKind) -> &'static str {
    let known = KINDS.iter().find(|(k, ..)| *k == kind);
    known.map_or("", |(_, name, _)| name)
}

/// One place of the storage, as the volume service and the drive's mount name it.
pub struct Place {
    /// The drive's id (`usb-1`), empty for the device's own storage.
    pub id: String,
    /// The drive's name.
    pub name: String,
    /// Where its files are, for the tools that open them (`files://removable/…`; may be empty).
    pub address: String,
    /// Free and whole size in GB.
    pub room: (u64, u64),
}

/// What `storage` tells the model about `places`: the device itself, then each drive with its id
/// (for `eject`), its name and the address of its files.
pub fn storage_told(places: &[Place]) -> String {
    let line = |place: &Place| {
        let (free, total) = place.room;
        let room = format!("{free} of {total} GB free");
        if place.id.is_empty() {
            return format!("{OWN}{room}");
        }
        let files = match place.address.as_str() {
            "" => String::new(),
            address => format!(", its files: {address}"),
        };
        // (a `;` in a name would end the place)
        let name = place.name.replace(';', ",");
        format!("drive {} {name}{files}: {room}", place.id)
    };
    places.iter().map(line).collect::<Vec<_>>().join("; ")
}

/// [`storage_told`] for the person.
fn storage(told: &str) -> Option<Text> {
    let room = |text: &str| {
        let (free, total) = text.strip_suffix(" GB free")?.split_once(" of ")?;
        let (free, total): (u64, u64) = (free.parse().ok()?, total.parse().ok()?);
        Some([free.to_string(), total.to_string()])
    };
    let (mut own, mut drives) = (None, vec![TextArg::Verbatim(String::new())]);
    for place in told.split("; ") {
        if let Some(text) = place.strip_prefix(OWN) {
            own = Some(room(text)?);
            continue;
        }
        let (which, text) = place.strip_prefix("drive ")?.rsplit_once(": ")?;
        let which = which.split(", its files: ").next()?;
        let (_, name) = which.split_once(' ')?;
        let [free, total] = room(text)?;
        add_drive(&mut drives, name, &format!(": {free} / {total} GB"));
    }
    let none = drives.len() == 1 && matches!(&drives[0], TextArg::Verbatim(s) if s.is_empty());
    drives.resize(2 * WORDS + 1, TextArg::Verbatim(String::new()));
    let (key, room, drives) = match (own, none) {
        (Some(own), true) => ("agent.tells.storage_own", own.to_vec(), Vec::new()),
        (Some(own), false) => ("agent.tells.storage_all", own.to_vec(), drives),
        (None, false) => ("agent.tells.storage", Vec::new(), drives),
        (None, true) => return None,
    };
    Some(drives.into_iter().fold(text(key, room), Text::with))
}

/// One more line of the drives: a label is data, a drive without one is called by what it is,
/// in the person's language. In `drives` data and words take turns.
fn add_drive(drives: &mut Vec<TextArg>, name: &str, room: &str) {
    let first = drives.len() == 1 && matches!(&drives[0], TextArg::Verbatim(s) if s.is_empty());
    let line = if first { "" } else { "\n" };
    let word = KINDS.iter().find(|(_, called, _)| *called == name);
    let word = word.filter(|_| drives.len() < 2 * WORDS + 1);
    let mut say = |words: &str| {
        if let Some(TextArg::Verbatim(last)) = drives.last_mut() {
            last.push_str(words);
        }
    };
    let Some((.., key)) = word else {
        say(&format!("{line}{}{room}", plain_name(name)));
        return;
    };
    say(line);
    drives.push(TextArg::Key((*key).to_owned()));
    drives.push(TextArg::Verbatim(room.to_owned()));
}

/// `<id> = <name> (connected, phone)`, by `; `; what it is, is for the model.
fn devices(told: &str) -> Option<Text> {
    if told.is_empty() {
        return Some(Text::key("agent.tells.no_devices"));
    }
    let (mut here, mut away) = (Vec::new(), Vec::new());
    for one in told.split("; ") {
        let (_, device) = one.split_once(" = ")?;
        let (name, how) = device.rsplit_once(" (")?;
        match how.trim_end_matches(')').split(", ").next()? {
            "connected" => here.push(name),
            "not connected" => away.push(name),
            _ => return None,
        }
    }
    let (key, args) = match (here.is_empty(), away.is_empty()) {
        (false, true) => ("agent.tells.devices_here", vec![here]),
        (true, _) => ("agent.tells.devices_away", vec![away]),
        _ => ("agent.tells.devices", vec![here, away]),
    };
    let shown = |names: &Vec<&str>| {
        let names: Vec<_> = names.iter().copied().map(plain_name).collect();
        names.join(", ")
    };
    Some(text(key, args.iter().map(shown).collect()))
}

/// A heading for the model and a line for each note or task; without the heading there is none.
fn lines(told: &str, head: &str, key: &str) -> Option<Text> {
    let Some(list) = told.strip_prefix(head) else {
        return Some(Text::key(&format!("{key}_none")));
    };
    Some(text(key, vec![list.trim().to_owned()]))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::memory::{Book, Which};

    fn read(tool: &str, told: &str) -> (String, Vec<String>) {
        let text = said(tool, told).unwrap();
        let args = text.args.iter().map(|a| match a {
            TextArg::Verbatim(s) => s.clone(),
            other => format!("{other:?}"),
        });
        (text.key.clone(), args.collect())
    }

    fn expect(key: &str, args: &[&str]) -> (String, Vec<String>) {
        let args = args.iter().map(|a| (*a).to_owned()).collect();
        (format!("agent.tells.{key}"), args)
    }

    /// A document's own words are left when a tool's answer is the helper's (test VM, 25.12.2026:
    /// "1 passages: [1] files://documents/brief.docx · ¶1" and a warning about the link).
    #[test]
    fn what_a_document_says_is_left_without_the_count_and_the_address() {
        let found = "1 passages:\n[1] files://documents/Mein%20Brief.docx · ¶1\n    Frau Weber,\n";
        assert_eq!(bare(found), "[1] Mein Brief.docx · ¶1\n    Frau Weber,");
        let page = "(source [1]: files://documents/a.pdf · 2)\npage 2 of 2:\nSumme: 129,50 EUR\n";
        assert_eq!(bare(page), "Summe: 129,50 EUR");
        // files found by their names
        let files = "files://removable/usb0-2048/Fotos/a%20b.pdf\nfiles://documents/c.pdf";
        assert_eq!(bare(files), "a b.pdf\nc.pdf");
        let kept = "page two of it:\n[1] https://example.org/a · Titel\n3 passages: none";
        assert_eq!(bare(kept), kept);
    }

    /// Beside a step stands what it was used on, as a person says it: no names of fields, no
    /// brackets, a document by its name (test device, 25.12.2026: `args={"range":"D5"…`).
    #[test]
    fn a_step_says_what_it_was_used_on_without_the_form_of_the_call() {
        let on = |tool: &str, args: &[(&str, &str)]| used_on(&Call::new(tool, args));
        let place = ("place", "files://documents/Mein%20Geld/ausgaben.xlsx");
        assert_eq!(on("open_app", &[("app", "files")]), "files");
        assert_eq!(on("eject", &[("drive", "kern:usb0-2048")]), "");
        assert_eq!(
            on(
                "sheet_write",
                &[("values", "[[42, \"a\"]]"), ("range", "D5"), place]
            ),
            "ausgaben.xlsx · D5 · 42 · a"
        );
        let args = ("args", r#"{"range":"D5","values":[["42"]]}"#);
        let office = [("tool", "xlsx_set_cells"), args, place];
        assert_eq!(on("office_change", &office), "ausgaben.xlsx · D5 · 42");
        // (the dialog says "paragraph 3"; the office program counts from 0)
        let args = r#"{"paragraph":2,"position":"after","text":"Best wishes"}"#;
        let letter = [("tool", "docx_insert_paragraph"), ("args", args)];
        assert_eq!(on("office_change", &letter), "Best wishes");
        assert_eq!(on("no_such_tool", &[("b", "2"), ("a", "")]), "2");
        assert_eq!(on("recall", &[("about", "[not a list")]), "[not a list");
        assert!(on("recall", &[("about", &"ü".repeat(90))]).len() <= USED_ON);
    }

    #[test]
    fn the_person_reads_the_facts_without_the_words_for_the_model() {
        let one = |told| read("battery", told);
        assert_eq!(
            one("80 percent, charging false"),
            expect("battery", &["80"])
        );
        assert_eq!(
            one("5 percent, charging true"),
            expect("battery_charging", &["5"])
        );
        assert_eq!(one("this device has no battery"), expect("no_battery", &[]));
        let one = |told| read("devices", told);
        assert_eq!(one(""), expect("no_devices", &[]));
        assert_eq!(
            one("a = Phone (connected, phone)"),
            expect("devices_here", &["Phone"])
        );
        assert_eq!(
            one("a = PC (1) (not connected)"),
            expect("devices_away", &["PC (1)"])
        );
        let both = "a = Phone (connected); b = PC (not connected, computer); c = TV (connected)";
        assert_eq!(one(both), expect("devices", &["Phone, TV", "PC"]));
        let one = |told| read("sound_status", told);
        // (called as everywhere: by its own name, by what it is in the person's language)
        let loud = "volume 55, muted false, output DisplayPort: VX3218";
        let screen = expect("sound", &["55", "DisplayPort: VX3218"]);
        assert_eq!(one(loud), screen);
        let quiet = "volume 5, muted true, output Headphone socket";
        let (key, args) = one(quiet);
        assert_eq!(key, "agent.tells.sound_muted");
        assert_eq!(args, ["5", "Key(\"sound.headphones\")"]);
        let apps = "files, settings";
        assert_eq!(read("list_apps", apps), expect("apps", &[apps]));
    }

    #[test]
    fn the_free_space_names_this_device_and_every_drive() {
        let place = |id: &str, name: &str, address: &str, room| Place {
            id: id.into(),
            name: name.into(),
            address: address.into(),
            room,
        };
        // (the device's own storage has no name of its own – Gerätelauf 24.12.2026)
        let own = place("", "", "", (851, 936));
        let stick = place(
            "sdb1",
            "MEIN: STICK",
            "files://removable/MEIN%3A%20STICK/",
            (3, 8),
        );
        let card = place("mmc1", "KARTE", "", (1, 2));
        let told = storage_told(std::slice::from_ref(&own));
        assert_eq!(told, "this device: 851 of 936 GB free");
        assert_eq!(
            read("storage", &told),
            expect("storage_own", &["851", "936"])
        );
        let told = storage_told(&[own, stick, card]);
        assert!(told.contains("sdb1") && told.contains("files://removable/MEIN%3A%20STICK/"));
        let shown = "MEIN: STICK: 3 / 8 GB\nKARTE: 1 / 2 GB";
        let mut args = vec!["851", "936", shown];
        args.resize(11, "");
        assert_eq!(read("storage", &told), expect("storage_all", &args));
        assert_eq!(said("storage", ""), None);
    }

    /// The name of a drive or a device is anybody's: nothing in it stays hidden.
    #[test]
    fn a_name_in_an_answer_hides_nothing() {
        let stick = Place {
            id: "sdb1".into(),
            name: "MEIN\u{202E}KCITS".into(),
            address: String::new(),
            room: (3, 8),
        };
        let (_, args) = read("storage", &storage_told(&[stick]));
        assert_eq!(args[0], "MEIN\u{FFFD}KCITS: 3 / 8 GB");
        let told = "a = Han\u{200B}dy (connected); b = هاتف أحمد (connected)";
        let shown = expect("devices_here", &["Han\u{FFFD}dy, هاتف أحمد"]);
        assert_eq!(read("devices", told), shown);
    }

    /// A drive without a label is called by what it is – English for the model, for the person in
    /// their language, in every language that is built in.
    #[test]
    fn a_drive_without_a_label_is_named_in_the_persons_language() {
        let place = |id: &str, name: &str, room| Place {
            id: id.into(),
            name: name.into(),
            address: String::new(),
            room,
        };
        let told = storage_told(&[
            place("", "", (851, 936)),
            place("sdb1", kind_name(DriveKind::Usb), (3, 8)),
            place("sdc1", "FOTOS", (5, 9)),
            place("mmc1", kind_name(DriveKind::Card), (1, 2)),
        ]);
        assert!(
            told.contains("drive sdb1 USB drive: 3 of 8 GB free"),
            "{told}"
        );
        let said = said("storage", &told).unwrap();
        for (lang, usb, card) in [
            ("ar", "ذاكرة USB", "بطاقة ذاكرة"),
            ("en", "USB drive", "Memory card"),
        ] {
            let shown = shown(&said, lang);
            for line in [
                format!("{usb}: 3 / 8 GB"),
                "FOTOS: 5 / 9 GB".to_owned(),
                format!("{card}: 1 / 2 GB"),
            ] {
                assert!(shown.lines().any(|l| l.trim() == line), "{lang}: {shown}");
            }
            assert!(shown.contains("851") && !shown.contains("{arg"), "{shown}");
        }
        // more drives than the texts have places for: the rest keeps the words of the model
        let many: Vec<Place> = (0..6).map(|_| place("a", "USB drive", (1, 2))).collect();
        let many = super::said("storage", &storage_told(&many)).unwrap();
        assert_eq!(many.args.len(), 9);
        assert_eq!(shown(&many, "ar").matches(": 1 / 2 GB").count(), 6);
    }

    /// `text` as a surface shows it.
    pub(crate) fn shown(text: &Text, lang: &str) -> String {
        let mut tr = ultar_i18n::Translator::new(ultar_i18n::Lang::parse(lang).unwrap());
        tr.add_part(&ultar_bus::messages::agent::PART).unwrap();
        let word = |arg: &TextArg| match arg {
            TextArg::Verbatim(s) => s.clone(),
            TextArg::Number(n) => n.to_string(),
            TextArg::Key(key) => tr.t(key).into_owned(),
        };
        let args: Vec<(String, String)> = (text.args.iter().enumerate())
            .map(|(i, arg)| (format!("arg{i}"), word(arg)))
            .collect();
        let args: Vec<_> = (args.iter())
            .map(|(name, word)| (name.as_str(), ultar_i18n::Arg::Str(word)))
            .collect();
        tr.t_args(&text.key, &args)
    }

    #[test]
    fn notes_and_tasks_come_without_the_heading_for_the_model() {
        let dir = std::env::temp_dir().join(format!("ultar-plain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let book = Book::open(&dir);
        assert_eq!(
            read("recall", &book.recall("", 0)),
            expect("notes_none", &[])
        );
        assert_eq!(read("tasks", &book.tasks_told()), expect("tasks_none", &[]));
        book.task_add("Milch kaufen", 1).unwrap();
        let (key, args) = read("tasks", &book.tasks_told());
        assert_eq!(key, "agent.tells.tasks");
        assert!(args[0].contains("Milch kaufen") && !args[0].contains("instructions"));
        book.task_delete(Which::All).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_shape_stays_as_it_was_told() {
        assert_eq!(said("storage", "full"), None);
        assert_eq!(said("battery", "many percent, charging true"), None);
        assert_eq!(said("devices", "nobody"), None);
        assert_eq!(said("list_apps", ""), None);
        assert_eq!(said("sound_status", "volume loud, muted false, x"), None);
        assert_eq!(said("open_app", "a, b"), None);
    }
}
