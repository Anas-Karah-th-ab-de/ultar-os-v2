//! A document is read in a process apart (finding f2): a page that takes all memory of the PDF
//! library or never ends costs only itself, and a change that ends it costs only that change. The
//! window, the other pages and what the person wrote before are still there and can be saved.
//!
//! The library here is the program's, with less memory and less time ([`Times`]). It goes wrong at
//! the next change of a document that has a word for it in it – a note can bring that in.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use ultar_apart::Kept;
use ultar_i18n::Lang;
use ultar_office::pdf::{PageImage, PdfDoc};
use ultar_pdf::apart::{self, Pdf, Times, FLAG};
use ultar_pdf::app::App;
use ultar_pdf::doc::DocState;
use ultar_pdf::text::PageText;
use ultar_ui::event::Key;
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;

/// Longest work on one question.
const SHORT: Duration = Duration::from_secs(10);
/// In place of the program. (Only a change has memory to write into, its standard output; what it
/// writes without end is bounded here as well, for the day it is not bounded there.)
const LIBRARY: &str = r#"#!/bin/sh
said=$(grep -a -o 'library-[a-z]*' /proc/self/fd/2 | head -n 1)
[ -f /proc/self/fd/1 ] || said=
case "$said" in
library-ends) kill -SEGV $$ ;;
library-waits) exec sleep 600 ;;
library-fills)
    ulimit -f 200000
    cat /dev/zero
    exec 3>&1
    stat -L -c %s /proc/$$/fd/3 >"${0%/*}/size"
    exit 1 ;;
esac
grep -q 'nothing-reads-this' /proc/self/fd/2 && exit 1
ulimit -v 500000
exec "PROGRAM" "$@"
"#;

/// Documents are read by [`LIBRARY`] from now on; the folder it is in.
fn library() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let name = format!("ultar-pdf-library-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("library");
        let script = LIBRARY.replace("PROGRAM", env!("CARGO_BIN_EXE_ultar-pdf"));
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o700)).unwrap();
        let times = Times {
            page: SHORT,
            change: SHORT,
            ..Times::USUAL
        };
        apart::read_apart(program, times);
        folder
    })
}

/// How many helpers have a document of `long` bytes in their hands.
fn helpers(long: usize) -> usize {
    let own = std::process::id().to_string();
    let entries = std::fs::read_dir("/proc").unwrap().flatten();
    let mine = entries.filter(|e| {
        let read = |name: &str| std::fs::read(e.path().join(name)).unwrap_or_default();
        let status = String::from_utf8_lossy(&read("status")).into_owned();
        let parent = status.lines().find_map(|l| l.strip_prefix("PPid:"));
        let line = String::from_utf8_lossy(&read("cmdline")).into_owned();
        let open = std::fs::read_dir(e.path().join("fd")).into_iter().flatten();
        let mut sizes = open.flatten().map(|fd| std::fs::metadata(fd.path()));
        parent.is_some_and(|p| p.trim() == own)
            && line.contains(FLAG)
            && sizes.any(|d| d.is_ok_and(|d| d.size() == long as u64))
    });
    mine.count()
}

/// A stream object: its entries besides the length, and its bytes.
fn stream(entries: &str, bytes: &str) -> String {
    let long = bytes.len();
    format!("<< {entries} /Length {long} >>\nstream\n{bytes}\nendstream")
}

/// Three pages: a red field, `second` (its contents and resources), a red field. `more` are
/// further objects, from number 7 on.
fn three(second: &str, more: &[String]) -> Vec<u8> {
    let page =
        |rest: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] {rest} >>");
    let (first, second) = (page("/Contents 6 0 R"), page(second));
    let mut all = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_owned(),
        first.clone(),
        second,
        first,
        stream("", "0.8 0 0 rg 0 0 300 400 re f"),
    ];
    all.extend_from_slice(more);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    pdf_of(&all)
}

/// Page 2 has a picture of 30,000 by 30,000 pixels, as it says: there are four bytes of it.
fn greedy() -> Vec<u8> {
    let picture = "/Type /XObject /Subtype /Image /Width 30000 /Height 30000 \
                   /BitsPerComponent 1 /ImageMask true";
    let more = [
        stream("", "q 300 0 0 400 0 0 cm /I Do Q"),
        stream(picture, "abcd"),
    ];
    let first = "/Contents 7 0 R /Resources << /XObject << /I 8 0 R >> >>";
    three(first, &more)
}

