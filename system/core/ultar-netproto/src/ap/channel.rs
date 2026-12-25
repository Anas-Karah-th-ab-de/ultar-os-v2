//! Which channel a hotspot begins on: at 2.4 GHz one of the three that do not overlap, the one with
//! the least around it.

/// An access point nearby: its channel, its signal (dBm).
pub type Near = (u8, i8);

/// The channels of 2.4 GHz that do not overlap.
const APART: [u8; 3] = [1, 6, 11];

/// How much `n` disturbs a network on channel `c`: the nearer and the louder, the more.
fn disturbs(c: u8, n: &Near) -> u32 {
    let far = c.abs_diff(n.0);
    // (20 MHz lie four channels to either side)
    let share = 5u32.saturating_sub(u32::from(far));
    let loud = (i32::from(n.1) + 100).clamp(1, 80) as u32;
    share * loud
}

/// The quietest of `may` (the channels this country allows an access point on) at 2.4 GHz; those
/// that do not overlap come first. `None`: none is allowed.
pub fn quietest(may: &[u8], near: &[Near]) -> Option<u8> {
    let low = || may.iter().copied().filter(|c| (1..=13).contains(c));
    let apart: Vec<u8> = low().filter(|c| APART.contains(c)).collect();
    let all: Vec<u8> = if apart.is_empty() {
        low().collect()
    } else {
        apart
    };
    let noise = |c: &u8| {
        near.iter()
            .filter(|n| n.0 <= 14)
            .map(|n| disturbs(*c, n))
            .sum::<u32>()
    };
    all.into_iter().min_by_key(|c| (noise(c), *c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channel_with_the_least_around_it() {
        let all: Vec<u8> = (1..=13).chain([36, 40]).collect();
        assert_eq!(quietest(&all, &[]), Some(1));
        assert_eq!(
            quietest(&all, &[(1, -40)]),
            Some(6),
            "the first of two quiet ones"
        );
        assert_eq!(quietest(&all, &[(1, -40), (6, -80), (11, -60)]), Some(6));
        // one between two of them disturbs both; one at 5 GHz none
        assert_eq!(quietest(&all, &[(3, -50), (36, -30)]), Some(11));
        // many quiet ones are as bad as a loud one
        let mut many: Vec<Near> = vec![(1, -40), (6, -55)];
        many.extend([(11, -90); 9]);
        assert_eq!(quietest(&all, &many), Some(6));
        assert_eq!(quietest(&[4, 5], &[(4, -40)]), Some(5));
        assert_eq!((quietest(&[], &[]), quietest(&[36], &[])), (None, None));
    }
}
