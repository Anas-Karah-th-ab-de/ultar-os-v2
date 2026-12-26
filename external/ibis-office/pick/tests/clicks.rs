//! The clicks and keys a person uses, through the dialog's real widget tree (no
//! compositor): walking folders, choosing, sorting, typing a name, the question before a
//! file is replaced.
mod common;

use common::gui::*;
use ultar_bus::messages::volumes::{Mounted, VolumesState};
use ultar_i18n::Lang;
use ultar_office_pick::action::Target;
use ultar_office_pick::name::NameError;
use ultar_office_pick::output::EXIT_CANCELLED;
use ultar_office_pick::App;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Ui;

#[test]
fn a_double_click_enters_a_folder_and_takes_a_file() {
    let t = sample();
    let (mut app, mut ui) = open(&t, Lang::Ar, &["open", "--ext", "docx"]);
    assert!(
        has_item(&app, "تقرير.docx") && !has_item(&app, "ميزانية.xlsx"),
        "filtered"
    );
    let up = node(&app, &Target::Up);
    assert!(ui.is_disabled(up), "a root has no folder above");
    let folder = item(&app, "عقود");
    click(&mut app, &mut ui, folder);
    assert_eq!(app.state.selected, ["عقود"]);
    assert!(
        !ui.is_disabled(node(&app, &Target::Primary)),
        "one folder: it can be opened"
    );
    double_click(&mut app, &mut ui, folder);
    assert_eq!(app.state.folder.as_ref().unwrap().parts, ["عقود"]);
    // the breadcrumbs lead back
    let crumb = node(&app, &Target::Crumb(0));
    click(&mut app, &mut ui, crumb);
    assert!(app.state.folder.as_ref().unwrap().parts.is_empty());
    let folder = item(&app, "عقود");
    double_click(&mut app, &mut ui, folder);
    let up = node(&app, &Target::Up);
    click(&mut app, &mut ui, up);
    assert!(app.state.folder.as_ref().unwrap().parts.is_empty());
    // another place and back
    let downloads = node(&app, &Target::Place(1));
    click(&mut app, &mut ui, downloads);
    assert_eq!(app.state.folder.as_ref().unwrap().root, 1);
    assert!(app.built().items.is_none(), "downloads is empty");
    let documents = node(&app, &Target::Place(0));
    click(&mut app, &mut ui, documents);
    // one click selects, the main button hands over
    let file = item(&app, "تقرير.docx");
    click(&mut app, &mut ui, file);
    assert!(app.answer().is_none());
    let primary = node(&app, &Target::Primary);
    assert!(!ui.is_disabled(primary));
    click(&mut app, &mut ui, primary);
    assert_eq!(
        stdout(&app),
        format!("{}\n", t.path("documents/تقرير.docx").display())
    );
    // and a double click does both
    let (mut app, mut ui) = open(&t, Lang::En, &["open"]);
    let file = item(&app, "ميزانية.xlsx");
    double_click(&mut app, &mut ui, file);
    assert_eq!(
        stdout(&app),
        format!("{}\n", t.path("documents/ميزانية.xlsx").display())
    );
}

/// The folders of the drives have the kernel's names (`usb0-2048`). The window says what every
/// other app says, in the list and on the way back, and leaves out the partitions a computer only
/// starts from; what is handed over is the real path.
#[test]
fn a_drive_has_the_name_the_person_knows() {
    let t = sample();
    for folder in ["usb0-2048", "sd0-8192", "nvme0n1-2048"] {
        t.write(&format!("removable/{folder}/a.docx"));
    }
    let drive = |folder: &str, label: &str| Mounted {
        uri: format!("file:///media/{folder}"),
        label: label.into(),
        ..Mounted::default()
    };
    let told = VolumesState {
        mounted: vec![drive("usb0-2048", "URLAUB")],
        boot: vec![drive("nvme0n1-2048", "ULTAR-EFI")],
        ..VolumesState::default()
    };
    let mut ui = ui(Lang::En, ThemeKind::Dark, WINDOW);
    let mut app = App::with_drives(&mut ui, t.roots(), request(&["open"]), told).unwrap();
    ui.layout();
    let place = app.state.places.iter().position(|p| p == "removable");
    let place = node(&app, &Target::Place(place.unwrap()));
    click(&mut app, &mut ui, place);
    assert_eq!(app.built().rows, ["sd0-8192", "usb0-2048"]);
    let said = |ui: &mut Ui| {
        let tree = ui.a11y_tree();
        let words = tree.iter().map(|n| n.describe(ui.translator()));
        words.collect::<Vec<_>>().join("\n")
    };
    let kernels = |said: &str| ["usb0", "sd0", "nvme"].iter().any(|k| said.contains(k));
    let list = said(&mut ui);
    // (the card came after the window: it is just a drive)
    for name in ["URLAUB", "Memory card"] {
        assert!(list.contains(name), "{name}: {list}");
    }
    assert!(!kernels(&list) && !list.contains("ULTAR-EFI"), "{list}");
    let stick = item(&app, "usb0-2048");
    double_click(&mut app, &mut ui, stick);
    let inside = said(&mut ui);
    assert!(inside.contains("URLAUB") && !kernels(&inside), "{inside}");
    let file = item(&app, "a.docx");
    double_click(&mut app, &mut ui, file);
    let path = t.path("removable/usb0-2048/a.docx");
    assert_eq!(stdout(&app), format!("{}\n", path.display()));
}

