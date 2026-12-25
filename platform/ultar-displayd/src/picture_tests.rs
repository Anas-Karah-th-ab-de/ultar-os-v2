//! The picture of each display (`crate::picture`), with the settings and the compositor played.

use super::*;
use crate::icc::tests::plain;
use crate::picture::{Pictures, MANAGEMENT};
use crate::profiles::Store;
use ultar_bus::messages::display_service::{AddProfile, RemoveProfile, PROFILE_OWN};
use ultar_surface::proto::ColourMap;

/// 21.6.2026, noon and evening (UTC).
const NOON: i64 = 20_625 * 86_400 + 12 * 3600;
const EVENING: i64 = NOON + 10 * 3600;
const BRIGHTNESS: &str = "display.d-c0.brightness";
const PROFILE: &str = "display.d-c0.color_profile";

/// What the compositor is told about pictures.
#[derive(Debug, PartialEq)]
enum Told {
    Brightness(u32, u16),
    Colours(u32, Option<Box<ColourMap>>),
}

struct Bench {
    rig: Rig,
    core: Core,
    pictures: Pictures,
    now: i64,
}

impl Bench {
    /// One monitor that has a brightness (30 of 100) and says which colours it has.
    fn new(values: &[(&str, SettingValue)]) -> Bench {
        let (rig, core) = Rig::new();
        let mut known = rig.settings.values.borrow_mut();
        known.insert(BRIGHTNESS.into(), SettingValue::Integer(80));
        rig.settings
            .untouched
            .borrow_mut()
            .insert(BRIGHTNESS.into());
        for (key, value) in values {
            rig.settings.untouched.borrow_mut().remove(*key);
            known.insert((*key).into(), value.clone());
        }
        drop(known);
        let mut bench = Bench {
            rig,
            core,
            pictures: Pictures::new(Store::open(None)),
            now: NOON,
        };
        bench.plug(Some(300));
        bench
    }

    fn plug(&mut self, brightness: Option<u16>) {
        let mut d = details(0, false);
        d.picture.brightness = brightness;
        d.picture.primaries = Some([(696, 328), (271, 707), (154, 61), (320, 337)]);
        self.core.on_details(d);
    }

    fn settle(&mut self) -> Vec<Told> {
        self.rig.settle(&mut self.core, 1_000);
        let ports = self.rig.ports();
        (self.pictures).settle(&mut self.core, 1_000, self.now, &ports);
        let told = self.rig.sent().into_iter().filter_map(|r| match r {
            Request::ConfigureBrightness { output, permille } => {
                Some(Told::Brightness(output.0, permille))
            }
            Request::ConfigureColour { output, map } => Some(Told::Colours(output.0, map)),
            _ => None,
        });
        told.collect()
    }

    /// The same without the greeting of a display that comes: its pictures go out as they are.
    fn news(&mut self) -> Vec<Told> {
        let mut told = self.settle();
        told.retain(|t| *t != Told::Colours(0, None));
        told
    }

    /// The person changes a setting; what the service set before was announced before.
    fn change(&mut self, key: &str, value: SettingValue) {
        let mut known = self.rig.settings.values.borrow_mut();
        let before = known.insert(key.into(), value.clone());
        for value in before.into_iter().chain([value]) {
            self.core.on_announced(key, value, 1_000);
        }
    }

    fn value(&self, key: &str) -> SettingValue {
        self.rig.settings.values.borrow()[key].clone()
    }
}

fn int(v: i64) -> SettingValue {
    SettingValue::Integer(v)
}

fn text(t: &str) -> SettingValue {
    SettingValue::Text(t.into())
}

#[test]
fn a_brightness_nobody_set_is_the_displays_own() {
    let mut b = Bench::new(&[]);
    assert_eq!(b.news(), [], "the display keeps what it has");
    assert_eq!(b.value(BRIGHTNESS), int(30), "and the slider stands there");
    assert_eq!(b.news(), []);
    // the slider moves
    b.change(BRIGHTNESS, int(65));
    assert_eq!(b.news(), [Told::Brightness(0, 650)]);
    assert_eq!(b.news(), []);
}

