//! Where a sound card is, as a program is told (`PCM_POSITION`): a place never goes back.

/// The place to tell: `now` is where the card is by its driver's last report and the time since, `told` what was told last. The clock
/// between two reports runs a little ahead of a card whose own clock is slower, or whose packets come in steps; then what was told
/// holds until the card is there. Further back than `play` it is a card that started anew: its new place counts.
pub fn told(now: u64, told: u64, play: u64) -> u64 {
    if now < told && told - now <= play {
        told
    } else {
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_a_little_behind_the_clock_does_not_take_a_place_back() {
        // a card of 47 900 frames a second behind a clock of 48 000, every 10 ms a report, every other one 3 ms late, a look every
        // millisecond
        let (mut last, mut card, mut behind) = (0, 0, 0);
        for ms in 10..5000u64 {
            if ms % 10 == 0 {
                card = (ms - ms / 10 % 2 * 3) * 47_900 / 1000;
            }
            let clock = card + ms % 10 * 48;
            behind += u64::from(clock < last);
            let now = told(clock, last, 4_800);
            assert!(now >= last && now <= ms * 48, "{ms}: {last} -> {now}");
            last = now;
        }
        assert!(behind > 200, "the clock alone went back {behind} times");
    }

    #[test]
    fn a_card_that_starts_anew_is_believed() {
        assert_eq!(told(0, 96_000, 4_800), 0);
        assert_eq!(told(91_200, 96_000, 4_800), 96_000);
        assert_eq!(told(91_199, 96_000, 4_800), 91_199);
        assert_eq!(told(96_001, 96_000, 4_800), 96_001);
    }
}
