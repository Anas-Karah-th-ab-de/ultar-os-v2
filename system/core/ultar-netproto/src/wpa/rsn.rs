//! The RSN element (IEEE 802.11-2016 9.4.2.25): what the network offers and
//! what this supplicant asks for (WPA2-Personal: CCMP pairwise, the group
//! cipher of the network - CCMP, or TKIP in a WPA/WPA2 mixed network -,
//! AKM 00-0F-AC:2, no management frame protection).

use super::{KeyMgmt, WpaError};

/// The IEEE 802.11 suite selector prefix.
pub const OUI: [u8; 3] = [0x00, 0x0f, 0xac];
/// RSN capabilities: management frame protection required.
pub const MFPR: u16 = 1 << 6;
/// RSN capabilities: management frame protection capable.
pub const MFPC: u16 = 1 << 7;

/// A cipher suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cipher {
    /// CCMP-128 (00-0F-AC:4).
    Ccmp,
    /// TKIP (00-0F-AC:2).
    Tkip,
    /// Any other suite (type byte, or 0xff for another OUI).
    Other(u8),
}

/// An authentication and key management suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Akm {
    /// 802.1X (enterprise; type 1, and what this release does not speak: 3, 11, 12, 13).
    Ieee8021x,
    /// 802.1X with SHA-256 (WPA3-Enterprise; 00-0F-AC:5).
    Ieee8021xSha256,
    /// Pre-shared key (00-0F-AC:2).
    Psk,
    /// Pre-shared key with SHA-256 (00-0F-AC:6).
    PskSha256,
    /// SAE (WPA3-Personal; types 8, 9, 24, 25).
    Sae,
    /// Any other suite.
    Other(u8),
}

/// A parsed RSN element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RsnInfo {
    /// Group data cipher.
    pub group: Cipher,
    /// Pairwise ciphers.
    pub pairwise: Vec<Cipher>,
    /// Key management suites.
    pub akms: Vec<Akm>,
    /// RSN capabilities.
    pub caps: u16,
    /// Group management cipher suite type (`None`: not named, BIP-CMAC-128 when protection is used).
    pub group_mgmt: Option<u8>,
}

fn suite(b: &[u8]) -> Option<u8> {
    (b[..3] == OUI).then_some(b[3])
}

fn cipher(b: &[u8]) -> Cipher {
    match suite(b) {
        Some(4) => Cipher::Ccmp,
        Some(2) => Cipher::Tkip,
        Some(t) => Cipher::Other(t),
        None => Cipher::Other(0xff),
    }
}

