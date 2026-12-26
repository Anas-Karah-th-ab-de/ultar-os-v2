//! Whatever the person, the pages and the window do, in whatever order: no error comes out of the
//! browser, for one ends the window with all its tabs, and what has to stand there stands there.
//! `ULTAR_LANGE=<n>`: n times as many runs; `ULTAR_LAUF=<n>`: only that one, to look into it.

mod common;

use common::*;
use std::fmt::Write;
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::UiError;
use ultar_ui::{Lang, Point, Size};
use ultar_web::app::page_ui::Shown;
use ultar_web::app::{AppError, Browser, SystemAnswer};
use ultar_web::chrome::library::Shelf;
use ultar_web::chrome::Act;
use ultar_web::engine::page_ui::{
    DialogKind, FormFault, FormKind, PageAsk, PageContext, PageOption,
};
use ultar_web::engine::test_engine::TestEngine;
use ultar_web::engine::{
    EngineError, EngineEvent, Filter, FrameDamage, KeyInput, RequestId, TabId,
};
use ultar_web::model::store::StoreError;
use ultar_web::model::vault::Vault;

type Window = Browser<TestEngine>;

/// Xorshift: the same run for the same seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn of<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }

    fn yes(&mut self) -> bool {
        self.below(2) == 0
    }
}

const WIDTHS: [f32; 9] = [1.0, 240.0, 320.0, 360.0, 480.0, 599.0, 600.0, 720.0, 1400.0];
const HEIGHTS: [f32; 5] = [1.0, 200.0, 420.0, 640.0, 900.0];
const ADDRESSES: [&str; 16] = [
    "ein.example",
    "zwei.example/title/Ein-ziemlich-langer-Titel-einer-Seite",
    "drei.example/trackers/12",
    "vier.example/slow",
    "vier.example/crash",
    "http://192.168.0.1/",
    "http://localhost:8080/",
    "ein.example/certificate/3",
    "192.168.0.7/certificate/1",
    "dateien.example/download/bericht.pdf",
    "ein.example/field/1",
    "ein.example/ask/camera",
    "ein.example/popup",
    "wetter in aleppo",
    "https://name@bank.example.boese.example:8443/https://bank.example/",
    "",
];
const TITLES: [&str; 3] = ["", "Kurz", "Ein Titel \u{202e} mit allerlei"];
/// (Linux key code, the toolkit's key, Shift/Ctrl/Alt): what the window hands on.
const KEYS: [(u16, Key, u8); 34] = [
    (15, Key::Tab, 0),
    (15, Key::Tab, 1),
    (15, Key::Tab, 2),
    (1, Key::Escape, 0),
    (28, Key::Enter, 0),
    (57, Key::Space, 0),
    (14, Key::Backspace, 0),
    (103, Key::ArrowUp, 0),
    (108, Key::ArrowDown, 0),
    (105, Key::ArrowLeft, 0),
    (106, Key::ArrowRight, 0),
    (105, Key::ArrowLeft, 4),
    (106, Key::ArrowRight, 4),
    (102, Key::Home, 0),
    (107, Key::End, 0),
    (158, Key::Escape, 0),
    (127, Key::Menu, 0),
    (68, Key::F(10), 0),
    (63, Key::F(5), 0),
    (38, Key::Char('l'), 2),
    (20, Key::Char('t'), 2),
    (49, Key::Char('n'), 3),
    (17, Key::Char('w'), 2),
    (35, Key::Char('h'), 2),
    (36, Key::Char('j'), 2),
    (24, Key::Char('o'), 3),
    (33, Key::Char('f'), 4),
    (12, Key::Char('-'), 2),
    (13, Key::Char('='), 2),
    (11, Key::Char('0'), 2),
    (30, Key::Char('a'), 2),
    (46, Key::Char('c'), 2),
    (45, Key::Char('x'), 2),
    (47, Key::Char('v'), 2),
];

