//! Tabs and the two sides of the window (as in rustyfiles: Ctrl+T, Ctrl+W, Ctrl+Shift+T,
//! Ctrl+Tab; Ctrl+Shift+D shows a second folder beside the first, F6 changes sides,
//! Shift+F5 / Shift+F6 copy or move the selection to the other side).
//!
//! The view in front stays in the fields of [`State`] (folder, items, selection …), so every
//! other part of Files works on it unchanged; a tab behind and the other side are [`Pane`]s
//! that are swapped with it. A tab behind keeps no items (listed again when it comes to the
//! front); the other side keeps its items listed, because it is shown.

use crate::action::Command;
use crate::action::{Effect, Target};
use crate::fs::copy::Policy;
use crate::fs::{AreaId, Loc};
use crate::model::{Dialog, Dual, JobKind, Pane, State, MAX_CLOSED, MAX_TABS};
use crate::overview::Page;
use ultar_ui::event::{ActionKind, Key, Modifiers};

/// Swaps the view in front with `p`.
fn swap_front(s: &mut State, p: &mut Pane) {
    std::mem::swap(&mut s.sides.over.page, &mut p.page);
    std::mem::swap(&mut s.folder, &mut p.folder);
    std::mem::swap(&mut s.items, &mut p.items);
    std::mem::swap(&mut s.selected, &mut p.selected);
    std::mem::swap(&mut s.error, &mut p.error);
    std::mem::swap(&mut s.look, &mut p.look);
    std::mem::swap(&mut s.search, &mut p.search);
    std::mem::swap(&mut s.history, &mut p.history);
}

/// A tab going behind keeps no items and no search result (memory of a folder of 50,000
/// items; both are made again when it comes back).
fn stash(mut p: Pane) -> Pane {
    p.items = Vec::new();
    p.search.hits = None;
    p
}

fn shown(s: &mut State) -> Vec<Effect> {
    s.dialog = None;
    vec![Effect::Reload, Effect::FocusItems]
}

/// Index of the tab in front.
pub fn current(s: &State) -> usize {
    s.sides.tabs.before.len()
}

/// A new tab on `folder`, right after the tab in front; without one it begins on the start page
/// (board ExplorerStart), and "Back" goes from there to the folder that was in front.
pub fn new_tab(s: &mut State, folder: Option<Loc>) -> Vec<Effect> {
    if s.sides.tabs.count() >= MAX_TABS || s.outside.pick.is_some() {
        return Vec::new();
    }
    let page = match folder {
        Some(_) => Page::Folder,
        None => Page::Start,
    };
    let folder = folder.unwrap_or_else(|| s.folder.clone());
    let mut p = Pane::at(folder, s.look);
    p.page = page;
    swap_front(s, &mut p);
    s.sides.tabs.before.push(stash(p));
    shown(s)
}

/// Closes tab `index` (the one in front: the next tab comes to the front). The last tab
/// stays.
pub fn close_tab(s: &mut State, index: usize) -> Vec<Effect> {
    let at = current(s);
    if s.sides.tabs.count() < 2 || index >= s.sides.tabs.count() {
        return Vec::new();
    }
    let gone = if index < at {
        s.sides.tabs.before.remove(index)
    } else if index > at {
        s.sides.tabs.after.remove(index - at - 1)
    } else {
        let next = if s.sides.tabs.after.is_empty() {
            s.sides.tabs.before.pop()
        } else {
            Some(s.sides.tabs.after.remove(0))
        };
        let Some(mut next) = next else {
            return Vec::new();
        };
        swap_front(s, &mut next);
        next
    };
    s.sides.tabs.closed.push(stash(gone));
    if s.sides.tabs.closed.len() > MAX_CLOSED {
        s.sides.tabs.closed.remove(0);
    }
    if index == at {
        shown(s)
    } else {
        Vec::new()
    }
}

/// Opens the tab closed last again, after the tab in front.
pub fn reopen_tab(s: &mut State) -> Vec<Effect> {
    if s.sides.tabs.count() >= MAX_TABS {
        return Vec::new();
    }
    let Some(mut p) = s.sides.tabs.closed.pop() else {
        return Vec::new();
    };
    swap_front(s, &mut p);
    s.sides.tabs.before.push(stash(p));
    shown(s)
}

/// Brings tab `index` to the front.
pub fn select_tab(s: &mut State, index: usize) -> Vec<Effect> {
    let at = current(s);
    if index == at || index >= s.sides.tabs.count() {
        return Vec::new();
    }
    if index < at {
        let mut rest = s.sides.tabs.before.split_off(index);
        let mut target = rest.remove(0);
        swap_front(s, &mut target);
        rest.push(stash(target));
        rest.append(&mut s.sides.tabs.after);
        s.sides.tabs.after = rest;
    } else {
        let mut rest = s.sides.tabs.after.split_off(index - at - 1);
        let mut target = rest.remove(0);
        swap_front(s, &mut target);
        s.sides.tabs.before.push(stash(target));
        s.sides.tabs.before.append(&mut s.sides.tabs.after);
        s.sides.tabs.after = rest;
    }
    shown(s)
}