fn akm(b: &[u8]) -> Akm {
    match suite(b) {
        Some(1) => Akm::Ieee8021x,
        Some(5) => Akm::Ieee8021xSha256,
        // (fast transition, Suite B: a sign-in as well, but not one this release can do)
        Some(t @ (3 | 11 | 12 | 13)) => Akm::Other(t),
        Some(2) => Akm::Psk,
        Some(6) => Akm::PskSha256,
        Some(8) => Akm::Sae,
        Some(t) => Akm::Other(t),
        None => Akm::Other(0xff),
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<Option<&'a [u8]>, WpaError> {
        if self.0.is_empty() {
            return Ok(None);
        }
        if self.0.len() < n {
            return Err(WpaError::BadElement);
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(Some(a))
    }

    fn list<T>(&mut self, map: fn(&[u8]) -> T) -> Result<Option<Vec<T>>, WpaError> {
        let Some(count) = self.take(2)? else {
            return Ok(None);
        };
        let count = usize::from(u16::from_le_bytes([count[0], count[1]]));
        if count == 0 || count > 16 {
            return Err(WpaError::BadElement);
        }
        let body = self.take(count * 4)?.ok_or(WpaError::BadElement)?;
        Ok(Some(body.chunks_exact(4).map(map).collect()))
    }
}

impl RsnInfo {
    /// Parses the body of an RSN element (after id and length). Missing
    /// trailing fields take the defaults of the standard.
    pub fn parse_body(body: &[u8]) -> Result<RsnInfo, WpaError> {
        let mut r = Reader(body);
        if r.take(2)? != Some(&[1, 0][..]) {
            return Err(WpaError::BadElement);
        }
        let group = r.take(4)?.map_or(Cipher::Ccmp, cipher);
        let pairwise = r.list(cipher)?.unwrap_or_else(|| vec![Cipher::Ccmp]);
        let akms = r.list(akm)?.unwrap_or_else(|| vec![Akm::Ieee8021x]);
        let caps = r.take(2)?.map_or(0, |c| u16::from_le_bytes([c[0], c[1]]));
        // PMKID list (skipped), then the group management cipher
        let mut group_mgmt = None;
        if let Some(count) = r.take(2)? {
            let count = usize::from(u16::from_le_bytes([count[0], count[1]]));
            if count > 16 || (count > 0 && r.take(count * 16)?.is_none()) {
                return Err(WpaError::BadElement);
            }
            group_mgmt = r.take(4)?.map(|b| suite(b).unwrap_or(0xff));
        }
        Ok(RsnInfo {
            group,
            pairwise,
            akms,
            caps,
            group_mgmt,
        })
    }

    /// Parses a whole RSN element (id 48 and length first).
    pub fn parse(element: &[u8]) -> Result<RsnInfo, WpaError> {
        match element {
            [48, len, body @ ..] if usize::from(*len) == body.len() => Self::parse_body(body),
            _ => Err(WpaError::BadElement),
        }
    }

    /// Management frame protection is required.
    pub fn mfp_required(&self) -> bool {
        self.caps & MFPR != 0
    }

    /// WPA2-Personal as this supplicant does it is possible with this
    /// network: pairwise CCMP always; the group cipher is CCMP, or TKIP as a
    /// WPA/WPA2 mixed network has it (its WPA2 half is joined, the group key
    /// only decrypts what the access point broadcasts).
    pub fn wpa2_personal(&self) -> bool {
        matches!(self.group, Cipher::Ccmp | Cipher::Tkip)
            && self.pairwise.contains(&Cipher::Ccmp)
            && self.akms.contains(&Akm::Psk)
            && !self.mfp_required()
    }
}

impl RsnInfo {
    /// WPA3-Personal as this supplicant does it is possible with this network: CCMP, SAE with
    /// hunting and pecking, management frame protection with BIP-CMAC-128.
    pub fn wpa3_personal(&self) -> bool {
        self.group == Cipher::Ccmp
            && self.pairwise.contains(&Cipher::Ccmp)
            && self.akms.contains(&Akm::Sae)
            && self.caps & MFPC != 0
            && matches!(self.group_mgmt, None | Some(6))
    }
}

impl RsnInfo {
    /// The network asks for a sign-in.
    pub fn asks_sign_in(&self) -> bool {
        let of_8021x = |a: &Akm| {
            matches!(
                a,
                Akm::Ieee8021x | Akm::Ieee8021xSha256 | Akm::Other(3 | 11 | 12 | 13)
            )
        };
        self.akms.iter().any(of_8021x)
    }

    /// How this supplicant signs in here (`None`: only in ways it does not speak): with the older
    /// key management as long as the network does not demand protected management frames, else
    /// with the newer one and the protection.
    pub fn enterprise(&self) -> Option<KeyMgmt> {
        let group = matches!(self.group, Cipher::Ccmp | Cipher::Tkip);
        if !group || !self.pairwise.contains(&Cipher::Ccmp) {
            return None;
        }
        let newer = self.akms.contains(&Akm::Ieee8021xSha256)
            && self.caps & MFPC != 0
            && matches!(self.group_mgmt, None | Some(6));
        if self.akms.contains(&Akm::Ieee8021x) && !self.mfp_required() {
            Some(KeyMgmt::Eap)
        } else {
            newer.then_some(KeyMgmt::EapSha256)
        }
    }
}

/// The RSN element this supplicant sends to a network with a sign-in whose own element is `ap_rsn`:
/// its group cipher, CCMP pairwise, the key management `mgmt` ([`RsnInfo::enterprise`]); the newer
/// one with management frame protection required and BIP-CMAC-128.
pub fn supplicant_element_eap(ap_rsn: &[u8], mgmt: KeyMgmt) -> Vec<u8> {
    let mut e = supplicant_element_matching(ap_rsn);
    // the key management suite is the last but the capabilities
    let at = e.len() - 3;
    if mgmt == KeyMgmt::EapSha256 {
        e[at] = 5;
        e.truncate(at + 1);
        e.extend_from_slice(&(MFPC | MFPR).to_le_bytes());
        e.extend_from_slice(&[0, 0]);
        e.extend_from_slice(&OUI);
        e.push(6);
        e[1] = (e.len() - 2) as u8;
    } else {
        e[at] = 1;
    }
    e
}

/// The RSN element this supplicant sends for WPA3-Personal: CCMP group and pairwise, SAE,
/// management frame protection capable and required, no PMKID, BIP-CMAC-128.
pub fn supplicant_element_sae() -> Vec<u8> {
    let mut e = vec![48, 26, 1, 0];
    e.extend_from_slice(&OUI);
    e.push(4);
    e.extend_from_slice(&[1, 0]);
    e.extend_from_slice(&OUI);
    e.push(4);
    e.extend_from_slice(&[1, 0]);
    e.extend_from_slice(&OUI);
    e.push(8);
    e.extend_from_slice(&(MFPC | MFPR).to_le_bytes());
    e.extend_from_slice(&[0, 0]);
    e.extend_from_slice(&OUI);
    e.push(6);
    e
}

/// The RSN element this supplicant sends: CCMP group and pairwise, PSK, no
/// capabilities.
pub fn supplicant_element() -> Vec<u8> {
    supplicant_element_for(Cipher::Ccmp)
}

/// The RSN element this supplicant sends to the WPA2-Personal network whose own RSN element
/// is `ap_rsn` (whole, id and length first): the group cipher the network uses (an
/// association that names another one is refused), CCMP pairwise, PSK. A network with the
/// group cipher TKIP is a WPA/WPA2 mixed one.
pub fn supplicant_element_matching(ap_rsn: &[u8]) -> Vec<u8> {
    match RsnInfo::parse(ap_rsn).map(|r| r.group) {
        Ok(Cipher::Tkip) => supplicant_element_for(Cipher::Tkip),
        _ => supplicant_element(),
    }
}

/// [`supplicant_element`] with the group cipher `group` (TKIP, else CCMP); pairwise is CCMP
/// in every case, never TKIP.
fn supplicant_element_for(group: Cipher) -> Vec<u8> {
    let mut e = vec![48, 20, 1, 0];
    e.extend_from_slice(&OUI);
    e.push(if group == Cipher::Tkip { 2 } else { 4 });
    e.extend_from_slice(&[1, 0]);
    e.extend_from_slice(&OUI);
    e.push(4);
    e.extend_from_slice(&[1, 0]);
    e.extend_from_slice(&OUI);
    e.push(2);
    e.extend_from_slice(&[0, 0]);
    e
}

/// How stations sign in to this device's own network (OFFEN-PLAN 8.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Offer {
    /// WPA2-Personal alone: for a driver that cannot protect management frames.
    Wpa2,
    /// WPA3-Personal for those that know it, WPA2-Personal for the others.
    #[default]
    Mixed,
    /// WPA3-Personal alone.
    Wpa3,
}

