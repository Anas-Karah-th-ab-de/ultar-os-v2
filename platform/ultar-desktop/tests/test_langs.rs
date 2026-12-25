//! S29 of the UI plan (§3.6 "Layout-Schutz") for the shell: the test languages `xx-long` (every
//! text 40 % longer) and `xx-rtl` (mirrored layout, Latin text), installed as packs at run
//! time, on the bar, quick settings, the app grid and the start surfaces, the calendar, the
//! lock and sign-in screens and the system dialogs, on a compact and a wide screen. What each
//! surface draws is audited (`ultar_ui::audit`): no text is cut off unless it was shortened on
//! purpose with "…", no two texts are drawn over each other.

mod common;

use common::*;
use std::path::PathBuf;
use std::sync::OnceLock;
use ultar_bus::messages::auth::UserInfo;
use ultar_bus::messages::print::Connection;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::{AskPermission, Authenticate, Permission};
use ultar_desktop::dialog::{self, Dialogs, Question};
use ultar_desktop::lock::{self, LockState, SignInError};
use ultar_desktop::model::time::LocalTime;
use ultar_desktop::model::{Open, QuickPage, Shape, StartView};
use ultar_desktop::shell::Outcome;
use ultar_desktop::view::{Look, Target, View};
use ultar_i18n::Lang;
use ultar_lock_core::notes::Waiting;
use ultar_ui::audit;
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

fn test_langs() -> [Lang; 2] {
    static PACKS: OnceLock<PathBuf> = OnceLock::new();
    let root = PACKS.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("ultar-desktop-s29-{}", std::process::id()));
        let repo = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let parts = ultar_i18n::tooling::find_parts(&repo);
        for tag in ["xx-long", "xx-rtl"] {
            ultar_i18n::tooling::test_pack(&parts, tag, &dir).expect("test pack");
        }
        dir
    });
    ["xx-long", "xx-rtl"].map(|tag| {
        ultar_i18n::registry::register_dir(&root.join(tag)).expect("register the test pack")
    })
}

/// A compact screen and the boards' wide one.
const SCREENS: [Size; 2] = [Size::new(1024.0, 640.0), SCREEN];

/// Paints `view` and adds what the audit finds to `problems`.
fn audit_view(what: &str, view: &mut View, size: Size, problems: &mut Vec<String>) {
    let (_, drawn) = audit::record(|| render(view, size));
    for p in audit::problems(&drawn) {
        problems.push(format!("{what}: {p}"));
    }
}

fn user() -> UserInfo {
    UserInfo {
        name: "anas".into(),
        display_name: "Anas".into(),
        has_pin: true,
        admin: true,
    }
}

/// Found in the VM before the device run of 25 December 2026: "Benachrichtigun|gen", broken in
/// the middle of the word because the switch and the button took the rest of the line.
#[test]
fn the_heading_of_the_notifications_is_one_line_in_german() {
    let mut h = Harness::new(Lang::De, ThemeKind::Dark);
    h.shell.d.open = Open::Calendar;
    h.apply(Outcome::surfaces());
    let popup = h.popup.as_mut().unwrap();
    let size = popup.size;
    let (_, drawn) = audit::record(|| render(&mut popup.view, size));
    let heading = |t: &&audit::DrawnText| t.text == "Benachrichtigungen";
    let heading = drawn.texts.iter().find(heading).unwrap();
    assert_eq!(heading.lines.len(), 1, "{heading:?}");
}

