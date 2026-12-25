//! The print dialog from the person's side (OFFEN-PLAN 11.20): every choice with clicks and
//! keys, against a stand-in for the print service. What a printer cannot do is not chosen,
//! wrong pages print nothing, a document is laid out only once, and in a low window
//! everything stays in reach.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::print::{
    AddOutcome, Format, PrintDefaults, PrintJob, PrintOutcome, Printer, PrintersReply, SheetBack,
};
use ultar_i18n::{Lang, Translator};
use ultar_office::pdfout::Pdf;
use ultar_printing::{Feed, Paper, PrintPort, Printing};
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::geom::{Point, Rect, Size};
use ultar_ui::paint::PaintEnv;
use ultar_ui::snapshot;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{Role, Ui};
use ultar_ui::widgets::Label;

const LIMIT: Duration = Duration::from_secs(30);
const DESK: Size = Size {
    w: 1000.0,
    h: 720.0,
};
const PHONE: Size = Size { w: 390.0, h: 844.0 };

#[derive(Default)]
struct Service {
    printers: Vec<Printer>,
    defaults: PrintDefaults,
    answer: Mutex<Option<PrintOutcome>>,
    jobs: Mutex<Vec<(PrintJob, Vec<u8>)>>,
}

impl PrintPort for Service {
    fn printers(&self) -> Vec<Printer> {
        self.printers.clone()
    }

    fn listed(&self) -> PrintersReply {
        PrintersReply {
            printers: self.printers(),
            defaults: self.defaults,
        }
    }

    fn add(&self, _address: &str) -> AddOutcome {
        AddOutcome::Declined
    }

    fn remove(&self, _id: u32) -> Vec<Printer> {
        Vec::new()
    }

    fn print(&self, job: &PrintJob, feed: Feed) -> PrintOutcome {
        let mut data = Vec::new();
        if feed(&mut data).is_err() {
            return PrintOutcome::BadJob;
        }
        self.jobs.lock().unwrap().push((job.clone(), data));
        let answer = self.answer.lock().unwrap().clone();
        answer.unwrap_or(PrintOutcome::Sent { job: 1 })
    }
}

/// A printer that can do everything, encrypted.
fn office() -> Printer {
    Printer {
        id: 3,
        name: "Office printer".into(),
        address: "ipps://192.168.1.30:631/ipp/print".into(),
        formats: vec![Format::Pdf, Format::PwgRaster],
        color: true,
        duplex: true,
        short_edge: true,
        page_ranges: true,
        resolutions: vec![75],
        secure: true,
        ..Printer::default()
    }
}

/// `pages` pages, each with one more black square than the one before.
fn document(pages: usize) -> Vec<u8> {
    let mut pdf = Pdf::new();
    for n in 0..pages {
        let i = pdf.add_page(200.0, 200.0);
        let page = pdf.page(i).expect("the page");
        for k in 0..=n {
            page.fill_rect(10.0 + 20.0 * k as f32, 10.0, 10.0, 10.0, [0, 0, 0]);
        }
    }
    pdf.finish()
}

/// An app's window with nothing but the dialog in it.
struct Window {
    ui: Ui,
    printing: Printing,
    service: Arc<Service>,
}

impl Window {
    fn new(printers: Vec<Printer>, size: Size, lang: Lang, theme: ThemeKind) -> Window {
        let mut tr = Translator::new(lang);
        ultar_printing::i18n::add_to(&mut tr);
        let mode = if size.w < 600.0 {
            InputMode::Touch
        } else {
            InputMode::Pointer
        };
        let service = Arc::new(Service {
            printers,
            ..Service::default()
        });
        let mut printing = Printing::default();
        assert!(!printing.offered());
        printing.set_port(Some(service.clone()));
        Window {
            ui: Ui::new(PaintEnv::new(lang, theme), mode, size, tr).expect("ui"),
            printing,
            service,
        }
    }

    fn desk(printers: Vec<Printer>) -> Window {
        Window::new(printers, DESK, Lang::En, ThemeKind::Light)
    }

    fn open(&mut self, paper: Paper) {
        self.printing.open(&mut self.ui, paper).expect("opens");
        self.settled();
    }