fn key(b: &mut Window, (code, key, bits): (u16, Key, u8)) -> Result<(), AppError> {
    let modifiers = Modifiers {
        shift: bits & 1 != 0,
        ctrl: bits & 2 != 0,
        alt: bits & 4 != 0,
        ..Modifiers::NONE
    };
    let character = match key {
        Key::Char(c) if bits & 6 == 0 => c as u32,
        _ => 0,
    };
    let input = |pressed| KeyInput {
        code,
        character,
        modifiers: bits,
        pressed,
    };
    b.key(input(true), Some(Event::Key { key, modifiers }))?;
    b.key(input(false), None)
}

fn ask(dice: &mut Dice) -> PageAsk {
    let option = |n: usize| PageOption {
        label: format!("Möglichkeit {n}"),
        selected: n == 1,
        enabled: n != 2,
        group: n == 3,
    };
    match dice.below(6) {
        0 => PageAsk::Choose {
            options: (0..dice.below(9)).map(option).collect(),
            x: 0.0,
            y: 0.0,
        },
        1 => PageAsk::Files {
            multiple: dice.yes(),
            accept: Vec::new(),
        },
        _ => PageAsk::Dialog {
            kind: dice.of(&[
                DialogKind::Alert,
                DialogKind::Confirm,
                DialogKind::Prompt,
                DialogKind::BeforeUnload,
            ]),
            message: "Eine Frage der Seite, die auch über mehrere Zeilen gehen kann.".into(),
            default: "Mona".into(),
        },
    }
}

/// Something a page or the engine does; the tab may be closed by now, or never have been.
fn report(b: &mut Window, dice: &mut Dice, request: u32, what: &mut String) {
    let tab = match dice.below(5) {
        0 => TabId(dice.below(12) as u32),
        _ => b.state().tabs.active().map_or(TabId(1), |t| t.engine),
    };
    let event = match dice.below(12) {
        0 => EngineEvent::Title {
            tab,
            title: dice.of(&TITLES).into(),
        },
        1 => EngineEvent::Progress {
            tab,
            loading: dice.yes(),
            progress: 0.5,
        },
        2 => EngineEvent::Crashed { tab },
        3 => EngineEvent::NewTab {
            opener: tab,
            url: dice.of(&ADDRESSES).into(),
        },
        4 => EngineEvent::Filter(dice.of(&[Filter::Active, Filter::Missing, Filter::Preparing])),
        5 => EngineEvent::PageContext(PageContext {
            tab,
            x: 20,
            y: 30,
            link: dice.yes().then(|| "https://ziel.example/".into()),
            image: dice.yes().then(|| "https://bild.example/a.png".into()),
            editable: dice.yes(),
            selection: dice.yes(),
        }),
        6 => EngineEvent::FormFault {
            tab,
            fault: FormFault {
                kind: FormKind::Empty,
                detail: String::new(),
            },
        },
        7 => EngineEvent::TextField {
            tab,
            field: dice.yes().then_some(1),
        },
        _ => EngineEvent::PageAsk {
            tab,
            request: RequestId(request),
            ask: ask(dice),
        },
    };
    let _ = write!(what, " says {event:?}");
    b.engine_mut().report(event);
}

fn point(b: &Window, dice: &mut Dice) -> Point {
    let Size { w, h } = b.ui().size();
    let part = |dice: &mut Dice, of: f32| of * dice.below(1001) as f32 / 1000.0;
    // (the bars and what opens below them are pressed more often than the page)
    let high = if dice.yes() { h.min(120.0) } else { h };
    Point::new(part(dice, w), part(dice, high))
}

fn press(b: &mut Window, dice: &mut Dice, what: &mut String) -> Result<(), AppError> {
    use PointerButton::{Middle, Primary, Secondary};
    let pos = point(b, dice);
    let to = if dice.below(4) == 0 {
        point(b, dice)
    } else {
        pos
    };
    if dice.below(3) == 0 {
        let _ = write!(what, " with the finger at {pos:?}, let go at {to:?}");
        b.pointer(Event::TouchDown { id: 1, pos })?;
        b.pointer(Event::TouchMove { id: 1, pos: to })?;
        return b.pointer(Event::TouchUp { id: 1, pos: to });
    }
    let button = dice.of(&[Primary, Primary, Primary, Primary, Middle, Secondary]);
    let _ = write!(what, " of {button:?} at {pos:?}, let go at {to:?}");
    b.pointer(Event::PointerMove { pos })?;
    b.pointer(Event::PointerDown { pos, button })?;
    b.pointer(Event::PointerMove { pos: to })?;
    b.pointer(Event::PointerUp { pos: to, button })
}

