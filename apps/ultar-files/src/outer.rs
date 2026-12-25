//! Places outside the window's own areas (boards ExplorerStart, ExplorerDevice; OFFEN-PLAN
//! 9.5, 9.6c, decision B34): the **separated areas** of the Store apps and the apps from other
//! systems, "**Show all data**", the person's **shares** ("Shared folders") and a **paired
//! device** as a place.
//!
//! Files reaches none of them itself. A separated area is listed and read one item at a time
//! through the launcher's file broker; by default only the files of the app (no hidden name),
//! all data only after an administrator confirmed it in the system dialog. Its files never run
//! from here: they are copied out (Copy and Paste into a folder of the person, or Open, which
//! copies the file into the downloads first and opens the copy). A paired device shows what
//! the person there shared with this device; a file of it is fetched into the folder for
//! received files and opened there. Both places are read-only. A share gives one item of the
//! person's areas to an app (a read-only copy in its `Freigegeben`) or to a paired device.
//!
//! Pure state and its changes; the work with the services is in `crate::app::outer`, the trees
//! in `crate::view::outer`.

use crate::action::{Command, Effect, Target};
use crate::fs::{AreaId, Kind, Loc};
use crate::model::State;
use crate::service::{Area, AreaKind, PlacesEvent, Share};
use ultar_ui::event::ActionKind;

/// Menu id of the app `i` (of [`Outer::areas`]) in "Share with ▸".
pub const SHARE_APP: u32 = 3000;
/// Menu id of the paired device `i` (of `Outside::devices`) in "Share with ▸".
pub const SHARE_DEVICE: u32 = 4000;
/// Menu id of "All shares" at the end of "Share with ▸".
pub const SHARE_PAGE: u32 = 5000;
/// Most items one copy out of a separated area takes.
pub const MAX_IMPORT: usize = 256;

/// What the window knows of the places outside its areas.
#[derive(Debug, Default)]
pub struct Outer {
    /// The separated areas.
    pub areas: Vec<Area>,
    /// "Show all data" is on (the launcher confirmed it).
    pub all: bool,
    /// "Show all data" waits for the administrator's answer.
    pub asking: bool,
    /// The person's shares ("Shared folders").
    pub shares: Vec<Share>,
    /// The ids of the shares whose item is not there any more.
    pub gone: Vec<String>,
}

/// What the app asks the services for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// Read the separated areas again.
    Areas,
    /// Ask for "show all data".
    Unlock,
    /// End "show all data".
    Lock,
    /// Copy items of a separated area into a folder of the person.
    Import(Vec<Loc>, Loc),
    /// Copy one file of a separated area into the downloads and open the copy.
    Open(Loc),
    /// Fetch one file of a paired device.
    Fetch(Loc),
    /// Share the item with a target (`app:<id>`, `mesh:<device>`).
    Share(Loc, String),
    /// Read the shares again.
    Shares,
    /// End a share.
    Unshare(String),
}

/// The shown name of an app: an app from another system without its prefix
/// (`foreign.deb-mousepad` → `mousepad`), any other by its id.
pub fn app_name(id: &str) -> String {
    let short = id
        .strip_prefix("foreign.")
        .and_then(|rest| rest.split_once('-'))
        .map(|(_, name)| name);
    short.filter(|n| !n.is_empty()).unwrap_or(id).to_owned()
}

/// The i18n key of the kind of a separated area.
pub fn kind_key(kind: AreaKind) -> &'static str {
    match kind {
        AreaKind::Linux => "files.area.linux",
        AreaKind::Windows => "files.area.windows",
        AreaKind::Android => "files.area.android",
        AreaKind::App => "files.area.app",
    }
}

/// The icon of a separated area (boards: `package`, `windows`, `android`, `cells`).
pub fn kind_icon(kind: AreaKind) -> ultar_ui::icon::IconId {
    use ultar_ui::icon::IconId;
    match kind {
        AreaKind::Linux => IconId::Package,
        AreaKind::Windows => IconId::Windows,
        AreaKind::Android => IconId::Android,
        AreaKind::App => IconId::Cells,
    }
}

