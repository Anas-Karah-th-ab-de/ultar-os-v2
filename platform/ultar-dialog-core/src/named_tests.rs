//! A setting, a switch and a flow in the words of their question; what has no name stays as it is.

use super::*;
use ultar_bus::messages::agent::StepOutcome;
use ultar_bus::messages::sysdialog::QUESTION_PARTS;

/// The Arabic, English or (from the source tree) German sentence, as the shells say it.
fn say_in(lang: ultar_i18n::Lang) -> impl Fn(&Text) -> String {
    let mut tr = ultar_i18n::Translator::new(lang);
    for part in &QUESTION_PARTS {
        tr.add_part(part).unwrap();
    }
    move |text: &Text| {
        let values: Vec<String> = (text.args.iter())
            .map(|arg| match arg {
                TextArg::Verbatim(text) => text.clone(),
                TextArg::Number(number) => number.to_string(),
                TextArg::Key(key) => tr.t(key).into_owned(),
            })
            .collect();
        let names: Vec<String> = (0..values.len()).map(|i| format!("arg{i}")).collect();
        let args: Vec<(&str, ultar_i18n::Arg<'_>)> = names
            .iter()
            .zip(&values)
            .map(|(name, value)| (name.as_str(), ultar_i18n::Arg::Str(value)))
            .collect();
        tr.t_args(&text.key, &args)
    }
}

fn told(subject: &ActionSubject) -> String {
    told_with(&VolumesState::default(), subject)
}

/// What the words say when the drive service told `state`.
fn told_with(state: &VolumesState, subject: &ActionSubject) -> String {
    let (say, tr) = (
        say_in(ultar_i18n::Lang::De),
        ultar_i18n::Translator::new(ultar_i18n::Lang::De),
    );
    let drives = Drives {
        told: state,
        tr: &tr,
    };
    say(&shown(subject, drives, &say))
}

fn theme(value: &str) -> ActionSubject {
    let args = [
        ("key", "appearance.theme"),
        ("value", value),
        ("panel", "appearance"),
    ];
    ActionSubject::new(SETTING, &args)
}

fn kept(trigger: &FlowTrigger, steps: &[ActionSubject]) -> ActionSubject {
    let when = serde_json::to_string(trigger).unwrap();
    let steps = serde_json::to_string(steps).unwrap();
    let args = [("name", "Hell"), ("when", &when), ("steps", &steps)];
    ActionSubject::new(FLOW, &args)
}

/// What stood in the dialog on 25.12.2026 was `setting_set key=ui_theme value=light`.
#[test]
fn a_setting_is_named_as_the_settings_app_names_it() {
    assert_eq!(
        told(&theme("light")),
        "Aussehen › Farbwelt auf „Hell“ stellen"
    );
    let switch = |on: &str| {
        let args = [
            ("key", "display.night_light.enabled"),
            ("on", on),
            ("panel", "display"),
        ];
        told(&ActionSubject::new(SETTING, &args))
    };
    assert_eq!(switch("true"), "Anzeige › Nachtlicht einschalten");
    assert_eq!(switch("false"), "Anzeige › Nachtlicht ausschalten");
    // one for each screen: which one is said; no panel: the name alone
    let screen = [("key", "display.eDP-1.orientation"), ("value", "portrait")];
    assert_eq!(
        told(&ActionSubject::new(SETTING, &screen)),
        "Ausrichtung (eDP-1) auf „Hochformat“ stellen"
    );
    // counter-check: no such setting, no such choice, a text that only looks like a switch
    let odd = [("key", "ui_theme"), ("value", "light")];
    assert_eq!(
        told(&ActionSubject::new(SETTING, &odd)),
        "Die Einstellung ui_theme auf „light“ ändern"
    );
    assert_eq!(
        told(&theme("pink")),
        "Aussehen › Farbwelt auf „pink“ stellen"
    );
    assert_eq!(
        told(&theme("true")),
        "Aussehen › Farbwelt auf „true“ stellen"
    );
}

/// `appearance.theme · light` stood in the list of what the helper did (G1, 26.12.2026).
#[test]
fn a_step_is_told_in_the_words_of_its_question() {
    let say = say_in(ultar_i18n::Lang::De);
    let panel = |key: &str| {
        let id = key.starts_with("appearance.").then_some("appearance");
        id.map(str::to_owned)
    };
    let step = |tool: &str, detail: &str| {
        let mut step = Step::new(tool, StepOutcome::Done, Default::default());
        step.detail = detail.to_owned();
        super::told(&step, &panel, &say)
    };
    for (tool, detail, wanted) in [
        (
            SETTING,
            "appearance.theme · light",
            "Aussehen › Farbwelt auf „Hell“ stellen",
        ),
        // the panel is not known here; what is on or off is switched
        (
            SETTING,
            "display.night_light.enabled · true",
            "Nachtlicht einschalten",
        ),
        (
            SETTING,
            "appearance.theme · a · b",
            "Aussehen › Farbwelt auf „a · b“ stellen",
        ),
        ("wifi", "false", "Das WLAN ausschalten"),
        ("mute", "true", "Den Ton ausschalten"),
        ("media", "next", "Zum nächsten Titel springen"),
        ("set_volume", "20", "Die Lautstärke auf 20 % stellen"),
    ] {
        assert_eq!(step(tool, detail).as_deref(), Some(wanted), "{detail}");
    }
    // no such setting, nothing named, a value cut away, a tool whose detail speaks for itself
    for (tool, detail) in [
        (SETTING, "ui_theme · light"),
        (SETTING, "appearance.theme"),
        (SETTING, ""),
        ("wifi", "maybe"),
        ("media", "rewind"),
        ("office_change", "ausgaben.xlsx · D5 · 42"),
        ("battery", ""),
    ] {
        assert_eq!(step(tool, detail), None, "{tool} {detail}");
    }
}

/// The settings service asks in its own words, with the same names.
#[test]
fn the_question_of_the_settings_service_names_the_setting() {
    let args = [
        ("key", "display.night_light.enabled"),
        ("on", "true"),
        ("panel", "display"),
    ];
    assert_eq!(
        told(&ActionSubject::new(ACTION_SET, &args)),
        "Die Einstellung „Anzeige › Nachtlicht“ auf „An“ ändern. Nur ein Verwalter dieses \
         Geräts darf sie ändern."
    );
    let reset = [("key", "appearance.theme")];
    let reset = told(&ActionSubject::new(ACTION_RESET, &reset));
    assert!(reset.starts_with("Die Einstellung „Farbwelt“ auf ihren Standard"));
}

#[test]
fn a_flow_says_when_it_runs_and_what_each_step_does() {
    let every = |minutes| FlowTrigger::Every { minutes };
    assert_eq!(
        told(&kept(&every(5), &[theme("light")])),
        "Den Ablauf „Hell“ aufbewahren. Er läuft alle 5 Minuten: Aussehen › Farbwelt auf „Hell“ \
         stellen"
    );
    let two = [
        ActionSubject::new("wifi", &[("on", "false")]),
        ActionSubject::new("set_volume", &[("percent", "20")]),
    ];
    let daily = FlowTrigger::Daily { minute: 450 };
    let words = told(&kept(&daily, &two));
    let wanted = "täglich um 07:30: \n1. Das WLAN ausschalten\n2. Die Lautstärke auf 20 % stellen";
    assert!(words.ends_with(wanted), "{words}");
    let folder = FlowTrigger::Folder {
        id: "0123456789abcdef".into(),
        name: "Dokumente › Rechnungen".into(),
    };
    for (trigger, wanted) in [
        (every(60), "läuft jede Stunde:"),
        (every(120), "läuft alle 2 Stunden:"),
        (every(90), "läuft alle 90 Minuten:"),
        (FlowTrigger::Message, "wenn eine Nachricht kommt:"),
        (FlowTrigger::Device, "wenn ein Gerät verbunden wird:"),
        (
            folder,
            "wenn in „Dokumente › Rechnungen“ eine neue Datei liegt:",
        ),
        (FlowTrigger::Manual, "nur auf deine Bitte:"),
    ] {
        let words = told(&kept(&trigger, &two));
        assert!(words.contains(wanted), "{words}");
    }
}

/// The name may come from a document the model read: it does not turn the question around.
#[test]
fn the_name_of_a_flow_hides_nothing() {
    let when = serde_json::to_string(&FlowTrigger::Device).unwrap();
    let steps = serde_json::to_string(&[theme("light")]).unwrap();
    let name = "He\u{202E}ll";
    let args = [("name", name), ("when", &when), ("steps", &steps)];
    let words = told(&ActionSubject::new(FLOW, &args));
    assert!(words.starts_with("Den Ablauf „He\u{FFFD}ll“"), "{words}");
}

/// Counter-check: a flow that cannot be read, is empty or holds a flow is shown as it is.
#[test]
fn a_flow_that_is_not_understood_is_shown_as_it_is() {
    let raw = |when: &str, steps: &str| {
        let args = [("name", "X"), ("when", when), ("steps", steps)];
        told(&ActionSubject::new(FLOW, &args))
    };
    let device = serde_json::to_string(&FlowTrigger::Device).unwrap();
    let inner = [kept(&FlowTrigger::Device, &[theme("light")])];
    let inner = serde_json::to_string(&inner).unwrap();
    for (when, steps) in [
        ("every 5m", "setting_set key=ui_theme value=light"),
        (device.as_str(), "setting_set key=ui_theme value=light"),
        (device.as_str(), "[]"),
        (device.as_str(), inner.as_str()),
    ] {
        let words = raw(when, steps);
        assert!(words.contains(when) && words.contains(steps), "{words}");
    }
}

/// A switch says what it does; a value that is none stays visible.
#[test]
fn a_switch_is_switched_on_or_off() {
    let one =
        |tool: &str, name: &str, value: &str| told(&ActionSubject::new(tool, &[(name, value)]));
    assert_eq!(one("wifi", "on", "true"), "Das WLAN einschalten");
    assert_eq!(one("mute", "on", "on"), "Den Ton ausschalten");
    assert_eq!(
        one("media", "button", "next"),
        "Zum nächsten Titel springen"
    );
    assert!(one("wifi", "on", "maybe").contains("maybe"));
    assert!(one("media", "button", "eject").contains("eject"));
}

/// A step on a drive names it as the person knows it, before the drive service said a word too,
/// and never by its folder, which the kernel named.
#[test]
fn a_step_of_a_flow_names_the_drive() {
    let copy = ActionSubject::new(
        "file_open",
        &[
            ("place", "files://removable/usb0-2048/Rechnung.pdf"),
            ("page", ""),
        ],
    );
    let eject = ActionSubject::new("eject", &[("drive", "kern:usb0-2048")]);
    assert!(on_a_drive(std::slice::from_ref(&copy)) && on_a_drive(std::slice::from_ref(&eject)));
    assert!(!on_a_drive(&[theme("light")]) && !on_a_drive(&[]));
    let flow = kept(&FlowTrigger::Device, &[copy, eject]);
    let stick = ultar_bus::messages::volumes::Mounted {
        id: "kern:usb0-2048".into(),
        uri: "file:///media/usb0-2048".into(),
        label: "FOTOS".into(),
        ..Default::default()
    };
    let state = VolumesState {
        mounted: vec![stick],
        ..VolumesState::default()
    };
    let known = told_with(&state, &flow);
    assert_eq!(known.matches("FOTOS").count(), 2, "{known}");
    let unknown = told(&flow);
    assert_eq!(unknown.matches("USB-Speicher").count(), 2, "{unknown}");
    for words in [known, unknown] {
        assert!(!words.contains("usb0"), "{words}");
    }
}
