//! Lists as large as this app opens: what is saved of them, and the copy after a crash, can be
//! opened here again, in the memory the app has. In the test build a part of the list stands for
//! all of it; `cargo test --release -p ultar-sheet --test large -- --nocapture` takes the whole
//! one – four million cells – and says how long it took and how much memory.

mod common;

use common::*;
use std::fmt::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_office::docx::read_zip_entry;
use ultar_office::sheet::Sheet;
use ultar_office::sheet_refs::{MAX_COLS, MAX_ROWS};
use ultar_office::xlsx::{MAX_CELLS, MAX_PART_BYTES};
use ultar_sheet::app::{Out, SheetApp};
use ultar_sheet::ask::Ask;
use ultar_sheet::book::Book;
use ultar_sheet::file::{self, DocError};
use ultar_sheet::recover::Recovery;
use ultar_ui::snapshot::render;
use ultar_ui::tokens::ThemeKind;

/// Rows of the list, with four texts each.
const ROWS: u32 = if cfg!(debug_assertions) {
    25_000
} else {
    1_000_000
};

/// Customers with their streets, towns and addresses in the last rows of a sheet, where the names
/// of the cells are longest: every second text is there once, the others again and again.
fn list() -> String {
    let mut text = "\n".repeat((MAX_ROWS - ROWS) as usize);
    for n in 0..ROWS {
        let (street, town) = (n % 5000, n % 300);
        writeln!(text, "Kunde {n},Weg {street},Ort {town},{n}@x.example").unwrap();
    }
    text
}

/// The memory the app's cell has (`ultar-app.toml`), in MB.
fn frame() -> u64 {
    let manifest = include_str!("../ultar-app.toml").lines();
    let mut values = manifest.filter_map(|l| l.strip_prefix("memory_mb"));
    let value = values.next().unwrap().trim_start_matches([' ', '=']);
    value.trim().parse().unwrap()
}

/// What the kernel says about the memory of this process in the line `name`, in MB.
fn memory(name: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find_map(|l| l.strip_prefix(name))?;
    let kib = line.trim().trim_end_matches(" kB");
    Some(kib.parse::<u64>().unwrap() / 1024)
}

/// The most that was seen by [`watch`].
static SEEN: AtomicU64 = AtomicU64::new(0);

/// The Ultar kernel says only how much memory a process has now: it is asked again and again.
fn watch() {
    if memory("VmHWM:").is_none() {
        println!("(looked at every 10 ms: this kernel says no highest value)");
        std::thread::spawn(|| loop {
            SEEN.fetch_max(memory("VmRSS:").unwrap(), Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(10));
        });
    }
}

/// The most memory this process had so far, in MB.
fn peak() -> u64 {
    memory("VmHWM:").unwrap_or_else(|| SEEN.load(Ordering::Relaxed))
}

/// Begins something a thread of its own goes on with, as the window does, and waits until it no
/// longer `runs`. The window waited for less than one part in `parts` of all the time.
fn beside<S>(what: &str, s: &mut S, parts: u32, begin: fn(&mut S), runs: fn(&mut S) -> bool) {
    let start = Instant::now();
    begin(s);
    let held = start.elapsed();
    while runs(s) {
        std::thread::sleep(Duration::from_millis(1));
    }
    let took = start.elapsed();
    println!(
        "{what} in {took:.1?}, the window waited {held:.1?}, {} MB so far",
        peak()
    );
    assert!(held * parts < took, "{what}: {held:?} of {took:?}");
}

#[test]
fn the_largest_list_comes_back_after_a_crash() {
    watch();
    let d = dirs("large");
    let text = list();
    let start = Instant::now();
    let opened = file::read_bytes(Path::new("a.csv"), text.as_bytes()).unwrap();
    println!("opened {} MB in {:.1?}", text.len() >> 20, start.elapsed());
    drop(text);
    let cells = opened.book.sheets[0].cells.len();
    assert_eq!(cells, 4 * ROWS as usize);
    let mut book = Book::of(opened.book, None, opened.format);
    book.set(MAX_ROWS - 1, 0, "changed");
    let before = book.wb.sheets[0].cells.clone();
    let mut s = (Recovery::new(&d.recover, None), book);
    let begin = |(recovery, book): &mut (Recovery, Book)| {
        assert!(recovery.save(book).unwrap());
        book.set(MAX_ROWS - 1, 1, "entered meanwhile");
    };
    beside("copy written", &mut s, 20, begin, |s| s.0.writing());
    // (up to here the test does what the app does; its window needs some of the frame, too)
    assert!(peak() < frame() * 3 / 4, "{} MB", peak());
    // the window ends without a word
    let (mut recovery, book) = s;
    recovery.leave();
    let found = recovery.find().unwrap();
    let start = Instant::now();
    let back = Recovery::load(&found).unwrap();
    println!(
        "read again in {:.1?}, {} MB at most",
        start.elapsed(),
        peak()
    );
    // (not compared with `assert_eq!`: it would print millions of cells)
    assert!(back.sheets[0].cells == before);
    drop((back, before));
    saved_beside_the_window(&d, book);
    let file = std::fs::read(&found.file).unwrap();
    println!("{cells} cells are {} MB as .xlsx", file.len() >> 20);
    // no part grows beyond what is read, with as many cells as are opened
    for name in ["xl/worksheets/sheet1.xml", "xl/sharedStrings.xml"] {
        let part = read_zip_entry(&file, name).unwrap().len() as u64;
        let whole = part * MAX_CELLS as u64 / cells as u64;
        assert!(whole <= MAX_PART_BYTES, "{name}: {} MB", whole >> 20);
    }
}

