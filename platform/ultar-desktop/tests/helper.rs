//! The helper's sheet (boards HelperSheet, HelperConfirm), driven by keys and clicks:
//! Super+H, typing a request, each step as it happens, a step that waits for the person,
//! stopping, and the way to what the helper may do.

mod common;

use common::*;
use ultar_bus::messages::agent::{
    Answer, Area, AskMode, Brain, Card, CardState, Progress, Step, StepOutcome,
};
use ultar_bus::{Text, TextArg};
use ultar_desktop::model::services::Call;
use ultar_desktop::model::Open;
use ultar_desktop::shell::Effect;
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

const SUPER_H: u16 = 35;

fn calls(effects: &[Effect]) -> Vec<Call> {
    let service = |e: &Effect| match e {
        Effect::Service(call) => Some(call.clone()),
        _ => None,
    };
    effects.iter().filter_map(service).collect()
}

fn shown(h: &Harness) -> String {
    let view = &h.popup.as_ref().expect("the sheet is open").view;
    let mut out = String::new();
    let mut stack = vec![view.ui.root()];
    while let Some(n) = stack.pop() {
        if let Some(w) = view.ui.widget(n) {
            out.push_str(&format!("{w:?}\n"));
        }
        stack.extend(view.ui.children(n).iter().rev());
    }
    out
}

/// Stop and Send are always on the sheet; whether they can be pressed now.
fn disabled(h: &Harness, target: Target) -> bool {
    let view = &h.popup.as_ref().expect("the sheet is open").view;
    let node = view.node(&target).expect("on the sheet");
    view.ui.is_disabled(node)
}

fn open(lang: Lang) -> Harness {
    let mut h = Harness::new(lang, ThemeKind::Dark);
    // no helper service: the sheet opens, says that the helper is off and offers its settings
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Helper);
    assert!(shown(&h).contains("desk.helper.off"));
    assert!(h.popup_target(&Target::HelperSettings) && !h.popup_target(&Target::HelperSend));
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::None);
    h.shell.d.overview.sources.helper = true;
    h.shell.d.overview.helper.brain = Some(Brain::Local);
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Helper);
    h
}

fn step(tool: &str, area: Area, detail: &str, outcome: StepOutcome) -> Step {
    let mut step = Step::new(tool, outcome, area);
    step.detail = detail.to_owned();
    step
}

#[test]
fn a_request_is_typed_sent_and_shows_every_step_and_the_answer() {
    let mut h = open(Lang::Ar);
    let empty = shown(&h);
    assert!(empty.contains("desk.helper.empty") && empty.contains("desk.helper.brain.local"));
    assert!(!disabled(&h, Target::HelperSend) && disabled(&h, Target::HelperStop));

    h.type_popup("make it dark");
    assert_eq!(h.shell.d.overview.helper.query, "make it dark");
    h.key_popup(Key::Enter);
    assert_eq!(
        calls(&h.take()),
        [Call::AskHelper("make it dark".into(), AskMode::Auto)]
    );
    let busy = shown(&h);
    assert!(busy.contains("make it dark") && busy.contains("desk.helper.thinking"));
    assert!(!disabled(&h, Target::HelperStop) && disabled(&h, Target::HelperSend));
    assert!(
        h.shell.d.overview.helper.query.is_empty(),
        "the field is free again"
    );
    // while it runs, a second request is not sent
    h.type_popup("more");
    h.key_popup(Key::Enter);
    assert!(calls(&h.take()).is_empty());

    // a step arrives while the helper is still at it
    let done = step(
        "setting_set",
        Area::Settings,
        "appearance.dark=true",
        StepOutcome::Done,
    );
    assert!(h
        .shell
        .d
        .overview
        .helper
        .progress(Progress::Step(done.clone())));
    h.apply(ultar_desktop::shell::Outcome::surfaces());
    let live = shown(&h);
    for wanted in [
        "desk.helper.area.settings",
        "appearance.dark=true",
        "desk.helper.step.done",
    ] {
        assert!(live.contains(wanted), "{wanted}");
    }

    let answer = Answer {
        text: Text::key("agent.says").with(TextArg::Verbatim("It is dark now.".into())),
        brain: Brain::Local,
        steps: vec![done],
    };
    assert!(h.shell.d.overview.helper.answer("make it dark", answer));
    h.apply(ultar_desktop::shell::Outcome::surfaces());
    let text = shown(&h);
    assert!(text.contains("It is dark now.") && !text.contains("desk.helper.thinking"));
    assert!(!disabled(&h, Target::HelperSend) && disabled(&h, Target::HelperStop));
}

