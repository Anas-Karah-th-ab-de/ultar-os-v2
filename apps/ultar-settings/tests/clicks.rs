//! Every CLICKS.md entry of the boards SettingsDisplay(+Light), SettingsDrivers, Account,
//! CompactSettings and CompactDisplay, driven by real pointer and keyboard input: each click
//! must do what the click list says (service call, page change, dialog) – no dead clicks.

mod common;

use common::*;
use ultar_bus::messages::account_service::AccountService;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::index_of;
use ultar_settings::state::{DialogPurpose, SubPage};
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

fn wide(area: &str, signed_in: bool) -> (ultar_settings::service::fake::Shared, App) {
    let world = board_world(3, signed_in);
    let app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        area,
    );
    (world, app)
}

/// Every toast closed, as after its time ran out.
fn toasts_closed(app: &mut App) {
    for id in app.ui.toasts() {
        app.ui.hide_toast(id);
    }
}

fn node(app: &App, act: Act) -> ultar_ui::ui::NodeId {
    app.view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"))
}

/// Opens a select with a click and takes the option after the selected one.
fn choose_next(app: &mut App, act: Act) {
    let n = node(app, act);
    click(app, n);
    assert!(app.ui.is_open(n), "{act:?} opens its list");
    key(app, Key::ArrowDown);
    key(app, Key::Enter);
}

fn last(world: &ultar_settings::service::fake::Shared) -> String {
    log(world).last().cloned().unwrap_or_default()
}

#[test]
fn settings_area_and_search() {
    let (world, mut app) = wide("displays", true);
    let bt = app
        .view
        .node(Act::Area(index_of("bluetooth").unwrap()))
        .unwrap();
    click(&mut app, bt);
    assert_eq!(app.state.area, index_of("bluetooth").unwrap(), "area opens");
    let power = app
        .view
        .node(Act::Area(index_of("power").unwrap()))
        .unwrap();
    click(&mut app, power);
    assert_eq!(app.state.area, index_of("power").unwrap());
    let search = node(&app, Act::Search);
    click(&mut app, search);
    type_text(&mut app, "مظهر");
    assert_eq!(
        app.view.nav_areas,
        vec![index_of("appearance").unwrap()],
        "search filters areas"
    );
    key(&mut app, Key::Enter);
    assert_eq!(
        app.state.area,
        index_of("appearance").unwrap(),
        "Enter opens the result"
    );
    assert!(
        app.view.node(Act::PanelItem(0)).is_some(),
        "generic settingsd page"
    );
    let theme = node(&app, Act::PanelItem(0));
    click(&mut app, theme);
    key(&mut app, Key::ArrowDown);
    key(&mut app, Key::Enter);
    assert!(
        last(&world).starts_with("settings.set appearance.theme="),
        "{:?}",
        log(&world)
    );
    let sound = app.view.node(Act::Area(index_of("sound").unwrap()));
    assert!(sound.is_none(), "filtered out");
}

#[test]
fn display_arrangement_mode_and_rows() {
    let (world, mut app) = wide("displays", true);
    let group = node(&app, Act::DisplaySelect);
    app.ui.layout();
    let r = app.ui.rect(group).unwrap();
    // the arrangement canvas: physical left to right; the first tile starts 81 in
    click_at(
        &mut app,
        ultar_ui::Point::new(r.x + 81.0 + 72.0, r.y + r.h / 2.0),
    );
    assert_eq!(
        app.state.display.current().unwrap().id,
        DELL_A,
        "first tile (physical left) selects display 2"
    );
    assert!(
        app.view.node(Act::DisplayMakePrimary).is_some(),
        "non-main display offers the button (§13 no. 64)"
    );
    let make = node(&app, Act::DisplayMakePrimary);
    click(&mut app, make);
    assert_eq!(
        last(&world),
        format!("settings.set display.primary=Text(\"{DELL_A}\")")
    );
    let identify = node(&app, Act::DisplayIdentify);
    click(&mut app, identify);
    assert!(last(&world).starts_with("display.identify "));
    let detect = node(&app, Act::DisplayDetect);
    let toasts = app.toasts_shown();
    click(&mut app, detect);
    assert_eq!(last(&world), "display.detect");
    assert_eq!(app.toasts_shown(), toasts + 1, "detect reports the result");
}

