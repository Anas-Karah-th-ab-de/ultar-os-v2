//! Tabs, two folders side by side and the quick look by Space, as in rustyfiles, driven by
//! keys and clicks through the toolkit; in Arabic (right to left), English and German.
mod common;

use common::*;
use ultar_files::action::Target;
use ultar_files::fs::AreaId;
use ultar_files::glance::Glance;
use ultar_files::model::Dialog;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Key, Modifiers, PointerButton};

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

fn ctrl_shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..ctrl()
    }
}

fn plain() -> Modifiers {
    Modifiers::default()
}

fn root() -> Root {
    let r = Root::new();
    r.write("documents/a.txt", b"first line\nsecond line\n");
    r.write("documents/b.txt", b"b");
    std::fs::create_dir_all(r.path("documents/projects/2026/q4")).unwrap();
    r.write("home/h.txt", b"home");
    r
}

fn docs(lang: Lang) -> (Root, App) {
    let r = root();
    let (app, _) = app(&r, Mode::Window, lang, Some("files://documents/"));
    (r, app)
}

fn tap(app: &mut App, target: &Target) {
    let id = node(app, target);
    click(app, id);
}

/// The text of an accessible name.
fn said(app: &App, name: Option<ultar_ui::widgets::Label>) -> String {
    name.map(|l| l.resolve(app.ui.translator()).into_owned())
        .unwrap_or_default()
}

/// The item `name` of the side in front: clicked, so that it is selected and has the focus.
fn pick(app: &mut App, name: &str) {
    tap(app, &Target::Item(name.into()));
    assert_eq!(app.state.selected, [name]);
}

#[test]
fn tabs_open_switch_close_and_reopen() {
    let (_r, mut app) = docs(Lang::En);
    assert!(
        app.built().node(&Target::Tab(0)).is_none(),
        "one tab: no strip"
    );
    key(&mut app, Key::Char('t'), ctrl());
    assert_eq!(app.state.sides.tabs.count(), 2);
    // the new tab is in front and shows the same folder; the strip is there
    node(&app, &Target::Tab(1));
    tap(&mut app, &Target::Place(0));
    assert_eq!(app.state.folder.area, AreaId::Home);
    tap(&mut app, &Target::Tab(0));
    assert_eq!(app.state.folder.area, AreaId::Documents);
    assert!(app.built().node(&Target::Item("a.txt".into())).is_some());
    key(&mut app, Key::Tab, ctrl());
    assert_eq!(app.state.folder.area, AreaId::Home);
    assert!(app.built().node(&Target::Item("h.txt".into())).is_some());
    key(&mut app, Key::Char('w'), ctrl());
    assert_eq!(app.state.sides.tabs.count(), 1);
    assert_eq!(app.state.folder.area, AreaId::Documents);
    assert!(app.built().node(&Target::Tab(0)).is_none());
    key(&mut app, Key::Char('T'), ctrl_shift());
    assert_eq!(app.state.folder.area, AreaId::Home);
    // the close button of a tab behind closes it, the front stays
    tap(&mut app, &Target::CloseTab(0));
    assert_eq!(
        (app.state.sides.tabs.count(), app.state.folder.area.clone()),
        (1, AreaId::Home)
    );
}

#[test]
fn a_folder_opens_in_a_new_tab_by_middle_click_and_menu() {
    let (_r, mut app) = docs(Lang::De);
    let folder = node(&app, &Target::Item("projects".into()));
    click_with(&mut app, folder, plain(), PointerButton::Middle);
    assert_eq!(app.state.sides.tabs.count(), 2);
    assert_eq!(app.state.folder.parts, ["projects"]);
    // the menu of a selected folder
    pick(&mut app, "2026");
    let id = ultar_files::action::Command::OpenInTab.id();
    let items = app.built().items.unwrap();
    act(&mut app, items, ActionKind::MenuChosen(id));
    assert_eq!(app.state.sides.tabs.count(), 3);
    assert_eq!(app.state.folder.parts, ["projects", "2026"]);
}

