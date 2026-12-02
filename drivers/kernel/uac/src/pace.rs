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

    /// Most frames a packet ever carries.
    pub fn largest(&self) -> usize {
        (u64::from(self.rate) * u64::from(self.interval_us)).div_ceil(1_000_000) as usize
    }
}

#[cfg(test)]
mod tests {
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
