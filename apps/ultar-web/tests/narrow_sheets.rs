//! What opens above a narrow window and what stands in it: everything lies in the window, and
//! nothing is cut. And one that gets another width – a phone that is turned, a window that is
//! docked – keeps what is open and what the person has typed.

mod common;

use common::*;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::NodeId;
use ultar_ui::{Lang, Rect};
use ultar_web::app::page_ui::Shown;
use ultar_web::app::{Browser, Overlay};
use ultar_web::chrome::library::Shelf;
use ultar_web::chrome::Act;
use ultar_web::engine::page_ui::{DialogKind, PageAsk, PageOption};
use ultar_web::engine::test_engine::{Recorded, TestEngine};
use ultar_web::engine::{EngineEvent, RequestId};
use ultar_web::model::vault::Vault;

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];
const NARROW: [f32; 3] = [320.0, 360.0, 480.0];
type Window = Browser<TestEngine>;

/// A site whose name is longer than the field of a narrow window.
const LONG: &str = "anmeldung.eine-ziemlich-lange-adresse.ein.example";

fn asks(b: &mut Window, ask: PageAsk) {
    let tab = b.state().tabs.active().unwrap().engine;
    let request = RequestId(7);
    b.engine_mut()
        .report(EngineEvent::PageAsk { tab, request, ask });
    b.pump(None).unwrap();
}

fn prompt(b: &mut Window) {
    open(b, LONG);
    let message = "Wie heißt du? Der Name steht später unter deinem Beitrag, für alle sichtbar.";
    asks(
        b,
        PageAsk::Dialog {
            kind: DialogKind::Prompt,
            message: message.into(),
            default: "Mona".into(),
        },
    );
}

fn choice(b: &mut Window) {
    open(b, LONG);
    let option = |n: u32| PageOption {
        label: format!("Möglichkeit {n}, mit einem Namen, der nicht in eine Zeile passt"),
        selected: n == 2,
        enabled: n != 3,
        group: false,
    };
    let options = (1..=12).map(option).collect();
    asks(
        b,
        PageAsk::Choose {
            options,
            x: 0.0,
            y: 0.0,
        },
    );
}

fn downloads(b: &mut Window) {
    for name in ["bericht.pdf", "ein-ziemlich-langer-dateiname-2026.tar.zst"] {
        open(b, &format!("dateien.example/download/{name}"));
    }
    b.open_downloads().unwrap();
}

fn vault(b: &mut Window) {
    let user = "ein.ziemlich.langer.name@ein.example";
    let url = "https://ein.example/";
    b.set_vault(Vault::with(vec![("Ein", user, url, "geheim-1")]));
    open(b, "ein.example");
    b.open_vault().unwrap();
}

fn library(b: &mut Window, shelf: Shelf) {
    let pages = [
        "ein.example",
        LONG,
        "dritte.example/title/Eine-Seite-mit-einem-langen-Titel",
    ];
    for page in pages {
        open(b, page);
        b.handle_actions(&[ultar_ui::event::Action {
            node: b.chrome().menu,
            kind: ultar_ui::event::ActionKind::MenuChosen(ultar_web::chrome::panels::MENU_BOOKMARK),
        }])
        .unwrap();
    }
    b.open_library(shelf).unwrap();
}

fn tabs(b: &mut Window) {
    for n in 1..=9 {
        let title = "Eine-Seite-mit-einem-langen-Titel";
        open(b, &format!("seite{n}.example/title/{title}-{n}"));
        b.new_tab(n % 3 == 0).unwrap();
    }
    b.open_tabs().unwrap();
}

type Step = fn(&mut Window);

/// What stands in the window, and how one gets there.
const VIEWS: [(&str, Step); 14] = [
    ("start", |_| {}),
    ("privat", |b| b.new_tab(true).unwrap()),
    ("verweigert", |b| open(b, "http://127.0.0.1:8080/")),
    ("heimnetz", |b| open(b, "192.168.0.1")),
    ("zertifikat", |b| {
        open(b, "ein.example");
        open(b, &format!("https://{LONG}/certificate/3"));
    }),
    ("seitenblatt", |b| {
        open(b, &format!("{LONG}/trackers/12"));
        b.open_shield().unwrap();
    }),
    ("downloads", downloads),
    ("einstellungen", |b| b.open_settings().unwrap()),
    ("kennwoerter", vault),
    ("lesezeichen", |b| library(b, Shelf::Bookmarks)),
    ("verlauf", |b| library(b, Shelf::History)),
    ("tabliste", tabs),
    ("frage", prompt),
    ("auswahl", choice),
];

