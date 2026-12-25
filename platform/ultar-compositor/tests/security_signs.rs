//! Security made visible (UI plan §3.3, rule R8; scenarios S21–S23, S34 in part): the
//! security frame of system dialogs, origin badges and the recording marks are drawn by the
//! compositor only, and only from what the system knows (rights by uid, the launcher's
//! file, the shell) – never from anything an app sends.

mod common;

use common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use ultar_compositor::app_rights::AppRights;
use ultar_compositor::cursor::{mark_rect, MarkSlot};
use ultar_compositor::decor_marks::Badge;
use ultar_compositor::render::to_device;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{
    ErrorCode, Event, OutputId, Request, Rights, Role, Sensors, SurfaceId, WindowState,
};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{ColorRole, ThemeKind};

const SHELL: u32 = 1001;
const DIALOG: u32 = 1002;
const APP: u32 = 20003;
const OTHER_APP: u32 = 20004;

fn config() -> Config {
    let mut rights = RightsTable::default();
    rights.grant(SHELL, Rights::SHELL);
    rights.grant(DIALOG, Rights::SYSTEM_DIALOG);
    Config {
        rights,
        ..test_config()
    }
}

fn color(role: ColorRole) -> u32 {
    let env = PaintEnv::new(ultar_ui::Lang::En, ThemeKind::Dark);
    ultar_compositor::decor::to_pixel(env.palette().get(role)) & 0xff_ffff
}

fn pixel(comp: &Compositor, x: i32, y: i32) -> u32 {
    let f = comp.frame(OutputId(0)).unwrap();
    f.data()[(y as u32 * f.width() + x as u32) as usize] & 0xff_ffff
}

/// Pixels of the protected colour anywhere on the output.
fn protected_pixels(comp: &Compositor) -> usize {
    let green = color(ColorRole::Protected);
    let f = comp.frame(OutputId(0)).unwrap();
    f.data().iter().filter(|p| *p & 0xff_ffff == green).count()
}

fn titled(p: &mut Peer, comp: &mut Compositor, id: u32, title: &str) -> SurfaceId {
    let s = p.window(comp, id, 0x203040);
    p.send(&Request::SetTitle {
        surface: s,
        title: title.into(),
    });
    p.pump(comp);
    s
}

/// S21: an app that dresses up as a system dialog (title, role) gets no frame, no header
/// and no scrim; the real dialog gets them, and input to other windows is dropped.
#[test]
fn s21_only_the_real_system_dialog_gets_the_security_frame() {
    let mut comp = compositor(config(), &[(1000, 700)]);
    let mut app = Peer::hello_as(&mut comp, APP);
    app.send(&Request::CreateSurface {
        surface: SurfaceId(9),
        role: Role::SystemDialog,
    });
    app.pump(&mut comp);
    assert_eq!(
        app.error(),
        Some(ErrorCode::Permission),
        "the role needs the right"
    );

    let mut app = Peer::hello_as(&mut comp, APP);
    titled(&mut app, &mut comp, 1, "Ultar asks: password");
    comp.render_now();
    assert!(comp.state.windows.iter().all(|w| !w.secure));
    assert_eq!(protected_pixels(&comp), 0, "a fake dialog shows no green");

    let output = comp.state.layout.primary().unwrap().clone();
    let under = to_device(&output, comp.state.windows[0].content());
    let undimmed = pixel(&comp, under.x + 3, under.y + 3);
    let mut dialog = Peer::hello_as(&mut comp, DIALOG);
    dialog.window_role(&mut comp, 1, Role::SystemDialog, 0xffffff);
    comp.render_now();
    assert_ne!(
        pixel(&comp, under.x + 3, under.y + 3),
        undimmed,
        "the scrim dims what is under the dialog"
    );
    let w = comp.state.windows.iter().find(|w| w.secure).unwrap();
    assert!(w
        .title
        .cache
        .as_ref()
        .is_some_and(|(k, _)| k.secure && k.badge.is_none()));
    let o = comp.state.layout.primary().unwrap().clone();
    let f = to_device(&o, w.frame);
    let green = color(ColorRole::Protected);
    for (x, y) in [
        (f.x - 1, f.y + f.h / 2),
        (f.max_x(), f.y + f.h / 2),
        (f.x + f.w / 2, f.y - 1),
        (f.x + f.w / 2, f.max_y()),
    ] {
        assert_eq!(pixel(&comp, x, y), green, "frame at {x},{y}");
    }
    assert!(protected_pixels(&comp) > 4 * 200, "frame and header");
    // The app's window under it: dimmed, and a click on it goes nowhere.
    let c = comp.state.windows[0].content();
    app.take();
    click(&mut comp, f64::from(c.x + 3), f64::from(c.y + 3));
    app.pump(&mut comp);
    assert!(!app
        .events
        .iter()
        .any(|e| matches!(e, Event::PointerButton { .. })));
}

