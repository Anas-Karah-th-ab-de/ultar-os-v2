//! Files as the picker of a file or a folder (`ultar_bus::messages::filepick`,
//! `docs/archiv/integration/file-picker.md`): another app started this window with a request in
//! its URI; the person walks to the place and confirms or cancels. No input/output here.

use crate::action::Effect;
use crate::fs::{AreaId, Kind, Loc};
use crate::model::{Drive, State};
use ultar_bus::messages::filepick::{Choice, Purpose, MAX_SEVERAL};

/// The request this window answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    /// A file or a folder.
    pub purpose: Purpose,
    /// The requester's ticket.
    pub ticket: String,
    /// The app that asked, as the launcher named it in the address (its id).
    pub asker: Option<String>,
    /// "Save as": the name of the new file (suggested by the request, changed by the person).
    pub name: String,
    /// A choice this window asks for itself (no requester, nothing goes to the launcher).
    pub local: Option<Local>,
    /// The only places offered: names of areas and `removable` for the drives, as the launcher
    /// named them for an app that can use no other place (`None`: all).
    pub within: Option<Vec<String>>,
}

impl Pick {
    /// Whether the area `area` is offered.
    pub fn offers(&self, area: &AreaId) -> bool {
        let name = match area {
            AreaId::Drive(_) => "removable".to_owned(),
            other => other.dir_name(),
        };
        self.within.as_ref().is_none_or(|w| w.contains(&name))
    }
}

/// What a folder choice of the window itself is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Local {
    /// The file `path` of `archive` goes into the chosen folder ("Extract", board ArchivePeek).
    Extract {
        /// The archive.
        archive: Loc,
        /// The file inside it.
        path: String,
    },
}

/// The window becomes the folder choice for `local`, starting where the archive is; "Choose"
/// takes the folder shown, "Cancel" does nothing.
pub fn choose_folder(s: &mut State, local: Local) -> Vec<Effect> {
    let Local::Extract { archive, .. } = &local;
    let start = archive.parent().unwrap_or_else(|| s.folder.clone());
    s.outside.pick = Some(Pick {
        purpose: Purpose::Folder,
        ticket: String::new(),
        asker: None,
        name: String::new(),
        local: Some(local),
        within: None,
    });
    crate::update::go(s, start)
}

/// The name shown for the app that asks: an app of the system by its name in the person's
/// language, any other by its id (the launcher's word, never the app's own).
pub fn asker_name(tr: &ultar_i18n::Translator, id: &str) -> String {
    let key = format!("files.asker.{id}");
    match tr.try_t(&key) {
        Some(name) => name.into_owned(),
        None => crate::outer::app_name(id),
    }
}

/// What the asking app gets, said beside the choice (`None`: nobody asked, or a folder).
pub fn said_for(pick: &Pick) -> Option<(&'static str, &str)> {
    let key = match pick.purpose {
        Purpose::Folder => return None,
        Purpose::Save => "files.pick.for_save",
        Purpose::File | Purpose::Edit => "files.pick.for",
        Purpose::Several => "files.pick.for_several",
    };
    pick.asker.as_deref().map(|app| (key, app))
}

/// The folder `to` was chosen for `local`.
pub fn local_chosen(local: Local, to: Loc) -> Vec<Effect> {
    match local {
        Local::Extract { archive, path } => vec![Effect::ExtractOne(archive, path, to)],
    }
}

/// What "Choose" would hand over right now. A folder request takes the folder shown; a file
/// request the one selected file. Nothing in the trash, in a folder that cannot be shown,
/// and never a link (it could point anywhere). Of several files the first ([`several`]).
pub fn target(s: &State) -> Option<Loc> {
    let pick = s.outside.pick.as_ref()?;
    if s.in_trash() || s.error.is_some() || !pick.offers(&s.folder.area) {
        return None;
    }
    let file = |name: &String| {
        let plain = s.item(name).is_some_and(|i| i.entry.kind == Kind::File);
        plain.then(|| s.folder.child(name).ok()).flatten()
    };
    match pick.purpose {
        Purpose::Folder => Some(s.folder.clone()),
        // a name Files would make itself; nothing of that name is there, or a plain file (then
        // the person is asked first, [`replaces`])
        Purpose::Save => {
            let name = pick.name.trim();
            let usable = crate::fs::check_name(name).is_ok()
                && s.item(name).is_none_or(|i| i.entry.kind == Kind::File);
            usable.then(|| s.folder.child(name).ok()).flatten()
        }
        Purpose::File | Purpose::Edit => match s.selected.as_slice() {
            [name] => file(name),
            _ => None,
        },
        Purpose::Several => {
            let few = s.selected.len() <= MAX_SEVERAL;
            let all = few && s.selected.iter().all(|n| file(n).is_some());
            s.selected.first().filter(|_| all).and_then(file)
        }
    }
}

