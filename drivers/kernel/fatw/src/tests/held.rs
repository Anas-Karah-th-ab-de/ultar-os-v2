//! Files that are read while they are replaced or removed (`reading.rs`).

use super::*;

/// Everything free is written with `with`, in files of 1 MiB; how many there were.
fn fill(v: &mut Any, d: &mut Img, with: u8) -> usize {
    let piece = vec![with; 1 << 20];
    let mut n = 0;
    while both!(v, v => v.write_file(d, &format!("fueller{n}"), &piece, NOW)).is_ok() {
        n += 1;
    }
    n
}

/// Who reads a file reads what it was, also when it was replaced or removed and the volume is written
/// full since; its room is free when the reader is done.
#[test]
fn a_reader_keeps_the_file_it_opened() {
    for kind in ["fat32", "fat16", "exfat"] {
        for removed in [false, true] {
            let p = volume(&format!("held-{kind}-{removed}"), kind, 64);
            let mut d = Img::open(&p);
            let (mut v, _) = on_again(kind, &mut d);
            let film = big(9_000_123, 3);
            v.write(&mut d, "davor", &big(300_000, 1));
            v.write(&mut d, "film.bin", &film);
            let r = both!(&mut v, v => v.read_open(&mut d, "film.bin")).unwrap();
            if removed {
                both!(&mut v, v => v.remove(&mut d, "film.bin")).unwrap();
            } else {
                v.write(&mut d, "film.bin", b"neu");
            }
            assert!(fill(&mut v, &mut d, 0xEE) > 20, "{kind}");
            let mut back = vec![0u8; film.len() + 10];
            let n = both!(&v, v => v.read_held(&mut d, &r, 0, &mut back)).unwrap();
            assert!(n == film.len() && back[..n] == film, "{kind} {removed}");
            drop(r);
            for n in 0..8 {
                let name = format!("danach{n}");
                let done = both!(&mut v, v => v.write_file(&mut d, &name, &vec![7; 1 << 20], NOW));
                assert_eq!(done, Ok(()), "{kind}: the room of the file");
            }
            clean(&p, kind);
        }
    }
}

/// The same for a file opened to grow: it is removed, its room is not given to others while it is read
/// and written, and what is written then hits nobody.
#[test]
fn a_file_removed_while_it_grows_hits_nobody() {
    for kind in ["fat32", "exfat"] {
        let p = volume(&format!("held-grow-{kind}"), kind, 64);
        let mut d = Img::open(&p);
        let (mut v, _) = on_again(kind, &mut d);
        let film = big(5_000_123, 3);
        v.write(&mut d, "film.bin", &film);
        let (id, _) = both!(&mut v, v => v.grow_open(&mut d, "film.bin")).unwrap();
        both!(&mut v, v => v.grow_add(&mut d, id, &big(2_000_000, 4))).unwrap();
        both!(&mut v, v => v.remove(&mut d, "film.bin")).unwrap();
        let n = fill(&mut v, &mut d, 0xEE);
        let mut back = vec![0u8; film.len()];
        both!(&v, v => v.grow_read(&mut d, id, 0, &mut back)).unwrap();
        assert!(back == film, "{kind}");
        assert!(both!(&mut v, v => v.grow_over(&mut d, id, 0, &[1; 9000])).is_err());
        both!(&mut v, v => v.grow_drop(&mut d, id)).unwrap();
        let full = vec![0xEE; 1 << 20];
        assert!((0..n).all(|k| v.read(&mut d, &format!("fueller{k}")) == full));
        clean(&p, kind);
    }
}
