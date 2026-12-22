//! The audio streaming interfaces of a configuration descriptor (Audio 1.0 §4.5) and the choice
//! of one alternate setting per direction.

use alloc::vec::Vec;

/// Interface class "audio".
pub const CLASS_AUDIO: u8 = 1;
/// Subclass "audio streaming".
pub const SUB_STREAMING: u8 = 2;
/// Protocol of Audio Class 1.0 interfaces (2.0 says 0x20).
const PROTOCOL_V1: u8 = 0;
const DT_INTERFACE: u8 = 4;
const DT_ENDPOINT: u8 = 5;
const DT_CS_INTERFACE: u8 = 0x24;
const DT_CS_ENDPOINT: u8 = 0x25;
const AS_GENERAL: u8 = 1;
const FORMAT_TYPE: u8 = 2;
const FORMAT_PCM: u16 = 1;
/// Most rates of one alternate setting looked at (a hostile descriptor cannot make the list grow).
const MAX_RATES: usize = 16;
/// Most alternate settings kept.
const MAX_ALTS: usize = 32;

/// One alternate setting of a streaming interface that carries PCM (16 bit; Audio 2.0 also 24
/// and 32 bit in subslots of 3 or 4 bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alt {
    /// Interface number.
    pub iface: u8,
    /// Alternate setting.
    pub alt: u8,
    /// Endpoint address (bit 7: towards the host = recording).
    pub ep: u8,
    /// `wMaxPacketSize` (with the high-speed multiplier bits).
    pub mps: u16,
    /// `bInterval` of the endpoint.
    pub interval: u8,
    /// Channels (1 or 2).
    pub channels: u8,
    /// The rates it offers (discrete), or `[low, high]` with `continuous`.
    pub rates: Vec<u32>,
    /// `rates` is a range.
    pub continuous: bool,
    /// The endpoint has a sampling frequency control (the rate must be set). Class 2.0: the
    /// clock is programmable.
    pub rate_control: bool,
    /// Class 2.0: the clock the setting runs on (the rate is set there, not at the endpoint);
    /// `None`: class 1.0.
    pub clock: Option<crate::v2::Clock>,
    /// Bytes of one sample on the wire (`bSubslotSize`: 2, 3 or 4).
    pub subslot: u8,
    /// Class 2.0, asynchronous output: its feedback endpoint (address, `wMaxPacketSize`,
    /// `bInterval`) that says how fast the card wants the frames.
    pub feedback: Option<(u8, u16, u8)>,
}

impl Alt {
    /// Whether this setting records (the endpoint sends to the host).
    pub fn records(&self) -> bool {
        self.ep & 0x80 != 0
    }

    /// Whether the card can run this setting at `rate`.
    pub fn offers(&self, rate: u32) -> bool {
        match (self.continuous, self.rates.as_slice()) {
            (true, [low, high]) => (*low..=*high).contains(&rate),
            _ => self.rates.contains(&rate),
        }
    }

    /// The rate to run it at: the system's if offered, else the highest below it, else the lowest.
    pub fn best_rate(&self) -> Option<u32> {
        let want = crate::SYSTEM_RATE;
        if self.offers(want) {
            return Some(want);
        }
        if self.continuous {
            let (low, high) = (*self.rates.first()?, *self.rates.get(1)?);
            return Some(if high < want { high } else { low });
        }
        let below = self.rates.iter().copied().filter(|r| *r < want).max();
        below.or_else(|| self.rates.iter().copied().min())
    }

    /// Bytes of one frame on the wire.
    pub fn frame(&self) -> usize {
        usize::from(self.channels) * usize::from(self.subslot.clamp(2, 4))
    }
}

/// What one direction of a card runs with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The alternate setting.
    pub alt: Alt,
    /// The rate.
    pub rate: u32,
}

/// The streams of a sound card.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Layout {
    /// Playing (host to card), if the card has an output.
    pub play: Option<Choice>,
    /// Recording (card to host), if it has an input.
    pub record: Option<Choice>,
}

/// What is known about the alternate setting being read.
#[derive(Default)]
struct Reading {
    iface: u8,
    alt: u8,
    streaming: bool,
    pcm: bool,
    channels: u8,
    bits_ok: bool,
    rates: Vec<u32>,
    continuous: bool,
    ep: Option<(u8, u16, u8)>,
    rate_control: bool,
}

