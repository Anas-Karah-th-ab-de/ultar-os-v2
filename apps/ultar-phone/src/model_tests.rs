use super::*;
use ultar_bus::messages::call::{Direction, Lines, Media};

fn ready() -> CallState {
    CallState {
        lines: Lines {
            cellular: Cellular::Ready,
            sims: vec![1],
            ultar: Ultar::Ready,
            own_number: Some("UOS-1111-2222".into()),
        },
        ..CallState::default()
    }
}

fn call(id: u32, phase: Phase) -> CallInfo {
    CallInfo {
        id,
        way: Way::Ultar,
        direction: Direction::Incoming,
        number: "UOS-4821-7730".into(),
        name: Some("ليلى حداد".into()),
        phase,
        media: Media::default(),
        encrypted: true,
        active_since_ms: Some(1000),
        safety: None,
        key_changed: false,
    }
}

#[test]
fn digits_are_ascii_and_ultar_numbers_are_grouped() {
    assert_eq!(ascii_digit('٣'), Some('3'));
    assert_eq!(ascii_digit('۷'), Some('7'));
    assert_eq!(ascii_digit('a'), None);
    let mut m = Model::default();
    m.set_state(ready(), 0);
    assert_eq!(m.current_way(), Way::Ultar);
    for k in "48217730".chars() {
        assert!(m.push_key(k));
    }
    assert_eq!(m.digits, "4821-7730");
    assert!(!m.push_key('9'), "Ultar numbers have 8 digits");
    assert!(!m.push_key('*'));
    assert_eq!(m.number(), "UOS-4821-7730");
    assert!(m.backspace());
    assert!(m.backspace());
    assert!(m.backspace());
    assert!(m.backspace());
    assert_eq!(m.digits, "4821", "the dash goes with the digit behind it");
    m.set_typed("UOS-٤٨٢١٧٧");
    assert_eq!(m.digits, "4821-77");
    m.choose_way(Way::Cellular(1));
    assert_eq!(m.number(), "4821-77".replace('-', ""));
    assert!(m.push_key('*') && m.push_key('#') && m.push_key('+'));
    m.digits.clear();
    assert!(!m.backspace());
}

#[test]
fn default_way_follows_the_account() {
    let mut m = Model::default();
    let mut st = ready();
    st.lines.ultar = Ultar::SignedOut;
    m.set_state(st, 0);
    assert_eq!(m.current_way(), Way::Cellular(1));
    assert_eq!(m.cellular_way(), Way::Cellular(1));
}

#[test]
fn screens_follow_the_calls() {
    let mut m = Model::default();
    m.set_state(ready(), 0);
    assert_eq!(m.screen(), Screen::Dial);
    let mut st = ready();
    st.calls = vec![call(1, Phase::Ringing)];
    m.set_state(st.clone(), 0);
    assert_eq!(m.screen(), Screen::Incoming(1));
    st.calls = vec![call(1, Phase::Held), call(2, Phase::Waiting)];
    m.set_state(st.clone(), 0);
    assert_eq!(m.screen(), Screen::InCall(1));
    assert_eq!(m.other_call(1).map(|c| c.id), Some(2));
    st.calls = vec![call(1, Phase::Held), call(2, Phase::Active)];
    m.set_state(st, 0);
    assert_eq!(m.screen(), Screen::InCall(2));
}