/// The same list, saved with Ctrl+S.
fn saved_beside_the_window(d: &Dirs, book: Book) {
    let mut a = app(d, Lang::De, ThemeKind::Dark, WIDE);
    a.core.book = book;
    let path = d.areas.join("documents/list.xlsx");
    a.core.book.set_path(path.clone());
    let runs = |a: &mut SheetApp| {
        a.poll_save().unwrap();
        a.saving()
    };
    beside("saved", &mut a, 5, |a| ctrl(a, 's'), runs);
    assert!(!a.core.book.dirty() && path.exists());
}

/// The window with the list `text`, opened from `path`.
fn opened(d: &Dirs, path: &Path, text: &str, lang: Lang) -> SheetApp {
    std::fs::write(path, text).unwrap();
    let mut a = app(d, lang, ThemeKind::Dark, COMPACT);
    a.loaded(path.to_owned(), file::open(path)).unwrap();
    a
}

/// A list longer than a sheet: the window says that it does not show all of it, and saving it as
/// the text it was keeps every row.
#[test]
fn a_list_longer_than_a_sheet_says_so_when_it_opens() {
    let d = dirs("beyond");
    let path = d.areas.join("documents/long.csv");
    let long = format!("a\n{}last,1\n", "\n".repeat(MAX_ROWS as usize));
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        let mut a = opened(&d, &path, &long, lang);
        assert_eq!(a.question(), Some(&Ask::Beyond));
        shot(&mut a, &format!("beyond-{}", lang.code()));
        let (_, seen) = ultar_ui::audit::record(|| render(&mut a.ui).unwrap());
        let cut: Vec<_> = seen.texts.iter().filter(|t| t.truncated).collect();
        assert!(cut.is_empty(), "{lang:?}: {cut:?}");
        if lang == Lang::De {
            let said = seen.texts.iter().any(|t| t.text.contains("1.048.578"));
            assert!(said, "{:?}", seen.texts);
        }
        // its only button, and Escape, close it
        let [ok, cancel, _, _] = a.dialog_nodes();
        assert!(cancel.is_none());
        if lang == Lang::Ar {
            escape(&mut a);
        } else {
            click(&mut a, ok.unwrap());
        }
        assert_eq!(a.question(), None);
    }
    let mut a = opened(&d, &path, &long, Lang::De);
    let [ok, ..] = a.dialog_nodes();
    click(&mut a, ok.unwrap());
    put(&mut a, 0, 0, "b");
    ctrl(&mut a, 's');
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with("b,\n") && saved.ends_with("last,1\n"));
    assert_eq!(saved.lines().count(), MAX_ROWS as usize + 2);
    // one that fits says nothing
    let a = opened(&d, &path, "a,b\n1,2\n", Lang::De);
    assert_eq!(a.question(), None);
}

/// One cell in the last corner: everything selected is 17 thousand million cells. Copying and
/// filling say that this is too much, and nothing is cleared that was not copied.
#[test]
fn everything_at_once_can_be_too_much() {
    let d = dirs("corner");
    let mut a = app(&d, Lang::De, ThemeKind::Dark, WIDE);
    put(&mut a, 0, 0, "first");
    a.core.book.set(MAX_ROWS - 1, MAX_COLS - 1, "corner");
    let _ = outs(&mut a);
    ctrl(&mut a, 'a');
    for c in ['c', 'x', 'd'] {
        a.core.message = None;
        ctrl(&mut a, c);
        let said = a.core.message.as_ref().and_then(|m| m.key_name());
        assert_eq!(said, Some("sheet.too_many"), "Ctrl+{c}");
        assert!(!outs(&mut a).iter().any(|o| matches!(o, Out::Copy(_))));
        assert_eq!(a.core.book.sheet().cells.len(), 2);
    }
    // and as text there would be nothing but separators
    let path = d.areas.join("documents/corner.csv");
    let refused = file::save(&path, &a.core.book.wb, file::Format::csv(','), 0);
    assert_eq!(refused.unwrap_err(), DocError::TooBig);
    assert!(!path.exists());
}

/// A change of the whole workbook – rows put in, a sort, a new sheet – keeps a copy of it for
/// undo: of a large one only as many as the memory has room for, of a small one a hundred.
#[test]
fn undo_of_a_large_list_ends_before_the_memory_does() {
    for (cells, kept) in [(1_000_000, 4), (1000, 100)] {
        let mut book = Book::new();
        let sheet = &mut book.wb.sheets[0];
        (0..cells).for_each(|r| sheet.set(r / 10, r % 10, "x"));
        for _ in 0..(kept + 2).min(101) {
            book.structural(|wb, _| wb.sheets.push(Sheet::new("new")));
        }
        let mut steps = 0;
        while book.undo() {
            steps += 1;
        }
        assert_eq!(steps, kept, "{cells} cells");
    }
}