fn opens(b: &mut Window, dice: &mut Dice, what: &mut String) -> Result<(), AppError> {
    let which = dice.below(8);
    let _ = write!(what, " ({which})");
    match which {
        0 => b.open_settings(),
        1 => b.open_shield(),
        2 => b.open_downloads(),
        3 => b.open_library(dice.of(&[Shelf::Bookmarks, Shelf::History])),
        4 => b.open_tabs(),
        5 => b.open_vault(),
        6 => b.open_menu(),
        _ => b.arrived(dice.of(&ADDRESSES)),
    }
}

/// One step; `what` says which, also when it fails.
fn step(b: &mut Window, dice: &mut Dice, n: u32, what: &mut String) -> Result<(), AppError> {
    match dice.below(16) {
        0 => {
            let size = Size::new(dice.of(&WIDTHS), dice.of(&HEIGHTS));
            let _ = write!(what, "{size:?}");
            b.ui_mut().set_size(size)?;
            b.refresh()?;
        }
        1 => {
            let index = dice.below(b.state().tabs.len());
            let _ = write!(what, "shows tab {index}");
            b.select_tab(index)?;
        }
        2 if b.state().tabs.len() > 1 => {
            let index = dice.below(b.state().tabs.len());
            let _ = write!(what, "closes tab {index}");
            b.close_tab(index)?;
        }
        3 | 4 => {
            let address = dice.of(&ADDRESSES);
            let _ = write!(what, "types {address:?}");
            let field = b.chrome().address;
            if b.ui_mut().focus(field).is_ok() {
                b.ui_mut().set_text(field, address)?;
                key(b, (28, Key::Enter, 0))?;
            }
        }
        5 | 6 => {
            let one = dice.of(&KEYS);
            let _ = write!(what, "{one:?}");
            key(b, one)?;
        }
        7 => {
            let letter = dice.of(&['a', '/', 'ä', 'م', '.']);
            let _ = write!(what, "{letter:?}");
            key(b, (0, Key::Char(letter), 0))?;
        }
        8..=10 => {
            what.push_str("a press");
            press(b, dice, what)?;
        }
        11..=13 => {
            what.push_str("the engine");
            report(b, dice, n, what);
        }
        14 => {
            what.push_str("opens something");
            opens(b, dice, what)?;
        }
        _ => {
            let _ = write!(what, "waits until {}", n * 700);
            b.tick(u64::from(n) * 700)?;
        }
    }
    b.pump(None)
}

/// What has to stand there, whatever came before.
fn stands(b: &mut Window) -> Result<(), String> {
    b.ui_mut().layout();
    let (ui, chrome) = (b.ui(), b.chrome());
    let there = |what: &str, node| match ui.widget(node) {
        Some(_) => Ok(()),
        None => Err(format!("{what} is gone")),
    };
    there("the address", chrome.address)?;
    there("new tab", chrome.new_tab)?;
    if !chrome.is_typing() {
        there("back", chrome.back)?;
        there("the menu", chrome.menu)?;
    }
    let active = b.state().tabs.active_index();
    let tab = chrome.node(Act::Tab(active));
    there("the tab", tab.ok_or("the tab is not in the strip")?)?;
    let asked = match b.page_question() {
        Some(Shown::Dialog { dialog, .. })
        | Some(Shown::Choose { dialog, .. })
        | Some(Shown::More { dialog, .. }) => Some(*dialog),
        _ => None,
    };
    for dialog in [asked, b.overlay().dialog()].into_iter().flatten() {
        if ui.widget(dialog).is_none() || !ui.is_dialog_open(dialog) {
            return Err("a dialog is said to be open and is not".into());
        }
    }
    Ok(())
}

