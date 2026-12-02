//! Who gets a position or contacts, and what the answer line carries – against test
//! providers (this system has no location service and no contacts store yet).

use super::*;
use crate::android::tests::app;
use ultar_bus::messages::foreign::ANDROID_AVAILABLE;

/// A system on which Android apps can use the position and the contacts.
const WITH: [&str; 2] = ["location", "contacts"];
const NOW: u64 = 1_795_173_021_509;

struct Receiver(Option<Fix>);
impl LocationSource for Receiver {
    fn fix(&self) -> Option<Fix> {
        self.0
    }
}

struct Book(Vec<Contact>);
impl ContactsSource for Book {
    fn contacts(&self) -> Vec<Contact> {
        self.0.clone()
    }
}

fn fix() -> Fix {
    Fix {
        latitude_deg: 36.2021,
        longitude_deg: -37.1343,
        altitude_m: 410.0,
        accuracy_m: Some(8.5),
        speed_mps: 0.0,
        course_deg: 0.0,
        unix_time_ms: NOW - 1000,
    }
}

fn contact(name: &str, number: &str) -> Contact {
    Contact {
        name: name.into(),
        number: number.into(),
    }
}

fn located(record: &AppRecord, once: bool, fix: Option<Fix>) -> String {
    location_answer(record, once, &WITH, Some(&Receiver(fix)), NOW)
}

#[test]
fn only_the_allowed_app_reads_the_position() {
    let mut a = app(&["location"]);
    // nothing decided: a data line never asks and never answers
    assert_eq!(located(&a, false, Some(fix())), "denied");
    // "this time only"
    assert!(located(&a, true, Some(fix())).starts_with("fix "));
    a.apk.android.set("location", true);
    assert_eq!(
        located(&a, false, Some(fix())),
        "fix 36.2021000 -37.1343000 410.0 8.5 0.00 0.0 1795173020509"
    );
    // taken back in the settings: refused at the next line, also with "once" left over
    a.apk.android.set("location", false);
    assert_eq!(located(&a, false, Some(fix())), "denied");
    assert_eq!(located(&a, true, Some(fix())), "denied");
    // another app: not declared in its manifest, or only something else granted
    let mut other = app(&["contacts"]);
    other.apk.android.set("contacts", true);
    assert_eq!(located(&other, true, Some(fix())), "denied");
}

#[test]
fn a_position_is_real_fresh_and_plausible_or_none() {
    let mut a = app(&["location"]);
    a.apk.android.set("location", true);
    assert_eq!(located(&a, false, None), "none");
    let no_accuracy = Fix {
        accuracy_m: None,
        ..fix()
    };
    assert_eq!(
        located(&a, false, Some(no_accuracy)),
        "fix 36.2021000 -37.1343000 410.0 - 0.00 0.0 1795173020509"
    );
    for bad in [
        Fix {
            unix_time_ms: NOW - MAX_FIX_AGE_MS - 1,
            ..fix()
        },
        Fix {
            unix_time_ms: NOW + 60_000,
            ..fix()
        },
        Fix {
            latitude_deg: 91.0,
            ..fix()
        },
        Fix {
            longitude_deg: f64::NAN,
            ..fix()
        },
        Fix {
            altitude_m: f64::INFINITY,
            ..fix()
        },
        Fix {
            speed_mps: -1.0,
            ..fix()
        },
        Fix {
            course_deg: 400.0,
            ..fix()
        },
        Fix {
            accuracy_m: Some(f32::NAN),
            ..fix()
        },
    ] {
        assert_eq!(located(&a, false, Some(bad)), "none", "{bad:?}");
    }
    // every answer is a line the launcher writes back
    assert!(android_answer_ok(&located(&a, false, Some(fix()))));
}