#[test]
fn display_mode_and_page_rows() {
    let (world, mut app) = wide("displays", true);
    let mode = node(&app, Act::DisplayMode);
    app.ui.layout();
    let r = app.ui.rect(mode).unwrap();
    // tiles side by side in reading order: "only one display" is the last, at the left
    click_at(&mut app, ultar_ui::Point::new(r.x + 12.0, r.y + r.h / 2.0));
    assert_eq!(last(&world), "settings.set display.mode=Text(\"single\")");
    assert!(
        app.view.node(Act::DisplaySingle).is_some(),
        "only one display → which stays on"
    );
    choose_next(&mut app, Act::DisplaySingle);
    assert!(last(&world).starts_with("settings.set display.single_display="));
    for (act, key_) in [
        (Act::DisplayNightlight, "display.night_light.enabled"),
        (Act::DisplayRemember, "display.remember_window_positions"),
    ] {
        let n = node(&app, act);
        click(&mut app, n);
        assert!(
            last(&world).starts_with(&format!("settings.set {key_}=Flag(false)")),
            "{:?}",
            log(&world)
        );
    }
    choose_next(&mut app, Act::DisplayLid);
    assert_eq!(
        last(&world),
        "settings.set display.lid_close_with_external=Text(\"suspend\")"
    );
    let bar = node(&app, Act::DisplayBar);
    click(&mut app, bar);
    key(&mut app, Key::ArrowUp);
    key(&mut app, Key::Enter);
    assert_eq!(last(&world), "settings.set bar.displays=Text(\"primary\")");
}

#[test]
fn display_card_choices_and_hdr_and_brightness() {
    let (world, mut app) = wide("displays", true);
    choose_next(&mut app, Act::DisplayRefresh);
    assert!(
        last(&world).starts_with(&format!(
            "settings.set display.{INTERNAL}.refresh_rate=Decimal(48"
        )),
        "{:?}",
        log(&world)
    );
    choose_next(&mut app, Act::DisplayResolution);
    assert_eq!(
        last(&world),
        format!("settings.set display.{INTERNAL}.resolution=Text(\"2560x1440\")")
    );
    choose_next(&mut app, Act::DisplayScale);
    assert_eq!(
        last(&world),
        format!("settings.set display.{INTERNAL}.scale=Integer(225)")
    );
    choose_next(&mut app, Act::DisplayOrientation);
    assert_eq!(
        last(&world),
        format!("settings.set display.{INTERNAL}.orientation=Text(\"portrait\")")
    );
    let hdr = node(&app, Act::DisplayHdr);
    assert!(app.ui.is_disabled(hdr), "HDR disabled: not supported");
    let before = log(&world).len();
    click(&mut app, hdr);
    assert_eq!(log(&world).len(), before, "a disabled switch does nothing");
    let brightness = node(&app, Act::DisplayBrightness);
    click(&mut app, brightness);
    key(&mut app, Key::ArrowRight);
    assert!(
        last(&world).starts_with(&format!(
            "settings.set display.{INTERNAL}.brightness=Integer("
        )),
        "{:?}",
        log(&world)
    );
    let profile = node(&app, Act::DisplayProfile);
    click(&mut app, profile);
    assert!(
        app.ui.is_open(profile),
        "profile choice opens (automatic only offered)"
    );
    key(&mut app, Key::Escape);
    let more = node(&app, Act::DisplayNightlightMore);
    click(&mut app, more);
    assert_eq!(app.state.sub, SubPage::NightLight, "night light page");
    choose_next(&mut app, Act::NightSchedule);
    assert_eq!(
        last(&world),
        "settings.set display.night_light.schedule=Text(\"custom\")"
    );
    let back = node(&app, Act::NightBack);
    click(&mut app, back);
    assert_eq!(app.state.sub, SubPage::None);
}

