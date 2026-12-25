//! The end of background work: what a finished job or an eject changes (part of
//! [`crate::update`]).

use crate::action::{Command, Effect};
use crate::fs::copy::{Policy, Report};
use crate::fs::FsError;
use crate::fs::Loc;
use crate::model::{Dialog, JobKind, Notice, State};
use crate::update::go;
use std::time::Instant;

/// The notice of a finished job and whether it offers Undo.
fn notice_of_job(kind: &JobKind) -> (&'static str, bool) {
    match kind {
        JobKind::Copy(..) => ("files.notice.copied", true),
        JobKind::Move(..) => ("files.notice.moved", true),
        JobKind::Trash(_) => ("files.notice.trashed", true),
        JobKind::Restore(_) => ("files.notice.restored", false),
        JobKind::Purge(_) => ("files.notice.purged", false),
        JobKind::Empty => ("files.notice.emptied", false),
        JobKind::Undo => ("files.notice.undone", false),
        JobKind::Extract(_) | JobKind::Unlock(..) | JobKind::ExtractOne(..) => {
            ("files.notice.extracted", true)
        }
        JobKind::Pack(..) => ("files.notice.packed", true),
    }
}

/// A job ended: notice with Undo, conflicts asked, failures shown, undo step kept.
pub fn job_done(
    s: &mut State,
    kind: JobKind,
    report: &Report,
    undo: Option<crate::fs::undo::Undo>,
) -> Vec<Effect> {
    s.job = None;
    if let Some(step) = undo {
        s.edit.undo.push(step);
    }
    let n = report.done.len();
    let first = report
        .done
        .first()
        .and_then(|(f, _)| f.name())
        .unwrap_or_default()
        .to_owned();
    let (key, offers_undo) = notice_of_job(&kind);
    // an archive that broke off (not one whose bad entries were only left out) is not
    // "extracted": the dialog below says why; what was whole stays, Undo takes it away
    let unpacks = matches!(
        kind,
        JobKind::Extract(_) | JobKind::Unlock(..) | JobKind::ExtractOne(..)
    );
    let broke_off = unpacks && report.failed.iter().any(|(_, e)| *e == FsError::BadRecord);
    if (n > 0 && !broke_off) || matches!(kind, JobKind::Empty) {
        s.notice = Some(notice(key, n, &first, offers_undo));
    }
    if report.cancelled {
        s.notice = Some(notice(
            "files.notice.cancelled",
            n,
            &first,
            offers_undo && n > 0,
        ));
    }
    s.dialog = question_after(report, kind, unpacks);
    s.selected = report
        .done
        .iter()
        .filter(|(_, to)| to.parent().as_ref() == Some(&s.folder))
        .filter_map(|(_, to)| to.name().map(str::to_owned))
        .collect();
    vec![Effect::Reload]
}

/// What a finished job still has to say or ask: the password again, what to do with the names
/// that are taken, or why something failed.
fn question_after(report: &Report, kind: JobKind, unpacks: bool) -> Option<Dialog> {
    if let Some(again) = ask_again(report, &kind) {
        return Some(again);
    }
    if let Some((_, to)) = report.conflicts.first() {
        let sources = report.conflicts.iter().map(|(f, _)| f.clone()).collect();
        let job = match kind {
            JobKind::Copy(_, dest, _) => JobKind::Copy(sources, dest, Policy::Ask),
            JobKind::Move(_, dest, _) => JobKind::Move(sources, dest, Policy::Ask),
            other => other,
        };
        return Some(Dialog::Conflict(Box::new(job), to.clone()));
    }
    report
        .failed
        .first()
        .map(|(_, e)| if unpacks { e.of_archive() } else { *e })
        .map(|e| Dialog::Failed(e, report.failed.len()))
}

/// A wrong password: the same question again, "Wrong password" under the field (board
/// ArchivePassword) – for the whole archive or the one entry being taken out.
fn ask_again(report: &Report, kind: &JobKind) -> Option<Dialog> {
    let wrong = report
        .failed
        .first()
        .is_some_and(|(_, e)| *e == FsError::WrongPassword);
    match (wrong, kind) {
        (true, JobKind::Unlock(archive, _)) => Some(Dialog::Password(archive.clone(), None, true)),
        (true, JobKind::ExtractOne(archive, path, _, into)) => Some(Dialog::Password(
            archive.clone(),
            Some((path.clone(), into.clone())),
            true,
        )),
        _ => None,
    }
}

