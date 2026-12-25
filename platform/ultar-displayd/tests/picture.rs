//! The real `ultar-displayd` between the real settings service and the real compositor: the
//! brightness of a monitor, a colour profile that comes and goes, the night light.

mod common;

use common::*;
use ultar_bus::messages::display_service::{
    code, AddProfile, Output, Outputs, RemoveProfile, PROFILE_OWN,
};
use ultar_bus::messages::settings::{Get, Set, SettingValue};
use ultar_bus::{BusError, Client, ErrorCode};

fn set(app: &Client, key: &str, value: SettingValue) {
    let call = Set {
        key: key.into(),
        value,
    };
    app.call(&call, WAIT).unwrap();
}

fn value(app: &Client, key: &str) -> Option<SettingValue> {
    app.call(&Get { key: key.into() }, WAIT).unwrap().value
}

/// What `display.outputs` says about the monitor (the second display) once it is `wanted`.
fn monitor(app: &Client, wanted: impl Fn(&Output) -> bool) -> Output {
    let outputs = app.subscribe::<Outputs>().unwrap();
    let start = std::time::Instant::now();
    while start.elapsed() < WAIT {
        let list = outputs.recv_timeout(WAIT).unwrap().outputs;
        let found = list.into_iter().find(|o| !o.internal);
        if let Some(o) = found.filter(|o| wanted(o)) {
            return o;
        }
    }
    panic!("the monitor never was as wanted")
}

/// The smallest profile there is: sRGB's colours, gamma 2.2.
fn profile(name: &str) -> Vec<u8> {
    let number = |v: f64| ((v * 65_536.0).round() as i32).to_be_bytes();
    let light = |v: [f64; 3]| [b"XYZ \0\0\0\0".to_vec(), v.map(number).concat()].concat();
    let curve = b"curv\0\0\0\0\0\0\0\x01\x02\x33\0\0".to_vec();
    let mut text = b"desc\0\0\0\0".to_vec();
    text.extend((name.len() as u32).to_be_bytes());
    text.extend(name.as_bytes());
    let tags: [(&[u8], Vec<u8>); 7] = [
        (b"desc", text),
        (b"rXYZ", light([0.43607, 0.2225, 0.01393])),
        (b"gXYZ", light([0.38506, 0.71688, 0.0971])),
        (b"bXYZ", light([0.14308, 0.06062, 0.71417])),
        (b"rTRC", curve.clone()),
        (b"gTRC", curve.clone()),
        (b"bTRC", curve),
    ];
    let mut out = vec![0u8; 128];
    out[12..16].copy_from_slice(b"mntr");
    out[16..24].copy_from_slice(b"RGB XYZ ");
    out[36..40].copy_from_slice(b"acsp");
    out.extend((tags.len() as u32).to_be_bytes());
    let mut at = 132 + tags.len() * 12;
    for (tag, data) in &tags {
        out.extend(*tag);
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        at += data.len();
    }
    tags.iter().for_each(|(_, data)| out.extend(data));
    let size = (out.len() as u32).to_be_bytes();
    out[..4].copy_from_slice(&size);
    out
}

/// A laptop without a brightness of its own here, and a monitor that has one.
fn rig(name: &str) -> Rig {
    let mut monitor = display(1, false);
    monitor.picture.brightness = Some(300);
    monitor.picture.primaries = Some([(655, 338), (307, 614), (154, 61), (320, 337)]);
    Rig::with(name, vec![display(0, true), monitor])
}

#[test]
fn the_slider_moves_the_monitor() {
    let rig = rig("light");
    let _d = rig.start_displayd();
    let app = rig.client("app.settings");
    let o = monitor(&app, |o| o.brightness);
    let key = format!("display.{}.brightness", o.id);
    // nobody has set one: the slider stands where the monitor is, the monitor stays as it is
    eventually("taken over", || {
        value(&app, &key) == Some(SettingValue::Integer(30))
    });
    assert!(rig.bench.lock().unwrap().brightness.is_empty());
    for percent in [31, 40, 65] {
        set(&app, &key, SettingValue::Integer(percent));
    }
    eventually("set", || {
        rig.bench.lock().unwrap().brightness.last() == Some(&(1, 650))
    });
}

#[test]
fn a_profile_comes_is_used_stays_over_a_restart_and_goes() {
    let rig = rig("icc");
    let d = rig.start_displayd();
    let app = rig.client("app.settings");
    let o = monitor(&app, |o| o.profiles == [PROFILE_OWN]);
    let key = format!("display.{}.color_profile", o.id);
    let data = profile("Dell U2422H calibrated");
    let id = app.call(&AddProfile { data }, WAIT).unwrap().id;
    assert_eq!(id, "Dell U2422H calibrated");
    monitor(&app, |o| o.profiles.contains(&id));
    assert!(rig.snap().coloured.is_empty(), "offered, not used yet");
    set(&app, &key, SettingValue::Text(id.clone()));
    rig.wait_for("coloured", |s| s.coloured == [1]);
    // the service ends: the compositor keeps the colours, the profile is still there after
    drop(d);
    let d = rig.start_displayd();
    monitor(&app, |o| o.profiles.contains(&id));
    set(&app, &key, SettingValue::Text(PROFILE_OWN.into()));
    rig.wait_for("its own data", |s| s.coloured == [1]);
    // what an earlier run left in the compositor goes with the setting
    drop(d);
    set(&app, &key, SettingValue::Text(String::new()));
    let _d = rig.start_displayd();
    rig.wait_for("nothing left over", |s| s.coloured.is_empty());
    set(&app, &key, SettingValue::Text(id.clone()));
    rig.wait_for("coloured again", |s| s.coloured == [1]);
    app.call(&RemoveProfile { id: id.clone() }, WAIT).unwrap();
    rig.wait_for("plain again", |s| s.coloured.is_empty());
    monitor(&app, |o| o.profiles == [PROFILE_OWN]);
    eventually("automatic", || {
        value(&app, &key) == Some(SettingValue::Text(String::new()))
    });
    let refused = |r: Result<(), BusError>| match r {
        Err(BusError::Remote(ErrorCode::Service(c))) => c,
        other => panic!("{other:?}"),
    };
    let again = app.call(&RemoveProfile { id }, WAIT).map(|_| ());
    assert_eq!(refused(again), code::UNKNOWN_PROFILE);
    let data = b"\x89PNG\r\n".to_vec();
    let png = app.call(&AddProfile { data }, WAIT).map(|_| ());
    assert_eq!(refused(png), code::NO_PROFILE);
    // only who may set up displays
    let evil = rig.client("app.evil");
    let data = profile("x");
    assert!(evil.call(&AddProfile { data }, WAIT).is_err());
}

#[test]
fn the_night_light_reaches_every_display() {
    let rig = rig("night");
    let _d = rig.start_displayd();
    let app = rig.client("app.settings");
    monitor(&app, |_| true);
    let always = SettingValue::Text("always".into());
    set(&app, "display.night_light.schedule", always);
    assert!(rig.snap().coloured.is_empty());
    set(
        &app,
        "display.night_light.enabled",
        SettingValue::Flag(true),
    );
    rig.wait_for("warm", |s| s.coloured == [0, 1]);
    set(
        &app,
        "display.night_light.enabled",
        SettingValue::Flag(false),
    );
    rig.wait_for("as before", |s| s.coloured.is_empty());
}