#[test]
fn drivers_clicks() {
    let (world, mut app) = wide("drivers", true);
    choose_next(&mut app, Act::DriverAlt(0));
    assert!(
        matches!(
            app.state.dialog.as_ref().map(|d| d.purpose),
            Some(DialogPurpose::DriverSwitch { row: 0, alt: 0 })
        ),
        "asks first"
    );
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert_eq!(
        last(&world),
        "devices.switch pci:00:02.0 ultar-gfx-intel-legacy 1.0.0"
    );
    assert!(app.state.dialog.is_none());
    let back = node(&app, Act::DriverRollback(1));
    click(&mut app, back);
    assert_eq!(last(&world), "devices.rollback pci:00:14.0");
    let plan = node(&app, Act::DriverPlan(7));
    click(&mut app, plan);
    assert_eq!(last(&world), "files.save hardware-plan-usb-1-7.toml");
    let saved = String::from_utf8(world.borrow().files[0].1.clone()).unwrap();
    assert!(saved.contains("hardware_id = \"usb:27c6:5395\""));
    let check = node(&app, Act::FirmwareCheck);
    click(&mut app, check);
    assert_eq!(last(&world), "update.check");
    let usb = node(&app, Act::FirmwareUsb);
    click(&mut app, usb);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::FirmwareUsb)
    );
    let field = app.view.dialog_fields[0];
    click(&mut app, field);
    type_text(&mut app, "../x");
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert!(
        app.state.dialog.as_ref().is_some_and(|d| d.error.is_some()),
        "relative path refused"
    );
    let field = app.view.dialog_fields[0];
    click(&mut app, field);
    for _ in 0..4 {
        key(&mut app, Key::Backspace);
    }
    type_text(&mut app, "/media/usb/ultar-update.uup");
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert_eq!(last(&world), "update.offline /media/usb/ultar-update.uup");
    let test = node(&app, Act::SelfTest);
    click(&mut app, test);
    assert_eq!(last(&world), "devices.rescan");
}

#[test]
fn account_signed_in_clicks() {
    let (world, mut app) = wide("accounts", true);
    let copy = node(&app, Act::AccountCopy);
    click(&mut app, copy);
    assert_eq!(world.borrow().clipboard.as_deref(), Some("UOS-XXXX-XXXX"));
    let qr = node(&app, Act::AccountQr);
    click(&mut app, qr);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::Qr)
    );
    key(&mut app, Key::Escape);
    assert!(app.state.dialog.is_none(), "Esc closes");
    for s in AccountService::ALL {
        let n = node(&app, Act::AccountServiceSwitch(s));
        click(&mut app, n);
        assert!(last(&world).starts_with(&format!("account.set_service {s:?}")));
    }
    // the "copied" toast floats over the bottom of the page and closes by itself after
    // motion.toast; the test does not wait the four seconds (with Ultar Klar's type sizes
    // the account buttons sit under it)
    toasts_closed(&mut app);
    let change = node(&app, Act::AccountChangePassword);
    click(&mut app, change);
    let fields = app.view.dialog_fields.clone();
    for (f, t) in fields
        .iter()
        .zip(["old-pass-1", "new-pass-123", "other-pass-9"])
    {
        click(&mut app, *f);
        type_text(&mut app, t);
    }
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert!(
        app.state.dialog.as_ref().is_some_and(|d| d.error.is_some()),
        "passwords differ"
    );
    let cancel = node(&app, Act::DialogCancel);
    click(&mut app, cancel);
    assert!(app.state.dialog.is_none());
    let dev_out = node(&app, Act::AccountDeviceSignOut(1));
    click(&mut app, dev_out);
    assert_eq!(last(&world), "account.device_sign_out 2");
    let remove = node(&app, Act::AccountDeviceRemove(2));
    click(&mut app, remove);
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert_eq!(last(&world), "account.device_remove 3");
    let delete = node(&app, Act::AccountDelete);
    click(&mut app, delete);
    let f = app.view.dialog_fields[0];
    click(&mut app, f);
    type_text(&mut app, "secret-pass");
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert_eq!(last(&world), "account.delete");
    assert!(
        app.view.node(Act::AccountPortal).is_some(),
        "signed out after delete"
    );
}

