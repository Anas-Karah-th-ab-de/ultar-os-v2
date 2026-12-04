//! Settings › Sound can be used (plan UI-UMBAU B11, scenario S13 part): choose the output
//! (two sound cards), volume and mute, choose the microphone - each sends the message of the
//! sound service's contract; a device without sound card shows no control.

mod common;

use common::*;
use ultar_bus::messages::audio::{AudioState, Output};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

fn out(id: &str, name: &str, active: bool) -> Output {
    Output {
        id: id.into(),
        name: name.into(),
        active,
    }
}

fn world() -> Shared {
    let world = board_world(1, true);
    {
        let mut w = world.borrow_mut();
        w.audio = Some(AudioState {
            present: true,
            volume_percent: 40,
            muted: false,
            output_name: "HDA Intel PCH".into(),
            output_id: Some("card0".into()),
            has_volume: true,
        });
        w.system.connect.outputs = Some(vec![
            out("card0", "HDA Intel PCH", true),
            out("card1", "USB Audio", false),
        ]);
        w.system.connect.inputs = Some(vec![
            out("mic0", "HDA Intel PCH", true),
            out("mic1", "USB Audio", false),
        ]);
    }
    world
}

fn open(world: &Shared) -> App {
    app(
        world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1024.0, 768.0),
        "sound",
    )
}

fn last(world: &Shared) -> String {
    log(world).last().cloned().unwrap_or_default()
}

fn choose_next(app: &mut App, act: Act) {
    let n = app
        .view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"));
    click(app, n);
    assert!(app.ui.is_open(n), "{act:?} opens its list");
    key(app, Key::ArrowDown);
    key(app, Key::Enter);
}

#[test]
fn s13_choose_the_output_volume_mute_and_microphone() {
    let world = world();
    let mut app = open(&world);
    choose_next(&mut app, Act::SoundOutput);
    assert_eq!(last(&world), "audio.set_output card1");
    let mute = app.view.node(Act::SoundMute).expect("mute");
    click(&mut app, mute);
    assert_eq!(last(&world), "audio.set_mute true");
    let volume = app.view.node(Act::SoundVolume).expect("volume");
    app.ui.focus(volume).expect("focus");
    key(&mut app, Key::ArrowUp);
    assert!(
        last(&world).starts_with("audio.set_volume 4"),
        "{}",
        last(&world)
    );
    choose_next(&mut app, Act::SoundInput);
    assert_eq!(last(&world), "audio.set_input mic1");
}

#[test]
fn without_a_sound_card_no_control_is_shown() {
    let world = world();
    world.borrow_mut().audio = Some(AudioState::default());
    let app = open(&world);
    for act in [
        Act::SoundOutput,
        Act::SoundVolume,
        Act::SoundMute,
        Act::SoundInput,
    ] {
        assert!(app.view.node(act).is_none(), "{act:?} without sound card");
    }
}