/// Page 2 draws a form that draws a form ten times, and so on: ten thousand million fields.
fn endless() -> Vec<u8> {
    let mut forms = vec![stream("", "/F Do")];
    for next in 9..=18 {
        let entries = format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 300 400] \
             /Resources << /XObject << /F {next} 0 R >> >>"
        );
        forms.push(stream(&entries, &"/F Do ".repeat(10)));
    }
    let last = "/Type /XObject /Subtype /Form /BBox [0 0 300 400]";
    forms.push(stream(last, "0 0 9 9 re f"));
    let first = "/Contents 7 0 R /Resources << /XObject << /F 8 0 R >> >>";
    three(first, &forms)
}

/// A window on `document`, page 1 shown; and its file.
fn window(test: &str, document: &[u8]) -> (App, PathBuf) {
    library();
    let areas = areas(test, &[]);
    let file = areas.join("documents/a.pdf");
    std::fs::write(&file, document).unwrap();
    let uri = Some("files://documents/a.pdf");
    let mut app = reader(uri, &areas, Lang::En, ThemeKind::Light, WIDE);
    open_and_show(&mut app);
    (app, file)
}

/// Writes a note on the page shown; whether it is in the document now.
fn note(app: &mut App, text: &str) -> bool {
    if button_of(app, "pdf.edit.note").is_none() {
        press_button(app, "pdf.edit");
    }
    press_button(app, "pdf.edit.note");
    let area = app.page_area().unwrap();
    let at = Point::new(area.x + area.w / 2.0, area.y + 80.0);
    drag(app, at, at);
    type_text(app, text);
    press(app, Key::Enter);
    assert!(pump_until(app, LIMIT, |a| !a.editing_busy()));
    app.edited().is_some_and(|new| has(&new, text))
}

fn has(bytes: &[u8], what: &str) -> bool {
    bytes.windows(what.len()).any(|w| w == what.as_bytes())
}

/// What the window tells a screen reader, `what` among it.
fn tells(app: &mut App, what: &str) -> bool {
    let tree = app.ui.a11y_tree();
    let tr = app.ui.translator();
    let mut names = tree.iter().filter_map(|n| n.name.as_ref());
    names.any(|n| n.resolve(tr).contains(what))
}

/// Page 2 cannot be shown; the pages beside it can, and a note from before is saved.
fn only_the_second_page_is_lost(test: &str, document: &[u8]) {
    let (mut app, file) = window(test, document);
    assert!(note(&mut app, "before"));
    app.goto(1).unwrap();
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.page_failed(1)));
    app.draw().unwrap();
    assert!(tells(&mut app, "This page cannot be shown"));
    app.goto(2).unwrap();
    let third = pump_until(&mut app, LIMIT, |a| a.doc.stale_image(2).is_some());
    assert!(third && app.doc.state == DocState::Open);
    let image = app.doc.stale_image(2).unwrap();
    assert_eq!(image.rgba[..3], [204, 0, 0], "it is drawn");
    // nobody asks for the lost page again: there is nothing left to wait for
    app.goto(1).unwrap();
    assert!(pump_until(&mut app, SHORT / 2, |a| !a.busy()));
    assert!(app.unsaved() && note(&mut app, "after"));
    ctrl(&mut app, 's');
    assert!(!app.unsaved());
    let saved = std::fs::read(file).unwrap();
    assert!(has(&saved, "(before)") && has(&saved, "(after)"));
}

#[test]
fn a_page_that_takes_all_memory_costs_only_itself() {
    only_the_second_page_is_lost("apart-greedy", &greedy());
}

#[test]
fn a_page_that_never_ends_costs_only_itself() {
    only_the_second_page_is_lost("apart-endless", &endless());
}