/// Everything the window says or offers lies between its sides, and no text is cut (a site that is
/// too long for a narrow field says so with "…"; a wide one shows the beginning of the address).
fn whole(b: &mut Window, name: &str) {
    let width = b.ui().size().w;
    for node in b.ui_mut().a11y_tree() {
        let (rect, what) = (node.rect, &node.name);
        let inside = rect.x >= -0.5 && rect.right() <= width + 0.5;
        assert!(inside, "{name}: {rect:?} of {:?} {what:?}", node.role);
    }
    let mut cut = cut(b, name);
    cut.retain(|text| width < 600.0 || !text.contains("\"https://"));
    assert!(cut.is_empty(), "{name}: {cut:?}");
}

#[test]
fn everything_fits_a_narrow_window() {
    for (lang, width) in LANGS.into_iter().flat_map(|l| NARROW.map(|w| (l, w))) {
        for (what, step) in VIEWS {
            let mut b = browser(lang, ThemeKind::Light);
            resize(&mut b, width, 640.0);
            step(&mut b);
            whole(&mut b, &format!("f1-eng-{what}-{width}-{}", lang.code()));
        }
    }
}

/// The dialog that is open: a panel or sheet of the browser, or what a page asks.
fn opened(b: &Window) -> Option<NodeId> {
    let asked = b.page_question().and_then(|shown| match shown {
        Shown::Dialog { dialog, .. } | Shown::Choose { dialog, .. } => Some(*dialog),
        _ => None,
    });
    b.overlay().dialog().or(asked)
}

fn rect(b: &mut Window, node: NodeId) -> Rect {
    b.ui_mut().layout();
    b.ui().rect(node).expect("it is shown")
}

/// Before, a window that got room for a tab less was built anew, and what a page asked was gone
/// for good: it got no answer, and no page could ask again.
#[test]
fn what_is_open_stays_when_the_window_gets_another_width() {
    for (what, step) in VIEWS {
        let mut b = browser(Lang::De, ThemeKind::Light);
        resize(&mut b, 720.0, 640.0);
        step(&mut b);
        let before = opened(&b);
        for width in [360.0, 720.0, 320.0] {
            resize(&mut b, width, 640.0);
            assert_eq!(opened(&b), before, "{what} {width}");
            whole(&mut b, &format!("f1-gedreht-{what}-{width}-de"));
            let Some(dialog) = before else {
                continue;
            };
            assert!(b.ui().is_dialog_open(dialog), "{what} {width}");
            // a panel hangs on the button it belongs to
            let act = match b.overlay() {
                Overlay::Shield(_) | Overlay::Vault(_) => Act::Shield,
                Overlay::Downloads(_) => Act::Downloads,
                _ => continue,
            };
            let button = b.chrome().node(act).unwrap();
            let (button, panel) = (rect(&mut b, button), rect(&mut b, dialog));
            // (one that is higher than the room below it stands on the window's lower edge)
            let below = panel.y == button.bottom() + 8.0 || panel.bottom() == 640.0 - 8.0;
            assert!(below, "{what} {width}: {panel:?} {button:?}");
            let at_it = panel.x <= button.x && panel.right() >= button.x;
            assert!(at_it, "{what} {width}: {panel:?} {button:?}");
        }
        // and it still answers
        b.escape().unwrap();
        assert_eq!(opened(&b), None, "{what}");
    }
}

/// The library and the list of tabs show their rows, whatever the window was when they opened.
#[test]
fn a_sheet_keeps_room_for_its_rows() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    library(&mut b, Shelf::Bookmarks);
    for width in [990.0, 480.0, 320.0, 990.0] {
        resize(&mut b, width, 640.0);
        let Overlay::Library(sheet) = b.overlay().clone() else {
            panic!("no library at {width}");
        };
        assert_eq!(sheet.rows.len(), 3);
        for row in &sheet.rows {
            let (row, sheet) = (rect(&mut b, row.open), rect(&mut b, sheet.dialog));
            let inside = row.y >= sheet.y && row.bottom() <= sheet.bottom();
            assert!(row.h >= 32.0 && inside, "{width}: {row:?} in {sheet:?}");
        }
        let close = rect(&mut b, sheet.close);
        assert!(close.bottom() <= 640.0, "{width}: {close:?}");
    }
}

