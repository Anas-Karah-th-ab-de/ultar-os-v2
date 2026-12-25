//! Which devices a driver process drives (`\ultar\treiberprozess`, OFFEN-PLAN 7.24), and what happens to a device
//! whose process does not come.
//!
//! The switch names single devices (`8086:2668`) or whole classes by a word: `netz`, `wlan`, `ton`, `usb`, `usb4`,
//! `npu`, `anzeige`, `zufall`, or `alle` for all of them; `kern` keeps every device with the kernel. A class holds
//! only what its driver service can drive (its service file's device window), everything else stays with the kernel.
//!
//! A device given away and then driven by nobody would be gone – no network, no keyboard. So the kernel takes it back
//! ([`Warte`]) when no process has **ever** worked with it since the start: the service is missing, there are more
//! devices than services, or the program does not get along with the device. Once a process has worked, the kernel
//! never takes the device: whoever can crash the driver from outside (a network peer, a USB stick) must not be able to
//! push the device into ring 0 that way. The service manager starts the process again.

/// Most single devices the switch names.
pub const KENNUNGEN: usize = 4;

/// What holds without a switch file, in the words of the file: the classes that go to processes ex factory. A class comes in
/// here once it has the proofs of `docs/archiv/integration/treiber-sicherheit.md` ("Umstellweg"); a file of the owner replaces all of it, so
/// `kern` takes a computer back. (The network cards that are a process already stand in the kernel's own lists.)
pub const AB_WERK: &[u8] = b"";

/// The devices of one kind of driver service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Klasse {
    /// Wired network cards.
    Netz,
    /// Intel Wi-Fi.
    Wlan,
    /// HDA and AC'97 of Intel.
    Ton,
    /// USB host controllers (xHCI).
    Usb,
    /// USB4 host routers.
    Usb4,
    /// Intel NPU.
    Npu,
    /// virtio-gpu and the standard VGA of virtual machines.
    Anzeige,
    /// virtio-rng.
    Zufall,
}

impl Klasse {
    /// Every class, in the order of the words.
    pub const ALLE: [Klasse; 8] = [
        Klasse::Netz,
        Klasse::Wlan,
        Klasse::Ton,
        Klasse::Usb,
        Klasse::Usb4,
        Klasse::Npu,
        Klasse::Anzeige,
        Klasse::Zufall,
    ];

    /// Its word in the switch.
    pub fn wort(self) -> &'static str {
        match self {
            Klasse::Netz => "netz",
            Klasse::Wlan => "wlan",
            Klasse::Ton => "ton",
            Klasse::Usb => "usb",
            Klasse::Usb4 => "usb4",
            Klasse::Npu => "npu",
            Klasse::Anzeige => "anzeige",
            Klasse::Zufall => "zufall",
        }
    }

    fn bit(self) -> u16 {
        1 << self as u8
    }
}

/// A device by its identity: vendor, device, class, subclass, programming interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geraet {
    /// Vendor and device id.
    pub id: (u16, u16),
    /// Class, subclass, programming interface.
    pub art: (u8, u8, u8),
}

/// Intel's I225/I226: `gen-intel-eth` drives them, no process does (another register map).
const OHNE_PROZESS: [u16; 12] = [
    0x15f2, 0x15f3, 0x15f7, 0x15f8, 0x0d9f, 0x3100, 0x3101, 0x5502, 0x125b, 0x125c, 0x125d, 0x125f,
];

/// The class whose driver service can take the device (`None`: the kernel alone drives it, or a disk controller, whose
/// process is carried by the kernel itself).
pub fn klasse(g: &Geraet) -> Option<Klasse> {
    let (hersteller, geraet) = g.id;
    Some(match (g.art, hersteller) {
        ((0x02, 0x00, _), 0x8086) if !OHNE_PROZESS.contains(&geraet) => Klasse::Netz,
        ((0x02, 0x00, _), 0x1af4) if matches!(geraet, 0x1041 | 0x1000) => Klasse::Netz,
        ((0x02, 0x00, _), 0x10ec | 0x15ad) => Klasse::Netz,
        ((0x02, 0x80, _), 0x8086) => Klasse::Wlan,
        ((0x04, 0x01 | 0x03, _), 0x8086) => Klasse::Ton,
        ((0x0c, 0x03, 0x30), 0x8086) => Klasse::Usb,
        ((0x0c, 0x03, 0x30), 0x1b36) if geraet == 0x000d => Klasse::Usb,
        ((0x0c, 0x03, 0x40), 0x8086) => Klasse::Usb4,
        ((0x12, _, _), 0x8086) if matches!(geraet, 0x7d1d | 0xad1d) => Klasse::Npu,
        ((0x03, _, _), _) if matches!(g.id, (0x1af4, 0x1050) | (0x1234, 0x1111)) => Klasse::Anzeige,
        (_, 0x1af4) if geraet == 0x1044 => Klasse::Zufall,
        _ => return None,
    })
}