fn window(dice: &mut Dice, system: &Dialog) -> Window {
    let lang = dice.of(&[Lang::Ar, Lang::De, Lang::En]);
    let theme = dice.of(&[ThemeKind::Dark, ThemeKind::Light]);
    let (engine, files) = (TestEngine::with_homes(), Box::new(Files::default()));
    let b = Browser::new(engine, ui(lang, theme), None, files).unwrap();
    let mut b = b.with_asker(Box::new(system.clone()));
    let url = "https://ein.example/";
    b.set_vault(Vault::with(vec![("Ein", "mona", url, "geheim-1")]));
    b
}

#[test]
fn no_order_of_events_ends_the_window() {
    let number = |name| std::env::var(name).ok()?.parse::<u64>().ok();
    let all = 1..=24 * number("ULTAR_LANGE").unwrap_or(1);
    for seed in number("ULTAR_LAUF").map_or(all, |only| only..=only) {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let system = Dialog::default();
        let mut b = window(&mut dice, &system);
        let mut before: Vec<String> = Vec::new();
        for n in 1..=250 {
            if dice.below(12) == 0 {
                let answers = [SystemAnswer::Deny, SystemAnswer::Once, SystemAnswer::Always];
                *system.next.borrow_mut() = Some(dice.of(&answers));
            }
            let mut what = String::new();
            let done = step(&mut b, &mut dice, n, &mut what);
            before.push(what);
            let last = &before[before.len().saturating_sub(14)..];
            if let Err(e) = done {
                panic!("seed {seed}, step {n}: {e}, with {last:#?}");
            }
            if b.is_closed() {
                break;
            }
            if let Err(e) = stands(&mut b) {
                panic!("seed {seed}, step {n}: {e}, with {last:#?}");
            }
        }
    }
}

/// What the runs above found on 26.12.2026: each of these ended the window.
#[test]
fn what_comes_while_something_is_open_does_no_harm() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    // F5 on the start page, with the downloads open
    b.open_downloads().unwrap();
    shortcut(&mut b, 63, 0);
    b.escape().unwrap();
    // F10, Ctrl+H and Ctrl+Shift+O while the page asks something
    open(&mut b, "ein.example");
    let tab = b.state().tabs.active().unwrap().engine;
    let ask = PageAsk::Dialog {
        kind: DialogKind::Alert,
        message: "Guten Tag".into(),
        default: String::new(),
    };
    let request = RequestId(1);
    b.engine_mut()
        .report(EngineEvent::PageAsk { tab, request, ask });
    b.pump(None).unwrap();
    for (code, modifiers) in [(68, 0), (35, 2), (24, 3)] {
        shortcut(&mut b, code, modifiers);
        assert!(b.page_question().is_some() && b.ui().menu_owner().is_none());
    }
    b.escape().unwrap();
    // the context menu of the page comes when the settings are open already
    let menu = PageContext {
        tab,
        editable: true,
        ..PageContext::default()
    };
    b.open_settings().unwrap();
    b.engine_mut().report(EngineEvent::PageContext(menu));
    b.pump(None).unwrap();
    assert!(b.ui().menu_owner().is_none());
    b.escape().unwrap();
    // pictures drawn before the window got smaller
    let damage = FrameDamage {
        x0: 0,
        y0: 0,
        x1: 990,
        y1: 480,
    };
    resize(&mut b, 480.0, 300.0);
    for _ in 0..2 {
        b.engine_mut().report(EngineEvent::Frame { tab, damage });
    }
    b.pump(None).unwrap();
}

/// And when one comes out all the same, the tabs are still there. (An engine that is gone is said
/// once: `clicks.rs`.)
#[test]
fn an_error_leaves_the_window_as_it_is() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    open(&mut b, "ein.example");
    b.goes_on(&AppError::Ui(UiError::InvalidMenu));
    b.goes_on(&AppError::Engine(EngineError::Limit));
    assert!(b.ui().toasts().is_empty(), "nothing the person could do");
    let full = std::io::ErrorKind::StorageFull;
    b.goes_on(&AppError::Store(StoreError::Io(full.into())));
    assert!(says(&mut b, "web.unsaved"));
    assert!(!b.is_closed() && !b.is_engine_gone());
    assert_eq!(b.state().tabs.active().unwrap().url, "https://ein.example/");
}
