//! The handbook window on a stand-in shell (boards ManualReader, CompactManual): the sections by
//! group, the search, the language (the open section stays), "Back", the previous and next
//! section, planned paragraphs as planned, and "Ask the helper about this" naming only the id.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;
use ultar_i18n::Lang;
use ultar_manual::app::{ManualApp, Target};
use ultar_manual::port::{Ask, Fake};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

struct Shared(Rc<RefCell<Fake>>);

impl Ask for Shared {
    fn ask(&mut self, section: &str) -> bool {
        self.0.borrow_mut().ask(section)
    }
}

fn reader(lang: Lang, size: Size) -> (Rc<RefCell<Fake>>, ManualApp) {
    let tr = ultar_manual::i18n::translator(lang);
    let ui = Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        size,
        tr,
    )
    .unwrap();
    let fake = Rc::new(RefCell::new(Fake::default()));
    let app = ManualApp::new(ui, Box::new(Shared(fake.clone())), lang.code()).unwrap();
    (fake, app)
}

fn act(app: &mut ManualApp, target: Target, kind: ActionKind) {
    let node = app
        .node(target)
        .unwrap_or_else(|| panic!("{target:?} not shown"));
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn shown(app: &ManualApp) -> String {
    let mut out = String::new();
    let mut stack = vec![app.ui.root()];
    while let Some(n) = stack.pop() {
        if let Some(w) = app.ui.widget(n) {
            out.push_str(&format!("{w:?}\n"));
        }
        stack.extend(app.ui.children(n).iter().rev());
    }
    out
}

fn index(app: &ManualApp, id: &str) -> usize {
    app.sections().iter().position(|s| s.id == id).unwrap()
}

const WIDE: Size = Size::new(1440.0, 860.0);
const PHONE: Size = Size::new(360.0, 712.0);

#[test]
fn the_wide_window_lists_every_section_by_group_and_opens_one() {
    let (_, mut app) = reader(Lang::Ar, WIDE);
    assert_eq!(app.open(), Some(0));
    let text = shown(&app);
    for key in [
        "manual.group.start",
        "manual.group.apps",
        "manual.group.helper",
        "manual.group.fix",
    ] {
        assert!(text.contains(key), "{key}");
    }
    for i in 0..app.sections().len() {
        assert!(app.node(Target::Section(i)).is_some(), "section {i} listed");
    }
    let flows = index(&app, "helper-flows");
    act(&mut app, Target::Section(flows), ActionKind::Activated);
    assert_eq!(app.open(), Some(flows));
    let title = app.sections()[flows].title;
    assert!(shown(&app).contains(title));
    // Back returns to the section read before
    act(&mut app, Target::Back, ActionKind::Activated);
    assert_eq!(app.open(), Some(0));
}

#[test]
fn planned_paragraphs_are_shown_as_planned() {
    let (_, mut app) = reader(Lang::En, WIDE);
    // counter-check: a section without a planned paragraph shows no such note
    let help = index(&app, "help");
    act(&mut app, Target::Section(help), ActionKind::Activated);
    assert!(!shown(&app).contains("manual.planned"));
    let tasks = index(&app, "app-tasks");
    act(&mut app, Target::Section(tasks), ActionKind::Activated);
    let text = shown(&app);
    assert!(text.contains("manual.planned"));
    assert!(
        !text.contains("> Planned:"),
        "the marker is not shown as text"
    );
}

#[test]
fn the_search_filters_the_list_and_enter_opens_the_first_hit() {
    let (_, mut app) = reader(Lang::En, WIDE);
    let field = app.node(Target::Search).unwrap();
    app.ui.focus(field).unwrap();
    for c in "no sound".chars() {
        let r = app.ui.handle(ultar_ui::event::Event::Key {
            key: ultar_ui::event::Key::Char(c),
            modifiers: ultar_ui::event::Modifiers::NONE,
        });
        app.actions(r.actions).unwrap();
    }
    assert_eq!(app.query(), "no sound");
    let sound = index(&app, "fix-sound");
    assert_eq!(app.shown().first(), Some(&sound));
    assert!(
        app.node(Target::Section(index(&app, "install"))).is_none(),
        "filtered out"
    );
    act(&mut app, Target::Search, ActionKind::Submitted);
    assert_eq!(app.open(), Some(sound));
}

#[test]
fn another_language_keeps_the_open_section() {
    let (_, mut app) = reader(Lang::Ar, WIDE);
    let sound = index(&app, "fix-sound");
    act(&mut app, Target::Section(sound), ActionKind::Activated);
    act(&mut app, Target::Language, ActionKind::Selected(2));
    assert_eq!(app.lang(), "de");
    assert_eq!(app.sections()[app.open().unwrap()].id, "fix-sound");
}

#[test]
fn asking_the_helper_names_only_the_section_id() {
    let (fake, mut app) = reader(Lang::Ar, WIDE);
    let sound = index(&app, "fix-sound");
    act(&mut app, Target::Section(sound), ActionKind::Activated);
    act(&mut app, Target::Ask, ActionKind::Activated);
    assert_eq!(fake.borrow().asked, ["fix-sound"]);
    assert_eq!(app.notice(), Some("manual.asked"));
    fake.borrow_mut().without_shell = true;
    act(&mut app, Target::Ask, ActionKind::Activated);
    assert_eq!(app.notice(), Some("manual.ask.failed"));
}

#[test]
fn on_a_phone_the_list_is_a_page_and_back_returns_to_it() {
    let (_, mut app) = reader(Lang::Ar, PHONE);
    assert_eq!(app.open(), None, "the list first");
    assert!(app.node(Target::Ask).is_none());
    let mesh = index(&app, "mesh");
    act(&mut app, Target::Section(mesh), ActionKind::Activated);
    assert_eq!(app.open(), Some(mesh));
    assert!(app.node(Target::Ask).is_some());
    app.ui.layout();
    let back = app.ui.rect(app.node(Target::Back).unwrap()).unwrap();
    assert!(back.w >= 44.0 && back.h >= 44.0, "a touch target");
    act(&mut app, Target::Back, ActionKind::Activated);
    assert_eq!(app.open(), None);
}

#[test]
fn every_text_exists_in_all_three_languages() {
    let read = |lang: &str| {
        let file = format!("{}/locales/{lang}.ftl", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(file).unwrap()
    };
    let keys = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split(" = ").next())
            .map(str::to_owned)
            .collect()
    };
    let en = keys(&read("en"));
    assert_eq!(keys(&read("ar")), en);
    assert_eq!(keys(&read("de")), en);
}