/// The item a share names (`None`: not one of the window's areas).
pub fn share_loc(share: &Share) -> Option<Loc> {
    crate::uri::parse(&share.place, &[])
}

fn activated(kind: &ActionKind) -> bool {
    matches!(kind, ActionKind::Activated | ActionKind::DoubleActivated)
}

/// The clicks of the outer places; `None` when the action is not about them.
pub fn action(s: &mut State, target: &Target, kind: &ActionKind) -> Option<Vec<Effect>> {
    if let ActionKind::MenuChosen(id) = kind {
        return share_chosen(s, *id);
    }
    Some(match target {
        Target::Area(i) if activated(kind) => {
            let app = s.outside.outer.areas.get(*i)?.app.clone();
            crate::update::go(s, Loc::root(AreaId::Separate(app)))
        }
        Target::AllData => match kind {
            ActionKind::Toggled(true) if !s.outside.outer.all => {
                s.outside.outer.asking = true;
                vec![Effect::Outer(Want::Unlock)]
            }
            ActionKind::Toggled(false) => {
                s.outside.outer.all = false;
                vec![Effect::Outer(Want::Lock), Effect::Reload]
            }
            _ => Vec::new(),
        },
        Target::SharedPage if activated(kind) => {
            crate::overview::show(s, crate::overview::Page::Shared)
        }
        Target::PeerPlace(i) if activated(kind) => {
            let device = s.outside.devices.get(*i)?;
            if !device.reachable {
                return Some(Vec::new());
            }
            let id = device.id.clone();
            crate::update::go(s, Loc::root(AreaId::Peer(id)))
        }
        Target::Share(i) if activated(kind) => {
            let share = s.outside.outer.shares.get(*i)?;
            // an item that is not there any more: the folder it lay in
            let folder = share.folder && !s.outside.outer.gone.contains(&share.id);
            let loc = share_loc(share)?;
            crate::overview::reveal(s, &loc, folder)
        }
        Target::ShareAgain(i) if activated(kind) => {
            let share = s.outside.outer.shares.get(*i)?;
            let loc = share_loc(share)?;
            vec![Effect::Outer(Want::Share(loc, share.target.clone()))]
        }
        Target::Unshare(i) if activated(kind) => {
            let id = s.outside.outer.shares.get(*i)?.id.clone();
            vec![Effect::Outer(Want::Unshare(id))]
        }
        _ => return None,
    })
}

/// The item "Share with ▸" may share: one file or folder of the person's own areas (not the
/// trash, a drive, an outer place, not in a picker).
pub fn shareable(s: &State) -> Option<Loc> {
    let plain = !matches!(
        s.folder.area,
        AreaId::Trash | AreaId::Drive(_) | AreaId::Separate(_) | AreaId::Peer(_)
    );
    let [name] = s.selected.as_slice() else {
        return None;
    };
    let item = s.item(name)?;
    let kind_ok = matches!(item.entry.kind, Kind::File | Kind::Folder);
    (plain && kind_ok && s.outside.pick.is_none() && !name.starts_with('.'))
        .then(|| s.folder.child(name).ok())
        .flatten()
}

/// The share of the item at `loc` with `target`, when there is one.
pub fn shared_with<'a>(s: &'a State, loc: &Loc, target: &str) -> Option<&'a Share> {
    let same = |x: &&Share| x.target == target && share_loc(x).as_ref() == Some(loc);
    s.outside.outer.shares.iter().find(same)
}