#[test]
fn what_is_typed_stays_when_the_window_gets_another_width() {
    let mut b = browser(Lang::Ar, ThemeKind::Light);
    // on the start page, in its field
    type_text(&mut b, "Wetter");
    for width in [360.0, 720.0, 320.0] {
        resize(&mut b, width, 640.0);
        let field = b.chrome().start_search.unwrap();
        assert_eq!(b.ui().text(field).unwrap(), "Wetter", "{width}");
        assert_eq!(b.ui().focused(), Some(field), "{width}");
    }
    resize(&mut b, 360.0, 640.0);
    open(&mut b, "ein.example");
    shortcut(&mut b, 38, 2);
    type_text(&mut b, "zwei.ex");
    for (width, alone) in [(720.0, false), (360.0, true), (480.0, true), (990.0, false)] {
        resize(&mut b, width, 640.0);
        let field = b.chrome().address;
        assert_eq!(b.ui().text(field).unwrap(), "zwei.ex", "{width}");
        assert_eq!(b.ui().focused(), Some(field), "{width}");
        assert_eq!(b.chrome().is_typing(), alone, "{width}");
    }
    type_enter(&mut b, "ample");
    let tab = b.state().tabs.active().unwrap();
    assert_eq!(tab.url, "https://zwei.example/");
}

/// The page itself is not built anew: its picture stays until the engine has one of the new size.
#[test]
fn the_page_goes_on_when_the_window_gets_another_width() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    open(&mut b, "ein.example");
    let page = b.chrome().page;
    for width in [360.0, 720.0] {
        resize(&mut b, width, 640.0);
        assert_eq!(b.chrome().page, page, "{width}");
        assert_eq!(b.ui().focused(), page, "{width}: it has the keyboard");
        let mut told = b.engine().recorded().iter().rev();
        let last = told.find_map(|r| match r {
            Recorded::Resize(_, w, ..) => Some(*w),
            _ => None,
        });
        assert_eq!(last, Some(width as u32));
    }
}

/// The picture of the address field, its text alone.
fn field(address: &str, width: f32) -> Vec<u8> {
    let mut b = browser(Lang::De, ThemeKind::Light);
    resize(&mut b, width, 640.0);
    open(&mut b, address);
    let node = b.chrome().address;
    let area = rect(&mut b, node);
    let canvas = ultar_ui::snapshot::render(b.ui_mut()).unwrap();
    let row = canvas.width() as usize * 4;
    let (from, to) = (area.x as usize * 4, area.right() as usize * 4);
    let lines = (area.y as usize)..(area.bottom() as usize);
    let part = |y: usize| canvas.data()[y * row + from..y * row + to].to_vec();
    lines.flat_map(part).collect()
}

/// A page writes behind its site what it likes, the name of another one, too. The field showed the
/// end of a long address: `https://boese.example/…/https://bank.example/` looked like the bank.
#[test]
fn the_site_is_in_view_however_long_the_address_is() {
    let path = "weit/".repeat(60);
    let at = |host: &str, end: &str| format!("https://{host}/{path}{end}");
    for width in [720.0, 990.0] {
        let shown = field(&at("boese.example", "bank.example"), width);
        let of_another = field(&at("gut.example", "bank.example"), width);
        let same_site = field(&at("boese.example", "kasse.example"), width);
        assert!(shown != of_another && shown == same_site, "{width}");
    }
}

/// Of a site that is too long for a narrow field its end stands there, whoever owns that owns the
/// rest, and "…" says that something is missing: `bank-example.boese.example` is not the bank.
#[test]
fn a_site_that_is_too_long_says_so() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    for (width, whole) in [(320.0, false), (590.0, true), (360.0, false)] {
        resize(&mut b, width, 640.0);
        open(&mut b, LONG);
        let field = b.chrome().address;
        let shown = b.ui().text(field).unwrap().to_owned();
        assert_eq!(shown == LONG, whole, "{width}: {shown}");
        let the_end = |site: &str, least: usize| {
            let end = site.strip_prefix('…').unwrap_or(site);
            LONG.ends_with(end) && end.len() >= least
        };
        assert!(the_end(&shown, 12), "{width}: {shown}");
        nothing_cut(&mut b, &format!("f1-schmal-lang-{width}"));
        // whoever types in it gets all of it
        b.ui_mut().focus(field).unwrap();
        b.tick(1).unwrap();
        assert_eq!(b.ui().text(field).unwrap(), format!("https://{LONG}/"));
        // that a page is not encrypted stands there, too
        open(&mut b, &format!("http://{LONG}/"));
        let shown = b.ui().text(b.chrome().address).unwrap().to_owned();
        let site = shown.strip_prefix("http://").expect("it says so");
        assert!(the_end(site, 7), "{width}: {shown}");
    }
}