fn shell_surfaces(lang: Lang, screen: Size, problems: &mut Vec<String>) {
    let cases: [(&str, Open); 16] = [
        ("desktop", Open::None),
        ("start", Open::Start(StartView::Home)),
        ("start-all", Open::Start(StartView::All)),
        ("quick-sound", Open::Quick(QuickPage::Sound)),
        ("quick-wifi", Open::Quick(QuickPage::Wifi)),
        ("quick-hidden", Open::Quick(QuickPage::WifiJoin)),
        ("quick", Open::Quick(QuickPage::Tiles)),
        ("quick-modes", Open::Quick(QuickPage::PowerModes)),
        ("calendar", Open::Calendar),
        ("overview", Open::Overview),
        ("apps", Open::Apps(None)),
        ("projection", Open::Projection(0)),
        ("power", Open::PowerMenu),
        ("menu-keyboard", Open::KeyboardMenu),
        ("menu-tile", Open::TileMenu(0)),
        ("helper", Open::Helper),
    ];
    for (name, open) in cases {
        let d = board_desktop(lang, ThemeKind::Dark);
        let mut h = Harness::shaped(d, lang, ThemeKind::Dark, Shape::default(), screen);
        if name == "calendar" {
            board_notes(&mut h.shell.d, lang);
        }
        if name.starts_with("start") || name.starts_with("quick-") {
            with_sound_and_recent(&mut h.shell.d);
            wifi_page(&mut h.shell.d, name == "quick-hidden");
        }
        if name == "helper" {
            helper_at_work(&mut h);
        }
        match open {
            Open::KeyboardMenu => h.click_bar(Target::Keyboard),
            Open::TileMenu(i) => h.right_bar(Target::App(i)),
            other => {
                h.shell.d.open = other;
                h.apply(Outcome::surfaces());
            }
        }
        let what = format!("{lang} {}x{} {name}", screen.w, screen.h);
        let bar_size = Size::new(screen.w, 56.0);
        audit_view(&format!("{what} bar"), &mut h.bar, bar_size, problems);
        if let Some(p) = &mut h.popup {
            let size = p.size;
            audit_view(&format!("{what} popup"), &mut p.view, size, problems);
        }
    }
}

/// The networks page with a connected saved network (or the hidden-network step).
fn wifi_page(d: &mut ultar_desktop::model::Desktop, hidden: bool) {
    use ultar_bus::messages::net::{NetState, NetworkInfo, SavedNetwork, WifiSecurity};
    d.svc.net = Some(NetState {
        wifi_present: true,
        wifi_on: true,
        ssid: Some("KM-Office".into()),
        networks_supported: true,
        ..NetState::default()
    });
    d.svc.wifi.set_networks(vec![NetworkInfo {
        ssid: "KM-Office".into(),
        bssid: "aa:bb:cc:dd:ee:ff".into(),
        signal_percent: 80,
        frequency_mhz: 5180,
        security: WifiSecurity::Wpa2Personal,
        known: true,
        joinable: true,
        connected: true,
    }]);
    d.svc.wifi.set_saved(vec![SavedNetwork {
        ssid: "KM-Office".into(),
        auto_connect: true,
        hidden: false,
    }]);
    if hidden {
        d.svc.wifi.ask_hidden();
    }
}

/// The helper thinking on a paired device, with a step of each state and one waiting.
fn helper_at_work(h: &mut Harness) {
    use ultar_bus::messages::agent::{Area, Brain, Progress, Step, StepOutcome};
    h.shell.d.overview.sources.helper = true;
    let helper = &mut h.shell.d.overview.helper;
    helper.brain = Some(Brain::Mesh("dev-1".into()));
    helper.lender = "Office PC".into();
    helper.ask("Tidy up and tell Sami I am late");
    for outcome in [
        StepOutcome::Done,
        StepOutcome::NotConfirmed,
        StepOutcome::Failed,
        StepOutcome::NotAllowed,
    ] {
        let mut step = Step::new("open_app", outcome, Area::Apps);
        step.detail = "org.ultar.phone".into();
        helper.progress(Progress::Step(step));
    }
    helper.progress(Progress::Waiting("send_text".into()));
}

