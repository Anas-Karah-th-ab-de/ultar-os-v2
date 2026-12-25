//! Target `subpictures`: subtitles that are pictures (`platform/ultar-subpictures`): display sets
//! of a Blu-ray (bare as in a Matroska block and with "PG" in front as in a `.sup` file), lines of
//! a DVD, the packets of its `.sub` file and the text of its `.idx`. Whoever made the film chose
//! them. The first byte says which; the fuzzer reaches each with bytes of its own.

use ultar_subpictures::{idx, packet, pgs, vobsub, Drawn, MAX_PIXELS, MAX_SIDE};

/// What was drawn keeps to the limits, and every pixel is there.
fn sane(drawn: Option<Drawn>) {
    let Some(drawn) = drawn else { return };
    let (w, h) = drawn.canvas;
    assert!(w > 0 && h > 0 && w.max(h) <= MAX_SIDE && !drawn.patches.is_empty());
    let mut all = 0;
    for p in &drawn.patches {
        let pixels = p.width as usize * p.height as usize;
        assert!(pixels > 0 && p.bgra.len() == pixels * 4);
        all += pixels;
    }
    assert!(all <= MAX_PIXELS);
}

/// Up to four display sets of one epoch, each behind its length.
fn epoch(mut data: &[u8], headed: bool) {
    let mut epoch = pgs::Epoch::default();
    for _ in 0..4 {
        let Some((long, rest)) = data.split_first_chunk::<2>() else {
            break;
        };
        let long = usize::from(u16::from_be_bytes(*long)).min(rest.len());
        let (set, rest) = rest.split_at(long);
        let _ = pgs::composition(set, headed);
        epoch.take(pgs::Pieces { data: set, headed });
        sane(epoch.draw());
        data = rest;
    }
}

/// One input through the reader it names.
pub fn run(data: &[u8]) {
    let Some((kind, data)) = data.split_first() else {
        return;
    };
    match kind % 5 {
        0 => epoch(data, false),
        1 => epoch(data, true),
        2 => {
            let (from, to) = vobsub::times(data);
            assert!(from.as_secs() < 800 && to.is_none_or(|to| to.as_secs() < 800));
            sane(vobsub::draw(data, &vobsub::Head::default()));
        }
        3 => {
            // packet after packet: each step goes on
            let mut at = 0;
            while let Some(p) = data.get(at..).and_then(packet::read) {
                assert!(p.long > 0 && p.data.0 <= p.data.1);
                at += p.long as usize;
            }
        }
        _ => {
            let text = String::from_utf8_lossy(data);
            let head = vobsub::Head::read(&text);
            assert!(head.canvas.0.max(head.canvas.1) <= MAX_SIDE);
            let languages = idx::languages(&text);
            assert!(languages.len() <= idx::MAX_LANGUAGES);
            assert!(languages.iter().all(|l| l.number < 32));
        }
    }
}

/// One small line of each kind.
pub fn seeds() -> Vec<Vec<u8>> {
    use ultar_subpictures::fixtures::{bare, blu_ray, dvd, idx, sub, sup, Spots};
    let spots = Spots::framed(20, 6);
    let set = blu_ray((720, 480), Some((&spots, (10, 20))));
    let clear = blu_ray((720, 480), None);
    let sets = |kind: u8, sets: [Vec<u8>; 2]| {
        let mut seed = vec![kind];
        for set in sets {
            seed.extend((set.len() as u16).to_be_bytes());
            seed.extend(set);
        }
        seed
    };
    let line = dvd(&spots, (10, 20), Some(88));
    let (packets, places) = sub(&[(0, 1000, line.clone())]);
    let index = idx((720, 480), &[("de", 0, &[(1000, places[0])])]);
    vec![
        sets(0, [bare(&set), bare(&clear)]),
        sets(1, [sup(&[(90, set)]), sup(&[(180, clear)])]),
        [vec![2], line].concat(),
        [vec![3], packets].concat(),
        [vec![4], index.into_bytes()].concat(),
    ]
}