#[test]
fn whoever_goes_on_does_not_wait_for_a_page_that_never_ends() {
    let document = endless();
    let (mut app, _) = window("apart-on", &document);
    app.goto(1).unwrap();
    // long enough for the library to be at it
    let end = Instant::now() + Duration::from_secs(1);
    pump_until(&mut app, LIMIT, |_| Instant::now() > end);
    app.goto(2).unwrap();
    let there = |a: &App| a.doc.stale_image(2).is_some() || a.doc.page_failed(1);
    assert!(pump_until(&mut app, LIMIT, there));
    assert!(!app.doc.page_failed(1), "page 3 had to wait for page 2");
    // and with the window the library goes, whatever it is at
    app.goto(1).unwrap();
    pump_until(&mut app, Duration::from_secs(1), |_| false);
    assert_eq!(helpers(document.len()), 1);
    drop(app);
    let end = Instant::now() + SHORT / 2;
    while helpers(document.len()) > 0 {
        assert!(Instant::now() < end, "a library outlives its window");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A change after which the library is asked once more with `word` in the document.
fn a_change_goes_wrong(test: &str, word: &str) {
    let (mut app, file) = window(test, &three("/Contents 6 0 R", &[]));
    assert!(note(&mut app, word));
    assert!(!note(&mut app, "abc"), "{word}");
    assert_eq!(app.edit_status(), Some("pdf.edit.error.unreadable"));
    // the note from before is there, the pages are shown, and it can be saved
    assert!(app.unsaved() && has(&app.edited().unwrap(), word));
    app.goto(2).unwrap();
    assert!(pump_until(&mut app, LIMIT, |a| a
        .doc
        .stale_image(2)
        .is_some()));
    ctrl(&mut app, 's');
    assert!(!app.unsaved() && has(&std::fs::read(file).unwrap(), word));
}

#[test]
fn a_change_that_ends_the_library_costs_only_that_change() {
    a_change_goes_wrong("apart-ends", "library-ends");
}

#[test]
fn a_change_that_never_ends_is_given_up() {
    a_change_goes_wrong("apart-waits", "library-waits");
}

/// A library that writes on and on gets the memory it was given before it started, and no more.
#[test]
fn a_change_that_writes_without_end_does_not_fill_the_memory() {
    a_change_goes_wrong("apart-fills", "library-fills");
    let size = std::fs::read_to_string(library().join("size")).unwrap();
    let size: u64 = size.trim().parse().unwrap();
    assert!((64 << 20..65 << 20).contains(&size), "{size}");
}

/// What comes over is what the library says here.
#[test]
fn nothing_is_lost_on_the_way() {
    library();
    let bytes = std::fs::read(fixture("mixed.pdf")).unwrap();
    let here = PdfDoc::open(bytes.clone()).unwrap();
    let never = || false;
    let kept = Arc::new(Kept::whole(&[&bytes]));
    let mut there = Pdf::open(kept, "", &never).unwrap();
    assert_eq!(helpers(bytes.len()), 1);
    let sizes: Vec<_> = (0..here.pages()).map(|i| here.page_size(i)).collect();
    assert_eq!(there.sizes, sizes);
    let told = |what: &dyn std::fmt::Debug| format!("{what:?}");
    assert_eq!(told(&there.info), told(&here.info()));
    assert_eq!(told(&there.outline(&never)), told(&here.outline()));
    assert_eq!(told(&there.marks(&never)), told(&Some(here.marks())));
    for page in 0..here.pages() {
        let words = PageText::new(&here.page_lines(page));
        assert!(!words.is_empty() && there.words(page, &never) == words);
        assert_eq!(there.text(page), here.page_text(page));
        let drawn = there.draw((page, 0.7), 1e6, &never).unwrap();
        let wanted = here.render_limited(page, 0.7, 1e6);
        let pixels = |p: PageImage| (p.w, p.h, p.rgba);
        assert!(wanted.is_some() && drawn.map(pixels) == wanted.map(pixels));
        for color in [true, false] {
            let wanted = here.render_print(page, 50, color);
            assert!(wanted.is_some() && there.print(page, 50, color) == wanted);
        }
    }
    // a page there is none of
    assert!(there.draw((99, 1.0), 1e6, &never).unwrap().is_none());
    assert!(there.words(99, &never).is_empty());
    assert!(there.print(99, 50, true).is_none());
}

/// A page the library ends at is not printed, the next one is.
#[test]
fn what_cannot_be_drawn_is_not_printed() {
    library();
    let kept = Arc::new(Kept::whole(&[&greedy()]));
    let mut pdf = Pdf::open(kept, "", &|| false).unwrap();
    assert!(pdf.print(1, 75, false).is_none());
    assert!(pdf.print(2, 75, false).is_some());
}

/// Looking for words in all documents: one that ends the library is left out, the others are found.
#[test]
fn a_document_nothing_reads_does_not_end_the_search_for_words() {
    library();
    let areas = areas("apart-words", &["plain3.pdf"]);
    let (data, documents) = (areas.join("data"), areas.join("documents"));
    std::fs::create_dir_all(&data).unwrap();
    let bad = "Secret page: nothing-reads-this";
    std::fs::write(documents.join("bad.txt"), bad).unwrap();
    std::fs::write(documents.join("good.txt"), "Another secret page").unwrap();
    let told = ultar_pdf::library::find("secret page", &areas, &data, LIMIT).unwrap();
    assert!(told.text.contains("good.txt") && told.text.contains("plain3.pdf"));
    assert!(!told.text.contains("bad.txt"), "{}", told.text);
}
