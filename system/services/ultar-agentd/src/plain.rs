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

/// `<id> <name>: <free> of <total> GB free`, by `; `.
fn storage(told: &str) -> Option<Text> {
    let place = |one: &str| {
        let (which, room) = one.rsplit_once(": ")?;
        let (_, name) = which.split_once(' ')?;
        let (free, total) = room.strip_suffix(" GB free")?.split_once(" of ")?;
        let (free, total): (u64, u64) = (free.parse().ok()?, total.parse().ok()?);
        Some(format!("{name}: {free} / {total} GB"))
    };
    let places: Option<Vec<String>> = told.split("; ").map(place).collect();
    Some(text("agent.tells.storage", vec![places?.join("\n")]))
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
        let told = "data Daten: 12 of 100 GB free; usb-1 STICK A: 3 of 8 GB free";
        let shown = "Daten: 12 / 100 GB\nSTICK A: 3 / 8 GB";
        assert_eq!(read("storage", told), expect("storage", &[shown]));
        let one = |told| read("devices", told);
        assert_eq!(one(""), expect("no_devices", &[]));
        assert_eq!(one("a = Phone (connected)"), expect("devices_here", &["Phone"]));
        assert_eq!(one("a = PC (1) (not connected)"), expect("devices_away", &["PC (1)"]));
        let both = "a = Phone (connected); b = PC (not connected); c = TV (connected)";
        assert_eq!(one(both), expect("devices", &["Phone, TV", "PC"]));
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
