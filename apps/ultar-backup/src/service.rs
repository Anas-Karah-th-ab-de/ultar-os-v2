//! The background program (`ultar-backup --service`, `[service]` of the manifest): it adds a
//! version when one is due ([`crate::plan`]) and the drive is there – at its time, or as soon as
//! the drive is put in again. When nothing was backed up for too long, or a run did not work, the
//! person is told once ([`Note`]; the texts are the shell's, `desk.note.backup.*`).
//!
//! The launcher starts it after a sign-in and ends it before another person's files are put in
//! place (OFFEN-PLAN 1.6): it only ever sees the files of the person in front.

use crate::drive::Meter;
use crate::job::{back_up, now};
use crate::outside::{changed, Known, Outside};
use crate::places::Places;
use crate::store::{Kept, Store};
use crate::vault::Fault;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::notify::{Action, Body, Category, Post, Urgency, OPEN_APP};
use ultar_bus::{Client, ClientOptions, Text, TextArg};
use ultar_i18n::tz;

/// The app's name on the bus and with its notices.
pub const APP_ID: &str = "org.ultar.backup";
/// Longest sleep; changes of the settings and the drives wake it before.
const LONG: i64 = 60 * 60;
/// Pause after a run that did not work.
const AGAIN: i64 = 60 * 60;
/// Pause while the window is at it, and until a drive that was told of is looked for again.
const BUSY: i64 = 60;
/// Pause between two reminders.
const REMIND: i64 = 3 * 24 * 60 * 60;
/// Pause after a drive was put in: its folder is there before it is mounted.
const SETTLE: Duration = Duration::from_secs(3);

/// What the person is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// Nothing was backed up for so many days; connect this drive.
    Overdue(i64, String),
    /// A run did not work.
    Failed(Fault),
}

/// What is to be done at a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// Add a version now.
    pub run: bool,
    /// Remind the person.
    pub remind: Option<Note>,
    /// Then sleep so many seconds.
    pub wait: i64,
}

/// Decides at `now` what is to be done: `there` says whether the drive is there, `rest` until when
/// nothing is tried again, `zone` what the person's clock is ahead of UTC.
pub fn look(kept: &Kept, known: &Known, there: bool, now: i64, rest: i64, zone: i64) -> Look {
    let nothing = Look {
        run: false,
        remind: None,
        wait: LONG,
    };
    if kept.name.is_empty() || !known.settled {
        return nothing;
    }
    let last = kept.last.as_ref().map(|l| l.time);
    let Some(due) = known.plan.due(last, now, zone) else {
        return nothing;
    };
    let from = due.max(rest);
    if there && from <= now {
        return Look {
            run: true,
            ..nothing
        };
    }
    let late = known.plan.overdue(last, now) && now - kept.told >= REMIND;
    let days = last.map_or(0, |last| (now - last) / (24 * 60 * 60));
    Look {
        remind: late.then(|| Note::Overdue(days, kept.drive.clone())),
        wait: match from > now {
            true => (from - now).min(LONG),
            // due, but the drive is away: it wakes the program when it comes
            false if known.drives.is_empty() => LONG,
            // another one is there, or this one is still being mounted
            false => BUSY,
        },
        ..nothing
    }
}

/// The notice for `note`.
pub fn post_for(note: &Note) -> Post {
    let (title, body) = match note {
        Note::Overdue(days, drive) => (
            Text::key("desk.note.backup.overdue").with(TextArg::Number(*days)),
            Text::key("desk.note.backup.connect").with(TextArg::Verbatim(drive.clone())),
        ),
        Note::Failed(fault) => {
            let why = match fault {
                Fault::Full => "desk.note.backup.full",
                _ => "desk.note.backup.why",
            };
            (Text::key("desk.note.backup.failed"), Text::key(why))
        }
    };
    let open = Action {
        id: OPEN_APP.to_owned(),
        label: Text::key("desk.note.backup.open"),
    };
    Post {
        urgency: Urgency::Normal,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title,
        body: Body::Localized(body),
        actions: vec![open],
    }
}

/// The app's data area and the person's areas, as the launcher hands them over.
pub fn at_home() -> (Store, Places) {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let areas = var("ULTAR_AREAS").unwrap_or_else(|| "/areas".into());
    let data = var("HOME").unwrap_or_else(|| "/data".into());
    (Store(PathBuf::from(data)), Places::new(areas))
}

/// Adds a version; what the person is told about it, and until when nothing is tried again.
pub fn run_one(store: &Store, places: &Places, known: &Known) -> (Option<Note>, i64) {
    let before = store.read().failed;
    match back_up(store, places, &known.plan, Arc::new(Meter::default())) {
        Ok(_) => (None, 0),
        Err(Fault::Busy) => (None, now() + BUSY),
        // it was pulled out: it is tried when it comes back
        Err(Fault::Drive | Fault::Stopped) => (None, now() + BUSY),
        Err(fault) => {
            // the same trouble again an hour later is no news
            let news = before.as_deref() != Some(fault.key());
            (news.then_some(Note::Failed(fault)), now() + AGAIN)
        }
    }
}