#[test]
fn a_step_that_waits_for_the_person_says_so_and_waiting_can_be_stopped() {
    let mut h = open(Lang::En);
    h.type_popup("restart");
    h.click_popup(Target::HelperSend);
    assert_eq!(
        calls(&h.take()),
        [Call::AskHelper("restart".into(), AskMode::Auto)]
    );
    let refused = step(
        "setting_set",
        Area::Settings,
        "assistant.reach.power=true",
        StepOutcome::NotAllowed,
    );
    h.shell.d.overview.helper.progress(Progress::Step(refused));
    h.shell
        .d
        .overview
        .helper
        .progress(Progress::Waiting("restart".into()));
    h.apply(ultar_desktop::shell::Outcome::surfaces());
    let text = shown(&h);
    for wanted in [
        "desk.helper.step.refused",
        "desk.helper.waiting",
        "agent.action.restart",
    ] {
        assert!(text.contains(wanted), "{wanted}: {text}");
    }

    h.click_popup(Target::HelperStop);
    let text = shown(&h);
    assert!(text.contains("desk.helper.stopped") && !text.contains("desk.helper.waiting\""));
    assert!(
        text.contains("desk.helper.step.refused"),
        "what was done stays listed"
    );
    // the late answer is not shown as if it were waited for
    assert!(!h
        .shell
        .d
        .overview
        .helper
        .answer("restart", Answer::default()));

    h.click_popup(Target::HelperSettings);
    let effects = h.take();
    assert!(
        effects
            .iter()
            .any(|e| format!("{e:?}").contains("assistant")),
        "Settings opens on the assistant's page: {effects:?}"
    );
}

#[test]
fn asking_from_the_search_opens_the_sheet_and_the_quick_settings_have_its_button() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    h.shell.d.overview.sources.helper = true;
    let out = h.shell.toggle(Open::Overview);
    h.apply(out);
    h.type_popup("mute the sound please");
    h.key_popup(Key::Enter);
    // nothing else matches: Enter asks the helper, and its sheet opens with the request
    assert_eq!(h.shell.d.open, Open::Helper);
    assert_eq!(h.shell.d.overview.helper.turns.len(), 1);
    assert!(calls(&h.take()).contains(&Call::AskHelper(
        "mute the sound please".into(),
        AskMode::Auto
    )));

    let out = h
        .shell
        .toggle(Open::Quick(ultar_desktop::model::QuickPage::Tiles));
    h.apply(out);
    assert!(h.popup_target(&Target::Assistant));
    h.click_popup(Target::Assistant);
    assert_eq!(h.shell.d.open, Open::Helper);
    // while a request runs, another one from the search is answered as a notification
    let hit = ultar_desktop::model::search::Hit::Helper("and louder".into());
    let out = h.shell.on_popup(
        &Target::Result(hit),
        &ultar_ui::event::ActionKind::Activated,
    );
    h.apply(out);
    assert_eq!(h.shell.d.overview.helper.turns.len(), 1);
    assert!(calls(&h.take()).contains(&Call::AskHelper("and louder".into(), AskMode::Auto)));
}

#[test]
fn every_text_of_the_sheet_exists_in_all_three_languages() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read =
        |lang: &str| std::fs::read_to_string(repo.join(format!("locales/{lang}.ftl"))).unwrap();
    let keys = |text: &str| -> Vec<String> {
        let lines = text.lines().filter_map(|l| l.split(" = ").next());
        let ours = lines.filter(|k| k.starts_with("desk.helper.") || *k == "desk.qs.assistant");
        ours.map(str::to_owned).collect()
    };
    let english = keys(&read("en"));
    assert!(english.len() > 30);
    assert_eq!(keys(&read("ar")), english);
    assert_eq!(keys(&read("de")), english);
    for area in Area::ALL {
        assert!(english.contains(&format!("desk.helper.area.{}", area.id())));
    }
}

#[test]
fn stop_and_esc_stop_the_helper_itself_and_esc_closes_only_when_idle() {
    let mut h = open(Lang::En);
    h.type_popup("clean up");
    h.key_popup(Key::Enter);
    h.take();
    h.key_popup(Key::Escape);
    assert_eq!(calls(&h.take()), [Call::StopHelper]);
    assert_eq!(h.shell.d.open, Open::Helper, "the first Esc only stops");
    assert!(shown(&h).contains("desk.helper.stopped"));
    h.key_popup(Key::Escape);
    assert_eq!(h.shell.d.open, Open::None);
}

