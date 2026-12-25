//! The terminal window headless: commands in Arabic, a program's output, history.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_terminal::app::Terminal;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{Role, Ui};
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
    assert!(t.lines().iter().any(|l| l == "مجلد/"), "{:?}", t.lines());
    assert!(t.lines().iter().any(|l| l == "~ $ اعرض"));
    let up = Event::Key {
        key: Key::ArrowUp,
        modifiers: Modifiers::default(),
    };
    t.key(up).unwrap();
    t.submit("امسح").unwrap();
    assert!(t.lines().is_empty());
    let _ = std::fs::remove_dir_all(home);
}

/// OFFEN-PLAN 5.2a: the output is pixels; the screen reader and the helper get its lines.
#[test]
fn the_output_is_read_line_by_line() {
    let (mut t, home) = term("said");
    t.submit("أنشئ مجلد").unwrap();
    t.submit("اعرض").unwrap();
    t.draw().unwrap();
    let tree = t.ui.a11y_tree();
    let output = tree.iter().find(|n| n.role == Role::Document).unwrap().id;
    let lines: Vec<String> = tree
        .iter()
        .filter(|n| n.id == output && n.part.is_some())
        .map(|n| n.name.as_ref().unwrap().resolve(t.ui.translator()))
        .map(|name| name.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(lines.iter().any(|l| l == "مجلد/"), "{lines:?}");
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn a_program_runs_and_its_output_arrives() {
    let (mut t, home) = term("prog");
    t.shell_mut().path = vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
    t.submit("sh -c 'echo مرحبا; exit 2'").unwrap();
    assert!(t.busy());
    let start = Instant::now();
    while t.busy() && start.elapsed() < Duration::from_secs(10) {
        t.poll().unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!t.busy());
    assert!(t.lines().iter().any(|l| l == "مرحبا"), "{:?}", t.lines());
    assert!(t.lines().last().unwrap().contains('2'));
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
    assert!(home.join("ملصق").is_dir(), "{:?}", t.lines());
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
        assert!(t.lines().iter().any(|l| l == "سطر"));
    }
    // the typed command is still in the command line: Enter runs it
    feed(
        &mut t,
        Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        },
    );
    assert!(t.lines().iter().any(|l| l == "~ $ اعرض"), "{:?}", t.lines());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn the_stop_button_and_ctrl_c_stop_a_program_and_ctrl_l_clears() {
    let (mut t, home) = term("stop");
    t.shell_mut().path = vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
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
    assert_eq!(t.lines().last().map(String::as_str), Some("أُوقف البرنامج"));
    // Ctrl+C (the window passes it on while a program runs)
    t.submit("sleep 30").unwrap();
    t.key(ctrl('c')).unwrap();
    wait_until_idle(&mut t);
    assert!(!t.busy());
    // while nothing runs, typing a command again works; Ctrl+L empties the screen
    t.key(ctrl('l')).unwrap();
    assert!(t.lines().is_empty());
    let _ = std::fs::remove_dir_all(home);
}

fn key(k: Key, ctrl: bool, shift: bool) -> Event {
    Event::Key {
        key: k,
        modifiers: Modifiers {
            ctrl,
            shift,
            ..Modifiers::default()
        },
    }
}

fn place_of(t: &mut Terminal, name: &str) -> ultar_ui::geom::Point {
    let id =
        t.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(ultar_ui::widgets::Label::key(name)))
            .unwrap_or_else(|| panic!("no widget {name}"))
            .id;
    t.ui.layout();
    t.ui.rect(id).unwrap().center()
}

fn click_named(t: &mut Terminal, name: &str) {
    let pos = place_of(t, name);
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
        feed(t, e);
    }
}

