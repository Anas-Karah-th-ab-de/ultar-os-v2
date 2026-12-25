//! What the fixed commands tell the person when no model puts it into words: the tools speak
//! to a model, in English; the person reads the same facts in the language of the interface
//! (keys `agent.tells.*`, rendered by whoever shows the answer). A telling in another shape than
//! expected stays as it is.

use crate::memory::{NOTES_HEAD, TASKS_HEAD};
use ultar_bus::{Text, TextArg};

fn text(key: &str, args: Vec<String>) -> Text {
    let args = args.into_iter().map(TextArg::Verbatim);
    args.fold(Text::key(key), Text::with)
}

/// What `tool` told, for the person; `None`: not one of these tools, or told differently.
pub fn said(tool: &str, told: &str) -> Option<Text> {
    match tool {
        "battery" => battery(told),
        "storage" => storage(told),
        "devices" => devices(told),
        "recall" => lines(told, NOTES_HEAD, "agent.tells.notes"),
        "tasks" => lines(told, TASKS_HEAD, "agent.tells.tasks"),
        _ => None,
    }
}

fn battery(told: &str) -> Option<Text> {
    let Some((percent, charging)) = told.split_once(" percent, charging ") else {
        return told.ends_with("no battery").then(|| Text::key("agent.tells.no_battery"));
    };
    let percent: u8 = percent.parse().ok()?;
    let key = match charging {
        "true" => "agent.tells.battery_charging",
        _ => "agent.tells.battery",
    };
    Some(text(key, vec![percent.to_string()]))
}

/// How the device's own storage begins in what `storage` tells the model.
const OWN: &str = "this device: ";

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
        Some(vec![free.to_string(), total.to_string()])
    };
    let (mut own, mut drives) = (None, Vec::new());
    for place in told.split("; ") {
        if let Some(text) = place.strip_prefix(OWN) {
            own = Some(room(text)?);
            continue;
        }
        let (which, text) = place.strip_prefix("drive ")?.rsplit_once(": ")?;
        let which = which.split(", its files: ").next()?;
        let (_, name) = which.split_once(' ')?;
        drives.push(format!("{name}: {} / {} GB", room(text)?[0], room(text)?[1]));
    }
    let drives = drives.join("\n");
    Some(match (own, drives.is_empty()) {
        (Some(own), true) => text("agent.tells.storage_own", own),
        (Some(mut own), false) => {
            own.push(drives);
            text("agent.tells.storage_all", own)
        }
        (None, false) => text("agent.tells.storage", vec![drives]),
        (None, true) => return None,
    })
}

/// `<id> = <name> (connected)`, by `; `.
fn devices(told: &str) -> Option<Text> {
    if told.is_empty() {
        return Some(Text::key("agent.tells.no_devices"));
    }
    let (mut here, mut away) = (Vec::new(), Vec::new());
    for one in told.split("; ") {
        let (_, device) = one.split_once(" = ")?;
        let (name, how) = device.rsplit_once(" (")?;
        match how {
            "connected)" => here.push(name),
            "not connected)" => away.push(name),
            _ => return None,
        }
    }
    let (key, args) = match (here.is_empty(), away.is_empty()) {
        (false, true) => ("agent.tells.devices_here", vec![here]),
        (true, _) => ("agent.tells.devices_away", vec![away]),
        _ => ("agent.tells.devices", vec![here, away]),
    };
    let args = args.iter().map(|names| names.join(", ")).collect();
    Some(text(key, args))
}

/// A heading for the model and a line for each note or task; without the heading there is none.
fn lines(told: &str, head: &str, key: &str) -> Option<Text> {
    let Some(list) = told.strip_prefix(head) else {
        return Some(Text::key(&format!("{key}_none")));
    };
    Some(text(key, vec![list.trim().to_owned()]))
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn the_person_reads_the_facts_without_the_words_for_the_model() {
        let one = |told| read("battery", told);
        assert_eq!(one("80 percent, charging false"), expect("battery", &["80"]));
        assert_eq!(one("5 percent, charging true"), expect("battery_charging", &["5"]));
        assert_eq!(one("this device has no battery"), expect("no_battery", &[]));
        let one = |told| read("devices", told);
        assert_eq!(one(""), expect("no_devices", &[]));
        assert_eq!(one("a = Phone (connected)"), expect("devices_here", &["Phone"]));
        assert_eq!(one("a = PC (1) (not connected)"), expect("devices_away", &["PC (1)"]));
        let both = "a = Phone (connected); b = PC (not connected); c = TV (connected)";
        assert_eq!(one(both), expect("devices", &["Phone, TV", "PC"]));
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
        let stick = place("sdb1", "MEIN: STICK", "files://removable/MEIN%3A%20STICK/", (3, 8));
        let card = place("mmc1", "KARTE", "", (1, 2));
        let told = storage_told(std::slice::from_ref(&own));
        assert_eq!(told, "this device: 851 of 936 GB free");
        assert_eq!(read("storage", &told), expect("storage_own", &["851", "936"]));
        let told = storage_told(&[own, stick, card]);
        assert!(told.contains("sdb1") && told.contains("files://removable/MEIN%3A%20STICK/"));
        let shown = "MEIN: STICK: 3 / 8 GB\nKARTE: 1 / 2 GB";
        assert_eq!(read("storage", &told), expect("storage_all", &["851", "936", shown]));
        assert_eq!(said("storage", ""), None);
    }

    #[test]
    fn notes_and_tasks_come_without_the_heading_for_the_model() {
        let dir = std::env::temp_dir().join(format!("ultar-plain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let book = Book::open(&dir);
        assert_eq!(read("recall", &book.recall("")), expect("notes_none", &[]));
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
        assert_eq!(said("list_apps", "a, b"), None);
    }
}