/// An entry of "Share with ▸" was chosen: the item is shared, a share there is already ends.
fn share_chosen(s: &mut State, id: u32) -> Option<Vec<Effect>> {
    if id == SHARE_PAGE {
        return Some(crate::overview::show(s, crate::overview::Page::Shared));
    }
    let target = if (SHARE_APP..SHARE_DEVICE).contains(&id) {
        let area = s.outside.outer.areas.get((id - SHARE_APP) as usize)?;
        format!("app:{}", area.app)
    } else if (SHARE_DEVICE..SHARE_PAGE).contains(&id) {
        let device = s.outside.devices.get((id - SHARE_DEVICE) as usize)?;
        format!("mesh:{}", device.id)
    } else {
        return None;
    };
    let loc = shareable(s)?;
    let known = shared_with(s, &loc, &target).map(|x| x.id.clone());
    let want = known.map_or(Want::Share(loc, target), Want::Unshare);
    Some(vec![Effect::Outer(want)])
}

/// A command in an outer place, or a paste of items of a separated area; `None`: the
/// ordinary command.
pub fn command(s: &mut State, cmd: Command) -> Option<Vec<Effect>> {
    if s.folder.area.is_outer() {
        return match cmd {
            // copied out by Paste in a folder of the person (a separated area only)
            Command::Copy if matches!(s.folder.area, AreaId::Separate(_)) => {
                let sel = s.selection();
                if !sel.is_empty() {
                    s.edit.clipboard = Some((sel, false));
                }
                Some(Vec::new())
            }
            Command::Open | Command::SelectAll => None,
            // read-only: nothing is renamed, moved, deleted or made there
            _ => Some(Vec::new()),
        };
    }
    let outer_clip = s
        .edit
        .clipboard
        .as_ref()
        .is_some_and(|(items, _)| items.iter().any(|l| l.area.is_outer()));
    match cmd {
        Command::Paste if outer_clip && !s.in_trash() && s.job.is_none() => {
            let (items, _) = s.edit.clipboard.clone()?;
            let items: Vec<Loc> = items.into_iter().take(MAX_IMPORT).collect();
            Some(vec![Effect::Outer(Want::Import(items, s.folder.clone()))])
        }
        _ => None,
    }
}

/// Opens an item of an outer place: a folder is shown; a file of a separated area is copied
/// into the downloads and opened there, one of a paired device is fetched. `None`: the item
/// lies in an ordinary folder.
pub fn open(s: &mut State, name: &str) -> Option<Vec<Effect>> {
    if !s.folder.area.is_outer() {
        return None;
    }
    let item = s.item(name)?.clone();
    let loc = s.folder.child(name).ok()?;
    Some(match (item.entry.kind, &s.folder.area) {
        (Kind::Folder, _) => crate::update::go(s, loc),
        (Kind::File, AreaId::Separate(_)) => vec![Effect::Outer(Want::Open(loc))],
        (Kind::File, AreaId::Peer(_)) => {
            s.notice = Some(crate::update::notice_of("files.notice.fetching", name));
            vec![Effect::Outer(Want::Fetch(loc))]
        }
        _ => Vec::new(),
    })
}

/// An answer that came in the background, and what follows from it.
pub fn event(s: &mut State, event: PlacesEvent) -> Vec<Effect> {
    match event {
        PlacesEvent::Unlocked(seconds) => {
            let outer = &mut s.outside.outer;
            outer.asking = false;
            outer.all = seconds > 0;
            if !outer.all {
                s.notice = Some(crate::update::notice_of("files.notice.all_refused", ""));
            }
            vec![Effect::Reload]
        }
        PlacesEvent::Shared(Ok(_)) => {
            s.notice = Some(crate::update::notice_of("files.notice.shared", ""));
            vec![Effect::Outer(Want::Shares)]
        }
        PlacesEvent::Shared(Err(_)) => {
            s.notice = Some(crate::update::notice_of("files.notice.share_failed", ""));
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_from_other_systems_are_named_without_their_prefix() {
        assert_eq!(app_name("foreign.deb-mousepad"), "mousepad");
        assert_eq!(app_name("foreign.exe-notepad-2"), "notepad-2");
        assert_eq!(app_name("org.example.notes"), "org.example.notes");
        assert_eq!(app_name("foreign.x"), "foreign.x");
    }
}