fn lock_surfaces(lang: Lang, screen: Size, problems: &mut Vec<String>) {
    let tr = ultar_desktop::i18n::translator(lang).expect("catalogs");
    let look = Look::new(lang, ThemeKind::Dark);
    let t = LocalTime::at(BOARD_MS, 0);
    let mut s = LockState {
        user: Some(user()),
        notes: ["org.ultar.phone", "org.ultar.store"]
            .map(|app| Waiting::of(app, 1))
            .into(),
        ..LockState::default()
    };
    s.locked();
    let mut stages = vec![("lock", s.clone())];
    s.show_sign_in();
    stages.push(("lock-signin", s.clone()));
    s.error = Some(SignInError::Wrong);
    s.retry_until_ms = BOARD_MS + 4000;
    s.caps_lock = true;
    s.layouts = (vec!["ar".into(), "en".into()], 0);
    stages.push(("lock-wait", s));
    for (name, state) in stages {
        let mut v = lock::view::build(&state, (BOARD_MS, t), look, screen, &tr)
            .expect("lock view")
            .expect("a lock surface");
        let what = format!("{lang} {}x{} {name}", screen.w, screen.h);
        audit_view(&what, &mut v, screen, problems);
    }
}

/// The questions of the system itself: a permission, the administrator, keeping a setting.
fn system_questions() -> Vec<(&'static str, Question)> {
    vec![
        (
            "dialog-permission",
            Question::Permission(AskPermission {
                app_id: "org.ultar.camera".into(),
                app_name: "org.ultar.camera".into(),
                permission: Permission::Camera,
                reason: None,
            }),
        ),
        (
            "dialog-auth",
            Question::Authenticate(Authenticate {
                app_id: "org.ultar.settings".into(),
                app_name: "Settings".into(),
                action: ultar_bus::Text::key("desk.kbd.settings"),
                subject: None,
            }),
        ),
        (
            "dialog-owner",
            Question::Owner(ultar_bus::messages::sysdialog::AskOwner {
                doubt: ultar_bus::messages::sysdialog::Doubt::Voice,
            }),
        ),
        (
            "dialog-keep",
            Question::Keep {
                key: "display.mode".into(),
                value: SettingValue::Text("extend".into()),
            },
        ),
    ]
}

/// The questions about a document: signing it, adding a printer, printing it.
fn document_questions() -> Vec<(&'static str, Question)> {
    vec![
        (
            "dialog-docsign",
            Question::DocSign(ultar_bus::messages::docsign::AskDocSign {
                app_name: "app.pdf".into(),
                document: "Kaufvertrag Wohnung Berlin 2026 – endgültige Fassung.pdf".into(),
                signer: "anas".into(),
            }),
        ),
        (
            "dialog-print-add",
            Question::Print(ultar_bus::messages::print::AskPrint {
                app_name: "app.pdf".into(),
                address: "192.168.178.20:631".into(),
                ..Default::default()
            }),
        ),
        (
            "dialog-print",
            Question::Print(ultar_bus::messages::print::AskPrint {
                app_name: "app.pdf".into(),
                printer: "Brother MFC-L2750DW series".into(),
                address: "192.168.178.20:631".into(),
                document: Some("Kaufvertrag Wohnung Berlin 2026 – endgültige Fassung.pdf".into()),
                pages: 12,
                copies: 2,
                connection: Connection::Open,
            }),
        ),
        (
            "dialog-print-key",
            Question::Print(ultar_bus::messages::print::AskPrint {
                printer: "Brother MFC-L2750DW series".into(),
                address: "192.168.178.20:631".into(),
                connection: Connection::NewKey,
                ..Default::default()
            }),
        ),
    ]
}

