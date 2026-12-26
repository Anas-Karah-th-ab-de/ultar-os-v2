//! Event → state: the whole behaviour of the dialog, without input/output and without a
//! screen. What needs the file system is asked for as an [`Effect`]; its result comes back
//! as a [`Msg`].

use crate::action::{Effect, Msg};
use crate::args::{Mode, Title};
use crate::kind::{arrange, COLUMNS};
use crate::name::{check_name, has_ending, with_ending, NameError, MAX_NAME};
use crate::place::{self, Filter, Kind, Loc, Probe};
use crate::state::{Outcome, Shown, Sort, State};

/// Which entries the folder part shows: the endings asked for (`open`) or those of the
/// chosen format (`save`); folders only when a folder is asked for.
pub fn filter(s: &State) -> Filter {
    Filter {
        folders_only: s.wants_folders(),
        endings: match &s.request.mode {
            Mode::Open(o) => o.endings.clone(),
            Mode::Save(_) => format_endings(s).to_vec(),
        },
    }
}

/// The endings of the chosen format of `save` (none without formats).
pub fn format_endings(s: &State) -> &[String] {
    match &s.request.mode {
        Mode::Save(save) => save
            .formats
            .get(s.naming.format)
            .map_or(&[][..], |f| &f.endings),
        Mode::Open(_) => &[],
    }
}

/// i18n key of the dialog's heading (also the window's title).
pub fn title_key(s: &State) -> &'static str {
    match &s.request.mode {
        Mode::Save(_) => "office-pick.title.save",
        Mode::Open(o) if o.folders => "office-pick.title.folder",
        Mode::Open(o) => match o.title {
            Title::Open => "office-pick.title.open",
            Title::Import => "office-pick.title.import",
            Title::Picture => "office-pick.title.picture",
        },
    }
}

/// i18n key of the main button.
pub fn primary_key(s: &State) -> &'static str {
    match &s.request.mode {
        Mode::Save(_) => "office-pick.save",
        Mode::Open(o) if o.folders => "office-pick.choose",
        Mode::Open(_) => "office-pick.open",
    }
}

/// i18n key of an area's name; `None` for an area the dialog has no word for (its folder
/// name is shown).
pub fn place_key(name: &str) -> Option<&'static str> {
    Some(match name {
        "documents" => "office-pick.place.documents",
        "downloads" => "office-pick.place.downloads",
        "desktop" => "office-pick.place.desktop",
        "home" => "office-pick.place.home",
        "media-pictures" => "office-pick.place.pictures",
        "media-music" => "office-pick.place.music",
        "media-videos" => "office-pick.place.videos",
        "share" => "office-pick.place.share",
        crate::state::DRIVES => "office-pick.place.removable",
        _ => return None,
    })
}

/// `true` while the main button can do something.
pub fn primary_enabled(s: &State) -> bool {
    if s.outcome.is_some() || s.folder.is_none() || s.shown.error.is_some() {
        return false;
    }
    let (folders, files) = (
        s.selected_of(Kind::Folder).len(),
        s.selected_of(Kind::File).len(),
    );
    let fits = |count: usize| count == 1 || (count > 1 && s.is_multiple());
    match &s.request.mode {
        Mode::Save(_) => !s.naming.name.trim().is_empty(),
        Mode::Open(o) if o.folders => folders == 0 || fits(folders),
        // one folder alone is opened; files are handed over
        Mode::Open(_) => (files == 0 && folders == 1) || (folders == 0 && fits(files)),
    }
}

/// Handles one event.
pub fn update(s: &mut State, msg: Msg) -> Vec<Effect> {
    if s.outcome.is_some() {
        return Vec::new();
    }
    match msg {
        Msg::Place(i) if i < s.places.len() => go(s, Loc::root(i)),
        Msg::Place(_) => Vec::new(),
        Msg::Up => crumb(
            s,
            s.folder
                .as_ref()
                .map_or(0, |f| f.parts.len().saturating_sub(1)),
        ),
        Msg::Crumb(depth) => crumb(s, depth),
        Msg::Select(names) => select(s, names),
        Msg::Open(name) => open(s, &name),
        Msg::Sort(column, ascending) => {
            if let Some((_, by)) = COLUMNS.get(column) {
                s.sort = Sort { by: *by, ascending };
                arrange(&mut s.shown.entries, s.sort);
            }
            Vec::new()
        }
        Msg::Primary => primary(s),
        Msg::Cancel => finish(s, Outcome::Cancelled),
        Msg::Escape if s.naming.replace.take().is_some() => Vec::new(),
        Msg::Escape => finish(s, Outcome::Cancelled),
        Msg::Name(text) => {
            s.naming.name = text;
            s.naming.error = None;
            Vec::new()
        }
        Msg::Format(i) => format(s, i),
        Msg::Retry => list(s),
        Msg::Listed(result) => listed(s, result),
        Msg::Probed(name, result) => probed(s, name, result),
        Msg::Replace(yes) => match s.naming.replace.take() {
            Some(name) if yes => saved(s, name),
            _ => Vec::new(),
        },
    }
}

fn finish(s: &mut State, outcome: Outcome) -> Vec<Effect> {
    s.outcome = Some(outcome);
    Vec::new()
}

fn list(s: &mut State) -> Vec<Effect> {
    match s.folder {
        Some(_) => vec![Effect::List],
        None => Vec::new(),
    }
}

/// Shows another folder: nothing of the old one stays.
fn go(s: &mut State, loc: Loc) -> Vec<Effect> {
    s.folder = Some(loc);
    s.shown = Shown::default();
    s.selected.clear();
    s.naming.replace = None;
    vec![Effect::List]
}

