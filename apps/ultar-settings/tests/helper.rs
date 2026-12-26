//! Settings › Assistant, the helper's part, driven by clicks: the switches of what it
//! reaches are settings of the panel, and what it did is listed and forgotten on request
//! (docs/archiv/integration/ultar-agentd.md).

mod common;

use common::*;
use ultar_bus::messages::agent::{Activity, Area, Brain, Entry, Step, StepOutcome};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::view::helper::{ago, verdict};
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Tone;

fn shown(app: &App) -> String {
    let mut out = String::new();
    let mut stack = vec![app.ui.root()];
    stack.extend(app.view.dialog);
    while let Some(n) = stack.pop() {
        if let Some(w) = app.ui.widget(n) {
            out.push_str(&format!("{w:?}\n"));
        }
        stack.extend(app.ui.children(n).iter().rev());
    }
    out
}

fn press(app: &mut App, act: Act) {
    let node = app.view.node(act);
    click(app, node.unwrap_or_else(|| panic!("{act:?} not shown")));
}

fn entry(request: &str, outcome: StepOutcome) -> Entry {
    let mut step = Step::new("setting_set", outcome, Area::Settings);
    step.detail = "key=appearance.dark, value=true".to_owned();
    Entry {
        at: 0,
        request: request.to_owned(),
        by_voice: false,
        brain: Brain::Local,
        steps: vec![step],
        said: Text::default(),
    }
}

#[test]
fn what_the_helper_did_is_listed_with_its_outcome_and_forgotten_after_asking() {
    let world = board_world(1, true);
    let size = content_size(1440.0, 900.0);
    // a device without the helper shows no such section
    let plain = app(&world, Lang::En, ThemeKind::Dark, size, "assistant");
    assert!(!shown(&plain).contains("app.settings.helper.did"));

    world.borrow_mut().system.helper.activity = Some(Activity::default());
    let empty = app(&world, Lang::Ar, ThemeKind::Dark, size, "assistant");
    assert!(shown(&empty).contains("app.settings.helper.none"));
    assert!(
        empty.view.node(Act::HelperForget).is_none(),
        "nothing to forget"
    );

    let entries = vec![
        entry("make it dark", StepOutcome::Done),
        entry("and again", StepOutcome::NotAllowed),
    ];
    world.borrow_mut().system.helper.activity = Some(Activity { entries });
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "assistant");
    let text = shown(&app);
    for wanted in [
        "make it dark",
        "and again",
        "appearance.dark",
        "app.settings.helper.done",
        "app.settings.helper.refused",
        "app.settings.helper.line",
        "قبل ",
        " يوم",
    ] {
        assert!(text.contains(wanted), "{wanted}: {text}");
    }

    press(&mut app, Act::HelperForget);
    assert!(log(&world).iter().all(|l| l != "agent.clear_activity"));
    press(&mut app, Act::DialogOk);
    assert_eq!(log(&world).last().unwrap(), "agent.clear_activity");
    assert!(shown(&app).contains("app.settings.helper.none"));
}

/// "Einstellungen: appearance.theme · light" stood there, and "vor 9 Min. ·" with nothing behind
/// the dot (G1, 26.12.2026).
#[test]
fn a_step_is_told_as_the_system_asks_for_it_and_nothing_stands_behind_a_dot() {
    let world = board_world(1, true);
    let size = content_size(1440.0, 900.0);
    let mut steps = vec![
        entry("Hell", StepOutcome::Done),
        entry("Ton aus", StepOutcome::Done),
        entry("Was kannst du?", StepOutcome::Done),
        entry("Rechnung", StepOutcome::Done),
    ];
    steps[0].steps[0].detail = "appearance.theme · light".into();
    steps[1].steps[0] = Step::new("mute", StepOutcome::Done, Area::Sound);
    steps[1].steps[0].detail = "true".into();
    steps[2].steps.clear();
    steps[3].steps[0] = Step::new("sheet_write", StepOutcome::Done, Area::Documents);
    steps[3].steps[0].detail = "ausgaben.xlsx · D5 · 42".into();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    for e in &mut steps {
        e.at = now.as_ref().unwrap().as_secs() - 9 * 60;
    }
    world.borrow_mut().system.helper.activity = Some(Activity { entries: steps });
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "assistant");
    let plain = |text: &str| text.replace(['\u{2068}', '\u{2069}'], "");
    let tree = app.ui.a11y_tree();
    let lines: Vec<String> = (tree.iter().filter_map(|n| n.value.as_ref()))
        .map(|value| plain(&value.resolve(app.ui.translator())))
        .collect();
    for wanted in [
        "9 min ago · Set Appearance › Theme to “Light”",
        "9 min ago · Switch the sound off",
        "9 min ago",
        "9 min ago · Documents: ausgaben.xlsx · D5 · 42",
    ] {
        assert!(lines.iter().any(|l| l == wanted), "{wanted}: {lines:#?}");
    }
}

