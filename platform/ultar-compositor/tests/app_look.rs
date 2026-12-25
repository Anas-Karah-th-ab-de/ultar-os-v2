//! The person's look reaches every app window (UI plan B3, scenario S07): the display service
//! sends `Request::ConfigureAppLook` (right `ui.output-config`), the compositor tells every
//! client `Event::AppLook` at once and a client that comes later with its welcome. The palette
//! of high contrast, less motion and the double-click time go the same way (`Event::AppEase`,
//! OFFEN-PLAN 1.9). An app may not set either.

mod common;

use common::{compositor, listen, temp_dir, test_config, Peer};
use std::sync::mpsc::channel;
use std::time::Duration;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::{AppEase, AppLook, ErrorCode, Event, Request, Rights};
use ultar_surface::ui::UiWindow;

const UID_DISPLAYD: u32 = 817;
const UID_APP: u32 = 20_001;

fn rig() -> Compositor {
    let mut rights = RightsTable::default();
    rights.grant(UID_DISPLAYD, Rights::OUTPUT_CONFIG);
    let config = Config {
        rights,
        ..test_config()
    };
    compositor(config, &[(1280, 800)])
}

fn look(light: bool) -> AppLook {
    AppLook {
        light,
        accent: "teal".into(),
        font_percent: 120,
        pack: "ultar".into(),
    }
}

fn looks(peer: &mut Peer) -> Vec<AppLook> {
    peer.take()
        .into_iter()
        .filter_map(|e| match e {
            Event::AppLook(l) => Some(l),
            _ => None,
        })
        .collect()
}

#[test]
fn every_open_app_gets_the_look_at_once_and_a_new_one_with_its_welcome() {
    let mut comp = rig();
    let mut app = Peer::hello_as(&mut comp, UID_APP);
    app.pump(&mut comp);
    assert!(
        looks(&mut app).is_empty(),
        "nothing before the display service tells"
    );
    let mut displayd = Peer::hello_as(&mut comp, UID_DISPLAYD);
    // dark -> light -> dark: each change reaches the open app, in order
    for light in [true, false] {
        displayd.send(&Request::ConfigureAppLook(look(light)));
        displayd.pump(&mut comp);
        app.pump(&mut comp);
        assert_eq!(looks(&mut app), [look(light)]);
    }
    // the same look again is no change
    displayd.send(&Request::ConfigureAppLook(look(false)));
    displayd.pump(&mut comp);
    app.pump(&mut comp);
    assert!(looks(&mut app).is_empty());
    // an app started now gets the look with its welcome
    let mut late = Peer::hello_as(&mut comp, UID_APP);
    late.pump(&mut comp);
    assert_eq!(looks(&mut late), [look(false)]);
}

#[test]
fn the_accessibility_settings_reach_every_app_too() {
    let mut comp = rig();
    let mut app = Peer::hello_as(&mut comp, UID_APP);
    let mut displayd = Peer::hello_as(&mut comp, UID_DISPLAYD);
    let ease = AppEase {
        high_contrast: true,
        reduce_motion: true,
        double_click_ms: 900,
    };
    let told = |peer: &mut Peer| -> Vec<AppEase> {
        let ease = |e| match e {
            Event::AppEase(ease) => Some(ease),
            _ => None,
        };
        peer.take().into_iter().filter_map(ease).collect()
    };
    for (sent, wanted) in [
        (ease, vec![ease]),
        (ease, vec![]),
        (AppEase::default(), vec![AppEase::default()]),
    ] {
        displayd.send(&Request::ConfigureAppEase(sent));
        displayd.pump(&mut comp);
        app.pump(&mut comp);
        assert_eq!(told(&mut app), wanted);
    }
    let mut late = Peer::hello_as(&mut comp, UID_APP);
    late.pump(&mut comp);
    assert_eq!(told(&mut late), [AppEase::default()]);
    app.send(&Request::ConfigureAppEase(ease));
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
}

/// An installed app is as old as the day it was built; its library ends at an event it does not
/// know. It starts under a renewed system and follows the look, without what came later.
#[test]
fn an_app_from_before_hears_nothing_it_cannot_read() {
    let mut comp = rig();
    let mut displayd = Peer::hello_as(&mut comp, UID_DISPLAYD);
    let ease = AppEase {
        high_contrast: true,
        ..AppEase::default()
    };
    displayd.send(&Request::ConfigureAppLook(look(true)));
    displayd.send(&Request::ConfigureAppEase(ease));
    displayd.pump(&mut comp);
    // with its welcome and while it is open
    let mut older = Peer::hello_older(&mut comp, UID_APP);
    displayd.send(&Request::ConfigureAppLook(look(false)));
    displayd.send(&Request::ConfigureAppEase(AppEase::default()));
    displayd.pump(&mut comp);
    older.pump(&mut comp);
    let heard = older.take();
    let above = |e: &&Event| e.opcode() > Event::READ_BY_ALL;
    assert_eq!(heard.iter().find(above), None);
    for light in [true, false] {
        assert!(heard.contains(&Event::AppLook(look(light))));
    }
}

/// A window of the toolkit takes both while it is open: larger text, the other palette, no
/// motion and the person's double click.
#[test]
fn a_window_of_the_toolkit_follows_the_accessibility_settings() {
    let mut comp = rig();
    let dir = temp_dir("ease");
    let path = listen(&mut comp, &dir);
    let (tell, told) = channel();
    let window = std::thread::spawn(move || {
        let env = ultar_ui::paint::PaintEnv::new(ultar_ui::Lang::En, Default::default());
        let tr = ultar_i18n::Translator::empty(ultar_ui::Lang::En);
        let mode = ultar_ui::tokens::InputMode::Pointer;
        let size = ultar_ui::Size::new(400.0, 300.0);
        let ui = ultar_ui::ui::Ui::new(env, mode, size, tr).unwrap();
        let client = Client::connect(&path, "org.ultar.test").unwrap();
        let mut win = UiWindow::new(client, &WindowConfig::toplevel("Notes"), ui).unwrap();
        while win.dispatch(Some(Duration::from_millis(20))).is_ok() {
            let ui = win.ui_mut();
            let (env, still, ms) = (ui.env(), ui.reduce_motion(), ui.double_click_ms());
            let _ = tell.send((env.high_contrast, still, ms, env.text_scale));
        }
    });
    let mut displayd = Peer::hello_as(&mut comp, UID_DISPLAYD);
    let mut until = |comp: &mut Compositor, wanted| {
        for _ in 0..500 {
            comp.dispatch(Some(Duration::from_millis(10))).unwrap();
            if told.try_iter().last() == Some(wanted) {
                return;
            }
        }
        panic!("the window never had {wanted:?}");
    };
    until(&mut comp, (false, false, 500, 1.0));
    displayd.send(&Request::ConfigureAppLook(AppLook {
        font_percent: 125,
        ..look(false)
    }));
    let ease = AppEase {
        high_contrast: true,
        reduce_motion: true,
        double_click_ms: 900,
    };
    displayd.send(&Request::ConfigureAppEase(ease));
    displayd.pump(&mut comp);
    until(&mut comp, (true, true, 900, 1.25));
    displayd.send(&Request::ConfigureAppEase(AppEase::default()));
    displayd.pump(&mut comp);
    until(&mut comp, (false, false, 500, 1.25));
    drop(comp);
    window.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_app_may_not_set_the_look() {
    let mut comp = rig();
    let mut app = Peer::hello_as(&mut comp, UID_APP);
    app.send(&Request::ConfigureAppLook(look(true)));
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
    assert_eq!(comp.state.session.manage.app_look, None);
}