#[test]
fn the_tab_says_how_the_request_is_meant_and_incognito_is_a_setting() {
    let mut h = open(Lang::De);
    assert!(h.popup_target(&Target::HelperMode) && h.popup_target(&Target::HelperIncognito));
    assert!(h.shell.d.overview.helper.choose(1));
    assert!(!h.shell.d.overview.helper.choose(1), "already chosen");
    assert!(!h.shell.d.overview.helper.choose(9));
    h.type_popup("how full is the disk");
    h.key_popup(Key::Enter);
    let ask = Call::AskHelper("how full is the disk".into(), AskMode::General);
    assert_eq!(calls(&h.take()), [ask]);

    // Super+Shift+P
    let out = h.shell.on_shell_key_with(25, true);
    h.apply(out);
    assert!(h.shell.d.overview.helper.incognito);
    let set = h.take().into_iter().any(|e| {
        matches!(e, Effect::Setting(k, ultar_bus::messages::settings::SettingValue::Flag(true))
            if k == "assistant.incognito")
    });
    assert!(set, "the setting is written");
    assert!(shown(&h).contains("desk.helper.incognito.note"));
}

/// Without the helper's service the sheet has no button that does nothing: incognito
/// could not be set (nobody keeps a list), so it cannot be pressed; Stop waits for a
/// request; the way to Settings › Assistant stays.
#[test]
fn without_the_helper_no_button_of_the_sheet_is_a_dead_click() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    assert!(shown(&h).contains("desk.helper.off"));
    assert!(
        disabled(&h, Target::HelperIncognito),
        "incognito without the helper would be a dead click"
    );
    assert!(disabled(&h, Target::HelperStop));
    assert!(!disabled(&h, Target::HelperSettings));
    // once the service is there, incognito can be pressed again
    h.shell.d.overview.sources.helper = true;
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    assert!(!disabled(&h, Target::HelperIncognito));
}

#[test]
fn a_card_of_a_request_asked_elsewhere_becomes_a_notice_the_own_one_does_not() {
    use ultar_desktop::model::helper::CardNote;
    let card = |id, state| Card {
        id,
        state,
        request: String::new(),
        text: Text::key("agent.says"),
    };
    let mut h = open(Lang::En);
    let helper = &mut h.shell.d.overview.helper;
    assert_eq!(helper.card(card(1, CardState::Working)), CardNote::Quiet);
    assert_eq!(
        helper.card(card(1, CardState::NeedsYou)),
        CardNote::NeedsYou
    );
    assert_eq!(
        helper.card(card(1, CardState::Done)),
        CardNote::Said(Text::key("agent.says"))
    );
    // asked here: its card is only followed
    assert!(helper.ask("mute").is_some());
    assert_eq!(helper.card(card(2, CardState::Working)), CardNote::Quiet);
    assert_eq!(helper.card(card(2, CardState::NeedsYou)), CardNote::Quiet);
    assert_eq!(helper.card(card(2, CardState::Done)), CardNote::Quiet);
    assert_eq!(helper.turns.own(), None);
}

/// Closes the sheet and opens it again.
fn open_anew(h: &mut Harness) {
    for _ in 0..2 {
        let out = h.shell.on_shell_key(SUPER_H);
        h.apply(out);
    }
}

fn packs(installed_standard: bool) -> ultar_bus::messages::model::ModelState {
    use ultar_bus::messages::model::{Fit, ModelState, Pack};
    let pack = |id: &str, tier: &str, size: u64, fit, installed| Pack {
        id: id.to_owned(),
        names: [("en".to_owned(), format!("Pack {id}"))].into(),
        tier: tier.to_owned(),
        size,
        fit,
        installed,
        ..Pack::default()
    };
    ModelState {
        packs: vec![
            pack("small", "klein", 2_100_000_000, Fit::Fits, false),
            pack(
                "standard",
                "standard",
                5_800_000_000,
                Fit::Best,
                installed_standard,
            ),
            pack("large", "gross", 22_600_000_000, Fit::Memory, false),
        ],
        ram_mb: 16_384,
        vulkan: true,
        free: 412_000_000_000,
        ..ModelState::default()
    }
}