/// "Extract" unpacks the one selected archive into a new folder beside it; "Compress" packs
/// the selection into a zip in the folder shown, named after the one item or the folder, and
/// "Pack…" asks for the kind of archive first.
pub(crate) fn archive_command(s: &mut State, cmd: Command, sel: Vec<Loc>) -> Vec<Effect> {
    use crate::fs::archive::{format_of, stem, zip_name, How};
    match (cmd, sel.as_slice()) {
        (Command::Extract, [one]) if one.name().is_some_and(|n| format_of(n).is_some()) => {
            vec![Effect::Unpack(one.clone())]
        }
        (Command::Peek, [one]) if one.name().is_some_and(|n| format_of(n).is_some()) => {
            vec![Effect::Peek(one.clone())]
        }
        (Command::Compress | Command::Pack, [_, ..]) => {
            let (to, shown) = (s.folder.clone(), s.folder.name());
            let folder = shown.map_or_else(|| s.folder.area.dir_name(), str::to_owned);
            if cmd == Command::Compress {
                let name = zip_name(&sel, &folder);
                return vec![Effect::Job(JobKind::Pack(sel, to, name, How::default()))];
            }
            let name = stem(&sel, &folder);
            let question = crate::packing::Packing::new(sel, to, name);
            s.dialog = Some(Dialog::Pack(Box::new(question)));
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// The removable drive whose folder is shown (a built-in disk is never formatted here).
pub(crate) fn drive_shown(s: &State) -> Option<&crate::model::Drive> {
    let shown = s.drives.iter().find(|d| d.area == s.folder.area)?;
    (!shown.internal).then_some(shown)
}

/// "Format…" asks first: everything on the drive is lost.
pub(crate) fn format_command(s: &mut State) {
    if let Some((id, name)) = drive_shown(s).map(|d| (d.id.clone(), d.name.clone())) {
        s.dialog = Some(Dialog::Format(id, name));
    }
}

/// The answer of `volumes.format`: started (the drive leaves the list until it is done and
/// comes back empty) or refused.
pub fn format_started(s: &mut State, id: &str, name: &str, started: bool) -> Vec<Effect> {
    if !started {
        s.notice = Some(notice("files.notice.format_refused", 1, name, false));
        return Vec::new();
    }
    let leave = s
        .drives
        .iter()
        .any(|d| d.id == id && d.area == s.folder.area);
    drive_leaves(s, id);
    s.notice = Some(notice("files.notice.formatting", 1, name, false));
    match (leave, s.places.first().cloned()) {
        (true, Some(home)) => go(s, Loc::root(home)),
        _ => Vec::new(),
    }
}

/// "Eject" beside the drive at `place` – unless that drive has only just moved up there: the
/// second click of a double click would eject it after the one before it.
pub(crate) fn eject(s: &State, place: usize) -> Vec<Effect> {
    let rows = &s.sides.over.rows;
    let drive = s.drives.get(place);
    let drive = drive.filter(|d| rows.stand(&d.id, Instant::now()));
    drive
        .map(|d| Effect::Eject(d.id.clone()))
        .into_iter()
        .collect()
}

/// The drive `id` leaves the list: the rows below it move up.
fn drive_leaves(s: &mut State, id: &str) {
    s.drives.retain(|d| d.id != id);
    let rest = s.drives.iter().map(|d| d.id.clone()).collect();
    s.sides.over.rows.show(rest, Instant::now());
}

/// The answer of `volumes.eject` for the drive `id`.
pub fn ejected(s: &mut State, id: &str, done: Result<bool, FsError>) -> Vec<Effect> {
    match done {
        Ok(true) => {
            let name = s
                .drives
                .iter()
                .find(|d| d.id == id)
                .map(|d| d.name.clone())
                .unwrap_or_default();
            s.notice = Some(notice("files.notice.ejected", 1, &name, false));
            let leave = s
                .drives
                .iter()
                .any(|d| d.id == id && d.area == s.folder.area);
            drive_leaves(s, id);
            match (leave, s.places.first().cloned()) {
                (true, Some(home)) => go(s, Loc::root(home)),
                _ => Vec::new(),
            }
        }
        Ok(false) => {
            s.dialog = Some(Dialog::DriveBusy(id.to_owned()));
            Vec::new()
        }
        Err(e) => {
            s.dialog = Some(Dialog::Failed(e, 1));
            Vec::new()
        }
    }
}

/// A notice about one item (no undo).
pub fn notice_of(key: &'static str, name: &str) -> Notice {
    notice(key, 1, name, false)
}

pub(crate) fn notice(key: &'static str, count: usize, name: &str, undo: bool) -> Notice {
    Notice {
        key,
        count: count as i64,
        name: name.to_owned(),
        undo,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::AreaId;

    #[test]
    fn an_archive_that_broke_off_is_said_to_be_damaged_and_not_extracted() {
        let root = Loc::root(AreaId::Downloads);
        let mut s = State::new(vec![AreaId::Downloads], false, root.clone());
        let archive = root.child("halb.rar").unwrap();
        let report = Report {
            // a folder that was whole before the archive broke off
            done: vec![(archive.clone(), root.child("halb").unwrap())],
            failed: vec![(archive.clone(), FsError::BadRecord)],
            ..Report::default()
        };
        job_done(&mut s, JobKind::Extract(archive.clone()), &report, None);
        assert_eq!(s.dialog, Some(Dialog::Failed(FsError::BadArchive, 1)));
        assert!(s.notice.is_none(), "{:?}", s.notice);
        // a damaged record of the trash is still called that
        job_done(
            &mut s,
            JobKind::Restore(vec!["halb.rar".into()]),
            &report,
            None,
        );
        assert_eq!(s.dialog, Some(Dialog::Failed(FsError::BadRecord, 1)));
    }
}
