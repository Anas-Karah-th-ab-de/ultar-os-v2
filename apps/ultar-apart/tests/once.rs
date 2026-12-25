//! One helper for each file: file and answer lie in shared memory, and whatever a file does to
//! its helper costs that file only. (That the next one is ready: `tests/ready.rs`.)
#![allow(clippy::unwrap_used)]

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_apart::{Helper, Lost, Reader, Readers, Room, Rooms};

const LONG: Duration = Duration::from_secs(60);
const MOST: usize = 64;
const ROOMS: Rooms = Rooms {
    question: 9 << 20,
    answer: 8 << 20,
};

fn readers() -> Readers {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_ultar-apart-probe"));
    Readers::new(program, "--once", ROOMS)
}

/// A helper that has the file `file`.
fn with(readers: &Readers, file: &[u8]) -> Reader {
    let mut reader = readers.next().unwrap();
    reader.write_all(file).unwrap();
    reader
}

fn gone(id: u32) -> bool {
    !Path::new(&format!("/proc/{id}")).exists()
}

#[test]
fn a_file_goes_over_and_its_answer_comes_back_whole() {
    let readers = readers();
    let mut file = vec![b'b'];
    file.extend((0..8_000_000u32).map(|i| (i % 251) as u8));
    let mut before = 0;
    for _ in 0..3 {
        let reader = with(&readers, &file);
        let id = reader.id();
        assert!(id != before && !gone(id), "a helper of its own");
        let (said, room) = reader.ask(MOST, LONG, &|| false).unwrap();
        assert!(gone(id), "it has done its work");
        assert_eq!(said, 8_000_000u64.to_le_bytes());
        let kept = room.keep(8_000_000).unwrap();
        assert!(kept.iter().eq(file[1..].iter().rev()));
        before = id;
    }
    // nothing at all is a file too
    let (said, _) = with(&readers, b"b").ask(MOST, LONG, &|| false).unwrap();
    assert_eq!(said, 0u64.to_le_bytes());
}

#[test]
fn what_a_file_does_to_its_helper_costs_that_file_only() {
    let readers = readers();
    let never = || false;
    // it breaks off in the middle, takes all the memory it can get, or never ends
    let ask = |file: &[u8], time| {
        let reader = with(&readers, file);
        let id = reader.id();
        let answer = reader.ask(MOST, time, &never).map(|a| a.0);
        assert!(gone(id));
        answer
    };
    assert_eq!(ask(b"xhalf an answer", LONG), Err(Lost::Broken));
    assert_eq!(ask(b"o", LONG), Err(Lost::Broken));
    assert_eq!(ask(b"?", Duration::from_millis(300)), Err(Lost::Slow));
    // more than there is room for is not written
    assert_eq!(ask(b"m", LONG), Ok((8u64 << 20).to_le_bytes().to_vec()));
    assert_eq!(ask(b"b", LONG), Ok(0u64.to_le_bytes().to_vec()));
    let mut large = readers.next().unwrap();
    assert!(large.write_all(&vec![b'b'; (9 << 20) + 1]).is_err());
}

/// Should the memory for the answer ever be one that grows, the helper makes it no longer: it ends
/// where it was full. (Here that is a plain file.)
#[test]
fn a_helper_makes_nothing_longer_than_it_was() {
    const LONG_IS: u64 = 1 << 20;
    let place = std::env::temp_dir().join(format!("ultar-apart-long-{}", std::process::id()));
    let out = File::create(&place).unwrap();
    out.set_len(LONG_IS).unwrap();
    let question = Room::new(1).unwrap();
    question.file().write_all(b"m").unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_ultar-apart-probe"));
    let mut helper =
        Helper::sharing(program, "--once", Some(question.file()), Some(&out)).unwrap();
    let answer = helper.ask(&1u64.to_le_bytes(), MOST, LONG, &|| false);
    let size = out.metadata().unwrap().len();
    std::fs::remove_file(&place).unwrap();
    assert_eq!((answer, size), (Err(Lost::Broken), LONG_IS + 1));
}

#[test]
fn without_a_second_process_every_file_says_so() {
    let readers = Readers::new(PathBuf::from("/nowhere/ultar-none"), "--once", ROOMS);
    for _ in 0..3 {
        assert_eq!(readers.next().err(), Some(Lost::Start));
    }
}