/// Goes up to the folder `depth` names below the root (never down).
fn crumb(s: &mut State, depth: usize) -> Vec<Effect> {
    match s.folder.clone() {
        Some(mut loc) if depth < loc.parts.len() => {
            loc.parts.truncate(depth);
            go(s, loc)
        }
        _ => Vec::new(),
    }
}

fn select(s: &mut State, names: Vec<String>) -> Vec<Effect> {
    let mut names: Vec<String> = names.into_iter().filter(|n| s.entry(n).is_some()).collect();
    if !s.is_multiple() {
        names.truncate(1);
    }
    s.selected = names;
    // a file chosen in "Save as" lends its name
    if let (true, [one]) = (s.is_save(), s.selected.as_slice()) {
        if s.entry(one).is_some_and(|e| e.kind == Kind::File) {
            s.naming.name = one.clone();
            s.naming.error = None;
        }
    }
    Vec::new()
}

fn enter(s: &mut State, name: &str) -> Vec<Effect> {
    match s.folder.as_ref().and_then(|f| f.child(name)) {
        Some(loc) => go(s, loc),
        None => Vec::new(),
    }
}

/// Double click or Enter on an entry: a folder is entered, a file is taken.
fn open(s: &mut State, name: &str) -> Vec<Effect> {
    match s.entry(name).map(|e| e.kind) {
        Some(Kind::Folder) => enter(s, name),
        Some(Kind::File) => {
            select(s, vec![name.to_owned()]);
            primary(s)
        }
        None => Vec::new(),
    }
}

fn primary(s: &mut State) -> Vec<Effect> {
    if !primary_enabled(s) {
        return Vec::new();
    }
    let Some(folder) = s.folder.clone() else {
        return Vec::new();
    };
    if s.is_save() {
        return save(s);
    }
    let names =
        |kind| -> Vec<String> { s.selected_of(kind).iter().map(|e| e.name.clone()).collect() };
    let (folders, files) = (names(Kind::Folder), names(Kind::File));
    let locs = |names: &[String]| names.iter().filter_map(|n| folder.child(n)).collect();
    if s.wants_folders() {
        let locs = if folders.is_empty() {
            vec![folder.clone()]
        } else {
            locs(&folders)
        };
        let kind = Kind::Folder;
        return finish(s, Outcome::Opened { kind, locs });
    }
    match folders.first() {
        Some(one) => enter(s, one),
        None => {
            let (kind, locs) = (Kind::File, locs(&files));
            finish(s, Outcome::Opened { kind, locs })
        }
    }
}

/// "Save": the name is checked and completed, then the folder is asked what has it.
fn save(s: &mut State) -> Vec<Effect> {
    let checked = check_name(&s.naming.name).and_then(|name| {
        let full = with_ending(name, format_endings(s));
        if full.len() > MAX_NAME {
            Err(NameError::TooLong)
        } else {
            Ok(full)
        }
    });
    match checked {
        Ok(full) => {
            s.naming.error = None;
            vec![Effect::Probe(full)]
        }
        Err(e) => {
            s.naming.error = Some(e);
            Vec::new()
        }
    }
}

fn probed(s: &mut State, name: String, result: Result<Probe, place::FsError>) -> Vec<Effect> {
    if !s.is_save() {
        return Vec::new();
    }
    match result {
        Ok(Probe::Free) => return saved(s, name),
        Ok(Probe::File) => s.naming.replace = Some(name),
        Ok(Probe::Folder) => s.naming.error = Some(NameError::Folder),
        Ok(Probe::Other) => s.naming.error = Some(NameError::Taken),
        Err(e) => {
            s.shown = Shown {
                error: Some(e),
                ..Shown::default()
            };
            s.selected.clear();
        }
    }
    Vec::new()
}

fn saved(s: &mut State, name: String) -> Vec<Effect> {
    let Some(folder) = s.folder.clone() else {
        return Vec::new();
    };
    let offered = matches!(&s.request.mode, Mode::Save(save) if !save.formats.is_empty());
    let format = offered.then_some(s.naming.format);
    finish(
        s,
        Outcome::Saved {
            folder,
            name,
            format,
        },
    )
}

/// Another format: a name that carried the old format's ending gets the new one, and the
/// folder shows the files of the new format.
fn format(s: &mut State, index: usize) -> Vec<Effect> {
    let Mode::Save(save) = &s.request.mode else {
        return Vec::new();
    };
    let (Some(new), true) = (save.formats.get(index), index != s.naming.format) else {
        return Vec::new();
    };
    let name = s.naming.name.trim();
    let old = format_endings(s).iter().find(|e| has_ending(name, e));
    if let (Some(old), Some(first)) = (old, new.endings.first()) {
        if !new.endings.iter().any(|e| has_ending(name, e)) {
            let stem = &name[..name.len() - old.len() - 1];
            s.naming.name = format!("{stem}.{first}");
        }
    }
    s.naming.format = index;
    s.naming.error = None;
    list(s)
}

fn listed(s: &mut State, result: Result<place::Listing, place::FsError>) -> Vec<Effect> {
    match result {
        Ok(mut l) => {
            if s.lists_drives() {
                // nothing of the person's is on a partition a computer only starts from
                l.entries.retain(|e| !s.drives.starts_from(&e.name));
            }
            arrange(&mut l.entries, s.sort);
            s.shown = Shown {
                entries: l.entries,
                truncated: l.truncated,
                filtered: l.filtered,
                error: None,
            };
            let entries = &s.shown.entries;
            s.selected.retain(|n| entries.iter().any(|e| e.name == *n));
        }
        Err(e) => {
            s.shown = Shown {
                error: Some(e),
                ..Shown::default()
            };
            s.selected.clear();
        }
    }
    Vec::new()
}