/// R8: an app cannot set a badge or a recording mark – the request ends the app.
#[test]
fn r8_apps_cannot_set_marks() {
    let mut comp = compositor(config(), &[(800, 600)]);
    for request in [
        Request::MarkWindow {
            window: 1,
            helper: true,
        },
        Request::SensorMarks {
            sensors: Sensors {
                camera: true,
                microphone: true,
                screen: true,
            },
        },
    ] {
        let mut app = Peer::hello_as(&mut comp, APP);
        app.window(&mut comp, 1, 0x203040);
        app.send(&request);
        app.pump(&mut comp);
        assert_eq!(app.error(), Some(ErrorCode::Permission), "{request:?}");
        assert_eq!(comp.state.sensors(), Sensors::default());
        assert!(comp.state.windows.iter().all(|w| !w.title.helper));
    }
}

/// The launcher's files for the app ids (rights and origins), owned by this process.
fn launcher_files(name: &str, origins: &str) -> RightsTable {
    let dir = temp_dir(name);
    let rights = dir.join("apps.toml");
    std::fs::write(&rights, "").unwrap();
    let file = dir.join(ultar_compositor::app_origin::FILE_NAME);
    std::fs::write(&file, origins).unwrap();
    for p in [&rights, &file] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    let me = std::fs::metadata(&rights).unwrap().uid();
    let mut table = config().rights;
    table.set_apps(AppRights::new(rights, 20000, 20009, me));
    table
}

fn badge(comp: &Compositor, index: usize) -> Option<Badge> {
    let w = &comp.state.windows[index];
    w.title.cache.as_ref().and_then(|(k, _)| k.badge)
}

/// S22: an Android app's title bar shows "Android" with the cell, from the launcher's
/// file; an Ultar app shows nothing – whatever it calls itself; the shell marks the helper.
#[test]
fn s22_badges_come_from_the_launcher_and_the_shell() {
    let rights = launcher_files("signs-origin", &format!("{APP} = \"android\"\n"));
    let mut comp = compositor(Config { rights, ..config() }, &[(1000, 700)]);
    let mut whatsapp = Peer::hello_as(&mut comp, APP);
    titled(&mut whatsapp, &mut comp, 1, "WhatsApp");
    let mut native = Peer::hello_as(&mut comp, OTHER_APP);
    person_asks(&mut comp);
    titled(&mut native, &mut comp, 1, "Android");
    comp.render_now();
    assert_eq!(badge(&comp, 0), Some(Badge::Android));
    assert_eq!(badge(&comp, 1), None, "a title is not an origin");

    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let id = comp.state.windows[1].id;
    shell.send(&Request::MarkWindow {
        window: id,
        helper: true,
    });
    shell.pump(&mut comp);
    comp.render_now();
    assert_eq!(shell.error(), None);
    assert_eq!(badge(&comp, 1), Some(Badge::Helper));
    shell.send(&Request::MarkWindow {
        window: id,
        helper: false,
    });
    shell.pump(&mut comp);
    comp.render_now();
    assert_eq!(badge(&comp, 1), None);
}

/// S23 / S34 (in part): the shell's report of camera, microphone and screen shows as marks
/// over everything – a fullscreen window too – and goes again.
#[test]
fn s23_recording_marks_show_over_a_fullscreen_window() {
    let mut comp = compositor(config(), &[(1000, 700)]);
    let mut app = Peer::hello_as(&mut comp, APP);
    let s = app.window(&mut comp, 1, 0x203040);
    app.send(&Request::SetState {
        surface: s,
        state: WindowState::Fullscreen,
    });
    app.pump(&mut comp);
    if let Some(c) = app.last_configure(s) {
        app.fill(&mut comp, s, c.serial, (c.width, c.height), 0x203040);
    }
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let all = Sensors {
        camera: true,
        microphone: true,
        screen: true,
    };
    shell.send(&Request::SensorMarks { sensors: all });
    shell.pump(&mut comp);
    comp.render_now();
    assert_eq!(comp.state.sensors(), all);
    let o = comp.state.layout.primary().unwrap().clone();
    let rtl = comp.state.rtl();
    let centre = |slot| {
        let r = to_device(&o, mark_rect(&o, rtl, slot));
        (r.x + r.w / 2, r.y + r.h / 2)
    };
    for (slot, role) in [
        (MarkSlot::Camera, ColorRole::Success),
        (MarkSlot::Microphone, ColorRole::Warning),
        (MarkSlot::Screen, ColorRole::Info),
    ] {
        let (x, y) = centre(slot);
        assert_eq!(pixel(&comp, x, y), color(role), "{slot:?}");
    }
    shell.send(&Request::SensorMarks {
        sensors: Sensors::default(),
    });
    shell.pump(&mut comp);
    comp.render_now();
    let (x, y) = centre(MarkSlot::Camera);
    assert_eq!(pixel(&comp, x, y), 0x203040, "gone with the report");
}