#[test]
fn availability_and_emergency_calls() {
    let mut m = Model::default();
    let mut st = ready();
    m.set_state(st.clone(), 0);
    assert!(!m.can_call(), "nothing typed");
    m.push_key('1');
    assert!(m.can_call() && m.can_video());
    m.choose_way(Way::Cellular(1));
    assert!(!m.can_video(), "no video on the mobile network");
    for (state, why) in [
        (Cellular::NoSim, Failure::NoSim),
        (Cellular::Airplane, Failure::Airplane),
        (Cellular::NoNetwork, Failure::NoNetwork),
        (Cellular::EmergencyOnly, Failure::EmergencyOnly),
    ] {
        st.lines.cellular = state;
        m.set_state(st.clone(), 0);
        assert_eq!(m.way_problem(Way::Cellular(1)), Some(why));
        m.set_typed("0933");
        assert!(!m.can_call());
        m.set_typed("112");
        assert!(m.can_call(), "emergency calls work in {state:?}");
    }
    st.lines.cellular = Cellular::NoModem;
    m.set_state(st.clone(), 0);
    assert!(!m.cellular_selectable() && !m.can_call());
    st.lines.ultar = Ultar::Offline;
    m.set_state(st, 0);
    assert_eq!(m.way_problem(Way::Ultar), Some(Failure::Offline));
}

#[test]
fn duration_ended_notice_and_suggestion() {
    let mut m = Model::default();
    let mut st = ready();
    st.calls = vec![call(1, Phase::Active)];
    st.clock_ms = 61_000;
    m.set_state(st.clone(), 5_000);
    m.now_ms = 8_000;
    assert_eq!(m.duration_s(&st.calls[0]), 63);
    assert_eq!(format_duration(63), "01:03");
    assert_eq!(format_duration(3723), "1:02:03");
    assert_eq!(m.ended(), None);
    st.calls.clear();
    st.ended = Some(call(1, Phase::Ended(End::Busy)));
    m.set_state(st.clone(), 0);
    assert!(m.ended().is_some());
    m.dismissed = Some(1);
    assert!(m.ended().is_none());
    st.ended = Some(call(2, Phase::Ended(End::Blocked)));
    m.set_state(st, 0);
    assert!(m.ended().is_none(), "blocked calls are not announced");
    m.log = vec![LogEntry {
        id: 1,
        way: Way::Ultar,
        direction: Direction::Incoming,
        missed: true,
        number: "UOS-4821-7730".into(),
        name: Some("ليلى حداد".into()),
        when_s: 0,
    }];
    m.set_typed("4821");
    assert_eq!(m.suggestion(), Some(("ليلى حداد", "UOS-4821-7730")));
    m.filter = Filter::Missed;
    assert_eq!(m.entries().len(), 1);
    m.set_typed("9");
    assert!(m.suggestion().is_none());
}

#[test]
fn share_dialog_closes_when_its_call_is_gone() {
    let mut m = Model {
        dialog: Some(Dialog::Share(7)),
        keypad: Some("1".into()),
        ..Model::default()
    };
    m.set_state(ready(), 0);
    assert_eq!(m.dialog, None);
    assert!(m.keypad.is_none());
}

fn contact(id: u64, name: &str, number: &str) -> ultar_bus::messages::contacts::Contact {
    ultar_bus::messages::contacts::Contact {
        id,
        name: name.into(),
        number: number.into(),
    }
}

fn entry(id: u32, name: Option<&str>, number: &str, way: Way) -> LogEntry {
    LogEntry {
        id,
        way,
        direction: Direction::Incoming,
        missed: false,
        number: number.into(),
        name: name.map(str::to_owned),
        when_s: 0,
    }
}

#[test]
fn a_number_the_person_knows_shows_its_name() {
    let mut m = Model::default();
    let mut st = ready();
    st.calls = vec![call(1, Phase::Ringing)];
    st.calls[0].number = "+963 944 000 111".into();
    st.calls[0].name = None;
    m.set_state(st, 0);
    m.log = vec![
        entry(1, None, "UOS-2290-1184", Way::Ultar),
        entry(
            2,
            Some("as the service says"),
            "0944000111",
            Way::Cellular(1),
        ),
    ];
    // no contacts: numbers stay numbers
    let ringing = m.call(1).unwrap().clone();
    assert_eq!(m.who(&ringing), "+963 944 000 111");
    assert_eq!(m.entry_name(&m.log[0]), None);
    m.book.list = vec![
        contact(1, "Badr", "+963944000111"),
        contact(2, "منى", "UOS-2290-1184"),
        contact(3, "Other", "0944 000 111"),
    ];
    // the same number, written with or without spaces
    assert_eq!(m.who(&ringing), "Badr");
    assert_eq!(m.call_name(&ringing), Some("Badr"));
    assert_eq!(m.entry_name(&m.log[0]), Some("منى"));
    // a name the call service gave wins
    assert_eq!(m.entry_name(&m.log[1]), Some("as the service says"));
    // removed from the contacts: a number again
    m.book.list.clear();
    assert_eq!(m.who(&ringing), "+963 944 000 111");
}