/// What the switch says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Schalter {
    /// Single devices, `vendor << 16 | device` (0: free).
    pub ids: [u32; KENNUNGEN],
    /// The classes named, one bit each.
    pub klassen: u16,
    /// Every device stays with the kernel.
    pub kern: bool,
}

impl Schalter {
    /// What holds: the owner's file, or without one what is set ex factory (`werk`: [`AB_WERK`]).
    pub fn gilt(datei: Option<&[u8]>, werk: &[u8]) -> Schalter {
        Schalter::lesen(datei.unwrap_or(werk))
    }

    /// Reads the switch's text; words nobody knows are passed over.
    pub fn lesen(text: &[u8]) -> Schalter {
        let mut s = Schalter::default();
        let mut frei = s.ids.iter_mut();
        for w in text
            .split(|b| b.is_ascii_whitespace() || *b == b',')
            .filter_map(|w| core::str::from_utf8(w).ok())
        {
            if let Some(id) = kennung(w) {
                frei.next().into_iter().for_each(|platz| *platz = id);
            }
            match w {
                "kern" => s.kern = true,
                "alle" => Klasse::ALLE.iter().for_each(|k| s.klassen |= k.bit()),
                _ => Klasse::ALLE
                    .iter()
                    .filter(|k| k.wort() == w)
                    .for_each(|k| s.klassen |= k.bit()),
            }
        }
        s
    }

    /// Whether it gives `g` to a process.
    pub fn nennt(&self, g: &Geraet) -> bool {
        let id = u32::from(g.id.0) << 16 | u32::from(g.id.1);
        self.ids.contains(&id)
            || !self.kern && klasse(g).is_some_and(|k| self.klassen & k.bit() != 0)
    }
}

/// `vvvv:dddd` (hex).
fn kennung(w: &str) -> Option<u32> {
    let (v, d) = w.split_once(':')?;
    let teil = |t: &str| {
        (t.len() == 4)
            .then(|| u16::from_str_radix(t, 16).ok())
            .flatten()
    };
    let id = u32::from(teil(v)?) << 16 | u32::from(teil(d)?);
    (id != 0).then_some(id)
}

/// How long the service manager has, from its start or from the device's coming, until a process works with it (ms).
pub const FRIST_MS: u64 = 60_000;
/// A process that held the device this long in one go has worked with it (ms).
pub const GEARBEITET_MS: u64 = 15_000;

/// What to do about a device given to a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urteil {
    /// Nothing: a process works with it, or there is still time.
    Gut,
    /// The kernel's own driver takes it.
    Kern,
    /// Its process is gone for longer than a restart takes: say so (once).
    Melden,
}

/// The watch over one such device.
#[derive(Clone, Copy, Debug, Default)]
pub struct Warte {
    /// Since when nobody holds it, and since when somebody does (ms, 0: not so).
    frei: u64,
    gehalten: u64,
    /// When a process bound it first; a process has worked; its absence was told.
    erstmals: u64,
    gearbeitet: bool,
    gemeldet: bool,
}

impl Warte {
    /// One look at `jetzt` (ms, never 0): whether a process holds the device now.
    pub fn blick(&mut self, jetzt: u64, gehalten: bool) -> Urteil {
        if gehalten {
            self.frei = 0;
            if self.gehalten == 0 {
                self.gehalten = jetzt;
            }
            if self.erstmals == 0 {
                self.erstmals = jetzt;
            }
            if jetzt - self.gehalten >= GEARBEITET_MS {
                (self.gearbeitet, self.gemeldet) = (true, false);
            }
            return Urteil::Gut;
        }
        self.gehalten = 0;
        if self.frei == 0 {
            self.frei = jetzt;
        }
        // (a process that fails again and again is given its time once, not anew at every start)
        let seit = if self.gearbeitet || self.erstmals == 0 {
            self.frei
        } else {
            self.erstmals
        };
        if jetzt - seit < FRIST_MS {
            Urteil::Gut
        } else if !self.gearbeitet {
            Urteil::Kern
        } else if self.gemeldet {
            Urteil::Gut
        } else {
            self.gemeldet = true;
            Urteil::Melden
        }
    }

