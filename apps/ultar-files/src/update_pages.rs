//! "Send to ▸" (board ExplorerSendTo, B9) and the clicks of the pages besides a folder
//! (boards ExplorerStart, ExplorerDevice, CompactExplorer; part of [`crate::update`]).

use crate::action::{Effect, Target};
use crate::fs::copy::Policy;
use crate::fs::Loc;
use crate::model::{JobKind, State};
use ultar_ui::event::ActionKind;

/// "Send to ▸ device" (board ExplorerSendTo, B9): every selected file goes to the paired,
/// connected device `device`; a selected folder sends the files in it (the mesh takes files,
/// see [`crate::app_effects`]). Nothing in the trash, nothing to a device that is not
/// connected, and never from a picker window, which answers its request and does nothing
/// else.
pub fn send_to_device(s: &State, device: &str) -> Vec<Effect> {
    let away = s
        .outside
        .devices
        .iter()
        .any(|d| d.id == device && !d.reachable);
    if device.is_empty() || away {
        return Vec::new();
    }
    sendable(s)
        .into_iter()
        .map(|item| Effect::SendToDevice {
            item,
            device: device.to_owned(),
        })
        .collect()
}

/// The selected files and folders "Send to" offers to a device now (not in the trash, not in
/// a picker window; a link or anything else is left out).
pub fn sendable(s: &State) -> Vec<Loc> {
    if s.in_trash() || s.outside.pick.is_some() {
        return Vec::new();
    }
    s.selected
        .iter()
        .filter(|n| {
            s.item(n).is_some_and(|i| {
                matches!(
                    i.entry.kind,
                    crate::fs::Kind::File | crate::fs::Kind::Folder
                )
            })
        })
        .filter_map(|n| s.folder.child(n).ok())
        .collect()
}

/// The drives "Send to" offers for the selection: removable drives other than the one shown.
pub fn send_drives(s: &State) -> Vec<usize> {
    if s.in_trash() || s.outside.pick.is_some() || s.selected.is_empty() {
        return Vec::new();
    }
    (0..s.drives.len())
        .filter(|i| !s.drives[*i].internal && s.drives[*i].area != s.folder.area)
        .collect()
}

/// The entry `id` of "Send to ▸" that names a drive: the selection is copied to its top.
pub(crate) fn send_drive(s: &State, id: u32) -> Option<Vec<Effect>> {
    let index = usize::try_from(id.checked_sub(crate::action::SEND_DRIVE)?).ok()?;
    if index >= (crate::action::SEND_DRIVE - crate::action::SEND_TARGET) as usize {
        return None;
    }
    let drive = send_drives(s).into_iter().find(|i| *i == index)?;
    let to = Loc::root(s.drives[drive].area.clone());
    Some(vec![Effect::Job(JobKind::Copy(
        s.selection(),
        to,
        Policy::Ask,
    ))])
}

/// The device of the entry `id` of the submenu of "Send to device" – only a connected one (a
/// greyed-out entry chooses nothing).
pub(crate) fn send_target(s: &State, id: u32) -> Option<String> {
    let index = id.checked_sub(crate::action::SEND_TARGET)?;
    let device = s.outside.devices.get(usize::try_from(index).ok()?)?;
    device.reachable.then(|| device.id.clone())
}

/// The clicks of the start page, "This device", the search everywhere and the preview pane
/// (boards ExplorerStart, ExplorerDevice, CompactExplorer).
pub(crate) fn page_action(
    s: &mut State,
    target: &Target,
    kind: &ActionKind,
) -> Option<Vec<Effect>> {
    use crate::overview::{self, Page};
    let activated = matches!(kind, ActionKind::Activated | ActionKind::DoubleActivated);
    Some(match target {
        Target::StartPage if activated => overview::show(s, Page::Start),
        Target::DevicePage if activated => overview::show(s, Page::Device),
        Target::Pin(i) if activated => {
            let loc = s.sides.over.start.pins.get(*i)?.clone();
            crate::update::go(s, loc)
        }
        Target::Recent(i) if activated => {
            let loc = s.sides.over.start.recent.get(*i)?.0.clone();
            vec![Effect::Open {
                uri: crate::uri::of_loc(&loc),
                name: loc.name().unwrap_or_default().to_owned(),
            }]
        }
        Target::Recent(i) if *kind == ActionKind::MenuChosen(crate::action::SHOW_IN_FOLDER) => {
            let loc = s.sides.over.start.recent.get(*i)?.0.clone();
            overview::reveal(s, &loc, false)
        }
        Target::Volume(i) if activated => {
            let root = s.sides.over.storages.get(*i)?.root.clone();
            crate::update::go(s, Loc::root(root))
        }
        Target::Hit(i) if activated => {
            let (loc, folder) = s.sides.over.found.get(*i)?.clone();
            overview::reveal(s, &loc, folder)
        }
        Target::Preview if activated => {
            s.sides.over.preview = !s.sides.over.preview;
            Vec::new()
        }
        Target::PreviewOpen if activated => match s.selected.as_slice() {
            [name] => {
                let name = name.clone();
                crate::update::open_item(s, &name)
            }
            _ => Vec::new(),
        },
        Target::Scope => match kind {
            ActionKind::Selected(i) => {
                s.sides.over.everywhere = *i == 1;
                if s.sides.over.everywhere && !s.search.query.is_empty() {
                    s.sides.over.page = Page::Found;
                } else if s.sides.over.page == Page::Found {
                    s.sides.over.page = Page::Folder;
                }
                vec![Effect::Reload]
            }
            _ => return None,
        },
        Target::ActivateSide if activated => crate::panes::switch_side(s),
        _ => return None,
    })
}