/// The next tab (`ahead`) or the one before, round.
pub fn step_tab(s: &mut State, ahead: bool) -> Vec<Effect> {
    let n = s.sides.tabs.count();
    let at = current(s);
    let to = if ahead {
        (at + 1) % n
    } else {
        (at + n - 1) % n
    };
    select_tab(s, to)
}

/// What all tabs show in order, the one in front included (the tab strip).
pub fn tab_folders(s: &State) -> Vec<(Page, &Loc)> {
    let before = s.sides.tabs.before.iter().map(|p| (p.page, &p.folder));
    let after = s.sides.tabs.after.iter().map(|p| (p.page, &p.folder));
    let front = (s.sides.over.page, &s.folder);
    before.chain([front]).chain(after).collect()
}

/// What the tree shows of the tabs and the other side (a change means: build it again).
pub fn fingerprint(s: &State) -> String {
    let other = s
        .sides
        .other
        .as_ref()
        .map(|d| (&d.pane.folder, d.at_start, &d.pane.selected, d.pane.look));
    // the page, the preview pane and the search scope change the tree too
    let over = (
        s.sides.over.page,
        s.sides.over.preview,
        s.sides.over.everywhere,
    );
    format!("{:?}{}{:?}{:?}", tab_folders(s), current(s), other, over)
}

/// Shows or hides the second side; it starts on the folder in front.
pub fn toggle_dual(s: &mut State) -> Vec<Effect> {
    if s.sides.other.take().is_some() {
        return vec![Effect::FocusItems];
    }
    if s.outside.pick.is_some() {
        return Vec::new();
    }
    s.sides.other = Some(Dual {
        pane: Pane::at(s.folder.clone(), s.look),
        tabs: Default::default(),
        at_start: false,
    });
    vec![Effect::Reload, Effect::FocusItems]
}

/// The other side comes to the front (F6); it keeps its place on the screen.
pub fn switch_side(s: &mut State) -> Vec<Effect> {
    let Some(mut d) = s.sides.other.take() else {
        return Vec::new();
    };
    swap_front(s, &mut d.pane);
    std::mem::swap(&mut s.sides.tabs, &mut d.tabs);
    d.at_start = !d.at_start;
    s.sides.other = Some(d);
    s.dialog = None;
    // both sides are listed again: the side now in front gets its pictures
    vec![Effect::Reload, Effect::FocusItems]
}

/// A click on an item of the other side: that side comes to the front with the item
/// selected; `open`: it is opened as well.
pub fn other_item(s: &mut State, name: &str, open: bool) -> Vec<Effect> {
    let mut effects = switch_side(s);
    if s.item(name).is_some() {
        s.selected = vec![name.to_owned()];
        if open {
            effects.extend(crate::update::open_item(s, name));
        }
    }
    effects
}

/// Shift+F5 / Shift+F6: copies (or moves) the selection into the folder of the other side.
pub fn to_other(s: &mut State, moving: bool) -> Vec<Effect> {
    let Some(d) = &s.sides.other else {
        return Vec::new();
    };
    let to = d.pane.folder.clone();
    let sel = s.selection();
    let pointless = to == s.folder || sel.iter().any(|l| l.contains(&to) || *l == to);
    if s.job.is_some() || s.in_trash() || to.area == AreaId::Trash || sel.is_empty() || pointless {
        return Vec::new();
    }
    let job = if moving {
        JobKind::Move(sel, to, Policy::Ask)
    } else {
        JobKind::Copy(sel, to, Policy::Ask)
    };
    vec![Effect::Job(job)]
}

/// The folder `depth` levels below the top of the area in front (a part of the path in the
/// address bar).
pub fn crumb(folder: &Loc, depth: usize) -> Option<Loc> {
    let mut at = Loc::root(folder.area.clone());
    for part in folder.parts.iter().take(depth) {
        at = at.child(part).ok()?;
    }
    Some(at)
}

