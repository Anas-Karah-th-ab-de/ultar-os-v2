//! Files for apps in cells without a bus (OFFEN-PLAN 9.6d): the files channel of the cell against
//! the real hand-over code and the choice of the Files window. The app gets what a native app
//! gets – the one chosen file, open – and nothing else.

mod handover_world;

use handover_world::*;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use ultar_bus::cellfiles::{Answer, Ask, Channel};
use ultar_launcher::cellfiles::answer_cell;

const APP: &str = "app.foreign.deb-mousepad";

/// The bridge's end of a cell whose questions the world's launcher answers.
fn cell(w: &World, caller: &'static str) -> Channel {
    let (launcher, bridge) = UnixStream::pair().unwrap();
    let (handover, started) = (Arc::clone(&w.handover), Arc::clone(&w.started));
    std::thread::spawn(move || {
        let pick = |purpose, name: String, asker| {
            handover.pick_from_cell(caller, (purpose, &name), asker, &|uri, _| {
                started.lock().unwrap().push(uri.to_owned());
                true
            });
        };
        answer_cell(launcher, caller, &handover, &pick, &|| {});
    });
    bridge.set_read_timeout(Some(WAIT)).unwrap();
    Channel::new(bridge)
}

fn answered(cell: &mut Channel, id: u32) -> (Answer, Option<File>) {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some((got, answer, fd)) = cell.next_answer().unwrap() {
            assert_eq!(got, id);
            return (answer, fd.map(File::from));
        }
        assert!(Instant::now() < deadline, "no answer to {id}");
    }
}

/// The ticket of the `n`th picker that was started.
fn ticket(w: &World, n: usize) -> (String, String) {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(uri) = w.started.lock().unwrap().get(n).cloned() {
            let (_, request) = split_request(&uri);
            return (uri.clone(), request.unwrap().1.to_owned());
        }
        assert!(Instant::now() < deadline, "no picker");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn pick(
    w: &World,
    cell: &mut Channel,
    n: usize,
    purpose: Purpose,
    name: &str,
    chosen: &Path,
) -> (Answer, Option<File>) {
    let id = 100 + n as u32;
    let name = name.to_owned();
    cell.ask(&Ask::Pick { id, purpose, name }, None).unwrap();
    let (_, ticket) = ticket(w, n);
    w.files.publish(&World::chose(&ticket, chosen)).unwrap();
    answered(cell, id)
}

fn save(cell: &mut Channel, file: &File, text: &[u8], keep: bool) -> (Answer, Option<File>) {
    cell.ask(&Ask::Begin { id: 1 }, Some(file.as_fd())).unwrap();
    let (Answer::Copy { ticket }, Some(mut copy)) = answered(cell, 1) else {
        return (Answer::Refused, None);
    };
    copy.write_all(text).unwrap();
    let id = 2;
    cell.ask(&Ask::End { id, ticket, keep }, None).unwrap();
    (answered(cell, 2).0, Some(copy))
}

#[test]
fn an_app_without_a_bus_opens_and_saves_the_chosen_file_and_no_other() {
    let w = world("cell", PASS);
    let chosen = w.write("documents/Brief.txt", b"dear reader");
    let other = w.write("documents/other.txt", b"not chosen");
    let mut cell = cell(&w, APP);
    let (answer, file) = pick(&w, &mut cell, 0, Purpose::Edit, "", &chosen);
    let name = "Brief.txt".to_owned();
    assert_eq!(answer, Answer::Chosen { name });
    let mut file = file.unwrap();
    assert_eq!(read(&mut file).unwrap(), b"dear reader");
    // given up: the file stays; whole: it is replaced, and the next save goes on from the copy
    assert_eq!(
        save(&mut cell, &file, b"half", false).0,
        Answer::Saved(false)
    );
    assert_eq!(std::fs::read(&chosen).unwrap(), b"dear reader");
    let (answer, copy) = save(&mut cell, &file, b"second", true);
    assert_eq!(answer, Answer::Saved(true));
    let copy = copy.unwrap();
    assert_eq!(
        save(&mut cell, &copy, b"third", true).0,
        Answer::Saved(true)
    );
    assert_eq!(std::fs::read(&chosen).unwrap(), b"third");
    // a descriptor of a file nobody chose for this app gives nothing
    let foreign = File::open(&other).unwrap();
    assert_eq!(save(&mut cell, &foreign, b"x", true).0, Answer::Refused);
    // nor does the chosen one help another app
    let mut second = self::cell(&w, "app.foreign.deb-other");
    let shown = File::open(&chosen).unwrap();
    assert_eq!(save(&mut second, &shown, b"x", true).0, Answer::Refused);
    // a save of the first app cannot be ended by the second
    cell.ask(&Ask::Begin { id: 1 }, Some(shown.as_fd()))
        .unwrap();
    let (Answer::Copy { ticket }, _) = answered(&mut cell, 1) else {
        panic!("no copy");
    };
    let end = |id, keep| Ask::End { id, ticket, keep };
    second.ask(&end(5, true), None).unwrap();
    assert_eq!(answered(&mut second, 5).0, Answer::Refused);
    cell.ask(&end(6, false), None).unwrap();
    assert_eq!(answered(&mut cell, 6).0, Answer::Saved(false));
    assert_eq!(std::fs::read(&chosen).unwrap(), b"third");
    assert_eq!(std::fs::read(&other).unwrap(), b"not chosen");
}

#[test]
fn the_launcher_knows_which_app_saves_right_now() {
    let w = world("cell-saving", PASS);
    let chosen = w.write("documents/Brief.txt", b"dear reader");
    let mut cell = cell(&w, APP);
    let file = pick(&w, &mut cell, 0, Purpose::Edit, "", &chosen).1;
    let now = Instant::now;
    assert!(w.handover.saving(now()).is_empty());
    cell.ask(&Ask::Begin { id: 1 }, Some(file.unwrap().as_fd()))
        .unwrap();
    let (Answer::Copy { ticket }, Some(_copy)) = answered(&mut cell, 1) else {
        panic!("no copy");
    };
    assert_eq!(w.handover.saving(now() + WAIT), [APP]);
    let (id, keep) = (2, true);
    cell.ask(&Ask::End { id, ticket, keep }, None).unwrap();
    assert_eq!(answered(&mut cell, 2).0, Answer::Saved(true));
    // the next file may follow at once
    assert_eq!(w.handover.saving(now()), [APP]);
    assert!(w.handover.saving(now() + WAIT).is_empty());
}

#[test]
fn save_as_suggests_the_name_and_makes_the_file_the_person_named() {
    let w = world("cell-save", PASS);
    let new = w.areas.join("documents/Rechnung 7.txt");
    let mut cell = cell(&w, APP);
    let (answer, file) = pick(&w, &mut cell, 0, Purpose::Save, "Rechnung 7.txt", &new);
    let name = "Rechnung 7.txt".to_owned();
    assert_eq!(answer, Answer::Chosen { name });
    let uri = ticket(&w, 0).0;
    assert!(
        uri.starts_with("files://documents/Rechnung%207.txt?pick=save"),
        "{uri}"
    );
    let file = file.unwrap();
    assert_eq!(
        save(&mut cell, &file, b"7 EUR", true).0,
        Answer::Saved(true)
    );
    assert_eq!(std::fs::read(&new).unwrap(), b"7 EUR");
    // outside the areas, a link: refused as for every app
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"secret").unwrap();
    assert_eq!(
        pick(&w, &mut cell, 1, Purpose::Edit, "", &secret).0,
        Answer::Refused
    );
    // cancelled
    let (id, purpose, name) = (9, Purpose::Edit, String::new());
    cell.ask(&Ask::Pick { id, purpose, name }, None).unwrap();
    let ticket = ticket(&w, 2).1;
    let (choice, replace) = (None, false);
    let cancelled = Picked {
        ticket,
        choice,
        replace,
    };
    w.files.publish(&cancelled).unwrap();
    assert_eq!(answered(&mut cell, 9).0, Answer::Cancelled);
}