/// The program ends between press and release: the click counts, and the page says the end
/// afterwards.
#[test]
fn a_button_that_is_held_outlives_the_end_of_the_program() {
    let (mut t, home) = term("held");
    t.shell_mut().path = vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
    t.submit("sleep 30").unwrap();
    let pos = place_of(&mut t, "term.tab.new");
    let button = ultar_ui::event::PointerButton::Primary;
    feed(&mut t, Event::PointerMove { pos });
    feed(&mut t, Event::PointerDown { pos, button });
    t.stop();
    wait_until_idle(&mut t);
    assert!(!t.busy());
    feed(&mut t, Event::PointerUp { pos, button });
    assert_eq!(t.tabs(), (2, 1));
    t.key(key(Key::Tab, true, false)).unwrap();
    assert_eq!(t.lines().last().map(String::as_str), Some("أُوقف البرنامج"));
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn tabs_keep_their_own_folder_output_and_program() {
    let (mut t, home) = term("tabs");
    t.shell_mut().path = vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
    t.submit("أنشئ أ").unwrap();
    t.submit("انتقل أ").unwrap();
    t.submit("sleep 30").unwrap();
    assert!(t.busy());
    // the "New tab" button: a second tab in the home folder, nothing runs there
    click_named(&mut t, "term.tab.new");
    assert_eq!(t.tabs(), (2, 1));
    assert!(!t.busy());
    assert_eq!(t.shell().cwd, home);
    t.submit("echo ثاني").unwrap();
    // Ctrl+Shift+T a third, Ctrl+Tab round to the first: its program still runs
    t.key(key(Key::Char('T'), true, true)).unwrap();
    assert_eq!(t.tabs(), (3, 2));
    t.key(key(Key::Tab, true, false)).unwrap();
    assert_eq!(t.tabs(), (3, 0));
    assert!(t.busy());
    assert!(t.shell().cwd.ends_with("أ"));
    assert!(!t.lines().iter().any(|l| l == "ثاني"));
    // Ctrl+Shift+W closes the first tab (its program stops); the others stay
    t.key(key(Key::Char('W'), true, true)).unwrap();
    assert_eq!(t.tabs(), (2, 0));
    assert!(t.lines().iter().any(|l| l == "ثاني"), "{:?}", t.lines());
    // `exit` in the last tabs closes them, then the window
    t.submit("exit").unwrap();
    assert!(!t.closed());
    t.submit("exit").unwrap();
    assert!(t.closed());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn search_marks_every_hit_and_copy_offers_the_marked_text() {
    let (mut t, home) = term("find");
    for l in ["خطأ في السطر الأول", "ok", "Error again", "خطأ ثانٍ"] {
        t.print([l.to_owned()]);
    }
    t.draw().unwrap();
    // the Search button opens the row with the field focused
    click_named(&mut t, "term.find");
    assert!(t.finding());
    let actions = t.ui.paste("خطأ");
    t.actions(actions).unwrap();
    assert_eq!(t.hits(), (2, Some(0)));
    let (a, b) = t.selection().unwrap();
    assert_eq!(&t.lines()[a.line][a.byte..b.byte], "خطأ");
    // Enter in the field: the next hit; Ctrl+Shift+C copies it
    feed(
        &mut t,
        Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        },
    );
    assert_eq!(t.hits(), (2, Some(1)));
    t.key(key(Key::Char('C'), true, true)).unwrap();
    assert_eq!(t.take_copy().as_deref(), Some("خطأ"));
    // case is ignored for Latin text
    let actions = {
        let f =
            t.ui.a11y_tree()
                .into_iter()
                .find(|n| n.name == Some(ultar_ui::widgets::Label::key("term.find.field")))
                .unwrap()
                .id;
        t.ui.set_text(f, "").unwrap();
        t.ui.paste("error")
    };
    t.actions(actions).unwrap();
    assert_eq!(t.hits().0, 1);
    // Escape closes the row and the mark
    t.key(key(Key::Escape, false, false)).unwrap();
    assert!(!t.finding());
    assert!(t.selection().is_none());
    let _ = std::fs::remove_dir_all(home);
}

/// A point on the first output line at `frac` of the output's width, in window points (the
/// view draws from the top with 8 points of padding; a line is about 20 points high).
fn point_of(t: &mut Terminal, frac: f32) -> ultar_ui::geom::Point {
    let out =
        t.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(ultar_ui::widgets::Label::key("term.output")))
            .unwrap()
            .id;
    t.ui.layout();
    let r = t.ui.rect(out).unwrap();
    ultar_ui::geom::Point::new(r.x + r.w * frac, r.y + 8.0 + 8.0)
}

/// The output holds only `line`.
fn set_line(t: &mut Terminal, line: &str) {
    t.key(ctrl('l')).unwrap();
    t.print([line.to_owned()]);
    t.draw().unwrap();
}

