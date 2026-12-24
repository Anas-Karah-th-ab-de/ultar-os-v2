//! "What the helper knows" (boards HelperMemory, CompactHelperMemory; OFFEN-PLAN 5.3a) and the
//! button "Remove" of an installed model (board HelperModelSheet, OFFEN-PLAN 5.14b), driven by
//! clicks: every click does what docs/referenz/CLICKS.md says, forgetting asks first, the person's
//! words are shown as text and never taken as anything else.

mod common;

use common::*;
use ultar_bus::messages::agent_memory::{MemoryList, MemoryNote, MemoryTask};
use ultar_bus::messages::model::{Fit, ModelState, Pack, Place};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::state::SubPage;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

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

fn kept() -> MemoryList {
    let note = |id, text: &str| MemoryNote {
        id,
        at: 1_766_000_000,
        text: text.to_owned(),
    };
    MemoryList {
        kept_nowhere: false,
        notes: vec![
            note(1, "door code changes monthly"),
            // the person's words are data: markup stays text
            note(2, "<b>printer</b> paper A4"),
        ],
        tasks: vec![MemoryTask {
            id: 7,
            at: 1_766_000_000,
            text: "call the bank".to_owned(),
            done: false,
            due: Some(1_766_100_000),
        }],
    }
}

fn world_with_memory() -> ultar_settings::service::fake::Shared {
    let world = board_world(1, true);
    world.borrow_mut().system.helper.memory = Some(kept());
    world
}

fn memory_page(world: &ultar_settings::service::fake::Shared, size: Size) -> App {
    let mut app = app(world, Lang::Ar, ThemeKind::Dark, size, "assistant");
    press(&mut app, Act::MemoryOpen);
    assert_eq!(
        app.state.sub,
        SubPage::HelperMemory,
        "assistant.memory opens the page"
    );
    app
}

#[test]
fn the_page_lists_notes_and_tasks_and_back_returns_to_the_assistant() {
    let world = world_with_memory();
    // without a helper the assistant page has no way in
    let none = board_world(1, true);
    let plain = app(
        &none,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "assistant",
    );
    assert!(plain.view.node(Act::MemoryOpen).is_none());

    let mut app = memory_page(&world, content_size(1440.0, 900.0));
    let text = shown(&app);
    for wanted in [
        "door code changes monthly",
        "<b>printer</b> paper A4",
        "call the bank",
        "app.settings.memory.task.state.open",
        "app.settings.memory.hint.asks",
        "app.settings.memory.hint.shared",
    ] {
        assert!(text.contains(wanted), "{wanted}");
    }
    for i in 0..3 {
        assert!(app.view.node(Act::MemoryEdit(i)).is_some(), "edit {i}");
        assert!(app.view.node(Act::MemoryForget(i)).is_some(), "forget {i}");
    }
    assert!(app.view.node(Act::MemoryForgetAll).is_some());
    // reading changed nothing
    assert!(log(&world).iter().all(|l| !l.starts_with("agent.memory_")));
    press(&mut app, Act::MemoryBack);
    assert_eq!(app.state.sub, SubPage::None, "assistant.back");
    assert!(app.view.node(Act::MemoryOpen).is_some());
}

#[test]
fn one_line_is_changed_in_place_and_cancel_keeps_it() {
    let world = world_with_memory();
    let mut app = memory_page(&world, content_size(1440.0, 900.0));
    press(&mut app, Act::MemoryEdit(0));
    assert!(
        app.view.node(Act::MemoryField).is_some(),
        "the line became a field"
    );
    press(&mut app, Act::MemoryCancel);
    assert!(app.view.node(Act::MemoryField).is_none());
    assert!(log(&world)
        .iter()
        .all(|l| !l.starts_with("agent.memory_edit")));

    press(&mut app, Act::MemoryEdit(0));
    let field = node(&app, Act::MemoryField);
    click(&mut app, field);
    key(&mut app, ultar_ui::event::Key::End);
    for _ in 0..40 {
        key(&mut app, ultar_ui::event::Key::Backspace);
    }
    type_text(&mut app, "door code: new");
    press(&mut app, Act::MemorySave);
    assert_eq!(last(&world), "agent.memory_edit Note 1");
    let notes = world.borrow().system.helper.memory.clone().unwrap().notes;
    assert_eq!(notes[0].text, "door code: new");
    assert!(
        app.view.node(Act::MemoryField).is_none(),
        "saved: the line is text again"
    );
    assert!(shown(&app).contains("door code: new"));
}

#[test]
fn an_empty_line_is_refused_and_stays_open() {
    let world = world_with_memory();
    let mut app = memory_page(&world, content_size(1440.0, 900.0));
    press(&mut app, Act::MemoryEdit(2));
    let field = node(&app, Act::MemoryField);
    click(&mut app, field);
    key(&mut app, ultar_ui::event::Key::End);
    for _ in 0..40 {
        key(&mut app, ultar_ui::event::Key::Backspace);
    }
    press(&mut app, Act::MemorySave);
    assert!(
        app.view.node(Act::MemoryField).is_some(),
        "refused: still open"
    );
    let tasks = world.borrow().system.helper.memory.clone().unwrap().tasks;
    assert_eq!(tasks[0].text, "call the bank", "nothing changed");
}

