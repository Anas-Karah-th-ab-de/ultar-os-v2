//! Settings › Sound beyond the devices in use (OFFEN-PLAN 8.2c T2): the devices of calls and the
//! output an app was given.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::audio::{
    AppOutput, AppVolume, AudioState, DeviceKind, DeviceName, InputsReply, Output, RoutesReply,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;

fn device(id: &str, name: &str, active: bool) -> Output {
    Output {
        id: id.into(),
        name: DeviceName::called(name),
        active,
    }
}

fn world(outputs: &[(&str, &str)]) -> Shared {
    let world = groups_world::world();
    {
        let mut w = world.borrow_mut();
        w.audio = Some(AudioState {
            present: true,
            volume_percent: 40,
            muted: false,
            output: DeviceName::called("Audio"),
            output_id: Some("card0".into()),
            has_volume: true,
        });
        let list = |all: &[(&str, &str)]| -> Vec<Output> {
            let one = |(i, d): (usize, &(&str, &str))| device(d.0, d.1, i == 0);
            all.iter().enumerate().map(one).collect()
        };
        w.system.connect.outputs = Some(list(outputs));
        w.system.connect.inputs = Some(InputsReply {
            inputs: list(outputs),
            automatic: false,
        });
        w.system.connect.app_streams = Some(vec![AppVolume {
            app: "browser".into(),
            percent: 60,
        }]);
        w.system.connect.rules.sound = Some(RoutesReply::default());
    }
    world
}

const TWO: [(&str, &str); 2] = [("card0", "Audio"), ("usb0", "Jabra Link 380")];

#[test]
fn calls_get_a_device_of_their_own_and_go_back_to_the_one_in_use() {
    let world = world(&TWO);
    let mut app = tall(&world, Lang::De, "sound", 1300.0);
    choose(&mut app, Act::SoundCallOutput, 2);
    assert_eq!(last(&world), "audio.set_call_device Some(\"usb0\") None");
    choose(&mut app, Act::SoundCallInput, 1);
    assert_eq!(
        last(&world),
        "audio.set_call_device Some(\"usb0\") Some(\"card0\")"
    );
    let routes = app.state.status.sound.routes.clone().unwrap();
    assert_eq!(routes.call_output.as_deref(), Some("usb0"));
    choose(&mut app, Act::SoundCallOutput, 0);
    assert_eq!(last(&world), "audio.set_call_device None Some(\"card0\")");
}

#[test]
fn an_app_is_given_an_output_and_an_unplugged_one_says_so() {
    let world = world(&TWO);
    let mut app = tall(&world, Lang::En, "sound", 1300.0);
    choose(&mut app, Act::SoundAppOutput(0), 2);
    assert_eq!(last(&world), "audio.set_app_output browser Some(\"usb0\")");
    choose(&mut app, Act::SoundAppOutput(0), 0);
    assert_eq!(last(&world), "audio.set_app_output browser None");
    // the headset is pulled out; an app that is quiet now keeps its line
    {
        let mut w = world.borrow_mut();
        w.system.connect.outputs = Some(vec![device("card0", "Audio", true)]);
        let routes = w.system.connect.rules.sound.as_mut().unwrap();
        routes.apps = vec![AppOutput {
            app: "media".into(),
            output: "usb0".into(),
        }];
        routes.absent = vec![device("usb0", "Jabra Link 380", false)];
    }
    let mut app = tall(&world, Lang::En, "sound", 1300.0);
    assert!(app.view.node(Act::SoundApp(0)).is_some(), "browser plays");
    assert!(
        app.view.node(Act::SoundAppOutput(0)).is_none(),
        "one output"
    );
    assert!(app.view.node(Act::SoundAppOutput(1)).is_some());
    assert!(said(&mut app).contains("Jabra Link 380 (not connected)"));
    choose(&mut app, Act::SoundAppOutput(1), 0);
    assert_eq!(last(&world), "audio.set_app_output media None");
}

