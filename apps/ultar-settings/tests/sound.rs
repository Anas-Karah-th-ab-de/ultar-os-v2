//! Settings › Sound can be used (plan UI-UMBAU B11, scenario S13 part): choose the output
//! (two sound cards), volume and mute, choose the microphone - each sends the message of the
//! sound service's contract; the microphone's level is watched and drawn while the page is
//! open; each app that plays has its own volume; a device without sound card shows no control.

mod common;

use common::*;
use std::time::{Duration, Instant};
use ultar_bus::messages::audio::{
    AppVolume, AudioState, DeviceKind, DeviceName, InputsReply, Output,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Role;
use ultar_ui::widgets::Label;

fn out(id: &str, name: &str, active: bool) -> Output {
    Output {
        id: id.into(),
        name: DeviceName::called(name),
        active,
    }
}

/// Microphones of which nobody chose the one in use, or somebody did.
fn mics(inputs: Vec<Output>, automatic: bool) -> Option<InputsReply> {
    Some(InputsReply { inputs, automatic })
}

fn world() -> Shared {
    let world = board_world(1, true);
    {
        let mut w = world.borrow_mut();
        w.audio = Some(AudioState {
            present: true,
            volume_percent: 40,
            muted: false,
            output: DeviceName::called("HDA Intel PCH"),
            output_id: Some("card0".into()),
            has_volume: true,
        });
        w.system.connect.outputs = Some(vec![
            out("card0", "HDA Intel PCH", true),
            out("card1", "USB Audio", false),
        ]);
        let inputs = vec![
            out("mic0", "HDA Intel PCH", true),
            out("mic1", "USB Audio", false),
        ];
        w.system.connect.inputs = mics(inputs, false);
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

/// A headset plugged in while the page is open is offered at once, and gone when it is pulled out
/// (the page offered no choice until it was opened again).
#[test]
fn a_headset_plugged_in_while_the_page_is_open_is_offered() {
    let world = world();
    let one = |id: &str| vec![out(id, "HDA Intel PCH", true)];
    world.borrow_mut().system.connect.outputs = Some(one("card0"));
    world.borrow_mut().system.connect.inputs = mics(one("mic0"), false);
    let mut app = open(&world);
    assert!(
        app.view.node(Act::SoundOutput).is_none(),
        "nothing to choose"
    );
    let mut both = one("card0");
    both.push(out("usb0", "Jabra Link 380", false));
    world.borrow_mut().system.connect.outputs = Some(both.clone());
    app.poll().unwrap();
    choose_next(&mut app, Act::SoundOutput);
    assert_eq!(last(&world), "audio.set_output usb0");
    world.borrow_mut().system.connect.outputs = Some(one("card0"));
    app.poll().unwrap();
    assert!(app.view.node(Act::SoundOutput).is_none(), "pulled out");
    // the same for a microphone
    world.borrow_mut().system.connect.inputs = mics(both, false);
    app.poll().unwrap();
    choose_next(&mut app, Act::SoundInput);
    assert!(
        last(&world).starts_with("audio.set_input"),
        "{}",
        last(&world)
    );
}

/// "Automatic" is what the list says as long as nobody chose, and it names the one it took; every
/// device goes by its name in the language of the page (the list said "USB Audio 0", and showed
/// the microphone in use as if somebody had chosen it).
#[test]
fn the_microphones_go_by_their_names_and_automatic_says_which_one_it_is() {
    let world = world();
    let of = |id: &str, kind, active| Output {
        name: DeviceName {
            maker: "Logitech".into(),
            ..DeviceName::from(kind)
        },
        ..out(id, "", active)
    };
    let two = vec![
        out("card0", "", false),
        of("cam", DeviceKind::UsbMicrophone, true),
    ];
    world.borrow_mut().system.connect.inputs = mics(two, true);
    let size = content_size(1024.0, 768.0);
    let mut app = app(&world, Lang::De, ThemeKind::Dark, size, "sound");
    let mic = Act::SoundInput;
    assert_eq!(chosen(&mut app, mic), "Automatisch (Logitech USB-Mikrofon)");
    choose_next(&mut app, mic);
    choose_next(&mut app, mic);
    assert_eq!(last(&world), "audio.set_input cam");
    assert_eq!(chosen(&mut app, mic), "Logitech USB-Mikrofon");
}

/// A monitor that plays goes by the name it gives itself, behind its plug (OFFEN-PLAN 4.12).
#[test]
fn a_monitor_goes_by_the_name_it_gives_itself() {
    let world = world();
    let monitor = DeviceName {
        kind: DeviceKind::DisplayPort,
        ..DeviceName::called("VX3218")
    };
    let named = |id: &str, name: &DeviceName, active| Output {
        name: name.clone(),
        ..out(id, "", active)
    };
    let socket = DeviceName::from(DeviceKind::Headphones);
    {
        let mut w = world.borrow_mut();
        let two = vec![
            named("bild", &monitor, true),
            named("card0", &socket, false),
        ];
        w.system.connect.outputs = Some(two);
        w.audio = w.audio.take().map(|a| AudioState {
            output: monitor,
            output_id: Some("bild".into()),
            ..a
        });
    }
    let size = content_size(1024.0, 768.0);
    let mut app = app(&world, Lang::De, ThemeKind::Dark, size, "sound");
    let output = Act::SoundOutput;
    assert_eq!(chosen(&mut app, output), "DisplayPort: VX3218");
    choose_next(&mut app, output);
    assert_eq!(last(&world), "audio.set_output card0");
    assert_eq!(chosen(&mut app, output), "Kopfhöreranschluss");
    // handed back: "automatic" is the first entry and says what it took
    let list = app.view.node(output).expect("the outputs");
    click(&mut app, list);
    key(&mut app, Key::Home);
    key(&mut app, Key::Enter);
    assert_eq!(last(&world), "audio.set_output ");
    assert_eq!(chosen(&mut app, output), "Automatisch (Kopfhöreranschluss)");
}

/// What the list of the devices shows while it is closed.
fn chosen(app: &mut App, act: Act) -> String {
    let node = app.view.node(act).expect("the devices");
    let mut tree = app.ui.a11y_tree().into_iter();
    let shown = tree.find(|n| n.id == node && n.part.is_none());
    let value = shown.and_then(|n| n.value).expect("what is chosen");
    let marks = |c: char| matches!(c, '\u{2068}' | '\u{2069}');
    value.resolve(app.ui.translator()).replace(marks, "")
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

/// However often the window turns – it does with every picture it draws –, the services are asked twice a second, the
/// level is looked at each time (N-166: a page that asked at every picture kept the sound service busy, and the music
/// broke up).
#[test]
fn the_sound_service_is_asked_twice_a_second_and_no_more() {
    let world = world();
    world.borrow_mut().system.connect.level.0 = Some(20);
    let mut app = open(&world);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    app.turn(at(0)).expect("turn");
    assert!(
        app.patience() <= Duration::from_millis(100),
        "for the level"
    );
    let outputs = |app: &App| app.state.status.sound.outputs.as_ref().map(Vec::len);
    let level = |app: &App| {
        let meter = app.view.node(Act::SoundLevel).expect("the level is shown");
        app.ui.progress(meter).expect("meter")
    };
    world.borrow_mut().system.connect.outputs = Some(vec![out("card0", "HDA Intel PCH", true)]);
    world.borrow_mut().system.connect.level.0 = Some(50);
    app.turn(at(20)).expect("turn");
    app.turn(at(499)).expect("turn");
    assert_eq!((outputs(&app), level(&app)), (Some(2), Some(0.5)));
    app.turn(at(500)).expect("turn");
    assert_eq!(outputs(&app), Some(1));
    app.open_area(ultar_settings::areas::index_of("network").unwrap())
        .expect("open");
    assert_eq!(app.patience(), Duration::from_millis(500));
}

/// S13: the level of the microphone moves while the page is open (watched, drawn in place)
/// and the watch ends on another page; each app that plays has its own volume.
#[test]
fn s13_the_level_moves_and_each_app_has_its_volume() {
    let world = world();
    {
        let mut w = world.borrow_mut();
        let app = |id: &str, percent| AppVolume {
            app: id.into(),
            percent,
        };
        w.system.connect.app_streams = Some(vec![app("browser", 100), app("media", 40)]);
        w.system.connect.level.0 = Some(63);
    }
    let mut app = open(&world);
    let meter = app.view.node(Act::SoundLevel).expect("the level is shown");
    app.poll().expect("poll");
    assert!(world.borrow().system.connect.level.1, "watched while open");
    let shown = app.ui.progress(meter).expect("meter").unwrap_or(0.0);
    assert!((shown - 0.63).abs() < 0.01, "{shown}");
    world.borrow_mut().system.connect.level.0 = Some(10);
    app.poll().expect("poll");
    let shown = app.ui.progress(meter).expect("meter").unwrap_or(0.0);
    assert!((shown - 0.10).abs() < 0.01, "drawn in place: {shown}");
    // the second app at 40 %: one step up is 41 %, sent for that app only
    let media = app.view.node(Act::SoundApp(1)).expect("a slider per app");
    assert!(app.view.node(Act::SoundApp(2)).is_none());
    app.ui.focus(media).expect("focus");
    key(&mut app, Key::ArrowUp);
    assert_eq!(last(&world), "audio.set_app_volume media 41");
    let apps = world.borrow().system.connect.app_streams.clone().unwrap();
    assert_eq!((apps[0].percent, apps[1].percent), (100, 41));
    // another page: the watch ends
    app.open_area(ultar_settings::areas::index_of("network").unwrap())
        .expect("open");
    app.poll().expect("poll");
    assert!(
        !world.borrow().system.connect.level.1,
        "not watched elsewhere"
    );
}

#[test]
fn no_app_plays_says_so() {
    let world = world();
    world.borrow_mut().system.connect.app_streams = Some(Vec::new());
    let mut app = open(&world);
    assert!(app.view.node(Act::SoundApp(0)).is_none());
    // a row of the card like the others, not a bare text at its edge
    let none = Label::key("app.settings.sound.apps.none");
    let mut shown = app.ui.a11y_tree().into_iter();
    assert!(shown.any(|n| n.name.as_ref() == Some(&none) && n.role == Role::Row));
}