/// "1 Abläufe", "1 Notizen · 0 Aufgaben" (G1, 26.12.2026): every form of every language.
#[test]
fn one_is_told_as_one() {
    use ultar_i18n::{Arg, Translator};
    let read = |lang: &str| {
        let file = format!("apps/ultar-settings/locales/{lang}.ftl");
        std::fs::read_to_string(repo().join(file)).unwrap()
    };
    let say = |lang: Lang, key: &str, args: &[(&str, i64)]| {
        let mut tr = Translator::new(lang);
        tr.add_source(lang, &read(lang.code())).unwrap();
        let args: Vec<_> = args.iter().map(|(n, v)| (*n, Arg::Int(*v))).collect();
        tr.t_args(key, &args)
    };
    let counts = |lang, notes, tasks| {
        let key = "app.settings.memory.counts";
        say(lang, key, &[("notes", notes), ("tasks", tasks)])
    };
    assert_eq!(counts(Lang::De, 1, 0), "1 Notiz · 0 Aufgaben");
    assert_eq!(counts(Lang::De, 2, 1), "2 Notizen · 1 Aufgabe");
    assert_eq!(counts(Lang::En, 1, 2), "1 note · 2 tasks");
    assert_eq!(counts(Lang::Ar, 0, 2), "لا ملاحظات · مهمتان");
    assert_eq!(counts(Lang::Ar, 3, 11), "3 ملاحظات · 11 مهمةً");
    let flows = |lang, n| say(lang, "app.settings.flows.count", &[("n", n)]);
    for (lang, n, wanted) in [
        (Lang::De, 1, "1 Ablauf"),
        (Lang::De, 3, "3 Abläufe"),
        (Lang::Ar, 1, "إجراء واحد"),
        (Lang::Ar, 5, "5 إجراءات"),
    ] {
        assert_eq!(flows(lang, n), wanted);
    }
    let days = |lang, n| say(lang, "app.settings.helper.ago.days", &[("n", n)]);
    for (lang, n, wanted) in [
        (Lang::De, 1, "vor 1 Tag"),
        (Lang::De, 3, "vor 3 Tagen"),
        (Lang::Ar, 2, "قبل يومين"),
        (Lang::Ar, 4, "قبل 4 أيام"),
    ] {
        assert_eq!(days(lang, n), wanted);
    }
}

#[test]
fn a_request_is_judged_by_its_worst_step() {
    let mut e = entry("x", StepOutcome::Done);
    assert_eq!(verdict(&e).map(|v| v.1), Some(Tone::Success));
    e.steps
        .push(Step::new("wifi", StepOutcome::NotConfirmed, Area::Network));
    assert_eq!(verdict(&e).map(|v| v.1), Some(Tone::Warning));
    e.steps
        .push(Step::new("wifi", StepOutcome::NotAllowed, Area::Network));
    assert_eq!(verdict(&e).map(|v| v.1), Some(Tone::Danger));
    e.steps.clear();
    assert_eq!(verdict(&e), None, "it only answered");
    assert_eq!(ago(0, 59 * 60), ("app.settings.helper.ago.minutes", 59));
    assert_eq!(ago(0, 5 * 3600), ("app.settings.helper.ago.hours", 5));
    assert_eq!(ago(0, 3 * 86400), ("app.settings.helper.ago.days", 3));
}