/// Every file a request for several hands over ([`target`] is there exactly while each of the
/// selected ones is a plain file).
fn several(s: &State) -> Option<Vec<Loc>> {
    let pick = s.outside.pick.as_ref();
    pick.filter(|p| p.purpose == Purpose::Several)?;
    target(s)?;
    let files = s.selected.iter();
    Some(files.filter_map(|n| s.folder.child(n).ok()).collect())
}

/// Whether handing over `loc` would replace a file that is there ("Save as").
pub fn replaces(s: &State, loc: &Loc) -> bool {
    let save = matches!(&s.outside.pick, Some(p) if p.purpose == Purpose::Save);
    let unseen = &s.sides.over.unseen;
    let there = |name: &str| s.item(name).is_some() || unseen.iter().any(|n| n == name);
    save && loc.name().is_some_and(there)
}

/// "Choose" / "Save here": the choice goes out, or first the question whether the file there is
/// to be replaced.
pub fn confirm(s: &mut State) -> Vec<Effect> {
    if let Some(files) = several(s) {
        return vec![Effect::PickedAll(files)];
    }
    match target(s) {
        Some(loc) if replaces(s, &loc) => {
            s.dialog = Some(crate::model::Dialog::Replace(loc));
            Vec::new()
        }
        Some(loc) => vec![Effect::Picked(Some(loc))],
        None => Vec::new(),
    }
}

/// A file was opened (double click, Enter) in a picker: a file request takes it, a folder
/// request only selects it.
pub fn open(s: &mut State, name: &str) -> Vec<Effect> {
    s.selected = vec![name.to_owned()];
    let files = [Purpose::File, Purpose::Edit, Purpose::Several];
    match &s.outside.pick {
        Some(p) if files.contains(&p.purpose) => confirm(s),
        _ => Vec::new(),
    }
}

/// The path of `loc` as the device's services see it; unlike the install sheet's
/// [`crate::foreign::host_path`] a whole area or drive is a place too.
pub fn host_path(loc: &Loc, drives: &[Drive]) -> Option<String> {
    let base = match &loc.area {
        AreaId::Trash | AreaId::Separate(_) | AreaId::Peer(_) => return None,
        AreaId::Drive(_) => {
            let d = drives.iter().find(|d| d.area == loc.area)?;
            d.uri
                .strip_prefix("file://")?
                .trim_end_matches('/')
                .to_owned()
        }
        area => format!("{}/{}", crate::foreign::HOST_AREAS, area.dir_name()),
    };
    if !base.starts_with('/') {
        return None;
    }
    Some(
        loc.parts
            .iter()
            .fold(base, |path, part| format!("{path}/{part}")),
    )
}

/// The answer for `loc`; `shown` is the name of a whole area or drive (its sidebar label).
pub fn choice(loc: &Loc, drives: &[Drive], shown: &str) -> Option<Choice> {
    Some(Choice {
        uri: crate::uri::of_loc(loc),
        path: host_path(loc, drives)?,
        name: loc.name().unwrap_or(shown).to_owned(),
    })
}

