//! qs.output as a page of the quick settings (UI plan §3.4): the outputs in the same sheet,
//! the microphone's level only while something records – watched while the page is open,
//! renewed before its lease ends, stopped when the page goes – and each state in words.
//! Also the notifications grouped by app in the calendar sheet and the labelled actions of
//! the quick settings.

mod common;

use common::*;
use ultar_bus::messages::audio::{AudioState, DeviceKind, DeviceName, MicState, Output};
use ultar_desktop::model::services::Call;
use ultar_desktop::model::{Open, QuickPage};
use ultar_desktop::shell::{Effect, Outcome};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn says(h: &mut Harness, text: &str) -> bool {
    let tr = h.shell.tr.clone();
    let p = h.popup.as_mut().expect("a popup is open");
    p.view
        .ui
        .a11y_tree()
        .iter()
        .any(|n| n.describe(&tr).contains(text))
}

fn has_text(h: &mut Harness, key: &str) -> bool {
    let wanted = h.shell.tr.t(key).into_owned();
    says(h, &wanted)
}

fn sound(h: &mut Harness) {
    h.shell.d.svc.audio = Some(AudioState {
        present: true,
        volume_percent: 40,
        muted: false,
        output: DeviceKind::Speakers.into(),
        output_id: Some("hw0".into()),
        has_volume: true,
    });
    h.shell.d.open = Open::Quick(QuickPage::Sound);
    h.apply(Outcome::surfaces());
}

#[test]
fn the_sound_page_shows_each_state_in_words() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    h.shell.d.open = Open::Quick(QuickPage::Sound);
    h.apply(Outcome::surfaces());
    assert!(
        has_text(&mut h, "desk.reason.no_service"),
        "no audio service"
    );
    sound(&mut h);
    // Before `audio.outputs` answered: the output in use, chosen.
    assert!(h.popup_target(&Target::OutputChoice("hw0".into())));
    assert!(h.popup_target(&Target::Volume));
    assert!(!has_text(&mut h, "desk.sound.mic_in_use"), "nobody records");
    h.shell.d.svc.audio.as_mut().unwrap().present = false;
    h.apply(Outcome::surfaces());
    assert!(has_text(&mut h, "desk.reason.no_audio_device"));
}

/// A device goes by the name it gives itself, one without by who made it and what it is; two
/// that read the same are told apart (OFFEN-PLAN 4.24).
#[test]
fn the_outputs_go_by_their_names() {
    let mut h = Harness::new(Lang::De, ThemeKind::Dark);
    sound(&mut h);
    let monitor = DeviceName {
        kind: DeviceKind::DisplayPort,
        ..DeviceName::called("VX3218")
    };
    let made = DeviceName {
        maker: "Logitech".into(),
        ..DeviceName::from(DeviceKind::UsbHeadset)
    };
    let second = DeviceName {
        number: 2,
        ..made.clone()
    };
    let speakers = DeviceName::from(DeviceKind::Speakers);
    let named = [
        ("hw0", speakers),
        ("bild", monitor),
        ("usb-1", made),
        ("usb-2", second),
    ];
    let outputs = named.map(|(id, name)| Output {
        id: id.into(),
        name,
        active: id == "hw0",
    });
    let tr = h.shell.tr.clone();
    h.shell.d.svc.outputs_said(outputs.to_vec(), &tr);
    h.apply(Outcome::surfaces());
    for name in [
        "Lautsprecher",
        "DisplayPort: VX3218",
        "Logitech USB-Headset 2",
    ] {
        assert!(says(&mut h, name), "{name}");
    }
    assert!(!says(&mut h, "usb-1"), "an id is nobody's name");
}

#[test]
fn the_microphone_level_is_watched_only_while_the_page_shows_a_recording() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    sound(&mut h);
    // Nobody records: nothing watched.
    assert_eq!(h.shell.level_watch(BOARD_MS), None);
    h.shell.d.svc.signs.mic = MicState {
        in_use: true,
        users: vec!["system.calld".into()],
    };
    h.apply(Outcome::surfaces());
    assert!(has_text(&mut h, "desk.sound.mic_in_use"));
    assert!(has_text(&mut h, "desk.sound.mic_waiting"), "no level yet");
    assert_eq!(
        h.shell.level_watch(BOARD_MS),
        Some(Effect::Service(Call::WatchLevel(true)))
    );
    // Within the lease nothing more; before it ends, renewed.
    assert_eq!(h.shell.level_watch(BOARD_MS + 3_000), None);
    assert_eq!(
        h.shell.level_watch(BOARD_MS + 7_000),
        Some(Effect::Service(Call::WatchLevel(true)))
    );
    h.shell.d.svc.more.mic_level = Some(63);
    h.apply(Outcome::surfaces());
    assert!(
        !has_text(&mut h, "desk.sound.mic_waiting"),
        "the level is shown"
    );
    // The page goes: the watch stops, the level is forgotten.
    h.click_popup(Target::QuickBack);
    assert_eq!(
        h.shell.level_watch(BOARD_MS + 8_000),
        Some(Effect::Service(Call::WatchLevel(false)))
    );
    assert_eq!(h.shell.d.svc.more.mic_level, None);
    assert_eq!(h.shell.level_watch(BOARD_MS + 9_000), None);
}

#[test]
fn the_quick_settings_actions_carry_their_names() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    h.shell.d.presence.bus = true;
    h.shell.d.open = Open::Quick(QuickPage::Tiles);
    h.apply(Outcome::surfaces());
    for key in [
        "desk.qs.settings",
        "desk.qs.lock",
        "desk.qs.shot",
        "desk.qs.power",
    ] {
        assert!(has_text(&mut h, key), "{key} is written, not only a symbol");
    }
    h.click_popup(Target::Lock);
    assert_eq!(h.take(), vec![Effect::Lock]);
}

#[test]
fn the_calendar_groups_notifications_by_app() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    board_notes(&mut h.shell.d, Lang::En);
    h.shell.d.open = Open::Calendar;
    h.apply(Outcome::surfaces());
    // One head per app with its name (never its id) and how many.
    let files = h.shell.tr.t("desk.app.files").into_owned();
    assert!(says(&mut h, &files));
    assert!(!says(&mut h, "org.ultar.phone"));
    assert!(h.popup_target(&Target::Dnd) && h.popup_target(&Target::ClearAll));
    h.click_popup(Target::ClearAll);
    assert!(h.shell.d.notes.list().is_empty());
}
