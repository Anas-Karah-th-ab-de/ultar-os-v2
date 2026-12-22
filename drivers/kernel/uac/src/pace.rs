//! How many frames each isochronous packet carries (Audio 1.0 §3.7.2.2: the average over
//! time is the sample rate; a packet carries the whole frames that fit its service interval).

/// Microseconds of a service interval: full speed counts `2^(bInterval-1)` frames of 1 ms,
/// high speed and faster count microframes of 125 µs.
pub fn interval_us(b_interval: u8, high_speed: bool) -> u32 {
    let n = u32::from(b_interval.clamp(1, 16)) - 1;
    let unit = if high_speed { 125 } else { 1000 };
    unit << n.min(10)
}

/// Deals frames to packets so that the rate is exact over time (44.1 kHz at 1 ms: nine
/// packets of 44 frames, then one of 45).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pacer {
    rate: u32,
    interval_us: u32,
    /// Frames owed, in millionths.
    owed: u64,
}

impl Pacer {
    /// For a stream of `rate` frames a second in packets every `interval_us`.
    pub fn new(rate: u32, interval_us: u32) -> Self {
        Self {
            rate,
            interval_us: interval_us.max(1),
            owed: 0,
        }
    }

    /// Frames of the next packet.
    pub fn frames(&mut self) -> usize {
        self.owed += u64::from(self.rate) * u64::from(self.interval_us);
        let frames = self.owed / 1_000_000;
        self.owed -= frames * 1_000_000;
        frames as usize
    }

    /// Follows the rate an asynchronous card asks for on its feedback endpoint (frames a
    /// second, [`feedback_rate`]); a value more than 1/64 away from `nominal` is not believed
    /// (the pace stays).
    pub fn follow(&mut self, nominal: u32, asked: u32) {
        let off = nominal.abs_diff(asked);
        if asked != 0 && off <= nominal / 64 {
            self.rate = asked;
        }
    }

    /// The rate the packets are dealt at (frames a second).
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Most frames a packet ever carries.
    pub fn largest(&self) -> usize {
        (u64::from(self.rate) * u64::from(self.interval_us)).div_ceil(1_000_000) as usize
    }
}

/// The rate a feedback packet names, in frames a second (Audio 2.0 §5.12.4.2, Audio 1.0
/// §5.12.4.2): full speed sends 3 bytes in 10.14 format (frames per 1 ms frame), high speed
/// 4 bytes in 16.16 format (frames per 125 µs microframe). `None` for a packet too short.
pub fn feedback_rate(packet: &[u8], high_speed: bool) -> Option<u32> {
    let per_second = if high_speed {
        let v = u64::from(u32::from_le_bytes(packet.get(..4)?.try_into().ok()?));
        v * 8000 / 65536
    } else {
        let b = packet.get(..3)?;
        let v = u64::from(u32::from_le_bytes([b[0], b[1], b[2], 0]) & 0x00ff_ffff);
        v * 1000 / 16384
    };
    u32::try_from(per_second).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn feedback_values_become_rates_and_bad_ones_are_not_followed() {
        // 44.1 frames per ms in 10.14 (full speed): 44.1 * 16384 = 722534.4
        assert_eq!(feedback_rate(&[0x66, 0x06, 0x0b], false), Some(44_099));
        // 48.0 frames per ms at full speed, 6.0 per microframe at high speed
        assert_eq!(
            feedback_rate(&(48u32 << 14).to_le_bytes()[..3], false),
            Some(48_000)
        );
        assert_eq!(
            feedback_rate(&(6u32 << 16).to_le_bytes(), true),
            Some(48_000)
        );
        assert_eq!(feedback_rate(&[1, 2], false), None);
        assert_eq!(feedback_rate(&[1, 2, 3], true), None);
        let mut p = Pacer::new(48_000, 1000);
        p.follow(48_000, 48_010);
        assert_eq!(p.rate(), 48_010);
        p.follow(48_000, 52_000);
        assert_eq!(p.rate(), 48_010, "more than 1/64 off: not believed");
        p.follow(48_000, 0);
        assert_eq!(p.rate(), 48_010);
        let total: usize = (0..1000).map(|_| p.frames()).sum();
        assert_eq!(total, 48_010, "the packets follow the card");
    }

    use super::*;

    #[test]
    fn packets_add_up_to_the_rate() {
        for (rate, us) in [
            (48_000, 1000),
            (44_100, 1000),
            (16_000, 1000),
            (32_000, 125),
            (44_100, 125),
            (11_025, 4000),
        ] {
            let mut p = Pacer::new(rate, us);
            let packets = 1_000_000 / us as usize;
            let total: usize = (0..packets * 3).map(|_| p.frames()).sum();
            assert_eq!(total, rate as usize * 3, "{rate} Hz every {us} µs");
            let mut q = Pacer::new(rate, us);
            assert!((0..packets).all(|_| q.frames() <= q.largest()));
        }
        let mut p = Pacer::new(44_100, 1000);
        let ten: Vec<usize> = (0..10).map(|_| p.frames()).collect();
        assert_eq!(ten.iter().filter(|n| **n == 45).count(), 1);
        assert_eq!(ten.iter().filter(|n| **n == 44).count(), 9);
        assert_eq!(Pacer::new(48_000, 1000).largest(), 48);
    }

    #[test]
    fn intervals_follow_the_speed() {
        assert_eq!(interval_us(1, false), 1000);
        assert_eq!(interval_us(4, true), 1000);
        assert_eq!(interval_us(1, true), 125);
        assert_eq!(interval_us(0, false), 1000);
        assert_eq!(interval_us(255, true), 125 << 10);
    }
}