/// A compositor whose launcher files give `APP` the right `ui.client-header` and the origin
/// "linux"; the app's window draws its own header and is filled with `red`.
fn own_header_window(tag: &str, red: u32) -> (Compositor, Peer, SurfaceId) {
    let dir = temp_dir(tag);
    let rights = dir.join("apps.toml");
    std::fs::write(&rights, format!("{APP} = \"ui.client-header\"\n")).unwrap();
    let origins = dir.join(ultar_compositor::app_origin::FILE_NAME);
    std::fs::write(&origins, format!("{APP} = \"linux\"\n")).unwrap();
    for p in [&rights, &origins] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    let me = std::fs::metadata(&rights).unwrap().uid();
    let mut table = config().rights;
    table.set_apps(AppRights::new(rights, 20000, 20009, me));
    let config = Config {
        rights: table,
        ..config()
    };
    let mut comp = compositor(config, &[(1000, 700)]);
    let mut gtk = Peer::hello_as(&mut comp, APP);
    let s = gtk.window(&mut comp, 1, red);
    gtk.send(&Request::ClientHeader {
        surface: s,
        on: true,
    });
    gtk.pump(&mut comp);
    assert_eq!(gtk.error(), None);
    (comp, gtk, s)
}

fn draw(gtk: &mut Peer, comp: &mut Compositor, s: SurfaceId, color: u32) {
    if let Some(c) = gtk.last_configure(s) {
        gtk.fill(comp, s, c.serial, (c.width, c.height), color);
    }
    comp.render_now();
}

/// S22 for an app with its own header (`ui.client-header`, GTK): the compositor still shows
/// its origin – a tag over the window's top edge, drawn after the app's pixels, which the
/// app cannot paint over.
#[test]
fn s22_a_window_with_its_own_header_keeps_its_origin_tag() {
    use ultar_compositor::origin_tag;
    let red = 0xff_00_00;
    let (mut comp, mut gtk, s) = own_header_window("signs-own-header", red);
    draw(&mut gtk, &mut comp, s, red);
    let w = &comp.state.windows[0];
    assert!(!w.decorated(), "no compositor title bar");
    assert!(origin_tag::shown(w, Some(Badge::Linux), comp.state.now));
    let tag = w.title.tag.as_ref().map(|(k, _)| k.badge);
    assert_eq!(tag, Some(Badge::Linux), "the tag is rendered");
    // the tag's middle, over the top edge at the reading start: the compositor's, not red
    let o = comp.state.layout.primary().unwrap().clone();
    let f = to_device(&o, w.frame);
    let (x, y) = (f.x + 24, f.y + 2);
    assert_ne!(
        pixel(&comp, x, y),
        red,
        "the app's pixels are under the tag"
    );
    // the app draws again: the tag stays on top
    draw(&mut gtk, &mut comp, s, red);
    assert_ne!(pixel(&comp, x, y), red, "never painted over");
    // an Ultar app with its own header shows nothing
    let w = &comp.state.windows[0];
    assert!(!origin_tag::shown(w, None, comp.state.now));
}

/// S22 fullscreen: the tag shows for a moment when the window becomes fullscreen with the
/// focus (or gets the focus), and goes again – never hidden for good, never in the way.
#[test]
fn s22_a_fullscreen_window_shows_its_tag_for_a_moment() {
    use ultar_compositor::origin_tag::{self, FLASH_MS};
    let (mut comp, mut gtk, s) = own_header_window("signs-own-header-full", 0x20_30_40);
    comp.state.now = 10_000;
    gtk.send(&Request::SetState {
        surface: s,
        state: WindowState::Fullscreen,
    });
    gtk.pump(&mut comp);
    let shown = |comp: &Compositor| {
        origin_tag::shown(&comp.state.windows[0], Some(Badge::Linux), comp.state.now)
    };
    assert!(shown(&comp), "on entering fullscreen");
    comp.state.now = 10_000 + FLASH_MS;
    comp.state.tick_tags();
    assert!(!shown(&comp), "gone after the moment");
}