#[test]
fn several_chosen_files_come_one_after_the_other_and_only_a_cell_may_ask_for_them() {
    let w = world("cell-several", PASS);
    let paths: Vec<PathBuf> = (0..3)
        .map(|n| w.write(&format!("documents/{n}.txt"), n.to_string().as_bytes()))
        .collect();
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"secret").unwrap();
    let mut cell = cell(&w, APP);
    let (id, purpose, name) = (4, Purpose::Several, String::new());
    cell.ask(&Ask::Pick { id, purpose, name }, None).unwrap();
    let (uri, ticket) = ticket(&w, 0);
    assert!(uri.contains("?pick=several&"), "{uri}");
    // what cannot be handed over is left out, the others arrive
    for path in [&paths[0], &secret, &paths[1], &paths[2]] {
        w.files.publish(&World::chose(&ticket, path)).unwrap();
    }
    let mut files = Vec::new();
    for n in 0..3 {
        let (answer, file) = answered(&mut cell, 4);
        let name = format!("{n}.txt");
        assert_eq!(answer, Answer::Chosen { name });
        files.push(file.unwrap());
    }
    // each is a file of its own: read and saved like a single one
    for (n, (path, file)) in paths.iter().zip(&mut files).enumerate() {
        assert_eq!(read(file).unwrap(), n.to_string().as_bytes());
        assert_eq!(save(&mut cell, file, b"new", true).0, Answer::Saved(true));
        assert_eq!(std::fs::read(path).unwrap(), b"new");
    }
    let end = || Picked {
        ticket: ticket.clone(),
        choice: None,
        replace: false,
    };
    w.files.publish(&end()).unwrap();
    assert_eq!(answered(&mut cell, 4).0, Answer::Cancelled);
    // after the end the ticket is worth nothing
    w.files.publish(&World::chose(&ticket, &paths[0])).unwrap();
    w.files.publish(&end()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    cell.stream().set_nonblocking(true).unwrap();
    assert!(cell.next_answer().unwrap().is_none());
}

#[test]
fn a_choice_for_a_cell_that_is_gone_makes_no_file() {
    let w = world("cell-gone", PASS);
    let new = w.areas.join("documents/late.txt");
    let cell = cell(&w, APP);
    let (id, purpose, name) = (1, Purpose::Save, "late.txt".to_owned());
    cell.ask(&Ask::Pick { id, purpose, name }, None).unwrap();
    let ticket = ticket(&w, 0).1;
    drop(cell);
    std::thread::sleep(Duration::from_millis(300));
    w.files.publish(&World::chose(&ticket, &new)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!new.exists());
}
