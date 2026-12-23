//! Which windows are the system's choice of a file for which app (OFFEN-PLAN 9.2b), as the
//! app launcher wrote it. Lines `<ticket> = "<uid of Files> <uid of the asking app>"` in the
//! file [`FILE_NAME`] beside the app rights file; the asking uid 0 is a system service.
//!
//! The Files window started for the choice names its ticket (`Request::PickerFrame`); only a
//! client of the uid the launcher wrote gets the security frame, once per ticket. The same
//! trust as the rights file: a regular file of the launcher that nobody else may write, every
//! line valid – anything else and no window is a picker.

use crate::trusted_file::{Look, TrustedFile};
use std::collections::HashMap;
use std::path::Path;

/// Name of the launcher's pickers file, in the directory of the app rights file.
pub const FILE_NAME: &str = "app-pickers.toml";

/// The pickers file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPickers {
    file: TrustedFile,
    first: u32,
    last: u32,
    by_ticket: HashMap<String, (u32, u32)>,
}

impl AppPickers {
    /// The pickers file beside the rights file `rights`, for the ids `first..=last`.
    pub fn beside(rights: &Path, first: u32, last: u32, owner: u32) -> Self {
        Self {
            file: TrustedFile::new(rights.with_file_name(FILE_NAME), owner),
            first,
            last,
            by_ticket: HashMap::new(),
        }
    }

    /// The uid of the app a client of `uid` asks for with `ticket` (0: a system service);
    /// `None`: no such picker. Reads the file again if it changed.
    pub fn asker(&mut self, ticket: &str, uid: u32) -> Option<u32> {
        match self.file.look() {
            Look::Unchanged => {}
            Look::Absent | Look::Refused => self.by_ticket.clear(),
            Look::Text(text) => {
                self.by_ticket = parse(&text, self.first, self.last).unwrap_or_default()
            }
        }
        let (picker, asker) = self.by_ticket.get(ticket)?;
        (*picker == uid).then_some(*asker)
    }
}

/// Parses the lines; `None` for any bad line, a repeated ticket or an id outside the range.
fn parse(text: &str, first: u32, last: u32) -> Option<HashMap<String, (u32, u32)>> {
    let mut by_ticket = HashMap::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (ticket, value) = line.split_once('=')?;
        let ticket = ticket.trim();
        let (picker, asker) = value
            .trim()
            .strip_prefix('"')?
            .strip_suffix('"')?
            .split_once(' ')?;
        let (picker, asker): (u32, u32) = (picker.parse().ok()?, asker.parse().ok()?);
        let range = first..=last;
        let ids_ok = range.contains(&picker) && (asker == 0 || range.contains(&asker));
        let ticket_ok = !ticket.is_empty() && ticket.bytes().all(|b| b.is_ascii_hexdigit());
        if !ids_ok || !ticket_ok || by_ticket.insert(ticket.into(), (picker, asker)).is_some() {
            return None;
        }
    }
    Some(by_ticket)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_checked() {
        let ok = parse(
            "# launcher\nab01 = \"20001 20003\"\ncd = \"20001 0\"\n",
            20000,
            20009,
        );
        let ok = ok.unwrap();
        assert_eq!(ok.get("ab01"), Some(&(20001, 20003)));
        assert_eq!(ok.get("cd"), Some(&(20001, 0)));
        for bad in [
            "ab = \"811 20003\"\n",
            "ab = \"20001 811\"\n",
            "ab = \"20001\"\n",
            "ab = 20001 20003\n",
            "xy = \"20001 20003\"\n",
            " = \"20001 20003\"\n",
            "ab = \"20001 20003\"\nab = \"20001 20004\"\n",
        ] {
            assert_eq!(parse(bad, 20000, 20009), None, "{bad}");
        }
    }
}