#[test]
fn the_keyboard_walks_opens_and_cancels() {
    let t = sample();
    let (mut app, mut ui) = open(&t, Lang::Ar, &["open"]);
    // the entries have the focus: down, Enter enters the first folder
    plain(&mut app, &mut ui, Key::ArrowDown);
    plain(&mut app, &mut ui, Key::Enter);
    let entered = app.state.folder.as_ref().unwrap().parts.clone();
    assert_eq!(entered.len(), 1, "Enter opened a folder");
    // Alt+Up and Backspace go up
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    key(&mut app, &mut ui, Key::ArrowUp, alt);
    assert!(app.state.folder.as_ref().unwrap().parts.is_empty());
    let folder = item(&app, "عقود");
    double_click(&mut app, &mut ui, folder);
    // Enter on a file takes it
    plain(&mut app, &mut ui, Key::ArrowDown);
    plain(&mut app, &mut ui, Key::Enter);
    assert_eq!(
        stdout(&app),
        format!("{}\n", t.path("documents/عقود/عقد.docx").display())
    );
    // Escape cancels: exit 1, nothing printed
    let (mut app, mut ui) = open(&t, Lang::Ar, &["open"]);
    plain(&mut app, &mut ui, Key::Escape);
    let answer = app.answer().unwrap().unwrap();
    assert_eq!((answer.code, answer.stdout.as_str()), (EXIT_CANCELLED, ""));
    // closing the window is the same
    let (mut app, _ui) = open(&t, Lang::Ar, &["open"]);
    app.closed();
    assert_eq!(app.answer().unwrap().unwrap().code, EXIT_CANCELLED);
}

#[test]
fn several_files_are_chosen_with_ctrl() {
    let t = sample();
    let (mut app, mut ui) = open(&t, Lang::Ar, &["open", "--multiple"]);
    let first = item(&app, "تقرير.docx");
    click(&mut app, &mut ui, first);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let second = item(&app, "ميزانية.xlsx");
    let _ = ui.handle(Event::Modifiers { modifiers: ctrl });
    click(&mut app, &mut ui, second);
    let _ = ui.handle(Event::Modifiers {
        modifiers: Modifiers::default(),
    });
    assert_eq!(app.state.selected.len(), 2);
    let primary = node(&app, &Target::Primary);
    click(&mut app, &mut ui, primary);
    let out = stdout(&app);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines.contains(&t.path("documents/تقرير.docx").to_str().unwrap()));
    assert!(lines.contains(&t.path("documents/ميزانية.xlsx").to_str().unwrap()));
}

