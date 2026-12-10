//! The terminal window headless: commands in Arabic, a program's output, history.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_terminal::app::Terminal;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

fn term(name: &str) -> (Terminal, PathBuf) {
    let home = std::env::temp_dir().join(format!("ultar-term-win-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let ui = Ui::new(
        PaintEnv::new(Lang::Ar, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(800.0, 500.0),
        ultar_terminal::i18n::translator(Lang::Ar),
    )
    .unwrap();
    (Terminal::new(ui, home.clone()).unwrap(), home)
}

#[test]
fn arabic_commands_show_their_output_and_the_history_walks() {
    let (mut t, home) = term("cmd");
    t.submit("أنشئ مجلد").unwrap();
    t.submit("اعرض").unwrap();
    assert!(t.lines.iter().any(|l| l == "مجلد/"), "{:?}", t.lines);
    assert!(t.lines.iter().any(|l| l == "~ $ اعرض"));
    let up = Event::Key {
        key: Key::ArrowUp,
        modifiers: Modifiers::default(),
    };
    t.key(up).unwrap();
    t.submit("امسح").unwrap();
    assert!(t.lines.is_empty());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn a_program_runs_and_its_output_arrives() {
    let (mut t, home) = term("prog");
    t.shell.path = vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
    t.submit("sh -c 'echo مرحبا; exit 2'").unwrap();
    assert!(t.busy());
    let start = Instant::now();
    while t.busy() && start.elapsed() < Duration::from_secs(10) {
        t.poll().unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!t.busy());
    assert!(t.lines.iter().any(|l| l == "مرحبا"), "{:?}", t.lines);
    assert!(t.lines.last().unwrap().contains('2'));
    t.submit("خروج").unwrap();
    assert!(t.closed());
    let _ = std::fs::remove_dir_all(home);
}

fn ctrl(c: char) -> Event {
    Event::Key {
        key: Key::Char(c),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    }
}

/// An event through the window's tree, its actions to the terminal (as the window loop does).
fn feed(t: &mut Terminal, event: Event) {
    let r = t.ui.handle(event);
    t.actions(r.actions).unwrap();
}

fn wait_until_idle(t: &mut Terminal) {
    let start = Instant::now();
    while t.busy() && start.elapsed() < Duration::from_secs(10) {
        t.poll().unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn pasted_text_runs_with_enter_and_the_command_line_copies() {
    let (mut t, home) = term("clip");
    // Ctrl+V: the window hands the clipboard's text to the focused command line
    feed(&mut t, ctrl('v'));
    assert!(t.ui.take_paste(), "the command line asks for the clipboard");
    let actions = t.ui.paste("أنشئ ملصق");
    t.actions(actions).unwrap();
    feed(
        &mut t,
        Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        },
    );
    assert!(home.join("ملصق").is_dir(), "{:?}", t.lines);
    // Ctrl+A, Ctrl+C in the command line offer its text (no program runs)
    let actions = t.ui.paste("echo نسخ");
    t.actions(actions).unwrap();
    feed(&mut t, ctrl('a'));
    feed(&mut t, ctrl('c'));
    assert_eq!(t.ui.take_copy().as_deref(), Some("echo نسخ"));
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn a_size_change_keeps_the_typed_command_and_draws_the_output_again() {
    let (mut t, home) = term("size");
    t.submit("echo سطر").unwrap();
    let actions = t.ui.paste("اعرض");
    t.actions(actions).unwrap();
    for size in [Size::new(420.0, 300.0), Size::new(1200.0, 700.0)] {
        t.ui.set_size(size).unwrap();
        t.rebuild().unwrap();
        let canvas = ultar_ui::snapshot::render(&mut t.ui).unwrap();
        assert_eq!(
            (canvas.width(), canvas.height()),
            (size.w as u32, size.h as u32)
        );
        assert!(t.lines.iter().any(|l| l == "سطر"));
    }
    // the typed command is still in the command line: Enter runs it
    feed(
        &mut t,
        Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        },
    );
    assert!(t.lines.iter().any(|l| l == "~ $ اعرض"), "{:?}", t.lines);
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn the_stop_button_and_ctrl_c_stop_a_program_and_ctrl_l_clears() {
    let (mut t, home) = term("stop");
    t.shell.path = vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
    // the button: Run while idle, Stop while a program runs
    t.submit("sleep 30").unwrap();
    assert!(t.busy());
    let stop =
        t.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(ultar_ui::widgets::Label::key("term.stop")))
            .expect("the Stop button while a program runs")
            .id;
    t.ui.layout();
    let pos = t.ui.rect(stop).unwrap().center();
    for e in [
        Event::PointerMove { pos },
        Event::PointerDown {
            pos,
            button: ultar_ui::event::PointerButton::Primary,
        },
        Event::PointerUp {
            pos,
            button: ultar_ui::event::PointerButton::Primary,
        },
    ] {
        feed(&mut t, e);
    }
    wait_until_idle(&mut t);
    assert!(!t.busy());
    assert_eq!(t.lines.last().map(String::as_str), Some("أُوقف البرنامج"));
    // Ctrl+C (the window passes it on while a program runs)
    t.submit("sleep 30").unwrap();
    t.key(ctrl('c')).unwrap();
    wait_until_idle(&mut t);
    assert!(!t.busy());
    // while nothing runs, typing a command again works; Ctrl+L empties the screen
    t.key(ctrl('l')).unwrap();
    assert!(t.lines.is_empty());
    let _ = std::fs::remove_dir_all(home);
}