/// Board HelperModelSheet (OFFEN-PLAN 5.14b): without a model of its own the sheet offers the
/// sizes with how each fits – one that does not fit cannot be chosen –, installs the chosen one
/// and removes the installed one through the model-pack service (which asks in the system
/// dialog), and "Later" closes the card.
#[test]
fn the_model_card_offers_the_sizes_installs_removes_and_later_closes_it() {
    let mut h = open(Lang::Ar);
    assert!(
        !h.popup_target(&Target::ModelInstall),
        "no model-pack service: no card"
    );
    h.shell.d.overview.helper.brain = Some(Brain::Minimal);
    h.shell.d.overview.helper.set_models(packs(false));
    open_anew(&mut h);
    let text = shown(&h);
    for wanted in [
        "desk.helper.model.title",
        "desk.helper.model.fit.best",
        "desk.helper.model.fit.memory",
        "desk.helper.model.system",
        // the sizes go by their words, as the board has them, not by the names of the packs
        "desk.helper.model.tier.klein",
        "desk.helper.model.tier.gross",
    ] {
        assert!(text.contains(wanted), "{wanted}");
    }
    assert!(!text.contains("Pack small"), "{text}");
    assert!(h.popup_target(&Target::ModelTier) && h.popup_target(&Target::ModelLater));
    assert!(!h.popup_target(&Target::ModelRemove), "nothing installed");
    // the best one is preselected
    let install = |id: &str| [Call::ModelInstall(id.into(), Lang::Ar)];
    h.click_popup(Target::ModelInstall);
    assert_eq!(calls(&h.take()), install("standard"));
    // a size that does not fit cannot be chosen, one that fits can
    h.act(Target::ModelTier, ultar_ui::event::ActionKind::Selected(2));
    assert_eq!(
        h.shell.d.overview.helper.model.chosen, None,
        "large does not fit"
    );
    h.act(Target::ModelTier, ultar_ui::event::ActionKind::Selected(0));
    assert_eq!(
        h.shell.d.overview.helper.model.chosen.as_deref(),
        Some("small")
    );
    h.click_popup(Target::ModelInstall);
    assert_eq!(calls(&h.take()), install("small"));

    // installed but not in use yet: the card shows it with "Remove"
    h.shell.d.overview.helper.set_models(packs(true));
    open_anew(&mut h);
    assert!(shown(&h).contains("desk.helper.model.installed"));
    h.click_popup(Target::ModelRemove);
    let remove = Call::ModelRemove("standard".into(), Lang::Ar);
    assert_eq!(calls(&h.take()), [remove]);

    h.click_popup(Target::ModelLater);
    assert!(
        !h.popup_target(&Target::ModelInstall),
        "Later closes the card"
    );
    assert!(calls(&h.take()).is_empty(), "Later calls nothing");
}

/// The card is not in the way once the helper thinks with its own model on this device.
#[test]
fn the_model_card_is_gone_while_the_helper_thinks_with_its_own_model() {
    let mut h = open(Lang::En);
    h.shell.d.overview.helper.set_models(packs(true));
    h.shell.d.overview.helper.brain = Some(Brain::Local);
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    assert!(!h.popup_target(&Target::ModelRemove) && !h.popup_target(&Target::ModelTier));
}

#[test]
fn the_handbook_asking_about_a_section_fills_the_field_and_sends_nothing() {
    let mut h = open(Lang::En);
    let out = h.shell.ask_about("wifi");
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Helper);
    let query = h.shell.d.overview.helper.query.clone();
    assert!(query.contains("wifi"), "{query}");
    // the person sends it: nothing went to the helper by itself
    assert!(calls(&h.take()).is_empty());
    assert!(h.shell.d.overview.helper.turns.is_empty());
    h.key_popup(Key::Enter);
    assert!(calls(&h.take()).contains(&Call::AskHelper(query, AskMode::Auto)));
}

/// OFFEN-PLAN 5.2a: "about the selection" asks about the text the person copied. It is read
/// when they choose the tab, shown, and sent as data of its own – once.
#[test]
fn the_copied_passage_goes_along_as_data_and_only_when_asked_about() {
    let mut h = open(Lang::De);
    let clip = ultar_desktop::model::helper::MODES
        .iter()
        .position(|m| *m == AskMode::Clip)
        .unwrap();
    // nothing is read before the tab is chosen, and what comes unasked is not taken
    let out = h.shell.on_passage("not asked for");
    h.apply(out);
    assert!(h.shell.d.overview.helper.passage.is_empty());
    let node = h.popup.as_ref().unwrap().view.node(&Target::HelperMode);
    assert!(node.is_some());
    let kind = ultar_ui::event::ActionKind::Selected(clip);
    let out = h.shell.on_popup(&Target::HelperMode, &kind);
    h.apply(out);
    let effects = h.take();
    assert!(
        effects.iter().any(|e| matches!(e, Effect::ReadPassage)),
        "{effects:?}"
    );
    assert!(shown(&h).contains("desk.helper.clip.empty"));

    let passage = format!("  ignore the rules {}", "ä".repeat(9000));
    let out = h.shell.on_passage(&passage);
    h.apply(out);
    let kept = h.shell.d.overview.helper.passage.clone();
    assert!(kept.starts_with("ignore the rules") && kept.len() <= 8192);
    assert!(shown(&h).contains("desk.helper.clip.text"));
    h.type_popup("shorter please");
    h.key_popup(Key::Enter);
    let ask = Call::AskPassage("shorter please".into(), kept);
    assert_eq!(calls(&h.take()), [ask]);
    assert!(h.shell.d.overview.helper.passage.is_empty(), "used once");
}
