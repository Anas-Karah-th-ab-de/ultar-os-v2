//! The packets of a `.sub` file: a DVD's stream (MPEG program stream) with nothing but subtitles in
//! it. A line is spread over several packets, those of other languages may stand between them.

use crate::be16;
use std::time::Duration;

/// Most bytes needed to read a packet's head.
pub const HEAD: usize = 6 + 3 + 255 + 1;
/// The numbers of the subtitle languages in the packets, `index` 0 first.
pub const FIRST: u8 = 0x20;

/// One packet, its places counted from its own beginning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    /// Whose it is (0–31), when it is a subtitle's.
    pub number: Option<u8>,
    /// The time of the line that begins with it.
    pub time: Option<Duration>,
    /// Where its data lies.
    pub data: (u64, u64),
    /// Where the next packet begins (never 0).
    pub long: u64,
}

/// A time in steps of 1/90 000 s.
pub fn at_90k(ticks: u64) -> Duration {
    Duration::from_micros(ticks.saturating_mul(100) / 9)
}

/// A time of 33 bits, spread over five bytes.
fn time(b: &[u8]) -> u64 {
    let part = |at: usize, mask: u8| u64::from(b[at] & mask);
    (part(0, 0x0E) << 29)
        | (part(1, 0xFF) << 22)
        | (part(2, 0xFE) << 14)
        | (part(3, 0xFF) << 7)
        | (part(4, 0xFE) >> 1)
}

/// The packet `head` begins with ([`HEAD`] bytes, fewer at the end of the file); `None`: there is
/// none.
pub fn read(head: &[u8]) -> Option<Packet> {
    let [0, 0, 1, kind] = *head.first_chunk::<4>()? else {
        return None;
    };
    let other = |long| Packet {
        number: None,
        time: None,
        data: (0, 0),
        long,
    };
    if kind == 0xBA {
        // the head of a pack: 14 bytes and what fills it up
        return Some(other(14 + u64::from(head.get(13)? & 7)));
    }
    let long = 6 + u64::from(be16(head, 4)?);
    if kind != 0xBD {
        return (kind > 0xB9).then(|| other(long));
    }
    let more = usize::from(*head.get(8)?);
    let from = 9 + more;
    if from as u64 >= long {
        return Some(other(long));
    }
    let number = head.get(from)?.checked_sub(FIRST).filter(|n| *n < 32);
    let timed = head[7] & 0x80 != 0 && more >= 5;
    Some(Packet {
        number,
        time: timed.then(|| at_90k(time(&head[9..14]))),
        data: (from as u64 + 1, long),
        long,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{dvd, sub, Spots};

    #[test]
    fn packets_say_whose_they_are_and_when() {
        let line = dvd(&Spots::framed(9, 5), (1, 2), None);
        // (so late that its time does not fit into 31 bits)
        let (file, _) = sub(&[(7, 40_000_000, line.clone())]);
        let pack = read(&file).unwrap();
        assert_eq!((pack.long, pack.number), (14, None));
        let packet = read(&file[14..]).unwrap();
        assert_eq!(packet.number, Some(7));
        assert_eq!(packet.time, Some(Duration::from_secs(40_000)));
        let (from, to) = (packet.data.0 as usize, packet.data.1 as usize);
        assert_eq!(file[14 + from..14 + to], line);
        let fill = read(&file[14 + packet.long as usize..]).unwrap();
        assert_eq!((fill.number, 14 + packet.long + fill.long), (None, 2048));
        // what is no packet, and every cut
        assert_eq!(read(b"no packet at all"), None);
        let end = [0, 0, 1, 0xB9, 0, 0, 0];
        assert_eq!(read(&end), None, "the end of the stream");
        for cut in 0..14 + 9 {
            let _ = read(&file[14..14 + cut]);
        }
    }
}