/// i18n key of the window's title and of the bar's sentence.
pub fn title_key(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::File | Purpose::Edit => "files.pick.file",
        Purpose::Several => "files.pick.files",
        Purpose::Folder => "files.pick.folder",
        Purpose::Save => "files.pick.save",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::Entry;
    use crate::model::Item;

    fn state(purpose: Purpose) -> State {
        let mut s = State::new(
            vec![AreaId::Documents],
            false,
            Loc::root(AreaId::Documents).child("عقود").unwrap(),
        );
        s.outside.pick = Some(Pick {
            purpose,
            ticket: "0123456789abcdef".into(),
            asker: None,
            name: String::new(),
            local: None,
            within: None,
        });
        for (name, kind) in [
            ("a.pdf", Kind::File),
            ("sub", Kind::Folder),
            ("l", Kind::Link),
        ] {
            s.items.push(Item {
                entry: Entry {
                    name: name.into(),
                    kind,
                    size: 1,
                    modified: 0,
                    mode: 0o644,
                },
                trashed: None,
                thumb: None,
            });
        }
        s
    }

    #[test]
    fn a_folder_request_takes_the_folder_shown() {
        let mut s = state(Purpose::Folder);
        assert_eq!(target(&s), Some(s.folder.clone()));
        s.selected = vec!["a.pdf".into()];
        assert_eq!(target(&s), Some(s.folder.clone()));
        s.folder = Loc::root(AreaId::Trash);
        assert_eq!(target(&s), None);
    }

    #[test]
    fn a_file_request_takes_exactly_one_plain_file() {
        let mut s = state(Purpose::File);
        assert_eq!(target(&s), None);
        for (selected, picked) in [
            (vec!["a.pdf"], true),
            (vec!["sub"], false),
            (vec!["l"], false),
            (vec!["a.pdf", "sub"], false),
            (vec!["gone"], false),
        ] {
            s.selected = selected.iter().map(|n| (*n).to_owned()).collect();
            assert_eq!(target(&s).is_some(), picked, "{selected:?}");
        }
        s.selected = vec!["a.pdf".into()];
        s.error = Some(crate::fs::FsError::Permission);
        assert_eq!(target(&s), None);
        s.error = None;
        s.outside.pick = None;
        assert_eq!(target(&s), None);
    }

    /// An app that works with paths can use nothing outside its own areas (OFFEN-PLAN 9.2d).
    #[test]
    fn a_place_that_is_not_offered_is_no_answer() {
        let mut s = state(Purpose::Save);
        let within = |s: &mut State, names: &[&str]| {
            let names = names.iter().map(|n| (*n).to_owned()).collect();
            let pick = s.outside.pick.as_mut().unwrap();
            (pick.name, pick.within) = ("neu.docx".into(), Some(names));
        };
        within(&mut s, &["documents", "removable"]);
        assert!(target(&s).is_some());
        s.folder = Loc::root(AreaId::Drive("USB".into()));
        assert!(target(&s).is_some());
        s.folder = Loc::root(AreaId::Pictures);
        assert_eq!(target(&s), None);
        within(&mut s, &["media-pictures"]);
        assert!(target(&s).is_some());
    }

    #[test]
    fn a_request_for_several_takes_every_selected_plain_file() {
        let mut s = state(Purpose::Several);
        let mut second = s.items[0].clone();
        second.entry.name = "b.txt".into();
        s.items.push(second);
        assert_eq!(confirm(&mut s), Vec::new(), "nothing selected");
        s.selected = vec!["a.pdf".into(), "b.txt".into()];
        let both: Vec<Loc> = (s.selected.iter())
            .map(|n| s.folder.child(n).unwrap())
            .collect();
        assert_eq!(confirm(&mut s), vec![Effect::PickedAll(both)]);
        // a folder or a link among them: nothing goes out, "Choose" is off
        for odd in ["sub", "l", "gone"] {
            s.selected = vec!["a.pdf".into(), odd.into()];
            assert!(target(&s).is_none() && confirm(&mut s).is_empty(), "{odd}");
        }
        s.selected = vec!["a.pdf".into(); MAX_SEVERAL + 1];
        assert!(target(&s).is_none());
        let one = s.folder.child("b.txt").unwrap();
        assert_eq!(open(&mut s, "b.txt"), vec![Effect::PickedAll(vec![one])]);
    }

    #[test]
    fn answers_name_the_place_for_apps_and_for_services() {
        let loc = Loc::root(AreaId::Documents).child("عقود 1").unwrap();
        let c = choice(&loc, &[], "Documents").unwrap();
        assert_eq!(c.uri, "files://documents/عقود%201");
        assert_eq!(c.path, "/data/ultar/areas/documents/عقود 1");
        assert_eq!(c.name, "عقود 1");
        let area = choice(&Loc::root(AreaId::Pictures), &[], "Pictures").unwrap();
        assert_eq!(area.path, "/data/ultar/areas/media-pictures");
        assert_eq!(area.name, "Pictures");
        let usb = Drive {
            id: "sdb1".into(),
            name: "USB".into(),
            uri: "file:///run/ultar/media/u/USB".into(),
            area: AreaId::Drive("USB".into()),
            ..Drive::default()
        };
        let on = Loc::root(usb.area.clone()).child("m").unwrap();
        assert_eq!(
            host_path(&on, std::slice::from_ref(&usb)).as_deref(),
            Some("/run/ultar/media/u/USB/m")
        );
        assert_eq!(
            host_path(&Loc::root(usb.area.clone()), &[usb]).as_deref(),
            Some("/run/ultar/media/u/USB")
        );
        assert_eq!(host_path(&on, &[]), None);
        assert_eq!(choice(&Loc::root(AreaId::Trash), &[], "Trash"), None);
    }
}
