//! What becomes of the person's choice: the job, and what is drawn for it.

use super::*;

fn paper(password: Option<&str>) -> Paper {
    Paper {
        pages: Some(10),
        current: Some(4),
        password: password.map(str::to_owned),
        ..Paper::made("Letter", Arc::new(|| Ok(Vec::new())))
    }
}

fn printer(formats: &[Format]) -> Printer {
    Printer {
        id: 7,
        formats: formats.to_vec(),
        color: true,
        duplex: true,
        short_edge: true,
        ..Printer::default()
    }
}

const BOTH: &[Format] = &[Format::Pdf, Format::PwgRaster];

fn typed(text: &str) -> Choice {
    Choice {
        which: Which::Typed,
        typed: text.into(),
        ..Choice::default()
    }
}

#[test]
fn the_whole_document_goes_as_the_file_it_is() {
    let choice = Choice {
        copies: 3,
        ..Choice::default()
    };
    let (job, drawing) = ticket(&paper(None), 10, &printer(BOTH), &choice).expect("a job");
    assert_eq!(drawing, None);
    assert_eq!(
        (job.printer, job.document.as_str(), job.format),
        (7, "Letter", Format::Pdf)
    );
    assert_eq!((job.pages, job.copies, job.color), (10, 3, true));
    assert!(!job.duplex && !job.short_edge && job.ranges.is_empty());
}

#[test]
fn a_part_goes_as_the_file_only_when_the_printer_takes_parts() {
    let choice = typed("9, 2-4");
    let parts = vec![(2, 4), (9, 9)];
    let takes = Printer {
        page_ranges: true,
        ..printer(BOTH)
    };
    let (job, drawing) = ticket(&paper(None), 10, &takes, &choice).expect("a job");
    assert_eq!((job.format, job.pages, drawing), (Format::Pdf, 4, None));
    assert_eq!(job.ranges, parts);
    // otherwise the pages are drawn, and only the chosen ones: no ranges for the printer
    let (job, drawing) = ticket(&paper(None), 10, &printer(BOTH), &choice).expect("a job");
    assert_eq!((job.format, job.pages), (Format::PwgRaster, 4));
    assert!(job.ranges.is_empty());
    assert_eq!(drawing.expect("drawn").parts, parts);
    // a printer that takes neither parts nor pictures prints the whole document or nothing
    let whole = printer(&[Format::Pdf]);
    assert_eq!(ticket(&paper(None), 10, &whole, &choice), None);
    assert!(ticket(&paper(None), 10, &whole, &typed("1-10")).is_some());
}

#[test]
fn this_page_is_the_one_the_window_shows() {
    let choice = Choice {
        which: Which::This,
        ..Choice::default()
    };
    let (job, drawing) = ticket(&paper(None), 10, &printer(BOTH), &choice).expect("a job");
    assert_eq!(
        (job.pages, drawing.expect("drawn").parts),
        (1, vec![(4, 4)])
    );
    // the only page is the whole document
    let (job, drawing) = ticket(&paper(None), 1, &printer(BOTH), &choice).expect("a job");
    assert_eq!((job.pages, job.format, drawing), (1, Format::Pdf, None));
}

#[test]
fn pages_that_are_not_there_print_nothing() {
    for wrong in ["", "11", "4-2", "x"] {
        let none = ticket(&paper(None), 10, &printer(BOTH), &typed(wrong));
        assert_eq!(none, None, "{wrong}");
    }
}

#[test]
fn a_locked_document_leaves_as_pictures_of_its_pages() {
    let choice = Choice::default();
    let locked = paper(Some("secret"));
    let (job, drawing) = ticket(&locked, 10, &printer(BOTH), &choice).expect("a job");
    assert_eq!(job.format, Format::PwgRaster);
    assert_eq!(drawing.expect("drawn").parts, []);
}

#[test]
fn sides_and_colour_are_what_the_printer_can() {
    let choice = |sides| Choice {
        sides,
        gray: sides == Sides::LongEdge,
        ..Choice::default()
    };
    let got = |p: &Printer, sides| {
        let (job, _) = ticket(&paper(None), 10, p, &choice(sides)).expect("a job");
        (job.duplex, job.short_edge, job.color)
    };
    let all = printer(BOTH);
    assert_eq!(got(&all, Sides::LongEdge), (true, false, false));
    assert_eq!(got(&all, Sides::ShortEdge), (true, true, true));
    let book_only = Printer {
        short_edge: false,
        ..printer(BOTH)
    };
    assert_eq!(got(&book_only, Sides::ShortEdge), (false, false, true));
    let plain = Printer {
        duplex: false,
        short_edge: false,
        color: false,
        ..printer(&[Format::PwgRaster])
    };
    assert_eq!(got(&plain, Sides::LongEdge), (false, false, false));
    let (_, drawing) = ticket(&paper(None), 10, &all, &choice(Sides::ShortEdge)).expect("job");
    assert_eq!(drawing, None);
    let raster = printer(&[Format::PwgRaster]);
    let (_, drawing) = ticket(&paper(None), 10, &raster, &choice(Sides::ShortEdge)).expect("job");
    let drawing = drawing.expect("drawn");
    assert_eq!((drawing.sides, drawing.color), (Sides::ShortEdge, true));
}