/// Clicks on the tab strip, the address bar and the other side; `None`: not one of them.
pub fn action(s: &mut State, target: &Target, kind: &ActionKind) -> Option<Vec<Effect>> {
    let effects = match (target, kind) {
        (Target::Tab(i), ActionKind::Activated) => select_tab(s, *i),
        (Target::Tab(i), ActionKind::MiddleClicked)
        | (Target::CloseTab(i), ActionKind::Activated) => close_tab(s, *i),
        (Target::NewTab, ActionKind::Activated) => new_tab(s, None),
        // a middle click on a folder opens it in a new tab, as in browsers
        (Target::Item(name), ActionKind::MiddleClicked) => match s.item(name) {
            Some(i) if i.entry.kind == crate::fs::Kind::Folder && !s.in_trash() => {
                let to = s.folder.child(name).ok();
                new_tab(s, to)
            }
            _ => Vec::new(),
        },
        (Target::DualPane, ActionKind::Activated) => toggle_dual(s),
        (Target::Crumb(depth), ActionKind::Activated) => match crumb(&s.folder, *depth) {
            Some(to) => crate::update::go(s, to),
            None => Vec::new(),
        },
        (Target::OtherItem(name), ActionKind::Activated) => other_item(s, name, false),
        (Target::OtherItem(name), ActionKind::DoubleActivated) => other_item(s, name, true),
        (Target::OtherSide, ActionKind::Activated | ActionKind::Selected(_)) => switch_side(s),
        _ => return None,
    };
    Some(effects)
}

/// The look moves on to the next (or the item before) in the order shown.
fn glance_step(s: &mut State, ahead: bool) -> Vec<Effect> {
    let names: Vec<&str> = crate::update::visible(s)
        .into_iter()
        .map(|i| s.items[i].entry.name.as_str())
        .collect();
    let Some(Dialog::Glance(loc, _)) = &s.dialog else {
        return Vec::new();
    };
    let at = names.iter().position(|n| Some(*n) == loc.name());
    let to = match (at, ahead) {
        (Some(i), true) => names.get(i + 1),
        (Some(i), false) => i.checked_sub(1).and_then(|i| names.get(i)),
        (None, _) => names.first(),
    };
    let Some(name) = to.map(|n| n.to_string()) else {
        return Vec::new();
    };
    s.selected = vec![name.clone()];
    match s.folder.child(&name) {
        Ok(loc) => vec![Effect::Glance(loc)],
        Err(_) => Vec::new(),
    }
}

/// Shows the items whose name begins with a dot, or hides them again: programs keep their state in
/// such files, they are nobody's documents.
pub fn toggle_hidden(s: &mut State) -> Vec<Effect> {
    s.sides.over.hidden = !s.sides.over.hidden;
    s.selected.retain(|name| !name.starts_with('.'));
    vec![Effect::Reload, Effect::FocusItems]
}

/// Keys that must reach Files before the widgets (a list would page with Ctrl+PageDown, a
/// field would keep F6).
pub fn is_shortcut(key: Key, m: Modifiers) -> bool {
    let ctrl = m.ctrl && !m.alt;
    match key {
        Key::Tab | Key::PageUp | Key::PageDown => ctrl,
        Key::F(5) => m.shift && !m.ctrl && !m.alt,
        Key::F(6) => !m.ctrl && !m.alt,
        _ => false,
    }
}

