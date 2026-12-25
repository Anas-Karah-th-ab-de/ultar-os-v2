//! Every button of the wide window, clicked through the widget tree (`common::button`), has its
//! effect on the workbook, the selection, the find bar or a question – no dead click; and no
//! button is on screen that this test does not know.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_office::style::Align;
use ultar_sheet::app::SheetApp;
use ultar_sheet::cmd::Cmd;
use ultar_sheet::ops::NumFmt;
use ultar_ui::event::Key;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Role;

/// The commands of the buttons of a wide window with the find bar closed.
fn bar_commands() -> Vec<Cmd> {
    let mut all = vec![
        Cmd::Save,
        Cmd::Undo,
        Cmd::Redo,
        Cmd::Bold,
        Cmd::New,
        Cmd::Open,
        Cmd::SaveAs,
        Cmd::Italic,
        Cmd::Wrap,
        Cmd::Align(Align::Start),
        Cmd::Align(Align::Center),
        Cmd::Align(Align::End),
        Cmd::Color,
        Cmd::Fill,
    ];
    for f in [
        NumFmt::General,
        NumFmt::Number,
        NumFmt::Percent,
        NumFmt::Currency,
        NumFmt::Date,
    ] {
        all.push(Cmd::Fmt(f));
    }
    all.extend([
        Cmd::FreezeRow,
        Cmd::FreezeCol,
        Cmd::Rtl,
        Cmd::Sort(true),
        Cmd::Sort(false),
        Cmd::FillDown,
        Cmd::FillRight,
        Cmd::InsRow,
        Cmd::DelRow,
        Cmd::InsCol,
        Cmd::DelCol,
        Cmd::Find,
        Cmd::Spell,
        Cmd::Tab(0),
        Cmd::Tab(1),
        Cmd::AddSheet,
        Cmd::RenameSheet,
        Cmd::DeleteSheet,
    ]);
    all
}

/// Everything a button can change.
fn state(a: &mut SheetApp) -> String {
    let out = a.take_out();
    let b = &a.core.book;
    format!(
        "{:?}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{}|{:?}|{:?}",
        b.wb,
        b.active,
        b.dirty(),
        b.can_undo(),
        b.can_redo(),
        a.core.sel,
        a.question(),
        a.core.find,
        a.core.extend,
        a.core.message,
        out
    )
}

/// The sample workbook in a wide window, B2:C4 selected (numbers below a frozen header);
/// for undo and redo there is a change to take back.
fn ready(tag: &str, cmd: Cmd) -> SheetApp {
    let d = dirs(&format!("clicks-{tag}"));
    let mut a = app_with(
        &d,
        sample(false),
        Lang::En,
        ThemeKind::Dark,
        InputMode::Pointer,
        WIDE,
    );
    if matches!(cmd, Cmd::Undo | Cmd::Redo | Cmd::New) {
        put(&mut a, 8, 0, "changed");
        if cmd == Cmd::Redo {
            button(&mut a, Cmd::Undo);
        }
    }
    if cmd == Cmd::Tab(0) {
        button(&mut a, Cmd::Tab(1));
    }
    a.core.sel.select(1, 1);
    a.core.sel.extend_to(3, 2);
    a.take_out();
    a
}

#[test]
fn every_button_of_the_wide_window_has_an_effect() {
    for (i, cmd) in bar_commands().into_iter().enumerate() {
        let mut a = ready(&i.to_string(), cmd);
        let before = state(&mut a);
        button(&mut a, cmd);
        let after = state(&mut a);
        assert_ne!(before, after, "{cmd:?}: the click did nothing");
    }
}

#[test]
fn the_find_bar_buttons_have_an_effect() {
    let mut a = ready("find", Cmd::Find);
    ctrl(&mut a, 'h');
    assert!(a.core.find.open && a.core.find.replace);
    // "an": two hits (Bananas in A3, Mango in A5), so next and previous both move
    a.core.find.needle = "an".into();
    a.core.find.with = "Papaya".into();
    a.core.sel.select(0, 0);
    for cmd in [Cmd::FindNext, Cmd::FindPrev, Cmd::MatchCase, Cmd::MatchCase] {
        let before = state(&mut a);
        button(&mut a, cmd);
        assert_ne!(before, state(&mut a), "{cmd:?}: the click did nothing");
    }
    a.core.find.needle = "mango".into();
    a.core.sel.select(4, 0);
    let before = state(&mut a);
    button(&mut a, Cmd::ReplaceOne);
    assert_ne!(before, state(&mut a), "ReplaceOne: the click did nothing");
    assert_eq!(a.core.book.sheet().get(4, 0), "Papaya");
    a.core.find.needle = "Bananas".into();
    let before = state(&mut a);
    button(&mut a, Cmd::ReplaceAll);
    assert_ne!(before, state(&mut a), "ReplaceAll: the click did nothing");
    assert_eq!(a.core.book.sheet().get(2, 0), "Papaya");
    button(&mut a, Cmd::CloseFind);
    assert!(!a.core.find.open);
}

#[test]
fn no_button_is_on_screen_that_has_no_command() {
    let mut a = ready("all", Cmd::Find);
    let known: Vec<_> = bar_commands()
        .into_iter()
        .filter_map(|c| a.node_of(c))
        .collect();
    let shown: Vec<_> =
        a.ui.a11y_tree()
            .into_iter()
            .filter(|n| n.role == Role::Button)
            .map(|n| n.id)
            .collect();
    let strangers: Vec<_> = shown.iter().filter(|id| !known.contains(id)).collect();
    assert!(
        strangers.is_empty(),
        "buttons without a command: {strangers:?}"
    );
    assert_eq!(
        known.len(),
        bar_commands().len(),
        "every command has its button"
    );
    // the escape key closes nothing that is not open and does not panic
    plain(&mut a, Key::Escape);
}