#[test]
fn account_signed_out_clicks() {
    let (world, mut app) = wide("accounts", false);
    // an older account is optional: name without password is refused before anything is asked
    let user = node(&app, Act::AccountUser);
    click(&mut app, user);
    type_text(&mut app, "anas");
    let portal = node(&app, Act::AccountPortal);
    click(&mut app, portal);
    assert_ne!(last(&world), "account.portal_start anas");
    let pw = node(&app, Act::AccountPassword);
    click(&mut app, pw);
    type_text(&mut app, "Str0ng-Passw0rd");
    let show = node(&app, Act::AccountShow);
    click(&mut app, show);
    let revealed = matches!(
        app.ui.widget(pw),
        Some(ultar_ui::widgets::Widget::TextField(f)) if f.is_revealed()
    );
    assert!(
        revealed,
        "account.show: the button beside the field shows the password"
    );
    let server = node(&app, Act::AccountServer);
    assert!(
        !app.ui.is_disabled(server),
        "server editable while signed out"
    );
    let portal = node(&app, Act::AccountPortal);
    click(&mut app, portal);
    assert_eq!(last(&world), "account.portal_start anas");
    // waiting: the code with its QR code and a cancel button, no form
    assert!(
        app.view.node(Act::AccountUser).is_none(),
        "no form while waiting"
    );
    let cancel = node(&app, Act::AccountPortalCancel);
    click(&mut app, cancel);
    assert_eq!(last(&world), "account.portal_cancel");
    assert!(
        app.view.node(Act::AccountPortal).is_some(),
        "back to the form"
    );
}

#[test]
fn account_portal_without_older_account() {
    let (world, mut app) = wide("accounts", false);
    let portal = node(&app, Act::AccountPortal);
    click(&mut app, portal);
    assert_eq!(last(&world), "account.portal_start ");
    assert!(app.view.node(Act::AccountPortalCancel).is_some());
}

#[test]
fn compact_list_back_and_display() {
    let world = board_world(1, true);
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        Size::new(360.0, 712.0),
        "displays",
    );
    let back = node(&app, Act::Back);
    click(&mut app, back);
    assert!(app.state.compact_list, "settings.back returns to the list");
    let displays = node(&app, Act::Area(index_of("displays").unwrap()));
    click(&mut app, displays);
    assert!(!app.state.compact_list);
    let auto = node(&app, Act::DisplayAutoBrightness);
    click(&mut app, auto);
    assert_eq!(
        last(&world),
        "settings.set display.auto_brightness=Flag(false)"
    );
    assert!(
        app.view.node(Act::DisplaySelect).is_none(),
        "no arrangement with one display"
    );
    let wifi = {
        let back = node(&app, Act::Back);
        click(&mut app, back);
        node(&app, Act::Area(index_of("wifi").unwrap()))
    };
    click(&mut app, wifi);
    assert_eq!(
        app.state.area,
        index_of("wifi").unwrap(),
        "area without service opens its empty state"
    );
}

#[test]
fn network_bluetooth_and_sound_pages_show_what_the_services_report() {
    use ultar_bus::messages::{audio::AudioState, net::NetState, net::Wired};
    let world = board_world(1, true);
    world.borrow_mut().net = Some(NetState {
        wired: Some(Wired {
            speed_mbit: Some(1000),
        }),
        ..NetState::default()
    });
    world.borrow_mut().audio = Some(AudioState {
        present: true,
        volume_percent: 40,
        output_name: "Speakers".into(),
        ..AudioState::default()
    });
    for area in ["network", "wifi", "sound"] {
        let app = app(
            &world,
            Lang::En,
            ThemeKind::Dark,
            content_size(1440.0, 900.0),
            area,
        );
        assert_eq!(app.state.status.error, None, "{area}");
    }
    let net = ultar_settings::view::status::net_rows(world.borrow().net.as_ref().unwrap());
    assert!(net
        .iter()
        .any(|(k, v)| *k == "app.settings.status.net.wired" && format!("{v:?}").contains("1000")));
    // a service that does not answer: the page says why (never an empty page, never invented values)
    let app = app(
        &world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "bluetooth",
    );
    assert_eq!(
        app.state.status.error.as_ref().map(|t| t.key.as_str()),
        Some("app.settings.error.unavailable")
    );
}