/// The questions of the helper: one step of it, and forgetting what it keeps.
fn helper_questions() -> Vec<(&'static str, Question)> {
    vec![
        (
            "dialog-forget-one",
            Question::Forget(ultar_bus::messages::agent_memory::AskForget {
                entry: Some(
                    "سامر يفضّل الاتصال بعد الساعة 17:00 – call him about the contract".into(),
                ),
            }),
        ),
        (
            "dialog-consent",
            Question::Consent(ultar_bus::messages::sysdialog::AskConsent {
                app_id: "org.ultar.helper".into(),
                app_name: "helper".into(),
                subject: ultar_bus::messages::sysdialog::ActionSubject::new(
                    "send_text",
                    &[
                        ("number", "+49 30 1234567"),
                        ("text", "Bin in zehn Minuten da"),
                    ],
                ),
                why: Some(ultar_bus::Text::key("agent.confirm.data")),
            }),
        ),
        (
            "dialog-forget-all",
            Question::Forget(ultar_bus::messages::agent_memory::AskForget { entry: None }),
        ),
    ]
}

/// The password of an encrypted drive: to open it, and a new one.
fn drive_questions() -> Vec<(&'static str, Question)> {
    use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret};
    let ask = |purpose| {
        Question::DrivePassword(AskDrivePassword {
            drive: "صور الرحلة 2026".into(),
            purpose,
            ..AskDrivePassword::default()
        })
    };
    vec![
        ("dialog-drive-open", ask(DriveSecret::Again)),
        ("dialog-drive-new", ask(DriveSecret::New)),
    ]
}

fn dialog_surfaces(lang: Lang, problems: &mut Vec<String>) {
    let tr = ultar_desktop::i18n::translator(lang).expect("catalogs");
    let look = Look::new(lang, ThemeKind::Dark);
    let questions = system_questions().into_iter().chain(document_questions());
    let questions = questions.chain(helper_questions()).chain(drive_questions());
    for (name, q) in questions {
        let mut d = Dialogs {
            admin: Some(user()),
            owner: Some(user()),
            ..Dialogs::default()
        };
        d.ask(1, q, 0);
        let mut v = dialog::view::build(&d, 0, look, &tr)
            .expect("dialog view")
            .expect("a dialog");
        let size = v.ui.size();
        audit_view(&format!("{lang} {name}"), &mut v, size, problems);
    }
}

#[test]
fn s29_test_languages_on_every_shell_surface_cut_and_overlap_nothing() {
    let mut problems = Vec::new();
    for lang in test_langs() {
        assert!(lang.is_available() && !lang.is_built_in());
        for screen in SCREENS {
            shell_surfaces(lang, screen, &mut problems);
            lock_surfaces(lang, screen, &mut problems);
        }
        dialog_surfaces(lang, &mut problems);
    }
    problems.dedup();
    assert!(
        problems.is_empty(),
        "{} layout problems:\n{}",
        problems.len(),
        problems
            .iter()
            .take(120)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The audit sees the shell's texts at all (a broken recording would pass every surface).
#[test]
fn the_audit_records_the_texts_of_the_bar() {
    let [long, _] = test_langs();
    let mut h = Harness::shaped(
        board_desktop(long, ThemeKind::Dark),
        long,
        ThemeKind::Dark,
        Shape::default(),
        SCREEN,
    );
    let (_, drawn) = audit::record(|| render(&mut h.bar, Size::new(SCREEN.w, 56.0)));
    assert!(!drawn.texts.is_empty());
}

/// VM, 25.12.2026: the German heading over the notifications read "Benachrichtigun-gen", broken
/// inside the word, because its line held both controls besides.
#[test]
fn the_heading_of_the_notifications_is_one_line() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let d = board_desktop(lang, ThemeKind::Dark);
        let mut h = Harness::shaped(d, lang, ThemeKind::Dark, Shape::default(), SCREEN);
        board_notes(&mut h.shell.d, lang);
        h.shell.d.open = Open::Calendar;
        h.apply(Outcome::surfaces());
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        let title = tr.t("desk.cal.notes");
        let sheet = h.popup.as_mut().expect("the sheet");
        let (_, drawn) = audit::record(|| render(&mut sheet.view, sheet.size));
        let heading = drawn
            .texts
            .iter()
            .find(|t| t.text == title)
            .expect("the heading");
        assert_eq!(heading.lines.len(), 1, "{lang:?}: {:?}", heading.lines);
    }
}