#[test]
fn the_address_bar_goes_to_a_folder_above() {
    let r = root();
    let (mut app, _) = app(
        &r,
        Mode::Window,
        Lang::Ar,
        Some("files://documents/projects/2026/q4"),
    );
    // area / projects / 2026 / q4: the parts above are buttons
    tap(&mut app, &Target::Crumb(1));
    assert_eq!(app.state.folder.parts, ["projects"]);
    tap(&mut app, &Target::Crumb(0));
    assert!(app.state.folder.parts.is_empty());
    assert!(
        app.built().node(&Target::Crumb(0)).is_none(),
        "the top has no parts"
    );
}

#[test]
fn two_sides_copy_and_move_across_and_switch() {
    let (r, mut app) = docs(Lang::En);
    key(&mut app, Key::Char('D'), ctrl_shift());
    assert!(app.state.sides.other.is_some());
    node(&app, &Target::OtherSide);
    // the front goes home; the other side still shows the documents
    tap(&mut app, &Target::Place(0));
    assert_eq!(app.state.folder.area, AreaId::Home);
    pick(&mut app, "h.txt");
    key(&mut app, Key::F(5), shift());
    assert!(
        exists(&r.path("documents/h.txt")),
        "copied to the other side"
    );
    assert!(exists(&r.path("home/h.txt")));
    let other = &app.state.sides.other.as_ref().unwrap().pane;
    assert!(
        other.items.iter().any(|i| i.entry.name == "h.txt"),
        "listed again"
    );
    // F6: the documents come to the front, home goes to the other side
    key(&mut app, Key::F(6), plain());
    assert_eq!(app.state.folder.area, AreaId::Documents);
    pick(&mut app, "b.txt");
    key(&mut app, Key::F(6), shift());
    assert!(exists(&r.path("home/b.txt")) && !exists(&r.path("documents/b.txt")));
    // a click on an item of the other side brings that side to the front, the item chosen
    tap(&mut app, &Target::OtherItem("b.txt".into()));
    assert_eq!(app.state.folder.area, AreaId::Home);
    assert_eq!(app.state.selected, ["b.txt"]);
    tap(&mut app, &Target::DualPane);
    assert!(app.state.sides.other.is_none());
}

#[test]
fn the_other_side_stands_at_the_end_in_both_directions() {
    for lang in [Lang::Ar, Lang::En] {
        let (_r, mut app) = docs(lang);
        tap(&mut app, &Target::DualPane);
        let other = app.ui.rect(node(&app, &Target::OtherSide)).unwrap();
        let front = app.ui.rect(app.built().items.unwrap()).unwrap();
        let rtl = lang == Lang::Ar;
        assert_eq!(
            other.x < front.x,
            rtl,
            "{lang:?}: other side at the end edge"
        );
        // F6 changes which side is in front, not where the sides stand
        key(&mut app, Key::F(6), plain());
        let front2 = app.ui.rect(app.built().items.unwrap()).unwrap();
        assert_eq!(front2.x < front.x, rtl, "{lang:?}: the front moved over");
    }
}

#[test]
fn space_looks_at_an_item_and_closes_the_look() {
    let (_r, mut app) = docs(Lang::En);
    pick(&mut app, "a.txt");
    key(&mut app, Key::Space, plain());
    match &app.state.dialog {
        Some(Dialog::Glance(loc, look)) => {
            assert_eq!(loc.name(), Some("a.txt"));
            assert_eq!(
                **look,
                Glance::Text {
                    text: "first line\nsecond line".into(),
                    more: false
                }
            );
        }
        other => panic!("no look: {other:?}"),
    }
    assert!(app.state.outside.pick.is_none());
    // nothing was opened
    assert!(app.state.notice.is_none());
    // the arrows go through the folder in the order shown
    key(&mut app, Key::ArrowRight, plain());
    assert!(matches!(&app.state.dialog, Some(Dialog::Glance(l, _)) if l.name() == Some("b.txt")));
    assert_eq!(app.state.selected, ["b.txt"]);
    key(&mut app, Key::Space, plain());
    assert!(app.state.dialog.is_none());
    // a folder: what it holds
    pick(&mut app, "projects");
    key(&mut app, Key::Space, plain());
    assert!(matches!(
        app.state.dialog.as_ref(),
        Some(Dialog::Glance(_, g)) if **g == Glance::Folder { folders: 1, files: 0 }
    ));
    // Enter still opens
    key(&mut app, Key::Escape, plain());
    pick(&mut app, "projects");
    key(&mut app, Key::Enter, plain());
    assert_eq!(app.state.folder.parts, ["projects"]);
}

