//! Security made visible in the shell (UI plan §3.3, rule R8; scenarios S23–S25): the
//! recording marks come from the services that hand out camera, microphone and screen and
//! go to the compositor; the shield shows a dot only when a line needs the person; the lock
//! screen says "encrypted" only when the system proved it.

mod common;

use common::*;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::mesh_view::ViewState;
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_desktop::model::services::Call;
use ultar_desktop::model::Open;
use ultar_desktop::shell::{Effect, Opening};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_surface::proto::{Sensors, WindowAction};
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

/// S23 (shell part): the camera service's report shows a recording tile; its list names
/// the app with "Stop", which asks the app's windows to close; the marks go to the
/// compositor once per change.
#[test]
fn s23_who_records_is_listed_and_stopped() {
    let mut d = board_desktop(Lang::Ar, ThemeKind::Dark);
    d.windows
        .push(window(77, "foreign.apk-scan", "Scanner", false));
    d.svc.signs.set_camera(CameraUse::of(["foreign.apk-scan"]));
    d.svc.signs.mic = MicState {
        in_use: true,
        users: vec!["system.voiced".into()],
    };
    assert_eq!(
        d.svc.signs.take_change(),
        Some(Sensors {
            camera: true,
            microphone: true,
            screen: false,
        })
    );
    assert_eq!(d.svc.signs.take_change(), None, "told once");
    let mut h = Harness::with(d, Lang::Ar, ThemeKind::Dark);
    assert!(h.bar.node(&Target::Recording).is_some());
    h.click_bar(Target::Recording);
    assert_eq!(h.shell.d.open, Open::SignsMenu);
    let out = h.shell.on_menu(600);
    h.apply(out);
    assert_eq!(h.take(), vec![Effect::Window(77, WindowAction::Close)]);
    // nobody records: no tile
    h.shell.d.svc.signs.set_camera(CameraUse::default());
    h.shell.d.svc.signs.mic = MicState::default();
    h.apply(ultar_desktop::shell::Outcome::surfaces());
    assert!(h.bar.node(&Target::Recording).is_none());
}

/// S34 (shell part): a remote view of the mesh shows the blue mark on both devices – the
/// one that is seen and the one that sees; the list names the other device, and its
/// "Stop" ends the view (`mesh.view_stop`) for both.
#[test]
fn s34_a_remote_view_is_marked_on_both_devices_and_stopped_from_either() {
    for (seen, sees) in [(Some("KM One"), None), (None, Some("Office PC"))] {
        let mut d = board_desktop(Lang::En, ThemeKind::Dark);
        d.svc.signs.view = ViewState {
            watched_by: seen.map(str::to_owned),
            watching: sees.map(str::to_owned),
            ..ViewState::default()
        };
        let marks = d.svc.signs.take_change().expect("the first state");
        assert!(marks.screen, "blue mark: {seen:?} {sees:?}");
        let mut h = Harness::with(d, Lang::En, ThemeKind::Dark);
        assert!(h.bar.node(&Target::Recording).is_some());
        h.click_bar(Target::Recording);
        assert_eq!(h.shell.d.open, Open::SignsMenu);
        // the first line names the device, the item after it is "Stop"
        let out = h.shell.on_menu(600);
        h.apply(out);
        assert_eq!(h.take(), vec![Effect::Service(Call::ViewStop)]);
    }
}

/// Another device sees this screen: the pill says who and what, in every language inside the
/// screen, and its button ends the view; nobody watches: no pill (OFFEN-PLAN 6.7).
#[test]
fn the_pill_says_who_watches_and_stops_it() {
    use ultar_desktop::view::watched;
    let small = Size::new(1024.0, 640.0);
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        for (one_window, what) in [
            (false, "desk.watched.screen"),
            (true, "desk.watched.window"),
        ] {
            let mut d = board_desktop(lang, ThemeKind::Dark);
            let look = ultar_desktop::view::Look::new(lang, ThemeKind::Dark);
            let tr = ultar_desktop::i18n::translator(lang).unwrap();
            let none = watched::build(&d, look, small, &tr).unwrap();
            assert!(none.is_none(), "nobody watches");
            d.svc.signs.view = ViewState {
                watched_by: Some("Das Notebook im Arbeitszimmer oben links".into()),
                one_window,
                ..ViewState::default()
            };
            let (mut view, place) = watched::build(&d, look, small, &tr).unwrap().unwrap();
            let x = place.offset.0 as f32;
            assert!(x >= 0.0 && x + place.surface.w <= small.w, "{lang:?}");
            let (_, drawn) = ultar_ui::audit::record(|| render(&mut view, place.surface));
            let problems = ultar_ui::audit::problems(&drawn);
            assert!(problems.is_empty(), "{lang:?}: {problems:?}");
            let shown: Vec<&str> = drawn.texts.iter().map(|t| t.text.as_str()).collect();
            assert!(shown.contains(&tr.t(what).as_ref()), "{lang:?}: {shown:?}");
            assert!(view.node(&Target::WatchedStop).is_some());
        }
    }
}

