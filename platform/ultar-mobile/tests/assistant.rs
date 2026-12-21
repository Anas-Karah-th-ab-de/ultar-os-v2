//! The helper's sheet on the phone with the model card (board CompactHelperModel, OFFEN-PLAN
//! 5.14b): voice search opens it while the helper has no model of its own; a size that does not
//! fit cannot be chosen; "Install" asks the model-pack service (which asks in the system
//! dialog); "Later" closes it; with a model installed voice search goes to the assistant as
//! before.

mod common;

use common::*;
use ultar_bus::messages::model::{Fit, ModelState, Pack, Phase};
use ultar_mobile::app::apply_click;
use ultar_mobile::click::Click;
use ultar_mobile::model::Screen;
use ultar_mobile::Effect;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

fn packs(installed: bool) -> ModelState {
    let pack = |id: &str, size: u64, fit, installed| Pack {
        id: id.to_owned(),
        name: id.to_owned(),
        size,
        fit,
        installed,
        ..Pack::default()
    };
    ModelState {
        packs: vec![
            pack("small", 2_100_000_000, Fit::Best, false),
            pack("standard", 5_800_000_000, Fit::Memory, installed),
        ],
        ram_mb: 8192,
        free: 41_000_000_000,
        ..ModelState::default()
    }
}

#[test]
fn voice_search_opens_the_model_card_while_the_helper_has_no_model() {
    let mut m = sample(false);
    m.status.assistant.set(packs(false));
    let mut effects = Vec::new();
    assert!(apply_click(&mut m, Click::Voice, 16, &mut effects));
    assert!(effects.is_empty(), "the sheet opens, nothing is started");
    assert_eq!(m.screen, Screen::Helper);

    let mut a = app(Lang::Ar, ThemeKind::Dark, m);
    assert!(a.built().tiers.is_some());
    // the best size is preselected; the one that does not fit cannot be chosen
    let mut effects = Vec::new();
    a.click(Click::ModelTier(1), &mut effects);
    assert_eq!(a.model.status.assistant.chosen, None);
    assert_eq!(
        tap(&mut a, &Click::ModelInstall),
        vec![Effect::ModelInstall("small".into())]
    );
    // while the service asks and copies, Install waits
    let mut busy = packs(false);
    busy.phase = Phase::Copying;
    a.model.status.assistant.set(busy);
    a.rebuild().unwrap();
    let mut effects = Vec::new();
    a.click(Click::ModelInstall, &mut effects);
    assert!(effects.is_empty());
    // "Later" closes the card for the time the shell runs
    tap(&mut a, &Click::ModelLater);
    assert_eq!(a.model.screen, Screen::Home);
    let mut m = a.model.clone();
    let mut effects = Vec::new();
    apply_click(&mut m, Click::Voice, 16, &mut effects);
    assert_eq!(effects, vec![Effect::Voice]);
}

#[test]
fn with_a_model_installed_voice_search_goes_to_the_assistant_and_back_closes_the_sheet() {
    let mut m = sample(false);
    m.status.assistant.set(packs(true));
    let mut effects = Vec::new();
    apply_click(&mut m, Click::Voice, 16, &mut effects);
    assert_eq!(effects, vec![Effect::Voice]);
    let mut m = sample(false);
    m.status.assistant.set(packs(false));
    m.go(Screen::Helper);
    let mut a = app(Lang::En, ThemeKind::Light, m);
    tap(&mut a, &Click::Back);
    assert_eq!(a.model.screen, Screen::Home);
}

#[test]
fn every_text_of_the_sheet_exists_in_all_three_languages() {
    let read = |lang: &str| {
        let file = format!("{}/locales/{lang}.ftl", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(file).unwrap()
    };
    let keys = |text: &str| -> Vec<String> {
        let lines = text.lines().filter_map(|l| l.split(" = ").next());
        let ours =
            lines.filter(|k| k.starts_with("mobile.model.") || k.starts_with("mobile.helper."));
        ours.map(str::to_owned).collect()
    };
    let english = keys(&read("en"));
    assert!(english.len() >= 13);
    assert_eq!(keys(&read("ar")), english);
    assert_eq!(keys(&read("de")), english);
}