/// Forgetting asks the person in the system dialog (`sysdialog.memory_forget`); "Cancel" (or no
/// answer, or no dialog service) forgets nothing, "Forget" removes the one entry or everything.
#[test]
fn forgetting_asks_in_the_system_dialog_and_cancel_forgets_nothing() {
    let world = world_with_memory();
    let mut app = memory_page(&world, content_size(1440.0, 900.0));
    let forgot = |world: &ultar_settings::service::fake::Shared| {
        log(world)
            .iter()
            .any(|l| l.starts_with("agent.memory_forget"))
    };
    // no dialog service: the question cannot be asked, nothing is forgotten
    press(&mut app, Act::MemoryForget(2));
    app.poll().unwrap();
    assert_eq!(last(&world), "sysdialog.memory_forget one");
    assert!(!forgot(&world));
    // "Cancel"
    world.borrow_mut().system.helper.forget = Some(false);
    press(&mut app, Act::MemoryForget(2));
    assert!(
        app.state.dialog.is_none(),
        "no dialog of Settings: the system asks"
    );
    app.poll().unwrap();
    assert!(!forgot(&world));
    assert!(shown(&app).contains("call the bank"));
    // "Forget"
    world.borrow_mut().system.helper.forget = Some(true);
    press(&mut app, Act::MemoryForget(2));
    app.poll().unwrap();
    assert_eq!(last(&world), "agent.memory_forget Task Some(7)");
    let tasks = world.borrow().system.helper.memory.clone().unwrap().tasks;
    assert!(tasks.is_empty());
    assert!(!shown(&app).contains("call the bank"));

    press(&mut app, Act::MemoryForgetAll);
    assert!(log(&world)
        .iter()
        .any(|l| l == "sysdialog.memory_forget all"));
    app.poll().unwrap();
    let list = world.borrow().system.helper.memory.clone().unwrap();
    assert!(list.notes.is_empty() && list.tasks.is_empty());
    assert!(
        app.view.node(Act::MemoryForgetAll).is_none(),
        "nothing left to forget"
    );
    assert!(shown(&app).contains("app.settings.memory.notes.none"));
}

#[test]
fn the_compact_page_has_back_at_the_start_and_forget_all_below() {
    let world = world_with_memory();
    let mut app = memory_page(&world, Size::new(360.0, 712.0));
    let back = node(&app, Act::MemoryBack);
    let all = node(&app, Act::MemoryForgetAll);
    app.ui.layout();
    let (b, a) = (app.ui.rect(back).unwrap(), app.ui.rect(all).unwrap());
    assert!(b.y < a.y, "back on top, forget all below the lists");
    assert!(a.w > 300.0, "forget all spans the page");
    assert!(b.w >= 44.0 && b.h >= 44.0, "back is a touch target");
    // the compact page has no hints column
    assert!(!shown(&app).contains("app.settings.memory.hint.shared"));
    alt_key(&mut app, ultar_ui::event::Key::ArrowRight);
    assert_eq!(
        app.state.sub,
        SubPage::None,
        "Alt+arrow to the start goes back"
    );
}

#[test]
fn an_installed_model_offers_remove_and_the_service_is_asked() {
    let world = board_world(1, true);
    let pack = |id: &str, installed| Pack {
        id: id.to_owned(),
        name: id.to_owned(),
        size: 5_800_000_000,
        tier: "standard".to_owned(),
        licence: "Apache-2.0".to_owned(),
        fit: Fit::Best,
        installed,
        place: Place::default(),
        ..Pack::default()
    };
    world.borrow_mut().system.helper.models = Some(ModelState {
        packs: vec![pack("qwen-standard", true), pack("qwen-small", false)],
        ..ModelState::default()
    });
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "assistant",
    );
    assert!(
        app.view.node(Act::ModelRemove(1)).is_none(),
        "nothing to remove on a pack not installed"
    );
    press(&mut app, Act::ModelRemove(0));
    assert_eq!(last(&world), "model.remove qwen-standard");
    let packs = world.borrow().system.helper.models.clone().unwrap().packs;
    assert!(!packs[0].installed);
    assert!(app.view.node(Act::ModelRemove(0)).is_none());
}

#[test]
fn every_text_of_the_page_exists_in_all_three_languages() {
    let read = |lang: &str| {
        let file = format!("apps/ultar-settings/locales/{lang}.ftl");
        std::fs::read_to_string(repo().join(file)).unwrap()
    };
    let keys = |text: &str| -> Vec<String> {
        let lines = text.lines().filter_map(|l| l.split(" = ").next());
        let ours = lines.filter(|k| k.starts_with("app.settings.memory."));
        ours.map(str::to_owned).collect()
    };
    let english = keys(&read("en"));
    assert!(english.len() > 30);
    assert_eq!(keys(&read("ar")), english);
    assert_eq!(keys(&read("de")), english);
}

#[test]
fn the_page_opened_from_far_down_starts_at_its_top() {
    let world = world_with_memory();
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Light,
        Size::new(360.0, 712.0),
        "assistant",
    );
    let main = app.view.main.expect("content");
    let open = app.view.node(Act::MemoryOpen).expect("assistant.memory");
    app.ui.scroll_into_view(open).expect("scroll");
    // counter-check: the way in lies below the fold, the assistant page is scrolled
    assert!(app.ui.scroll_offset(main).unwrap() > 0.0);
    click(&mut app, open);
    assert_eq!(app.state.sub, SubPage::HelperMemory);
    let main = app.view.main.expect("content");
    assert_eq!(app.ui.scroll_offset(main).unwrap(), 0.0);
}