#[test]
fn space_shows_a_picture_and_a_list_row() {
    let r = root();
    let mut png = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png, 4, 2);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        w.write_image_data(&[200u8; 4 * 2 * 4]).unwrap();
    }
    r.write("documents/pic.png", &png);
    let (mut app, _) = app(&r, Mode::Window, Lang::Ar, Some("files://documents/"));
    key(&mut app, Key::Char('2'), ctrl()); // list view
    app.ui.layout();
    let table = app.built().items.unwrap();
    app.ui.focus(table).unwrap();
    let row = app
        .built()
        .rows
        .iter()
        .position(|n| n == "pic.png")
        .unwrap();
    for _ in 0..=row {
        key(&mut app, Key::ArrowDown, plain());
    }
    key(&mut app, Key::Space, plain());
    match &app.state.dialog {
        Some(Dialog::Glance(loc, g)) => {
            assert_eq!(loc.name(), Some("pic.png"));
            assert!(matches!(**g, Glance::Picture(ref s) if (s.width, s.height) == (4, 2)));
        }
        other => panic!("no look: {other:?}"),
    }
}

#[test]
fn every_new_control_has_a_name_in_three_languages() {
    for (lang, dual) in [
        (Lang::Ar, "مجلدان جنبًا إلى جنب"),
        (Lang::En, "Two folders side by side"),
        (Lang::De, "Zwei Ordner nebeneinander"),
    ] {
        let (_r, mut app) = docs(lang);
        let id = node(&app, &Target::DualPane);
        let name = app.ui.a11y_node(id).unwrap().name;
        assert_eq!(said(&app, name), dual);
        click(&mut app, id);
        key(&mut app, Key::Char('t'), ctrl());
        for n in app.ui.a11y_tree() {
            if n.focusable {
                let name = said(&app, n.name.clone());
                assert!(
                    !name.is_empty() && !name.starts_with("files."),
                    "{lang:?}: {:?} named {name:?}",
                    n.role
                );
            }
        }
    }
}

/// The window with two tabs and two sides, and the look at a text, in Arabic and English,
/// dark and light: they paint (with `ULTAR_FILES_SHOTS=<dir>` the pictures are written there).
#[test]
fn tabs_sides_and_look_paint_in_both_directions() {
    use ultar_ui::snapshot::{render, Image};
    use ultar_ui::tokens::ThemeKind;
    for lang in [Lang::Ar, Lang::En] {
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let (_r, mut app) = docs(lang);
            app.ui.set_size(ultar_ui::Size::new(1100.0, 560.0)).unwrap();
            app.ui.set_theme(theme);
            key(&mut app, Key::Char('D'), ctrl_shift());
            tap(&mut app, &Target::Place(0));
            key(&mut app, Key::F(6), plain());
            key(&mut app, Key::Char('t'), ctrl());
            // (a new tab begins on the start page)
            tap(&mut app, &Target::Place(1));
            let code = if lang == Lang::Ar { "ar" } else { "en" };
            let tag = format!("{code}-{}", theme.name()).to_lowercase();
            for (name, look) in [("sides", false), ("look", true)] {
                if look {
                    pick(&mut app, "a.txt");
                    key(&mut app, Key::Space, plain());
                    assert!(app.state.dialog.is_some());
                }
                app.ui.layout();
                let img = Image::from_canvas(&render(&mut app.ui).unwrap());
                assert!(img.rgba.chunks(4).any(|p| p != &img.rgba[..4]));
                if let Ok(dir) = std::env::var("ULTAR_FILES_SHOTS") {
                    let path = std::path::Path::new(&dir).join(format!("files-{name}-{tag}.png"));
                    ultar_ui::snapshot::write_atomic(&path, &img.encode_png().unwrap()).unwrap();
                }
            }
        }
    }
}