/// While the pill says it, the notification of the same is in the list, not over the windows.
#[test]
fn who_watches_is_said_once() {
    use ultar_bus::messages::notify::{Body, Category, Post, Posted, Urgency};
    let mut d = board_desktop(Lang::De, ThemeKind::Dark);
    let before = d.banners(1).len();
    d.notes.add(Posted {
        id: 77,
        timestamp_ms: 1,
        sender: "system.screend".into(),
        post: Post {
            urgency: Urgency::High,
            category: Category::System,
            app_id: ultar_desktop::model::state::SCREEN_SERVICE.into(),
            title: ultar_bus::Text::key("desk.note.screend"),
            body: Body::Localized(ultar_bus::Text::key("desk.note.screend.body")),
            actions: Vec::new(),
        },
        show: Default::default(),
    });
    assert!(d.notes.show_banner(77, 1));
    assert_eq!(
        d.banners(1).len(),
        before + 1,
        "no pill: the banner says it"
    );
    d.svc.signs.view.watched_by = Some("KM One".into());
    assert_eq!(d.banners(1).len(), before);
    assert!(d.notes.banners(1).iter().any(|n| n.id == 77), "still there");
}

/// S24: unsigned packages allowed – the shield gets its dot; a click opens Privacy &
/// security in Settings. Without any known state there is no shield at all.
#[test]
fn s24_the_shield_asks_only_for_what_needs_the_person() {
    let h = Harness::new(Lang::Ar, ThemeKind::Dark);
    assert!(
        h.bar.node(&Target::Shield).is_none(),
        "nothing known, nothing claimed"
    );
    let mut d = board_desktop(Lang::Ar, ThemeKind::Dark);
    ultar_desktop::app::desktop::link::apply_setting(
        &mut d,
        "privacy.allow_unsigned_packages",
        &ultar_bus::messages::settings::SettingValue::Flag(true),
    );
    assert!(d.svc.signs.attention());
    let mut h = Harness::with(d, Lang::Ar, ThemeKind::Dark);
    assert!(h.bar.node(&Target::Shield).is_some());
    h.click_bar(Target::Shield);
    assert_eq!(
        h.take(),
        vec![Effect::Launch {
            app: "org.ultar.settings".into(),
            open: Opening::settings_page("privacy"),
        }]
    );
    ultar_desktop::app::desktop::link::apply_setting(
        &mut h.shell.d,
        "privacy.allow_unsigned_packages",
        &ultar_bus::messages::settings::SettingValue::Flag(false),
    );
    assert!(!h.shell.d.svc.signs.attention());
}

/// S25: the lock screen's line shows only when encryption and the start chain are proven.
#[test]
fn s25_the_lock_screen_says_encrypted_only_when_proven() {
    use ultar_desktop::lock::{view, LockState};
    let tr = ultar_desktop::i18n::translator(Lang::Ar).unwrap();
    let look = ultar_desktop::view::Look::new(Lang::Ar, ThemeKind::Dark);
    let shown = |facts: Option<SecurityFacts>| {
        let mut s = LockState::default();
        s.locked();
        s.svc.secured = ultar_bus::messages::security::lock_line(facts.as_ref());
        let v = view::build(&s, (0, None), look, SCREEN, &tr)
            .unwrap()
            .unwrap();
        v.node(&Target::LockSecured).is_some()
    };
    assert!(!shown(None), "no report: no line");
    let unencrypted = SecurityFacts {
        encrypted: Some(false),
        boot_verified: Some(true),
        firewall: Some(true),
        ..SecurityFacts::default()
    };
    assert!(!shown(Some(unencrypted)), "counter-test: unencrypted image");
    assert!(shown(Some(SecurityFacts {
        encrypted: Some(true),
        ..unencrypted
    })));
}

/// OFFEN-PLAN 7.6: the lock screen names the developer access while its switch reports it on.
#[test]
fn the_lock_screen_names_ssh_while_it_is_on() {
    use ultar_desktop::lock::{view, LockState};
    let tr = ultar_desktop::i18n::translator(Lang::En).unwrap();
    let look = ultar_desktop::view::Look::new(Lang::En, ThemeKind::Dark);
    let shown = |facts: Option<SecurityFacts>| {
        let mut s = LockState::default();
        s.locked();
        s.svc.ssh = ultar_bus::messages::security::ssh_line(facts.as_ref());
        let v = view::build(&s, (0, None), look, SCREEN, &tr)
            .unwrap()
            .unwrap();
        v.node(&Target::LockSsh).is_some()
    };
    assert!(!shown(None), "no report: no line");
    assert!(!shown(Some(SecurityFacts {
        ssh: Some(false),
        ..SecurityFacts::default()
    })));
    assert!(shown(Some(SecurityFacts {
        ssh: Some(true),
        ..SecurityFacts::default()
    })));
}

/// The badge "Helper": the windows of the app the helper operates get it while the step
/// runs, every other window never; it goes when the step ends.
#[test]
fn the_helper_badge_follows_the_step() {
    use ultar_bus::messages::agent_marks::Operating;
    let mut d = board_desktop(Lang::En, ThemeKind::Dark);
    d.windows
        .push(window(5, "org.ultar.office-suite", "Letter", true));
    d.windows.push(window(6, "org.ultar.notes", "Notes", false));
    let signs = &mut d.svc.signs;
    assert!(
        signs.helper_changes(&d.windows).is_empty(),
        "no step: no badge"
    );
    signs.set_operating(&Operating::of("office-suite"));
    assert_eq!(signs.helper_changes(&d.windows), vec![(5, true)]);
    assert!(signs.helper_changes(&d.windows).is_empty(), "told once");
    signs.set_operating(&Operating::default());
    assert_eq!(
        signs.helper_changes(&d.windows),
        vec![(5, false)],
        "the step ended"
    );
    signs.set_operating(&Operating::of(""));
    assert!(
        signs.helper_changes(&d.windows).is_empty(),
        "an invalid report marks nothing"
    );
}