/// The window follows the theme setting: a change (made here or elsewhere, settingsd reports it)
/// switches the window at once, and the app's start takes the stored theme.
#[test]
fn the_window_follows_the_theme_setting() {
    use ultar_bus::messages::settings::SettingValue;
    let world = board_world(1, true);
    let size = content_size(1024.0, 768.0);
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "appearance");
    let set = |world: &ultar_settings::service::fake::Shared, theme: &str| {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        let item = panels
            .iter_mut()
            .flat_map(|p| p.items.iter_mut())
            .find(|i| i.key == "appearance.theme")
            .expect("theme setting");
        item.value = SettingValue::Text(theme.into());
        w.changed = true;
    };
    set(&world, "light");
    app.poll().expect("poll");
    assert_eq!(app.ui.env().theme, ThemeKind::Light);
    set(&world, "dark");
    app.poll().expect("poll");
    assert_eq!(app.ui.env().theme, ThemeKind::Dark);
    // a start with the stored theme "light"
    set(&world, "light");
    let mut started = common::app(&world, Lang::Ar, ThemeKind::Dark, size, "about");
    started.apply_stored_theme();
    assert_eq!(started.ui.env().theme, ThemeKind::Light);
}

/// The keyboard alone opens a page and changes its first setting - the keys the VMware gate
/// sends (tools/vm/vmware_input_gate.py `_goto`, `_first_control`): Tab three times reaches the
/// first sidebar entry, the arrows move through the entries, Enter opens one (the focus stays on
/// it), Tab past the last entry reaches the page's first control (after the page itself, when it
/// is longer than the window); Space opens a choice, an arrow and Enter pick the next one.
#[test]
fn the_keyboard_alone_opens_a_page_and_changes_its_first_setting() {
    let world = board_world(1, false);
    let size = content_size(768.0, 462.0);
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "wifi");
    let wide = ultar_settings::areas::wide();
    let at = wide
        .iter()
        .position(|&i| ultar_settings::areas::AREAS[i].id == "appearance")
        .expect("appearance in the sidebar");
    for _ in 0..3 {
        key(&mut app, Key::Tab);
    }
    for _ in 0..at {
        key(&mut app, Key::ArrowDown);
    }
    key(&mut app, Key::Enter);
    assert_eq!(
        ultar_settings::areas::AREAS[app.state.area].id,
        "appearance"
    );
    for _ in 0..wide.len() - at {
        key(&mut app, Key::Tab);
    }
    // a page longer than the window is a stop of its own (it scrolls with the keys): one Tab more
    let on_page = app.ui.focused().and_then(|id| app.ui.widget(id));
    if matches!(on_page, Some(ultar_ui::widgets::Widget::Scroll(_))) {
        key(&mut app, Key::Tab);
    }
    for step in [Key::Space, Key::ArrowDown, Key::Enter] {
        key(&mut app, step);
    }
    assert_eq!(
        log(&world),
        ["settings.set appearance.theme=Text(\"light\")"],
        "the first control of the page is the theme choice"
    );
    app.poll().expect("poll");
    assert_eq!(app.ui.env().theme, ThemeKind::Light);
    for step in [Key::Space, Key::ArrowUp, Key::Enter] {
        key(&mut app, step);
    }
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("settings.set appearance.theme=Text(\"dark\")")
    );
}

#[test]
fn account_paid_functions_say_until_when_or_that_they_are_not_bought() {
    use ultar_bus::messages::account_service::PaidFeature;
    let world = board_world(3, true);
    if let Some(a) = world.borrow_mut().account.as_mut() {
        a.features = vec![
            PaidFeature {
                feature: "vpn".into(),
                until: 4_102_444_800, // 01.01.2100
            },
            PaidFeature {
                feature: "helper".into(),
                until: 1_000,
            },
        ];
    }
    let app = app(
        &world,
        Lang::De,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "accounts",
    );
    // the sublabels of the rows (walk the whole tree)
    let mut texts = Vec::new();
    let mut stack = vec![app.ui.root()];
    while let Some(id) = stack.pop() {
        if let Some(ultar_ui::widgets::Widget::Row(r)) = app.ui.widget(id) {
            if let Some(sub) = &r.sublabel {
                texts.push(sub.resolve(app.ui.translator()).into_owned());
            }
        }
        stack.extend_from_slice(app.ui.children(id));
    }
    let all: String = texts
        .join("\n")
        .chars()
        .filter(|c| !matches!(c, '\u{2066}'..='\u{2069}'))
        .collect();
    assert!(all.contains("aktiv bis 01.01.2100"), "{all}");
    assert!(all.contains("Abgelaufen am 01.01.1970"), "{all}");
    assert!(all.contains("Nicht gekauft"), "calls not bought: {all}");
}