/// Seen in QEMU on 23.12.2026: the window showed the search field and nothing else – the list and
/// the text were in the tree, but had no height.
#[test]
fn the_list_and_the_text_have_room_in_the_window() {
    for size in [WIDE, Size::new(768.0, 456.0)] {
        let (_, mut app) = reader(Lang::En, size);
        app.ui.layout();
        for target in [Target::Section(0), Target::Language, Target::Ask] {
            let node = app.node(target).unwrap();
            let at = app.ui.rect(node).unwrap();
            assert!(at.x >= 0.0 && at.x + at.w <= size.w, "{target:?} at {at:?}");
            let mut scroll = app.ui.parent(node);
            while let Some(n) = scroll {
                let r = app.ui.rect(n).unwrap();
                assert!(r.h >= 200.0 || !is_scroll(&app, n), "{target:?} in {r:?}");
                scroll = app.ui.parent(n);
            }
        }
    }
}

fn is_scroll(app: &ManualApp, node: ultar_ui::ui::NodeId) -> bool {
    matches!(
        app.ui.widget(node),
        Some(ultar_ui::widgets::Widget::Scroll(_))
    )
}

/// The keyboard on the screen comes when the search has the focus and takes its room from the
/// window, which is built anew: the search keeps the focus (else the keyboard went at once).
#[test]
fn a_lower_window_leaves_the_search_its_keyboard() {
    for size in [Size::new(1100.0, 700.0), Size::new(390.0, 800.0)] {
        let (_, mut app) = reader(Lang::De, size);
        let field = app.node(Target::Search).unwrap();
        app.ui.set_text(field, "wlan").unwrap();
        act(&mut app, Target::Search, ActionKind::TextChanged);
        let field = app.node(Target::Search).unwrap();
        app.ui.focus(field).unwrap();
        app.ui.set_size(Size::new(size.w, size.h * 0.6)).unwrap();
        app.rebuild().unwrap();
        let field = app.node(Target::Search).unwrap();
        assert_eq!(app.ui.focused(), Some(field), "{size:?}");
        assert_eq!(app.ui.text(field).unwrap(), "wlan");
    }
}