#[test]
fn one_card_has_nothing_to_choose_and_a_starting_app_appears() {
    let world = world(&TWO[..1]);
    let mut app = tall(&world, Lang::Ar, "sound", 1300.0);
    assert!(app.view.node(Act::SoundCallOutput).is_none());
    assert!(app.view.node(Act::SoundAppOutput(0)).is_none());
    world.borrow_mut().system.connect.app_streams = Some(vec![
        AppVolume {
            app: "browser".into(),
            percent: 60,
        },
        AppVolume {
            app: "media".into(),
            percent: 100,
        },
    ]);
    app.poll().unwrap();
    assert!(app.view.node(Act::SoundApp(1)).is_some(), "without a click");
}

<<<<<<< HEAD
/// Board *SettingsSoundRoutes*: the apps before the calls, volume and output of an app in one
=======
/// Draft board *SettingsSoundRoutes*: the apps before the calls, volume and output of an app in one
>>>>>>> fb91c4e16
/// line with its name; on a phone the output below the volume.
#[test]
fn an_app_has_one_line_and_the_apps_stand_before_the_calls() {
    let acts = [
        Act::SoundApp(0),
        Act::SoundAppOutput(0),
        Act::SoundCallOutput,
    ];
    for lang in LANGS {
        let mut app = tall(&world(&TWO), lang, "sound", 1300.0);
        let [volume, output, calls] = acts.map(|act| place_of(&mut app, act));
        let browser = word(&app, "app.settings.app.browser");
        let name = places(&mut app, &browser)[0];
        assert!(in_line(volume, output) && in_line(volume, name), "{lang:?}");
        assert!(output.bottom() < calls.y, "{lang:?}: the apps come first");
        let along = [name.x, volume.x, output.x];
        let right_to_left = along.windows(2).all(|w| w[0] > w[1]);
        let left_to_right = along.windows(2).all(|w| w[0] < w[1]);
        assert!(if lang == Lang::Ar {
            right_to_left
        } else {
            left_to_right
        });
    }
    let mut app = phone(&world(&TWO), Lang::De, "sound", 1700.0);
    let [volume, output, calls] = acts.map(|act| place_of(&mut app, act));
    assert!(volume.bottom() < output.y && output.bottom() < calls.y);
}

#[test]
fn the_page_reads_in_every_language_and_on_a_phone() {
    for lang in LANGS {
        let mut app = tall(&world(&TWO), lang, "sound", 1300.0);
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("ober-ton-geraete-{}", lang.code()));
    }
    let mut app = phone(&world(&TWO), Lang::Ar, "sound", 1700.0);
    assert!(app.view.node(Act::SoundCallOutput).is_some());
    shot(&mut app, "ober-ton-geraete-handy");
}

/// Draft board *SettingsSoundOutput* (OFFEN-PLAN 4.12): nobody chose, and the list says which output
/// that is.
#[test]
fn automatic_names_the_output_it_took() {
    let world = world(&TWO);
    {
        let mut w = world.borrow_mut();
        w.system.connect.output_automatic = true;
        let list = w.system.connect.outputs.as_mut().unwrap();
        list[0].name.kind = DeviceKind::DisplayPort;
        list[0].name.own = "VX3218".into();
        list[1].name = DeviceKind::Headphones.into();
        let name = list[0].name.clone();
        w.audio.as_mut().unwrap().output = name;
        w.system.connect.inputs.as_mut().unwrap().automatic = true;
    }
    for lang in LANGS {
        let mut app = tall(&world, lang, "sound", 1300.0);
        let tr = app.ui.translator().clone();
        let device = [("device", ultar_i18n::Arg::Str("DisplayPort: VX3218"))];
        let said = tr.t_args("app.settings.sound.mic.auto.now", &device);
        let list = app.view.node(Act::SoundOutput).unwrap();
        let mut tree = app.ui.a11y_tree().into_iter();
        let shown = tree.find(|n| n.id == list && n.part.is_none());
        let shown = shown.and_then(|n| n.value).unwrap();
        let bare = |t: &str| t.replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(bare(&shown.resolve(&tr)), bare(&said), "{lang:?}");
        shot(&mut app, &format!("ober-ton-automatisch-{}", lang.code()));
    }
    let mut app = phone(&world, Lang::De, "sound", 1700.0);
    shot(&mut app, "ober-ton-automatisch-handy");
}
