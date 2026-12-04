//! `appearance.theme.effective`: the theme in effect, derived from `appearance.theme` and,
//! for `auto`, from the time of day (UI plan B3).

use super::super::derived::RECHECK;
use super::super::testkit::*;
use super::super::*;
use crate::clock::ManualWallClock;
use crate::value::Value;
use ultar_look::keys::{THEME, THEME_EFFECTIVE};

/// 2026-12-04 10:00 UTC: day in Damascus (13:00) and in UTC.
const MORNING: i64 = 1_796_378_400;
/// 2026-12-04 22:00 UTC: night in Damascus (01:00) and in UTC.
const NIGHT: i64 = MORNING + 12 * 3600;
/// 2026-12-04 17:00 UTC: night in Damascus (20:00), day in UTC.
const EVENING: i64 = MORNING + 7 * 3600;

fn effective(core: &Core) -> Value {
    core.get(THEME_EFFECTIVE).unwrap()
}

fn effective_events(core: &mut Core) -> Vec<Event> {
    let events = core.take_events();
    events
        .into_iter()
        .filter(|e| matches!(e, Event::Changed { key, .. } if key == THEME_EFFECTIVE))
        .collect()
}

fn core_at(kit: &Kit, unix: i64) -> (Core, ManualWallClock) {
    let wall = ManualWallClock::at(unix);
    let mut core = kit.open();
    core.set_wall_clock(Arc::new(wall.clone()));
    core.take_events();
    (core, wall)
}

#[test]
fn the_effect_follows_a_fixed_choice_and_is_announced() {
    let kit = Kit::new("derived-fixed");
    let (mut core, _) = core_at(&kit, NIGHT);
    assert_eq!(effective(&core), Value::text("dark"), "the standard");
    core.set(&user(), THEME, Value::text("light")).unwrap();
    assert_eq!(effective(&core), Value::text("light"));
    assert_eq!(
        core.take_events(),
        [
            changed(THEME, Value::text("light")),
            changed(THEME_EFFECTIVE, Value::text("light")),
        ],
        "the choice first, then the effect"
    );
    core.reset(&user(), THEME).unwrap();
    assert_eq!(effective(&core), Value::text("dark"));
    assert_eq!(
        effective_events(&mut core),
        [changed(THEME_EFFECTIVE, Value::text("dark"))]
    );
    assert_eq!(core.derived_due(), None, "no time check without auto");
}

#[test]
fn auto_is_light_by_day_and_dark_by_night() {
    let kit = Kit::new("derived-auto");
    let (mut core, wall) = core_at(&kit, MORNING);
    core.set(&user(), THEME, Value::text("light")).unwrap();
    core.take_events();
    // light -> auto in the morning: still light, nothing to announce
    core.set(&user(), THEME, Value::text("auto")).unwrap();
    assert_eq!(effective(&core), Value::text("light"));
    assert!(effective_events(&mut core).is_empty());
    // the evening comes: the next look at the time turns it dark
    wall.set(NIGHT);
    let due = core.next_deadline().unwrap();
    assert!(due <= RECHECK, "auto looks at the time every minute");
    kit.clock.advance(RECHECK);
    core.tick().unwrap();
    assert_eq!(effective(&core), Value::text("dark"));
    assert_eq!(
        effective_events(&mut core),
        [changed(THEME_EFFECTIVE, Value::text("dark"))]
    );
    // nothing changes while the night lasts
    kit.clock.advance(RECHECK);
    core.tick().unwrap();
    assert!(effective_events(&mut core).is_empty());
    // auto -> dark at night: the same theme, no announcement, no more looks at the time
    core.set(&user(), THEME, Value::text("dark")).unwrap();
    assert!(effective_events(&mut core).is_empty());
    assert_eq!(core.derived_due(), None);
}

#[test]
fn auto_reads_the_time_in_the_chosen_zone() {
    let kit = Kit::new("derived-zone");
    let (mut core, _) = core_at(&kit, EVENING);
    core.set(&user(), THEME, Value::text("auto")).unwrap();
    assert_eq!(effective(&core), Value::text("dark"), "20:00 in Damascus");
    core.set(&admin(), "datetime.timezone.name", Value::text("Etc/UTC"))
        .unwrap();
    assert_eq!(effective(&core), Value::text("light"), "17:00 in UTC");
}

#[test]
fn the_effect_is_read_only_unlisted_and_never_stored() {
    let kit = Kit::new("derived-readonly");
    let (mut core, _) = core_at(&kit, NIGHT);
    assert!(core
        .set(&admin(), THEME_EFFECTIVE, Value::text("light"))
        .is_err());
    assert!(core.reset(&admin(), THEME_EFFECTIVE).is_err());
    let listed = core.list(&admin(), Some("appearance")).unwrap();
    assert!(listed
        .iter()
        .flat_map(|p| p.items.iter())
        .all(|i| i.key != THEME_EFFECTIVE));
    core.set(&user(), THEME, Value::text("light")).unwrap();
    core.flush().unwrap();
    drop(core);
    // after a restart the effect is derived again from the stored choice
    let (core, _) = core_at(&kit, NIGHT);
    assert_eq!(effective(&core), Value::text("light"));
}