#[test]
fn this_version_of_the_system_hands_out_nothing() {
    let mut a = app(&["location", "contacts"]);
    a.apk.android.set("location", true);
    a.apk.android.set("contacts", true);
    let (receiver, book) = (Receiver(Some(fix())), Book(vec![contact("A", "1")]));
    // the contract's list: neither word is available, even with a provider and a yes
    assert_eq!(
        location_answer(&a, true, &ANDROID_AVAILABLE, Some(&receiver), NOW),
        "denied"
    );
    assert_eq!(
        contacts_answer(&a, true, &ANDROID_AVAILABLE, Some(&book), 0),
        "denied"
    );
    // no provider: nothing to read, whatever the list says
    assert_eq!(location_answer(&a, true, &WITH, None, NOW), "unavailable");
    assert_eq!(contacts_answer(&a, true, &WITH, None, 0), "unavailable");
    let none = Devices::default();
    assert!(none.location.is_none() && none.contacts.is_none());
}

#[test]
fn only_the_allowed_app_reads_the_contacts() {
    let book = Book(vec![contact("أحمد", "+963"), contact("", "112")]);
    let read = |a: &AppRecord, once| contacts_answer(a, once, &WITH, Some(&book), 0);
    let mut a = app(&["contacts"]);
    assert_eq!(read(&a, false), "denied");
    assert_eq!(
        read(&a, true),
        "list end d8a3d8add985d8af 2b393633 - 313132"
    );
    a.apk.android.set("contacts", true);
    assert_eq!(
        read(&a, false),
        "list end d8a3d8add985d8af 2b393633 - 313132"
    );
    a.apk.android.set("contacts", false);
    assert_eq!(read(&a, false), "denied");
    assert_eq!(read(&a, true), "denied");
    let mut other = app(&["location"]);
    other.apk.android.set("location", true);
    assert_eq!(read(&other, true), "denied");
}

fn unhex(hex: &str) -> String {
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn contacts_come_in_pages_that_fit_a_line_and_lose_nobody() {
    let mut a = app(&["contacts"]);
    a.apk.android.set("contacts", true);
    let mut people: Vec<Contact> = (0..300)
        .map(|i| {
            contact(
                &format!("شخص {i} {}", "ن".repeat(i % 60)),
                &format!("+9{i}"),
            )
        })
        .collect();
    people.insert(7, contact("no number", " "));
    people.insert(9, contact("line\nbreak\u{1b}", "5\n5"));
    let book = Book(people.clone());
    let (mut offset, mut seen, mut pages) = (0u32, Vec::new(), 0);
    loop {
        let line = contacts_answer(&a, false, &WITH, Some(&book), offset);
        assert!(android_answer_ok(&line), "{line:?}");
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words[0], "list");
        for pair in words[2..].chunks(2) {
            let name = if pair[0] == "-" {
                String::new()
            } else {
                unhex(pair[0])
            };
            assert!(name.len() <= MAX_NAME_BYTES);
            seen.push((name, unhex(pair[1])));
        }
        pages += 1;
        if words[1] == "end" {
            break;
        }
        let next: u32 = words[1].parse().unwrap();
        assert!(next > offset, "every page moves on");
        offset = next;
    }
    assert!(pages > 1);
    assert_eq!(seen.len(), 301, "everyone with a number, once");
    assert_eq!(
        seen[0],
        (people[0].name.trim().to_owned(), "+90".to_owned())
    );
    assert!(seen.contains(&("linebreak".to_owned(), "55".to_owned())));
    assert!(!seen.iter().any(|(n, _)| n == "no number"));
    // past the end: an empty last page, never a panic
    assert_eq!(
        contacts_answer(&a, false, &WITH, Some(&book), 999_999),
        "list end"
    );
    // an app is never handed more than the limit
    let many = Book(vec![contact("x", "1"); MAX_CONTACTS + 50]);
    let at = (MAX_CONTACTS - 1) as u32;
    assert_eq!(
        contacts_answer(&a, false, &WITH, Some(&many), at),
        "list end 78 31"
    );
}

