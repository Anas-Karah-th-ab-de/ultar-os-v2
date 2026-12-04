//! The person's look reaches every app window (UI plan B3, scenario S07): the display service
//! sends `Request::ConfigureAppLook` (right `ui.output-config`), the compositor tells every
//! client `Event::AppLook` at once and a client that comes later with its welcome. An app may
//! not set the look.

mod common;

use common::{compositor, test_config, Peer};
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{AppLook, ErrorCode, Event, Request, Rights};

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
fn an_app_may_not_set_the_look() {
    let mut comp = rig();
    let mut app = Peer::hello_as(&mut comp, UID_APP);
    app.send(&Request::ConfigureAppLook(look(true)));
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
    assert_eq!(comp.state.session.manage.app_look, None);
}