impl Reading {
    fn finish(&mut self, out: &mut Vec<Alt>) {
        let usable = self.streaming && self.pcm && self.bits_ok && (1..=2).contains(&self.channels);
        if let (true, Some((ep, mps, interval)), false, true) =
            (usable, self.ep, self.rates.is_empty(), out.len() < MAX_ALTS)
        {
            out.push(Alt {
                iface: self.iface,
                alt: self.alt,
                ep,
                mps,
                interval,
                channels: self.channels,
                rates: core::mem::take(&mut self.rates),
                continuous: self.continuous,
                rate_control: self.rate_control,
                clock: None,
                subslot: 2,
                feedback: None,
            });
        }
        *self = Reading::default();
    }

    fn format(&mut self, d: &[u8]) {
        // bFormatType 1, channels, subframe size, bit resolution, bSamFreqType, rates (3 bytes each)
        if d.len() < 8 || d[3] != 1 {
            return;
        }
        self.channels = d[4];
        self.bits_ok = d[5] == 2 && d[6] == 16;
        let count = usize::from(d[7]);
        let rate = |at: usize| {
            d.get(at..at + 3)
                .map(|r| u32::from_le_bytes([r[0], r[1], r[2], 0]))
        };
        if count == 0 {
            if let (Some(low), Some(high)) = (rate(8), rate(11)) {
                self.rates = alloc::vec![low, high];
                self.continuous = low <= high;
            }
        } else {
            self.rates = (0..count.min(MAX_RATES))
                .filter_map(|i| rate(8 + i * 3))
                .collect();
        }
    }
}

/// Every usable alternate setting of the configuration descriptor `cd` (Audio 1.0 only; 2.0:
/// [`crate::v2::alts_with`]).
pub fn alts(cd: &[u8]) -> Vec<Alt> {
    let mut out = Vec::new();
    let mut cur = Reading::default();
    let mut at = 0;
    while at + 2 <= cd.len() {
        let len = usize::from(cd[at]);
        if len < 2 || at + len > cd.len() {
            break;
        }
        let d = &cd[at..at + len];
        match d[1] {
            DT_INTERFACE if len >= 9 => {
                cur.finish(&mut out);
                cur.iface = d[2];
                cur.alt = d[3];
                cur.streaming = d[5] == CLASS_AUDIO && d[6] == SUB_STREAMING && d[7] == PROTOCOL_V1;
            }
            DT_CS_INTERFACE if cur.streaming && len >= 3 => match d[2] {
                AS_GENERAL if len >= 7 => cur.pcm = u16::from_le_bytes([d[5], d[6]]) == FORMAT_PCM,
                FORMAT_TYPE => cur.format(d),
                _ => {}
            },
            // isochronous data endpoint (not a feedback endpoint: usage bits 5:4 are 0)
            DT_ENDPOINT if cur.streaming && len >= 7 && d[3] & 0x33 == 1 && cur.ep.is_none() => {
                cur.ep = Some((d[2], u16::from_le_bytes([d[4], d[5]]), d[6]));
            }
            DT_CS_ENDPOINT if cur.streaming && len >= 4 => cur.rate_control = d[3] & 1 != 0,
            _ => {}
        }
        at += len;
    }
    cur.finish(&mut out);
    out
}

/// How good a setting is: the system's rate first, then stereo, then 16 bit (the system's own
/// resolution, the least to move), then the higher rate.
fn score(alt: &Alt) -> (bool, u8, bool, u32) {
    let rate = alt.best_rate().unwrap_or(0);
    (
        rate == crate::SYSTEM_RATE,
        alt.channels,
        alt.subslot == 2,
        rate,
    )
}

fn choose(alts: &[Alt], records: bool) -> Option<Choice> {
    let best = alts
        .iter()
        .filter(|a| a.records() == records)
        .max_by_key(|a| score(a))?;
    Some(Choice {
        alt: best.clone(),
        rate: best.best_rate()?,
    })
}

/// The streams the driver runs for the card with configuration descriptor `cd`; `None`: no
/// usable audio streaming interface. Class 1.0 only: [`layout_with`] also takes 2.0 cards.
pub fn layout(cd: &[u8]) -> Option<Layout> {
    pick(alts(cd))
}