    /// Whether a process has worked with it.
    pub fn gearbeitet(&self) -> bool {
        self.gearbeitet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(v: u16, d: u16, art: (u8, u8, u8)) -> Geraet {
        Geraet { id: (v, d), art }
    }

    const E1000E: Geraet = Geraet {
        id: (0x8086, 0x10d3),
        art: (2, 0, 0),
    };
    const HDA: Geraet = Geraet {
        id: (0x8086, 0x2668),
        art: (4, 3, 0),
    };

    #[test]
    fn eine_datei_des_inhabers_ersetzt_was_ab_werk_gilt() {
        let usb = g(0x8086, 0x7ae0, (0x0c, 3, 0x30));
        let werk = Schalter::gilt(None, b"ton usb");
        assert!(werk.nennt(&HDA) && werk.nennt(&usb));
        let nur_ton = Schalter::gilt(Some(b"ton"), b"ton usb");
        assert!(nur_ton.nennt(&HDA) && !nur_ton.nennt(&usb));
        for zurueck in [&b"kern"[..], b"", b"\n"] {
            let s = Schalter::gilt(Some(zurueck), b"ton usb");
            assert!(!s.nennt(&HDA) && !s.nennt(&usb), "{zurueck:?}");
        }
        // every word that stands there names a class (a slip of the pen would switch nothing, without a word)
        for w in AB_WERK.split(|b| *b == b' ').filter(|w| !w.is_empty()) {
            assert!(
                Klasse::ALLE.iter().any(|k| k.wort().as_bytes() == w),
                "{w:?}"
            );
        }
    }

    #[test]
    fn der_schalter_nennt_geraete_klassen_oder_alles() {
        let s = Schalter::lesen(b"8086:2668,1af4:1044\nquatsch 12:34 0000:0000");
        assert_eq!(s.ids, [0x8086_2668, 0x1af4_1044, 0, 0]);
        assert!(s.nennt(&HDA) && !s.nennt(&E1000E));
        let s = Schalter::lesen(b"netz ton\r\n");
        assert!(s.nennt(&HDA) && s.nennt(&E1000E) && !s.nennt(&g(0x8086, 0x7ae0, (0x0c, 3, 0x30))));
        let s = Schalter::lesen(b"alle");
        assert!(
            s.nennt(&g(0x8086, 0x7ae0, (0x0c, 3, 0x30)))
                && s.nennt(&g(0x1af4, 0x1050, (3, 0x80, 0)))
        );
        // what no process drives stays with the kernel, whatever the switch says
        for d in [
            g(0x8086, 0x125c, (2, 0, 0)),
            g(0x8086, 0x7d51, (3, 0, 0)),
            g(0x10de, 0x2684, (3, 0, 0)),
            g(0x144d, 0xa80a, (1, 8, 2)),
        ] {
            assert!(!s.nennt(&d) && klasse(&d).is_none(), "{d:x?}");
        }
        // `kern` wins over the classes; a single device named on purpose stays named
        let s = Schalter::lesen(b"kern alle 8086:2668");
        assert!(s.nennt(&HDA) && !s.nennt(&E1000E));
        assert_eq!(Schalter::lesen(b"\xff\xfe \x00"), Schalter::default());
        // more single devices than there are places: the first ones count
        assert_eq!(
            Schalter::lesen(b"0001:0001 0001:0002 0001:0003 0001:0004 0001:0005").ids[3],
            0x0001_0004
        );
    }

    /// (service, a device of the class, its entry in the window)
    fn belegt() -> [(&'static str, Geraet, &'static str); 14] {
        [
            ("netztreiber", g(0x1af4, 0x1041, (2, 0, 0)), "1af4:1041"),
            ("netztreiber-e1000", E1000E, "8086:fffc"),
            ("netztreiber-igb", g(0x8086, 0x10c9, (2, 0, 0)), "8086:fffb"),
            (
                "netztreiber-ixgbe",
                g(0x8086, 0x1528, (2, 0, 0)),
                "8086:fffa",
            ),
            (
                "netztreiber-rtl8168",
                g(0x10ec, 0x8168, (2, 0, 0)),
                "10ec:fff8",
            ),
            (
                "netztreiber-rtl8139",
                g(0x10ec, 0x8139, (2, 0, 0)),
                "10ec:8139",
            ),
            (
                "netztreiber-vmxnet3",
                g(0x15ad, 0x07b0, (2, 0, 0)),
                "15ad:07b0",
            ),
            ("wlantreiber", g(0x8086, 0x272b, (2, 0x80, 0)), "8086:fff9"),
            ("tontreiber", HDA, "8086:fffd"),
            (
                "usbtreiber",
                g(0x1b36, 0x000d, (0x0c, 3, 0x30)),
                "1b36:000d",
            ),
            (
                "usb4treiber",
                g(0x8086, 0x7ec2, (0x0c, 3, 0x40)),
                "8086:fffe",
            ),
            ("npu-treiber", g(0x8086, 0x7d1d, (0x12, 0, 0)), "8086:7d1d"),
            ("anzeigetreiber", g(0x1234, 0x1111, (3, 0, 0)), "1234:1111"),
            (
                "zufallsquelle",
                g(0x1af4, 0x1044, (0xff, 0, 0)),
                "1af4:1044",
            ),
        ]
    }

    /// Every class has a driver service whose device window covers it (the shipped service files).
    #[test]
    fn jede_klasse_hat_einen_dienst_mit_fenster() {
        let ordner = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../rootfs/etc/ultar/services"
        );
        let mut gesehen = 0;
        for (dienst, geraet, fenster) in belegt() {
            let datei = std::fs::read_to_string(format!("{ordner}/{dienst}.toml")).expect(dienst);
            let zeile = datei
                .lines()
                .find(|z| z.starts_with("geraete"))
                .expect("geraete");
            assert!(zeile.contains(fenster), "{dienst}: {zeile}");
            gesehen |= klasse(&geraet).unwrap_or_else(|| panic!("{dienst}")).bit();
        }
        assert_eq!(
            gesehen,
            Schalter::lesen(b"alle").klassen,
            "every class is one of a service"
        );
    }

