//! Step 8 › Assistant (boards InstallerModelTier, InstallerModelSource; OFFEN-PLAN 5.14c), driven
//! by clicks: after the component list "Next" shows the size of the model (the best one that fits
//! preselected, one that does not fit disabled with the reason), voice control, then the source
//! (the installation stick only where it holds the pack); the choice goes into the selection
//! record of the first start (`[models]`), and nothing is loaded in the installer.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_installer_ui::action::Act;
use ultar_installer_ui::assistant::{AssistantPage, AssistantSetup, Fit, ModelSource, OfferedPack};
use ultar_installer_ui::components::Component;
use ultar_installer_ui::firstboot_settings::selection_text;
use ultar_installer_ui::wizard::{DiskMode, Step};
use ultar_installer_ui::InstallerApp;
use ultar_ui::event::Event;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

fn node(app: &InstallerApp, act: Act) -> ultar_ui::ui::NodeId {
    app.view
        .registry
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"))
}

fn radio(app: &mut InstallerApp, act: Act, index: usize) {
    let group = node(app, act);
    let tree = app.ui.a11y_tree();
    let part = tree
        .iter()
        .filter(|n| n.id == group && n.part.is_some())
        .nth(index)
        .expect("radio part");
    let c = part.rect.center();
    app.handle(Event::PointerMove { pos: c }).unwrap();
    for down in [true, false] {
        let button = ultar_ui::event::PointerButton::Primary;
        let e = if down {
            Event::PointerDown { pos: c, button }
        } else {
            Event::PointerUp { pos: c, button }
        };
        app.handle(e).unwrap();
    }
}

fn pack(id: &str, tier: &str, size: u64, fit: Fit) -> OfferedPack {
    OfferedPack {
        id: id.to_owned(),
        name: id.to_owned(),
        tier: tier.to_owned(),
        size,
        fit,
    }
}

fn stick() -> AssistantSetup {
    AssistantSetup::new(
        vec![
            pack(
                "qwen-klein",
                "klein",
                2_100_000_000,
                Fit::Fits { best: false },
            ),
            pack(
                "qwen-standard",
                "standard",
                5_800_000_000,
                Fit::Fits { best: true },
            ),
            pack("qwen-gross", "gross", 22_600_000_000, Fit::Memory(32_768)),
        ],
        16_384,
        true,
    )
}

fn at_components(setup: AssistantSetup) -> (std::path::PathBuf, InstallerApp) {
    let dir = scratch("assistant");
    let src = medium(&dir);
    let tgt = target(&dir, 300 * MIB);
    let mut w = wizard_at(
        &src,
        vec![disk_info(&tgt, "Samsung SSD 980")],
        Step::Components,
    );
    w.prefs.assistant = setup;
    w.components.insert(Component::Assistant);
    let world = world();
    let app = app_with(
        &world,
        w,
        Lang::Ar,
        ThemeKind::Dark,
        Size::new(1280.0, 800.0),
    );
    (dir, app)
}

#[test]
fn the_assistant_is_offered_and_next_shows_its_size_then_its_source() {
    let (_dir, mut app) = at_components(stick());
    assert!(app
        .view
        .registry
        .node(Act::Component(Component::Assistant))
        .is_some());
    let next = node(&app, Act::Next);
    click(&mut app, next);
    assert_eq!(app.model.wizard.step, Step::Components, "still step 8");
    assert_eq!(
        app.model.wizard.prefs.assistant.page,
        Some(AssistantPage::Tier)
    );
    // the best that fits is preselected
    assert_eq!(
        app.model
            .wizard
            .prefs
            .assistant
            .choice()
            .map(|p| p.id.as_str()),
        Some("qwen-standard")
    );
    // a size that does not fit cannot be chosen
    radio(&mut app, Act::ModelTier, 2);
    assert_eq!(
        app.model.wizard.prefs.assistant.chosen, None,
        "large does not fit"
    );
    radio(&mut app, Act::ModelTier, 0);
    assert_eq!(
        app.model.wizard.prefs.assistant.chosen.as_deref(),
        Some("qwen-klein")
    );
    // voice control is a switch
    let voice = node(&app, Act::ModelVoice);
    click(&mut app, voice);
    assert!(!app.model.wizard.prefs.assistant.voice, "switched off");

    let next = node(&app, Act::Next);
    click(&mut app, next);
    assert_eq!(
        app.model.wizard.prefs.assistant.page,
        Some(AssistantPage::Source)
    );
    assert_eq!(
        app.model.wizard.prefs.assistant.source,
        ModelSource::Stick,
        "the stick holds it"
    );
    radio(&mut app, Act::ModelSource, 2);
    assert_eq!(app.model.wizard.prefs.assistant.source, ModelSource::Later);
    radio(&mut app, Act::ModelSource, 0);
    assert_eq!(app.model.wizard.prefs.assistant.source, ModelSource::Stick);
}

