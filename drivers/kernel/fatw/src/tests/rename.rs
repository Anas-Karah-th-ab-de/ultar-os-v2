//! A file gets another name: by its entry alone, whatever happens meanwhile.

use super::*;

/// Files the stop test moves, out of one folder into another that has to grow for them.
const MOVED: usize = 8;

fn old_name(i: usize) -> String {
    format!("Ordner/datei mit langem namen {i}.txt")
}

fn new_name(i: usize) -> String {
    format!("Archiv/dieselbe datei mit einem anderen noch laengeren namen {i}.txt")
}

fn content(i: usize) -> Vec<u8> {
    big(700 * i + 1, i as u8)
}

fn moves(kind: &str, d: &mut Img) -> Result<(), Error> {
    let (mut v, _) = on_again(kind, d);
    (0..MOVED).try_for_each(|i| both!(&mut v, v => v.rename(d, &old_name(i), &new_name(i))))
}

/// A hard stop after every sector that is written: at the next mount every file is whole, at its
/// old or its new name and never at both.
#[test]
fn a_hard_stop_leaves_every_renamed_file_at_one_name() {
    for kind in ["fat32", "fat16", "exfat"] {
        let mib = if kind == "fat32" { 32 } else { 16 };
        let base = volume(&format!("rename-base-{kind}"), kind, mib);
        {
            let mut d = Img::open(&base);
            let (mut v, _) = on_again(kind, &mut d);
            for folder in ["Ordner", "Archiv"] {
                both!(&mut v, v => v.mkdir(&mut d, folder, NOW)).unwrap();
            }
            for i in 0..MOVED {
                v.write(&mut d, &old_name(i), &content(i));
            }
        }
        let p = tmp(&format!("rename-stop-{kind}"));
        std::fs::copy(&base, &p).unwrap();
        let mut probe = Img::stopping(&p, u64::MAX);
        moves(kind, &mut probe).unwrap();
        clean(&p, kind);
        let (mut twins, total) = (0, u64::MAX - probe.budget.unwrap());
        for after in 0..total {
            std::fs::copy(&base, &p).unwrap();
            assert!(moves(kind, &mut Img::stopping(&p, after)).is_err());
            twins += usize::from(!fsck_ok(&p, kind));
            let mut d = Img::open(&p);
            let (v, _) = on_again(kind, &mut d);
            for i in 0..MOVED {
                let read = |name: &str, d: &mut Img| both!(&v, v => v.read_file(d, name));
                let found = [old_name(i), new_name(i)].map(|n| read(&n, &mut d));
                let whole = found.iter().filter(|f| f.as_deref() == Ok(&content(i)));
                let gone = found.iter().filter(|f| **f == Err(Error::NotFound));
                let counts = (whole.count(), gone.count());
                assert_eq!(counts, (1, 1), "{kind}: file {i} after {after} sectors");
            }
            clean(&p, kind);
        }
        assert!(twins >= MOVED, "{kind}: {twins} stops between two names");
    }
}

/// A file that grows goes on under its new name, and in a folder that has another one.
#[test]
fn a_file_renamed_while_it_grows_goes_on() {
    for kind in ["fat32", "exfat"] {
        let p = volume(&format!("rename-grow-{kind}"), kind, 64);
        let mut d = Img::open(&p);
        let (mut v, _) = on_again(kind, &mut d);
        both!(&mut v, v => v.mkdir(&mut d, "Ordner", NOW)).unwrap();
        let mut film = big(5_000_123, 3);
        v.write(&mut d, "Ordner/film.bin", &film);
        let (id, _) = both!(&mut v, v => v.grow_open(&mut d, "/ORDNER/Film.bin")).unwrap();
        let steps = [
            ("Ordner/film.bin", "Ordner/Der Film.bin"),
            ("Ordner", "Umbenannt"),
            ("Umbenannt/Der Film.bin", "film.bin"),
        ];
        for (n, (from, to)) in steps.iter().enumerate() {
            let more = big(900_000, n as u8);
            both!(&mut v, v => v.grow_add(&mut d, id, &more)).unwrap();
            film.extend(more);
            both!(&mut v, v => v.rename(&mut d, from, to)).unwrap();
        }
        both!(&mut v, v => v.grow_over(&mut d, id, 0, b"anfang")).unwrap();
        film[..6].copy_from_slice(b"anfang");
        both!(&mut v, v => v.grow_end(&mut d, id, "film.bin", NOW)).unwrap();
        assert!(v.read(&mut d, "film.bin") == film, "{kind}");
        clean(&p, kind);

        // given up after it was renamed: it keeps what it had, and nothing of the rest
        let (id, _) = both!(&mut v, v => v.grow_open(&mut d, "film.bin")).unwrap();
        both!(&mut v, v => v.grow_add(&mut d, id, &big(900_000, 9))).unwrap();
        both!(&mut v, v => v.rename(&mut d, "film.bin", "alt.bin")).unwrap();
        both!(&mut v, v => v.grow_drop(&mut d, id)).unwrap();
        assert!(v.read(&mut d, "alt.bin") == film, "{kind}");
        clean(&p, kind);
    }
}