    /// `true`: a job was sent meanwhile.
    fn settled(&mut self) -> bool {
        let start = Instant::now();
        let mut sent = false;
        while self.printing.busy() {
            sent |= self.printing.poll(&mut self.ui).expect("poll");
            assert!(start.elapsed() < LIMIT, "the step did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        sent
    }

    fn send(&mut self, event: Event) {
        for action in self.ui.handle(event).actions {
            self.printing.action(&mut self.ui, &action).expect("action");
        }
    }

    fn press(&mut self, key: Key) {
        let modifiers = Modifiers::default();
        self.send(Event::Key { key, modifiers });
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(if c == ' ' { Key::Space } else { Key::Char(c) });
        }
    }

    fn rect(&mut self, role: Role, label: &Label) -> Option<Rect> {
        let tree = self.ui.a11y_tree();
        let node = tree
            .iter()
            .find(|n| n.role == role && n.name.as_ref() == Some(label))?
            .id;
        self.ui.layout();
        self.ui.rect(node)
    }

    fn click_at(&mut self, r: Rect) {
        let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let button = PointerButton::Primary;
        self.send(Event::PointerMove { pos });
        self.send(Event::PointerDown { pos, button });
        self.send(Event::PointerUp { pos, button });
    }

    fn click(&mut self, key: &str) {
        let r = self.rect(Role::Button, &Label::key(key));
        let r = r.unwrap_or_else(|| panic!("no button {key}"));
        self.click_at(r);
    }

    /// Opens the list `name` and chooses its option number `nth` with the arrow keys.
    fn choose(&mut self, name: &str, nth: usize) {
        let r = self.rect(Role::Select, &Label::key(name));
        self.click_at(r.unwrap_or_else(|| panic!("no list {name}")));
        self.press(Key::Home);
        for _ in 0..nth {
            self.press(Key::ArrowDown);
        }
        self.press(Key::Enter);
    }

    /// The list `name` shows its options.
    fn is_open(&mut self, name: &str) -> bool {
        let label = Some(Label::key(name));
        let tree = self.ui.a11y_tree();
        let list = tree
            .iter()
            .find(|n| n.role == Role::Select && n.name == label);
        list.is_some_and(|n| self.ui.is_open(n.id))
    }

    fn shows(&mut self, key: &str) -> bool {
        let name = Some(Label::key(key));
        self.ui.a11y_tree().into_iter().any(|n| n.name == name)
    }

    fn jobs(&self) -> Vec<(PrintJob, Vec<u8>)> {
        self.service.jobs.lock().unwrap().clone()
    }
}

/// A document of `pages` pages whose file is counted every time it is laid out.
fn counted(pages: usize) -> (Paper, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let laid = count.clone();
    let make = move || {
        laid.fetch_add(1, Ordering::SeqCst);
        Ok(document(pages))
    };
    (Paper::made("Letter", Arc::new(make)), count)
}

/// The header words of the raster's pages: Duplex, Tumble, the two transforms, total.
fn headers(data: &[u8]) -> Vec<[u32; 5]> {
    assert!(data.starts_with(b"RaS2"), "no PWG raster");
    let word = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
    (0..data.len())
        .filter(|i| data[*i..].starts_with(b"PwgRaster\0"))
        .map(|i| [272, 368, 456, 460, 452].map(|o| word(i + o)))
        .collect()
}

#[test]
fn every_choice_reaches_the_job() {
    let mut w = Window::desk(vec![office()]);
    let (paper, laid) = counted(6);
    w.open(paper);
    w.click("print.more_name");
    w.click("print.more_name");
    w.click("print.fewer_name");
    w.choose("print.pages", 1);
    w.type_text("2-3, 5");
    w.choose("print.sides", 2);
    w.choose("print.color", 1);
    w.click("print.print");
    assert!(w.settled(), "sent");
    assert!(!w.printing.is_open());
    let (job, data) = &w.jobs()[0];
    assert_eq!((job.copies, job.pages, job.color), (2, 3, false));
    assert_eq!((job.duplex, job.short_edge), (true, true));
    assert_eq!(job.ranges, [(2, 3), (5, 5)]);
    assert_eq!((job.format, job.document.as_str()), (Format::Pdf, "Letter"));
    assert!(data.starts_with(b"%PDF"));
    // laid out once, when the dialog opened: what was counted is what is printed
    assert_eq!(laid.load(Ordering::SeqCst), 1);
}

/// `printers.default`, `.duplex`, `.greyscale`: the dialog starts with them; what the person
/// chose in it stays for the next document, whatever the settings say.
#[test]
fn the_dialog_starts_as_the_person_set_it() {
    let hall = Printer {
        id: 1,
        name: "Hall".into(),
        ..office()
    };
    let mut w = Window::desk(vec![hall, office()]);
    let service = Arc::new(Service {
        printers: w.service.printers.clone(),
        defaults: PrintDefaults {
            printer: Some(3),
            duplex: true,
            short_edge: true,
            greyscale: true,
        },
        ..Service::default()
    });
    w.printing.set_port(Some(service.clone()));
    let paper = || Paper {
        pages: Some(4),
        ..counted(4).0
    };
    w.open(paper());
    w.click("print.print");
    assert!(w.settled());
    let first = service.jobs.lock().unwrap()[0].0.clone();
    assert_eq!((first.printer, first.color), (3, false));
    assert!(first.duplex && first.short_edge);
    w.open(paper());
    w.choose("print.color", 0);
    w.click("print.print");
    assert!(w.settled());
    let second = service.jobs.lock().unwrap()[1].0.clone();
    assert!(second.printer == 3 && second.color && second.duplex);
}

#[test]
fn a_printer_without_pdf_gets_only_the_chosen_pages_with_the_backs_turned() {
    let raster = Printer {
        formats: vec![Format::PwgRaster],
        sheet_back: SheetBack::Rotated,
        ..office()
    };
    let mut w = Window::desk(vec![raster]);
    w.open(counted(5).0);
    w.choose("print.pages", 1);
    w.type_text("1-3");
    w.choose("print.sides", 1);
    w.click("print.print");
    assert!(w.settled());
    let (job, data) = &w.jobs()[0];
    assert_eq!((job.format, job.pages), (Format::PwgRaster, 3));
    assert!(job.ranges.is_empty(), "the pages are chosen already");
    let turned = u32::MAX;
    assert_eq!(
        headers(data),
        [[1, 0, 1, 1, 3], [1, 0, turned, turned, 3], [1, 0, 1, 1, 3]]
    );
}

#[test]
fn wrong_pages_print_nothing_and_say_what_is_there() {
    let mut w = Window::desk(vec![office()]);
    w.open(counted(4).0);
    w.choose("print.pages", 1);
    // the field has the focus as soon as it is there
    w.type_text("7");
    w.press(Key::Enter);
    assert!(
        !w.printing.busy() && w.jobs().is_empty(),
        "nothing goes out"
    );
    let wrong = Label::key_with("print.range_bad", &[("pages", "4")]);
    let tree = w.ui.a11y_tree();
    let field = tree
        .iter()
        .find(|n| n.role == Role::TextField)
        .expect("field");
    assert_eq!(w.ui.error(field.id), Some(&wrong));
    assert_eq!(w.ui.focused(), Some(field.id), "back in the field");
    w.press(Key::Backspace);
    w.type_text("4");
    w.press(Key::Enter);
    assert!(w.settled());
    assert_eq!(w.jobs()[0].0.ranges, [(4, 4)]);
}

#[test]
fn what_a_printer_cannot_do_is_not_chosen() {
    let simple = Printer {
        formats: vec![Format::Pdf],
        color: false,
        duplex: false,
        short_edge: false,
        page_ranges: false,
        secure: false,
        ..office()
    };
    let mut w = Window::desk(vec![simple]);
    w.open(counted(4).0);
    assert!(w.shows("print.open_way"), "says that nothing is encrypted");
    for (name, nth) in [
        ("print.pages", 1),
        ("print.pages", 2),
        ("print.sides", 1),
        ("print.sides", 2),
        ("print.color", 0),
    ] {
        w.choose(name, nth);
        if w.is_open(name) {
            // an option that is not available leaves the list open
            w.press(Key::Escape);
        }
    }
    w.click("print.print");
    assert!(w.settled());
    let (job, _) = &w.jobs()[0];
    assert_eq!((job.pages, job.duplex, job.color), (4, false, false));
    assert!(job.ranges.is_empty());
    let mut w = Window::desk(vec![office()]);
    w.open(counted(4).0);
    assert!(!w.shows("print.open_way"), "an encrypted way needs no hint");
}

/// Gerätelauf 25.12.2026 (11.20): the dialog said "1 Seiten" for a picture.
#[test]
fn one_page_is_said_in_the_singular() {
    for (lang, pages, end) in [
        (Lang::De, 1, " · 1 Seite"),
        (Lang::De, 4, " · 4 Seiten"),
        (Lang::En, 1, " · 1 page"),
    ] {
        let mut w = Window::new(vec![office()], DESK, lang, ThemeKind::Light);
        w.open(counted(pages).0);
        let tree = w.ui.a11y_tree();
        let said = |n: &Label| n.resolve(w.ui.translator()).ends_with(end);
        let there = tree.iter().filter_map(|n| n.name.as_ref()).any(said);
        assert!(there, "{lang:?}: {end}");
    }
}

#[test]
fn one_page_asks_for_no_part_and_no_back() {
    let mut w = Window::desk(vec![office()]);
    w.open(counted(1).0);
    assert!(!w.shows("print.pages") && !w.shows("print.sides"));
    assert!(w.shows("print.color") && w.shows("print.copies"));
}

#[test]
fn a_document_that_cannot_be_laid_out_is_not_sent() {
    for broken in [0, 1, 2] {
        let mut w = Window::desk(vec![office()]);
        w.open(Paper::made(
            "Broken",
            Arc::new(move || match broken {
                0 => Err(io::Error::from(io::ErrorKind::InvalidData)),
                1 => Ok(b"no document".to_vec()),
                _ => panic!("the layout failed"),
            }),
        ));
        assert_eq!(w.printing.status(), Some("print.no_pages"));
        w.click("print.print");
        assert!(!w.printing.busy() && w.jobs().is_empty());
        w.click("print.cancel");
        assert!(!w.printing.is_open());
    }
}

#[test]
fn no_stays_in_the_dialog_and_a_changed_key_is_named() {
    let mut w = Window::desk(vec![office()]);
    for (answer, status) in [
        (PrintOutcome::Declined, "print.declined"),
        (PrintOutcome::KeyChanged, "print.key_changed"),
    ] {
        *w.service.answer.lock().unwrap() = Some(answer);
        w.open(counted(2).0);
        w.click("print.print");
        assert!(!w.settled(), "not sent");
        assert!(w.printing.is_open());
        assert_eq!(w.printing.status(), Some(status));
        w.press(Key::Escape);
        assert!(!w.printing.is_open(), "Escape closes it");
    }
}

#[test]
fn the_dialog_comes_back_into_a_tree_that_was_built_anew() {
    let mut w = Window::desk(vec![office()]);
    w.open(counted(9).0);
    w.choose("print.pages", 1);
    w.type_text("3");
    // the app builds its window again under the open dialog, the second time with many more
    // widgets before it: one of them has the name now that the dialog had in the first tree
    for count in [1, 500] {
        w.ui.clear();
        let root = w.ui.root();
        for _ in 0..count {
            let text = ultar_ui::widgets::Text::new(Label::data("page"));
            w.ui.add(root, text).expect("text");
        }
        w.printing.rebuilt(&mut w.ui).expect("rebuilt");
    }
    let texts = |w: &mut Window| {
        let page = Some(Label::data("page"));
        w.ui.a11y_tree().iter().filter(|n| n.name == page).count()
    };
    w.type_text("-5");
    w.press(Key::Enter);
    assert!(w.settled());
    assert_eq!(w.jobs()[0].0.ranges, [(3, 5)], "typed on where it was");
    assert_eq!(texts(&mut w), 500, "the app's own widgets are all there");
}

/// Everything of the dialog is inside the window: nothing is cut, the buttons stay in reach.
#[test]
fn every_language_theme_and_size_shows_the_whole_dialog() {
    let low = Size::new(700.0, 420.0);
    for lang in [Lang::En, Lang::De, Lang::Ar] {
        for (size, name) in [(DESK, "desktop"), (PHONE, "handy"), (low, "niedrig")] {
            let theme = if lang == Lang::De {
                ThemeKind::Dark
            } else {
                ThemeKind::Light
            };
            let open = Printer {
                secure: false,
                ..office()
            };
            let mut w = Window::new(vec![open], size, lang, theme);
            w.open(counted(12).0);
            let which = "print.pages";
            w.choose(which, 1);
            w.type_text("1-3, 5");
            for key in ["print.cancel", "print.print"] {
                let r = w.rect(Role::Button, &Label::key(key)).expect(key);
                assert!(
                    r.x >= 0.0 && r.x + r.w <= size.w && r.y + r.h <= size.h - 24.0,
                    "{key} {lang:?} {name}: {r:?}"
                );
            }
            let canvas = snapshot::render(&mut w.ui).expect("painted");
            if let Some(dir) = std::env::var_os("ULTAR_SHOTS") {
                let image = snapshot::Image::from_canvas(&canvas);
                let file = format!("drucken-{name}-{}.png", lang.code());
                let png = image.encode_png().expect("png");
                std::fs::write(std::path::Path::new(&dir).join(file), png).expect("written");
            }
        }
    }
}

/// The document is laid out between the press on a button and the release: the click counts.
#[test]
fn a_button_that_is_held_outlives_what_a_thread_finished() {
    let mut w = Window::desk(vec![office()]);
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let make = move || {
        let _ = wait.lock().unwrap().recv();
        Ok(document(2))
    };
    let paper = Paper::made("Letter", Arc::new(make));
    w.printing.open(&mut w.ui, paper).expect("opens");
    let start = Instant::now();
    while !w.shows("print.more_name") {
        w.printing.poll(&mut w.ui).expect("poll");
        assert!(start.elapsed() < LIMIT);
        std::thread::sleep(Duration::from_millis(1));
    }
    let more = w.rect(Role::Button, &Label::key("print.more_name"));
    let (pos, button) = (more.unwrap().center(), PointerButton::Primary);
    w.send(Event::PointerDown { pos, button });
    go.send(()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    w.printing.poll(&mut w.ui).expect("poll");
    assert!(w.printing.busy(), "it waits");
    w.send(Event::PointerUp { pos, button });
    assert!(!w.settled());
    w.click("print.print");
    assert!(w.settled());
    assert_eq!(w.jobs()[0].0.copies, 2);
}
