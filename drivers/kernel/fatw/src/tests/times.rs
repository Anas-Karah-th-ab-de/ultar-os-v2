//! The times of files and folders: set, kept by a move, noted with new content, there after the
//! next mount – and as `mdir` (mtools) and the entry's own bytes have them.

use super::*;

const DAY: i64 = 86_400;
const SECOND: i64 = 1_000_000_000;
/// 2011-03-04 05:06:07.89.
const THEN: i64 = 1_299_215_167 * SECOND + 890_000_000;
const LATER: u64 = NOW + 90_061;

/// The times of `path` as a new mount finds them.
fn found(kind: &str, p: &Path, folder: &str, name: &str) -> (i64, i64) {
    let mut d = Img::open(p);
    let items = match kind {
        "exfat" => ExFat::open(&mut d).unwrap().list(&mut d, folder).unwrap(),
        _ => Fat::open(&mut d).unwrap().list(&mut d, folder).unwrap(),
    };
    let item = items.into_iter().find(|i| i.name == name).expect(name);
    (item.times.accessed, item.times.modified)
}

impl Any {
    fn set(&mut self, d: &mut Img, path: &str, times: [Option<i64>; 2]) -> Result<(), Error> {
        both!(self, v => v.set_times(d, path, times[0], times[1]))
    }
}

#[test]
fn a_file_keeps_the_times_it_was_given() {
    for kind in ["fat32", "fat16", "exfat"] {
        let p = volume(&format!("times-{kind}"), kind, 64);
        let (made, given) = match kind {
            // FAT: the last change to 2 s, the last access to the day
            "fat32" | "fat16" => (NOW as i64 / 2 * 2, 1_299_215_166 * SECOND),
            _ => (NOW as i64, THEN),
        };
        let day = |t: i64| t / DAY * DAY;
        let access = |t: i64| if kind == "exfat" { t / 2 * 2 } else { day(t) };
        let mut d = Img::open(&p);
        let (mut any, _) = on_again(kind, &mut d);
        let name = "Ein langer Name.txt";
        any.write(&mut d, name, b"one");
        both!(&mut any, v => v.mkdir(&mut d, "Ordner", NOW)).unwrap();
        let fresh = (access(NOW as i64) * SECOND, made * SECOND);
        assert_eq!(found(kind, &p, "", name), fresh, "{kind}: made now");
        assert_eq!(found(kind, &p, "", "Ordner"), fresh, "{kind}: a folder");
        // the one that is given changes, the other stays
        any.set(&mut d, name, [None, Some(THEN)]).unwrap();
        assert_eq!(found(kind, &p, "", name), (fresh.0, given), "{kind}");
        any.set(&mut d, name, [Some(THEN), None]).unwrap();
        any.set(&mut d, "ordner", [Some(THEN); 2]).unwrap();
        let missing = any.set(&mut d, "fehlt", [Some(THEN); 2]);
        assert_eq!(missing, Err(Error::NotFound));
        let both = (access(1_299_215_167) * SECOND, given);
        assert_eq!(found(kind, &p, "", name), both, "{kind}: last access");
        assert_eq!(found(kind, &p, "", "Ordner"), both, "{kind}: a folder");
        // moved: the same file
        both!(&mut any, v => v.rename(&mut d, name, "Ordner/kurz")).unwrap();
        assert_eq!(found(kind, &p, "Ordner", "kurz"), both, "{kind}: moved");
        // new content: a new time, and only that one
        both!(&mut any, v => v.write_file(&mut d, "Ordner/kurz", b"two", LATER)).unwrap();
        let written = found(kind, &p, "Ordner", "kurz");
        let step = if kind == "exfat" { 1 } else { 2 };
        let now = LATER as i64 / step * step * SECOND;
        assert_eq!(written, (both.0, now), "{kind}: written");
        drop(d);
        clean(&p, kind);
    }
}

#[test]
fn mtools_reads_the_date_that_was_set() {
    let p = volume("times-mdir", "fat32", 64);
    let mut d = Img::open(&p);
    let (mut f, _) = Fat::mount(&mut d).unwrap();
    f.write_file(&mut d, "BILD.JPG", b"x", NOW).unwrap();
    f.set_times(&mut d, "BILD.JPG", None, Some(THEN)).unwrap();
    drop(d);
    let (ok, text) = run(Command::new("mdir").arg("-i").arg(&p).arg("::"));
    let date = ["2011-03-04", "5:06"].iter().all(|t| text.contains(t));
    assert!(ok && date, "{text}");
}

#[test]
fn exfat_says_that_its_times_are_in_utc() {
    let p = volume("times-utc", "exfat", 64);
    let mut d = Img::open(&p);
    let (mut x, _) = ExFat::mount(&mut d).unwrap();
    x.write_file(&mut d, "a", b"x", NOW).unwrap();
    x.set_times(&mut d, "a", None, Some(THEN)).unwrap();
    let (_, l, e) = x.entry(&mut d, "a").unwrap();
    let raw = &l.raw[e.unwrap().slot * 32..][..32];
    // 10 ms after the 2 s of made, changed; the offsets of made, changed, read
    assert_eq!(raw[20..25], [0, 189, 0x80, 0x80, 0x80]);
}