#[test]
fn every_text_of_the_section_exists_in_all_three_languages() {
    let read = |lang: &str| {
        let file = format!("apps/ultar-settings/locales/{lang}.ftl");
        std::fs::read_to_string(repo().join(file)).unwrap()
    };
    let keys = |text: &str| -> Vec<String> {
        let lines = text.lines().filter_map(|l| l.split(" = ").next());
        let ours = lines.filter(|k| k.starts_with("app.settings.helper."));
        ours.map(str::to_owned).collect()
    };
    let english = keys(&read("en"));
    assert!(english.len() > 20);
    assert_eq!(keys(&read("ar")), english);
    assert_eq!(keys(&read("de")), english);
    for area in Area::ALL {
        let key = format!("app.settings.helper.area.{}", area.id());
        assert!(english.contains(&key), "{key}");
    }
}

/// "What the helper may do" (UI plan §3.4): acting is off until the person switches it on,
/// sending, deleting, paying and system changes always ask (there is no switch for that),
/// and the cloud model shows whether it is in use.
#[test]
fn what_the_helper_may_do_says_acting_is_off_until_switched_on_and_danger_always_asks() {
    let world = board_world(1, true);
    let size = content_size(1440.0, 900.0);
    let off = app(&world, Lang::Ar, ThemeKind::Dark, size, "assistant");
    let text = shown(&off);
    for wanted in [
        "app.settings.helper.may",
        "app.settings.helper.acts.off",
        "app.settings.helper.asks.always",
        "app.settings.helper.cloud.off",
    ] {
        assert!(text.contains(wanted), "{wanted}");
    }
    assert!(!text.contains("app.settings.helper.acts.on"));
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().unwrap();
        let panel = panels.iter_mut().find(|p| p.id == "assistant").unwrap();
        let mut act = panel.items[0].clone();
        act.key = ultar_bus::messages::agent::ACT_KEY.into();
        act.value = ultar_bus::messages::settings::SettingValue::Flag(true);
        panel.items.push(act);
        w.system.cloud = Some(cloud_configured());
    }
    let on = app(&world, Lang::En, ThemeKind::Light, size, "assistant");
    let text = shown(&on);
    assert!(text.contains("app.settings.helper.acts.on"));
    assert!(text.contains("app.settings.helper.cloud.on"));
    assert!(
        text.contains("app.settings.helper.asks.always"),
        "never switched off"
    );
}

/// The switch "the assistant may act" below changes what the page says above it at once, not
/// only when it is opened again (device run of 25.12.2026: it still said "off"); the page stays
/// where the person is.
#[test]
fn what_the_helper_may_do_follows_its_switch_on_the_open_page() {
    let world = board_world(1, true);
    let index = {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().unwrap();
        let panel = panels.iter_mut().find(|p| p.id == "assistant").unwrap();
        let mut act = panel.items[0].clone();
        act.key = ultar_bus::messages::agent::ACT_KEY.into();
        act.kind = ultar_bus::messages::settings::ItemKind::Toggle;
        act.value = ultar_bus::messages::settings::SettingValue::Flag(false);
        panel.items.push(act);
        panel.items.len() - 1
    };
    // low enough that the switch has to be scrolled to
    let size = content_size(1440.0, 300.0);
    let mut app = app(&world, Lang::De, ThemeKind::Dark, size, "assistant");
    let says = |app: &App, on: bool| {
        let (yes, no) = (
            "app.settings.helper.acts.on",
            "app.settings.helper.acts.off",
        );
        let text = shown(app);
        (text.contains(yes), text.contains(no)) == (on, !on)
    };
    assert!(says(&app, false));
    let main = app.view.main.unwrap();
    let mut at = 0.0;
    for on in [true, false, true] {
        press(&mut app, Act::PanelItem(index));
        assert!(says(&app, on), "the row above says {on} at once");
        let there = app.ui.scroll_offset(main).unwrap();
        assert!(there > 0.0 && (at == 0.0 || at == there), "{at} {there}");
        at = there;
        let switch = app.view.node(Act::PanelItem(index));
        assert_eq!(
            app.ui.focused(),
            switch,
            "the person is still on the switch"
        );
        app.poll().unwrap();
        assert!(says(&app, on));
    }
}

fn cloud_configured() -> ultar_bus::messages::llm_cloud::CloudState {
    ultar_bus::messages::llm_cloud::CloudState {
        configured: true,
        ..Default::default()
    }
}