/// Like [`layout`], for cards of both classes: `ask` sends the RANGE request of a 2.0 clock
/// ([`crate::v2::range_request`]) and returns the answer (`None`: no answer).
pub fn layout_with(
    cd: &[u8],
    ask: impl FnMut(&crate::v2::Clock) -> Option<Vec<u8>>,
) -> Option<Layout> {
    pick(crate::v2::alts_with(cd, ask))
}

fn pick(all: Vec<Alt>) -> Option<Layout> {
    let layout = Layout {
        play: choose(&all, false),
        record: choose(&all, true),
    };
    (layout.play.is_some() || layout.record.is_some()).then_some(layout)
}

/// The three bytes of a "set sampling frequency" request (Audio 1.0 §5.2.3.2.3.1).
pub fn rate_bytes(rate: u32) -> [u8; 3] {
    let b = rate.to_le_bytes();
    [b[0], b[1], b[2]]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn iface(n: u8, alt: u8, eps: u8) -> Vec<u8> {
        vec![
            9,
            DT_INTERFACE,
            n,
            alt,
            eps,
            CLASS_AUDIO,
            SUB_STREAMING,
            0,
            0,
        ]
    }

    fn general(format: u16) -> Vec<u8> {
        let f = format.to_le_bytes();
        vec![7, DT_CS_INTERFACE, AS_GENERAL, 1, 1, f[0], f[1]]
    }

    fn format(channels: u8, bits: u8, rates: &[u32]) -> Vec<u8> {
        let mut d = vec![
            0,
            DT_CS_INTERFACE,
            FORMAT_TYPE,
            1,
            channels,
            bits / 8,
            bits,
            rates.len() as u8,
        ];
        for r in rates {
            d.extend_from_slice(&rate_bytes(*r));
        }
        d[0] = d.len() as u8;
        d
    }

    fn endpoint(addr: u8, attrs: u8, mps: u16, control: bool) -> Vec<u8> {
        let m = mps.to_le_bytes();
        let mut d = vec![9, DT_ENDPOINT, addr, attrs, m[0], m[1], 1, 0, 0];
        d.extend_from_slice(&[7, DT_CS_ENDPOINT, 1, u8::from(control), 0, 0, 0]);
        d
    }

    /// One alternate setting as a card describes it.
    pub(crate) fn setting(
        n: u8,
        alt: u8,
        ep: u8,
        channels: u8,
        bits: u8,
        rates: &[u32],
    ) -> Vec<u8> {
        let mut d = iface(n, alt, 1);
        d.extend(general(FORMAT_PCM));
        d.extend(format(channels, bits, rates));
        d.extend(endpoint(ep, 0x09, 192, true));
        d
    }

    /// A headset: stereo output at 44.1 and 48 kHz, mono microphone at 16 and 48 kHz.
    pub(crate) fn headset() -> Vec<u8> {
        let mut cd = vec![9, 2, 0, 0, 3, 1, 0, 0x80, 50];
        // the control interface is not ours
        cd.extend_from_slice(&[9, DT_INTERFACE, 0, 0, 0, CLASS_AUDIO, 1, 0, 0]);
        cd.extend(iface(1, 0, 0));
        cd.extend(setting(1, 1, 0x01, 2, 16, &[44_100, 48_000]));
        cd.extend(iface(2, 0, 0));
        cd.extend(setting(2, 1, 0x82, 1, 16, &[16_000, 48_000]));
        cd
    }

    #[test]
    fn a_headset_plays_stereo_and_records_mono_at_the_system_rate() {
        let l = layout(&headset()).unwrap();
        let (play, record) = (l.play.unwrap(), l.record.unwrap());
        assert_eq!(
            (
                play.alt.iface,
                play.alt.alt,
                play.alt.ep,
                play.alt.channels,
                play.rate
            ),
            (1, 1, 0x01, 2, 48_000)
        );
        assert_eq!(
            (
                record.alt.iface,
                record.alt.ep,
                record.alt.channels,
                record.rate
            ),
            (2, 0x82, 1, 48_000)
        );
        assert!(play.alt.rate_control && !play.alt.records() && record.alt.records());
        assert_eq!((play.alt.frame(), record.alt.frame()), (4, 2));
    }

    #[test]
    fn a_camera_microphone_without_the_system_rate_runs_at_its_best_one() {
        // only a recording interface, 16 and 32 kHz (as web cameras offer)
        let mut cd = vec![9, 2, 0, 0, 1, 1, 0, 0x80, 50];
        cd.extend(iface(3, 0, 0));
        cd.extend(setting(3, 1, 0x84, 1, 16, &[16_000, 32_000]));
        let l = layout(&cd).unwrap();
        assert!(l.play.is_none());
        assert_eq!(l.record.unwrap().rate, 32_000);
        // only rates above the system's: the lowest
        let alt = &alts(&setting(1, 1, 0x01, 2, 16, &[96_000, 192_000]))[0];
        assert_eq!(alt.best_rate(), Some(96_000));
    }

    #[test]
    fn the_better_setting_of_several_wins() {
        let mut cd = iface(1, 0, 0);
        cd.extend(setting(1, 1, 0x01, 1, 16, &[48_000]));
        cd.extend(setting(1, 2, 0x01, 2, 16, &[44_100]));
        cd.extend(setting(1, 3, 0x01, 2, 16, &[48_000]));
        cd.extend(setting(1, 4, 0x01, 2, 24, &[48_000]));
        cd.extend(setting(1, 5, 0x01, 6, 16, &[48_000]));
        let l = layout(&cd).unwrap();
        // not 24 bit, not six channels; stereo at 48 kHz before mono and before 44.1 kHz
        assert_eq!(l.play.unwrap().alt.alt, 3);
        assert_eq!(alts(&cd).len(), 3);
    }

    #[test]
    fn a_range_of_rates_is_understood() {
        let mut d = iface(1, 1, 1);
        d.extend(general(FORMAT_PCM));
        let mut f = vec![14, DT_CS_INTERFACE, FORMAT_TYPE, 1, 2, 2, 16, 0];
        f.extend_from_slice(&rate_bytes(8_000));
        f.extend_from_slice(&rate_bytes(96_000));
        d.extend(f);
        d.extend(endpoint(0x01, 0x0d, 200, false));
        let alt = &alts(&d)[0];
        assert!(alt.continuous && alt.offers(48_000) && !alt.offers(192_000));
        assert_eq!(alt.best_rate(), Some(48_000));
        assert!(!alt.rate_control);
    }

    #[test]
    fn what_is_not_pcm_or_not_audio_one_is_left_alone() {
        // compressed format
        let mut d = iface(1, 1, 1);
        d.extend(general(0x1001));
        d.extend(format(2, 16, &[48_000]));
        d.extend(endpoint(0x01, 0x09, 192, false));
        assert!(layout(&d).is_none());
        // Audio Class 2.0 (protocol 0x20) is not read as 1.0 (`v2` reads it)
        let mut v2 = setting(1, 1, 0x01, 2, 16, &[48_000]);
        v2[7] = 0x20;
        assert!(layout(&v2).is_none());
        assert!(layout_with(&v2, |_| None).is_none());
        // a setting without an endpoint, a feedback endpoint alone
        let mut none = iface(1, 1, 0);
        none.extend(general(FORMAT_PCM));
        none.extend(format(2, 16, &[48_000]));
        assert!(layout(&none).is_none());
        let mut feedback = none.clone();
        feedback.extend_from_slice(&[9, DT_ENDPOINT, 0x81, 0x11, 3, 0, 1, 0, 0]);
        assert!(layout(&feedback).is_none());
    }

    #[test]
    fn broken_descriptors_never_panic_and_never_run_away() {
        let good = headset();
        for cut in 0..good.len() {
            let _ = layout(&good[..cut]);
        }
        for i in 0..good.len() {
            for v in [0u8, 1, 2, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[i] = v;
                let _ = layout(&bad);
            }
        }
        // a zero length would loop for ever
        assert!(layout(&[0, 0, 0, 0]).is_none());
        // a huge list of rates is cut
        let mut many = iface(1, 1, 1);
        many.extend(general(FORMAT_PCM));
        let rates: Vec<u32> = (0..80).map(|i| 8_000 + i).collect();
        many.extend(format(2, 16, &rates));
        many.extend(endpoint(0x01, 0x09, 192, false));
        assert!(alts(&many)
            .first()
            .is_none_or(|a| a.rates.len() <= MAX_RATES));
    }
}