    #[test]
    fn ohne_prozess_uebernimmt_der_kern_nach_der_frist() {
        let mut w = Warte::default();
        assert_eq!(w.blick(1_000, false), Urteil::Gut);
        assert_eq!(w.blick(FRIST_MS + 999, false), Urteil::Gut);
        assert_eq!(w.blick(FRIST_MS + 1_000, false), Urteil::Kern);
    }

    #[test]
    fn ein_prozess_der_immer_gleich_stirbt_bekommt_die_frist_nur_einmal() {
        let (mut w, mut t) = (Warte::default(), 500);
        let mut ende = None;
        // binds for a second, is gone for four
        while ende.is_none() && t < 10 * FRIST_MS {
            w.blick(t, true);
            w.blick(t + 1_000, true);
            if w.blick(t + 1_500, false) == Urteil::Kern {
                ende = Some(t);
            }
            t += 5_000;
        }
        assert!(ende.is_some_and(|e| e < FRIST_MS + 5_500), "{ende:?}");
        assert_eq!(w.erstmals, 500);
    }

    #[test]
    fn wer_einen_arbeitenden_treiber_abstuerzen_laesst_bringt_das_geraet_nicht_in_den_kern() {
        let mut w = Warte::default();
        w.blick(1_000, true);
        w.blick(1_000 + GEARBEITET_MS, true);
        assert!(w.gearbeitet());
        // gone for good: told once, never taken
        let gesagt: usize = (0..600)
            .filter(|i| w.blick(20_000 + i * 1_000, false) == Urteil::Melden)
            .count();
        assert_eq!(gesagt, 1);
        assert!((0..600).all(|i| w.blick(700_000 + i * 1_000, false) == Urteil::Gut));
        // it comes back, works, and goes again: told again
        w.blick(1_400_000, true);
        w.blick(1_400_000 + GEARBEITET_MS, true);
        assert!((0..100).any(|i| w.blick(1_420_000 + i * 1_000, false) == Urteil::Melden));
    }
}