/// The settings service announces the defaults of a monitor it did not know, and after them what
/// this service set: the monitor's own brightness. In between it flashed to the default.
#[test]
fn what_was_announced_before_the_slider_took_over_moves_nothing() {
    let mut b = Bench::new(&[]);
    assert_eq!(b.news(), []);
    b.core.on_announced(BRIGHTNESS, int(80), 1_000);
    assert_eq!(b.news(), [], "older than what the service set");
    b.core.on_announced(BRIGHTNESS, int(30), 1_010);
    assert_eq!(b.news(), []);
    // from then on another value is the person's
    b.core.on_announced(BRIGHTNESS, int(80), 1_020);
    assert_eq!(b.news(), [Told::Brightness(0, 800)]);
    // its own is never announced: it does not wait for ever
    let mut b = Bench::new(&[]);
    assert_eq!(b.news(), []);
    b.core.on_announced(BRIGHTNESS, int(80), 1_000 + OWN_MS);
    assert_eq!(b.news(), [Told::Brightness(0, 800)]);
}

#[test]
fn a_brightness_that_was_set_is_told_once_and_not_argued_about() {
    let mut b = Bench::new(&[(BRIGHTNESS, int(50))]);
    assert_eq!(b.news(), [Told::Brightness(0, 500)]);
    // the monitor rounds, and later somebody turns its own wheel
    for says in [480, 500, 900] {
        b.plug(Some(says));
        assert_eq!(b.news(), [], "{says}");
    }
    // it leaves and comes back with something else
    b.core.on_removed(OutputId(0));
    assert_eq!(b.news(), []);
    b.plug(Some(900));
    assert_eq!(b.news(), [Told::Brightness(0, 500)]);
    // it comes with just that
    b.core.on_removed(OutputId(0));
    b.news();
    b.plug(Some(500));
    assert_eq!(b.news(), []);
}

#[test]
fn a_display_that_answers_late_or_has_no_brightness() {
    let mut b = Bench::new(&[(BRIGHTNESS, int(50))]);
    b.plug(None);
    assert_eq!(b.news(), []);
    b.change(BRIGHTNESS, int(40));
    assert_eq!(b.news(), [], "nothing to set it with");
    b.plug(Some(300));
    assert_eq!(b.news(), [Told::Brightness(0, 400)]);
}

#[test]
fn a_profile_is_used_when_named_and_gone_when_removed() {
    let mut b = Bench::new(&[(BRIGHTNESS, int(30))]);
    assert_eq!(b.settle(), [Told::Colours(0, None)], "pictures as they are");
    let data = plain().build();
    let id = service::add_profile(&mut b.core, &mut b.pictures, &AddProfile { data })
        .unwrap()
        .id;
    assert_eq!(id, "Test LCD");
    assert_eq!(b.settle(), [], "it is there, and used for nothing yet");
    let offered = b.rig.publish.0.borrow().last().unwrap().outputs[0].clone();
    assert_eq!(offered.profiles, [PROFILE_OWN, "Test LCD"]);
    assert!(offered.brightness);

    b.change(PROFILE, text(&id));
    let told = b.settle();
    assert!(matches!(&told[..], [Told::Colours(0, Some(_))]), "{told:?}");
    assert_eq!(b.settle(), []);
    b.change(PROFILE, text(PROFILE_OWN));
    let own = b.settle();
    assert!(matches!(&own[..], [Told::Colours(0, Some(_))]) && own != told);
    b.change(PROFILE, text(&id));
    assert_eq!(b.settle(), told);

    let ports = b.rig.ports();
    let call = RemoveProfile { id: id.clone() };
    service::remove_profile(&mut b.core, &mut b.pictures, &ports, &call).unwrap();
    assert_eq!(b.settle(), [Told::Colours(0, None)]);
    assert_eq!(b.value(PROFILE), text(""));
    let ports = b.rig.ports();
    let again = service::remove_profile(&mut b.core, &mut b.pictures, &ports, &call);
    assert_eq!(again, Err(code::UNKNOWN_PROFILE));
    // a name nobody knows is automatic
    b.change(PROFILE, text("Gone"));
    assert_eq!(b.settle(), []);
}