/// Runs until the bus ends.
pub fn run(bus: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::connect(bus, ClientOptions::named(APP_ID))?;
    let (tick, ticks) = channel();
    let outside = Outside::follow(client.clone(), Some(tick));
    let (store, places) = at_home();
    let mut rest = 0;
    while client.is_connected() {
        let (known, kept, now) = (outside.known(), store.read(), now());
        let there = places.backup(&kept.name).is_some();
        let zone = i64::from(tz::session_offset(now));
        let look = look(&kept, &known, there, now, rest, zone);
        let mut note = look.remind;
        if look.run {
            (note, rest) = run_one(&store, &places, &known);
        } else if note.is_some() {
            let _ = store.change(|k| k.told = now);
        }
        if let Some(note) = note {
            let _ = client.call(&post_for(&note), Duration::from_secs(5));
        }
        if look.run {
            continue;
        }
        let wait = Duration::from_secs(look.wait.unsigned_abs());
        if !changed(&ticks, wait) {
            // nobody tells of changes any more: the bus is gone, or will be
            std::thread::sleep(SETTLE);
        }
        std::thread::sleep(SETTLE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Every, Plan};
    use crate::store::Last;

    const NOW: i64 = 1_798_200_000;
    const DAY: i64 = 24 * 60 * 60;

    fn known(every: Every) -> Known {
        let plan = Plan {
            on: true,
            every,
            ..Plan::default()
        };
        Known {
            plan,
            settled: true,
            ..Known::default()
        }
    }

    fn kept(ago: i64) -> Kept {
        Kept {
            name: "a1".into(),
            drive: "STICK".into(),
            last: Some(Last {
                time: NOW - ago,
                ..Last::default()
            }),
            ..Kept::default()
        }
    }

    #[test]
    fn it_runs_when_a_version_is_due_and_the_drive_is_there() {
        let hour = known(Every::Hour);
        let at = |kept: &Kept, there, rest| look(kept, &hour, there, NOW, rest, 0);
        assert!(at(&kept(3601), true, 0).run);
        assert_eq!(at(&kept(3000), true, 0).wait, 600, "not yet");
        let away = at(&kept(3601), false, 0);
        assert!(!away.run, "no drive");
        assert_eq!(away.wait, LONG, "it sleeps until one comes");
        let mut other = hour.clone();
        other.drives.insert("KAMERA".into(), Default::default());
        assert_eq!(look(&kept(3601), &other, false, NOW, 0, 0).wait, BUSY);
        let resting = at(&kept(3601), true, NOW + 60);
        assert_eq!(
            (resting.run, resting.wait),
            (false, 60),
            "a run just failed"
        );
        // nothing without a backup, before the settings are known, or when it is switched off
        assert!(!at(&Kept::default(), true, 0).run);
        let mut early = hour.clone();
        early.settled = false;
        assert!(!look(&kept(DAY), &early, true, NOW, 0, 0).run);
        let mut off = hour.clone();
        off.plan.on = false;
        assert!(!look(&kept(DAY), &off, true, NOW, 0, 0).run);
    }

    #[test]
    fn it_reminds_when_the_drive_was_away_too_long_but_not_all_the_time() {
        let day = known(Every::Day);
        let late = look(&kept(5 * DAY), &day, false, NOW, 0, 0);
        assert_eq!(late.remind, Some(Note::Overdue(5, "STICK".into())));
        assert_eq!(look(&kept(2 * DAY), &day, false, NOW, 0, 0).remind, None);
        let mut told = kept(5 * DAY);
        told.told = NOW - DAY;
        assert_eq!(look(&told, &day, false, NOW, 0, 0).remind, None);
        told.told = NOW - 4 * DAY;
        assert!(look(&told, &day, false, NOW, 0, 0).remind.is_some());
        // with the drive there it is backed up, not complained about
        let there = look(&kept(5 * DAY), &day, true, NOW, 0, 0);
        assert!(there.run && there.remind.is_none());
    }

    #[test]
    fn the_notices_name_the_days_the_drive_and_the_way_to_the_app() {
        let late = post_for(&Note::Overdue(5, "STICK".into()));
        assert_eq!(late.title.args, [TextArg::Number(5)]);
        let connect = Text::key("desk.note.backup.connect");
        let connect = connect.with(TextArg::Verbatim("STICK".into()));
        assert_eq!(late.body, Body::Localized(connect));
        assert_eq!(late.actions[0].id, OPEN_APP);
        let full = post_for(&Note::Failed(Fault::Full));
        assert_eq!(
            full.body,
            Body::Localized(Text::key("desk.note.backup.full"))
        );
    }
}