#[test]
fn the_camera_list_names_exactly_the_apps_the_person_allowed() {
    use crate::state::State;
    let named = |id: &str, declared: &[&str]| {
        let mut a = app(declared);
        a.id = id.into();
        a
    };
    let mut yes = named("foreign.apk-scan", &["camera"]);
    yes.apk.android.set("camera", true);
    let mut no = named("foreign.apk-chat", &["camera"]);
    no.apk.android.set("camera", false);
    let undecided = named("foreign.apk-new", &["camera"]);
    // a grant that the manifest does not carry (a damaged state file) counts for nothing
    let mut forged = named("foreign.apk-forged", &["notifications"]);
    forged.apk.android.granted.push("camera".into());
    // an app of another kind never films through this list
    let mut linux = named("foreign.deb-cheese", &["camera"]);
    linux.source = "deb".into();
    linux.apk.android.set("camera", true);
    let mut state = State {
        apps: vec![yes, no, undecided, forged, linux],
    };
    assert_eq!(state.cameras(&[]).apps, vec!["foreign.apk-scan"]);
    // "this time only" counts while that app runs – for an app that declares the camera
    // and has no stored answer, never against a stored refusal or for another kind of app
    let once = [
        "foreign.apk-new",
        "foreign.apk-chat",
        "foreign.apk-forged",
        "foreign.deb-cheese",
    ];
    assert_eq!(
        state.cameras(&once).apps,
        vec!["foreign.apk-scan", "foreign.apk-new"]
    );
    // taken back in the settings: gone from the list at once
    state.apps[0].apk.android.set("camera", false);
    assert!(state.cameras(&[]).apps.is_empty());
}

#[test]
fn the_camera_line_calls_the_camera_service_only_for_an_allowed_app() {
    let with = ["camera"];
    let called = std::cell::Cell::new(0);
    let door = |answer: Option<bool>| {
        let called = &called;
        move || {
            called.set(called.get() + 1);
            answer
        }
    };
    let mut a = app(&["camera"]);
    // nothing decided, refused, not declared, not available: the service is never called
    assert_eq!(camera_answer(&a, false, &with, door(Some(true))), "denied");
    a.apk.android.set("camera", false);
    assert_eq!(camera_answer(&a, true, &with, door(Some(true))), "denied");
    let quiet = app(&["notifications"]);
    assert_eq!(
        camera_answer(&quiet, true, &with, door(Some(true))),
        "denied"
    );
    let mut a = app(&["camera"]);
    a.apk.android.set("camera", true);
    // a system without the camera for Android apps: refused like everything unreachable
    assert_eq!(camera_answer(&a, false, &[], door(Some(true))), "denied");
    assert_eq!(called.get(), 0);
    // allowed (stored, or this time only): ready, no camera, or no camera service
    assert_eq!(camera_answer(&a, false, &with, door(Some(true))), "ready");
    assert_eq!(camera_answer(&a, false, &with, door(Some(false))), "none");
    assert_eq!(camera_answer(&a, false, &with, door(None)), "unavailable");
    let fresh = app(&["camera"]);
    assert_eq!(
        camera_answer(&fresh, true, &with, door(Some(true))),
        "ready"
    );
    assert_eq!(called.get(), 4);
    // how many cameras: for an app that declares the camera, without asking anybody
    assert_eq!(cameras_answer(&a, &with, true), "count 1");
    assert_eq!(cameras_answer(&a, &with, false), "count 0", "no camera");
    assert_eq!(
        cameras_answer(&a, &[], true),
        "count 0",
        "not for Android apps"
    );
    assert_eq!(
        cameras_answer(&quiet, &with, true),
        "count 0",
        "not declared"
    );
    assert_eq!(
        called.get(),
        4,
        "and the camera service is not called for it"
    );
    // the contract's list has the camera
    assert_eq!(
        camera_answer(&a, false, &ANDROID_AVAILABLE, door(Some(true))),
        "ready"
    );
}
