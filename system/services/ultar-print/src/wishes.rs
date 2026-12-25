//! What the person set for printing (`printers.*`), read whenever a print dialog opens and with
//! each job: the dialog starts with the printer, the sides and the colour (`print.printers`), the
//! printer hears the paper and the quality. Without the settings service everything is as the
//! schema has it.

use crate::store;
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::print::{PrintDefaults, Printer};
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::Client;

/// Longest wait for one setting.
const WAIT: Duration = Duration::from_secs(2);

/// The settings of printing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wishes {
    /// The name of the printer to start with (empty: the one used last).
    printer: String,
    duplex: bool,
    short_edge: bool,
    greyscale: bool,
    /// The paper as a job names it (PWG 5101.1).
    pub media: &'static str,
    /// The quality as a job names it (RFC 8011 `print-quality`: 3 draft, 4 normal, 5 high).
    pub quality: i32,
}

impl Default for Wishes {
    fn default() -> Wishes {
        Wishes {
            printer: String::new(),
            duplex: false,
            short_edge: false,
            greyscale: false,
            media: "iso_a4_210x297mm",
            quality: 4,
        }
    }
}

impl Wishes {
    /// Asks the settings service; the first setting without an answer ends it.
    pub fn read(client: &Client) -> Wishes {
        let mut wishes = Wishes::default();
        for name in ["default", "duplex", "greyscale", "paper", "quality"] {
            let get = Get {
                key: format!("printers.{name}"),
            };
            match client.call(&get, WAIT).ok().and_then(|r| r.value) {
                Some(value) => wishes.take(name, &value),
                None => break,
            }
        }
        wishes
    }

    /// Takes the value of `printers.<name>`; an unknown word changes nothing.
    fn take(&mut self, name: &str, value: &SettingValue) {
        match (name, value) {
            ("default", SettingValue::Text(name)) => self.printer = name.trim().to_owned(),
            ("duplex", SettingValue::Text(word)) => {
                self.short_edge = word == "short_edge";
                self.duplex = self.short_edge || word == "long_edge";
            }
            ("greyscale", SettingValue::Flag(on)) => self.greyscale = *on,
            ("paper", SettingValue::Text(word)) => match word.as_str() {
                "a4" => self.media = "iso_a4_210x297mm",
                "a5" => self.media = "iso_a5_148x210mm",
                "letter" => self.media = "na_letter_8.5x11in",
                _ => {}
            },
            ("quality", SettingValue::Text(word)) => match word.as_str() {
                "draft" => self.quality = 3,
                "normal" => self.quality = 4,
                "high" => self.quality = 5,
                _ => {}
            },
            _ => {}
        }
    }

    /// What the dialog starts with when `printers` are kept in `dir`: the printer of that name,
    /// without a name (or one nobody has) the one used last.
    pub fn defaults(&self, printers: &[Printer], dir: &Path) -> PrintDefaults {
        let name = self.printer.to_lowercase();
        let named = printers
            .iter()
            .find(|p| !name.is_empty() && p.name.to_lowercase() == name);
        let last = || store::last(dir).filter(|id| printers.iter().any(|p| p.id == *id));
        PrintDefaults {
            printer: named.map(|p| p.id).or_else(last),
            duplex: self.duplex,
            short_edge: self.short_edge,
            greyscale: self.greyscale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printer(id: u32, name: &str) -> Printer {
        Printer {
            id,
            name: name.into(),
            ..Printer::default()
        }
    }

    #[test]
    fn the_named_printer_comes_first_else_the_one_used_last() {
        let dir = std::env::temp_dir().join(format!("printd-wishes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let all = [printer(1, "Büro"), printer(4, "Keller")];
        let mut w = Wishes::default();
        assert_eq!(w.defaults(&all, &dir), PrintDefaults::default());
        store::used(&dir, 4);
        assert_eq!(w.defaults(&all, &dir).printer, Some(4), "used last");
        w.take("default", &SettingValue::Text(" büro ".into()));
        assert_eq!(w.defaults(&all, &dir).printer, Some(1), "the person's");
        w.take("default", &SettingValue::Text("Dachboden".into()));
        assert_eq!(
            w.defaults(&all, &dir).printer,
            Some(4),
            "nobody has that name"
        );
        assert_eq!(w.defaults(&all[..1], &dir).printer, None, "it was removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sides_colour_paper_and_quality_are_the_words_of_the_schema() {
        let text = |t: &str| SettingValue::Text(t.into());
        let mut w = Wishes::default();
        w.take("duplex", &text("short_edge"));
        w.take("greyscale", &SettingValue::Flag(true));
        w.take("paper", &text("letter"));
        w.take("quality", &text("high"));
        assert!(w.duplex && w.short_edge && w.greyscale);
        assert_eq!((w.media, w.quality), ("na_letter_8.5x11in", 5));
        w.take("duplex", &text("long_edge"));
        assert!(w.duplex && !w.short_edge);
        w.take("duplex", &text("off"));
        w.take("paper", &text("papyrus"));
        w.take("quality", &SettingValue::Integer(1));
        assert!(!w.duplex);
        assert_eq!(
            (w.media, w.quality),
            ("na_letter_8.5x11in", 5),
            "no such words"
        );
    }
}