#[test]
fn a_column_header_sorts_and_is_no_double_click_on_a_row() {
    let t = sample();
    for lang in [Lang::Ar, Lang::En] {
        let (mut app, mut ui) = open(&t, lang, &["open"]);
        let before = app.built().rows.clone();
        assert_eq!(
            &before[..3],
            ["عقود", "فواتير", "مشاريع"],
            "folders first, by name"
        );
        let file = item(&app, "تقرير.docx");
        click(&mut app, &mut ui, file);
        // the name header: descending, folders stay first
        click(&mut app, &mut ui, At::Header(0));
        assert!(!app.state.sort.ascending, "{lang:?}");
        let after = app.built().rows.clone();
        assert_eq!(&after[..3], ["مشاريع", "فواتير", "عقود"]);
        let (files, reversed) = (&before[3..], after[3..].iter().rev());
        assert!(files.iter().eq(reversed), "{lang:?}");
        // the selection goes along with its row
        assert_eq!(app.state.selected, ["تقرير.docx"]);
        let table = app.built().items.unwrap();
        let row = after.iter().position(|n| n == "تقرير.docx").unwrap();
        assert_eq!(ui.selected_rows(table).unwrap(), [row]);
        // at once again on the header: ascending again, and no double click that would
        // open the selected file
        press(&mut app, &mut ui, At::Header(0), false);
        assert!(app.state.sort.ascending, "{lang:?}");
        assert_eq!(app.built().rows, before);
        assert!(app.answer().is_none(), "{lang:?}");
        // by kind: documents before sheets
        click(&mut app, &mut ui, At::Header(1));
        assert_eq!(app.state.sort.by, ultar_office_pick::state::SortBy::Kind);
        let rows = &app.built().rows;
        let at = |name: &str| rows.iter().position(|n| n == name).unwrap();
        assert!(at("تقرير.docx") < at("ميزانية.xlsx"));
        assert!(at("report-mixed تقرير 2026.docx") < at("ميزانية.xlsx"));
    }
}

#[test]
fn saving_types_a_name_and_asks_before_replacing() {
    let t = sample();
    let line = [
        "save",
        "--name",
        "",
        "--format",
        "Word:docx,docm",
        "--format",
        "PDF:pdf",
    ];
    let (mut app, mut ui) = open(&t, Lang::Ar, &line);
    let primary = node(&app, &Target::Primary);
    assert!(ui.is_disabled(primary), "no name yet");
    assert_eq!(
        ui.focused(),
        app.built().name,
        "the name field has the focus"
    );
    // a bad name: said under the field, the dialog stays
    type_text(&mut app, &mut ui, ".x");
    assert!(!ui.is_disabled(primary));
    plain(&mut app, &mut ui, Key::Enter);
    assert_eq!(app.state.naming.error, Some(NameError::Reserved));
    let field = app.built().name.unwrap();
    assert!(ui.error(field).is_some());
    assert!(app.answer().is_none());
    // typing clears it; the caret stays where it was
    plain(&mut app, &mut ui, Key::Backspace);
    plain(&mut app, &mut ui, Key::Backspace);
    assert!(ui.error(app.built().name.unwrap()).is_none());
    type_text(&mut app, &mut ui, "تقرير");
    assert_eq!(app.state.naming.name, "تقرير");
    // the file is there: Enter asks, Escape keeps it, the dialog stays open
    plain(&mut app, &mut ui, Key::Enter);
    assert!(app.built().dialog.is_some());
    assert_eq!(
        ui.focused(),
        Some(node(&app, &Target::Keep)),
        "the safe answer has the focus"
    );
    plain(&mut app, &mut ui, Key::Escape);
    assert!(app.built().dialog.is_none());
    assert!(app.answer().is_none());
    // Enter on the focused "Keep" keeps it too
    let primary = node(&app, &Target::Primary);
    click(&mut app, &mut ui, primary);
    plain(&mut app, &mut ui, Key::Enter);
    assert!(app.built().dialog.is_none() && app.answer().is_none());
    // "Replace" hands the path over
    let primary = node(&app, &Target::Primary);
    click(&mut app, &mut ui, primary);
    let yes = node(&app, &Target::Replace);
    click(&mut app, &mut ui, yes);
    assert_eq!(
        stdout(&app),
        format!("{}\n0\n", t.path("documents/تقرير.docx").display())
    );
}

#[test]
fn a_click_on_a_file_lends_its_name_and_a_free_name_is_saved_at_once() {
    let t = sample();
    let line = [
        "save",
        "--name",
        "",
        "--format",
        "Word:docx,docm",
        "--format",
        "PDF:pdf",
    ];
    // a click on a file lends its name; a free name is saved at once with the format's index
    let (mut app, mut ui) = open(&t, Lang::En, &line);
    let file = item(&app, "تقرير.docx");
    click(&mut app, &mut ui, file);
    assert_eq!(ui.text(app.built().name.unwrap()).unwrap(), "تقرير.docx");
    let folder = item(&app, "فواتير");
    double_click(&mut app, &mut ui, folder);
    let primary = node(&app, &Target::Primary);
    click(&mut app, &mut ui, primary);
    assert_eq!(
        stdout(&app),
        format!("{}\n0\n", t.path("documents/فواتير/تقرير.docx").display())
    );
}