/// The keys of tabs and sides; `None`: not one of them.
pub fn key(s: &mut State, key: Key, m: Modifiers) -> Option<Vec<Effect>> {
    let ctrl = m.ctrl && !m.alt;
    let plain = !m.command();
    let effects = match key {
        Key::Char(c) if ctrl => match (c.to_ascii_lowercase(), m.shift) {
            ('t', false) => new_tab(s, None),
            ('t', true) => reopen_tab(s),
            ('w', false) => close_tab(s, current(s)),
            ('d', true) => toggle_dual(s),
            ('h', false) => toggle_hidden(s),
            _ => return None,
        },
        Key::Tab | Key::PageDown if ctrl => step_tab(s, !m.shift || key == Key::PageDown),
        Key::PageUp if ctrl => step_tab(s, false),
        Key::F(6) if m.shift && !m.ctrl && !m.alt => to_other(s, true),
        Key::F(6) if plain => switch_side(s),
        Key::F(5) if m.shift && !m.ctrl && !m.alt => to_other(s, false),
        Key::Space if plain => match s.dialog {
            Some(Dialog::Glance(..)) => {
                s.dialog = None;
                vec![Effect::FocusItems]
            }
            None => crate::update::command(s, Command::Glance),
            _ => return None,
        },
        // physical: the arrows go through the items in their order, in every direction
        Key::ArrowDown | Key::ArrowUp | Key::ArrowLeft | Key::ArrowRight // physical
            if plain && matches!(s.dialog, Some(Dialog::Glance(..))) =>
        {
            glance_step(s, matches!(key, Key::ArrowDown | Key::ArrowRight)) // physical
        }
        _ => return None,
    };
    Some(effects)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State::new(
            vec![AreaId::Home, AreaId::Documents],
            false,
            Loc::root(AreaId::Home),
        )
    }

    fn folders(s: &State) -> Vec<AreaId> {
        let tabs = tab_folders(s).into_iter();
        tabs.map(|(_, l)| l.area.clone()).collect()
    }

    #[test]
    fn tabs_open_switch_close_and_come_back() {
        let mut s = state();
        new_tab(&mut s, Some(Loc::root(AreaId::Documents)));
        assert_eq!(folders(&s), [AreaId::Home, AreaId::Documents]);
        assert_eq!(current(&s), 1);
        new_tab(&mut s, Some(Loc::root(AreaId::Music)));
        assert_eq!(current(&s), 2);
        select_tab(&mut s, 0);
        assert_eq!(s.folder.area, AreaId::Home);
        assert_eq!(
            folders(&s),
            [AreaId::Home, AreaId::Documents, AreaId::Music]
        );
        step_tab(&mut s, false);
        assert_eq!((current(&s), s.folder.area.clone()), (2, AreaId::Music));
        step_tab(&mut s, true);
        assert_eq!(current(&s), 0);
        select_tab(&mut s, 1);
        close_tab(&mut s, 1);
        // the next tab comes to the front
        assert_eq!(folders(&s), [AreaId::Home, AreaId::Music]);
        assert_eq!(s.folder.area, AreaId::Music);
        reopen_tab(&mut s);
        assert_eq!(s.folder.area, AreaId::Documents);
        assert_eq!(s.sides.tabs.count(), 3);
        // a tab behind is closed without changing the one in front
        close_tab(&mut s, 0);
        assert_eq!(s.folder.area, AreaId::Documents);
        assert_eq!(folders(&s), [AreaId::Music, AreaId::Documents]);
    }

    #[test]
    fn a_new_tab_begins_on_the_start_page_and_keeps_to_itself() {
        let mut s = state();
        new_tab(&mut s, None);
        let pages = |s: &State| -> Vec<Page> {
            let tabs = tab_folders(s).into_iter();
            tabs.map(|(page, _)| page).collect()
        };
        assert_eq!(pages(&s), [Page::Folder, Page::Start]);
        // the tab beside it still shows its folder, and this one its page again
        select_tab(&mut s, 0);
        assert_eq!(s.sides.over.page, Page::Folder);
        select_tab(&mut s, 1);
        assert_eq!(s.sides.over.page, Page::Start);
        // "Back" goes to the folder it was opened from
        crate::update::back(&mut s);
        assert_eq!(
            (s.sides.over.page, s.folder.area.clone()),
            (Page::Folder, AreaId::Home)
        );
        // closed and opened again it is what it was
        new_tab(&mut s, None);
        let at = current(&s);
        close_tab(&mut s, at);
        assert_eq!(s.sides.over.page, Page::Folder);
        reopen_tab(&mut s);
        assert_eq!(s.sides.over.page, Page::Start);
    }

    #[test]
    fn the_last_tab_stays_and_tabs_are_bounded() {
        let mut s = state();
        assert!(close_tab(&mut s, 0).is_empty());
        for _ in 0..MAX_TABS + 4 {
            new_tab(&mut s, None);
        }
        assert_eq!(s.sides.tabs.count(), MAX_TABS);
        for _ in 0..MAX_TABS {
            let at = current(&s);
            close_tab(&mut s, at);
        }
        assert_eq!(s.sides.tabs.count(), 1);
        assert_eq!(s.sides.tabs.closed.len(), MAX_CLOSED);
    }

    #[test]
    fn two_sides_switch_and_copy_across() {
        let mut s = state();
        s.selected = vec!["a.txt".into()];
        // nothing to copy to without a second side, nor into the same folder
        assert!(to_other(&mut s, false).is_empty());
        toggle_dual(&mut s);
        assert!(to_other(&mut s, false).is_empty());
        s.sides.other.as_mut().unwrap().pane.folder = Loc::root(AreaId::Documents);
        let e = to_other(&mut s, true);
        assert!(
            matches!(&e[..], [Effect::Job(JobKind::Move(_, to, Policy::Ask))]
            if to.area == AreaId::Documents)
        );
        new_tab(&mut s, Some(Loc::root(AreaId::Music)));
        switch_side(&mut s);
        assert_eq!(s.folder.area, AreaId::Documents);
        assert_eq!(s.sides.tabs.count(), 1, "each side has its own tabs");
        let d = s.sides.other.as_ref().unwrap();
        assert_eq!(
            (d.pane.folder.area.clone(), d.tabs.count()),
            (AreaId::Music, 2)
        );
        assert!(d.at_start);
        toggle_dual(&mut s);
        assert!(s.sides.other.is_none());
    }
}