#[test]
fn previous_goes_back_page_by_page_and_the_choice_is_recorded() {
    let (_dir, mut app) = at_components(stick());
    for _ in 0..2 {
        let next = node(&app, Act::Next);
        click(&mut app, next);
    }
    assert_eq!(
        app.model.wizard.prefs.assistant.page,
        Some(AssistantPage::Source)
    );
    radio(&mut app, Act::ModelSource, 0);
    app.model.wizard.prefs.assistant.chosen = Some("qwen-klein".into());
    app.model.wizard.prefs.assistant.voice = false;
    // Previous goes back page by page
    let prev = node(&app, Act::Prev);
    click(&mut app, prev);
    assert_eq!(
        app.model.wizard.prefs.assistant.page,
        Some(AssistantPage::Tier)
    );
    let next = node(&app, Act::Next);
    click(&mut app, next);
    let next = node(&app, Act::Next);
    click(&mut app, next);
    assert_eq!(app.model.wizard.step, Step::Extras, "then on to step 9");
    assert_eq!(app.model.wizard.prefs.assistant.page, None);

    let a = app.model.wizard.answers();
    assert_eq!(a.get("models_pack"), Some("qwen-klein"));
    assert_eq!(a.get("models_source"), Some("stick"));
    assert_eq!(a.get("models_voice"), Some("false"));
    let record = selection_text(&a);
    assert!(
        record.contains("\n[models]\npack = \"qwen-klein\"\nsource = \"stick\"\nvoice = false\n"),
        "{record}"
    );
}

#[test]
fn without_packs_on_the_stick_the_source_page_comes_at_once_and_offers_no_stick() {
    let (_dir, mut app) = at_components(AssistantSetup::new(Vec::new(), 8192, false));
    let next = node(&app, Act::Next);
    click(&mut app, next);
    assert_eq!(
        app.model.wizard.prefs.assistant.page,
        Some(AssistantPage::Source)
    );
    assert_eq!(
        app.model.wizard.prefs.assistant.sources(),
        [ModelSource::Server, ModelSource::Later]
    );
    assert_eq!(app.model.wizard.prefs.assistant.source, ModelSource::Server);
    let prev = node(&app, Act::Prev);
    click(&mut app, prev);
    assert_eq!(
        app.model.wizard.prefs.assistant.page, None,
        "back to the list"
    );
    assert_eq!(app.model.wizard.step, Step::Components);
}

#[test]
fn without_the_component_there_is_no_page_and_no_models_record() {
    let (_dir, mut app) = at_components(stick());
    let assistant = node(&app, Act::Component(Component::Assistant));
    click(&mut app, assistant);
    assert!(!app.model.wizard.components.contains(&Component::Assistant));
    let next = node(&app, Act::Next);
    click(&mut app, next);
    assert_eq!(app.model.wizard.step, Step::Extras);
    let a = app.model.wizard.answers();
    assert_eq!(a.get("models_source"), None);
    assert!(!selection_text(&a).contains("[models]"));
}

/// The medium is taken out for the restart, but the model comes from it: the last page asks for the
/// stick again, and only then (a repair chooses no model).
#[test]
fn the_last_page_asks_for_the_stick_again_when_the_model_comes_from_it() {
    let asked = |source: ModelSource, assistant: bool, mode: DiskMode| {
        let (_dir, mut app) = at_components(AssistantSetup { source, ..stick() });
        if !assistant {
            app.model.wizard.components.remove(&Component::Assistant);
        }
        app.model.wizard.layout.mode = mode;
        app.model.wizard.step = Step::Done;
        app.rebuild().unwrap();
        let tree = app.ui.a11y_tree();
        let names = tree.iter().filter_map(|n| n.name.as_ref());
        let tr = app.ui.translator();
        let said: Vec<_> = names.map(|l| l.resolve(tr).into_owned()).collect();
        let done = match mode {
            DiskMode::Repair => "installer.repair.done",
            _ => "installer.done",
        };
        assert!(said.iter().any(|s| s.contains(&*tr.t(done))));
        let stick = tr.t("installer.done.stick");
        said.iter().any(|s| s.contains(&*stick))
    };
    let whole = DiskMode::Whole;
    assert!(asked(ModelSource::Stick, true, whole));
    assert!(!asked(ModelSource::Server, true, whole));
    assert!(!asked(ModelSource::Stick, false, whole));
    assert!(!asked(ModelSource::Stick, true, DiskMode::Repair));
}

#[test]
fn a_pack_id_that_is_not_plain_never_reaches_the_record() {
    let mut a = ultar_installer_ui::engine::answers::Answers::default();
    a.set("components", "assistant");
    a.set("models_pack", "x\"\n[evil]");
    a.set("models_source", "stick");
    let record = selection_text(&a);
    assert!(
        record.contains("pack = \"\"") && !record.contains("evil"),
        "{record}"
    );
    a.set("models_source", "ftp");
    assert!(
        !selection_text(&a).contains("[models]"),
        "unknown source: no table"
    );
}

#[test]
fn every_text_of_the_pages_exists_in_all_three_languages() {
    let read = |lang: &str| {
        let file = format!("platform/ultar-installer-ui/locales/{lang}.ftl");
        std::fs::read_to_string(repo().join(file)).unwrap()
    };
    let keys = |text: &str| -> Vec<String> {
        let lines = text.lines().filter_map(|l| l.split(" = ").next());
        let ours = lines.filter(|k| k.starts_with("installer.model."));
        ours.map(str::to_owned).collect()
    };
    let english = keys(&read("en"));
    assert!(english.len() > 25);
    assert_eq!(keys(&read("ar")), english);
    assert_eq!(keys(&read("de")), english);
}