/// Status codes of an association that is refused (9.4.1.9).
pub mod refusal {
    /// Protected management frames are asked for.
    pub const PROTECTION: u16 = 31;
    /// The element is malformed.
    pub const ELEMENT: u16 = 40;
    /// Another group cipher.
    pub const GROUP: u16 = 41;
    /// Another pairwise cipher.
    pub const PAIRWISE: u16 = 42;
    /// Another key management.
    pub const AKM: u16 = 43;
}

impl Offer {
    /// The RSN element of the beacons: CCMP for group and pairs.
    pub fn element(self) -> Vec<u8> {
        let (akms, caps): (&[u8], u16) = match self {
            Offer::Wpa2 => (&[2], 0),
            Offer::Mixed => (&[2, 8], MFPC),
            Offer::Wpa3 => (&[8], MFPC | MFPR),
        };
        let mut e = vec![48, 0, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4];
        e.extend_from_slice(&(akms.len() as u16).to_le_bytes());
        for akm in akms {
            e.extend_from_slice(&OUI);
            e.push(*akm);
        }
        e.extend_from_slice(&caps.to_le_bytes());
        e[1] = (e.len() - 2) as u8;
        e
    }

    /// What a station with the RSN element `theirs` in its association request gets: the key
    /// management, and whether its management frames are protected; or the status it is refused
    /// with.
    pub fn accept(self, theirs: &[u8]) -> Result<(KeyMgmt, bool), u16> {
        let r = RsnInfo::parse(theirs).map_err(|_| refusal::ELEMENT)?;
        if r.group != Cipher::Ccmp {
            return Err(refusal::GROUP);
        }
        if r.pairwise != [Cipher::Ccmp] {
            return Err(refusal::PAIRWISE);
        }
        let protects = r.caps & MFPC != 0 && self != Offer::Wpa2;
        if protects && !matches!(r.group_mgmt, None | Some(6)) {
            return Err(refusal::PROTECTION);
        }
        match (r.akms.as_slice(), self) {
            ([Akm::Psk], Offer::Wpa2 | Offer::Mixed) => Ok((KeyMgmt::Psk, protects)),
            // (WPA3 without the protection would be a downgrade)
            ([Akm::Sae], Offer::Mixed | Offer::Wpa3) if protects => Ok((KeyMgmt::Sae, true)),
            ([Akm::Sae], Offer::Mixed | Offer::Wpa3) => Err(refusal::PROTECTION),
            _ => Err(refusal::AKM),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_this_device_offers_is_what_its_own_supplicant_joins() {
        let read = |o: Offer| RsnInfo::parse(&o.element()).unwrap();
        let (old, mixed, new) = (read(Offer::Wpa2), read(Offer::Mixed), read(Offer::Wpa3));
        assert!(old.wpa2_personal() && !old.wpa3_personal());
        assert!(mixed.wpa2_personal() && mixed.wpa3_personal() && !mixed.mfp_required());
        assert!(new.wpa3_personal() && !new.wpa2_personal() && new.mfp_required());
        let (psk, sae) = (supplicant_element(), supplicant_element_sae());
        assert_eq!(Offer::Wpa2.accept(&psk), Ok((KeyMgmt::Psk, false)));
        assert_eq!(Offer::Mixed.accept(&psk), Ok((KeyMgmt::Psk, false)));
        assert_eq!(Offer::Mixed.accept(&sae), Ok((KeyMgmt::Sae, true)));
        assert_eq!(Offer::Wpa3.accept(&sae), Ok((KeyMgmt::Sae, true)));
        assert_eq!(Offer::Wpa3.accept(&psk), Err(refusal::AKM));
        assert_eq!(Offer::Wpa2.accept(&sae), Err(refusal::AKM));
    }

    #[test]
    fn a_station_that_asks_for_less_is_refused() {
        // WPA3 without protected management frames
        assert_eq!(
            Offer::Mixed.accept(&offer(&[8], 0)),
            Err(refusal::PROTECTION)
        );
        // an older one that can protect them does
        assert_eq!(
            Offer::Mixed.accept(&offer(&[2], MFPC)),
            Ok((KeyMgmt::Psk, true))
        );
        assert_eq!(
            Offer::Wpa2.accept(&offer(&[2], MFPC)),
            Ok((KeyMgmt::Psk, false))
        );
        // two ways at once, none that is offered, TKIP
        assert_eq!(
            Offer::Mixed.accept(&offer(&[2, 8], MFPC)),
            Err(refusal::AKM)
        );
        assert_eq!(Offer::Mixed.accept(&offer(&[1], 0)), Err(refusal::AKM));
        let mut tkip = offer(&[2], 0);
        tkip[7] = 2;
        assert_eq!(Offer::Mixed.accept(&tkip), Err(refusal::GROUP));
        let mut tkip = offer(&[2], 0);
        tkip[13] = 2;
        assert_eq!(Offer::Mixed.accept(&tkip), Err(refusal::PAIRWISE));
        assert_eq!(Offer::Mixed.accept(&[48, 9, 1]), Err(refusal::ELEMENT));
    }

    /// A network's element: the key management `akms`, the capabilities, CCMP.
    fn offer(akms: &[u8], caps: u16) -> Vec<u8> {
        let mut e = vec![48, 0, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4];
        e.extend_from_slice(&[akms.len() as u8, 0]);
        for a in akms {
            e.extend_from_slice(&[0, 0x0f, 0xac, *a]);
        }
        e.extend_from_slice(&caps.to_le_bytes());
        e[1] = (e.len() - 2) as u8;
        e
    }

    #[test]
    fn networks_with_a_sign_in() {
        let how = |akms: &[u8], caps| RsnInfo::parse(&offer(akms, caps)).unwrap();
        for (akms, caps, want) in [
            (&[1][..], 0, Some(KeyMgmt::Eap)),
            (&[1, 5], MFPC, Some(KeyMgmt::Eap)),
            (&[1, 5], MFPC | MFPR, Some(KeyMgmt::EapSha256)),
            (&[5], MFPC, Some(KeyMgmt::EapSha256)),
            (&[5], 0, None),
            (&[3], 0, None),
            (&[12], MFPC | MFPR, None),
        ] {
            let r = how(akms, caps);
            assert!(r.asks_sign_in());
            assert_eq!(r.enterprise(), want, "{akms:?} {caps:x}");
        }
        assert!(!how(&[2], 0).asks_sign_in() && how(&[2], 0).enterprise().is_none());
        // what is sent back reads as what was chosen
        for mgmt in [KeyMgmt::Eap, KeyMgmt::EapSha256] {
            let own = supplicant_element_eap(&offer(&[1, 5], MFPC), mgmt);
            let r = RsnInfo::parse(&own).unwrap();
            assert_eq!((r.akms.len(), r.enterprise()), (1, Some(mgmt)));
            assert_eq!(r.mfp_required(), mgmt == KeyMgmt::EapSha256);
            assert_eq!(r.group_mgmt, (mgmt == KeyMgmt::EapSha256).then_some(6));
        }
    }

    #[test]
    fn parses_offers_and_builds_the_own_element() {
        let ap = [
            0x30, 0x18, 1, 0, 0, 0x0f, 0xac, 4, 2, 0, 0, 0x0f, 0xac, 4, 0, 0x0f, 0xac, 2, 1, 0, 0,
            0x0f, 0xac, 2, 0x0c, 0,
        ];
        let info = RsnInfo::parse(&ap).unwrap();
        assert_eq!(info.group, Cipher::Ccmp);
        assert_eq!(info.pairwise, vec![Cipher::Ccmp, Cipher::Tkip]);
        assert_eq!(info.akms, vec![Akm::Psk]);
        assert_eq!(info.caps, 0x0c);
        assert!(info.wpa2_personal());
        let own = supplicant_element();
        assert_eq!(
            own,
            [
                0x30, 0x14, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2,
                0, 0
            ]
        );
        assert!(RsnInfo::parse(&own).unwrap().wpa2_personal());
    }

    #[test]
    fn a_mixed_network_is_joined_by_its_wpa2_half_with_its_group_cipher() {
        // WPA/WPA2 mixed as a home router sends it: group TKIP, pairwise TKIP and CCMP, PSK
        let ap = [
            0x30, 0x18, 1, 0, 0, 0x0f, 0xac, 2, 2, 0, 0, 0x0f, 0xac, 2, 0, 0x0f, 0xac, 4, 1, 0, 0,
            0x0f, 0xac, 2, 0, 0,
        ];
        let info = RsnInfo::parse(&ap).unwrap();
        assert_eq!(info.group, Cipher::Tkip);
        assert!(info.wpa2_personal() && !info.wpa3_personal());
        let own = supplicant_element_matching(&ap);
        assert_eq!(
            own,
            [
                0x30, 0x14, 1, 0, 0, 0x0f, 0xac, 2, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2,
                0, 0
            ]
        );
        let parsed = RsnInfo::parse(&own).unwrap();
        assert_eq!(parsed.pairwise, vec![Cipher::Ccmp], "never TKIP pairwise");
        assert_eq!(parsed.akms, vec![Akm::Psk]);
        // group CCMP, a broken element: the plain WPA2 element
        let mut ccmp = ap;
        ccmp[7] = 4;
        assert_eq!(supplicant_element_matching(&ccmp), supplicant_element());
        assert_eq!(
            supplicant_element_matching(&[48, 1, 1]),
            supplicant_element()
        );
        // pairwise TKIP only, or a group cipher that is neither (WEP-40): not joined
        let mut tkip_only = ap;
        tkip_only[8] = 1;
        let tkip_only = [&[0x30, 0x14][..], &tkip_only[2..14], &ap[18..]].concat();
        assert!(!RsnInfo::parse(&tkip_only).unwrap().wpa2_personal());
        let mut wep = ap;
        wep[7] = 1;
        assert!(!RsnInfo::parse(&wep).unwrap().wpa2_personal());
    }

    #[test]
    fn defaults_and_refusals() {
        let short = RsnInfo::parse_body(&[1, 0]).unwrap();
        assert_eq!(short.akms, vec![Akm::Ieee8021x]);
        assert!(!short.wpa2_personal());
        for bad in [
            &[][..],
            &[2, 0],
            &[1, 0, 0, 0x0f],
            &[1, 0, 0, 0x0f, 0xac, 4, 0, 0],
            &[1, 0, 0, 0x0f, 0xac, 4, 17, 0],
            &[1, 0, 0, 0x0f, 0xac, 4, 2, 0, 0, 0x0f, 0xac, 4],
        ] {
            assert_eq!(
                RsnInfo::parse_body(bad),
                Err(WpaError::BadElement),
                "{bad:?}"
            );
        }
        assert_eq!(RsnInfo::parse(&[48, 5, 1, 0]), Err(WpaError::BadElement));
        let other = RsnInfo::parse_body(&[
            1, 0, 1, 2, 3, 4, 1, 0, 0, 0x0f, 0xac, 9, 1, 0, 0, 0x0f, 0xac, 6,
        ])
        .unwrap();
        assert_eq!(other.group, Cipher::Other(0xff));
        assert_eq!(other.pairwise, vec![Cipher::Other(9)]);
        assert_eq!(other.akms, vec![Akm::PskSha256]);
    }

    #[test]
    fn wpa3_offers_and_the_own_sae_element() {
        // transition mode as a home router sends it: PSK and SAE, protection capable
        let ap = [
            0x30, 0x18, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 2, 0, 0, 0x0f, 0xac, 2, 0,
            0x0f, 0xac, 8, 0x8c, 0,
        ];
        let info = RsnInfo::parse(&ap).unwrap();
        assert!(info.wpa2_personal() && info.wpa3_personal());
        let own = supplicant_element_sae();
        assert_eq!(own.len(), 28);
        let parsed = RsnInfo::parse(&own).unwrap();
        assert_eq!(parsed.akms, vec![Akm::Sae]);
        assert!(parsed.mfp_required() && parsed.wpa3_personal() && !parsed.wpa2_personal());
        assert_eq!(parsed.group_mgmt, Some(6));
        // SAE without protection, or with another group management cipher, is not joined
        let mut no_mfp = ap;
        no_mfp[24] = 0x0c;
        assert!(!RsnInfo::parse(&no_mfp).unwrap().wpa3_personal());
        let mut gmac = own.clone();
        gmac[27] = 12;
        assert!(!RsnInfo::parse(&gmac).unwrap().wpa3_personal());
        // hash-to-element only (00-0F-AC:24) is another key management
        let mut h2e = ap;
        h2e[23] = 24;
        assert!(!RsnInfo::parse(&h2e).unwrap().wpa3_personal());
    }
}