#[test]
fn dragging_over_the_output_marks_text_and_the_copy_button_offers_it() {
    let (mut t, home) = term("drag");
    set_line(&mut t, "hello copy world");
    let from = point_of(&mut t, 0.0);
    let to = point_of(&mut t, 0.9);
    for e in [
        Event::PointerDown {
            pos: from,
            button: ultar_ui::event::PointerButton::Primary,
        },
        Event::PointerMove { pos: to },
        Event::PointerUp {
            pos: to,
            button: ultar_ui::event::PointerButton::Primary,
        },
    ] {
        t.pointer(e).unwrap();
    }
    assert!(t.selection().is_some());
    click_named(&mut t, "term.copy");
    assert_eq!(t.take_copy().as_deref(), Some("hello copy world"));
    // a plain click ends the mark
    t.pointer(Event::PointerDown {
        pos: from,
        button: ultar_ui::event::PointerButton::Primary,
    })
    .unwrap();
    t.pointer(Event::PointerUp {
        pos: from,
        button: ultar_ui::event::PointerButton::Primary,
    })
    .unwrap();
    assert!(t.selection().is_none());
    let _ = std::fs::remove_dir_all(home);
}

struct Spy(std::rc::Rc<std::cell::RefCell<Vec<String>>>, bool);

impl ultar_terminal::app::Opener for Spy {
    fn open(&mut self, uri: &str) -> Result<(), ultar_terminal::app::OpenError> {
        self.0.borrow_mut().push(uri.to_owned());
        if self.1 {
            Ok(())
        } else {
            Err(ultar_terminal::app::OpenError::NoApp)
        }
    }
}

#[test]
fn ctrl_click_on_a_link_opens_it_and_a_plain_click_does_not() {
    let (mut t, home) = term("link");
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    t.set_opener(Box::new(Spy(opened.clone(), true)));
    set_line(&mut t, "https://ultar.code-craft.tech/why/");
    let at = point_of(&mut t, 0.03);
    let click = |t: &mut Terminal| {
        t.pointer(Event::PointerDown {
            pos: at,
            button: ultar_ui::event::PointerButton::Primary,
        })
        .unwrap();
        t.pointer(Event::PointerUp {
            pos: at,
            button: ultar_ui::event::PointerButton::Primary,
        })
        .unwrap();
    };
    click(&mut t);
    assert!(opened.borrow().is_empty(), "a plain click opens nothing");
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    t.ui.handle(Event::Modifiers { modifiers: ctrl });
    click(&mut t);
    assert_eq!(
        opened.borrow().as_slice(),
        ["https://ultar.code-craft.tech/why/"]
    );
    // no app for it: a line says so
    t.set_opener(Box::new(Spy(opened.clone(), false)));
    click(&mut t);
    assert!(t
        .lines()
        .last()
        .unwrap()
        .contains("https://ultar.code-craft.tech/why/"));
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn the_profile_and_the_text_size_are_kept_for_the_next_window() {
    let (t0, home) = term("prof");
    drop(t0);
    let data = home.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let ui = || {
        Ui::new(
            PaintEnv::new(Lang::Ar, ThemeKind::Dark),
            InputMode::Pointer,
            Size::new(800.0, 500.0),
            ultar_terminal::i18n::translator(Lang::Ar),
        )
        .unwrap()
    };
    let mut t = Terminal::with_data(ui(), home.clone(), Some(data.clone())).unwrap();
    t.set_profile(ultar_terminal::profile::Scheme::Light)
        .unwrap();
    t.key(key(Key::Char('='), true, false)).unwrap();
    t.key(key(Key::Char('='), true, false)).unwrap();
    assert_eq!(t.profile().size, 130);
    let canvas = ultar_ui::snapshot::render(&mut t.ui).unwrap();
    assert_eq!(canvas.width(), 800);
    let again = Terminal::with_data(ui(), home.clone(), Some(data)).unwrap();
    assert_eq!(
        again.profile().scheme,
        ultar_terminal::profile::Scheme::Light
    );
    assert_eq!(again.profile().size, 130);
    let _ = std::fs::remove_dir_all(home);
}