/// `colour.management` off: every display shows pictures as they are, until it is on again.
#[test]
fn switched_off_no_profile_is_used() {
    let own = [(BRIGHTNESS, int(30)), (PROFILE, text(PROFILE_OWN))];
    let mut b = Bench::new(&own);
    let told = b.settle();
    assert!(matches!(&told[..], [Told::Colours(0, Some(_))]), "{told:?}");
    b.change(MANAGEMENT, SettingValue::Flag(false));
    assert_eq!(b.settle(), [Told::Colours(0, None)]);
    b.change(MANAGEMENT, SettingValue::Flag(true));
    assert_eq!(b.settle(), told);
    // said at the start already, and the night light still warms
    let night = "display.night_light.";
    let mut b = Bench::new(&[
        (BRIGHTNESS, int(30)),
        (PROFILE, text(PROFILE_OWN)),
        (MANAGEMENT, SettingValue::Flag(false)),
        (&format!("{night}enabled"), SettingValue::Flag(true)),
        (&format!("{night}schedule"), text("always")),
    ]);
    let warm = b.settle();
    assert!(matches!(&warm[..], [Told::Colours(0, Some(_))]) && warm != told);
}

#[test]
fn what_is_no_profile_is_refused_and_changes_nothing() {
    let mut b = Bench::new(&[]);
    b.settle();
    let call = AddProfile {
        data: b"\x89PNG".to_vec(),
    };
    let refused = service::add_profile(&mut b.core, &mut b.pictures, &call);
    assert_eq!(refused, Err(code::NO_PROFILE));
    assert!(b.pictures.profiles().is_empty());
}

#[test]
fn the_night_light_warms_every_display_and_looks_again_in_time() {
    let mut b = Bench::new(&[
        (BRIGHTNESS, int(30)),
        ("display.night_light.enabled", SettingValue::Flag(true)),
    ]);
    b.pictures
        .take("datetime.timezone.name", &text("Europe/Berlin"));
    assert_eq!(b.settle(), [Told::Colours(0, None)], "it is noon");
    let next = b.pictures.next_deadline().expect("waits for the evening");
    assert!(next <= 1_000 + 15 * 60 * 1000, "{next}");
    b.now = EVENING;
    let told = b.settle();
    let [Told::Colours(0, Some(map))] = &told[..] else {
        panic!("{told:?}")
    };
    assert_eq!(map.matrix[0], 65_536, "red stays");
    assert!(map.matrix[8] < map.matrix[4] && map.matrix[4] < 65_536);
    // with a profile both hold
    b.change(PROFILE, text(PROFILE_OWN));
    assert_eq!(b.settle().len(), 1);
    b.change(PROFILE, text(""));
    assert_eq!(b.settle(), told);
    // a new compositor knows nothing yet
    b.pictures.compositor_gone();
    assert_eq!(b.settle(), told);
    b.change("display.night_light.enabled", SettingValue::Flag(false));
    assert_eq!(b.settle(), [Told::Colours(0, None)]);
    assert_eq!(b.pictures.next_deadline(), None, "nothing to wait for");
}

#[test]
fn without_a_display_nothing_wakes_up() {
    let mut b = Bench::new(&[("display.night_light.enabled", SettingValue::Flag(true))]);
    b.settle();
    assert!(b.pictures.next_deadline().is_some());
    b.core.on_removed(OutputId(0));
    b.settle();
    assert_eq!(b.pictures.next_deadline(), None);
}
