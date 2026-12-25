//! S29 of the UI plan (§3.6 "Layout-Schutz") for the phone: the test languages `xx-long`
//! (every text 40 % longer) and `xx-rtl` (mirrored layout, Latin text), installed as packs at
//! run time, on the home screen, the quick settings (tiles, who records, the Wi-Fi list and
//! its password step), recent apps, search, the lock screen and the system dialogs, on two
//! phone sizes. What each screen draws is audited (`ultar_ui::audit`): no text is cut off
//! unless it was shortened on purpose with "…", no two texts are drawn over each other.

mod common;

use common::*;
use std::path::PathBuf;
use std::sync::OnceLock;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::net::{JoinOutcome, NetLink, NetState, NetworkInfo, WifiSecurity};
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_bus::messages::sysdialog::{AskPermission, Permission};
use ultar_dialog_core::{Dialogs, Question};
use ultar_i18n::Lang;
use ultar_mobile::model::{Mobile, Panel, Screen};
use ultar_mobile::{Look, MobileApp};
use ultar_ui::audit;
use ultar_ui::geom::Size;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;

fn test_langs() -> [Lang; 2] {
    static PACKS: OnceLock<PathBuf> = OnceLock::new();
    let root = PACKS.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("ultar-mobile-s29-{}", std::process::id()));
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

const SIZES: [Size; 2] = [Size::new(360.0, 780.0), Size::new(412.0, 915.0)];

fn audit_ui(what: &str, ui: &mut Ui, problems: &mut Vec<String>) {
    let (_, drawn) = audit::record(|| ultar_ui::snapshot::render(ui).expect("render"));
    for p in audit::problems(&drawn) {
        problems.push(format!("{what}: {p}"));
    }
}

fn wifi(m: &mut Mobile) {
    m.go(Screen::Quick);
    m.status.net = Some(NetState {
        wifi_present: true,
        wifi_on: true,
        networks_supported: true,
        wifi_link: Some(NetLink::default()),
        ..NetState::default()
    });
    m.quick.panel = Some(Panel::Wifi);
    let n = |ssid: &str, security, connected| NetworkInfo {
        ssid: ssid.into(),
        bssid: String::new(),
        signal_percent: 64,
        frequency_mhz: 2412,
        security,
        known: connected,
        joinable: true,
        connected,
    };
    m.wifi.set_networks(vec![
        n("KM-Office", WifiSecurity::Wpa2Personal, true),
        n("Cafe Idlib", WifiSecurity::Open, false),
    ]);
}

/// The phone shell's screens, by name.
fn screens() -> Vec<(&'static str, Mobile)> {
    let mut out = vec![("lock", sample(true)), ("home", sample(false))];
    for screen in [Screen::Quick, Screen::Recents, Screen::Search] {
        let mut m = sample(false);
        m.go(screen);
        if screen == Screen::Search {
            m.query = "a".into();
        }
        out.push((
            match screen {
                Screen::Quick => "quick",
                Screen::Recents => "recents",
                _ => "search",
            },
            m,
        ));
    }
    let mut signs = sample(false);
    signs.go(Screen::Quick);
    signs.status.signs.set_camera(CameraUse::of(["camera"]));
    signs.status.signs.mic = MicState {
        in_use: true,
        users: vec!["app.phone".into()],
    };
    signs.status.signs.facts = Some(SecurityFacts {
        unsigned_allowed: Some(true),
        ..SecurityFacts::default()
    });
    out.push(("quick-signs", signs));
    let mut list = sample(false);
    wifi(&mut list);
    out.push(("wifi", list.clone()));
    let mut join = list;
    join.wifi
        .ask_password("KM-Office", WifiSecurity::Wpa2Personal);
    join.wifi.begin_join(true);
    join.wifi
        .joined("KM-Office", Some(JoinOutcome::WrongPassword));
    out.push(("wifi-join", join));
    let mut secure = sample(true);
    secure.status.signs.facts = Some(SecurityFacts {
        encrypted: Some(true),
        boot_verified: Some(true),
        ..SecurityFacts::default()
    });
    out.push(("lock-secure", secure));
    out.push(("helper-empty", helper(false)));
    out.push(("helper", helper(true)));
    out
}

/// The helper's page: before anything was asked, and with a request, its steps and its answer.
fn helper(asked: bool) -> Mobile {
    use ultar_bus::messages::agent::{AgentState, Answer, Area, Brain, Step, StepOutcome};
    use ultar_bus::{Text, TextArg};
    let mut m = sample(false);
    m.status.helper.state = Some(AgentState {
        brain: Brain::Local,
        ..AgentState::default()
    });
    if asked {
        m.status.helper.typed("Wo ist meine Rechnung vom Februar?");
        m.status.helper.send();
        let step = |area, outcome| Step {
            detail: "files://documents/invoice.pdf".into(),
            ..Step::new("find_files", outcome, area)
        };
        let answer = Answer {
            text: Text::key("agent.says").with(TextArg::Verbatim("Dokumente › Rechnungen".into())),
            steps: vec![
                step(Area::Documents, StepOutcome::Done),
                step(Area::Notifications, StepOutcome::NotConfirmed),
            ],
            ..Answer::default()
        };
        let asked = m.status.helper.talk[0].asked.clone();
        m.status.helper.answered(&asked, Some(answer));
    }
    m.go(Screen::Helper);
    m
}

fn dialog(lang: Lang, size: Size, problems: &mut Vec<String>) {
    let mut d = Dialogs::default();
    let ask = AskPermission {
        app_id: "org.ultar.files".into(),
        app_name: "Files".into(),
        permission: Permission::Camera,
        reason: None,
    };
    let _ = d.ask(1, Question::Permission(ask), 0);
    let env = PaintEnv::new(lang, ThemeKind::Dark);
    let tr = ultar_mobile::i18n::translator_or_keys(lang);
    let mut ui = Ui::new(env, InputMode::Touch, size, tr).expect("ui");
    ultar_mobile::dialog::build(&mut ui, &d, 0)
        .expect("dialog")
        .expect("a sheet");
    audit_ui(
        &format!("{lang} {}x{} dialog", size.w, size.h),
        &mut ui,
        problems,
    );
}

#[test]
fn s29_test_languages_on_every_phone_screen_cut_and_overlap_nothing() {
    let mut problems = Vec::new();
    for lang in test_langs() {
        assert!(lang.is_available() && !lang.is_built_in());
        for size in SIZES {
            for (name, m) in screens() {
                let look = Look::phone(lang, ThemeKind::Dark);
                let mut a = MobileApp::new(look, size, m).expect("shell");
                let what = format!("{lang} {}x{} {name}", size.w, size.h);
                audit_ui(&what, a.ui(), &mut problems);
            }
            dialog(lang, size, &mut problems);
        }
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

/// The audit sees the phone's texts at all (a broken recording would pass every screen).
#[test]
fn the_audit_records_the_texts_of_the_quick_settings() {
    let [long, _] = test_langs();
    let mut m = sample(false);
    m.go(Screen::Quick);
    let mut a = MobileApp::new(Look::phone(long, ThemeKind::Dark), SIZES[0], m).expect("shell");
    let (_, drawn) = audit::record(|| ultar_ui::snapshot::render(a.ui()).expect("render"));
    assert!(drawn.texts.len() > 10, "{} texts", drawn.texts.len());
}