#[test]
fn contacts_are_suggested_for_the_typed_digits() {
    let mut m = Model::default();
    m.set_state(ready(), 0);
    m.book.list = vec![
        contact(1, "Badr", "+963944000111"),
        contact(2, "منى", "UOS-2290-1184"),
    ];
    m.log = vec![entry(1, None, "UOS-2290-1184", Way::Ultar)];
    // a history entry of this way first, named by the contacts …
    m.choose_way(Way::Ultar);
    m.set_typed("2290");
    assert_eq!(m.suggestion(), Some(("منى", "UOS-2290-1184")));
    // … else a contact of this way whose number holds the typed digits
    m.log.clear();
    assert_eq!(m.suggestion(), Some(("منى", "UOS-2290-1184")));
    m.choose_way(Way::Cellular(1));
    m.set_typed("944000");
    assert_eq!(m.suggestion(), Some(("Badr", "+963944000111")));
    m.set_typed("2290");
    assert!(
        m.suggestion().is_none(),
        "an Ultar number is not suggested on the SIM"
    );
}

fn dial_ready(way: Way) -> Model {
    let mut m = Model::default();
    m.set_state(ready(), 0);
    m.choose_way(way);
    m
}

#[test]
fn star_hash_06_hash_opens_the_device_identity_on_both_ways() {
    for way in [Way::Ultar, Way::Cellular(1)] {
        let mut m = dial_ready(way);
        for k in "*#06".chars() {
            m.push_key(k);
            assert!(m.dialog.is_none(), "{way:?}: not before the last key");
        }
        assert!(m.push_key('#'));
        assert!(matches!(m.dialog, Some(Dialog::DeviceIds(_))), "{way:?}");
        assert!(m.digits.is_empty(), "{way:?}: the field is emptied");
        assert!(!m.can_call(), "{way:?}: nothing left to dial");
    }
}

#[test]
fn star_hash_06_hash_typed_or_in_arabic_digits_opens_it_too() {
    let mut m = dial_ready(Way::Cellular(1));
    m.set_typed("*#٠٦#");
    assert!(matches!(m.dialog, Some(Dialog::DeviceIds(_))));
    assert!(m.digits.is_empty());
    let mut m = dial_ready(Way::Ultar);
    m.set_typed("*#06#");
    assert!(matches!(m.dialog, Some(Dialog::DeviceIds(_))));
}

#[test]
fn star_hash_06_hash_only_counts_in_an_empty_field() {
    let mut m = dial_ready(Way::Cellular(1));
    for k in "1*#06#".chars() {
        m.push_key(k);
    }
    assert!(m.dialog.is_none());
    assert_eq!(m.digits, "1*#06#");

    // the keys typed before a call was dialled do not count afterwards
    let mut m = dial_ready(Way::Ultar);
    for k in "*#".chars() {
        m.push_key(k);
    }
    m.clear_number();
    for k in "06#".chars() {
        m.push_key(k);
    }
    assert!(m.dialog.is_none());
    assert_eq!(m.digits, "06");

    // a backspace takes the key back
    let mut m = dial_ready(Way::Cellular(1));
    for k in "*#07".chars() {
        m.push_key(k);
    }
    m.backspace();
    for k in "6#".chars() {
        m.push_key(k);
    }
    assert!(matches!(m.dialog, Some(Dialog::DeviceIds(_))));
}
